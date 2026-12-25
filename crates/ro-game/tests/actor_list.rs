//! The answer to the client's actor list request, c2s 0x03/0x05 (Task 38a): before the client shows
//! a level NPC it asks for its spawn record over TCP, and the NPC writes its s2c 0x03/0x05 entry.
//! Driven through the instance's tick with a player of the zone TCP login (`common/zone_join.rs`);
//! the content is in memory: three NPCs of L_Dorion (two with an init seed, values of content
//! migration 0014), its chat area and its WorldSettings. The comparison with the captured entries is
//! `actor_list_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, LevelActor, LevelSelection, NpcInitSeed, Placement, Rotation, ValueStatus, ZoneLevel,
};
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::enums::{Nation, UnitType};
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSpawnCompactRemoteList, ActorSpawnFullList,
    ActorSpawnFullListEntries, ActorSpawnFullListEntriesCharacter, PingKeepalive, Pong,
};
use ro_protocol::{TcpMessage, udp};
use ro_util::{ClientBuild, Clock, NpcId, ZoneId};

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
const NPC_IDS: ActorIdRange = ActorIdRange {
    first: 257,
    last: 8999,
};
/// The NPCs take the ids of `NPC_IDS` in actor-name order: AgathaQuest, AltheaPotionMerchant3, NPC17.
const AGATHA_ID: u64 = 257;
const ALTHEA_ID: u64 = 258;
const UNSEEDED_ID: u64 = 259;
/// An id of neither range: no actor of the instance.
const UNKNOWN_ID: u64 = 5000;
/// What the client copies into every request entry (a pointer of its own; never read).
const CLIENT_POINTER: u64 = 0x0000_01f2_3456_7890;
/// The bound of entries one player is answered per tick (`tcp_session::ACTOR_LIST_ENTRIES_PER_TICK`).
const ENTRIES_PER_TICK: usize = 64;

fn placed(name: &str, class: &str, npc: Option<i32>) -> LevelActor {
    LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        placement: (class != udp::WORLD_SETTINGS.name).then_some(Placement {
            location_cm: Vec3::new(-110_929.18, -3_495.852_5, -189.942_43),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: -164.611_05,
                roll_deg: 0.0,
            },
        }),
    }
}

/// Init seeds of content migration 0014 (Althea 7111, Agatha 7114; maximum MP 2000 observed).
fn seed(npc: i32) -> NpcInitSeed {
    let (name, npc_type, selling_group) = match npc {
        7111 => ("[Potion Merchant] Althea", 21, 253),
        7114 => ("[Quest] Agatha", 0, 0),
        _ => panic!("no seed {npc}"),
    };
    NpcInitSeed {
        npc_id: NpcId(npc),
        name: name.to_owned(),
        npc_type,
        selling_group,
        level: 70,
        title: 0,
        box_drop_type: 0,
        maximum_health: 100_000,
        maximum_mana: Some(2000),
        status: ValueStatus::Observed,
    }
}

fn content(agatha_mana: Option<i32>) -> Content {
    let mut agatha = seed(7114);
    agatha.maximum_mana = agatha_mana;
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(common::DORION),
            level_path: LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .level_actor(LEVEL, placed("NPC17", udp::NPC_C.name, Some(999_001)))
        .level_actor(
            LEVEL,
            placed("WorldSettings_1", udp::WORLD_SETTINGS.name, None),
        )
        .level_actor(
            LEVEL,
            placed("AltheaPotionMerchant3", udp::NPC_C.name, Some(7111)),
        )
        .level_actor(
            LEVEL,
            placed("ChatAreaMaradon_2", udp::CHAT_AREA_MARADON_C.name, None),
        )
        .level_actor(LEVEL, placed("AgathaQuest", udp::NPC_C.name, Some(7114)))
        .npc_init_seed(seed(7111))
        .npc_init_seed(agatha)
        .build()
        .unwrap()
}

async fn zone(agatha_mana: Option<i32>) -> zone_join::Zone {
    let setup = ZoneSetup::from_content(
        &content(agatha_mana),
        ZoneId(common::DORION),
        1,
        None,
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    zone_join::zone_with_player(setup, FIRST_ACTOR_ID, START_MS).await
}

fn request(ids: &[u64]) -> TcpMessage {
    TcpMessage::ActorListRequest(ActorListRequest {
        entries: ids
            .iter()
            .map(|&actor_id| ActorListRequestEntries {
                cached_actor_ptr: CLIENT_POINTER,
                actor_id,
            })
            .collect(),
    })
}

fn keepalive(qpc_ticks: u64) -> TcpMessage {
    TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks })
}

/// Queues `msgs` as the player's TCP input of one tick and runs the tick.
fn tick(zone: &mut zone_join::Zone, msgs: Vec<TcpMessage>) {
    for msg in msgs {
        zone.inbound
            .try_send(InstanceInput::Tcp {
                character: zone.character,
                admission: zone.admission,
                msg,
            })
            .unwrap();
    }
    zone.instance.tick(zone.clock.now());
}

/// The list of an s2c 0x03/0x05, in the 0x04 envelope or not (the frame kind compresses it from
/// `tcp.zlib.server_send_min_body` bytes on).
fn list(msg: TcpMessage) -> ActorSpawnFullList {
    match msg {
        TcpMessage::ActorSpawnFullList(list) => list,
        TcpMessage::ZlibEnvelopeS2c(envelope) => match *envelope.compressed_block {
            TcpMessage::ActorSpawnFullList(list) => list,
            other => panic!("expected 0x03/0x05 in the envelope, got {other:?}"),
        },
        other => panic!("expected 0x03/0x05, got {other:?}"),
    }
}

/// The entries of an s2c 0x03/0x05 list, or `None` for the empty 0x03/0x06 that follows it (counted
/// in `identity_lists`); any other message fails.
fn full_entries(
    msg: TcpMessage,
    identity_lists: &mut usize,
) -> Option<Vec<ActorSpawnFullListEntries>> {
    match msg {
        TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList { entries }) => {
            assert!(entries.is_empty(), "no player is named");
            *identity_lists += 1;
            None
        }
        other => Some(list(other).entries),
    }
}

/// The entry of a seeded level NPC: the form of every captured NPC entry (facts `tcp.actor.npc_*`)
/// with the seed's values.
fn npc_entry(actor_id: u64, mana: u32) -> ActorSpawnFullListEntries {
    ActorSpawnFullListEntries {
        selector: 1,
        actor_id,
        character: ActorSpawnFullListEntriesCharacter {
            max_hp: 100_000,
            hp: 100_000,
            mana,
            max_mana: mana,
            nation: Nation::All,
            unit_type: UnitType::UnitNpc,
            full_body: None,
            short_body: None,
        },
        inner_sub: 3,
        post_state_value: None,
        post_state_byte: None,
        actor_name: Some(Vec::new()),
    }
}

// covers: tcp:0x03:actor_list_request tcp:0x03:actor_spawn_full_list
#[tokio::test]
async fn level_npcs_are_answered_in_request_order() {
    let mut zone = zone(Some(2000)).await;
    // Althea, the player's own actor, an unknown id, Agatha, the NPC without a seed, Althea again.
    tick(
        &mut zone,
        vec![request(&[
            ALTHEA_ID,
            FIRST_ACTOR_ID,
            UNKNOWN_ID,
            AGATHA_ID,
            UNSEEDED_ID,
            ALTHEA_ID,
        ])],
    );
    let answer = list(zone.tcp.recv().await);
    assert_eq!(
        answer.entries,
        vec![
            npc_entry(ALTHEA_ID, 2000),
            npc_entry(AGATHA_ID, 2000),
            npc_entry(ALTHEA_ID, 2000),
        ],
        "one entry per requested seeded NPC, repeats answered again"
    );
    // Then its 0x03/0x06, empty (no player is named), as after every official answer without a
    // player (452 of 452 in `phase3-official-20261212-173003`); nothing else: the next message is the
    // ping's answer.
    assert_eq!(
        zone.tcp.recv().await,
        TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList {
            entries: Vec::new(),
        })
    );
    tick(&mut zone, vec![keepalive(7)]);
    assert_eq!(
        zone.tcp.recv().await,
        TcpMessage::Pong(Pong {
            sub_op: PingKeepalive::SUB_OPCODE,
            qpc_ticks: 7,
            widget_ping: false,
        })
    );
}

#[tokio::test]
async fn an_unobserved_maximum_mana_is_sent_as_zero() {
    // Guessed (docs/phase-1/guessed-values.md): an NPC whose npc_stat.maximum_mana is NULL.
    let mut zone = zone(None).await;
    tick(&mut zone, vec![request(&[AGATHA_ID, ALTHEA_ID])]);
    let answer = list(zone.tcp.recv().await);
    assert_eq!(
        answer.entries,
        vec![npc_entry(AGATHA_ID, 0), npc_entry(ALTHEA_ID, 2000)]
    );
}

#[tokio::test]
async fn a_request_without_a_level_npc_is_not_answered() {
    let mut zone = zone(Some(2000)).await;
    tick(
        &mut zone,
        vec![
            request(&[UNKNOWN_ID, FIRST_ACTOR_ID, UNSEEDED_ID]),
            request(&[]),
            keepalive(9),
        ],
    );
    // No list, and no violation that would close the connection: the ping is answered first.
    assert_eq!(
        zone.tcp.recv().await,
        TcpMessage::Pong(Pong {
            sub_op: PingKeepalive::SUB_OPCODE,
            qpc_ticks: 9,
            widget_ping: false,
        })
    );
    assert_eq!(zone.tcp.drain().await, []);
    assert!(zone.instance.player_id(zone.character).is_some());
}

#[tokio::test]
async fn the_entries_of_one_tick_are_bounded() {
    let mut zone = zone(Some(2000)).await;
    // Seven requests of ten entries in one tick: 70 entries asked for, the bound answers 64.
    let ten = [ALTHEA_ID; 10];
    tick(&mut zone, (0..7).map(|_| request(&ten)).collect());
    // The answers each within the long wait (a compressed list is written off the async worker,
    // `spawn_blocking`); then the drain proves that nothing more comes.
    // Each answer is followed by its empty 0x03/0x06.
    let (mut answered, mut answers, mut identity_lists) = (0, 0, 0);
    while answered < ENTRIES_PER_TICK {
        let Some(entries) = full_entries(zone.tcp.recv().await, &mut identity_lists) else {
            continue;
        };
        assert!(entries.iter().all(|e| *e == npc_entry(ALTHEA_ID, 2000)));
        answers += 1;
        answered += entries.len();
    }
    for msg in zone.tcp.drain().await {
        if let Some(entries) = full_entries(msg, &mut identity_lists) {
            answers += 1;
            answered += entries.len();
        }
    }
    assert_eq!(answered, ENTRIES_PER_TICK);
    // Six answers of ten entries and one cut to the bound's rest, every one with its 0x03/0x06.
    assert_eq!(answers, ENTRIES_PER_TICK.div_ceil(ten.len()));
    assert_eq!(identity_lists, answers);
    // The next tick answers again.
    tick(&mut zone, vec![request(&ten)]);
    assert_eq!(list(zone.tcp.recv().await).entries.len(), ten.len());
}

#[test]
fn a_request_whose_count_overruns_the_frame_is_malformed() {
    // R-PROTO-7/8: a count of three with one entry, then a count far beyond the frame.
    let mut payload = Vec::new();
    request(&[ALTHEA_ID]).encode(&mut payload).unwrap();
    assert!(ActorListRequest::decode(&payload).is_ok(), "vacuum guard");
    let mut three = payload.clone();
    three[2..6].copy_from_slice(&3u32.to_le_bytes());
    assert!(ActorListRequest::decode(&three).is_err());
    let mut huge = payload;
    huge[2..6].copy_from_slice(&u32::MAX.to_le_bytes());
    assert!(ActorListRequest::decode(&huge).is_err());
}
