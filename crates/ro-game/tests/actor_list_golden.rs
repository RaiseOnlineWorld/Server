//! Our s2c 0x03/0x05 NPC entries against the reference session (Task 38a, R-PROTO-8): the client's
//! captured actor list requests of `zone-20261204-141121-multi` are sent to our instance, and every
//! NPC entry of our answers must equal the captured one field for field, in order, with the runtime
//! actor ids normalized (`common/actor_list_golden.rs`).
//!
//! The level holds the 7 NPCs whose open the capture shows, named and numbered as there; the seed
//! values the entry carries come from the capture: `maximum_health` from the NPC's open (`MaxHp`) and
//! `maximum_mana` from its captured TCP entry. What this test checks is the form of the entry
//! (selector, nation, unit type, no body, the empty name tail), the use of the NPC's state and seed,
//! the selection of the requested NPCs and their order. That the content holds the captured values is
//! the heavy test `level_actors_content.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

#[path = "common/actor_list_golden.rs"]
mod actor_list_golden;
mod common;
#[path = "common/level_golden.rs"]
mod level_golden;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use actor_list_golden::{captured_npcs, exchanges, npc_entries, run};
use ro_content::{LevelActor, NpcInitSeed, ValueStatus};
use ro_game::zone::level_actors::LevelActorSetup;
use ro_pcap::{Fixture, assert_non_vacuous};
use ro_protocol::udp;
use ro_util::NpcId;
use std::collections::HashMap;

/// The NPC entries of the captured answers (frames 2211, 2219, 2243): 10 entries of the 7 NPC
/// actors, three of them requested twice.
const CAPTURED_NPC_ENTRIES: usize = 10;
/// The NPC actors whose open the capture shows.
const CAPTURED_NPCS: usize = 7;

#[tokio::test]
async fn npc_entries_equal_the_captured_ones() {
    let npcs = captured_npcs();
    let (_, answers, min_samples) = exchanges();
    // The maximum MP of each captured NPC actor, from its captured entry.
    let mut mana: HashMap<u64, u32> = HashMap::new();
    for entry in answers.iter().flat_map(npc_entries) {
        mana.insert(entry.actor_id, entry.character.max_mana);
    }
    let level: Vec<LevelActorSetup> = npcs
        .values()
        .map(|n| LevelActorSetup {
            is_spawned: false,
            presentation: None,
            blueprint_class: None,
            actor: LevelActor {
                actor_name: n.name.clone(),
                actor_class: udp::NPC_C.name.to_owned(),
                npc_id: Some(NpcId(n.npc)),
                placement: None,
            },
            seed: Some(NpcInitSeed {
                npc_id: NpcId(n.npc),
                name: String::new(),
                npc_type: 0,
                selling_group: 0,
                level: 0,
                title: 0,
                box_drop_type: 0,
                maximum_health: n.max_hp,
                maximum_mana: Some(i32::try_from(mana[&n.irep]).unwrap()),
                status: ValueStatus::Observed,
            }),
        })
        .collect();
    assert_eq!(level.len(), CAPTURED_NPCS, "the 7 captured NPC opens");

    let mut compared = 0;
    let mut failures = Vec::new();
    for (i, c) in run(level).await.iter().enumerate() {
        if c.ours != c.captured {
            failures.push(format!(
                "answer {i}: ours {:?}, captured {:?}",
                c.ours, c.captured
            ));
        }
        compared += c.captured.len();
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(compared, CAPTURED_NPC_ENTRIES);
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(CAPTURED_NPC_ENTRIES),
        },
    );
}
