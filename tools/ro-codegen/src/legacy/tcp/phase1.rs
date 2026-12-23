//! The Phase 1 marker: every message seen in the Dorion login capture up to the completed own
//! spawn gets `phase = 1`.
//!
//! The rule ([`Phase1Rule`]) is data: the capture, the client message that carries the own actor id
//! and the server message that completes the spawn when it carries that id. The messages of a
//! frame are found with the converted catalog itself (opcode, sub-opcode, `when`), and the content
//! of a zlib envelope counts as a message of its own. No captured value leaves this module: errors
//! name frames and layouts, never ids.

use std::collections::{BTreeMap, BTreeSet};

use serde::Deserialize;

use super::fixes::{FieldRef, Phase1Rule};
use crate::legacy::LegacyError;
use crate::model::{Dir, LenSpec, TcpField, TcpMessage, TcpOpcode, TcpTy};

/// One TCP payload of a capture (opcode first, after decryption and framing).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Frame {
    /// Frame number in the capture.
    pub frame: u64,
    /// Name of the capture file.
    pub pcap: String,
    /// Who sent it.
    pub direction: Dir,
    /// The plaintext payload.
    pub payload: Vec<u8>,
}

/// What [`mark_phase1`] found.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Phase1Report {
    /// The frame that completes the own spawn; it is part of the set.
    pub boundary_frame: u64,
    /// Frames of the capture up to and including the boundary.
    pub frames: usize,
    /// The marked messages, `0x03 actor_self_full_request`, sorted.
    pub messages: Vec<String>,
    /// Payloads without a layout in the catalog, by `opcode direction`.
    pub without_layout: BTreeMap<String, usize>,
}

#[derive(Deserialize)]
struct FrameLine {
    frame: u64,
    direction: Dir,
    proto: String,
    plaintext_hex: String,
    pcap: String,
}

/// Reads the TCP frames of a `frames.jsonl` (the prototype's `tests/pcap-golden` extract).
pub fn read_frames(text: &str, file: &str) -> Result<Vec<Frame>, LegacyError> {
    let mut out = Vec::new();
    for (index, line) in text.lines().enumerate() {
        if line.trim().is_empty() {
            continue;
        }
        let error = |message: String| LegacyError::Source {
            file: file.to_owned(),
            line: index + 1,
            message,
        };
        let row: FrameLine = serde_json::from_str(line).map_err(|e| error(e.to_string()))?;
        if row.proto != "TCP" {
            continue;
        }
        let payload =
            unhex(&row.plaintext_hex).ok_or_else(|| error("plaintext_hex is not hex".into()))?;
        out.push(Frame {
            frame: row.frame,
            pcap: row.pcap,
            direction: row.direction,
            payload,
        });
    }
    Ok(out)
}

fn unhex(text: &str) -> Option<Vec<u8>> {
    if !text.len().is_multiple_of(2) {
        return None;
    }
    (0..text.len())
        .step_by(2)
        .map(|i| {
            text.get(i..i + 2)
                .and_then(|b| u8::from_str_radix(b, 16).ok())
        })
        .collect()
}

/// (opcode index, message index) in the catalog.
type At = (usize, usize);

/// A field at a fixed offset of a message.
struct Located {
    at: At,
    offset: usize,
    width: usize,
}

/// Bytes a field always takes, if it is fixed and unconditional.
fn fixed_width(f: &TcpField) -> Option<usize> {
    if f.cond.is_some() {
        return None;
    }
    match (&f.ty, &f.len) {
        (TcpTy::Int(int), _) => Some(usize::from(int.bits() / 8)),
        (TcpTy::Bool8, _) => Some(1),
        (TcpTy::F32, _) => Some(4),
        (TcpTy::F64, _) => Some(8),
        (TcpTy::Bytes, Some(LenSpec::Fixed(n))) => usize::try_from(*n).ok(),
        _ => None,
    }
}

/// Offset of a top-level field from the start of the payload (opcode byte included).
fn offset_of<'m>(m: &'m TcpMessage, name: &str) -> Option<(usize, &'m TcpField)> {
    let mut offset = 1 + usize::from(m.sub_id.is_some());
    for f in &m.fields {
        if f.name == name {
            return Some((offset, f));
        }
        offset += fixed_width(f)?;
    }
    None
}

fn locate(opcodes: &[TcpOpcode], r: &FieldRef) -> Result<Located, LegacyError> {
    let error = |m: &str| {
        LegacyError::Convert(format!(
            "phase 1 rule: {:#04x} {} {}: {m}",
            r.opcode, r.message, r.field
        ))
    };
    let oi = opcodes
        .iter()
        .position(|o| o.id == r.opcode)
        .ok_or_else(|| error("no such opcode"))?;
    let o = opcodes.get(oi).ok_or_else(|| error("no such opcode"))?;
    let mi = o
        .sub_opcodes
        .iter()
        .position(|m| m.name == r.message)
        .ok_or_else(|| error("no such message"))?;
    let m = o
        .sub_opcodes
        .get(mi)
        .ok_or_else(|| error("no such message"))?;
    let (offset, field) =
        offset_of(m, &r.field).ok_or_else(|| error("field not at a fixed offset"))?;
    let TcpTy::Int(int) = field.ty else {
        return Err(error("field is not an integer"));
    };
    Ok(Located {
        at: (oi, mi),
        offset,
        width: usize::from(int.bits() / 8),
    })
}

fn read_le(payload: &[u8], offset: usize, width: usize) -> Option<u64> {
    let bytes = payload.get(offset..offset + width)?;
    Some(
        bytes
            .iter()
            .rev()
            .fold(0, |acc, b| (acc << 8) | u64::from(*b)),
    )
}

/// The message of a payload, by opcode, sub-opcode and `when`.
fn identify(opcodes: &[TcpOpcode], direction: Dir, payload: &[u8]) -> Option<At> {
    let op = *payload.first()?;
    let oi = opcodes.iter().position(|o| o.id == op)?;
    let messages = &opcodes.get(oi)?.sub_opcodes;
    let mut candidates: Vec<usize> = (0..messages.len())
        .filter(|&i| messages.get(i).is_some_and(|m| m.direction == direction))
        .collect();
    let has_sub = candidates
        .iter()
        .any(|&i| messages.get(i).is_some_and(|m| m.sub_id.is_some()));
    let mut first_field = 1;
    if has_sub {
        let sub = payload.get(1).map(|b| u16::from(*b));
        let exact: Vec<usize> = candidates
            .iter()
            .copied()
            .filter(|&i| {
                messages
                    .get(i)
                    .is_some_and(|m| m.sub_id.is_some() && m.sub_id == sub)
            })
            .collect();
        if exact.is_empty() {
            candidates.retain(|&i| messages.get(i).is_some_and(|m| m.sub_id.is_none()));
        } else {
            candidates = exact;
            first_field = 2;
        }
    }
    if candidates.len() > 1 {
        let value = i64::from(*payload.get(first_field)?);
        candidates.retain(|&i| {
            messages
                .get(i)
                .and_then(|m| m.when.as_ref())
                .is_some_and(|w| w.holds_for(value))
        });
    }
    match candidates.as_slice() {
        [only] => Some((oi, *only)),
        _ => None,
    }
}

/// The inflated content of a zlib envelope message, if `m` is one.
fn inner_payload(m: &TcpMessage, payload: &[u8]) -> Result<Option<Vec<u8>>, String> {
    let Some(zlib) = m.fields.iter().find(|f| f.ty == TcpTy::ZlibMessage) else {
        return Ok(None);
    };
    let length_name = zlib
        .inflated_len
        .as_deref()
        .ok_or("zlib field without inflated_len")?;
    let (length_at, length_field) =
        offset_of(m, length_name).ok_or("inflated length not at a fixed offset")?;
    let width = fixed_width(length_field).ok_or("inflated length is not fixed")?;
    let (zlib_at, _) = offset_of(m, &zlib.name).ok_or("zlib stream not at a fixed offset")?;
    let length = read_le(payload, length_at, width).ok_or("payload too short")?;
    let length = usize::try_from(length).map_err(|e| e.to_string())?;
    let stream = payload.get(zlib_at..).ok_or("payload too short")?;
    ro_zlib::decompress(stream, length)
        .map(Some)
        .map_err(|e| e.to_string())
}

/// Marks the messages of the Phase 1 set with `phase = 1`.
pub fn mark_phase1(
    opcodes: &mut [TcpOpcode],
    frames: &[Frame],
    rule: &Phase1Rule,
) -> Result<Phase1Report, LegacyError> {
    let own = locate(opcodes, &rule.own_actor)?;
    let boundary = locate(opcodes, &rule.boundary)?;
    let mut seen: BTreeSet<At> = BTreeSet::new();
    let mut without_layout: BTreeMap<String, usize> = BTreeMap::new();
    let mut own_id: Option<u64> = None;
    let mut end: Option<u64> = None;
    let mut count = 0;
    for frame in frames.iter().filter(|f| f.pcap.starts_with(&rule.capture)) {
        count += 1;
        let mut payloads = vec![frame.payload.clone()];
        while let Some(payload) = payloads.pop() {
            let Some(at) = identify(opcodes, frame.direction, &payload) else {
                let op = payload
                    .first()
                    .map_or_else(|| "empty".to_owned(), |b| format!("{b:#04x}"));
                *without_layout
                    .entry(format!("{op} {}", frame.direction.as_str()))
                    .or_default() += 1;
                continue;
            };
            seen.insert(at);
            let message = opcodes
                .get(at.0)
                .and_then(|o| o.sub_opcodes.get(at.1))
                .ok_or_else(|| LegacyError::Convert("catalog index out of range".into()))?;
            if let Some(inner) = inner_payload(message, &payload).map_err(|e| {
                LegacyError::Convert(format!("frame {}: zlib envelope: {e}", frame.frame))
            })? {
                payloads.push(inner);
            }
            if at == own.at && own_id.is_none() {
                own_id = read_le(&payload, own.offset, own.width);
            }
            if at == boundary.at
                && own_id.is_some()
                && read_le(&payload, boundary.offset, boundary.width) == own_id
            {
                end = Some(frame.frame);
            }
        }
        if end.is_some() {
            break;
        }
    }
    let Some(boundary_frame) = end else {
        let what = if own_id.is_some() {
            "found"
        } else {
            "not found"
        };
        return Err(LegacyError::Convert(format!(
            "phase 1: no boundary message {:#04x} {} with the own actor id in capture {} (own actor \
             id {what}, {count} frames)",
            rule.boundary.opcode, rule.boundary.message, rule.capture
        )));
    };

    let mut messages = Vec::new();
    for &(oi, mi) in &seen {
        if let Some(o) = opcodes.get_mut(oi) {
            let id = o.id;
            if let Some(m) = o.sub_opcodes.get_mut(mi) {
                m.phase = Some(1);
                messages.push((id, m.name.clone()));
            }
        }
    }
    let missing: Vec<String> = rule
        .required
        .iter()
        .filter(|r| {
            !messages
                .iter()
                .any(|(id, name)| *id == r.opcode && r.message.as_ref().is_none_or(|m| m == name))
        })
        .map(|r| match &r.message {
            Some(m) => format!("{:#04x} {m}", r.opcode),
            None => format!("{:#04x}", r.opcode),
        })
        .collect();
    if !missing.is_empty() {
        return Err(LegacyError::Convert(format!(
            "phase 1: the set lacks {}; the rule or the boundary is wrong",
            missing.join(", ")
        )));
    }
    messages.sort();
    Ok(Phase1Report {
        boundary_frame,
        frames: count,
        messages: messages
            .into_iter()
            .map(|(id, name)| format!("{id:#04x} {name}"))
            .collect(),
        without_layout,
    })
}
