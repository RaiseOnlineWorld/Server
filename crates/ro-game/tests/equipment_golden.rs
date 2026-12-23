//! Durability against the captures (plan Phase 3 Task 22, golden; R-PROTO-8, R-TEST-3/4): the
//! s2c 0x34/0x00 records of the Task 15a kill fixtures (`tests/golden/2026-12-04/phase3/existing/
//! combat-*.jsonl`) written again by a player whose weapon holds the captured duration (never
//! copied into the server, R-PROTO-9), and the wear of each kill against `fsd` §8. No tolerance;
//! the sample counts come first.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;
#[path = "common/item_rows.rs"]
mod item_rows;

use std::path::Path;

use item_rows::{club, equip_at, instance};
use ro_game::equipment::wear_amount;
use ro_game::item::Inventory;
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture_from};
use ro_protocol::{Dir, TcpMessage, decode_tcp};

/// The kills of each fixture (`fixtures.toml` `kills`): one s2c 0x34/0x00 each.
const KILLS: [(&str, usize); 2] = [("combat-d6b", 3), ("combat-s3", 9)];

/// The kills of the Task 15a fixtures: each 0x15/0x02 hit took the monster's whole HP (the spawn
/// entry's), so the weapon wore by that amount, clamped to the HP (`fsd` §7.2, §8.3): 20 HP -> −1
/// between consecutive kills of one weapon; the 210-HP `Manki` skill kill wears 3 (offline §7.2:
/// −3). The captured s2c 0x34/0x00 records are the player's writer's bytes for the captured
/// duration (no tolerance).
// covers: tcp:0x34:item_durability_update_self
#[test]
fn wear_uses_the_damage_after_the_clamp_to_the_targets_hp() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    let weapon = club(974_190_236, 88, 0, 0);
    let mut player = common::player(&common::warrior_row(), 1);
    let mut total = 0;
    let mut pairs = 0;
    for (tag, kills_of_fixture) in KILLS {
        let fx = load_fixture_from(&root, "existing", tag).unwrap();
        // Per kill: the monster's HP (spawn entry), the hit's damage, the durability after it.
        let mut kills: Vec<(i32, i32, i32, Vec<u8>)> = Vec::new();
        let mut hp = 0;
        for record in &fx.records {
            if record["dir"] != "s2c" {
                continue;
            }
            let bytes = hex::decode(record["payload_hex"].as_str().unwrap()).unwrap();
            // s2c 0x15/0x02: [0x15][0x02][scope][i32 attached_value = -damage] (R3-06).
            if bytes.starts_with(&[0x15, 0x02]) {
                let damage = -i32::from_le_bytes(bytes[3..7].try_into().unwrap());
                // The kill's 0x34/0x00 comes first (offline 7.2): the damage belongs to it.
                if let Some(last) = kills.last_mut()
                    && last.1 == 0
                {
                    last.1 = damage;
                }
                continue;
            }
            match decode_tcp(Dir::S2C, &bytes) {
                Ok(TcpMessage::ActorSpawnFullList(list)) => {
                    hp = i32::try_from(list.entries[0].character.hp).unwrap();
                }
                Ok(TcpMessage::ItemDurabilityUpdateSelf(update)) => {
                    kills.push((hp, 0, update.durability, bytes.clone()));
                }
                _ => {}
            }
        }
        for window in kills.windows(2) {
            let (hp, damage, before, _) = &window[0];
            let (next_hp, next_damage, after, _) = &window[1];
            assert_eq!((hp, damage), (&20, &20), "{tag}: a 20-HP kill");
            if before - after == 1 {
                assert_eq!(wear_amount((*next_damage).min(*next_hp)), 1, "{tag}");
                pairs += 1;
            }
        }
        let mut compared = 0;
        for (hp, damage, duration, bytes) in &kills {
            assert!(damage <= hp, "{tag}: the hit is the HP left");
            player.inventory = Inventory::new();
            player
                .inventory
                .place(equip_at(6), instance(7, &weapon, *duration), false)
                .unwrap();
            let ours = TcpMessage::ItemDurabilityUpdateSelf(
                player.durability_update(equip_at(6)).unwrap(),
            );
            let mut written = Vec::new();
            ours.encode(&mut written).unwrap();
            assert_eq!(&written, bytes, "{tag}: duration {duration}");
            compared += 1;
        }
        if tag == "combat-s3" {
            let (hp, damage, _, _) = kills.last().unwrap();
            assert_eq!((*hp, *damage), (210, 210), "the Manki skill kill");
            assert_eq!(wear_amount((*damage).min(*hp)), 3, "offline 7.2: -3");
        }
        // One record per kill; the fixture's lower bound counts all its records, so the guard
        // takes the kills (the pattern of `broadcast_golden`).
        assert_eq!(compared, kills_of_fixture, "{tag}");
        assert_non_vacuous(
            compared,
            &Fixture {
                records: Vec::new(),
                min_samples: fx.min_samples.min(kills_of_fixture),
            },
        );
        total += compared;
    }
    // The 12 kills' records, 8 consecutive pairs of one weapon.
    assert_eq!((total, pairs), (12, 8));
}
