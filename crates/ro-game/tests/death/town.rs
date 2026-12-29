//! The town return in combat (Phase 3 Task 26; K126, R3-08): reason 2 within 3.0 s of damage taken
//! or of the last return (official session 2026-12-12, `official-session-mining.md` §10, values
//! the seconds left), no refusal for damage dealt alone (P9-150: the official 17.0.1 session of
//! 2026-12-25 accepted a return right after the player hit a monster that had not hit it), reason 1
//! below half the maximum HP before reason 2 (official recording 2026-12-22), no town return for the
//! dead, and the same-tick double request (G-Q-71).

use std::time::Duration;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::instance::InstanceInput;
use ro_game::teleport::town::TownPoint;
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::TownReturnRequest;
use ro_util::Clock;

use super::{apply, content, harness, hit, kill_viewer, later, refusals, stun_viewer, transforms};
use crate::remote::Harness;

/// The reason byte of [`ro_game::teleport::RejectReason::Frozen`].
const FROZEN: u8 = 13;

/// The value of a refusal with `ms` milliseconds left: the seconds as the server writes them.
fn left(ms: u64) -> f32 {
    Duration::from_millis(ms).as_secs_f32()
}

/// The client's c2s 0x05/0x01 and one tick; the TCP records of that tick.
async fn town(h: &mut Harness) -> Vec<TcpMessage> {
    h.send_tcp(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    h.tcp.drain().await
}

// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn town_return_within_three_seconds_of_damage_is_refused_with_reason_2() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    // Damage taken (the Ogre's hit at 1106.918), then requests 1.4 s and 2.4 s later: reason 2 with
    // the seconds left.
    apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
    later(&mut h, Duration::from_millis(1400));
    let msgs = town(&mut h).await;
    assert_eq!(refusals(&msgs), [(2, left(1600))], "{msgs:?}");
    later(&mut h, Duration::from_millis(1000));
    assert_eq!(refusals(&town(&mut h).await), [(2, left(600))]);
    // After the window the return is accepted; it starts the re-use window (the official 2.718
    // 0.282 s after an accepted return).
    later(&mut h, Duration::from_millis(600));
    let msgs = town(&mut h).await;
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
    later(&mut h, Duration::from_millis(282));
    assert_eq!(refusals(&town(&mut h).await), [(2, left(2718))]);
}

/// The viewer's two damage clocks: the last damage it took and the last it dealt.
fn damage_clocks(h: &Harness) -> (Option<std::time::Instant>, Option<std::time::Instant>) {
    let combat = &h.instance.player(h.viewer).unwrap().player.unit.combat;
    (combat.last_damage_taken_at, combat.last_damage_dealt_at)
}

/// P9-150 (official 17.0.1 session, 2026-12-25 18:33): a town return right after the player hit a
/// monster that had not hit it was accepted (`TeleportUserSucces` with an empty `TeleportError`). The
/// player's own attack starts no refusal window; only damage taken does (reason 2).
// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn town_return_right_after_hitting_a_monster_that_did_not_hit_back_is_accepted() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    // Past any re-use window.
    later(&mut h, Duration::from_secs(4));
    let monster_before = h.instance.npc(npc).unwrap().unit.health;
    apply(&mut h, vec![hit(viewer, UnitRef::Npc(npc), 10)]);
    // Vacuum guards: the hit landed and stamped the dealt clock now (the old reason 3 would have
    // refused with the whole 3.0 s left); the monster has not hit the viewer.
    assert_eq!(
        h.instance.npc(npc).unwrap().unit.health,
        monster_before - 10,
        "the hit landed"
    );
    assert_eq!(damage_clocks(&h), (None, Some(h.clock.now())));
    let at = h.viewer_at();
    let msgs = town(&mut h).await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
    assert_ne!(h.viewer_at(), at, "the return landed");
}

/// P9-150: the window runs from the hit the player took: within it reason 2 with the exact seconds
/// left, at its end (3.0 s after the hit) the return is accepted.
// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn town_return_after_being_hit_is_refused_until_the_window_ends() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    later(&mut h, Duration::from_secs(4));
    apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
    // Vacuum guard: the hit taken is stamped now, and the viewer dealt nothing.
    assert_eq!(damage_clocks(&h), (Some(h.clock.now()), None));
    // At once: the whole window left.
    assert_eq!(refusals(&town(&mut h).await), [(2, left(3000))]);
    // 1 ms before its end: 1 ms left.
    later(&mut h, Duration::from_millis(2999));
    let msgs = town(&mut h).await;
    assert_eq!(refusals(&msgs), [(2, left(1))], "{msgs:?}");
    assert!(transforms(&msgs).is_empty(), "{msgs:?}");
    // At its end: accepted.
    later(&mut h, Duration::from_millis(1));
    let msgs = town(&mut h).await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
}

/// The viewer's HP and maximum HP, as a recorded refusal had them.
fn viewer_health(h: &mut Harness, health: i32, max_health: i32) {
    let unit = &mut h.instance.player_mut(h.viewer).unwrap().unit;
    unit.max_health = max_health;
    unit.health = health;
}

/// The official refusals of 2026-12-22 at low HP: the value is the HP's share of the maximum, and the
/// HP is judged before the damage of the last 3.0 s (439 of 888 HP 0.73 s after a hit, 428 of 888 1.05 s
/// after one: reason 1 each; 525 of 888 0.93 s after a hit: reason 2).
// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn town_return_at_low_health_is_refused_with_the_share_before_the_damage_window() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    // The recorded bytes of the two values.
    for (health, after_ms, share) in [(439, 730, 0.494_369_36_f32), (428, 1050, 0.481_982_f32)] {
        later(&mut h, Duration::from_secs(4));
        viewer_health(&mut h, 600, 888);
        apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
        later(&mut h, Duration::from_millis(after_ms));
        viewer_health(&mut h, health, 888);
        let msgs = town(&mut h).await;
        assert_eq!(refusals(&msgs), [(1, share)], "{msgs:?}");
        assert!(transforms(&msgs).is_empty());
    }
    // Enough HP within the window: reason 2 as before.
    later(&mut h, Duration::from_secs(4));
    viewer_health(&mut h, 526, 888);
    apply(&mut h, vec![hit(UnitRef::Npc(npc), viewer, 1)]);
    later(&mut h, Duration::from_millis(930));
    viewer_health(&mut h, 525, 888);
    assert_eq!(refusals(&town(&mut h).await), [(2, left(2070))]);
}

/// Apply judges the HP again: a hit earlier in the same pass that leaves less than half the maximum
/// refuses the return with reason 1, as compute would, not with the damage window it also started.
#[tokio::test]
async fn a_town_return_after_a_hit_below_half_in_the_same_pass_is_refused_with_reason_1() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    let viewer = UnitRef::Player(h.viewer);
    let now = h.clock.now();
    viewer_health(&mut h, 500, 1000);
    apply(
        &mut h,
        vec![
            hit(UnitRef::Npc(npc), viewer, 250),
            Effect::TownReturn {
                unit: viewer,
                points: vec![TownPoint {
                    center: crate::common::KARUS_TOWN + Vec3::X * 50_000.0,
                    radius_cm: 0.0,
                }],
                at: now,
            },
        ],
    );
    h.ack();
    assert_eq!(h.viewer_at(), at);
    assert_eq!(refusals(&h.tcp.drain().await), [(1, 0.25)]);
}

#[tokio::test]
async fn town_return_after_the_window_is_allowed() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let viewer = UnitRef::Player(h.viewer);
    apply(
        &mut h,
        vec![
            hit(UnitRef::Npc(npc), viewer, 1),
            hit(viewer, UnitRef::Npc(npc), 10),
        ],
    );
    // Exactly 3.0 s later the window of the hit taken is over.
    later(&mut h, Duration::from_secs(3));
    let msgs = town(&mut h).await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
}

/// G-Q-71 (M3): a dead player has no town return but its revive: no landing, no refusal.
#[tokio::test]
async fn dead_player_has_no_town_return() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    kill_viewer(&mut h, npc);
    later(&mut h, Duration::from_secs(10));
    let at = h.viewer_at();
    let msgs = town(&mut h).await;
    assert!(transforms(&msgs).is_empty(), "{msgs:?}");
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(h.viewer_at(), at);
}

/// A town return that passed compute for a player an earlier effect of the same apply pass killed
/// lands nothing (apply checks the death again).
#[tokio::test]
async fn a_town_return_of_a_player_killed_in_the_same_pass_is_dropped() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    let viewer = UnitRef::Player(h.viewer);
    let now = h.clock.now();
    // A death without a hit (no damage window runs): only the death can stop the landing.
    apply(
        &mut h,
        vec![
            Effect::Kill {
                unit: viewer,
                killer: None,
            },
            Effect::TownReturn {
                unit: viewer,
                points: vec![TownPoint {
                    center: crate::common::KARUS_TOWN + Vec3::X * 50_000.0,
                    radius_cm: 0.0,
                }],
                at: now,
            },
        ],
    );
    h.ack();
    assert_eq!(h.viewer_at(), at);
    assert!(h.instance.player(h.viewer).unwrap().player.is_dead());
    assert!(transforms(&h.tcp.drain().await).is_empty());
}

/// P9-150 at apply: damage the player dealt earlier in the same apply pass does not refuse a return
/// compute let through (the official server accepted a return right after the player's own hit); a hit
/// it took does (reason 2, [`a_town_return_after_a_hit_below_half_in_the_same_pass_is_refused_with_reason_1`]
/// and [`same_tick_double_town_return_is_refused`] for the window's apply check).
#[tokio::test]
async fn a_town_return_after_damage_dealt_in_the_same_pass_lands() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    let viewer = UnitRef::Player(h.viewer);
    let now = h.clock.now();
    apply(
        &mut h,
        vec![
            hit(viewer, UnitRef::Npc(npc), 10),
            Effect::TownReturn {
                unit: viewer,
                points: vec![TownPoint {
                    center: crate::common::KARUS_TOWN + Vec3::X * 50_000.0,
                    radius_cm: 0.0,
                }],
                at: now,
            },
        ],
    );
    h.ack();
    // Vacuum guard: the hit of the pass stamped the dealt clock at the return's time.
    assert_eq!(damage_clocks(&h), (None, Some(now)));
    assert_ne!(h.viewer_at(), at, "the return landed");
    let msgs = h.tcp.drain().await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
}

/// G-Q-71 (M1): two requests of one tick both pass compute; apply lands the first and refuses the
/// second with the whole re-use window left.
#[tokio::test]
async fn same_tick_double_town_return_is_refused() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    for _ in 0..2 {
        h.inbound
            .try_send(InstanceInput::Tcp {
                character: h.character,
                admission: h.admission,
                msg: TcpMessage::TownReturnRequest(TownReturnRequest {}),
            })
            .unwrap();
    }
    h.tick();
    let msgs = h.tcp.drain().await;
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
    assert_eq!(refusals(&msgs), [(2, left(3000))], "{msgs:?}");
}

/// G-P3-23 (K183): a town return while a stun or a freeze holds the player is refused with s2c 0x38
/// [`ro_game::teleport::RejectReason::Frozen`] ("[Err-13]", guessed) and no landing; once the stun
/// ended the same request lands.
#[tokio::test]
async fn town_return_while_frozen_is_refused() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let stun = stun_viewer(&h, Duration::from_secs(3));
    apply(&mut h, vec![stun]);
    later(&mut h, Duration::from_secs(1));
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .player
            .unit
            .is_frozen(h.clock.now()),
        "vacuum guard: stunned"
    );
    let at = h.viewer_at();
    let msgs = town(&mut h).await;
    assert_eq!(refusals(&msgs), [(FROZEN, 0.0)], "{msgs:?}");
    assert!(transforms(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(h.viewer_at(), at);
    // Vacuum guard: after the stun the return lands. The buff's landing recalculated the stats
    // (the maximum HP of the class), so the HP is filled to stay above reason 1's half.
    later(&mut h, Duration::from_secs(3));
    let unit = &mut h.instance.player_mut(h.viewer).unwrap().unit;
    unit.health = unit.max_health;
    let msgs = town(&mut h).await;
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
}

/// G-P3-23 (K183): a town return that passed compute for a player a stun of the same apply pass
/// froze lands nothing and is refused with [`ro_game::teleport::RejectReason::Frozen`] (apply
/// checks the freeze again).
#[tokio::test]
async fn a_town_return_of_a_player_stunned_in_the_same_pass_is_refused() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let at = h.viewer_at();
    let viewer = UnitRef::Player(h.viewer);
    let now = h.clock.now();
    let request = |at| Effect::TownReturn {
        unit: viewer,
        points: vec![TownPoint {
            center: crate::common::KARUS_TOWN + Vec3::X * 50_000.0,
            radius_cm: 0.0,
        }],
        at,
    };
    let stun = stun_viewer(&h, Duration::from_secs(3));
    apply(&mut h, vec![stun, request(now)]);
    h.ack();
    assert_eq!(h.viewer_at(), at, "the stunned player stays");
    assert_eq!(refusals(&h.tcp.drain().await), [(FROZEN, 0.0)]);
    // Vacuum guard: without the stun the same landing moves the player.
    later(&mut h, Duration::from_secs(4));
    let now = h.clock.now();
    apply(&mut h, vec![request(now)]);
    h.ack();
    assert_ne!(h.viewer_at(), at, "vacuum guard: the landing moves");
}

/// `TP Block` (`BuffType` 218): the town return of a blocked player is refused with "[Err-14]" (guessed) and
/// lands once the block ended.
#[tokio::test]
async fn town_return_under_a_teleport_block_is_refused() {
    const BLOCKED: u8 = 14;
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let Effect::ApplyBuff { to, mut buff } = stun_viewer(&h, Duration::from_secs(3)) else {
        unreachable!()
    };
    buff.kind = ro_game::buff::BuffType(218);
    apply(&mut h, vec![Effect::ApplyBuff { to, buff }]);
    later(&mut h, Duration::from_secs(1));
    let at = h.viewer_at();
    let msgs = town(&mut h).await;
    assert_eq!(refusals(&msgs), [(BLOCKED, 0.0)], "{msgs:?}");
    assert_eq!(h.viewer_at(), at);
    later(&mut h, Duration::from_secs(3));
    let unit = &mut h.instance.player_mut(h.viewer).unwrap().unit;
    unit.health = unit.max_health;
    let msgs = town(&mut h).await;
    assert_eq!(transforms(&msgs).len(), 1, "vacuum guard: {msgs:?}");
}

/// P9-152 (RE `docs/phase-9/re-p9-152-teleport-block.md`): `TP Block` landing on a player pushes
/// `Client_TeleportBlockStatusRep(true)` on its pawn and its end `(false)`; a stun pushes nothing (guessed:
/// no capture holds a call).
// covers: rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep
#[tokio::test]
async fn a_teleport_block_is_pushed_at_its_landing_and_at_its_end() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let pawn = h.pawn_channel();
    let mark = h.client.delivered.len();
    let pushes = |h: &Harness| -> Vec<bool> {
        h.calls_since::<pawn::ClientTeleportBlockStatusRepParams>(mark, pawn)
            .into_iter()
            .map(|call| call.b_status)
            .collect()
    };
    let stun = stun_viewer(&h, Duration::from_secs(1));
    apply(&mut h, vec![stun]);
    later(&mut h, Duration::from_secs(2));
    assert_eq!(pushes(&h), Vec::<bool>::new(), "a stun");
    let Effect::ApplyBuff { to, mut buff } = stun_viewer(&h, Duration::from_secs(3)) else {
        unreachable!()
    };
    buff.kind = ro_game::buff::BuffType::NO_TELEPORT;
    apply(&mut h, vec![Effect::ApplyBuff { to, buff }]);
    later(&mut h, Duration::from_secs(1));
    assert_eq!(pushes(&h), [true]);
    later(&mut h, Duration::from_secs(3));
    assert_eq!(pushes(&h), [true, false]);
}

/// The viewer's rows: a teleport punishment (kind 9, the jail's) from the start of the clock on without an
/// end, or none once it is lifted; set in the memory the instance asks, as World's `Punished` input does.
fn punish_teleport(h: &mut Harness, is_punished: bool) {
    use jiff::Timestamp;
    use ro_db::moderation::{PunishmentOwner, PunishmentRow};
    use ro_game::moderation::punishment::Punishments;
    use ro_protocol::enums::EPunishmentTypes as Kind;
    let player = h.instance.player_mut(h.viewer).unwrap();
    let rows: Vec<PunishmentRow> = is_punished
        .then_some(PunishmentRow {
            affect_ip: false,
            affect_hardware: false,
            id: 1,
            owner: PunishmentOwner::Character(player.character),
            kind: i16::from(u8::from(Kind::TeleportPunishment)),
            starts_at: Timestamp::UNIX_EPOCH,
            ends_at: None,
        })
        .into_iter()
        .collect();
    player.punishments = std::sync::Arc::new(Punishments::from_rows(&rows));
}

/// K365 (4): a teleport punishment pushes `Client_TeleportBlockStatusRep(true)` at its start and `(false)` at
/// its end, each within the instance's look of a second. A `TP Block` that lands and ends while the punishment
/// holds pushes nothing: the client's flag stays set. Vacuum guard: without the punishment the same buff pushes
/// its `(true)` and `(false)` as before.
#[tokio::test]
async fn a_teleport_punishment_is_pushed_at_its_start_and_at_its_end() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    later(&mut h, Duration::from_secs(4));
    let pawn = h.pawn_channel();
    let mark = h.client.delivered.len();
    let pushes = |h: &Harness| -> Vec<bool> {
        h.calls_since::<pawn::ClientTeleportBlockStatusRepParams>(mark, pawn)
            .into_iter()
            .map(|call| call.b_status)
            .collect()
    };
    let teleport_block = |h: &Harness| {
        let Effect::ApplyBuff { to, mut buff } = stun_viewer(h, Duration::from_secs(1)) else {
            unreachable!()
        };
        buff.kind = ro_game::buff::BuffType::NO_TELEPORT;
        Effect::ApplyBuff { to, buff }
    };
    later(&mut h, Duration::from_secs(1));
    assert_eq!(pushes(&h), Vec::<bool>::new(), "vacuum guard: unpunished");
    punish_teleport(&mut h, true);
    later(&mut h, Duration::from_secs(1));
    assert_eq!(pushes(&h), [true], "the start");
    later(&mut h, Duration::from_secs(1));
    assert_eq!(pushes(&h), [true], "told once");
    let buff = teleport_block(&h);
    apply(&mut h, vec![buff]);
    later(&mut h, Duration::from_secs(2));
    let blocked = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .unit
        .buffs
        .get(ro_game::buff::BuffType::NO_TELEPORT)
        .is_some();
    assert!(!blocked, "the buff ended");
    assert_eq!(pushes(&h), [true], "the buff's landing and end during it");
    punish_teleport(&mut h, false);
    later(&mut h, Duration::from_secs(1));
    assert_eq!(pushes(&h), [true, false], "the end");
    let buff = teleport_block(&h);
    apply(&mut h, vec![buff]);
    later(&mut h, Duration::from_secs(2));
    assert_eq!(pushes(&h), [true, false, true, false], "the buff alone");
}

/// The viewer's facing now.
fn viewer_yaw(h: &Harness) -> f32 {
    h.instance.player(h.viewer).unwrap().player.unit.yaw_deg
}

/// Audit of play row 25 (item 4): the border of reason 1 is half the maximum HP itself. 444 of 888 is
/// half: the return is allowed; 443 of 888 is refused with its share. Odd maxima: 445 of 889 is above half
/// (889 / 2 = 444.5) and allowed, 444 of 889 below it and refused; 445 of 890 is half. Where the official limit lies between the recorded 0.494 refusal
/// and the 0.559 acceptance is `guessed` (`docs/phase-3/guessed-values.md`); the code's limit is exactly
/// one half.
// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn town_return_at_exactly_half_health_is_allowed_and_one_below_is_refused() {
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    for (health, max_health, refused) in [
        (444, 888, false),
        (443, 888, true),
        (445, 889, false),
        (444, 889, true),
        (445, 890, false),
    ] {
        // Past the re-use window of the last accepted return.
        later(&mut h, Duration::from_secs(4));
        viewer_health(&mut h, health, max_health);
        let msgs = town(&mut h).await;
        let whole = |hp: i32| f32::from(i16::try_from(hp).unwrap());
        let share = whole(health) / whole(max_health);
        if refused {
            assert_eq!(
                refusals(&msgs),
                [(1, share)],
                "{health}/{max_health}: {msgs:?}"
            );
            assert!(transforms(&msgs).is_empty(), "{health}/{max_health}");
        } else {
            assert!(
                refusals(&msgs).is_empty(),
                "{health}/{max_health}: {msgs:?}"
            );
            assert_eq!(
                transforms(&msgs).len(),
                1,
                "{health}/{max_health}: {msgs:?}"
            );
        }
    }
}

/// Audit of play row 25 (item 4): after a town return the player faces a random whole degree from -179
/// to 180 (`random_yaw`, every official town landing of the recordings), not the way it faced before and
/// not a constant: 200 returns from the instance's seeded stream, each from a facing no landing can draw
/// (37.5).
#[tokio::test]
async fn the_facing_after_a_town_return_is_a_random_whole_degree() {
    const BEFORE: f32 = 37.5;
    const RETURNS: usize = 200;
    let (mut h, _npc, _jobs) = harness(content(1500)).await;
    let mut seen = std::collections::BTreeSet::new();
    for n in 0..RETURNS {
        later(&mut h, Duration::from_secs(4));
        h.instance.player_mut(h.viewer).unwrap().unit.yaw_deg = BEFORE;
        let msgs = town(&mut h).await;
        assert_eq!(transforms(&msgs).len(), 1, "return {n}: {msgs:?}");
        let yaw = viewer_yaw(&h);
        assert_eq!(yaw.fract(), 0.0, "return {n}: a whole degree, got {yaw}");
        assert!((-179.0..=180.0).contains(&yaw), "return {n}: {yaw}");
        seen.insert(yaw.to_bits());
    }
    // Not a constant: a fixed facing (0, or the one before) would give one value.
    assert!(seen.len() >= 2, "{} distinct facings", seen.len());
}
