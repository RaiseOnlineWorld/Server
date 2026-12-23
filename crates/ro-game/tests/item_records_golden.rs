//! The item records against the official captures (plan Phase 4 Task 22, golden; G-P3-43,
//! G-P3-64; R-PROTO-8, R-TEST-3/4): each captured answer is written again by our player from the
//! values the record carries (never copied into the server, R-PROTO-9) and compared byte for byte.
//!
//! - `phase3/official/combat-items.jsonl` and `phase3/existing/combat-d4d-items.jsonl` (`ro-pcap
//!   convert-combat` with `manifest-items.toml` and `manifest-d4d-items.toml`): the five inventory
//!   moves (c2s 0x30, s2c 0x30/0x01 by [`Player::move_result`]) of the official session 2026-12-12,
//!   its five unequips and five equips and D4-D's four unequips and two equips (c2s 0x29/0x00, s2c
//!   0x29/0x03 by [`Player::unequip_result`]; c2s 0x29/0x01, s2c 0x29/0x01 by
//!   [`Player::equip_result`]). The item serials of the fixtures are the converter's placeholders,
//!   in the input and the expected bytes alike.
//! - `phase3/official/udp-rob-item.jsonl` (`ro-pcap convert-rob-item`): the 77
//!   `UpdateInventoryNativeRobItemClinet` fields of the official session (a stack that lost pieces
//!   or was emptied), written again by [`Player::item_robbed`] and framed by the RPC writer.
//!
//! The one part of a 0x29 record that is not compared with the captured bytes is its alignment
//! holes, the catalog's `*_alignment*` fields (`slot_type_alignment_byte`,
//! `ruin_flag_alignment_bytes`, `struct_tail_alignment`): the official server copies its
//! `InventorySlotInfo` memory with the holes, our server writes zero holes for every record it
//! creates (`SlotFill`; no client reads them). The converter already zeroed them in the stored
//! fixtures (leftover memory can hold anything, R-SEC-1; the coordinator's ruling on Task 22), and
//! the expected bytes are the fixture's record with exactly those fields set to zero, written by
//! the generated codec; every other byte is the captured one. The 0x30/0x01 record has no hole and
//! is compared whole.
//!
//! - `recorded_forms`: three answers of the recording of 2026-12-22, with made-up values.
//!
//! The record counts are checked first (R-TEST-3).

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
#[path = "item_records/recorded_forms.rs"]
mod recorded_forms;

use std::path::{Path, PathBuf};

use ro_bitstream::{BitReader, BitWriter};
use ro_game::item::{Container, Inventory, ItemInstance, SlotChange, SlotRef};
use ro_game::player::{Player, RuneSlot};
use ro_net_ue::rpc::write_rpc;
use ro_pcap::{Fixture, PLACEHOLDER_SERIAL_BASE, assert_non_vacuous, load_fixture_from};
use ro_protocol::enums::{ERuinFlagType, ERuinLimitedSlotType, ERuinType, EquipmentType, ItemFlag};
use ro_protocol::rep::RepContext;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, Dir, EncodeError, TcpMessage, decode_tcp, udp};
use ro_util::{ItemId, ItemSerial};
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

fn phase3() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/phase3")
}

fn payload(record: &Value) -> Vec<u8> {
    hex::decode(record["payload_hex"].as_str().unwrap()).unwrap()
}

fn encoded(message: &TcpMessage) -> Vec<u8> {
    let mut out = Vec::new();
    message.encode(&mut out).unwrap();
    out
}

fn inv(index: i32) -> SlotRef {
    SlotRef::new(Container::Inventory, u16::try_from(index).unwrap()).unwrap()
}

fn equip(index: i32) -> SlotRef {
    SlotRef::new(Container::Equipment, u16::try_from(index).unwrap()).unwrap()
}

/// The values of one `InventorySlotInfo` a captured record carries (each record has its own
/// generated types).
struct Captured {
    item_num: i32,
    amount: i32,
    slot_number: i32,
    duration: i32,
    remaining_rental_time: i32,
    expiration_time: i32,
    runes: [RuneSlot; 4],
    serial: i64,
    flag: ItemFlag,
}

/// The values of a 0x29 `InventorySlotInfo`.
macro_rules! captured {
    ($slot:expr) => {{
        let s = &$slot;
        let rune = |is_empty, is_open, kind, value, limited, flag, expiration_time| RuneSlot {
            is_empty,
            is_open,
            kind,
            value,
            limited,
            flag,
            expiration_time,
        };
        Captured {
            item_num: s.item_num,
            amount: s.amount,
            slot_number: s.slot_number,
            duration: s.duration,
            remaining_rental_time: s.remaining_rental_time,
            expiration_time: s.expiration_time,
            runes: [
                rune(
                    s.ruin_slot1.is_slot_empty,
                    s.ruin_slot1.is_slot_open,
                    s.ruin_slot1.slot_type,
                    s.ruin_slot1.slot_value,
                    s.ruin_slot1.limited_slot,
                    s.ruin_slot1.ruin_flag,
                    s.ruin_slot1.ruin_expiration_time,
                ),
                rune(
                    s.ruin_slot2.is_slot_empty,
                    s.ruin_slot2.is_slot_open,
                    s.ruin_slot2.slot_type,
                    s.ruin_slot2.slot_value,
                    s.ruin_slot2.limited_slot,
                    s.ruin_slot2.ruin_flag,
                    s.ruin_slot2.ruin_expiration_time,
                ),
                rune(
                    s.ruin_slot3.is_slot_empty,
                    s.ruin_slot3.is_slot_open,
                    s.ruin_slot3.slot_type,
                    s.ruin_slot3.slot_value,
                    s.ruin_slot3.limited_slot,
                    s.ruin_slot3.ruin_flag,
                    s.ruin_slot3.ruin_expiration_time,
                ),
                rune(
                    s.ruin_slot4.is_slot_empty,
                    s.ruin_slot4.is_slot_open,
                    s.ruin_slot4.slot_type,
                    s.ruin_slot4.slot_value,
                    s.ruin_slot4.limited_slot,
                    s.ruin_slot4.ruin_flag,
                    s.ruin_slot4.ruin_expiration_time,
                ),
            ],
            serial: s.serial_num,
            flag: s.item_flag,
        }
    }};
}

/// Sets the alignment holes of a 0x29 `InventorySlotInfo` to zero; returns whether any was not.
macro_rules! zero_holes {
    ($slot:expr) => {{
        let s = &mut $slot;
        let mut had = s.struct_tail_alignment != [0; 7];
        s.struct_tail_alignment = [0; 7];
        had |= s.ruin_slot1.slot_type_alignment_byte != 0
            || s.ruin_slot1.ruin_flag_alignment_bytes != 0;
        s.ruin_slot1.slot_type_alignment_byte = 0;
        s.ruin_slot1.ruin_flag_alignment_bytes = 0;
        had |= s.ruin_slot2.slot_type_alignment_byte != 0
            || s.ruin_slot2.ruin_flag_alignment_bytes != 0;
        s.ruin_slot2.slot_type_alignment_byte = 0;
        s.ruin_slot2.ruin_flag_alignment_bytes = 0;
        had |= s.ruin_slot3.slot_type_alignment_byte != 0
            || s.ruin_slot3.ruin_flag_alignment_bytes != 0;
        s.ruin_slot3.slot_type_alignment_byte = 0;
        s.ruin_slot3.ruin_flag_alignment_bytes = 0;
        had |= s.ruin_slot4.slot_type_alignment_byte != 0
            || s.ruin_slot4.ruin_flag_alignment_bytes != 0;
        s.ruin_slot4.slot_type_alignment_byte = 0;
        s.ruin_slot4.ruin_flag_alignment_bytes = 0;
        had
    }};
}

/// `player` holding the item `slot` shows at `at` (nothing for an empty record). A record with
/// serial 0 is a plain stack (item instance section 4), placed as a stack with an instance serial
/// of its own; any other serial is the item's (the fixture's placeholder), placed as a single item.
/// The captured expiry 0 is the wire's "no expiry"; no captured item has another.
fn hold(player: &mut Player, at: SlotRef, slot: &Captured) {
    if slot.item_num == 0 {
        return;
    }
    let stack = slot.serial == 0;
    let mut item = ItemInstance::plain(
        ItemSerial(if stack { 1 } else { slot.serial }),
        ItemId(slot.item_num),
        u32::try_from(slot.amount).unwrap(),
        slot.duration,
    );
    item.flag = slot.flag;
    item.runes = slot.runes;
    item.remaining_rental_time = slot.remaining_rental_time;
    assert_eq!(slot.expiration_time, 0, "a captured item with an expiry");
    // The capture names the end of a binding in the server's local time, memory holds UTC.
    if ro_game::item::bound::end(&item).is_some() {
        item.remaining_rental_time -= 3 * 3600;
    }
    player.inventory.place(at, item, stack).unwrap();
}

fn fresh() -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.inventory = Inventory::new();
    player
}

/// The request and the answer of one request id, in capture order.
fn pairs(fx: &Fixture) -> Vec<(String, Vec<u8>, Vec<u8>)> {
    let mut out: Vec<(String, Vec<u8>, Vec<u8>)> = Vec::new();
    for record in &fx.records {
        let id = record["kill"].as_str().unwrap().to_owned();
        assert_eq!(record["role"], "record", "{id}");
        assert_eq!(record["enveloped"], false, "{id}");
        match record["dir"].as_str().unwrap() {
            "c2s" => out.push((id, payload(record), Vec::new())),
            "s2c" => {
                let last = out.last_mut().unwrap();
                assert_eq!(last.0, id, "the answer follows its request");
                assert!(last.2.is_empty(), "{id}: one answer");
                last.2 = payload(record);
            }
            other => panic!("{id}: dir {other}"),
        }
    }
    out
}

/// What one fixture held.
#[derive(Debug, Default, PartialEq, Eq)]
struct Counts {
    moves: usize,
    unequips: usize,
    equips: usize,
    /// 0x29 answers whose stored holes were not all zero (none: the converter zeroes them).
    holes: usize,
    /// Records whose item carried a placeholder serial.
    serials: usize,
}

/// Writes every answer of the fixture `dir/name` again and compares it with the captured bytes.
fn compare_item_fixture(dir: &str, name: &str) -> Counts {
    let fx = load_fixture_from(&phase3(), dir, name).unwrap();
    let mut counts = Counts::default();
    let mut compared = 0;
    for (id, request, answer) in pairs(&fx) {
        // The request is a catalog record and writes back to its bytes (R-PROTO-8).
        let asked = decode_tcp(Dir::C2S, &request).unwrap();
        assert_eq!(encoded(&asked), request, "{name} {id}: the request");
        let captured = decode_tcp(Dir::S2C, &answer).unwrap();
        assert_eq!(encoded(&captured), answer, "{name} {id}: the answer");
        let mut player = fresh();
        let (ours, expected) = match (asked, captured) {
            (TcpMessage::ServerMoveInventoryStack(m), TcpMessage::InventoryMoveStackResult(r)) => {
                assert_eq!(
                    (m.new_slot_index, m.old_slot_index),
                    (r.new_slot_index, r.old_slot_index),
                    "{name} {id}"
                );
                // Every captured move went into an empty slot (the old slot's record is the empty
                // one): the stack is in the new slot now.
                assert_eq!((r.old_slot_item_num, r.old_slot_slot_number), (0, -1));
                let rune =
                    |is_empty, is_open, kind, value: u8, limited, flag, expiration_time| RuneSlot {
                        is_empty,
                        is_open,
                        kind,
                        value: i32::from(value),
                        limited,
                        flag,
                        expiration_time,
                    };
                let moved = Captured {
                    item_num: r.new_slot_item_num,
                    amount: r.new_slot_amount,
                    slot_number: r.new_slot_slot_number,
                    duration: r.new_slot_duration,
                    remaining_rental_time: r.new_slot_remaining_rental_time,
                    expiration_time: r.new_slot_expiration_time,
                    runes: [
                        rune(
                            r.new_slot_ruin1_is_slot_empty,
                            r.new_slot_ruin1_is_slot_open,
                            r.new_slot_ruin1_slot_type,
                            r.new_slot_ruin1_slot_value,
                            r.new_slot_ruin1_limited_slot,
                            r.new_slot_ruin1_ruin_flag,
                            r.new_slot_ruin1_expiration_time,
                        ),
                        rune(
                            r.new_slot_ruin2_is_slot_empty,
                            r.new_slot_ruin2_is_slot_open,
                            r.new_slot_ruin2_slot_type,
                            r.new_slot_ruin2_slot_value,
                            r.new_slot_ruin2_limited_slot,
                            r.new_slot_ruin2_ruin_flag,
                            r.new_slot_ruin2_expiration_time,
                        ),
                        rune(
                            r.new_slot_ruin3_is_slot_empty,
                            r.new_slot_ruin3_is_slot_open,
                            r.new_slot_ruin3_slot_type,
                            r.new_slot_ruin3_slot_value,
                            r.new_slot_ruin3_limited_slot,
                            r.new_slot_ruin3_ruin_flag,
                            r.new_slot_ruin3_expiration_time,
                        ),
                        rune(
                            r.new_slot_ruin4_is_slot_empty,
                            r.new_slot_ruin4_is_slot_open,
                            r.new_slot_ruin4_slot_type,
                            r.new_slot_ruin4_slot_value,
                            r.new_slot_ruin4_limited_slot,
                            r.new_slot_ruin4_ruin_flag,
                            r.new_slot_ruin4_expiration_time,
                        ),
                    ],
                    serial: r.new_slot_serial_num,
                    flag: r.new_slot_item_flag,
                };
                assert_eq!(moved.slot_number, r.new_slot_index, "{name} {id}");
                hold(&mut player, inv(r.new_slot_index), &moved);
                counts.moves += 1;
                let ours = player
                    .move_result(inv(m.new_slot_index), inv(m.old_slot_index))
                    .unwrap();
                (
                    encoded(&TcpMessage::InventoryMoveStackResult(ours)),
                    answer.clone(),
                )
            }
            (TcpMessage::SendUnequipItem(m), TcpMessage::UnequipItemResult(mut r)) => {
                let returned = captured!(r.returned_item);
                assert_eq!(returned.item_num, m.item_id, "{name} {id}");
                hold(&mut player, inv(returned.slot_number), &returned);
                counts.unequips += 1;
                counts.serials += usize::from(returned.serial >= PLACEHOLDER_SERIAL_BASE);
                counts.holes += usize::from(zero_holes!(r.returned_item));
                let ours = player.unequip_result(inv(returned.slot_number)).unwrap();
                (
                    encoded(&TcpMessage::UnequipItemResult(ours)),
                    encoded(&TcpMessage::UnequipItemResult(r)),
                )
            }
            (TcpMessage::SendEquipItem(m), TcpMessage::EquipItemResult(mut r)) => {
                let left = captured!(r.inventory_slot_item);
                let worn = captured!(r.equipped_item);
                assert_eq!(left.slot_number, m.inv_index, "{name} {id}");
                assert!(!r.skip_inventory_write, "{name} {id}");
                hold(&mut player, inv(left.slot_number), &left);
                hold(&mut player, equip(worn.slot_number), &worn);
                counts.equips += 1;
                counts.serials += usize::from(worn.serial >= PLACEHOLDER_SERIAL_BASE);
                let had = zero_holes!(r.inventory_slot_item) | zero_holes!(r.equipped_item);
                counts.holes += usize::from(had);
                let slot =
                    EquipmentType::try_from(u8::try_from(worn.slot_number).unwrap()).unwrap();
                let ours = player.equip_result(inv(left.slot_number), slot).unwrap();
                (
                    encoded(&TcpMessage::EquipItemResult(ours)),
                    encoded(&TcpMessage::EquipItemResult(r)),
                )
            }
            (asked, captured) => panic!("{name} {id}: {asked:?} answered by {captured:?}"),
        };
        assert_eq!(ours.len(), answer.len(), "{name} {id}: the length");
        assert_eq!(hex::encode(&ours), hex::encode(&expected), "{name} {id}");
        compared += 2;
    }
    assert_eq!(compared, fx.records.len(), "{name}: every record compared");
    assert_non_vacuous(compared, &fx);
    counts
}

/// The five official inventory moves (plain stacks into an empty slot) and the official session's
/// five unequips and five equips (stream 1 and stream 4): our writers write the captured answers.
// covers: tcp:0x30:server_move_inventory_stack tcp:0x30:inventory_move_stack_result
// covers: tcp:0x29:send_unequip_item tcp:0x29:unequip_item_result
// covers: tcp:0x29:send_equip_item tcp:0x29:equip_item_result
#[test]
fn the_official_item_answers_are_written_as_captured() {
    let counts = compare_item_fixture("official", "combat-items");
    assert_eq!(
        counts,
        Counts {
            moves: 5,
            unequips: 5,
            equips: 5,
            holes: 0,
            serials: 10,
        }
    );
}

/// D4-D's four unequips (one item with `bFlag` `ItemFlagNotTrademerchant`) and two equips.
#[test]
fn the_d4d_item_answers_are_written_as_captured() {
    let counts = compare_item_fixture("existing", "combat-d4d-items");
    assert_eq!(
        counts,
        Counts {
            moves: 0,
            unequips: 4,
            equips: 2,
            holes: 0,
            serials: 6,
        }
    );
}

/// The bits of `w`.
fn bits_of(w: BitWriter) -> Vec<bool> {
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, n);
    (0..n).map(|_| r.read_bit().unwrap()).collect()
}

/// The 77 `UpdateInventoryNativeRobItemClinet` fields of the official session: for each, a stack
/// with the pieces left in the slot (or the emptied slot, `IsRemove`), and our writer's field
/// (header and parameters, `write_rpc` on the pawn) is the captured field bit for bit; a zero slot
/// and a zero amount are not sent, as captured.
// covers: rpc:ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet
#[test]
fn the_official_item_decrements_are_written_as_captured() {
    let fx = load_fixture_from(&phase3(), "official", "udp-rob-item").unwrap();
    let player = fresh();
    let (mut removed, mut slot_zero) = (0, 0);
    let mut compared = 0;
    for record in &fx.records {
        let source = record["source_ref"].as_str().unwrap();
        assert_eq!(
            record["rpc"], "UpdateInventoryNativeRobItemClinet",
            "{source}"
        );
        let n = usize::try_from(record["bits"].as_u64().unwrap()).unwrap();
        let p = usize::try_from(record["param_bits"].as_u64().unwrap()).unwrap();
        let bytes = hex::decode(record["hex"].as_str().unwrap()).unwrap();
        let mut r = BitReader::new(&bytes, n);
        let captured: Vec<bool> = (0..n).map(|_| r.read_bit().unwrap()).collect();
        let mut w = BitWriter::new();
        for bit in &captured[n - p..] {
            w.write_bit(*bit);
        }
        let params_bits = w.num_bits();
        let params_bytes = w.finish(false);
        let params = pawn::UpdateInventoryNativeRobItemClinetParams::decode(&mut BitReader::new(
            &params_bytes,
            params_bits,
        ))
        .unwrap();
        let slot = params.slot.unwrap_or(0);
        slot_zero += usize::from(slot == 0);
        let left = params.amount.unwrap_or(0);
        // The record does not name the item: the stack's item number is not written.
        let item = (!params.is_remove).then(|| {
            ItemInstance::plain(ItemSerial(1), ItemId(1), u32::try_from(left).unwrap(), 0)
        });
        assert_eq!(
            item.is_none(),
            left == 0,
            "{source}: an emptied slot has no amount"
        );
        removed += usize::from(params.is_remove);
        let ours = player
            .item_robbed(&SlotChange {
                at: inv(slot),
                item,
                counts_uses: false,
            })
            .unwrap();
        let mut field = BitWriter::new();
        write_rpc(
            &ours,
            &udp::MODULAR_PLAYER_CHARACTER_C,
            &mut NoRefs,
            &mut field,
        )
        .unwrap();
        assert_eq!(bits_of(field), captured, "{source}");
        compared += 1;
    }
    // Three emptied slots (frames 97262, 205302, 205841), four decrements of slot 0.
    assert_eq!((compared, removed, slot_zero), (77, 3, 4));
    assert_non_vacuous(compared, &fx);
}

/// Guards the fixture reading above: a rune and flag value the captures never show still reach
/// our writer unchanged (a placed item keeps them), so the comparison is not blind to them.
#[test]
fn a_placed_item_keeps_its_runes_and_flag() {
    let mut player = fresh();
    let runes = [RuneSlot {
        is_empty: true,
        is_open: true,
        kind: ERuinType::Lock,
        value: 7,
        limited: ERuinLimitedSlotType::None,
        flag: ERuinFlagType::None,
        expiration_time: 0,
    }; 4];
    let slot = Captured {
        item_num: 146_110_047,
        amount: 1,
        slot_number: 3,
        duration: 9,
        remaining_rental_time: 0,
        expiration_time: 0,
        runes,
        serial: PLACEHOLDER_SERIAL_BASE,
        flag: ItemFlag::ItemFlagNotTrademerchant,
    };
    hold(&mut player, inv(3), &slot);
    let r = player.unequip_result(inv(3)).unwrap().returned_item;
    assert_eq!(
        (
            r.serial_num,
            r.item_flag,
            r.ruin_slot4.slot_value,
            r.ruin_slot1.is_slot_open
        ),
        (
            PLACEHOLDER_SERIAL_BASE,
            ItemFlag::ItemFlagNotTrademerchant,
            7,
            true
        )
    );
}
