//! A player's death: the observed sequence (official session 2026-12-12, `official-session-mining.md`
//! §9), the latch, the experience loss of K142 and the actions a dead player cannot take.

use std::time::Duration;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::unit::{Life, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, PlayerResHpType, ReplicationType};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{
    GateTeleportRequest, PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState,
    SkillCast, TownReturnRequest,
};
use ro_util::Exp;

use super::checks::{ask_channel_two, pending, two_channels};
use super::{
    EXP_BEFORE_DEATH, OBSERVED_LOSS, apply, content, harness, harness_with, hit, kill_viewer,
    later, refusals, transforms, violations,
};
use crate::world::attack_request;

/// The client's request for the test gate's second destination (`OrcCamp`, the viewer's own zone:
/// 1000 gold the viewer does not have, so a served request is answered with the cost error).
fn gate_request() -> TcpMessage {
    TcpMessage::GateTeleportRequest(GateTeleportRequest {
        destination_index: 1,
        gate_guid: ro_protocol::text::AnsiString::from_bytes(
            crate::common::GATE_GUID.as_bytes().to_vec(),
        ),
    })
}

/// A c2s 0x02 state at `position` with owner timestamp `ts`.
fn state(position: Vec3, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(0),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

// covers: rpc:ModularPlayerCharacter_C.DeathNotify
#[tokio::test]
async fn player_death_sends_the_sequence_and_blocks_actions() {
    let (mut h, npc, _jobs, metrics) = harness_with(content(1500), None).await;
    two_channels(&mut h);
    // Sprint on the bar: a living player's cast of it opens a speed window (the control below).
    h.instance
        .player_mut(h.viewer)
        .unwrap()
        .skill_bar
        .push(ro_game::player::SkillShortcut {
            column: 0,
            slot: 0,
            fill: [0; 2],
            skill: crate::common::SPRINT,
        });
    let from = h.client.delivered.len();
    kill_viewer(&mut h, npc);
    h.ack();
    let viewer = h.instance.player(h.viewer).unwrap();
    assert!(matches!(viewer.player.unit.life, Life::Dead { .. }));
    assert_eq!(viewer.player.unit.health, 0);
    assert_eq!(
        viewer.player.activity.posture,
        PlayerResHpType::PlayerUserDead
    );
    let death = viewer.death().expect("the death is recorded");
    assert_eq!(death.killer, Some(UnitRef::Npc(npc)));
    assert_eq!(death.lost_exp, Exp(OBSERVED_LOSS));
    // The pawn's `DeathNotify`, once, `NewHp` 0 (not sent); none of the notices the official server
    // did not send to the dying player.
    let pawn = h.pawn_channel();
    let notify: Vec<pawn::DeathNotifyParams> = h.calls_since(from, pawn);
    assert_eq!(notify, vec![pawn::DeathNotifyParams { new_hp: None }]);
    assert!(
        h.calls_since::<pawn::ClinetDeatNoticeParams>(from, pawn)
            .is_empty()
    );
    assert!(
        h.calls_since::<pawn::ClinetNativeDeatNoticeParams>(from, pawn)
            .is_empty()
    );
    assert!(
        h.calls_since::<pawn::ClinetRegenePlayerWaitParams>(from, pawn)
            .is_empty()
    );
    let msgs = h.tcp.drain().await;
    assert!(
        !msgs
            .iter()
            .any(|m| matches!(m, TcpMessage::ActorResHpTypeUpdate(_))),
        "no s2c 0x84 to the dying player: {msgs:?}"
    );

    // No move: a 0x02 state 2 m away leaves the body where it lies.
    let lies = h.viewer_at();
    later(&mut h, Duration::from_millis(500));
    h.send_tcp(state(lies + Vec3::X * 200.0, 10.0));
    assert_eq!(h.viewer_at(), lies);
    // No attack: the monster keeps its HP.
    let actor = h.instance.npc(npc).unwrap().actor_id.get();
    let monster_hp = h.instance.npc(npc).unwrap().unit.health;
    later(&mut h, Duration::from_secs(3));
    h.send_tcp(attack_request(ReplicationType::AiRep, actor));
    assert_eq!(h.instance.npc(npc).unwrap().unit.health, monster_hp);
    // No cast: a skill of the bar lands no buff.
    let sprint = TcpMessage::SkillCast(SkillCast {
        phase: MagicOpcodeBluePrint::MagicCasting,
        cast_mode: MagicSendType::Target,
        skill_id: u32::try_from(crate::common::SPRINT).unwrap(),
        target_actor_id: Some(actor),
        target_registry: Some(ReplicationType::AiRep),
        target_location_x: Some(0.0),
        target_location_y: Some(0.0),
        target_location_z: Some(0.0),
        target_pos_x: None,
        target_pos_y: None,
        target_pos_z: None,
    });
    h.send_tcp(sprint.clone());
    assert!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .player
            .unit
            .buffs
            .is_empty()
    );
    // No town return: neither a landing nor a refusal.
    let _ = h.tcp.drain().await;
    later(&mut h, Duration::from_secs(4));
    h.send_tcp(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    let msgs = h.tcp.drain().await;
    assert!(transforms(&msgs).is_empty(), "{msgs:?}");
    assert!(refusals(&msgs).is_empty(), "{msgs:?}");
    assert_eq!(h.viewer_at(), lies);
    // No gate (no cost error either: the request is not served) and no channel change (review m-1).
    let gate_from = h.client.delivered.len();
    h.send_tcp(gate_request());
    assert!(
        h.calls_since::<pawn::ClientGateTeleportCostErrorParams>(gate_from, h.pawn_channel())
            .is_empty()
    );
    ask_channel_two(&mut h);
    assert!(!pending(&h));
    // One Low violation each for the cast, the town return, the gate and the channel change.
    assert_eq!(violations(&metrics, "unexpected_message"), 4.0);

    // The controls (vacuum guard): alive again, the same requests act.
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.unit.life = Life::Alive;
        viewer.unit.health = viewer.unit.max_health;
        viewer.activity.posture = PlayerResHpType::PlayerUserStanding;
    }
    h.send_tcp(state(lies + Vec3::X * 200.0, 11.0));
    assert_eq!(h.viewer_at(), lies + Vec3::X * 200.0);
    h.send_tcp(sprint);
    assert!(
        !h.instance
            .player(h.viewer)
            .unwrap()
            .player
            .unit
            .buffs
            .is_empty()
    );
    // The buff's recalc (Task 28) took the maxima of level 82, which the harness set without one:
    // full HP again, so that the town return below is judged on its own gates.
    {
        let viewer = h.instance.player_mut(h.viewer).unwrap();
        viewer.unit.health = viewer.unit.max_health;
    }
    let gate_from = h.client.delivered.len();
    h.send_tcp(gate_request());
    assert_eq!(
        h.calls_since::<pawn::ClientGateTeleportCostErrorParams>(gate_from, h.pawn_channel())
            .len(),
        1,
        "the gate request is served"
    );
    let _ = h.tcp.drain().await;
    h.send_tcp(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    let msgs = h.tcp.drain().await;
    assert_eq!(transforms(&msgs).len(), 1, "{msgs:?}");
    later(&mut h, Duration::from_secs(1));
    ask_channel_two(&mut h);
    assert!(pending(&h), "the channel change is asked of World");
}

/// The latch: a second kill of the dead player (another lethal path in the same pass, a later
/// kill) changes nothing: one death, one `Effect::LoseExp` (Task 27 applies it: one
/// `UpdateExpClinet` / `ChangeExpClinet(−221,315,968)` pair and the counter lowered once; review
/// m-2, Task 27 review I-5), one `DeathNotify`.
#[tokio::test]
async fn death_emits_lose_exp_once() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    let from = h.client.delivered.len();
    let viewer = UnitRef::Player(h.viewer);
    let hp = h.instance.player(h.viewer).unwrap().player.unit.health;
    apply(
        &mut h,
        vec![
            hit(UnitRef::Npc(npc), viewer, hp),
            hit(UnitRef::Npc(npc), viewer, hp),
            Effect::Kill {
                unit: viewer,
                killer: None,
            },
        ],
    );
    h.ack();
    let first = *h.instance.player(h.viewer).unwrap().death().unwrap();
    assert_eq!(first.lost_exp, Exp(OBSERVED_LOSS));
    assert_eq!(first.killer, Some(UnitRef::Npc(npc)));
    later(&mut h, Duration::from_secs(1));
    apply(
        &mut h,
        vec![Effect::Kill {
            unit: viewer,
            killer: Some(UnitRef::Npc(npc)),
        }],
    );
    h.ack();
    assert_eq!(
        *h.instance.player(h.viewer).unwrap().death().unwrap(),
        first
    );
    let notify: Vec<pawn::DeathNotifyParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(notify.len(), 1);
    // The loss applied once: the counter lowered once, one record pair (official frame 185019).
    let exp = h.instance.player(h.viewer).unwrap().player.exp;
    assert_eq!(exp, Exp(EXP_BEFORE_DEATH - OBSERVED_LOSS));
    let updates: Vec<pawn::UpdateExpClinetParams> = h.calls_since(from, h.pawn_channel());
    let changes: Vec<pawn::ChangeExpClinetParams> = h.calls_since(from, h.pawn_channel());
    assert_eq!(
        updates.iter().map(|u| u.i_exp).collect::<Vec<_>>(),
        [Some(EXP_BEFORE_DEATH - OBSERVED_LOSS)]
    );
    assert_eq!(
        changes.iter().map(|c| c.i_exp).collect::<Vec<_>>(),
        [Some(-OBSERVED_LOSS)]
    );
}

/// A death below level 6 and a death by another player lose nothing (HDKO F15, guessed).
#[tokio::test]
async fn a_low_level_death_loses_nothing() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    h.instance.player_mut(h.viewer).unwrap().level = 5;
    kill_viewer(&mut h, npc);
    assert_eq!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .death()
            .unwrap()
            .lost_exp,
        Exp(0)
    );
}

/// The loss never takes more than the counter holds (never a level).
#[tokio::test]
async fn the_loss_is_bounded_by_the_counter() {
    let (mut h, npc, _jobs) = harness(content(1500)).await;
    h.instance.player_mut(h.viewer).unwrap().exp = Exp(1_000);
    kill_viewer(&mut h, npc);
    assert_eq!(
        h.instance
            .player(h.viewer)
            .unwrap()
            .death()
            .unwrap()
            .lost_exp,
        Exp(1_000)
    );
}

/// The death of a player with a damage over time on it tells s2c 0x08/0x03 "cure all" (observed: the cursed
/// Priest, `official-session-mining.md` §9, frames 185016 to 185017); a death without one does not.
#[tokio::test]
async fn the_death_of_a_poisoned_player_cures_all() {
    use ro_game::magic::{OverTimeKind, OverTimeSlot};
    use ro_protocol::enums::{UserStatus, UserStatusBehaviour};
    use ro_util::Clock;
    for poisoned in [true, false] {
        let (mut h, npc, _jobs) = harness(content(1500)).await;
        if poisoned {
            let slot = OverTimeSlot {
                magic: ro_content::MagicId(1),
                owner: UnitRef::Npc(npc),
                kind: OverTimeKind::Damage,
                per_tick: 1,
                ticks_left: 10,
                next_at: h.clock.now() + Duration::from_secs(2),
                every: Duration::from_secs(2),
            };
            let to = UnitRef::Player(h.viewer);
            apply(&mut h, vec![Effect::ApplyDot { to, slot }]);
            // The start of the damage over time is told by itself (`Instance::apply_dot`).
            h.ack();
            let _ = h.tcp.drain().await;
        }
        kill_viewer(&mut h, npc);
        h.ack();
        let msgs = h.tcp.drain().await;
        let character = u32::try_from(h.character.0).unwrap();
        let cured: Vec<_> = msgs
            .iter()
            .filter_map(|m| match m {
                TcpMessage::PartyMemberStatusUpdate(s) => {
                    Some((s.character_id, s.user_status_type, s.user_status_behaviour))
                }
                _ => None,
            })
            .collect();
        let all = (
            character,
            UserStatus::UserStatusPoison,
            UserStatusBehaviour::UserStatusCureAll,
        );
        assert_eq!(cured, if poisoned { vec![all] } else { vec![] }, "{msgs:?}");
    }
}
