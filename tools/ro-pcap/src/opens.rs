//! `ro-pcap convert-opens` (Phase 3 Task 17): the dynamic opens of the spawned NPCs
//! (`BP_NPC_Base_C`) and the loot boxes (`DropBox_C`) of a zone capture as a sanitized golden
//! fixture (`udp-opens.jsonl` and the `[udp-opens]` tables of `fixtures.toml`).
//!
//! The walker of `walk-zone` reassembles the bunches as the engine does and keeps, of every open of
//! a listed class, what its exports said of the archetype (the network checksum, the package),
//! which parts of the spawn information it carried, and the actor's own property tape: the
//! initial state. Each tape must read with the class's generated codec to its end and write back
//! to the captured bits, or the conversion stops.
//!
//! A loot box names its owner: `OwnerID` is the owning character's name (Phase 3 Task 17: in every
//! box of the observation character it equals the `PlayerNamePrivate` of the character's own
//! player state). It is replaced by the fixed-form name placeholder of its length
//! (`Sanitizer::replace`; a UTF-16 name by the same form in as many UTF-16 units), which keeps no
//! character class of the name (Phase 3 Task 26 fix round 3, review S-1), the tape is written
//! again by the generated codec, and the bits that differ from the captured tape span no
//! more than the name's characters. Any other text field in a tape refuses the conversion: the
//! catalog says which fields are texts. Before anything is written every tape is scanned at all
//! eight bit offsets for every owner name and for every player name the sessions' player states
//! showed, and for the token patterns (R-SEC-1, K125).

use std::collections::BTreeMap;
use std::path::PathBuf;

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::FString;
use ro_protocol::rep::{FieldMask, RepContext, Replicated, ReplicatedClass};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{BpNpcBaseCRep, DropBoxCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer, name_placeholder};
use crate::zone_walk::{CapturedOpen, captured_opens};

/// The archetype classes whose opens are converted.
const CLASSES: [&str; 2] = ["BP_NPC_Base_C", "DropBox_C"];

/// Fewest opens to write.
pub const MIN_SAMPLES_OPENS: usize = 2;

/// The comment line above the tables.
const COMMENT: &str = output::OPENS_COMMENT;

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct OpensConvertOptions {
    /// A pcapng capture with zone sessions (zone UDP is not encrypted: no session key is read).
    pub capture: PathBuf,
    /// Build label, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `udp-opens.jsonl` is written there and the `[udp-opens]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest opens to write.
    pub min_samples: usize,
    /// Most opens of one class to write: the first ones in capture order.
    pub per_class: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct OpensConvertSummary {
    /// Opens written per class.
    pub written: BTreeMap<&'static str, usize>,
    /// Owner names replaced (distinct originals).
    pub owner_names: usize,
    /// Player names of the sessions the scan looked for besides the owner names.
    pub player_names: usize,
}

/// The parts of the spawn information an open carried.
#[derive(Serialize)]
struct Spawn {
    location: bool,
    rotation: bool,
    scale: bool,
    velocity: bool,
}

/// One fixture record.
#[derive(Serialize)]
struct Row {
    session: usize,
    dir: &'static str,
    class: &'static str,
    archetype_checksum: Option<u32>,
    package: Option<String>,
    spawn: Spawn,
    tape_bits: usize,
    tape_hex: String,
    replaced: Vec<&'static str>,
    source_ref: String,
}

/// A `RepContext` that takes every reference: the converter only reads and writes again.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// A tape after sanitizing: its bits and the fields that hold placeholders.
#[derive(Debug)]
struct Sanitized {
    bytes: Vec<u8>,
    bits: usize,
    replaced: Vec<&'static str>,
}

/// Converts the opens of the capture into `udp-opens.jsonl` and the `[udp-opens]` tables of
/// `fixtures.toml`.
///
/// Order of work: capture guard, walk, read and write back every tape, sanitize in memory, scan
/// the result, and only then write. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a tape that does not have the catalog's layout is
/// [`ConvertError::Layout`].
pub fn convert_opens(options: &OpensConvertOptions) -> Result<OpensConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 || options.per_class == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let found = captured_opens(&options.capture, &CLASSES)?;
    let mut sanitizer = Sanitizer::new();
    // Every player name the sessions showed is an original the scan looks for.
    let mut scanned = std::collections::BTreeSet::new();
    for name in &found.player_names {
        for original in original_forms(name) {
            if name.ansi_units().is_some() {
                sanitizer.replace(&original, Kind::PlayerName);
            } else {
                utf16_placeholder(&original, &mut sanitizer).ok_or_else(|| {
                    ConvertError::Layout {
                        source_ref: found.file.clone(),
                        reason: "no placeholder fits a player name",
                    }
                })?;
            }
            scanned.insert(original);
        }
    }
    let player_names = scanned.len();
    let mut owners = BTreeMap::new();
    let mut summary = OpensConvertSummary::default();
    let mut rows = Vec::new();
    let mut tapes = Vec::new();
    for open in &found.opens {
        let written = summary.written.entry(open.class.name).or_default();
        if *written >= options.per_class {
            continue;
        }
        *written = written.saturating_add(1);
        let source_ref = format!("{}#{}", found.file, open.frame);
        let tape = sanitize_open(open, &mut sanitizer, &mut owners).map_err(|reason| {
            ConvertError::Layout {
                source_ref: source_ref.clone(),
                reason,
            }
        })?;
        rows.push(Row {
            session: open.session,
            dir: "s2c",
            class: open.class.name,
            archetype_checksum: open.checksum,
            package: open.package.clone(),
            spawn: Spawn {
                location: open.spawn[0],
                rotation: open.spawn[1],
                scale: open.spawn[2],
                velocity: open.spawn[3],
            },
            tape_bits: tape.bits,
            tape_hex: hex::encode(&tape.bytes),
            replaced: tape.replaced,
            source_ref,
        });
        tapes.push(tape.bytes);
    }
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "udp-opens",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    let mut report = LeakReport::default();
    for tape in &tapes {
        leak::scan(&sanitizer, tape, true, &mut report);
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    summary.owner_names = owners.len();
    summary.player_names = player_names;
    let jsonl = output::jsonl(&rows)?;
    let existing = match std::fs::read_to_string(options.out.join("fixtures.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("build = \"{}\"\n", options.build)
        }
        Err(source) => {
            return Err(ConvertError::Io {
                what: "fixtures.toml",
                source,
            });
        }
    };
    // The tables of an earlier conversion are replaced in place, with their comment line.
    let toml = output::put_part(
        &existing,
        "udp-opens",
        &opens_tables(&summary, &found.file, options),
    );
    output::write_all(
        &options.out,
        &[("udp-opens.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

/// The forms a name can take in a bit stream: its ANSI bytes, or its UTF-16LE bytes.
fn original_forms(name: &FString) -> Vec<Vec<u8>> {
    let body = |units: &[u8]| units.strip_suffix(&[0]).unwrap_or(units).to_vec();
    if let Some(units) = name.ansi_units() {
        return vec![body(units)]
            .into_iter()
            .filter(|b| !b.is_empty())
            .collect();
    }
    name.utf16_units()
        .map(|units| {
            let units = units.strip_suffix(&[0]).unwrap_or(units);
            units
                .iter()
                .flat_map(|u| u.to_le_bytes())
                .collect::<Vec<u8>>()
        })
        .into_iter()
        .filter(|b| !b.is_empty())
        .collect()
}

const DESCRIPTION: &str = "The dynamic opens of the spawned NPCs (archetype Default__BP_NPC_Base_C) and of the loot boxes (Default__DropBox_C) of the capture's zone sessions, the first ones in capture order up to per_class of each class: what the open's exports said of the archetype (the network checksum and the package of its class), which parts of the spawn information the open carried, and the actor's own property tape of the open (its initial state), bit for bit as the engine reassembles the bunches (ro-pcap walk-zone: whole sessions, reliable resends taken once, partial bunches appended). Every tape read with the generated codec of its class to its end and wrote back to the captured bits.";

const FIELDS: &str = "session: index of the zone session in the capture (chronological). dir: s2c. class: the archetype's class. archetype_checksum: the network checksum the archetype's export carried in this session (null when the session exported it earlier). package: the outer of the archetype (its class's package), null likewise. spawn: which parts of the spawn information the open carried (SerializeNewActor: location, rotation, scale, velocity). tape_bits and tape_hex: the actor's property tape of the open after sanitization, LSB first, the last byte padded with zeros. replaced: the fields holding placeholders. source_ref: <capture file>#<Wireshark frame number of the open bunch (of its first piece, when partial)>.";

const METHOD: &str = "A loot box's OwnerID is the name of the box's owner (a character name): it was replaced by the fixed-form name placeholder of its length, n, then x up to the length, then the number of the distinct name in decimal (one original, one replacement; a UTF-16 name by the same form in as many UTF-16 units), so the placeholder keeps the name's length and nothing else (no letter case, digit or separator position), the tape was written again by the generated codec, and the bits that differ from the captured tape had to span no more than the name's characters; any other text field refused the conversion. Every other bit is as captured: actor NetGUIDs are session numbers, not identities, and monster values are game data. Before anything was written every tape was scanned at all eight bit offsets for every owner name, for every player name the sessions' player states showed and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); the originals are not stored anywhere.";

fn opens_tables(
    summary: &OpensConvertSummary,
    file: &str,
    options: &OpensConvertOptions,
) -> String {
    let records: usize = summary.written.values().sum();
    let mut t = format!("\n{COMMENT}\n[udp-opens]\n");
    t.push_str(&format!("min_samples = {}\n", options.min_samples));
    t.push_str(&format!("records = {records}\n"));
    t.push_str(&format!("per_class = {}\n", options.per_class));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str("\n[udp-opens.records_per_class]\n");
    for (class, n) in &summary.written {
        t.push_str(&format!("{class} = {n}\n"));
    }
    t.push_str(&format!(
        "\n[udp-opens.sanitization]\nmethod = \"{METHOD}\"\nowner_names = {}\nplayer_names_scanned = {}\n",
        summary.owner_names, summary.player_names
    ));
    t
}

/// The tape of a class's value written with `mask`.
fn write_tape<T: Replicated>(
    value: &T,
    mask: &FieldMask,
) -> Result<(Vec<u8>, usize), &'static str> {
    let mut w = BitWriter::new();
    value
        .write_props(&mut w, mask, &mut AnyRefs)
        .map_err(|_| "the tape does not write back")?;
    let bits = w.num_bits();
    Ok((w.finish(false), bits))
}

/// Reads a tape with the class's codec to its end and checks that it writes back to the captured
/// bits.
fn read_whole<T: ReplicatedClass>(
    open: &CapturedOpen,
) -> Result<ro_protocol::rep::FieldUpdates<T>, &'static str> {
    let mut r = BitReader::new(&open.tape, open.tape_bits);
    let tape = T::read_props(&mut r, &mut AnyRefs)
        .map_err(|_| "the tape does not read with the class's codec")?;
    if r.remaining() != 0 {
        return Err("bits are left after the tape");
    }
    if write_tape(&tape.values, &tape.received)? != (open.tape.clone(), open.tape_bits) {
        return Err("the tape does not write back to the captured bits");
    }
    Ok(tape)
}

/// The text fields of `class` that the tape carried.
fn texts_received(class: &ClassInfo, received: &FieldMask) -> Vec<&'static str> {
    received
        .iter()
        .filter_map(|index| class.fields.get(index))
        .filter(|field| field.ty == "fstring" || field.ty.contains("fstring"))
        .map(|field| field.name)
        .collect()
}

/// A same-length placeholder for an owner name.
fn owner_placeholder(
    name: &FString,
    sanitizer: &mut Sanitizer,
    owners: &mut BTreeMap<Vec<u8>, FString>,
) -> Result<FString, &'static str> {
    if let Some(units) = name.ansi_units() {
        let (last, body) = units.split_last().ok_or("an owner name is empty")?;
        if *last != 0 || body.is_empty() {
            return Err("an owner name is not a terminated text");
        }
        if let Some(done) = owners.get(body) {
            return Ok(done.clone());
        }
        let made = sanitizer.replace(body, Kind::PlayerName);
        if made == body || made.len() != body.len() {
            return Err("an owner name cannot be replaced");
        }
        let mut units = made;
        units.push(0);
        let value = FString::from_ansi_units(units);
        owners.insert(body.to_vec(), value.clone());
        return Ok(value);
    }
    let units = name.utf16_units().ok_or("an owner name is not a text")?;
    let (last, body) = units.split_last().ok_or("an owner name is empty")?;
    if *last != 0 || body.is_empty() {
        return Err("an owner name is not a terminated text");
    }
    let original: Vec<u8> = body.iter().flat_map(|u| u.to_le_bytes()).collect();
    if let Some(done) = owners.get(&original) {
        return Ok(done.clone());
    }
    let made = utf16_placeholder(&original, sanitizer).ok_or("no owner placeholder fits")?;
    let mut units: Vec<u16> = made
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    units.push(0);
    let value = FString::from_utf16_units(units);
    owners.insert(original, value.clone());
    Ok(value)
}

/// The fixed-form name placeholder (`sanitize::name_placeholder`) of a UTF-16 name given as its
/// UTF-16LE bytes, in as many UTF-16 units: the name form of the unit count, each ASCII byte one
/// unit. One original keeps its placeholder.
fn utf16_placeholder(original: &[u8], sanitizer: &mut Sanitizer) -> Option<Vec<u8>> {
    let units = original.len() / 2;
    sanitizer.replace_fixed(original, Kind::PlayerName, |n| {
        Some(
            name_placeholder(units, n)?
                .into_iter()
                .flat_map(|b| u16::from(b).to_le_bytes())
                .collect(),
        )
    })
}

/// The first and one past the last bit where `a` and `b` differ.
fn changed_range(a: &[u8], b: &[u8], bits: usize) -> Option<(usize, usize)> {
    let bit = |bytes: &[u8], i: usize| {
        bytes
            .get(i / 8)
            .is_some_and(|byte| byte >> (i % 8) & 1 == 1)
    };
    let first = (0..bits).find(|&i| bit(a, i) != bit(b, i))?;
    let last = (0..bits).rev().find(|&i| bit(a, i) != bit(b, i))?;
    Some((first, last.saturating_add(1)))
}

/// Reads, checks and sanitizes the tape of one open (see the module documentation).
fn sanitize_open(
    open: &CapturedOpen,
    sanitizer: &mut Sanitizer,
    owners: &mut BTreeMap<Vec<u8>, FString>,
) -> Result<Sanitized, &'static str> {
    match open.class.name {
        "BP_NPC_Base_C" => {
            let tape = read_whole::<BpNpcBaseCRep>(open)?;
            if !texts_received(BpNpcBaseCRep::CLASS, &tape.received).is_empty() {
                return Err("a spawned NPC's tape carries a text field");
            }
            Ok(Sanitized {
                bytes: open.tape.clone(),
                bits: open.tape_bits,
                replaced: Vec::new(),
            })
        }
        "DropBox_C" => {
            let mut tape = read_whole::<DropBoxCRep>(open)?;
            let texts = texts_received(DropBoxCRep::CLASS, &tape.received);
            if texts.iter().any(|name| *name != "OwnerID") {
                return Err("a loot box's tape carries a text field other than OwnerID");
            }
            let Some(name) = tape.values.owner_id.value().cloned() else {
                return Ok(Sanitized {
                    bytes: open.tape.clone(),
                    bits: open.tape_bits,
                    replaced: Vec::new(),
                });
            };
            let placeholder = owner_placeholder(&name, sanitizer, owners)?;
            tape.values.owner_id.set(placeholder.clone());
            let (bytes, bits) = write_tape(&tape.values, &tape.received)?;
            if bits != open.tape_bits {
                return Err("the sanitized tape has another length");
            }
            // The name's characters are the only change: the bits that differ from the captured
            // tape span at most as many bits as the name's units (the codec writes the other fields
            // again unchanged, and the length is the same).
            let unit_bits = if name.ansi_units().is_some() { 8 } else { 16 };
            let chars = name
                .ansi_units()
                .map(<[u8]>::len)
                .or_else(|| name.utf16_units().map(<[u16]>::len))
                .unwrap_or(0)
                .saturating_sub(1)
                .saturating_mul(unit_bits);
            if changed_range(&open.tape, &bytes, bits)
                .is_some_and(|(from, to)| to.saturating_sub(from) > chars)
            {
                return Err("the sanitized tape changed more than the owner name");
            }
            let mut back = BitReader::new(&bytes, bits);
            let read = DropBoxCRep::read_props(&mut back, &mut AnyRefs)
                .map_err(|_| "the sanitized tape does not read")?;
            if read.values.owner_id.value() != Some(&placeholder) || back.remaining() != 0 {
                return Err("the sanitized tape does not read back with the placeholder");
            }
            Ok(Sanitized {
                bytes,
                bits,
                replaced: vec!["OwnerID"],
            })
        }
        _ => Err("the class is not converted"),
    }
}

#[cfg(test)]
mod tests;
