//! The sits of `ro-pcap convert-combat` (Phase 3 Task 29): a player's sit and its regeneration
//! ticks, cut from an official capture like a kill. The sitter is the actor the sit's s2c 0x18
//! echoes name; its actor id becomes a placeholder as an attacker's does, the character id of an
//! s2c 0x08 record a synthetic id of the same length; a record naming another actor, or of a type
//! without a rule, refuses the sit. There is no spawn record and no monster.

use std::collections::{BTreeMap, BTreeSet};

use ro_protocol::Dir;

use super::manifest::SitSpec;
use super::rules::{self, Actors, Replaced};
use super::{CombatConvertSummary, Kill, Row, cut, layout, others_of, placeholder_of};
use crate::convert::ConvertError;
use crate::sanitize::Sanitizer;
use crate::tcp_walk::{Record, ZoneStream, dir_name};

/// Cuts and sanitizes one sit.
pub(super) fn convert_sit(
    spec: &SitSpec,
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
    let sitter = rules::sit_actor(records.iter().copied()).map_err(refuse)?;
    let placeholder = placeholder_of(attackers, index, sitter, &spec.id)?;
    // No monster: the sitter stands in both places, so any other actor is refused.
    let actors = Actors {
        attacker: sitter,
        target: sitter,
        placeholder,
    };
    let mut replaced = Replaced::default();
    let mut rows = Vec::with_capacity(records.len());
    for record in records {
        let payload = match record.dir {
            Dir::C2S => rules::client_record(&record.payload, &actors, others),
            Dir::S2C => {
                rules::server_record(&record.payload, &actors, &[], sanitizer, &mut replaced)
            }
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

const DESCRIPTION: &str = "The zone TCP records a frame manifest names for a player's sit of an official capture (the manifest is manifest-<tag>.toml next to this file), in capture order: the c2s 0x18/0x02 sit request, the server's s2c 0x18 echo with flag 2 and the regeneration ticks s2c 0x08/0x00 (HP) and 0x08/0x01 (MP) that followed while the player sat (Phase 3 Task 29). The zone TCP was decrypted in memory with the session cipher the capture's own nonce frame names (K125: nothing outside the capture was read, the nonce is not written). A client record is kept as its raw bytes.";

const FIELDS: &str = "kill: the manifest's sit id. dir: c2s or s2c. opcode: the first payload byte. role: record. enveloped: whether the record came in a compression envelope (the inflated inner record is written). payload_hex: the decrypted record, opcode first, sanitized. source_ref: <capture file>#<Wireshark frame number of the TCP segment that completes the record>.";

const METHOD: &str = "Every server record was decoded with its catalog layout and had to encode back to its captured bytes. Its actor ids were read as fields: the sitter's actor id (the actor of the sit's s2c 0x18 echo) was replaced by a placeholder id (0x50000000 and up), and a record naming any other actor was refused. The character id of a 0x08 record was replaced by a synthetic id of the same digit count. Client records are unchanged; one that held the actor id of a unit of the stream that is not a monster was refused. No address, key or nonce is written. Before anything was written every record was scanned for the identities its stream holds (the login records, the own character record 0x03/0x01, the remote player lists 0x03/0x06, the inventory sync 0x31/0x01, the 0x08 party records and the names of the spawn lists that are not a monster's, learned in memory), for the sitter's actor id as an 8-byte value and for the token patterns (e-mail addresses, JWTs, public IPv4 addresses, hexadecimal ids, long tokens); a conversion whose output still held one was refused.";

/// The `fixtures.toml` tables of a sit fixture.
pub(super) fn tables(
    table: &str,
    summary: &CombatConvertSummary,
    file: &str,
    min_samples: usize,
) -> String {
    let mut t = format!("[{table}]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.records));
    t.push_str(&format!("sits = {}\n", summary.kills.len()));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!("\n[{table}.records_per_sit]\n"));
    for (id, count) in &summary.kills {
        t.push_str(&format!("{id} = {count}\n"));
    }
    t.push_str(&format!(
        "\n[{table}.sanitization]\nmethod = \"{METHOD}\"\nsitter_actor_ids = {}\ncharacter_ids = {}\n",
        summary.actor_ids, summary.character_ids
    ));
    t
}
