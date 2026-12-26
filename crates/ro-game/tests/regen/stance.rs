//! What the clients know of a player's stance (Phase 4 Task 23; G-P3-76, G-P3-129): the replicated
//! `m_bResHpType` of its pawn, as the official server sends it (official session 2026-12-12: the own
//! pawn's update `PlayerUserSitdown` at frame 197999 beside the s2c 0x18 echo of frame 197985, and
//! `PlayerUserStanding` at the town return, frame 200455; `ro-pcap walk-zone --pawn-props`). The
//! sitter's own client sits and stands by that value (`MMOOturmaKalma` sits at 0 and stands at 1), so
//! after every end of a sitting it must know that it stands, or its next sit is never sent.

use std::time::Duration;

use glam::Vec3;
use ro_bitstream::BitWriter;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::player::AbnormalType;
use ro_game::posture::Posture;
use ro_game::teleport::TeleportKind;
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::PlayerResHpType;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::tcp::{ActorStateFlagBroadcast, SitDownRequest, StandUpRequest};
use ro_protocol::udp::{self, ModularPlayerCharacterCRep};

use crate::posture::state;
use crate::remote::{Harness, empty_setup, tuning};
use crate::ue_client::{actor_props, actor_tape, call};

const SITTING: PlayerResHpType = PlayerResHpType::PlayerUserSitdown;
const STANDING: PlayerResHpType = PlayerResHpType::PlayerUserStanding;

async fn harness() -> Harness {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    h.instance.player_mut(h.viewer).unwrap().abnormal_type = AbnormalType::Normal;
    h.update();
    let _ = h.tcp.drain().await;
    h
}

/// The values of `m_bResHpType` the client got on `channel`, in order.
fn stances(h: &Harness, channel: u32) -> Vec<PlayerResHpType> {
    h.client
        .delivered
        .iter()
        .filter(|d| d.channel == channel)
        .filter_map(actor_props::<ModularPlayerCharacterCRep>)
        .filter_map(|tape| tape.values.m_b_res_hp_type.value().copied())
        .collect()
}

/// The bits of every property update on `channel`.
fn tapes(h: &Harness, channel: u32) -> Vec<(Vec<u8>, usize)> {
    h.client
        .delivered
        .iter()
        .filter(|d| d.channel == channel && !d.open)
        .filter_map(actor_tape)
        .collect()
}

/// The captured updates of the stance alone, bit for bit: sitting (the own pawn, official session
/// 2026-12-12 frame 197999, and five other players) and standing (proxy-20261210-220526 and others,
/// e.g. frame 17319). They hold no id.
const CAPTURED_SIT: ([u8; 3], usize) = ([0xd4, 0x02, 0x00], 21);
const CAPTURED_STAND: ([u8; 3], usize) = ([0xd4, 0x00, 0x00], 21);

#[tokio::test]
async fn the_stance_updates_are_the_captured_ones() {
    let mut h = harness().await;
    let channel = h.pawn_channel();
    let before = tapes(&h, channel).len();
    sit(&mut h);
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    h.update();
    let ours = tapes(&h, channel).split_off(before);
    // The captures are of clients up to 17.0.0, where `m_bResHpType` takes 4 bits. Client 17.0.1 widens it to 5
    // (PlayerResHpType _MAX 24, catalog layer of 2026-12-23): the value is the field's last bits and the higher
    // bit is 0, so the same bytes hold one bit more.
    let width = ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C
        .fields
        .iter()
        .find(|f| f.name == "m_bResHpType")
        .and_then(|f| f.bits)
        .map(usize::from)
        .unwrap();
    assert!(width >= 4, "{width}");
    let captured =
        [CAPTURED_SIT, CAPTURED_STAND].map(|(bytes, bits)| (bytes.to_vec(), bits + width - 4));
    assert_eq!(ours, captured);
}

/// The stance the server holds.
fn held(h: &Harness) -> PlayerResHpType {
    h.instance.player(h.viewer).unwrap().player.activity.posture
}

/// The viewer sits and its client knows it.
fn sit(h: &mut Harness) {
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    h.update();
    assert_eq!(held(h), SITTING, "vacuum guard: it sits");
    assert_eq!(
        stances(h, h.pawn_channel()).last(),
        Some(&SITTING),
        "the sitter's client knows that it sits"
    );
}

/// The flags of the s2c 0x18 records about the viewer its client got since the last read.
async fn flags(h: &mut Harness) -> Vec<u8> {
    let msgs = h.tcp.drain().await;
    let actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorStateFlagBroadcast(ActorStateFlagBroadcast {
                state_flag,
                actor_id,
            }) if *actor_id == actor => Some(*state_flag),
            _ => None,
        })
        .collect()
}

// covers: tcp:0x18:stand_up_request tcp:0x18:actor_state_flag_broadcast
#[tokio::test]
async fn the_stand_up_request_ends_the_sitting_and_echoes_flag_3() {
    let mut h = harness().await;
    sit(&mut h);
    assert_eq!(flags(&mut h).await, [2]);
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    assert_eq!(held(&h), STANDING, "c2s 0x18/0x03 stands the sitter up");
    h.update();
    assert_eq!(flags(&mut h).await, [3], "the captured echo");
    assert_eq!(stances(&h, h.pawn_channel()), [SITTING, STANDING]);
    // A standing player's 0x18/0x03 is echoed as every captured c2s 0x18 was, and changes nothing.
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    assert_eq!(held(&h), STANDING);
    assert_eq!(flags(&mut h).await, [3]);
    // The next sit works: the toggle of the sit key.
    sit(&mut h);
    assert_eq!(stances(&h, h.pawn_channel()), [SITTING, STANDING, SITTING]);
}

/// A sit and a stand-up of one tick end standing, whatever the earlier stance.
#[tokio::test]
async fn a_sit_and_a_stand_up_of_one_tick_end_standing() {
    let mut h = harness().await;
    for msg in [
        TcpMessage::SitDownRequest(SitDownRequest {}),
        TcpMessage::StandUpRequest(StandUpRequest {}),
    ] {
        h.inbound
            .try_send(ro_game::instance::InstanceInput::Tcp {
                character: h.character,
                admission: h.admission,
                msg,
            })
            .unwrap();
    }
    h.tick();
    // The sit is told at the end of the tick, and only of a player that still sits.
    assert_eq!(flags(&mut h).await, [3]);
    assert_eq!(held(&h), STANDING);
}

/// `HizliKalk` ("quick stand up"), the click-to-move of a sitting player: its server Blueprint sets
/// `m_bResHpType` to 0 and sends no state flag.
// covers: rpc:ModularPlayerCharacter_C.HizliKalk
#[tokio::test]
async fn the_quick_stand_up_ends_the_sitting_without_an_echo() {
    let mut h = harness().await;
    let quick = |h: &mut Harness| {
        let fields: [BitWriter; 1] = [call(
            &pawn::HizliKalkParams {},
            &udp::MODULAR_PLAYER_CHARACTER_C,
        )];
        let channel = h.pawn_channel();
        let bunch = h.client.actor_calls(channel, true, &fields);
        h.send(&[bunch]);
    };
    // Standing: nothing.
    quick(&mut h);
    assert_eq!(held(&h), STANDING);
    sit(&mut h);
    let _ = h.tcp.drain().await;
    quick(&mut h);
    assert_eq!(held(&h), STANDING);
    h.update();
    assert_eq!(flags(&mut h).await, [0_u8; 0], "no flag");
    assert_eq!(stances(&h, h.pawn_channel()), [SITTING, STANDING]);
}

/// The effect that ends the viewer's sitting.
type End = fn(&Harness) -> Effect;

/// Every end of a sitting that the server decides reaches the sitter's client, and the next sit is
/// served: a move, a hit, a teleport, the server's own stand-up (an accepted cast) and a death. The
/// dead stance itself is never replicated (no captured update carries it; the death's own records
/// tell it).
#[tokio::test]
async fn the_client_knows_that_it_stands_after_every_end_of_a_sitting() {
    let ends: [(&str, End); 4] = [
        ("hit", |h| Effect::Damage {
            from: UnitRef::Player(h.viewer),
            to: UnitRef::Player(h.viewer),
            amount: 1,
            kind: DamageKind::Basic,
            magic: None,
        }),
        ("teleport", |h| Effect::Teleported {
            unit: UnitRef::Player(h.viewer),
            kind: TeleportKind::Town,
        }),
        ("accepted cast", |h| Effect::SetPosture {
            player: h.viewer,
            posture: Posture::Standing,
        }),
        ("death", |h| Effect::Kill {
            unit: UnitRef::Player(h.viewer),
            killer: None,
        }),
    ];
    for (end, effect) in ends {
        let mut h = harness().await;
        sit(&mut h);
        let effect = effect(&h);
        h.instance.apply(&mut vec![effect]);
        assert_ne!(held(&h), SITTING, "vacuum guard: {end} ends it");
        h.update();
        assert_eq!(
            stances(&h, h.pawn_channel()),
            [SITTING, STANDING],
            "{end}: the client knows"
        );
        if end != "death" {
            sit(&mut h);
        }
    }
    // A move, over the wire.
    let mut h = harness().await;
    sit(&mut h);
    h.clock.advance(Duration::from_secs(1));
    let to = h.viewer_at() + Vec3::X * 100.0;
    h.send_tcp(state(to, 1.0));
    assert_eq!(h.viewer_at(), to, "vacuum guard: the move is accepted");
    h.update();
    assert_eq!(stances(&h, h.pawn_channel()), [SITTING, STANDING], "move");
    sit(&mut h);
}

/// Observers: the pawn of a player that sits replicates its stance, an observer that comes later gets
/// it in the pawn's open, and a pawn whose stance never changed replicates none (the default).
#[tokio::test]
async fn observers_know_the_stance_from_the_pawn() {
    let mut h = harness().await;
    let near = h.viewer_at() + Vec3::X * 1000.0;
    let (b, ids) = h.subject(near);
    h.update();
    let channel = h.channel_of(ids.pawn);
    assert_eq!(stances(&h, channel), [], "the default is not sent");
    let set = |h: &mut Harness, posture| {
        h.instance
            .apply(&mut vec![Effect::SetPosture { player: b, posture }]);
        h.update();
    };
    set(&mut h, Posture::Sitting);
    assert_eq!(stances(&h, channel), [SITTING]);
    // Out of view and back: the open carries it.
    h.move_to(b, h.viewer_at() + Vec3::X * 9000.0);
    h.update();
    h.move_to(b, near);
    h.update();
    assert_eq!(h.opens_of(ids.pawn).len(), 2, "vacuum guard: opened again");
    let opened = crate::remote::pawn_open(&h.client.delivered[h.opens_of(ids.pawn)[1]]).1;
    assert_eq!(opened.values.m_b_res_hp_type.value(), Some(&SITTING));
    set(&mut h, Posture::Standing);
    assert_eq!(stances(&h, h.channel_of(ids.pawn)).last(), Some(&STANDING));
}

/// A sit that the server ends in its own tick is not told at all, neither to the player nor to an
/// observer: flag 2 would play the sit animation, and the replicated stance, which would end it, never
/// changed (0 before the tick and after it).
#[tokio::test]
async fn a_sit_that_ends_in_its_own_tick_plays_no_animation() {
    type Ends = fn(&Harness) -> Option<Effect>;
    let ends: [(&str, Ends, bool); 4] = [
        ("nothing", |_| None, true),
        (
            "hit",
            |h| {
                Some(Effect::Damage {
                    from: UnitRef::Player(h.viewer),
                    to: UnitRef::Player(h.viewer),
                    amount: 1,
                    kind: DamageKind::Basic,
                    magic: None,
                })
            },
            false,
        ),
        (
            "teleport",
            |h| {
                Some(Effect::Teleported {
                    unit: UnitRef::Player(h.viewer),
                    kind: TeleportKind::Town,
                })
            },
            false,
        ),
        (
            "death",
            |h| {
                Some(Effect::Kill {
                    unit: UnitRef::Player(h.viewer),
                    killer: None,
                })
            },
            false,
        ),
    ];
    for (end, effect, sits) in ends {
        let mut h = harness().await;
        let at = h.viewer_at() + Vec3::Y * 200.0;
        let mut other = h.zone_login("observer", at).await;
        let id = h.instance.player_id(other.character).unwrap();
        h.instance.set_view_ready(id);
        h.update();
        let _ = (flags(&mut h).await, other.tcp.drain().await);
        let mut effects = vec![Effect::SetPosture {
            player: h.viewer,
            posture: Posture::Sitting,
        }];
        effects.extend(effect(&h));
        h.instance.apply(&mut effects);
        assert_eq!(held(&h) == SITTING, sits, "vacuum guard: {end}");
        h.update();
        let told: &[u8] = if sits { &[2] } else { &[] };
        assert_eq!(flags(&mut h).await, told, "{end}: the player");
        let seen = other
            .tcp
            .drain()
            .await
            .iter()
            .filter(|m| matches!(m, TcpMessage::ActorStateFlagBroadcast(_)))
            .count();
        assert_eq!(seen, told.len(), "{end}: the observer");
    }
}

/// A dead player neither stands up nor releases a skill lock for its observers: the client's own gate
/// (`IdleKalk`: not dead) sends none.
#[tokio::test]
async fn a_dead_player_stands_up_for_nobody() {
    let mut h = harness().await;
    h.instance.apply(&mut vec![Effect::Kill {
        unit: UnitRef::Player(h.viewer),
        killer: None,
    }]);
    let _ = flags(&mut h).await;
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    h.send_tcp(TcpMessage::SendRemoveSkillLock(
        ro_protocol::tcp::SendRemoveSkillLock { skill_id: 0 },
    ));
    let told: Vec<TcpMessage> = h
        .tcp
        .drain()
        .await
        .into_iter()
        .filter(|m| {
            matches!(
                m,
                TcpMessage::ActorStateFlagBroadcast(_) | TcpMessage::SkillLockRemovedBroadcast(_)
            )
        })
        .collect();
    assert!(told.is_empty(), "{told:?}");
}

/// Every accepted sit and its end are in the `debug` log: the build the user tested showed neither, so
/// "no request arrived" could not be told from "the request changed nothing the client sees".
#[tokio::test]
async fn an_accepted_sit_is_logged() {
    let mut h = harness().await;
    let (logs, guard) = crate::harness::capture_logs();
    sit(&mut h);
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    drop(guard);
    let text = logs.text();
    let count = |what: &str| text.lines().filter(|l| l.contains(what)).count();
    assert_eq!((count("sat down"), count("stood up")), (1, 1), "{text}");
}

/// Q-SIT: the two `debug` lines that decide why a client sends no sit: the motion it last reported
/// when a c2s 0x18 arrives, and its first state after a placement (its sit key is refused while the
/// pawn's velocity is not 0).
#[tokio::test]
async fn the_log_shows_the_motion_the_client_reports() {
    let mut h = harness().await;
    let (logs, guard) = crate::harness::capture_logs();
    let unit = UnitRef::Player(h.viewer);
    let moving = |h: &Harness, ts: f64, z: u8| {
        let TcpMessage::PositionSmoothsyncState(mut msg) = state(h.viewer_at(), ts) else {
            unreachable!()
        };
        let s = &mut msg.smooth_sync_state;
        s.sync_flags = 0x01 | 0x02 | 0x08 | 0x20;
        s.velocity_x_byte = Some(128);
        s.velocity_y_byte = Some(128);
        s.velocity_z_byte = Some(z);
        s.movement_mode = Some(ro_protocol::enums::EMovementMode::MoveFalling);
        TcpMessage::PositionSmoothsyncState(msg)
    };
    h.instance.apply(&mut vec![Effect::Teleported {
        unit,
        kind: TeleportKind::Town,
    }]);
    h.instance.player_mut(h.viewer).unwrap().unit.reset_motion();
    let first = moving(&h, 1.0, 100);
    h.send_tcp(first);
    let second = moving(&h, 2.0, 100);
    h.send_tcp(second);
    h.send_tcp(TcpMessage::StandUpRequest(StandUpRequest {}));
    drop(guard);
    let text = logs.text();
    let motion: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("client motion"))
        .collect();
    assert_eq!(motion.len(), 1, "the first state alone: {text}");
    assert!(
        motion[0].contains("after_placement=true") && motion[0].contains("MoveFalling"),
        "{}",
        motion[0]
    );
    let flag = text
        .lines()
        .find(|l| l.contains("actor state flag (0x18)"))
        .unwrap();
    assert!(
        flag.contains("flag=3") && flag.contains("MoveFalling") && flag.contains("velocity=Some"),
        "{flag}"
    );
}
