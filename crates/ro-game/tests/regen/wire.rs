//! The records of regeneration and sitting on the wire, for the viewer of a zone TCP login joined over
//! UDP (harness `common/remote.rs`): the owner's s2c 0x08/0x00 and 0x08/0x01 of a tick (captured:
//! `official-session-mining.md` §7), the s2c 0x18 echo of a sit to the sitter and its observers, the
//! stance in the sitter's s2c 0x03/0x05 entry; the round trips and the malformed frames (R-PROTO-8).

use std::time::Duration;

use glam::Vec3;
use ro_game::effect::Effect;
use ro_game::player::AbnormalType;
use ro_game::posture::Posture;
use ro_protocol::enums::PlayerResHpType;
use ro_protocol::tcp::{
    ActorStateFlagBroadcast, PartyMemberHpUpdate, PartyMemberMpUpdate, SitDownRequest,
};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

use crate::remote::{Harness, VIEWER, empty_setup, tuning};

/// `RegenIntervalMs` as seeded.
const INTERVAL: Duration = Duration::from_millis(5000);

fn encode(msg: &TcpMessage) -> Vec<u8> {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

/// The viewer as the observation Priest at the sit: level 82, HP 2089 of 4154, MP 1063 of 3336.
async fn viewer() -> Harness {
    let mut h = Harness::new(empty_setup(), &tuning(128, 0)).await;
    let player = h.instance.player_mut(h.viewer).unwrap();
    player.abnormal_type = AbnormalType::Normal;
    player.level = 82;
    player.unit.max_health = 4154;
    player.unit.health = 2089;
    player.unit.max_mana = 3336;
    player.unit.mana = 1063;
    let _ = h.tcp.drain().await;
    h
}

/// The HP and MP records among `msgs` and any s2c 0x15/0x02, in order.
fn vitals(msgs: &[TcpMessage]) -> Vec<&TcpMessage> {
    msgs.iter()
        .filter(|m| {
            matches!(
                m,
                TcpMessage::PartyMemberHpUpdate(_)
                    | TcpMessage::PartyMemberMpUpdate(_)
                    | TcpMessage::NameMessageHp2(_)
            )
        })
        .collect()
}

// covers: tcp:0x08:party_member_hp_update tcp:0x08:party_member_mp_update tcp:0x18:sit_down_request
#[tokio::test]
async fn owner_receives_hp_and_mp_as_0x08() {
    let mut h = viewer().await;
    let character = h.instance.player(h.viewer).unwrap().player.character.0;
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    let _ = h.tcp.drain().await;
    h.clock.advance(INTERVAL);
    h.ack();
    let msgs = h.tcp.drain().await;
    // Sitting: s2c 0x08/0x00 (+309), then 0x08/0x01 (+153), as captured (the MP record one frame
    // after the HP record); no s2c 0x15/0x02.
    let records = vitals(&msgs);
    assert_eq!(
        records,
        [
            &TcpMessage::PartyMemberHpUpdate(PartyMemberHpUpdate {
                character_id: u32::try_from(character).unwrap(),
                max_hp: 4154,
                hp: 2398,
            }),
            &TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
                character_id: u32::try_from(character).unwrap(),
                max_mp: 3336,
                mp: 1216,
                need_equip_repair: 0,
                need_weapon_repair: 0,
            }),
        ],
        "{msgs:?}"
    );
    // Standing again: the MP record alone (+42), no HP.
    h.instance.apply(&mut vec![Effect::SetPosture {
        player: h.viewer,
        posture: Posture::Standing,
    }]);
    h.clock.advance(INTERVAL);
    h.ack();
    let msgs = h.tcp.drain().await;
    let records = vitals(&msgs);
    assert_eq!(records.len(), 1, "{msgs:?}");
    let TcpMessage::PartyMemberMpUpdate(mp) = records[0] else {
        panic!("{msgs:?}");
    };
    assert_eq!(mp.mp, 1216 + 42);
    // Full MP and HP standing: nothing.
    {
        let unit = &mut h.instance.player_mut(h.viewer).unwrap().unit;
        unit.mana = unit.max_mana;
    }
    h.clock.advance(INTERVAL);
    h.ack();
    assert!(vitals(&h.tcp.drain().await).is_empty());
}

// covers: tcp:0x18:actor_state_flag_broadcast
#[tokio::test]
async fn observers_see_the_posture() {
    let mut h = viewer().await;
    let mut other = h.zone_login("observer", VIEWER + Vec3::Y * 200.0).await;
    let id = h.instance.player_id(other.character).unwrap();
    h.instance.set_view_ready(id);
    h.update();
    let _ = other.tcp.drain().await;
    let viewer_actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    let echo = TcpMessage::ActorStateFlagBroadcast(ActorStateFlagBroadcast {
        state_flag: 2,
        actor_id: viewer_actor,
    });
    // The sitter and the observer get s2c 0x18 with flag 2 and the sitter's actor id.
    let own = h.tcp.drain().await;
    assert_eq!(
        own.iter().filter(|m| **m == echo).count(),
        1,
        "the sitter: {own:?}"
    );
    let seen = other.tcp.drain().await;
    assert_eq!(
        seen.iter().filter(|m| **m == echo).count(),
        1,
        "the observer: {seen:?}"
    );
    // A viewer that sees the sitter later reads the stance from its s2c 0x03/0x05 entry.
    let entry = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .remote_full_entry()
        .unwrap();
    let body = entry.character.full_body.unwrap();
    assert_eq!(body.res_hp_type, PlayerResHpType::PlayerUserSitdown);
    // No s2c 0x84 for the stance (none in the 16 official sessions).
    assert!(
        !own.iter()
            .chain(&seen)
            .any(|m| matches!(m, TcpMessage::ActorResHpTypeUpdate(_)))
    );
}

/// Review m-1: only a sit that takes place is echoed: not a second sit of a sitting player, not a sit
/// that apply drops (the player died earlier in the same pass).
#[tokio::test]
async fn only_a_sit_that_takes_place_is_echoed() {
    let mut h = viewer().await;
    let actor = h.instance.player(h.viewer).unwrap().player.actor_id.get();
    let echoes = |msgs: &[TcpMessage]| {
        msgs.iter()
            .filter(|m| {
                matches!(m, TcpMessage::ActorStateFlagBroadcast(e) if e.state_flag == 2 && e.actor_id == actor)
            })
            .count()
    };
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    assert_eq!(echoes(&h.tcp.drain().await), 1, "the sit");
    h.send_tcp(TcpMessage::SitDownRequest(SitDownRequest {}));
    assert_eq!(
        echoes(&h.tcp.drain().await),
        0,
        "a second sit changes nothing"
    );
    h.instance.apply(&mut vec![Effect::SetPosture {
        player: h.viewer,
        posture: Posture::Standing,
    }]);
    h.instance.apply(&mut vec![
        Effect::Kill {
            unit: ro_game::unit::UnitRef::Player(h.viewer),
            killer: None,
        },
        Effect::SetPosture {
            player: h.viewer,
            posture: Posture::Sitting,
        },
    ]);
    h.ack();
    assert_eq!(echoes(&h.tcp.drain().await), 0, "a sit dropped in apply");
}

/// R-PROTO-8: the sit request and the two records of a tick round trip; a frame one byte short or
/// long is refused.
#[test]
fn regen_records_round_trip_and_refuse_malformed_frames() {
    let sit = TcpMessage::SitDownRequest(SitDownRequest {});
    let bytes = encode(&sit);
    assert_eq!(bytes, [0x18, 0x02]);
    assert_eq!(decode_tcp(Dir::C2S, &bytes).unwrap(), sit);
    assert!(decode_tcp(Dir::C2S, &[0x18, 0x02, 0x00]).is_err(), "long");
    for msg in [
        TcpMessage::PartyMemberHpUpdate(PartyMemberHpUpdate {
            character_id: 77,
            max_hp: 4154,
            hp: 2398,
        }),
        TcpMessage::PartyMemberMpUpdate(PartyMemberMpUpdate {
            character_id: 77,
            max_mp: 3336,
            mp: 1216,
            need_equip_repair: 0,
            need_weapon_repair: 0,
        }),
    ] {
        let bytes = encode(&msg);
        assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), msg);
        assert!(
            decode_tcp(Dir::S2C, &bytes[..bytes.len() - 1]).is_err(),
            "{msg:?} short"
        );
        let mut long = bytes.clone();
        long.push(0);
        assert!(decode_tcp(Dir::S2C, &long).is_err(), "{msg:?} long");
    }
}
