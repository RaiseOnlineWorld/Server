//! The loot answers the server writes against the official session 2026-12-12 (plan Phase 3 Task
//! 30, golden; `tests/golden/2026-12-04/phase3/official/udp-loot.jsonl`, cut by `ro-pcap
//! convert-loot`): every captured `OpenLootContainer` is written again by the box entity from the
//! lean contents it shows (an entry to take, or a taken one), every `DropItemSucces` by the player
//! from its slot and every gold pick-up's `ChangeGoldClinetSend` from its amount and balance, and
//! each must be the captured parameter bits. The box location is the captured one: the server
//! holds positions as `f32`, the official server sent `f64` values no `f32` holds, so the location's
//! bits are the one part not compared (the entity's location writer is the generated `vector`).
//!
//! The record count is checked first (R-TEST-3).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

mod common;

use std::collections::BTreeMap;
use std::path::Path;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_bitstream::{BitReader, BitWriter};
use ro_content::Expiration;
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef};
use ro_game::loot::container::{BoxContents, EntryState, LootEntry};
use ro_game::loot::{DropEntry, LootBox, LootBoxId};
use ro_game::player::RuneSlot;
use ro_game::shop::wire::GoldChangeKind;
use ro_net_ue::NetGuid;
use ro_pcap::{assert_non_vacuous, load_fixture_from};
use ro_protocol::enums::ItemFlag;
use ro_protocol::rep::{RepContext, Rpc};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};
use ro_util::{Gold, ItemId, ItemSerial};
use serde_json::Value;

struct NoRefs;

impl RepContext for NoRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// The parameter bits of a captured field (its last `param_bits` bits).
fn captured_params(record: &Value) -> Vec<bool> {
    let n = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
    let p = usize::try_from(record["param_bits"].as_u64().unwrap()).unwrap();
    let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
    let mut r = BitReader::new(&bytes, n);
    let all: Vec<bool> = (0..n).map(|_| r.read_bit().unwrap()).collect();
    all[n - p..].to_vec()
}

fn reader_of(bits: &[bool]) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    for b in bits {
        w.write_bit(*b);
    }
    let n = w.num_bits();
    (w.finish(false), n)
}

/// The bits `rpc` writes with the engine's send rules.
fn written<R: Rpc>(rpc: &R) -> Vec<bool> {
    let mut w = BitWriter::new();
    rpc.write_params(&mut w, &mut NoRefs).unwrap();
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

/// A box whose list is `entries`, as the official box showed it.
fn box_of(entries: Vec<LootEntry>) -> LootBox {
    let now = Instant::now();
    let mut keys: slotmap::SlotMap<ro_game::npc::NpcKey, ()> = slotmap::SlotMap::with_key();
    LootBox {
        id: LootBoxId(1),
        position: Vec3::ZERO,
        victim_at: Vec3::ZERO,
        monster: keys.insert(()),
        instigator: NetGuid::NULL,
        template: ro_util::NpcId(1),
        owner: None,
        owner_name: String::new(),
        owner_party: -1,
        loot_list: Vec::new(),
        contents: BoxContents::Shared(entries),
        created_at: now,
        owner_until: now,
        expires_at: now + Duration::from_secs(30),
        life: Duration::from_secs(30),
        restarted: false,
        is_magic_opened: false,
        box_type: 0,
        net_guid: NetGuid::NULL,
    }
}

/// The wire's "no expiry" of an item: `ExpirationTime` 0 (item_instance.md `expires_at`: "NULL =
/// never, sent as 0", observed). A captured item with it has no expiry, and our writer must write
/// exactly these bytes for it; any other captured value is a time.
const WIRE_NO_EXPIRY: i32 = 0;

/// The canonical form of the captured ends of `item`: the capture names them in the server's local time,
/// 3 hours ahead (docs/phase-4/wire-times.md), memory holds UTC.
fn in_utc(item: &mut ItemInstance) {
    const AHEAD_S: i32 = 3 * 3600;
    item.expires_at = item
        .expires_at
        .map(|end| end - jiff::SignedDuration::from_secs(i64::from(AHEAD_S)));
    if ro_game::item::bound::end(item).is_some() {
        item.remaining_rental_time -= AHEAD_S;
    }
}

/// `player` holding, alone, the item a captured `InventorySlotInfo` shows, in its inventory slot:
/// what our writers read to write the record again. Serial 0 is the writer's rule for a plain
/// stack (item_instance.md section 4): such an item is placed as a stack. The captured expiry
/// decides the item's own: none for the wire's "no expiry", else that time. It is never adapted to
/// what our writer writes, so a wrong "no expiry" of the writer fails the comparison (final
/// re-review N-4); `timed` counts the items placed with a time.
fn holding(
    player: &ro_game::player::Player,
    slot: &ro_protocol::structs::InventorySlotInfo,
    timed: &mut usize,
) -> (ro_game::player::Player, SlotRef) {
    let at = SlotRef::new(
        Container::Inventory,
        u16::try_from(slot.slot_number).unwrap(),
    )
    .unwrap();
    let stack = slot.serial_num == 0;
    let serial = if stack { 1 } else { slot.serial_num };
    let mut item = ItemInstance::plain(
        ItemSerial(serial),
        ItemId(slot.item_num),
        u32::try_from(slot.amount).unwrap(),
        slot.duration,
    );
    item.flag = ItemFlag::try_from(slot.b_flag).unwrap();
    item.remaining_rental_time = slot.remaining_rental_time;
    let r = &slot.ruin;
    item.runes = [&r.slot1, &r.slot2, &r.slot3, &r.slot4].map(|rune| RuneSlot {
        is_empty: rune.is_slot_empty,
        is_open: rune.is_slot_open,
        kind: rune.slot_type,
        value: rune.slot_value,
        limited: rune.limited_slot,
        flag: rune.ruin_flag,
        expiration_time: rune.ruin_expiration_time,
    });
    if slot.expiration_time != WIRE_NO_EXPIRY {
        item.expires_at =
            Some(jiff::Timestamp::from_second(i64::from(slot.expiration_time)).unwrap());
        *timed += 1;
    }
    in_utc(&mut item);
    let mut holder = player.clone();
    holder.inventory = Inventory::new();
    holder.inventory.place(at, item, stack).unwrap();
    (holder, at)
}

#[test]
fn the_loot_answers_are_written_as_captured() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3");
    let fx = load_fixture_from(&root, "official", "udp-loot").unwrap();
    let player = common::player(&common::warrior_row(), 1);
    let mut players: slotmap::SlotMap<ro_game::unit::PlayerId, ()> = slotmap::SlotMap::with_key();
    let looter = players.insert(());
    let mut per_rpc: BTreeMap<String, usize> = BTreeMap::new();
    let mut timed = 0_usize;
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        let rpc = record["rpc"].as_str().unwrap();
        let captured = captured_params(record);
        let (bytes, n) = reader_of(&captured);
        let ours = match rpc {
            "OpenLootContainer" => {
                let open =
                    pawn::OpenLootContainerParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
                let entries = open
                    .items_array
                    .clone()
                    .unwrap_or_default()
                    .iter()
                    .map(|e| LootEntry {
                        drop: DropEntry {
                            item: ItemId(e.item_num),
                            count: e.amount,
                            duration: e.duration,
                            // A captured end is local time, 3 hours ahead of the UTC the entry holds.
                            expiration: match Expiration::from_stored(e.expiration_time) {
                                Some(Expiration::UnixSeconds(_)) => e.expiration_time - 3 * 3600,
                                _ => e.expiration_time,
                            },
                            ..DropEntry::EMPTY
                        },
                        state: if e.item_num == 0 {
                            EntryState::Taken
                        } else {
                            EntryState::Available
                        },
                    })
                    .collect();
                let mut params = box_of(entries)
                    .open_container(looter, ro_game::server_zone::ServerZone::default())
                    .unwrap();
                params.location = open.location;
                written(&params)
            }
            "DropItemSucces" => {
                let taken =
                    pawn::DropItemSuccesParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
                let slot = usize::try_from(taken.slot.unwrap_or(0)).unwrap();
                written(&player.loot_taken(slot).unwrap())
            }
            "ChangeGoldClinetSend" => {
                let gold = pawn::ChangeGoldClinetSendParams::decode(&mut BitReader::new(&bytes, n))
                    .unwrap();
                let mut holder = player.clone();
                holder.gold = Gold(i64::try_from(gold.current_gold.unwrap()).unwrap());
                let amount = Gold(i64::try_from(gold.new_gold.unwrap()).unwrap());
                written(
                    &holder
                        .gold_change(GoldChangeKind::Loot, amount, Gold(2_100_000_000))
                        .unwrap(),
                )
            }
            // Task 23's record (the shop delivers with it too): its loot form is Picket true
            // (`Player::picked_up`), the shop's Picket false (`Player::received_loot`); both are
            // written by our writers from the item the captured slot shows (T30 m-4).
            "ClientReceiveLoot" => {
                let got =
                    pawn::ClientReceiveLootParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
                let slot = got.new_item.clone().unwrap();
                let (holder, at) = holding(&player, &slot, &mut timed);
                let params = if got.picket {
                    holder.picked_up(at).unwrap()
                } else {
                    holder.received_loot(at).unwrap()
                };
                written(&params)
            }
            other => panic!("rpc {other}"),
        };
        assert_eq!(ours, captured, "{source}: {rpc}");
        *per_rpc.entry(rpc.to_owned()).or_default() += 1;
    }
    assert_eq!(per_rpc["OpenLootContainer"], 38);
    assert_eq!(per_rpc["DropItemSucces"], 21);
    assert_eq!(per_rpc["ChangeGoldClinetSend"], 18);
    assert_eq!(per_rpc["ClientReceiveLoot"], 5);
    // No captured item has an expiry: each one's "no expiry" bytes are compared with our writer's
    // sentinel, none adapted (final re-review N-4).
    assert_eq!(timed, 0, "the captured items with an expiry");
    let compared = per_rpc.values().sum::<usize>();
    assert_eq!(compared, 82);
    assert_non_vacuous(fx.records.len(), &fx);
}
