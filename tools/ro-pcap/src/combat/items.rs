//! The item records of `ro-pcap convert-combat` (Phase 4 Task 22; G-P3-43, G-P3-64): an item
//! request of the player and the server's answer, cut from an official capture like a kill: the
//! inventory move (c2s 0x30, s2c 0x30/0x01), the unequip (c2s 0x29/0x00, s2c 0x29/0x03) and the
//! equip (c2s 0x29/0x01, s2c 0x29/0x01).
//!
//! Every record must decode with its catalog layout and encode back to its captured bytes. The
//! requests carry slot indices, item numbers and slot types only and are written byte for byte; an
//! answer's item serials (`SerialNum`, the identity of one item of the recording character, K58)
//! are replaced by placeholder serials ([`PLACEHOLDER_SERIAL_BASE`] and up, one per distinct
//! original of a conversion, so equal serials stay equal), and serial 0 (a plain stack, item
//! instance section 4) is kept. The alignment holes of the 0x29 item records (the catalog's
//! `slot_type_alignment_byte`, `ruin_flag_alignment_bytes` and `struct_tail_alignment`) are set
//! to zero: the official server copies its struct memory into them, and leftover memory can hold
//! anything (R-SEC-1). Every other byte is as captured. A record of any other type refuses the
//! conversion.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::{Dir, TcpMessage, decode_tcp};

use super::manifest::ItemSpec;
use super::rules::{Replaced, holds_u64};
use super::{CombatConvertSummary, Kill, Row, cut, layout, others_of};
use crate::convert::ConvertError;
use crate::sanitize::Sanitizer;
use crate::tcp_walk::{Record, ZoneStream, dir_name};

/// The first placeholder serial: the first distinct item serial of a conversion gets this value,
/// the next one the next value. A small positive number, far below the serials of the official
/// server (which use the whole 63 bits), and no serial of any capture. Public for the readers of
/// the fixtures.
pub const PLACEHOLDER_SERIAL_BASE: i64 = 0x5000_0000;

/// The item serials of one conversion: original -> placeholder, in the order they are met.
#[derive(Debug, Default)]
pub(super) struct Serials {
    known: BTreeMap<i64, i64>,
}

impl Serials {
    /// The placeholder of `original`; serial 0 (a plain stack) is kept.
    fn placeholder(&mut self, original: i64) -> Result<i64, &'static str> {
        if original == 0 {
            return Ok(0);
        }
        if let Some(known) = self.known.get(&original) {
            return Ok(*known);
        }
        let next = i64::try_from(self.known.len())
            .ok()
            .and_then(|n| PLACEHOLDER_SERIAL_BASE.checked_add(n))
            .ok_or("too many item serials")?;
        self.known.insert(original, next);
        Ok(next)
    }

    /// The original serials of the conversion.
    pub(super) fn originals(&self) -> impl Iterator<Item = i64> + '_ {
        self.known.keys().copied()
    }
}

/// The serial fields of an item answer; `None` for a record that is not one.
fn serial_fields(message: &mut TcpMessage) -> Option<Vec<&mut i64>> {
    Some(match message {
        TcpMessage::InventoryMoveStackResult(m) => {
            vec![&mut m.new_slot_serial_num, &mut m.old_slot_serial_num]
        }
        TcpMessage::EquipItemResult(m) => vec![
            &mut m.inventory_slot_item.serial_num,
            &mut m.equipped_item.serial_num,
        ],
        TcpMessage::UnequipItemResult(m) => vec![&mut m.returned_item.serial_num],
        _ => return None,
    })
}

/// A request as it is written: unchanged, when it is an item request of the catalog that encodes
/// back to its bytes and holds no actor id of a unit of the stream (`others`).
pub(super) fn item_request(
    payload: &[u8],
    others: &BTreeSet<u64>,
) -> Result<Vec<u8>, &'static str> {
    let message = decode_tcp(Dir::C2S, payload)
        .map_err(|_| "a client record does not match a catalog layout")?;
    if !matches!(
        message,
        TcpMessage::ServerMoveInventoryStack(_)
            | TcpMessage::SendUnequipItem(_)
            | TcpMessage::SendEquipItem(_)
    ) {
        return Err("the converter has no rule for a client record of this type");
    }
    let mut captured = Vec::with_capacity(payload.len());
    if message.encode(&mut captured).is_err() || captured != payload {
        return Err("a client record does not encode back to its captured bytes");
    }
    if others.iter().any(|id| holds_u64(payload, *id)) {
        return Err("a client record holds the actor id of a unit that is not a monster");
    }
    Ok(payload.to_vec())
}

/// Sets the alignment holes of one 0x29 `InventorySlotInfo` to zero; returns whether any was not.
macro_rules! zero_holes {
    ($slot:expr) => {{
        let s = &mut $slot;
        let mut had = s.struct_tail_alignment != [0; 7];
        s.struct_tail_alignment = [0; 7];
        for (kind, flag) in [
            (
                &mut s.ruin_slot1.slot_type_alignment_byte,
                &mut s.ruin_slot1.ruin_flag_alignment_bytes,
            ),
            (
                &mut s.ruin_slot2.slot_type_alignment_byte,
                &mut s.ruin_slot2.ruin_flag_alignment_bytes,
            ),
            (
                &mut s.ruin_slot3.slot_type_alignment_byte,
                &mut s.ruin_slot3.ruin_flag_alignment_bytes,
            ),
            (
                &mut s.ruin_slot4.slot_type_alignment_byte,
                &mut s.ruin_slot4.ruin_flag_alignment_bytes,
            ),
        ] {
            had |= *kind != 0 || *flag != 0;
            *kind = 0;
            *flag = 0;
        }
        had
    }};
}

/// Sets the alignment holes of an item answer to zero (the 0x30/0x01 record has none); returns
/// whether the answer had a hole that was not zero.
fn zero_alignment_holes(message: &mut TcpMessage) -> bool {
    match message {
        TcpMessage::EquipItemResult(m) => {
            let left = zero_holes!(m.inventory_slot_item);
            let worn = zero_holes!(m.equipped_item);
            left || worn
        }
        TcpMessage::UnequipItemResult(m) => zero_holes!(m.returned_item),
        _ => false,
    }
}

/// An answer as it is written: its non-zero serials replaced by their placeholders, its alignment
/// holes set to zero, every other byte as captured.
pub(super) fn item_answer(
    payload: &[u8],
    serials: &mut Serials,
    replaced: &mut Replaced,
) -> Result<Vec<u8>, &'static str> {
    let mut message = decode_tcp(Dir::S2C, payload)
        .map_err(|_| "a server record does not match a catalog layout")?;
    let mut captured = Vec::with_capacity(payload.len());
    if message.encode(&mut captured).is_err() || captured != payload {
        return Err("a server record does not encode back to its captured bytes");
    }
    let fields =
        serial_fields(&mut message).ok_or("the converter has no rule for this server record")?;
    for serial in fields {
        let placeholder = serials.placeholder(*serial)?;
        if placeholder != *serial {
            *serial = placeholder;
            replaced.serials = replaced.serials.saturating_add(1);
        }
    }
    if zero_alignment_holes(&mut message) {
        replaced.holes = replaced.holes.saturating_add(1);
    }
    let mut out = Vec::with_capacity(payload.len());
    if message.encode(&mut out).is_err() || out.len() != payload.len() {
        return Err("a sanitized record does not encode to the captured length");
    }
    Ok(out)
}

/// Cuts and sanitizes one item request and its answer.
pub(super) fn convert_item(
    spec: &ItemSpec,
    file: &str,
    streams: &[ZoneStream],
    sanitizer: &mut Sanitizer,
    learned: &mut BTreeMap<usize, BTreeSet<u64>>,
    serials: &mut Serials,
) -> Result<Kill, ConvertError> {
    let refuse = |reason: &'static str| layout(&spec.id, reason);
    let (index, cuts) = cut(streams, &spec.id, &spec.records)?;
    let stream = streams
        .get(index)
        .ok_or_else(|| refuse("a stream is gone"))?;
    let others = others_of(learned, sanitizer, stream, index, &spec.id)?;
    let records: Vec<&Record> = cuts
        .iter()
        .filter_map(|at| stream.records.get(*at))
        .collect();
    let mut replaced = Replaced::default();
    let mut rows = Vec::with_capacity(records.len());
    for record in records {
        let payload = match record.dir {
            Dir::C2S => item_request(&record.payload, others),
            Dir::S2C => item_answer(&record.payload, serials, &mut replaced),
        }
        .map_err(refuse)?;
        let row = Row {
            kill: spec.id.clone(),
            dir: dir_name(record.dir),
            opcode: payload.first().copied().unwrap_or_default(),
            role: "record",
            enveloped: record.enveloped,
            payload_hex: hex::encode(&payload),
            source_ref: format!("{file}#{}", record.frame),
        };
        rows.push((payload, row));
    }
    Ok(Kill {
        id: spec.id.clone(),
        stream: index,
        rows,
        replaced,
    })
}

const DESCRIPTION: &str = "The zone TCP records a frame manifest names for item requests of an official capture and their answers (the manifest is manifest-<tag>.toml next to this file; Phase 4 Task 22), in capture order per request: the inventory move (c2s 0x30 server_move_inventory_stack, s2c 0x30/0x01 inventory_move_stack_result), the unequip (c2s 0x29/0x00 send_unequip_item, s2c 0x29/0x03 unequip_item_result) and the equip (c2s 0x29/0x01 send_equip_item, s2c 0x29/0x01 equip_item_result). The zone TCP was decrypted in memory with the session cipher the capture's own nonce frame names (K125: nothing outside the capture was read, the nonce is not written).";

const FIELDS: &str = "kill: the manifest's request id. dir: c2s or s2c. opcode: the first payload byte. role: record. enveloped: whether the record came in a compression envelope (the inflated inner record is written). payload_hex: the decrypted record, opcode first, sanitized. source_ref: <capture file>#<Wireshark frame number of the TCP segment that completes the record>.";

const METHOD: &str = "Every record was decoded with its catalog layout and had to encode back to its captured bytes; a record of another type was refused. The requests carry slot indices, item numbers and slot types and are unchanged; one that held the actor id of a unit of the stream that is not a monster was refused. In the answers every item serial that is not 0 (SerialNum, the identity of one item of the recording character) was replaced by a placeholder serial, 0x50000000 and up, one per distinct original of the conversion (equal serials stay equal); serial 0 (a plain stack) is kept. The alignment holes of the 0x29 item records (catalog fields slot_type_alignment_byte, ruin_flag_alignment_bytes, struct_tail_alignment) were set to zero in every answer: the official server copies its struct memory into them, and leftover memory may hold anything (R-SEC-1); holes counts the answers that had a hole that was not zero. Every other byte is as captured. No name, address, key or nonce is written. Before anything was written every record was scanned for the identities its stream holds (the login records, the own character record 0x03/0x01, the remote player lists 0x03/0x06, the inventory sync 0x31/0x01, the 0x08 party records and the names of the spawn lists that are not a monster's, learned in memory), for every original serial as an 8-byte value and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); a conversion whose output still held one was refused.";

/// The `fixtures.toml` tables of an item fixture.
pub(super) fn tables(
    table: &str,
    summary: &CombatConvertSummary,
    file: &str,
    min_samples: usize,
) -> String {
    let mut t = format!("[{table}]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.records));
    t.push_str(&format!("requests = {}\n", summary.kills.len()));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("\n[{table}.records_per_request]\n"));
    for (id, count) in &summary.kills {
        t.push_str(&format!("{id} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[{table}.sanitization]\nmethod = \"{METHOD}\"\nserials = {}\nholes = {}\n",
        summary.serials, summary.holes
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::enums::EquipmentType;
    use ro_protocol::tcp::{SendEquipItem, ServerMoveInventoryStack};

    fn bytes(message: &TcpMessage) -> Vec<u8> {
        let mut out = Vec::new();
        message.encode(&mut out).unwrap();
        out
    }

    #[test]
    fn a_serial_gets_one_placeholder_and_a_plain_stack_keeps_zero() {
        let mut serials = Serials::default();
        assert_eq!(serials.placeholder(0), Ok(0));
        assert_eq!(
            serials.placeholder(9_000_000_000_000),
            Ok(PLACEHOLDER_SERIAL_BASE)
        );
        assert_eq!(serials.placeholder(7), Ok(PLACEHOLDER_SERIAL_BASE + 1));
        assert_eq!(
            serials.placeholder(9_000_000_000_000),
            Ok(PLACEHOLDER_SERIAL_BASE)
        );
        assert_eq!(serials.originals().count(), 2);
    }

    #[test]
    fn the_alignment_holes_of_an_answer_are_zeroed_and_its_serial_replaced() {
        // An unequip answer of zeros (a valid record: every enum's value 0 exists) with leftover
        // memory in its holes and a serial.
        let mut bytes = vec![0x29, 0x03];
        bytes.resize(2 + 104, 0);
        let Ok(TcpMessage::UnequipItemResult(mut answer)) = decode_tcp(Dir::S2C, &bytes) else {
            panic!("an unequip answer of zeros decodes");
        };
        answer.returned_item.serial_num = 9_000_000_000_000;
        answer.returned_item.ruin_slot3.ruin_flag_alignment_bytes = 0xF1F9;
        answer.returned_item.ruin_slot1.slot_type_alignment_byte = 0xD0;
        answer.returned_item.struct_tail_alignment = [1, 2, 3, 4, 5, 6, 7];
        let captured = bytes_of(&TcpMessage::UnequipItemResult(answer));
        let mut serials = Serials::default();
        let mut replaced = Replaced::default();
        let out = item_answer(&captured, &mut serials, &mut replaced).unwrap();
        let Ok(TcpMessage::UnequipItemResult(written)) = decode_tcp(Dir::S2C, &out) else {
            panic!("the written answer decodes");
        };
        let slot = written.returned_item;
        assert_eq!(slot.serial_num, PLACEHOLDER_SERIAL_BASE);
        assert_eq!(slot.struct_tail_alignment, [0; 7]);
        assert_eq!(
            (
                slot.ruin_slot1.slot_type_alignment_byte,
                slot.ruin_slot3.ruin_flag_alignment_bytes
            ),
            (0, 0)
        );
        assert_eq!((replaced.serials, replaced.holes), (1, 1));
        // Only the serial and the holes changed: the zero record with the placeholder serial.
        let Ok(TcpMessage::UnequipItemResult(mut plain)) = decode_tcp(Dir::S2C, &bytes) else {
            panic!("decodes");
        };
        plain.returned_item.serial_num = PLACEHOLDER_SERIAL_BASE;
        assert_eq!(out, bytes_of(&TcpMessage::UnequipItemResult(plain)));
    }

    fn bytes_of(message: &TcpMessage) -> Vec<u8> {
        bytes(message)
    }

    #[test]
    fn the_requests_are_kept_and_other_records_refused() {
        let others = BTreeSet::from([97_u64]);
        let request = bytes(&TcpMessage::ServerMoveInventoryStack(
            ServerMoveInventoryStack {
                new_slot_index: 17,
                old_slot_index: 18,
            },
        ));
        assert_eq!(item_request(&request, &others), Ok(request.clone()));
        let equip = bytes(&TcpMessage::SendEquipItem(SendEquipItem {
            inv_index: 18,
            equip_type: EquipmentType::None,
        }));
        assert_eq!(item_request(&equip, &others), Ok(equip.clone()));
        // A long record, a record of another type and one that holds another unit's actor id.
        let mut long = request.clone();
        long.push(0);
        assert!(item_request(&long, &others).is_err());
        assert!(item_request(&[0x18, 0x02], &others).is_err());
        let near = BTreeSet::from([u64::from_le_bytes([17, 0, 0, 0, 18, 0, 0, 0])]);
        assert!(item_request(&request, &near).is_err());
        // A server record without a rule is refused.
        let mut serials = Serials::default();
        let mut replaced = Replaced::default();
        assert!(item_answer(&request, &mut serials, &mut replaced).is_err());
    }
}
