//! The reference session of the actor list tests (Task 38a): the client's captured c2s 0x03/0x05
//! requests and the server's s2c 0x03/0x05 answers of `tests/golden/2026-12-04/tcp-frames.jsonl`
//! (capture `zone-20261204-141121-multi`), the captured NPC opens of the same session
//! (`udp-bunches.jsonl`, which tie an NPC's runtime actor id, its `IRep`, to its actor name), and a run
//! of our instance that answers the same requests. Shared by `actor_list_golden.rs` (NPC values from
//! the capture) and `level_actors_content.rs` (the imported content).
//!
//! Normalization: actor ids are runtime ids (K94 P5). A captured NPC id becomes our id of the NPC of
//! the same actor name before the request is sent, and ours becomes the captured one again before the
//! comparison; any other captured id (a player of the official session) is sent as it is, which our
//! instance does not know (no entry). Our answers hold the NPC entries only (other players are
//! Phase 2), so they are compared with the NPC entries of the captured answer, in order.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::level_golden::{export_names, npc_opens, records};
use crate::zone_join;
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::zone::level_actors::LevelActorSetup;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_pcap::load_fixture;
use ro_protocol::enums::UnitType;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    ActorListRequest, ActorListRequestEntries, ActorSpawnFullList, ActorSpawnFullListEntries,
    PingKeepalive,
};
use ro_protocol::udp::{self, SocialGameStateCRep};
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{Clock, ZoneId};
use std::collections::HashMap;

/// The capture whose UDP opens name the NPC actor ids of its TCP lists.
pub const SESSION: &str = "zone-20261204-141121-multi";
pub const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
pub const FIRST_ACTOR_ID: u64 = 9000;
/// Our first NPC actor id (NPCs take ids in actor-name order).
pub const FIRST_NPC_ID: u64 = 257;
pub const START_MS: i64 = 1_796_000_000_000;

/// A captured NPC: its actor name, NPC id, `MaxHp` of its open and runtime actor id.
#[derive(Debug, Clone)]
pub struct CapturedNpc {
    pub name: String,
    pub npc: i32,
    pub max_hp: i32,
    pub irep: u64,
}

/// The NPC opens of the session, by captured actor id.
pub fn captured_npcs() -> HashMap<u64, CapturedNpc> {
    let (recs, _) = records();
    let names = export_names(&recs);
    npc_opens(&recs)
        .into_iter()
        .map(|o| {
            let irep = u64::try_from(o.irep).unwrap();
            (
                irep,
                CapturedNpc {
                    name: names[&o.actor].0.clone(),
                    npc: o.npc,
                    max_hp: o.max_hp,
                    irep,
                },
            )
        })
        .collect()
}

/// The session's c2s 0x03/0x05 requests and s2c 0x03/0x05 answers, each in capture order, and the
/// fixture's `min_samples`.
pub fn exchanges() -> (Vec<ActorListRequest>, Vec<ActorSpawnFullList>, usize) {
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let mut requests = Vec::new();
    let mut answers = Vec::new();
    for r in &fx.records {
        if !r["source_ref"].as_str().unwrap().starts_with(SESSION) {
            continue;
        }
        let payload = hex::decode(r["payload_hex"].as_str().unwrap()).unwrap();
        let dir = if r["dir"].as_str().unwrap() == "c2s" {
            Dir::C2S
        } else {
            Dir::S2C
        };
        let msg = match decode_tcp(dir, &payload).unwrap() {
            TcpMessage::ZlibEnvelopeS2c(env) => *env.compressed_block,
            other => other,
        };
        match msg {
            TcpMessage::ActorListRequest(req) => requests.push(req),
            TcpMessage::ActorSpawnFullList(list) => answers.push(list),
            _ => {}
        }
    }
    (requests, answers, fx.min_samples)
}

/// The NPC entries of a list.
pub fn npc_entries(list: &ActorSpawnFullList) -> Vec<ActorSpawnFullListEntries> {
    list.entries
        .iter()
        .filter(|e| e.character.unit_type == UnitType::UnitNpc)
        .cloned()
        .collect()
}

/// Our actor id of every NPC of `level`: from [`FIRST_NPC_ID`] in actor-name order (byte order).
pub fn our_ids(level: &[LevelActorSetup]) -> HashMap<String, u64> {
    let mut names: Vec<&str> = level
        .iter()
        .filter(|s| s.actor.actor_class == udp::NPC_C.name)
        .map(|s| s.actor.actor_name.as_str())
        .collect();
    names.sort_unstable();
    names
        .into_iter()
        .zip(FIRST_NPC_ID..)
        .map(|(n, id)| (n.to_owned(), id))
        .collect()
}

/// One captured exchange compared: the captured NPC entries and ours, normalized to captured ids.
pub struct Compared {
    pub captured: Vec<ActorSpawnFullListEntries>,
    pub ours: Vec<ActorSpawnFullListEntries>,
}

/// Runs our instance with `level` and the player of a zone TCP login, sends it every captured request
/// (one per tick, each followed by a keepalive that marks the end of its answer) and pairs our NPC
/// entries with the captured answer's.
pub async fn run(level: Vec<LevelActorSetup>) -> Vec<Compared> {
    let npcs = captured_npcs();
    let (requests, answers, _) = exchanges();
    assert_eq!(requests.len(), answers.len(), "one answer per request");
    let ids = our_ids(&level);
    let to_ours: HashMap<u64, u64> = npcs.values().map(|n| (n.irep, ids[&n.name])).collect();
    let to_captured: HashMap<u64, u64> = to_ours.iter().map(|(c, o)| (*o, *c)).collect();
    let setup = ZoneSetup {
        zone: ZoneId(crate::common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: LEVEL.to_owned(),
        world_settings: None,
        level_actors: level,
        npc_actor_ids: ActorIdRange {
            first: FIRST_NPC_ID,
            last: FIRST_ACTOR_ID - 1,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    };
    let mut zone = zone_join::zone_with_player(setup, FIRST_ACTOR_ID, START_MS).await;
    let mut out = Vec::new();
    for (i, (request, answer)) in requests.iter().zip(&answers).enumerate() {
        assert_eq!(
            request.entries.len(),
            answer.entries.len(),
            "request {i} pairs with its answer"
        );
        let entries = request
            .entries
            .iter()
            .map(|e| {
                let actor_id = match to_ours.get(&e.actor_id) {
                    Some(ours) => *ours,
                    None => {
                        // A player of the official session: no actor of ours.
                        assert!(
                            !to_captured.contains_key(&e.actor_id) && e.actor_id != FIRST_ACTOR_ID,
                            "captured id {} collides with one of ours",
                            e.actor_id
                        );
                        e.actor_id
                    }
                };
                ActorListRequestEntries {
                    cached_actor_ptr: e.cached_actor_ptr,
                    actor_id,
                }
            })
            .collect();
        let qpc_ticks = u64::try_from(i).unwrap();
        for msg in [
            TcpMessage::ActorListRequest(ActorListRequest { entries }),
            TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks }),
        ] {
            zone.inbound
                .try_send(InstanceInput::Tcp {
                    character: zone.character,
                    admission: zone.admission,
                    msg,
                })
                .unwrap();
        }
        zone.instance.tick(zone.clock.now());
        let mut ours = Vec::new();
        loop {
            let list = match zone.tcp.recv().await {
                TcpMessage::Pong(pong) => {
                    assert_eq!(pong.qpc_ticks, qpc_ticks);
                    break;
                }
                TcpMessage::ActorSpawnFullList(list) => list,
                // The 0x03/0x06 after every answer: empty, as our answers name no player.
                TcpMessage::ActorSpawnCompactRemoteList(identities) => {
                    assert!(identities.entries.is_empty(), "{identities:?}");
                    continue;
                }
                TcpMessage::ZlibEnvelopeS2c(env) => match *env.compressed_block {
                    TcpMessage::ActorSpawnFullList(list) => list,
                    other => panic!("unexpected {other:?}"),
                },
                other => panic!("unexpected {other:?}"),
            };
            for mut entry in list.entries {
                entry.actor_id = to_captured[&entry.actor_id];
                ours.push(entry);
            }
        }
        out.push(Compared {
            captured: npc_entries(answer),
            ours,
        });
    }
    out
}
