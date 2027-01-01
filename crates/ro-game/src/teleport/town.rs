//! The town return (plan Phase 2 Task 25; R-12; K113 Q7, K122, K126).
//!
//! **Request.** The client sends c2s 0x05/0x01 `town_return_request` with an empty body. In the
//! captures the official server answered it 25–67 ms later with the s2c 0x05 self transform,
//! selector 3, at a spot within the RandomRadius of the nation's town point. That was 3 of 3:
//! official session 2 Lunaskar (twice) and the 2026-12-04 Dorion capture. The UDP RPC
//! `CharacterHelperComponent_C.TownForce`, the assistant's forced return (sent once, at a death, without
//! effect; G-P4-197), is served as this town return with every check below (K385 section F, controller ruling,
//! `guessed`; `Instance::helper_town_force`).
//!
//! **Checks (compute), in this order:**
//! 0. Dead (Phase 3 Task 26, G-Q-71). A dead player has no town return but its revive
//!    ([`crate::death::revive`]): the request is dropped with one Low `UnexpectedMessage` (the dead
//!    dialog offers no town button; guessed, registered).
//! 0b. Frozen (G-P3-23, K183). While a stun or a freeze holds the player
//!    ([`crate::unit::Unit::is_frozen`]), the request gets s2c 0x38 [`RejectReason::Frozen`]
//!    ("[Err-13]", our code; guessed, registered: no official refusal of a frozen player's return
//!    was captured). Apply checks it again, for a stun that landed earlier in the same pass.
//! 0c. A teleport punishment (kind 9, or 24; Phase 8 Task 19): s2c 0x38 [`RejectReason::Blocked`] as under
//!    `TP Block`, and the client's line of the punishment ([`punished`]). Apply asks again.
//! 1. HP. Below half the maximum, the request gets s2c 0x38 reason 1 with the HP's share of the maximum
//!    as its value, also while a window of check 2 runs. Observed: the official recording of
//!    2026-12-22, 16 refusals at 439 (value 0.494) and 428 of 888 HP (0.482), 7 of them 0.7 to 2.6 s
//!    after a hit, while 525 and 496 of 888 HP in the same fight got reason 2. That the limit is one half
//!    lies between 0.494 and 0.559 (KO 2369's value). That the HP also goes before the re-use window
//!    alone is guessed: the two windows are one check.
//! 2. Reason 2: the re-use window and damage taken. A request within [`TOWN_RETURN_WINDOW`] (3.0 s)
//!    of the player's last town return, or within `CombatRecentDamageWindowMs` (3.0 s, the client's
//!    threshold 0x14BEEB554) of the last damage it took, gets s2c 0x38 [`RejectReason::Cooldown`]
//!    (reason 2) with the seconds left of the later window as its value, and no violation. Observed:
//!    the session-3 proxy capture of 2026-12-10 22:05 (frames 193097 → 193109: 0.229 s after an
//!    accepted return, reason 2 with 2.77) and the official session 2026-12-12
//!    (`official-session-mining.md` §10: five refusals, each value the seconds left of a window
//!    started by the damage taken at 1106.918 or by the accepted return at 1109.985). It replaces
//!    Task 25's guessed 1.2 s throttle, which dropped the request without an answer.
//!    Only damage **taken** starts the window (P9-150): the player's own attacks and casts do not.
//!    Observed: the official 17.0.1 session of 2026-12-25 18:33 (`docs/phase-9/re-official-1701-zone-decode.md`,
//!    `re-official-1701-session-decode-all.md`)
//!    accepted a town return (`TeleportUserSucces`, empty `TeleportError`) right after the player
//!    attacked a monster that had not hit it; returns are refused only once the player was hit. A
//!    damage taken is the last-damage stamp of `combat::hp_change` (ported from the client body): any
//!    non-zero damage that reaches the player's HP change, from a monster, a player or an over-time
//!    tick; a miss (no HP change) starts nothing.
//! 3. Reason 3 ([`RejectReason::RecentDamageDealt`]) is not sent for a town return: damage dealt
//!    alone does not refuse it (P9-150, above). The gate's `held_back` still uses it (guessed, its
//!    own register row).
//! 4. Destination. The town points of the player's nation in the instance's level
//!    ([`ro_content::ZoneTable::town_points`]). If there is none, s2c 0x38 carries
//!    [`RejectReason::NoTownPoint`].
//!
//! The teleport block (`Client_TeleportBlockStatusRep`) is pushed only with `TP Block` (kind 218,
//! `crate::instance::buffs`, P9-152) and a teleport punishment's start and end (K365 (4),
//! `crate::instance::punished`): the official server sent it in none of the sessions, the 2026-12-12 one
//! with combat, a death and five refused town returns included, so combat does not set it (guessed: no
//! other trigger is observed).
//!
//! **Windows per entry.** The re-use window and the damage clocks live with the player's entry in
//! the instance: a zone transfer or a channel change starts them again (guessed, G-Q-71; whether the
//! official server carries them across a transfer is not observed).
//!
//! **Landing (apply).** The instance's injected RNG (R-ARCH-8) draws one of the points
//! ([`choose_point`]) and a spot within its RandomRadius ([`random_point_within`]), both K122 G1/G2,
//! guessed. The spot is put on the ground of the level (K306, `ro_content::GroundGrids::player_landing`,
//! `docs/phase-4/ground-height.md` section 9): the layer under it nearest to the point's own ground,
//! the player's 95 cm above it, or the point's own ground when the spot has no layer within the
//! point's radius of it; the official landings were 0.5–1 m below the point's height, a ground
//! projection. A town point without ground under it in a level with a grid is no destination
//! ([`TownPoint::on_ground`]). The player faces a random whole degree there ([`random_yaw`]; observed on every official landing with the
//! town selector, revives included) and is teleported with [`teleport_within_zone`] ([`TeleportKind::Town`]).

use crate::buff::BuffType;
use crate::effect::Effect;
use crate::event::castle_war::war::{CastleWarView, SideClan};
use crate::instance::{Instance, InstancePlayer};
use crate::nav::{NavValidator, onto_mesh};
use crate::player::Player;
use crate::teleport::{RejectReason, TeleportKind, floor, random_yaw, teleport_within_zone};
use crate::unit::UnitRef;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use glam::Vec3;
use ro_content::ground::PLAYER_HALF_HEIGHT_CM;
use ro_content::placement::{choose_point, random_point_within};
use ro_content::{Content, GroundGrids, MsKey, Nation, StartPoint};
use ro_protocol::{TcpMessage, facts};
use ro_util::ZoneId;
use std::time::{Duration, Instant};

use crate::movement::Placement;

/// A non-negative `i64` fact in milliseconds; out of range fails the build.
const fn fact_ms(value: i64) -> u64 {
    assert!(value >= 0, "fact out of u64 range");
    value.unsigned_abs()
}

/// The town return's re-use window: a request within it of the player's last town return is
/// refused with [`RejectReason::Cooldown`] and the time left (fact
/// `tcp.teleport.town_return_window_ms`, observed; `docs/phase-2/guessed-values.md`, resolved).
pub const TOWN_RETURN_WINDOW: Duration =
    Duration::from_millis(fact_ms(facts::TCP_TELEPORT_TOWN_RETURN_WINDOW_MS));

/// A town point a return may land at: its centre and its RandomRadius.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TownPoint {
    /// The point's location, cm.
    pub center: Vec3,
    /// `RandomRadius`, cm.
    pub radius_cm: f32,
}

impl TownPoint {
    /// The points of `starts` a player can land on (K306): each start point with ground under its
    /// own centre in its level ([`GroundGrids::player_placed`]); a point over no ground of a level
    /// with a grid is dropped (build 2026-12-17: two `TarronCamp` points of
    /// `L_IsleOfConquest_Revize` and three copied points of `L_SevenFold` lie outside their grids).
    pub fn on_ground<'a>(
        ground: &GroundGrids,
        starts: impl IntoIterator<Item = &'a StartPoint>,
    ) -> Vec<Self> {
        starts
            .into_iter()
            .filter(|p| {
                let on = ground
                    .player_placed(Some(&p.level_path), p.location_cm)
                    .is_some();
                if !on {
                    tracing::debug!(
                        level = %p.level_path,
                        point = %p.actor_name,
                        "a point without ground under it is no destination"
                    );
                }
                on
            })
            .map(|p| Self {
                center: p.location_cm,
                radius_cm: p.random_radius_cm,
            })
            .collect()
    }

    /// A spot for one arrival in `level`: one of `points` at random, then a random spot within its
    /// radius, moved across onto the level's navmesh `nav` when it lies beside it (Phase 8 Task 18,
    /// [`crate::nav::onto_mesh`], the feet a player's half height below the point), then put on the
    /// level's ground ([`GroundGrids::player_landing`], K306). `None` if there is no point, or the
    /// drawn point has no ground under it.
    pub fn draw(
        points: &[Self],
        ground: &GroundGrids,
        level: Option<&str>,
        nav: &dyn NavValidator,
        rng: &mut impl rand::Rng,
    ) -> Option<Vec3> {
        let point = choose_point(points, rng)?;
        let spot = random_point_within(point.center, point.radius_cm, rng);
        let spot = onto_mesh(nav, spot, spot.z - PLAYER_HALF_HEIGHT_CM);
        ground.player_landing(level, point.center, point.radius_cm, spot)
    }

    /// [`Self::draw`] with the way the player faces there: the landing of a town return and of a town revive.
    pub fn draw_landing(
        points: &[Self],
        ground: &GroundGrids,
        level: Option<&str>,
        nav: &dyn NavValidator,
        rng: &mut impl rand::Rng,
    ) -> Option<Placement> {
        let position = Self::draw(points, ground, level, nav, rng)?;
        Some(Placement {
            position,
            yaw_deg: Some(random_yaw(rng)),
        })
    }
}

/// The time left of the re-use window at `now`, if a town return at `now` falls within
/// [`TOWN_RETURN_WINDOW`] of the last one. Compute checks it first; apply checks it again, because
/// two requests of one tick both pass compute.
pub(crate) fn window_left(last_return_at: Option<Instant>, now: Instant) -> Option<Duration> {
    recent_left(last_return_at, TOWN_RETURN_WINDOW, now)
}

/// The time left at `now` of a `window` that started at `since`, if it still runs.
pub(crate) fn recent_left(
    since: Option<Instant>,
    window: Duration,
    now: Instant,
) -> Option<Duration> {
    let elapsed = now.saturating_duration_since(since?);
    (elapsed < window).then(|| window.saturating_sub(elapsed))
}

/// The time left of reason 2's window at `now`: the later of the re-use window
/// ([`window_left`]) and the window of the last damage the player took (`window` long).
pub(crate) fn reason_two_left(
    placed: &InstancePlayer,
    window: Duration,
    now: Instant,
) -> Option<Duration> {
    let reuse = window_left(placed.last_town_return_at(), now);
    let taken = recent_left(placed.player.unit.combat.last_damage_taken_at, window, now);
    reuse.max(taken)
}

/// The s2c 0x38 that refuses a town return within reason 2's window: reason 2 with the seconds
/// left (the official answer, frames 193097 → 193109 of the 22:05 capture; official session
/// 2026-12-12 §10).
pub(crate) fn window_refusal(player: &Player, left: Duration) -> TcpMessage {
    TcpMessage::TownTeleportReject(
        player.town_teleport_reject(RejectReason::Cooldown, left.as_secs_f32()),
    )
}

/// The s2c 0x38 that refuses a town return below half the maximum HP: reason 1 with the HP's share of
/// the maximum (module check 1). `None`: the player has enough HP.
pub(crate) fn low_health_refusal(player: &Player) -> Option<TcpMessage> {
    let (health, max_health) = (player.unit.health, player.unit.max_health);
    if i64::from(health).saturating_mul(2) >= i64::from(max_health) {
        return None;
    }
    #[expect(
        clippy::cast_precision_loss,
        reason = "the recorded values are the quotient of the two HP in f32; HP is far below 2^24"
    )]
    let share = health as f32 / max_health as f32;
    Some(TcpMessage::TownTeleportReject(
        player.town_teleport_reject(RejectReason::HpTooLow, share),
    ))
}

/// The s2c 0x38 that refuses a gate within the window of the last damage the player dealt
/// ([`held_back`]): reason 3 with the seconds left (guessed, G-P3-90; a town return never sends it,
/// P9-150).
pub(crate) fn dealt_refusal(player: &Player, left: Duration) -> TcpMessage {
    TcpMessage::TownTeleportReject(
        player.town_teleport_reject(RejectReason::RecentDamageDealt, left.as_secs_f32()),
    )
}

/// The s2c 0x38 that refuses a town return while a stun or a freeze holds the player:
/// [`RejectReason::Frozen`] (guessed, G-P3-23); the value is not shown.
pub(crate) fn frozen_refusal(player: &Player) -> TcpMessage {
    TcpMessage::TownTeleportReject(player.town_teleport_reject(RejectReason::Frozen, 0.0))
}

/// The s2c 0x38 that refuses a town return or a gate while a teleport block holds the player:
/// [`RejectReason::Blocked`] (guessed); the value is not shown.
pub(crate) fn blocked_refusal(player: &Player) -> TcpMessage {
    TcpMessage::TownTeleportReject(player.town_teleport_reject(RejectReason::Blocked, 0.0))
}

/// Compute: whether a teleport punishment (kind 9, or 24; Phase 8 Task 19, [`crate::punished_action`]) keeps
/// the player `unit` from a town return or a gate now. It gets s2c 0x38 [`RejectReason::Blocked`], as under
/// `TP Block`, and the client's line of the punishment. In memory (K171); apply asks again.
pub(crate) fn punished(
    instance: &Instance,
    player: &Player,
    unit: UnitRef,
    out: &mut Vec<Effect>,
) -> bool {
    use crate::punished_action::PunishedAction;
    let UnitRef::Player(id) = unit else {
        return false;
    };
    if !instance.forbids_action(id, PunishedAction::Teleport) {
        return false;
    }
    tracing::debug!(
        character_id = player.character.0,
        "teleport refused: a teleport punishment holds the player"
    );
    out.push(Effect::SendTcp {
        unit,
        msg: blocked_refusal(player),
    });
    out.push(Effect::PunishedNotice {
        player: id,
        action: PunishedAction::Teleport,
    });
    true
}

/// The s2c 0x38 that keeps `player` from using a gate at `now`, by the town return's checks 0b, 2 and 3: a
/// stun or a freeze, damage taken, damage dealt within `window` (`guessed`, registered: no refused gate of
/// a fighting player was captured). `None`: nothing holds it back.
pub(crate) fn held_back(player: &Player, window: Duration, now: Instant) -> Option<TcpMessage> {
    if player.unit.is_frozen(now) {
        return Some(frozen_refusal(player));
    }
    if player.unit.holds_buff(BuffType::NO_TELEPORT, now) {
        return Some(blocked_refusal(player));
    }
    let combat = &player.unit.combat;
    let taken = recent_left(combat.last_damage_taken_at, window, now);
    let dealt = recent_left(combat.last_damage_dealt_at, window, now);
    taken
        .map(|left| window_refusal(player, left))
        .or_else(|| dealt.map(|left| dealt_refusal(player, left)))
}

/// The window of [`held_back`] and of the town return's reason 2 (damage taken).
pub(crate) fn combat_window(content: &Content) -> Duration {
    let window = content.mechanics.ms(MsKey::CombatRecentDamageWindowMs);
    Duration::from_millis(u64::from(window))
}

/// The town points of `player`'s nation and level in the instance's level that have ground under them
/// ([`TownPoint::on_ground`]; empty without a zone or a point): below the castle town's `PlayerLevelCap` the
/// nation's camp (K343, `ZoneTable::town_points_at`).
///
/// In the castle war's zone while the war runs, a player of the clan that holds the crystal, or of its allied clan (the
/// holder's side, PN 12.0.0; that the ally comes back inside too is `guessed`), comes back at the points inside the
/// castle (`IsZoneOwnerArea`, RE G5E-Q2, K390 (3)); one of them is drawn at random like any town landing (`guessed`).
/// Every other player comes back at the base outside: those points are never a town
/// ([`ro_content::ZoneTable::town_points`]).
pub(crate) fn points_of(instance: &Instance, player: &Player) -> Vec<TownPoint> {
    if let Some(inside) = holder_points(instance, player) {
        return inside;
    }
    points_of_side(instance, player, player.nation)
}

/// Whether a player of `clan` in zone `here` on the level `level_path` stands on the side that holds the castle of the
/// war `view`: the war runs there ([`CastleWarView::runs_on`]) and its status names the clan as the holder (the attacker
/// at the crystal, else the owner), or the clan is of the holder's alliance ([`CastleWarView::is_holder_side`]).
fn holds_the_castle(
    view: &CastleWarView,
    (here, level_path): (ZoneId, &str),
    clan: Option<SideClan>,
) -> bool {
    view.runs_on(here, level_path) && view.is_holder_side(clan)
}

/// The landing disks inside the castle for `player`, when it holds the castle ([`holds_the_castle`]); `None` else,
/// or when the level marks no such point.
fn holder_points(instance: &Instance, player: &Player) -> Option<Vec<TownPoint>> {
    let zone = instance.zone()?;
    let view = zone.castle_war.as_ref()?;
    let clan = player.clan.as_ref().map(|tag| (tag.id, tag.alliance));
    if !holds_the_castle(view, (zone.zone, &zone.level_path), clan) {
        return None;
    }
    let content = instance.content();
    let inside = floor::landing_disks(content.zones.zone_owner_points(&zone.level_path), content);
    (!inside.is_empty()).then_some(inside)
}

/// [`points_of`] at the points of `side` instead of the player's nation: a team room's revive (P9-482).
pub(crate) fn points_of_side(instance: &Instance, player: &Player, side: Nation) -> Vec<TownPoint> {
    instance
        .zone()
        .map(|zone| {
            let content = instance.content();
            floor::landing_disks(
                content
                    .zones
                    .town_points_at(&zone.level_path, side, player.level),
                content,
            )
        })
        .unwrap_or_default()
}

/// Compute: the town return request of `placed` (c2s 0x05/0x01). See the module checks.
pub(crate) fn request(
    instance: &Instance,
    placed: &InstancePlayer,
    unit: UnitRef,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let player = &placed.player;
    if player.is_dead() {
        tracing::debug!(
            character_id = player.character.0,
            "town return of a dead player dropped"
        );
        out.push(Effect::Violation(Violation {
            kind: ViolationKind::UnexpectedMessage,
            severity: Severity::Low,
            context: ViolationContext {
                character: Some(player.character),
                opcode: None,
                detail: "town return of a dead player",
            },
        }));
        return;
    }
    if player.unit.is_frozen(now) {
        refuse(player, unit, RejectReason::Frozen, 0.0, out);
        return;
    }
    if player.unit.holds_buff(BuffType::NO_TELEPORT, now) {
        refuse(player, unit, RejectReason::Blocked, 0.0, out);
        return;
    }
    if punished(instance, player, unit, out) {
        return;
    }
    if let Some(msg) = low_health_refusal(player) {
        tracing::debug!(
            character_id = player.character.0,
            health = player.unit.health,
            max_health = player.unit.max_health,
            "town return refused: less than half the maximum HP"
        );
        out.push(Effect::SendTcp { unit, msg });
        return;
    }
    let window = combat_window(instance.content());
    if let Some(left) = reason_two_left(placed, window, now) {
        tracing::debug!(
            character_id = player.character.0,
            left_ms = left.as_millis(),
            "town return refused: within the window of the last return or of damage taken"
        );
        out.push(Effect::SendTcp {
            unit,
            msg: window_refusal(player, left),
        });
        return;
    }
    // No check of damage dealt: the player's own attack starts no window (P9-150).
    let points = points_of(instance, player);
    if points.is_empty() {
        // The default text prints the reason as [Err-N]; the value is not shown.
        refuse(player, unit, RejectReason::NoTownPoint, 0.0, out);
        return;
    }
    out.push(Effect::TownReturn {
        unit,
        points,
        at: now,
    });
}

/// s2c 0x38 to the player, with a `debug` line.
fn refuse(player: &Player, unit: UnitRef, reason: RejectReason, value: f32, out: &mut Vec<Effect>) {
    tracing::debug!(
        character_id = player.character.0,
        reason = ?reason,
        value,
        "town return refused"
    );
    out.push(Effect::SendTcp {
        unit,
        msg: TcpMessage::TownTeleportReject(player.town_teleport_reject(reason, value)),
    });
}

/// Apply: the landing of a town return that passed its checks, drawn with the instance's RNG on
/// the ground of `level`, as the effects of [`teleport_within_zone`].
pub(crate) fn landing(
    unit: UnitRef,
    points: &[TownPoint],
    (ground, level): (&GroundGrids, Option<&str>),
    nav: &dyn NavValidator,
    at: Instant,
    rng: &mut impl rand::Rng,
) -> Option<Vec<Effect>> {
    let landing = TownPoint::draw_landing(points, ground, level, nav, rng)?;
    Some(teleport_within_zone(unit, landing, TeleportKind::Town, at))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::movement::AnchorKind;
    use crate::unit::PlayerId;
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    use ro_util::ClanId;

    const POINT: TownPoint = TownPoint {
        center: Vec3::new(-103_610.45, -2891.3936, -56.871857),
        radius_cm: 1880.2515,
    };

    // K390 (3), RE G5E-Q2: only the holder of a running war on its own level comes back inside the castle; K399 (1):
    // the war's zone is 5000, whose Narungard channels are not the castle.
    #[test]
    fn only_the_holder_of_a_running_war_comes_back_inside_the_castle() {
        use crate::event::castle_war::war::WarStatus;
        use ro_protocol::enums::ECastleDefenseWarStatement;

        const CASTLE: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";
        let war = (ZoneId(5000), CASTLE);
        let view = |statement, holder: Option<i32>| CastleWarView {
            status: WarStatus {
                statement,
                next_change: None,
                holder: holder.map(ClanId),
            },
            owner_clan_name: String::new(),
            zone: Some(war.0),
            level_path: Some(CASTLE.to_owned()),
            holder_alliance: holder.map(ClanId),
        };
        let alone = |clan: i32| Some((ClanId(clan), None));
        let running = view(ECastleDefenseWarStatement::Running, Some(7));
        assert!(holds_the_castle(&running, war, alone(7)));
        assert!(!holds_the_castle(&running, war, alone(8)), "another clan");
        // PN 12.0.0: the holder's allied clan stands on its side.
        assert!(
            holds_the_castle(&running, war, Some((ClanId(8), Some(ClanId(7))))),
            "the holder's ally"
        );
        assert!(
            !holds_the_castle(&running, war, Some((ClanId(8), Some(ClanId(9))))),
            "the ally of another clan"
        );
        assert!(!holds_the_castle(&running, war, None), "no clan");
        assert!(
            !holds_the_castle(
                &running,
                (ZoneId(5000), "/Game/Maps/Narungard/L_Narungard"),
                alone(7)
            ),
            "Narungard's channels"
        );
        let over = view(ECastleDefenseWarStatement::Finished, Some(7));
        assert!(!holds_the_castle(&over, war, alone(7)), "the war is over");
        let free = view(ECastleDefenseWarStatement::Running, None);
        assert!(!holds_the_castle(&free, war, None), "nobody holds it");
    }

    /// Review Minor 5: the landing is the teleport to a drawn spot, and no point means no landing.
    #[test]
    fn landing_teleports_to_a_spot_within_a_point() {
        let unit = UnitRef::Player(PlayerId::default());
        let at = Instant::now();
        let mut rng = StdRng::seed_from_u64(7);
        let none = GroundGrids::new();
        let nav = crate::nav::AlwaysWalkable;
        let effects =
            landing(unit, &[POINT], (&none, None), &nav, at, &mut rng).expect("one point");
        let [
            Effect::Placing { .. },
            Effect::MoveTo { position, .. },
            Effect::SpeedAnchor {
                kind: AnchorKind::Placement,
                anchor,
                ..
            },
            Effect::Teleported {
                kind: TeleportKind::Town,
                ..
            },
        ] = effects.as_slice()
        else {
            panic!("{effects:?}");
        };
        // one f32 rounding per coordinate sum, as in `random_point_within`'s own test
        let rounding = 2.0 * POINT.center.abs().max_element() * f32::EPSILON;
        assert!((*position - POINT.center).truncate().length() <= POINT.radius_cm + rounding);
        assert_eq!(position.z, POINT.center.z);
        assert_eq!((anchor.position, anchor.at), (*position, at));
        assert!(landing(unit, &[], (&none, None), &nav, at, &mut rng).is_none());
    }

    #[test]
    fn the_window_counts_from_the_last_return() {
        let t0 = Instant::now();
        assert_eq!(TOWN_RETURN_WINDOW, Duration::from_millis(3000));
        assert_eq!(window_left(None, t0), None);
        assert_eq!(
            window_left(Some(t0), t0),
            Some(TOWN_RETURN_WINDOW),
            "the same tick"
        );
        let capture = t0 + Duration::from_millis(229);
        assert_eq!(
            window_left(Some(t0), capture),
            Some(Duration::from_millis(2771))
        );
        let almost = t0 + TOWN_RETURN_WINDOW - Duration::from_millis(1);
        assert_eq!(
            window_left(Some(t0), almost),
            Some(Duration::from_millis(1))
        );
        assert_eq!(window_left(Some(t0), t0 + TOWN_RETURN_WINDOW), None);
    }
}
