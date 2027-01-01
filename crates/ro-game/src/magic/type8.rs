//! Effect type 8: teleport skills (plan Phase 3 Task 31; `magst` §3.8; K113 Q7, K138, K141).
//!
//! **The server computes every destination** (peer pass 509d264f): `MMO_Native_Player.Warp` and
//! `GetWarpLocationEvent` are Blueprint events on the 0-script stub `0x1416C3720`, there is no
//! `warp_type` branch on the client, and the client only applies the position the server sends.
//! Rise's `warp_type` decides the arm (`tables/magic_type_8.md` §4.2), never KO's number:
//!
//! | `warp_type` | Rise meaning | built as |
//! |---|---|---|
//! | 1 | to the chosen resurrection point, else the town (`Escape`, K242 (4)) | Task 26's town return: its reason 2 refuses (damage taken; damage dealt does not, P9-150), then the Phase 2 town landing ([`Effect::TownReturn`]) |
//! | 20 | 20 m forward (`Blink` of the mount race) | the row's distance (metres) along the caster's facing, or toward the request's point; never farther |
//! | 25 | the caster jumps to a friend (`Friend Teleport Scroll`) | to the target's position |
//! | 26 | swap places with the target (`Swap`; KO's 26 is a blink) | each to the other's position |
//! | 30 | step back (`Stepback`; KO's 30 is a rush) | the row's distance against the facing |
//!
//! **The party warps** (Phase 6 Task 7b, K281 (2); [`super::party`]): 12 `Teleport` brings the member it
//! names to the caster ("from any distance": of this instance); 15 and the party moral of 25 (`Blink`,
//! "Teleports to a nearby party member") take the caster to a member within the row's `Radius` in metres
//! (25 or 35, `guessed`); the party moral of 26 (`Swap`) swaps with such a member; the party moral of 1
//! (`Recall`, "Summon all party members from any distance to the gate you've chosen") sends every other
//! member of this instance to the caster's resurrection point (each by its own town return, whose windows
//! it judges for itself; the caster stays, `guessed`), and every such member's assistant stops first (F 14968,
//! [`Effect::Recalled`]); 35 (the `Summoning Scroll`) brings every other
//! member to the caster. 59 (an event jump) waits for its event. **Taken from HDKO** (`ME:6938-7120`): a dead
//! target is not warped, and a destination from the client is bounded (`ME:4196-4204`, `ME:7503`).
//! A player's forward or backward destination lies on the layer nearest its feet there, within the
//! warp's distance of them, else the warp is refused before anything is charged (K306,
//! `ro_content::GroundGrids::player_stepped`, `grounded_step`; the cast's gate 14b; guessed: the reach
//! bound); a monster's is grounded by the NPC movement hook. A player lands through
//! [`teleport_within_zone`] (the speed anchor re-seeded, the open cast closed, s2c 0x05 with
//! [`TeleportKind::Skill`]); a monster through the NPC movement hook ([`Effect::PlaceNpc`]). A target
//! is always of the caster's instance, so no warp crosses a zone (`Transfer` is not needed). In a level
//! without teleport skills (Narun Tower) warps 1 and 25 are refused ([`EffectRefusal::TeleportOff`]).
//! The client's `BlinkStart` (`0x14577BF80`) is its own blink state and animation.

use glam::Vec3;
use ro_content::{MagicType8, MsKey};
use ro_protocol::enums::SkillMoral;

use super::cast::{CastPlan, Caster, Resolved};
use super::landing::{EffectRefusal, LandingInputs};
use super::unbuilt::Unbuilt;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::movement::Placement;
use crate::teleport::town::{self, TownPoint};
use crate::teleport::{TeleportKind, teleport_within_zone};
use crate::unit::{Life, UnitRef};

/// `warp_type` 1: to the resurrection point.
pub const WARP_RESURRECTION_POINT: i32 = 1;
/// `warp_type` 12: bring a party member.
pub const WARP_BRING_MEMBER: i32 = 12;
/// `warp_type` 15: jump to a nearby party member.
pub const WARP_TO_NEAR_MEMBER: i32 = 15;
/// `warp_type` 20: forward.
pub const WARP_FORWARD: i32 = 20;
/// `warp_type` 25: the caster jumps to a friend.
pub const WARP_TO_FRIEND: i32 = 25;
/// `warp_type` 26: swap places with the target.
pub const WARP_SWAP: i32 = 26;
/// `warp_type` 30: step back.
pub const WARP_STEP_BACK: i32 = 30;
/// `warp_type` 35: bring the whole party.
pub const WARP_BRING_PARTY: i32 = 35;
/// `warp_type` 59: an event jump.
pub const WARP_EVENT_JUMP: i32 = 59;

/// Centimetres per metre (`RawWarpDistance` is metres by `Blink`'s "20m forward").
const CM_PER_M: f32 = 100.0;

/// A warp this server executes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Warp {
    /// 12: the member comes to the caster (`Teleport`).
    BringMember,
    /// 15, and 25 with a party moral: to a member nearby (`Blink`).
    ToMember,
    /// 26 with a party moral: swap with a member nearby (`Swap`).
    SwapMember,
    /// 1 with a party moral: every other member to the caster's resurrection point (`Recall`).
    RecallParty,
    /// 35: every other member to the caster (`Summoning Scroll`).
    BringParty,
    /// 1: to the resurrection point.
    ResurrectionPoint,
    /// 20: forward.
    Forward,
    /// 25: to the friend.
    ToFriend,
    /// 26: swap with the target.
    Swap,
    /// 30: step back.
    StepBack,
}

/// Whether `magic` is a Summoning Scroll: warp 35, every other party member to the caster ([`Warp::BringParty`]).
/// Titan's Arena allows it where its other teleports are off (F20957 rule 9).
pub(crate) fn is_party_summon(magic: &ro_content::MagicDef) -> bool {
    matches!(&magic.first, Some(ro_content::MagicEffect::Warp(row))
        if Warp::of(row, magic.base.target) == Ok(Warp::BringParty))
}

/// Whether `moral` names a party.
pub(super) fn is_party(moral: SkillMoral) -> bool {
    matches!(moral, SkillMoral::MoralParty | SkillMoral::MoralPartyAll)
}

impl Warp {
    /// The warp of `row` on a skill of `moral` (module documentation).
    ///
    /// # Errors
    /// Why the row is not executed.
    pub fn of(row: &MagicType8, moral: SkillMoral) -> Result<Self, Unbuilt> {
        match row.warp_type {
            WARP_BRING_MEMBER => Ok(Self::BringMember),
            WARP_TO_NEAR_MEMBER => Ok(Self::ToMember),
            WARP_BRING_PARTY => Ok(Self::BringParty),
            WARP_EVENT_JUMP => Err(Unbuilt::EventWarp),
            WARP_RESURRECTION_POINT if is_party(moral) => Ok(Self::RecallParty),
            WARP_TO_FRIEND if is_party(moral) => Ok(Self::ToMember),
            WARP_SWAP if is_party(moral) => Ok(Self::SwapMember),
            WARP_RESURRECTION_POINT => Ok(Self::ResurrectionPoint),
            WARP_FORWARD => Ok(Self::Forward),
            WARP_TO_FRIEND => Ok(Self::ToFriend),
            WARP_SWAP => Ok(Self::Swap),
            WARP_STEP_BACK => Ok(Self::StepBack),
            _ => Err(Unbuilt::WarpKind),
        }
    }

    /// Whether the warp takes its caster away from where it stands: what a level with
    /// `isTeleportSkill` off forbids (Phase 5 Task 5c). A blink, a step back and a swap stay within a
    /// fight and are allowed (guessed: the setting's name is all that is known). The party warps (Phase 6
    /// Task 7b) are judged as their single kinds: to a member as to a friend, a swap with a member as a
    /// swap; a member brought, `Recall` and the `Summoning Scroll` move a player from elsewhere (guessed).
    fn leaves_the_place(self) -> bool {
        match self {
            Self::ResurrectionPoint
            | Self::ToFriend
            | Self::ToMember
            | Self::BringMember
            | Self::RecallParty
            | Self::BringParty => true,
            Self::Forward | Self::Swap | Self::StepBack | Self::SwapMember => false,
        }
    }

    /// Whether the warp joins its caster to another player, or brings one: Friend Teleport and the summons,
    /// which an event zone refuses (K350).
    fn reaches_another_player(self) -> bool {
        match self {
            Self::ToFriend
            | Self::ToMember
            | Self::BringMember
            | Self::RecallParty
            | Self::BringParty => true,
            Self::ResurrectionPoint
            | Self::Forward
            | Self::Swap
            | Self::StepBack
            | Self::SwapMember => false,
        }
    }
}

/// Whether the instance runs a special event zone (`zone_definition.is_event_zone`): Friend Teleport and the
/// summons are refused there and nowhere else (K350, the user's official play; the flag as the switch is
/// guessed).
fn in_event_zone(view: &InstanceView<'_>) -> bool {
    view.zone().is_some_and(|zone| zone.is_event_zone)
}

/// Whether the level the instance serves allows teleport skills
/// (`content.map_level_setting.is_teleport_skill`): its zone net's level, else its zone's default level
/// ([`InstanceView::level_path`]; a zone may serve a level that is not its default, zone 18000's `L_SnowBall`).
fn level_allows(view: &InstanceView<'_>) -> bool {
    let content = view.content();
    view.level_path()
        .is_none_or(|path| content.level_rules.allows_teleport_skills(path))
}

/// The unit vector of a facing `yaw_deg` on the ground plane (the AI's `atan2(y, x)` convention).
pub fn facing(yaw_deg: f32) -> Vec3 {
    let yaw = yaw_deg.to_radians();
    Vec3::new(yaw.cos(), yaw.sin(), 0.0)
}

/// The point `distance_cm` from `from` along the ground direction toward `toward` when it names one,
/// else along `yaw_deg`; the height stays. The destination never lies farther than `distance_cm`:
/// a client's point only gives the direction (R-PROTO-7).
pub fn forward_point(from: Vec3, yaw_deg: f32, toward: Option<Vec3>, distance_cm: f32) -> Vec3 {
    let way = toward
        .map(|point| (point - from).truncate().extend(0.0))
        .filter(|way| way.length_squared() > 0.0 && way.is_finite())
        .map_or_else(|| facing(yaw_deg), Vec3::normalize);
    from + way * distance_cm
}

/// The effects that place `unit` at `at`, a location at `source`'s height (the unit whose place it
/// takes, or itself): a player through [`teleport_within_zone`] at apply ([`Effect::PlacePlayer`]),
/// a monster through the NPC movement hook; both judge the unit's life again at apply (final review
/// A M-1). Each lands on the surface `source` stands on: a location is the unit's own half height
/// above it ([`InstanceView::half_height_cm`]), which a monster and a player do not share.
pub(super) fn place(
    view: &InstanceView<'_>,
    unit: UnitRef,
    at: Vec3,
    source: UnitRef,
) -> Vec<Effect> {
    let feet = at - Vec3::Z * view.half_height_cm(source);
    match unit {
        UnitRef::Npc(npc) => vec![Effect::PlaceNpc { npc, feet }],
        // A player takes another player's (or its own) height as it is.
        UnitRef::Player(player) if matches!(source, UnitRef::Player(_)) => {
            vec![Effect::PlacePlayer { player, at }]
        }
        UnitRef::Player(player) => vec![Effect::PlacePlayer {
            player,
            at: feet + Vec3::Z * view.half_height_cm(unit),
        }],
        UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => {
            Vec::new()
        }
    }
}

/// The same-zone teleport of a type-8 placement of `unit` at `at` at `now` (apply of
/// [`Effect::PlacePlayer`]).
pub fn teleport_effects(unit: UnitRef, at: Vec3, now: std::time::Instant) -> Vec<Effect> {
    teleport_within_zone(unit, Placement::at(at), TeleportKind::Skill, now)
}

/// Where a step of `who` from `from` to `to` lands (K306): a forward or backward warp, a dash
/// ([`super::type18`]) or a portal's exit. A player stands on the layer under `to` nearest to its
/// feet, within `reach_cm` of them (`GroundGrids::player_stepped`; the reach is the step's own
/// length, guessed); none there is no destination, never a fall into a deeper floor. Any other unit
/// keeps `to`: the NPC movement hook puts it on the ground ([`Effect::PlaceNpc`]).
///
/// # Errors
/// [`EffectRefusal::NoDestination`]: no layer within the reach under `to` in a level with ground
/// data.
pub(super) fn grounded_step(
    view: &InstanceView<'_>,
    who: UnitRef,
    from: Vec3,
    to: Vec3,
    reach_cm: f32,
) -> Result<Vec3, EffectRefusal> {
    if !matches!(who, UnitRef::Player(_)) {
        return Ok(to);
    }
    let feet = from.z - view.half_height_cm(who);
    view.content()
        .ground
        .player_stepped(view.level_path(), to, feet, reach_cm)
        .ok_or(EffectRefusal::NoDestination)
}

/// The end of the forward or backward warp `warp` of `row` cast by `caster` (toward `point` when
/// the request named one): the row's distance along the facing, or against it, on the ground
/// ([`grounded_step`]). The cast's gate 14b asks it before anything is charged; the landing again.
///
/// # Errors
/// [`EffectRefusal::NoDestination`]: a distance that is not positive, or no ground there.
pub(super) fn step_end(
    view: &InstanceView<'_>,
    caster: &Caster<'_>,
    warp: Warp,
    row: &MagicType8,
    point: Option<Vec3>,
) -> Result<Vec3, EffectRefusal> {
    let distance = distance_cm(row).ok_or(EffectRefusal::NoDestination)?;
    let from = caster.unit.position;
    let to = if warp == Warp::Forward {
        forward_point(from, caster.unit.yaw_deg, point, distance)
    } else {
        from - facing(caster.unit.yaw_deg) * distance
    };
    grounded_step(view, caster.who, from, to, distance)
}

/// The distance of `row` in cm; `None` when it is not positive.
pub(super) fn distance_cm(row: &MagicType8) -> Option<f32> {
    // A stored distance is far below 2^24: exact in f32.
    #[expect(
        clippy::cast_precision_loss,
        reason = "a warp distance of the content is far below 2^24"
    )]
    let metres = row.distance.0 as f32;
    (metres > 0.0).then_some(metres * CM_PER_M)
}

/// The effects of the type-8 row `row` of the cast `plan` (module documentation).
///
/// # Errors
/// [`EffectRefusal`]: a dead or missing target, a town return inside its reason 2 window, no
/// destination, or a row this server does not execute.
pub fn effects(
    inputs: &LandingInputs<'_, '_>,
    moral: SkillMoral,
    row: &MagicType8,
    plan: &CastPlan,
) -> Result<Vec<Effect>, EffectRefusal> {
    let warp = Warp::of(row, moral).map_err(EffectRefusal::NotBuilt)?;
    let caster = inputs.caster;
    let view = inputs.view;
    if warp.leaves_the_place() && !level_allows(view) {
        return Err(EffectRefusal::TeleportOff);
    }
    if warp.reaches_another_player() && in_event_zone(view) {
        return Err(EffectRefusal::TeleportOff);
    }
    let from = caster.unit.position;
    let target = match plan.target {
        Resolved::Single(unit) if unit != caster.who => Some(unit),
        _ => None,
    };
    match warp {
        Warp::ResurrectionPoint => resurrection_point(inputs),
        Warp::Forward | Warp::StepBack => {
            let to = step_end(view, caster, warp, row, plan.point)?;
            Ok(place(view, caster.who, to, caster.who))
        }
        Warp::ToFriend | Warp::Swap | Warp::ToMember | Warp::SwapMember => {
            let target = target.ok_or(EffectRefusal::TargetGone)?;
            let other = view.unit(target).ok_or(EffectRefusal::TargetGone)?;
            if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
                return Err(EffectRefusal::TargetDead);
            }
            // A member "nearby" (gate 10 judged it before the charge; the member may have moved since).
            if matches!(warp, Warp::ToMember | Warp::SwapMember)
                && distance_cm(row).is_some_and(|reach| from.distance(other.position) > reach)
            {
                return Err(EffectRefusal::NoDestination);
            }
            let mut out = place(view, caster.who, other.position, target);
            if matches!(warp, Warp::Swap | Warp::SwapMember) {
                out.extend(place(view, target, from, caster.who));
            }
            Ok(out)
        }
        Warp::BringMember => {
            let target = target.ok_or(EffectRefusal::TargetGone)?;
            let other = view.unit(target).ok_or(EffectRefusal::TargetGone)?;
            if matches!(other.life, Life::Dead { .. }) || other.health <= 0 {
                return Err(EffectRefusal::TargetDead);
            }
            Ok(place(view, target, from, caster.who))
        }
        Warp::RecallParty => {
            let members = super::party::others(caster, None, view);
            if members.is_empty() {
                return Err(EffectRefusal::TargetGone);
            }
            let points = town_points(caster, view, inputs.now)?;
            // F 14968: every member's assistant stops, before its own town return, which may still refuse it
            // (the stop counts on the cast, not on the landing: `guessed`). The caster stays, and so does its
            // assistant (`guessed`).
            Ok(members
                .into_iter()
                .flat_map(|unit| {
                    let stop = match unit {
                        UnitRef::Player(player) => Some(Effect::Recalled { player }),
                        _ => None,
                    };
                    stop.into_iter().chain(std::iter::once(Effect::TownReturn {
                        unit,
                        points: points.clone(),
                        at: inputs.now,
                    }))
                })
                .collect())
        }
        Warp::BringParty => {
            let members = super::party::others(caster, None, view);
            if members.is_empty() {
                return Err(EffectRefusal::TargetGone);
            }
            Ok(members
                .into_iter()
                .flat_map(|unit| place(view, unit, from, caster.who))
                .collect())
        }
    }
}

/// Warp 1: Task 26's town return for the caster (its reason 2 refuses the skill; the landing
/// is drawn at apply among the nation's town points, `Effect::TownReturn`).
fn resurrection_point(inputs: &LandingInputs<'_, '_>) -> Result<Vec<Effect>, EffectRefusal> {
    Ok(vec![Effect::TownReturn {
        unit: inputs.caster.who,
        points: town_points(inputs.caster, inputs.view, inputs.now)?,
        at: inputs.now,
    }])
}

/// The town points `caster` may be warped to at `now`, or why not: the town return's reason 2,
/// or no point of its nation in this level. The point it chose goes before the town; one in another
/// zone is not reached yet and gives the town (open until the request that sets it is known). The cast's gate 9c asks it before anything is charged.
pub(super) fn town_points(
    caster: &Caster<'_>,
    view: &InstanceView<'_>,
    now: std::time::Instant,
) -> Result<Vec<TownPoint>, EffectRefusal> {
    let UnitRef::Player(id) = caster.who else {
        return Err(EffectRefusal::NoDestination);
    };
    let placed = view.player(id).ok_or(EffectRefusal::TargetGone)?;
    let content = view.content();
    let window = std::time::Duration::from_millis(u64::from(
        content.mechanics.ms(MsKey::CombatRecentDamageWindowMs),
    ));
    // Damage the caster dealt refuses nothing (P9-150): only damage taken or a return starts the window.
    if town::reason_two_left(placed, window, now).is_some() {
        return Err(EffectRefusal::TownWindow);
    }
    // The level the instance runs, an event or rotation level too (Phase 4 audit C-7).
    let points: Vec<TownPoint> = view
        .level_path()
        .map(|path| {
            let nation = placed.player.nation;
            // The chosen point (K242 (4)), where this level has it; else the town.
            // K306: a point without ground under it is no destination.
            let chosen = placed
                .player
                .resurrection_gate_name
                .as_deref()
                .map(|gate| {
                    crate::teleport::floor::landing_disks(
                        content.zones.gate_arrival_points(path, nation, gate),
                        content,
                    )
                })
                .filter(|points| !points.is_empty());
            chosen.unwrap_or_else(|| {
                crate::teleport::floor::landing_disks(
                    // K343: below the castle town's level cap, the nation's camp.
                    content
                        .zones
                        .town_points_at(path, nation, placed.player.level),
                    content,
                )
            })
        })
        .unwrap_or_default();
    if points.is_empty() {
        return Err(EffectRefusal::NoDestination);
    }
    Ok(points)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_forward_point_never_lies_beyond_the_distance() {
        let from = Vec3::new(100.0, 200.0, 50.0);
        let far = Some(Vec3::new(100.0 + 100_000.0, 200.0, 900.0));
        let to = forward_point(from, 90.0, far, 2000.0);
        assert_eq!(
            to,
            Vec3::new(2100.0, 200.0, 50.0),
            "toward the point, bounded"
        );
        let by_yaw = forward_point(from, 0.0, None, 2000.0);
        assert!((by_yaw - Vec3::new(2100.0, 200.0, 50.0)).length() < 1e-3);
        let same = forward_point(from, 0.0, Some(from), 2000.0);
        assert!(
            (same - by_yaw).length() < 1e-3,
            "a point on the caster: the facing"
        );
    }
}
