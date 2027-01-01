//! `ro-pcap convert-combat` (Phase 3 Task 15a, T4-G1): cuts the zone TCP records a frame manifest
//! names out of an official capture and writes them as sanitized combat fixtures.
//!
//! The manifest ([`manifest`]) names the capture file, a tag and, per kill, the records to cut and
//! the frame of the spawn list that announced the monster. The zone TCP is decrypted in memory
//! ([`crate::tcp_walk`]); no session-key file is read and the nonce is never written (K125).
//!
//! What is written per kill, in capture order:
//! - the monster's own entry of the spawn list, as a record of its own (the other entries, players
//!   among them, are not kept; a monster's name and actor id are kept);
//! - every record the manifest names, byte for byte except the attacker's identity ([`rules`]):
//!   the attacker's actor id becomes a placeholder id, the character id of a party member update
//!   and the name of a name message about the attacker become synthetic values of the same
//!   length. A record that names any other actor, or whose type has no rule, refuses the
//!   conversion.
//!
//! The identities a stream holds are learned in memory first (a stream without its own character's
//! record is refused: its identities are unknown); every record that is written is then scanned
//! for them, for the attacker's actor id and for the token patterns, and a fixture that still
//! holds one is refused (the sanitizer fails closed, G-Q-32). A client record (the 0x06
//! basic-attack request, the 0x18 state flags, the skill cast) is written as its raw bytes.
//!
//! A manifest of item records (Phase 4 Task 22, [`items`]) cuts item requests and their answers
//! instead (the 0x30 move pair and the 0x29 equip and unequip pairs); their item serials are
//! replaced and the alignment holes of the 0x29 records set to zero.
//!
//! A manifest of byte windows (P11-102, G-P3-33, [`windows`]) cuts records that are no kill by frame or frame range:
//! c2s 0x18 and 0x22, s2c 0x21, 0x25/0x01 and 0x26, each with its own rule.

mod items;
mod manifest;
mod rules;
mod sit;
mod windows;

pub use items::PLACEHOLDER_SERIAL_BASE;

use std::collections::btree_map::Entry;
use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ro_protocol::Dir;
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::guard::check_capture;
use crate::output;
use crate::sanitize::Sanitizer;
use crate::sanitize::leak::{self, LeakReport};
use crate::tcp_walk::{Record, ZoneStream, dir_name, zone_streams};
use crate::udp::capture::read_segments;
use manifest::{KillSpec, Manifest, Spec, bad};
use rules::{Actors, Replaced};

/// Fewest records to write.
pub const MIN_SAMPLES_COMBAT: usize = 1;

/// The first placeholder actor id: the first attacker of a conversion gets this value, the next
/// distinct attacker the next one. Far above the runtime actor ids of a zone, and no id of any
/// capture. Public for the readers of the fixtures (the parity tests find the recording player's
/// placeholder by it).
pub const PLACEHOLDER_ACTOR_BASE: u64 = 0x5000_0000;

/// Prefix of the fixture names and of their tables in `fixtures.toml`: `combat-<tag>`.
const TABLE_PREFIX: &str = "combat-";

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct CombatConvertOptions {
    /// A pcapng capture with zone sessions.
    pub capture: PathBuf,
    /// The frame manifest (TOML).
    pub manifest: PathBuf,
    /// Output directory: `combat-<tag>.jsonl` is written there and the `[combat-<tag>]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest records to write; written as the fixture's `min_samples`.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct CombatConvertSummary {
    /// The manifest's tag.
    pub tag: String,
    /// Records written per kill, in manifest order (the monster's spawn entry included).
    pub kills: Vec<(String, usize)>,
    /// Records written.
    pub records: usize,
    /// Attacker actor ids replaced.
    pub actor_ids: usize,
    /// Character ids replaced.
    pub character_ids: usize,
    /// Names replaced.
    pub names: usize,
    /// Item serials replaced (item records).
    pub serials: usize,
    /// Item answers whose alignment holes were set to zero (item records).
    pub holes: usize,
}

/// One fixture record.
#[derive(Serialize)]
struct Row {
    kill: String,
    dir: &'static str,
    opcode: u8,
    role: &'static str,
    enveloped: bool,
    payload_hex: String,
    source_ref: String,
}

/// A kill ready to be written.
struct Kill {
    id: String,
    /// Index of the kill's stream.
    stream: usize,
    /// The sanitized payloads with their rows.
    rows: Vec<(Vec<u8>, Row)>,
    replaced: Replaced,
}

fn layout(kill: &str, reason: &'static str) -> ConvertError {
    ConvertError::Layout {
        source_ref: kill.to_owned(),
        reason,
    }
}

/// The stream and the indices of the records the specifications of a kill (or a sit) name, in
/// capture order. Every specification must name at least one record, all of one stream, none twice.
fn cut(
    streams: &[ZoneStream],
    id: &str,
    specs: &[String],
) -> Result<(usize, Vec<usize>), ConvertError> {
    let mut found: Option<usize> = None;
    let mut indices = BTreeSet::new();
    for text in specs {
        let spec = Spec::parse(text)?;
        let (stream, hits) = streams
            .iter()
            .enumerate()
            .find_map(|(i, stream)| {
                let hits: Vec<usize> = stream
                    .records
                    .iter()
                    .enumerate()
                    .filter(|(_, record)| spec.matches(record))
                    .map(|(at, _)| at)
                    .collect();
                (!hits.is_empty()).then_some((i, hits))
            })
            .ok_or_else(|| layout(id, "a manifest record is not in the capture"))?;
        if *found.get_or_insert(stream) != stream {
            return Err(layout(id, "the records of a kill are in two streams"));
        }
        for at in hits {
            if !indices.insert(at) {
                return Err(layout(id, "the manifest names a record twice"));
            }
        }
    }
    let stream = found.ok_or_else(|| layout(id, "a kill names no record"))?;
    Ok((stream, indices.into_iter().collect()))
}

/// The actor ids of the units of stream `index` that are not monsters, learned once per stream
/// (a stream without the own character's record is refused: its identities are unknown).
fn others_of<'a>(
    learned: &'a mut BTreeMap<usize, BTreeSet<u64>>,
    sanitizer: &mut Sanitizer,
    stream: &ZoneStream,
    index: usize,
    id: &str,
) -> Result<&'a BTreeSet<u64>, ConvertError> {
    Ok(match learned.entry(index) {
        Entry::Occupied(known) => known.into_mut(),
        Entry::Vacant(new) => new.insert(rules::learn(sanitizer, stream).ok_or_else(|| {
            layout(
                id,
                "the kill's stream does not hold the own character's record: its identities are unknown",
            )
        })?),
    })
}

/// The placeholder id of `actor` of stream `index`: one per replaced actor of a conversion, in
/// the order they are met.
fn placeholder_of(
    attackers: &mut Vec<(usize, u64)>,
    index: usize,
    actor: u64,
    id: &str,
) -> Result<u64, ConvertError> {
    let slot = match attackers.iter().position(|known| *known == (index, actor)) {
        Some(slot) => slot,
        None => {
            attackers.push((index, actor));
            attackers.len().saturating_sub(1)
        }
    };
    u64::try_from(slot)
        .ok()
        .and_then(|slot| PLACEHOLDER_ACTOR_BASE.checked_add(slot))
        .ok_or_else(|| layout(id, "too many attackers"))
}

/// Cuts and sanitizes one kill.
fn convert_kill(
    spec: &KillSpec,
    file: &str,
    streams: &[ZoneStream],
    sanitizer: &mut Sanitizer,
    learned: &mut BTreeMap<usize, BTreeSet<u64>>,
    attackers: &mut Vec<(usize, u64)>,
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
    let (attacker, target) = rules::hit_actors(records.iter().copied()).map_err(refuse)?;
    let placeholder = placeholder_of(attackers, index, attacker, &spec.id)?;
    let actors = Actors {
        attacker,
        target,
        placeholder,
    };
    let spawn = stream
        .records
        .iter()
        .find(|record| record.frame == spec.spawn && rules::is_spawn_list(record))
        .ok_or_else(|| refuse("the spawn record is not in the kill's stream"))?;
    let (spawn_bytes, monster_name) = rules::spawn_entry(&spawn.payload, target).map_err(refuse)?;
    let row = |record: &Record, role: &'static str, payload: &[u8]| Row {
        kill: spec.id.clone(),
        dir: dir_name(record.dir),
        opcode: payload.first().copied().unwrap_or_default(),
        role,
        enveloped: record.enveloped,
        payload_hex: hex::encode(payload),
        source_ref: format!("{file}#{}", record.frame),
    };
    let mut replaced = Replaced::default();
    let mut rows = vec![(spawn_bytes.clone(), row(spawn, "spawn", &spawn_bytes))];
    for record in records {
        let payload = match record.dir {
            Dir::C2S => rules::client_record(&record.payload, &actors, others),
            Dir::S2C => rules::server_record(
                &record.payload,
                &actors,
                &monster_name,
                sanitizer,
                &mut replaced,
            ),
        }
        .map_err(refuse)?;
        let line = row(record, "record", &payload);
        rows.push((payload, line));
    }
    Ok(Kill {
        id: spec.id.clone(),
        stream: index,
        rows,
        replaced,
    })
}

/// Converts the records a frame manifest names into the sanitized combat fixtures.
///
/// Order of work: manifest, capture guard, reassembly, decryption in memory, identities learned,
/// every kill sanitized, the leak scan over every record, and only then write. On any error
/// nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a record the manifest names that the capture does not hold, a kill
/// without one attacker and one target, a record without a rule, a leak and fewer records than
/// `min_samples` are refused.
pub fn convert_combat(
    options: &CombatConvertOptions,
) -> Result<CombatConvertSummary, ConvertError> {
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let text = std::fs::read_to_string(&options.manifest).map_err(|source| ConvertError::Io {
        what: "manifest",
        source,
    })?;
    let manifest = Manifest::parse(&text)?;
    if !valid_name(&manifest.build) {
        return Err(ConvertError::BadBuild);
    }
    let (canonical, bytes) = check_capture(&options.capture)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if file != manifest.capture {
        return Err(bad("the manifest names another capture"));
    }
    // Only a zone connection (its first encrypted records are the login pair) holds records the
    // catalog and the rules of this converter speak about.
    let streams: Vec<ZoneStream> = zone_streams(&read_segments(&bytes)?)
        .into_iter()
        .filter(|stream| stream.login)
        .collect();
    let mut sanitizer = Sanitizer::new();
    let mut learned = BTreeMap::new();
    let mut attackers: Vec<(usize, u64)> = Vec::new();
    let mut serials = items::Serials::default();
    let mut kills = Vec::with_capacity(
        manifest
            .kill
            .len()
            .saturating_add(manifest.sit.len())
            .saturating_add(manifest.item.len())
            .saturating_add(manifest.window.len()),
    );
    for spec in &manifest.kill {
        kills.push(convert_kill(
            spec,
            &file,
            &streams,
            &mut sanitizer,
            &mut learned,
            &mut attackers,
        )?);
    }
    // The manifest holds kills or sits (`manifest::Manifest::parse`).
    for spec in &manifest.sit {
        kills.push(sit::convert_sit(
            spec,
            &file,
            &streams,
            &mut sanitizer,
            &mut learned,
            &mut attackers,
        )?);
    }
    // The manifest holds one kind of section (`manifest::Manifest::parse`).
    for spec in &manifest.item {
        kills.push(items::convert_item(
            spec,
            &file,
            &streams,
            &mut sanitizer,
            &mut learned,
            &mut serials,
        )?);
    }
    // The manifest holds one kind of section (`manifest::Manifest::parse`).
    for spec in &manifest.window {
        kills.push(windows::convert_window(
            spec,
            &file,
            &streams,
            &mut sanitizer,
            &mut learned,
            &mut attackers,
        )?);
    }
    // The proof: nothing that is written holds an identity of its stream.
    let mut report = LeakReport::default();
    for kill in &kills {
        for (payload, _) in &kill.rows {
            leak::scan(&sanitizer, payload, false, &mut report);
            // The actor ids of the stream's attackers, as 8-byte values at any offset.
            if attackers
                .iter()
                .any(|(stream, id)| *stream == kill.stream && rules::holds_u64(payload, *id))
            {
                report.originals.push(("attacker_actor_id", 1));
            }
            // The item serials, as 8-byte values at any offset.
            if serials
                .originals()
                .any(|serial| rules::holds_u64(payload, serial.cast_unsigned()))
            {
                report.originals.push(("item_serial", 1));
            }
        }
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    let mut summary = CombatConvertSummary {
        tag: manifest.tag.clone(),
        ..CombatConvertSummary::default()
    };
    let mut rows = Vec::new();
    for kill in kills {
        summary.kills.push((kill.id, kill.rows.len()));
        summary.actor_ids = summary.actor_ids.saturating_add(kill.replaced.actor_ids);
        summary.character_ids = summary
            .character_ids
            .saturating_add(kill.replaced.character_ids);
        summary.names = summary.names.saturating_add(kill.replaced.names);
        summary.serials = summary.serials.saturating_add(kill.replaced.serials);
        summary.holes = summary.holes.saturating_add(kill.replaced.holes);
        rows.extend(kill.rows.into_iter().map(|(_, row)| row));
    }
    summary.records = rows.len();
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "combat",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    let table = format!("{TABLE_PREFIX}{}", manifest.tag);
    let existing = match std::fs::read_to_string(options.out.join("fixtures.toml")) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            format!("{COMMENT}\nbuild = \"{}\"\n", manifest.build)
        }
        Err(source) => {
            return Err(ConvertError::Io {
                what: "fixtures.toml",
                source,
            });
        }
    };
    let own = if !manifest.sit.is_empty() {
        sit::tables(&table, &summary, &file, options.min_samples)
    } else if !manifest.item.is_empty() {
        items::tables(&table, &summary, &file, options.min_samples)
    } else if !manifest.window.is_empty() {
        windows::tables(&table, &summary, &file, options.min_samples)
    } else {
        tables(&table, &summary, &file, options.min_samples)
    };
    output::write_all(
        &options.out,
        &[
            (&format!("{table}.jsonl"), output::jsonl(&rows)?),
            ("fixtures.toml", merged(&existing, &table, own)),
        ],
    )?;
    Ok(summary)
}

/// `existing` with the tables of `table` replaced by `own` in place, so every other writer's part
/// (and every other combat fixture's) keeps its place. A fixture converted the first time goes
/// among the other combat fixtures in the order of their names, so the file does not depend on
/// the order the fixtures were converted in.
fn merged(existing: &str, table: &str, own: String) -> String {
    output::put_part_among(existing, table, &own, |root| root.starts_with(TABLE_PREFIX))
}

/// Comment line `convert-combat` writes at the top of a `fixtures.toml` it creates.
const COMMENT: &str = output::COMBAT_COMMENT;

const DESCRIPTION: &str = "The zone TCP records a frame manifest names for monster kills of an official capture (the manifest is manifest-<tag>.toml next to this file), in capture order per kill: the monster's own entry of the s2c 0x03/0x05 spawn list that announced it, as a record of its own (its name, level, HP and actor id kept, every other entry left out), and the records of the kill (s2c 0x34, 0x15, 0x06, 0x19, 0x14, 0x20, 0x23, 0x11, 0x08, 0x18, the monster's own movement states 0x02/0x02 and c2s 0x06, 0x18, 0x19, whichever the manifest lists). The zone TCP was decrypted in memory with the session cipher the capture's own nonce frame names (K125: nothing outside the capture was read, the nonce is not written). A client record (the c2s 0x06 basic-attack request, a c2s 0x18 state flag, the c2s 0x19 cast) is kept as its raw bytes.";

const FIELDS: &str = "kill: the manifest's id. dir: c2s or s2c. opcode: the first payload byte. role: spawn (the monster's entry, written as a spawn list of one entry) or record. enveloped: whether the record came in a compression envelope (the inflated inner record is written). payload_hex: the decrypted record, opcode first, sanitized. source_ref: <capture file>#<Wireshark frame number of the TCP segment that completes the record>.";

const METHOD: &str = "Every server record was decoded with its catalog layout and had to encode back to its captured bytes. Its actor ids were read as fields: the attacker's actor id (the attacker of the kill's s2c 0x06 or 0x19) was replaced by a placeholder id (0x50000000 and up, one per attacker of a stream), the killed monster's actor id was kept, and a record naming any other actor was refused; a movement state 0x02/0x02 had to be the monster's own. The character id of a 0x08 record was replaced by a synthetic id of the same digit count; the name of a 0x15 record about the attacker by the fixed-form name placeholder of its length (n, then x up to the length, then the number of the distinct name in decimal; K156); the name of a 0x15 record about the monster had to be the monster's own. Client records are unchanged; one that held the actor id of a unit of the stream that is not a monster (other than the kill's target) was refused. Monster names and actor ids are kept; no address, key or nonce is written. Before anything was written every record was scanned for the identities its stream holds (the login records, the own character record 0x03/0x01, the remote player lists 0x03/0x06, the inventory sync 0x31/0x01, the 0x08 party records and the names of the spawn lists that are not a monster's, learned in memory), for the attacker's actor id as an 8-byte value and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); a conversion whose output still held one was refused.";

fn tables(table: &str, summary: &CombatConvertSummary, file: &str, min_samples: usize) -> String {
    let mut t = format!("[{table}]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.records));
    t.push_str(&format!("kills = {}\n", summary.kills.len()));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("\n[{table}.records_per_kill]\n"));
    for (id, count) in &summary.kills {
        t.push_str(&format!("{id} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[{table}.sanitization]\nmethod = \"{METHOD}\"\nattacker_actor_ids = {}\ncharacter_ids = {}\nnames = {}\n",
        summary.actor_ids, summary.character_ids, summary.names
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tables_of_the_combat_fixtures_stay_in_name_order() {
        let head = format!("{COMMENT}\nbuild = \"b\"\n");
        let first = merged(&head, "combat-s3", "[combat-s3]\nrecords = 1\n".to_owned());
        let both = merged(
            &first,
            "combat-d6b",
            "[combat-d6b]\nrecords = 2\n".to_owned(),
        );
        assert_eq!(
            both,
            format!("{head}\n[combat-d6b]\nrecords = 2\n\n[combat-s3]\nrecords = 1\n")
        );
        // Converting one again replaces only its own tables and keeps the order.
        let again = merged(
            &both,
            "combat-d6b",
            "[combat-d6b]\nrecords = 3\n\n[combat-d6b.sanitization]\nnames = 0\n".to_owned(),
        );
        assert_eq!(
            again,
            format!(
                "{head}\n[combat-d6b]\nrecords = 3\n\n[combat-d6b.sanitization]\nnames = 0\n\n[combat-s3]\nrecords = 1\n"
            )
        );
        let d6b = "[combat-d6b]\nrecords = 3\n\n[combat-d6b.sanitization]\nnames = 0\n";
        assert_eq!(merged(&again, "combat-d6b", d6b.to_owned()), again);
        // Another writer's part after the combat tables stays after them, with its comment line
        // (the progression tables of `phase3/existing`).
        let later_part = "\n# Generated by `ro-pcap convert-later`; do not edit by hand.\n[udp-later]\nmin_samples = 1\n";
        let later = format!("{again}{later_part}");
        assert_eq!(
            merged(&later, "combat-s3", "[combat-s3]\nrecords = 1\n".to_owned()),
            later
        );
        // A new fixture goes between the combat fixtures around its name, before that part.
        assert_eq!(
            merged(&later, "combat-m", "[combat-m]\nrecords = 4\n".to_owned()),
            format!(
                "{head}\n{d6b}\n[combat-m]\nrecords = 4\n\n[combat-s3]\nrecords = 1\n{later_part}"
            )
        );
        // Review M1: a new fixture whose name sorts after every combat fixture goes right after
        // the last one, still before that part (`combat-s4` in `phase3/existing`).
        let last = merged(&later, "combat-z", "[combat-z]\nrecords = 5\n".to_owned());
        assert_eq!(
            last,
            format!(
                "{head}\n{d6b}\n[combat-s3]\nrecords = 1\n\n[combat-z]\nrecords = 5\n{later_part}"
            )
        );
        assert_eq!(output::convention_broken(&last), None);
        // Another writer's tables stay where they are.
        let other = "build = \"b\"\n\n[nmt]\nmin_samples = 1\n";
        let with = merged(other, "combat-a", "[combat-a]\nrecords = 1\n".to_owned());
        assert_eq!(with, format!("{other}\n[combat-a]\nrecords = 1\n"));
        let parsed: toml::Table = with.parse().unwrap();
        assert_eq!(parsed["nmt"]["min_samples"].as_integer(), Some(1));
    }

    #[test]
    fn a_u64_is_found_at_any_offset() {
        let mut bytes = vec![0x34, 0x00];
        bytes.extend(97u64.to_le_bytes());
        assert!(rules::holds_u64(&bytes, 97));
        assert!(!rules::holds_u64(&bytes, 98));
        assert!(!rules::holds_u64(&[0x61, 0, 0], 97));
    }
}
