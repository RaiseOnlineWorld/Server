//! What a think pass may read of the instance ([`AiView`]) and the scans over it: the activity gate
//! and the acquire scan (plan Phase 3 Task 21).
//!
//! - **The view.** The AI never reads mutable state: it sees units as [`UnitFacts`] (position, life,
//!   visibility, `can_be_attacked()`, defence). A monster's targets are players in Phase 3 (pets are
//!   Phase 4); the nearby players come from the interest grid when interest management is on, else
//!   from the instance's players.
//! - **Allocation-free.** Every scan iterates the grid's candidates (or the players) without
//!   collecting them (HDKO `AiTick-threading.md` "Allocation-free neighbor scans", R-RUST-7).
//! - **Acquire (Rise, study S9; K205).** The radius is the Idle configuration's within-distance
//!   trigger, its class of target the trigger's `actor_tag` and `scan_type`: a `Player` trigger
//!   takes by sight, the nearest candidate winning (a tie goes to the lower unit reference); a
//!   `PawnAtack` trigger never scans, it answers attacks ([`answers_attacks`]). Both take only a
//!   player the monster is hostile to ([`hostile_to_players`]). Line of sight (true in 13
//!   triggers) is the navmesh's answer (Phase 8 Task 18, [`AiView::sees`]): a player the mesh does
//!   not let the monster walk straight to is not taken by such a trigger. The client's files give the
//!   server no collision, so the mesh's walk test stands in for sight (stricter: a gap one can look
//!   across blocks it too; registered). A level without a navmesh sees everything (D-5).
//!   `npc_stat.search_range` and `act_type` are not read; HDKO's dwell before the pull is not taken.
//! - **Distances are horizontal**, as HDKO's (`GroundDistSq`) and the interest grid's: without a
//!   navmesh a monster's height is a blend (M-6), so a 3D distance would judge a guess (registered).

use glam::Vec3;
use ro_content::{AggroTrigger, Content, EnumScanType, Nation, SwingSkill};
use ro_protocol::facts;
use ro_util::NpcId;

use super::decide::is_target;
use crate::combat::DamageLedger;
use crate::instance::{InstancePlayer, InstanceView};
use crate::npc::Npc;
use crate::unit::{Life, PlayerId, UnitRef};

/// The `actor_tag` of a trigger that takes players by sight: `Player` (671 aggro triggers).
pub const PLAYER_TAG: &str = "Player";

/// The `actor_tag` of the 64 aggro triggers whose tag is `PawnAtack` (scan type `Tag`, 10000 cm): a
/// pawn that attacks the monster or its group (K205), read as a player (pets are not built yet;
/// registered).
pub const ATTACKING_PAWN_TAG: &str = "PawnAtack";

/// What the AI knows of a unit.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct UnitFacts {
    /// The unit.
    pub unit: UnitRef,
    /// Its position.
    pub position: Vec3,
    /// Alive.
    pub alive: bool,
    /// Invisible (`m_bInvisibilityType` not 0).
    pub invisible: bool,
    /// A GM in GM mode ([`crate::player::Player::in_gm_mode`]).
    pub gm: bool,
    /// Blinking: its spawn protection (K111).
    pub blinking: bool,
    /// `can_be_attacked()`.
    pub attackable: bool,
    /// Its defence (keep-or-switch's third arm).
    pub defence: i32,
}

/// The facts of a placed player.
fn player_facts(id: PlayerId, placed: &InstancePlayer) -> UnitFacts {
    let player = &placed.player;
    UnitFacts {
        unit: UnitRef::Player(id),
        position: player.unit.position,
        alive: player.unit.life == Life::Alive,
        // A stealth (Task 31) hides the player from every monster: monsters never detect.
        invisible: player.invisibility_type() != 0,
        gm: player.in_gm_mode(),
        blinking: player.is_blinking(),
        attackable: player.can_be_attacked(),
        defence: player.combat.defense,
    }
}

/// The horizontal distance between `a` and `b`, cm.
pub fn horizontal_cm(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}

/// A radius in whole centimetres for a grid query: rounded up, 0 for a radius that is not a
/// positive finite number.
fn query_radius(radius_cm: f32) -> u32 {
    if !(radius_cm.is_finite() && radius_cm > 0.0) {
        return 0;
    }
    let rounded = f64::from(radius_cm).ceil().min(f64::from(u32::MAX));
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "positive, integral and clamped to the u32 range above"
    )]
    let radius = rounded as u32;
    radius
}

/// Whether a scan type can find a player: one that takes the tag alone or enemies (`Tag`,
/// `TagDusman`, `Dusman`). A monster is no friend of a player, so a friend scan (`Dost`, `TagDost`;
/// in no row) finds none.
fn finds_players(scan_type: EnumScanType) -> bool {
    matches!(
        scan_type,
        EnumScanType::Tag | EnumScanType::TagDusman | EnumScanType::Dusman
    )
}

/// Whether an aggro trigger takes a player by sight: tag `Player` (Player/Dusman 500 cm in 505
/// rows and 3000 cm in 146, Player/Tag 200 cm in 13, `re-monster-aggro.md` §3).
pub fn takes_on_sight(aggro: &AggroTrigger) -> bool {
    aggro.actor_tag == PLAYER_TAG && finds_players(aggro.scan_type)
}

/// Whether an aggro trigger answers attacks (K205): tag `PawnAtack`. It takes only a player who
/// attacks the monster or a member of its group from inside its distance, never by sight
/// ([`super::strike_reaction`], `group.rs`).
pub fn answers_attacks(aggro: &AggroTrigger) -> bool {
    aggro.actor_tag == ATTACKING_PAWN_TAG && finds_players(aggro.scan_type)
}

/// The NPC family whose hostility to players is the zone's flag (`isHostileTo` step 5, `+0xf14 ==
/// 0xB4`): Nation Crystal 65002 is the one template of it.
pub const ZONE_GATED_FAMILY: i32 = 180;

/// Whether a monster of NPC family `family` is hostile to players (`isHostileTo`,
/// `docs/phase-4/re-monster-aggro.md` §9, as far as the data sets its inputs): family 180 only under
/// the zone's `npc_family180_hostile`, which the server sends as
/// [`facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE`] in every zone; any other monster falls through to
/// step 8, hostile to every player. The nation step (+0x1297) has no monster value in the data and
/// is not applied (registered).
pub fn hostile_to_players(family: Option<i32>) -> bool {
    family != Some(ZONE_GATED_FAMILY) || facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE
}

/// The combat values of a monster the AI reads.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct NpcCombat<'a> {
    /// The attack interval: `npc_stat.attack_delay` read as milliseconds (unit open, registered);
    /// `None` without a usable value (the body then never swings).
    pub attack_interval_ms: Option<u32>,
    /// The skills that land instead of a swing's hit (`content.npc_swing_skill`).
    pub skills: &'a [SwingSkill],
}

/// The skills monster `npc` lands instead of the hit of a swing (`content.npc_swing_skill`, Phase 4 Task
/// 38c): what [`AiView::combat`] gives the AI. The skill matrix reads this ([`crate::audit`], K224).
pub fn skills_of(content: &Content, npc: NpcId) -> &[SwingSkill] {
    content.swing_skills.of(npc)
}

/// A read-only view of the instance for the AI (see the module documentation).
#[derive(Debug, Clone, Copy)]
pub struct AiView<'a> {
    view: InstanceView<'a>,
}

impl<'a> AiView<'a> {
    /// The AI's view of `view`.
    pub fn new(view: InstanceView<'a>) -> Self {
        Self { view }
    }

    /// The instance view behind it.
    pub fn instance(&self) -> InstanceView<'a> {
        self.view
    }

    /// The facts of `unit`, if it is a player that still exists.
    pub fn unit(&self, unit: UnitRef) -> Option<UnitFacts> {
        match unit {
            UnitRef::Player(id) => self.view.player(id).map(|p| player_facts(id, p)),
            UnitRef::Level(_)
            | UnitRef::Npc(_)
            | UnitRef::LootBox(_)
            | UnitRef::Merchant(_)
            | UnitRef::Pet(_) => None,
        }
    }

    /// Calls `visit` with the players within `radius_cm` (horizontal) of `center` until it returns
    /// `true`; whether it did. No allocation.
    fn any_player(
        &self,
        center: Vec3,
        radius_cm: f32,
        mut visit: impl FnMut(UnitFacts) -> bool,
    ) -> bool {
        let radius_sq = radius_cm * radius_cm;
        let mut check = |id: PlayerId, placed: &InstancePlayer| {
            let facts = player_facts(id, placed);
            (facts.position - center).truncate().length_squared() <= radius_sq && visit(facts)
        };
        match self.view.interest_grid() {
            Some(grid) => grid
                .candidates(center, query_radius(radius_cm))
                .any(|unit| match unit {
                    UnitRef::Player(id) => self.view.player(id).is_some_and(|p| check(id, p)),
                    UnitRef::Level(_)
                    | UnitRef::Npc(_)
                    | UnitRef::LootBox(_)
                    | UnitRef::Merchant(_)
                    | UnitRef::Pet(_) => false,
                }),
            None => self.view.players().any(|(id, placed)| check(id, placed)),
        }
    }

    /// Whether any player stands within `radius_cm` of `center` (the activity gate, D-6), whatever
    /// its state.
    pub fn any_player_within(&self, center: Vec3, radius_cm: f32) -> bool {
        self.any_player(center, radius_cm, |_| true)
    }

    /// The nearest player within `radius_cm` of `center` that passes [`is_target`] (a tie goes to
    /// the lower unit reference).
    pub fn nearest_target(&self, center: Vec3, radius_cm: f32) -> Option<UnitFacts> {
        self.nearest_seen_target(center, radius_cm, None)
    }

    /// [`Self::nearest_target`] among the players a monster with its feet at `eyes` sees
    /// ([`Self::sees`]); every one for `None` (a trigger that does not ask for sight).
    pub fn nearest_seen_target(
        &self,
        center: Vec3,
        radius_cm: f32,
        eyes: Option<Vec3>,
    ) -> Option<UnitFacts> {
        let mut best: Option<(f32, UnitFacts)> = None;
        self.any_player(center, radius_cm, |facts| {
            // Sight is asked last: it walks the mesh.
            let seen = |facts: &UnitFacts| {
                eyes.is_none_or(|eyes| self.sees(eyes, self.feet(facts.unit, facts.position)))
            };
            if is_target(&facts) && seen(&facts) {
                let distance = horizontal_cm(center, facts.position);
                let better = best
                    .is_none_or(|(d, b)| distance < d || (distance == d && facts.unit < b.unit));
                if better {
                    best = Some((distance, facts));
                }
            }
            false
        });
        best.map(|(_, facts)| facts)
    }

    /// The nearest player within `radius_cm` (horizontal) of `center` that passes [`is_target`] and is not of
    /// `nation` (a tie goes to the lower unit reference): the target of a guard tower of `nation`
    /// ([`super::tower`]). A player of the tower's own nation is never taken, nor a player on a side of an event's
    /// room, where the teams fight whatever their nation ([`crate::event::side`]; `guessed`: the event decides).
    pub fn nearest_enemy_of(
        &self,
        center: Vec3,
        radius_cm: f32,
        nation: Nation,
    ) -> Option<UnitFacts> {
        let mut best: Option<(f32, UnitFacts)> = None;
        self.any_player(center, radius_cm, |facts| {
            let enemy = match facts.unit {
                UnitRef::Player(id) => self.view.player(id).is_some_and(|placed| {
                    let unit = &placed.player.unit;
                    unit.faction.0 != nation && unit.combat.event_side.is_none()
                }),
                _ => false,
            };
            if enemy && is_target(&facts) {
                let distance = horizontal_cm(center, facts.position);
                let better = best
                    .is_none_or(|(d, b)| distance < d || (distance == d && facts.unit < b.unit));
                if better {
                    best = Some((distance, facts));
                }
            }
            false
        });
        best.map(|(_, facts)| facts)
    }

    /// The nearest attacker of `ledger` within `radius_cm` of `center` that passes [`is_target`]:
    /// a monster that lost its target takes again someone who hurt it and is still in reach (taken
    /// from HDKO, `Monster.cpp:406-452`).
    pub fn nearest_attacker(
        &self,
        ledger: &DamageLedger,
        center: Vec3,
        radius_cm: f32,
    ) -> Option<UnitFacts> {
        ledger
            .attackers()
            .filter_map(|unit| self.unit(unit))
            .filter(is_target)
            .map(|facts| (horizontal_cm(center, facts.position), facts))
            .filter(|(distance, _)| *distance <= radius_cm)
            .min_by(|(da, a), (db, b)| da.total_cmp(db).then(a.unit.cmp(&b.unit)))
            .map(|(_, facts)| facts)
    }

    /// The feet of `unit` whose location is `location`: its half height below it.
    pub fn feet(&self, unit: UnitRef, location: Vec3) -> Vec3 {
        location - Vec3::new(0.0, 0.0, self.view.half_height_cm(unit))
    }

    /// The feet of the body `npc`, at its position.
    pub fn npc_feet(&self, npc: &Npc) -> Vec3 {
        let half = self
            .view
            .content()
            .npcs
            .template(npc.template)
            .map_or(0.0, crate::npc::half_height_cm);
        npc.unit.position - Vec3::new(0.0, 0.0, half)
    }

    /// `spot`, drawn around the home of `npc` (a wander point), moved across onto the level's navmesh
    /// (P9-467, K372 (4), [`crate::nav::onto_mesh`]): its X and Y become those of the mesh point
    /// nearest to its feet, the body's half height below the spot; its Z stays, the steps put the body
    /// on the ground. A spot farther than [`crate::nav::PROJECT_CM`] from the mesh, or a level without
    /// one, keeps it as drawn.
    pub fn onto_mesh(&self, npc: &Npc, spot: Vec3) -> Vec3 {
        let half = npc.unit.position.z - self.npc_feet(npc).z;
        crate::nav::onto_mesh(self.view.nav(), spot, spot.z - half)
    }

    /// Whether a monster with its feet at `eyes` sees the feet `at` (Phase 8 Task 18): whether the
    /// level's navmesh lets a body walk that straight line ([`crate::nav::NavValidator::line_of_sight`],
    /// stricter than sight, registered); always without a navmesh.
    pub fn sees(&self, eyes: Vec3, at: Vec3) -> bool {
        self.view.nav().line_of_sight(eyes, at)
    }

    /// The NPC family of `template` (`npc_stat.family_type`, else the template's), if known.
    pub fn family(&self, template: NpcId) -> Option<i32> {
        let content = self.view.content();
        content
            .npc_stats
            .get(template)
            .and_then(|stat| stat.family_type)
            .map(|family| family.value)
            .or_else(|| content.npcs.template(template).map(|t| t.family_type))
    }

    /// The combat values of `template`: its stat row's and the skills of its swings.
    pub fn combat(&self, template: NpcId) -> NpcCombat<'a> {
        let Some(stat) = self.view.content().npc_stats.get(template) else {
            return NpcCombat::default();
        };
        let attack_interval_ms = stat
            .attack_delay
            .map(|delay| f64::from(delay.value.0).round())
            .filter(|ms| ms.is_finite() && *ms >= 1.0)
            .map(|ms| {
                #[expect(
                    clippy::cast_possible_truncation,
                    clippy::cast_sign_loss,
                    reason = "integral, at least 1 and clamped to the u32 range"
                )]
                let whole = ms.min(f64::from(u32::MAX)) as u32;
                whole
            });
        NpcCombat {
            attack_interval_ms,
            skills: skills_of(self.view.content(), template),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_content::EnumBehaviorType;

    fn trigger(tag: &str, scan_type: EnumScanType) -> AggroTrigger {
        AggroTrigger {
            distance_cm: 500.0,
            actor_tag: tag.to_owned(),
            scan_type,
            line_of_sight: false,
            to: EnumBehaviorType::AttackMelee,
        }
    }

    #[test]
    fn the_tag_decides_sight_or_attackers() {
        for scan in [
            EnumScanType::Tag,
            EnumScanType::TagDusman,
            EnumScanType::Dusman,
        ] {
            assert!(takes_on_sight(&trigger(PLAYER_TAG, scan)), "{scan:?}");
            assert!(!answers_attacks(&trigger(PLAYER_TAG, scan)), "{scan:?}");
            assert!(
                answers_attacks(&trigger(ATTACKING_PAWN_TAG, scan)),
                "{scan:?}"
            );
            assert!(
                !takes_on_sight(&trigger(ATTACKING_PAWN_TAG, scan)),
                "{scan:?}"
            );
        }
        for scan in [EnumScanType::Dost, EnumScanType::TagDost] {
            assert!(!takes_on_sight(&trigger(PLAYER_TAG, scan)), "{scan:?}");
            assert!(
                !answers_attacks(&trigger(ATTACKING_PAWN_TAG, scan)),
                "{scan:?}"
            );
        }
        assert!(!takes_on_sight(&trigger("None", EnumScanType::Dusman)));
        assert!(!answers_attacks(&trigger("None", EnumScanType::Tag)));
    }

    #[test]
    fn only_family_180_waits_for_the_zone_flag() {
        assert_eq!(
            hostile_to_players(Some(ZONE_GATED_FAMILY)),
            facts::TCP_ZONE_INFO_NPC_FAMILY180_HOSTILE
        );
        for family in [None, Some(0), Some(23), Some(181), Some(252)] {
            assert!(hostile_to_players(family), "{family:?}");
        }
    }
}
