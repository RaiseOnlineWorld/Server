//! `ro-pcap convert-npc-updates` (P11-103, G-P3-48, R-PROTO-8): the property updates of the spawned NPCs' actor
//! channels (`BP_NPC_Base_C`) of a zone capture as a sanitized golden fixture (`udp-npc-updates.jsonl` and the
//! `[udp-npc-updates]` tables of `fixtures.toml`).
//!
//! The walker of `walk-zone` reassembles the bunches as the engine does and keeps every property tape of a spawned
//! NPC's channel that is not its open. Three kinds are converted, the first `per_kind` of each in capture order (the
//! forms `npc::replicated` writes, `docs/phase-3/official-session-mining.md` §14):
//!
//! - `hp`: a tape of `hp` alone, the monster's HP after a hit or a regeneration tick (0 at the death);
//! - `corpse_end`: a tape of `bHidden` alone, true, when the corpse time ends;
//! - `respawn`: a tape of `bHidden` (false) and `hp`, the respawn on the same channel.
//!
//! Every other tape is passed over. Each kept tape must read with the generated codec to its end and write back to the
//! captured bits, or the conversion stops. These fields are game state only (a monster's HP and visibility): nothing
//! is replaced. Before anything is written every tape is scanned at all eight bit offsets for every player name the
//! sessions' player states showed and for the token patterns (R-SEC-1, K125).

use std::collections::BTreeMap;
use std::path::PathBuf;

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::rep::{FieldMask, RepContext, Replicated, ReplicatedClass};
use ro_protocol::udp::BpNpcBaseCRep;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer};
use crate::zone_walk::{CapturedNpcUpdate, captured_npc_updates};

/// Fewest updates to write: one of each kind.
pub const MIN_SAMPLES_NPC_UPDATES: usize = 3;

/// The fixture's name and its tables' root.
const TABLE: &str = "udp-npc-updates";

/// The comment line above the tables.
const COMMENT: &str = output::NPC_UPDATES_COMMENT;

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct NpcUpdatesConvertOptions {
    /// A pcapng capture with zone sessions (zone UDP is not encrypted: no session key is read).
    pub capture: PathBuf,
    /// Build label, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `udp-npc-updates.jsonl` is written there and the `[udp-npc-updates]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest updates to write.
    pub min_samples: usize,
    /// Most updates of one kind to write: the first ones in capture order.
    pub per_kind: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct NpcUpdatesConvertSummary {
    /// Updates written per kind.
    pub written: BTreeMap<&'static str, usize>,
    /// Player names of the sessions the scan looked for.
    pub player_names: usize,
}

/// The kind of an update tape (module documentation).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum UpdateKind {
    /// `hp` alone.
    Hp,
    /// `bHidden` alone, true.
    CorpseEnd,
    /// `bHidden` false and `hp`.
    Respawn,
}

impl UpdateKind {
    /// The kind's name in the fixture.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Hp => "hp",
            Self::CorpseEnd => "corpse_end",
            Self::Respawn => "respawn",
        }
    }
}

/// One fixture record.
#[derive(Serialize)]
struct Row {
    session: usize,
    dir: &'static str,
    kind: &'static str,
    channel: u32,
    tape_bits: usize,
    tape_hex: String,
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

/// The mask of the fields `names` of `BP_NPC_Base_C`.
fn mask(names: &[&str]) -> Option<FieldMask> {
    FieldMask::of_names(BpNpcBaseCRep::CLASS, names)
}

/// Reads an update tape with the class's codec to its end, checks that it writes back to the captured bits, and names
/// its kind; `Ok(None)` for a tape of another field set.
///
/// # Errors
/// A tape that does not read or write back (a fixed reason).
pub(crate) fn kind_of(tape: &[u8], bits: usize) -> Result<Option<UpdateKind>, &'static str> {
    let mut r = BitReader::new(tape, bits);
    let read = BpNpcBaseCRep::read_props(&mut r, &mut AnyRefs)
        .map_err(|_| "the tape does not read with the class's codec")?;
    if r.remaining() != 0 {
        return Err("bits are left after the tape");
    }
    let mut w = BitWriter::new();
    read.values
        .write_props(&mut w, &read.received, &mut AnyRefs)
        .map_err(|_| "the tape does not write back")?;
    if w.num_bits() != bits || w.finish(false) != tape {
        return Err("the tape does not write back to the captured bits");
    }
    let hp = mask(&["hp"]).ok_or("the class has no hp")?;
    let hidden = mask(&["bHidden"]).ok_or("the class has no bHidden")?;
    let both = mask(&["bHidden", "hp"]).ok_or("the class has no bHidden or hp")?;
    let is_hidden = read.values.b_hidden.value().copied();
    Ok(if read.received == hp {
        Some(UpdateKind::Hp)
    } else if read.received == hidden && is_hidden == Some(true) {
        Some(UpdateKind::CorpseEnd)
    } else if read.received == both && is_hidden == Some(false) {
        Some(UpdateKind::Respawn)
    } else {
        None
    })
}

/// The updates to write: the first `per_kind` of each kind, in capture order, with their kinds.
///
/// # Errors
/// A tape that does not read or write back, with its frame.
fn chosen(
    updates: &[CapturedNpcUpdate],
    per_kind: usize,
) -> Result<Vec<(&CapturedNpcUpdate, UpdateKind)>, (u64, &'static str)> {
    let mut taken: BTreeMap<&'static str, usize> = BTreeMap::new();
    let mut out = Vec::new();
    for update in updates {
        let Some(kind) = kind_of(&update.tape, update.tape_bits).map_err(|r| (update.frame, r))?
        else {
            continue;
        };
        let count = taken.entry(kind.name()).or_default();
        if *count >= per_kind {
            continue;
        }
        *count = count.saturating_add(1);
        out.push((update, kind));
    }
    Ok(out)
}

/// Converts the spawned NPCs' property updates of the capture into `udp-npc-updates.jsonl` and the
/// `[udp-npc-updates]` tables of `fixtures.toml`.
///
/// Order of work: capture guard, walk, read and write back every tape, choose, scan, and only then write. On any error
/// nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a tape that does not have the catalog's layout is [`ConvertError::Layout`]; a kind without a
/// tape and fewer updates than `min_samples` are refused.
pub fn convert_npc_updates(
    options: &NpcUpdatesConvertOptions,
) -> Result<NpcUpdatesConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 || options.per_kind == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let found = captured_npc_updates(&options.capture)?;
    let mut sanitizer = Sanitizer::new();
    let mut scanned = std::collections::BTreeSet::new();
    for name in &found.player_names {
        // A name's ANSI bytes, or its UTF-16LE bytes: the forms it can take in a bit stream.
        let original: Vec<u8> = match (name.ansi_units(), name.utf16_units()) {
            (Some(units), _) => units.strip_suffix(&[0]).unwrap_or(units).to_vec(),
            (None, Some(units)) => units
                .strip_suffix(&[0])
                .unwrap_or(units)
                .iter()
                .flat_map(|u| u.to_le_bytes())
                .collect(),
            (None, None) => Vec::new(),
        };
        if original.is_empty() {
            continue;
        }
        // Registered as an original: the leak scan looks for it (the placeholder is not used).
        let _ = sanitizer.replace(&original, Kind::PlayerName);
        scanned.insert(original);
    }
    let chosen = chosen(&found.updates, options.per_kind).map_err(|(frame, reason)| {
        ConvertError::Layout {
            source_ref: format!("{}#{frame}", found.file),
            reason,
        }
    })?;
    let mut summary = NpcUpdatesConvertSummary {
        player_names: scanned.len(),
        ..NpcUpdatesConvertSummary::default()
    };
    for kind in [UpdateKind::Hp, UpdateKind::CorpseEnd, UpdateKind::Respawn] {
        let n = chosen.iter().filter(|(_, k)| *k == kind).count();
        if n == 0 {
            return Err(ConvertError::Layout {
                source_ref: found.file.clone(),
                reason: "a kind of update has no tape in the capture",
            });
        }
        summary.written.insert(kind.name(), n);
    }
    if chosen.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: TABLE,
            records: chosen.len(),
            min_samples: options.min_samples,
        });
    }
    let mut report = LeakReport::default();
    for (update, _) in &chosen {
        leak::scan(&sanitizer, &update.tape, true, &mut report);
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    let rows: Vec<Row> = chosen
        .iter()
        .map(|(update, kind)| Row {
            session: update.session,
            dir: "s2c",
            kind: kind.name(),
            channel: update.channel,
            tape_bits: update.tape_bits,
            tape_hex: hex::encode(&update.tape),
            source_ref: format!("{}#{}", found.file, update.frame),
        })
        .collect();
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
    let toml = output::put_part(&existing, TABLE, &tables(&summary, &found.file, options));
    output::write_all(
        &options.out,
        &[(&format!("{TABLE}.jsonl"), jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

const DESCRIPTION: &str = "The property updates of the spawned NPCs' actor channels (BP_NPC_Base_C) of the capture's zone sessions (P11-103, G-P3-48), the first ones in capture order up to per_kind of each kind: hp (a tape of hp alone: the monster's HP after a hit or a regeneration tick, 0 at its death), corpse_end (bHidden alone, true: the corpse time ended) and respawn (bHidden false with hp: the respawn on the same channel); every other update was passed over. The tapes are bit for bit as the engine reassembles the bunches (ro-pcap walk-zone: whole sessions, reliable resends taken once, partial bunches appended); each read with the generated codec of the class to its end and wrote back to the captured bits.";

const FIELDS: &str = "session: index of the zone session in the capture (chronological). dir: s2c. kind: hp, corpse_end or respawn. channel: the actor channel. tape_bits and tape_hex: the actor's property tape of the update, LSB first, the last byte padded with zeros. source_ref: <capture file>#<Wireshark frame number of the bunch (of its first piece, when partial)>.";

const METHOD: &str = "The tapes hold a monster's hp and bHidden only, game state and no identity: nothing was replaced. Before anything was written every tape was scanned at all eight bit offsets for every player name the sessions' player states showed and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); the originals are not stored anywhere.";

fn tables(
    summary: &NpcUpdatesConvertSummary,
    file: &str,
    options: &NpcUpdatesConvertOptions,
) -> String {
    let records: usize = summary.written.values().sum();
    let mut t = format!("\n{COMMENT}\n[{TABLE}]\n");
    t.push_str(&format!("min_samples = {}\n", options.min_samples));
    t.push_str(&format!("records = {records}\n"));
    t.push_str(&format!("per_kind = {}\n", options.per_kind));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("\n[{TABLE}.records_per_kind]\n"));
    for (kind, n) in &summary.written {
        t.push_str(&format!("{kind} = {n}\n"));
    }
    t.push_str(&format!(
        "\n[{TABLE}.sanitization]\nmethod = \"{METHOD}\"\nplayer_names_scanned = {}\n",
        summary.player_names
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tape(rep: &mut BpNpcBaseCRep) -> (Vec<u8>, usize) {
        let dirty = rep.dirty_mask();
        let mut w = BitWriter::new();
        rep.write_props(&mut w, &dirty, &mut AnyRefs).unwrap();
        let bits = w.num_bits();
        (w.finish(false), bits)
    }

    fn update(frame: u64, rep: &mut BpNpcBaseCRep) -> CapturedNpcUpdate {
        let (tape, tape_bits) = tape(rep);
        CapturedNpcUpdate {
            session: 0,
            frame,
            channel: 7,
            tape,
            tape_bits,
        }
    }

    fn hp(value: i32) -> BpNpcBaseCRep {
        let mut rep = BpNpcBaseCRep::default();
        rep.hp.set(value);
        rep
    }

    fn hidden(value: bool) -> BpNpcBaseCRep {
        let mut rep = BpNpcBaseCRep::default();
        rep.b_hidden.set(value);
        rep
    }

    /// P11-103: an update of hp alone, of bHidden true alone and of bHidden false with hp are the three kinds; any
    /// other field set is passed over.
    #[test]
    fn an_update_is_named_by_its_fields() {
        let (bytes, bits) = tape(&mut hp(1200));
        assert_eq!(kind_of(&bytes, bits), Ok(Some(UpdateKind::Hp)));
        let (bytes, bits) = tape(&mut hidden(true));
        assert_eq!(kind_of(&bytes, bits), Ok(Some(UpdateKind::CorpseEnd)));
        let mut respawn = hidden(false);
        respawn.hp.set(1500);
        let (bytes, bits) = tape(&mut respawn);
        assert_eq!(kind_of(&bytes, bits), Ok(Some(UpdateKind::Respawn)));
        let (bytes, bits) = tape(&mut hidden(false));
        assert_eq!(kind_of(&bytes, bits), Ok(None), "bHidden false alone");
        let mut corpse_and_hp = hidden(true);
        corpse_and_hp.hp.set(0);
        let (bytes, bits) = tape(&mut corpse_and_hp);
        assert_eq!(kind_of(&bytes, bits), Ok(None), "bHidden true with hp");
        let mut more = hp(5);
        more.max_hp.set(10);
        let (bytes, bits) = tape(&mut more);
        assert_eq!(kind_of(&bytes, bits), Ok(None), "hp with MaxHp");
    }

    /// P11-103: a tape cut short is refused.
    #[test]
    fn a_tape_cut_short_is_refused() {
        let (bytes, bits) = tape(&mut hp(1200));
        assert!(
            kind_of(&bytes, bits).is_ok(),
            "vacuum guard: the whole tape reads"
        );
        assert!(kind_of(&bytes, bits.saturating_sub(3)).is_err());
    }

    /// P11-103: the first `per_kind` of each kind are taken in capture order; other updates are passed over. Vacuum
    /// guard: every kind is met.
    #[test]
    fn the_first_updates_of_each_kind_are_chosen() {
        let mut respawn = hidden(false);
        respawn.hp.set(1500);
        let updates = vec![
            update(1, &mut hp(1400)),
            update(2, &mut hidden(false)),
            update(3, &mut hp(1300)),
            update(4, &mut hp(1200)),
            update(5, &mut hidden(true)),
            update(6, &mut respawn),
        ];
        let picked: Vec<(u64, &str)> = chosen(&updates, 2)
            .unwrap()
            .iter()
            .map(|(u, k)| (u.frame, k.name()))
            .collect();
        assert_eq!(
            picked,
            [(1, "hp"), (3, "hp"), (5, "corpse_end"), (6, "respawn")]
        );
    }
}
