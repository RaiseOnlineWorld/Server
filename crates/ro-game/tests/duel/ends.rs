//! The ends of a duel, and what it costs: nothing.

use glam::Vec3;
use ro_content::Nation;
use ro_game::duel::{DuelPhase, DuelRpc, DuelTie};
use ro_game::effect::Effect;
use ro_game::instance::{InstanceInput, LeaveReason};
use ro_game::magic::{OverTimeKind, OverTimeSlot};
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_protocol::enums::{DualWinnerMode, ItemFlag};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::{Clock, Exp};

use super::{HEALTH, Pair, VIEWER, common, pair, pair_in};

/// The results told on the viewer's own pawn since `mark`.
fn results(p: &Pair, mark: usize) -> Vec<pawn::MulticatCommandModeStopParams> {
    p.h.calls_since(mark, p.h.pawn_channel())
}

/// The last hit leaves 1 HP and decides the duel: no death, no experience, no battle points, no streak and
/// no anger, for either, though the two nations are real enemies here. The viewer's client hears the stop
/// and the result with both pawns and mode HP (1).
// covers: rpc:MMOPlayerController_C.ClinetCommandStop rpc:ModularPlayerCharacter_C.MulticatCommandModeStop
#[tokio::test]
async fn duel_never_kills() {
    let mut p = pair_in(common::content(), Some(Nation::Elmorad)).await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.h.instance.player_mut(partner).unwrap().exp = Exp(500);
    p.h.instance.player_mut(partner).unwrap().loyalty = 120;
    p.fight();
    let mark = p.mark();
    p.hits(&[(viewer, partner, HEALTH - 1)]);
    assert_eq!(p.player(partner).unit.health, 1);
    assert_eq!(p.phase(viewer), Some(DuelPhase::Fight), "not decided yet");
    p.hits(&[(viewer, partner, 5_000)]);
    let loser = p.player(partner);
    assert_eq!(loser.unit.life, Life::Alive);
    assert_eq!(loser.unit.health, 1);
    assert_eq!((loser.exp, loser.loyalty), (Exp(500), 120));
    assert_eq!(loser.unit.combat.anger.steps(), 0);
    assert_eq!(p.player(viewer).loyalty, 0, "duel_gives_no_battle_points");
    assert!(p.h.instance.player(viewer).unwrap().kill_streak().is_none());
    p.h.ack();
    assert_eq!(p.calls::<pc::ClinetCommandStopParams>(mark).len(), 1);
    let results = results(&p, mark);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].winner_mode, Some(DualWinnerMode::Hp));
    let guid = |r: &Option<ro_protocol::ue::ObjectRef>| r.as_ref().unwrap().net_guid;
    assert_eq!(guid(&results[0].winner_player), p.pawn(viewer).net_guid);
    assert_eq!(guid(&results[0].lost_player), p.pawn(partner).net_guid);
}

/// A real enemy of the two next to them: its hits do not reach them, nor theirs it, while it and others
/// fight on. During the countdown and the truce the two do not reach each other either; after the truce
/// they are what the zone makes them.
#[tokio::test]
async fn hits_reach_only_the_opponent() {
    let mut p = pair_in(common::content(), Some(Nation::Elmorad)).await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let third = p.another(VIEWER + Vec3::Y * 200.0);
    let fourth = p.another(VIEWER - Vec3::Y * 200.0);
    let hp = |p: &Pair, who: PlayerId| p.player(who).unit.health;
    p.agree(viewer, partner);
    p.hits(&[
        (viewer, partner, 10),
        (third, partner, 10),
        (partner, third, 10),
    ]);
    assert_eq!((hp(&p, partner), hp(&p, third)), (HEALTH, HEALTH));
    p.later(3);
    p.hits(&[
        (third, partner, 10),
        (partner, third, 10),
        (viewer, partner, 10),
        (third, fourth, 10),
    ]);
    assert_eq!(hp(&p, partner), HEALTH - 10, "the opponent's hit only");
    assert_eq!(hp(&p, third), HEALTH);
    assert_eq!(hp(&p, fourth), HEALTH - 10, "vacuum guard: others fight");
    p.hits(&[(viewer, partner, HEALTH), (viewer, partner, 10)]);
    assert_eq!(hp(&p, partner), 1, "the truce stops the second hit");
    p.later(9);
    p.hits(&[(viewer, partner, 10)]);
    assert!(p.player(partner).unit.health >= 1);
    assert_eq!(p.player(partner).unit.life, Life::Alive);
    p.later(1);
    assert_eq!(p.phase(partner), None);
    p.hits(&[(viewer, partner, HEALTH)]);
    assert!(
        matches!(p.player(partner).unit.life, Life::Dead { .. }),
        "real enemies again"
    );
}

/// Both would fall in one tick: the first hit of the apply order decides, the other is dropped.
#[tokio::test]
async fn both_fall_in_one_tick() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.fight();
    let mark = p.mark();
    p.hits(&[(partner, viewer, HEALTH), (viewer, partner, HEALTH)]);
    p.h.ack();
    assert_eq!(p.player(viewer).unit.health, 1);
    assert!(p.player(partner).unit.health >= HEALTH - 1);
    assert_eq!(p.calls::<pc::ClinetCommandStopParams>(mark).len(), 1);
    // The winner is the partner: the result comes on its pawn's channel, once.
    let channel = p.h.channel_of(ro_net_ue::NetGuid(p.pawn(partner).net_guid));
    let told: Vec<pawn::MulticatCommandModeStopParams> = p.h.calls_since(mark, channel);
    assert_eq!(told.len(), 1);
    assert!(results(&p, mark).is_empty());
}

/// A death by something else in the middle is a real one, and loses the duel.
#[tokio::test]
async fn a_death_in_the_middle_loses_the_duel() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.fight();
    let mark = p.mark();
    p.h.instance.apply(&mut vec![Effect::Kill {
        unit: UnitRef::Player(partner),
        killer: None,
    }]);
    p.h.ack();
    assert!(p.player(partner).is_dead());
    let results = results(&p, mark);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].winner_mode, Some(DualWinnerMode::Hp));
    assert_eq!(p.phase(viewer), Some(DuelPhase::Truce));
}

/// A lost connection, a logout or another zone: who leaves loses (mode 0, not sent), and its pawn, gone
/// by then, is not named. The winner is free again after its truce.
#[tokio::test]
async fn who_leaves_loses() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.fight();
    let mark = p.mark();
    let character = p.player(partner).character;
    p.h.inbound
        .try_send(InstanceInput::PlayerLeave {
            character,
            admission: AdmissionId::new(10_000 + p.h.next_subject),
            reason: LeaveReason::Disconnected,
        })
        .unwrap();
    p.h.ack();
    p.h.ack();
    assert!(p.h.instance.player(partner).is_none(), "vacuum guard");
    let results = results(&p, mark);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].winner_mode, None, "Logout, the zero");
    assert_eq!(results[0].lost_player, None);
    assert_eq!(p.calls::<pc::ClinetCommandStopParams>(mark).len(), 1);
    p.later(10);
    assert_eq!(p.phase(viewer), None);
}

/// Five seconds outside the ring of 26 m lose the duel (mode 2), a teleport inside the zone included.
#[tokio::test]
async fn leaving_the_circle_loses() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.fight();
    let mark = p.mark();
    p.h.move_to(partner, VIEWER + Vec3::X * 3_000.0);
    p.h.ack();
    p.later(4);
    assert_eq!(p.phase(viewer), Some(DuelPhase::Fight));
    p.later(1);
    assert_eq!(p.phase(viewer), Some(DuelPhase::Truce));
    let results = results(&p, mark);
    assert_eq!(results.len(), 1);
    assert_eq!(results[0].winner_mode, Some(DualWinnerMode::DistanceDual));
}

/// What the opponent left on the loser goes with the duel: a poison would kill it at 1 HP. That of
/// somebody else stays, and so does a heal.
#[tokio::test]
async fn the_opponents_poison_ends_with_the_duel() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let other = p.another(VIEWER + Vec3::Y * 200.0);
    p.fight();
    let slot = |owner: PlayerId, kind, magic| OverTimeSlot {
        magic: ro_content::MagicId(magic),
        owner: UnitRef::Player(owner),
        kind,
        per_tick: 1,
        ticks_left: 100,
        next_at: p.h.clock.now() + std::time::Duration::from_secs(1_000),
        every: std::time::Duration::from_secs(1),
    };
    let slots = vec![
        slot(viewer, OverTimeKind::Damage, 1),
        slot(viewer, OverTimeKind::Heal, 2),
        slot(other, OverTimeKind::Damage, 3),
    ];
    p.h.instance
        .player_mut(partner)
        .unwrap()
        .unit
        .combat
        .over_time = slots;
    p.hits(&[(viewer, partner, HEALTH)]);
    let left: Vec<_> = p
        .player(partner)
        .unit
        .combat
        .over_time
        .iter()
        .map(|s| s.magic.0)
        .collect();
    assert_eq!(left, [2, 3]);
}

/// The window of a running duel is gone: a cancel does nothing.
#[tokio::test]
async fn a_running_duel_has_no_cancel() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    p.fight();
    p.rpc(&pc::ServerCommandModeCancelParams {});
    p.as_player(partner, DuelRpc::Cancel);
    assert_eq!(
        p.player(viewer).unit.combat.duel,
        Some(DuelTie {
            opponent: partner,
            phase: DuelPhase::Fight
        })
    );
}

/// A duel is fought on foot: its start ends the ride, and no mount is ridden until it is over.
#[tokio::test]
async fn a_duel_is_fought_on_foot() {
    let mut p = pair().await;
    let (viewer, partner) = (p.h.viewer, p.partner);
    let mount = ro_util::ItemId(389_100_000);
    let on_foot = p.player(viewer).activity.mount_item;
    p.h.instance
        .player_mut(viewer)
        .unwrap()
        .animals
        .entries
        .push(ro_game::animal::AnimalEntry {
            serial: ro_util::ItemSerial(7),
            item: mount,
            expires_at: None,
            flag: ItemFlag::try_from(0_u8).unwrap(),
        });
    let ride = |p: &mut Pair| {
        p.h.instance.apply(&mut vec![Effect::SetMount {
            player: viewer,
            mount: Some(mount),
        }]);
        p.player(viewer).activity.mount_item
    };
    assert_eq!(ride(&mut p), mount.0, "vacuum guard: it can ride");
    p.agree(viewer, partner);
    assert_eq!(p.player(viewer).activity.mount_item, on_foot);
    assert_eq!(ride(&mut p), on_foot, "during the countdown");
    p.later(3);
    assert_eq!(ride(&mut p), on_foot, "during the fight");
    p.hits(&[(viewer, partner, HEALTH)]);
    assert_eq!(ride(&mut p), mount.0, "after it");
}
