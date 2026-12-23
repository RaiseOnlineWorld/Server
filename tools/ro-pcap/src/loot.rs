//! `ro-pcap convert-loot` (Phase 3 Task 30): the s2c loot RPC fields of zone captures as a golden
//! fixture (`udp-loot.jsonl` and the `[udp-loot]` tables of `fixtures.toml`).
//!
//! The walker of `walk-zone` reassembles the bunches of whole sessions (every capture interface) as
//! the engine does and keeps each field of the loot answers whole: `OpenLootContainer` (the box's
//! contents), `DropItemSucces` (a taken slot), `ClientReceiveLoot` (an item received), the gold
//! picked up (`ChangeGoldClinetSend` of type 3) and `LootNotificationMultiCast`, if any. Every field
//! must read with the catalog's layout to its last bit and write back to its bits with the codec's
//! raw writer.
//!
//! **Sanitization (K125).** None of these parameters carries a name, an account or a token: item
//! numbers, amounts, slots, serials of the recording character's own items, gold and a box's
//! location are game data. `LootNotificationMultiCast` carries a player's name: a captured one is
//! refused, not converted (none was captured). Every field is scanned at all eight bit offsets for
//! the token patterns before anything is written.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::rpc::{read_field_header, rpc_info};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::output;
use crate::sanitize::Sanitizer;
use crate::sanitize::leak::{self, LeakReport};
use crate::zone_walk::{CapturedRpc, captured_rpcs_whole};

/// The comment line above the tables.
const COMMENT: &str = output::LOOT_COMMENT;

/// Fewest fields to write: the loot of the one box with gold and an item of the official session
/// 2026-12-12 (its open, two takes, the gold and the item).
pub const MIN_SAMPLES_LOOT: usize = 5;

/// `ChangeGoldClinetSend.Type` of gold picked up from a loot box (catalog, observed).
const GOLD_PICKED_UP: u8 = 3;

/// The RPCs the walker keeps.
const RPCS: [&str; 5] = [
    pawn::OpenLootContainerParams::NAME,
    pawn::DropItemSuccesParams::NAME,
    pawn::ClientReceiveLootParams::NAME,
    pawn::ChangeGoldClinetSendParams::NAME,
    pawn::LootNotificationMultiCastParams::NAME,
];

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct LootConvertOptions {
    /// The pcapng captures with zone sessions, in this order (zone UDP is not encrypted: no session
    /// key is read).
    pub captures: Vec<PathBuf>,
    /// Build label of the output directory, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `udp-loot.jsonl` is written there and the `[udp-loot]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest fields to write.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct LootConvertSummary {
    /// Fields written.
    pub written: usize,
    /// Fields per RPC.
    pub per_rpc: BTreeMap<String, usize>,
}

/// One fixture record.
#[derive(Debug, Serialize)]
struct Row {
    session: usize,
    dir: &'static str,
    class: &'static str,
    rpc: &'static str,
    field_index: u32,
    bits: usize,
    param_bits: usize,
    hex: String,
    source_ref: String,
}

/// Converts the loot RPC fields of the captures into `udp-loot.jsonl` and the `[udp-loot]` tables
/// of `fixtures.toml`.
///
/// Order of work: capture guard, walk, read every field, scan the result, and only then write. On
/// any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a field that does not have the catalog's layout is
/// [`ConvertError::Layout`].
pub fn convert_loot(options: &LootConvertOptions) -> Result<LootConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let mut files = Vec::with_capacity(options.captures.len());
    let mut rows = Vec::new();
    let mut summary = LootConvertSummary::default();
    for capture in &options.captures {
        let (file, captured) = captured_rpcs_whole(capture, &RPCS)?;
        for rpc in &captured {
            let source_ref = format!("{file}#{}", rpc.frame);
            let row = convert_field(rpc, source_ref.clone())
                .map_err(|reason| ConvertError::Layout { source_ref, reason })?;
            let Some(row) = row else {
                continue;
            };
            *summary.per_rpc.entry(row.rpc.to_owned()).or_default() += 1;
            rows.push(row);
        }
        files.push(file);
    }
    refuse_leaks(&rows)?;
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "udp-loot",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    summary.written = rows.len();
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
        "udp-loot",
        &loot_tables(&summary, &files.join(", "), options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("udp-loot.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

/// Every field scanned at all eight bit offsets for the token patterns (no name is replaced here,
/// so the sanitizer holds no original).
fn refuse_leaks(rows: &[Row]) -> Result<(), ConvertError> {
    let sanitizer = Sanitizer::new();
    let mut report = LeakReport::default();
    for row in rows {
        let bytes = hex::decode(&row.hex).map_err(|_| ConvertError::Layout {
            source_ref: row.source_ref.clone(),
            reason: "a field does not encode",
        })?;
        leak::scan(&sanitizer, &bytes, true, &mut report);
    }
    if report.is_clean() {
        Ok(())
    } else {
        Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        })
    }
}

/// Reads `T` from the rest of `r`, checks that every bit is used and that the raw writer gives the
/// same bits back.
fn read_whole<T>(
    r: &mut BitReader<'_>,
    payload: &[bool],
    decode: impl Fn(&mut BitReader<'_>) -> Result<T, ro_protocol::DecodeError>,
    encode: impl Fn(&T, &mut BitWriter) -> Result<(), ro_protocol::EncodeError>,
) -> Result<T, &'static str> {
    let value = decode(r).map_err(|_| "the parameters do not read with the catalog layout")?;
    if r.remaining() != 0 {
        return Err("bits are left after the parameters");
    }
    let mut w = BitWriter::new();
    encode(&value, &mut w).map_err(|_| "the parameters do not encode")?;
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut back = BitReader::new(&bytes, n);
    let written: Vec<bool> = (0..n).filter_map(|_| back.read_bit().ok()).collect();
    if written != payload {
        return Err("the parameters do not write back to their bits");
    }
    Ok(value)
}

/// The record of one captured field; `None` for a gold change that is not a loot pick-up.
fn convert_field(rpc: &CapturedRpc, source_ref: String) -> Result<Option<Row>, &'static str> {
    let mut r = BitReader::new(&rpc.bytes, rpc.bits);
    let header =
        read_field_header(&mut r, rpc.class).map_err(|_| "the field header does not read")?;
    let info = rpc_info(rpc.class.name, header.index).ok_or("no RPC has this field index")?;
    if header.payload_bits != r.remaining() {
        return Err("the parameters do not fill the field");
    }
    let payload: Vec<bool> = {
        let mut probe = r.clone();
        (0..header.payload_bits)
            .filter_map(|_| probe.read_bit().ok())
            .collect()
    };
    match info.name {
        "OpenLootContainer" => {
            read_whole(
                &mut r,
                &payload,
                pawn::OpenLootContainerParams::decode,
                pawn::OpenLootContainerParams::encode,
            )?;
        }
        "DropItemSucces" => {
            read_whole(
                &mut r,
                &payload,
                pawn::DropItemSuccesParams::decode,
                pawn::DropItemSuccesParams::encode,
            )?;
        }
        "ClientReceiveLoot" => {
            read_whole(
                &mut r,
                &payload,
                pawn::ClientReceiveLootParams::decode,
                pawn::ClientReceiveLootParams::encode,
            )?;
        }
        "ChangeGoldClinetSend" => {
            let gold = read_whole(
                &mut r,
                &payload,
                pawn::ChangeGoldClinetSendParams::decode,
                pawn::ChangeGoldClinetSendParams::encode,
            )?;
            if gold.type_value != Some(GOLD_PICKED_UP) {
                return Ok(None);
            }
        }
        "LootNotificationMultiCast" => {
            return Err("a loot notification carries a player's name and is not converted");
        }
        _ => return Err("the field is not a loot RPC"),
    }
    Ok(Some(Row {
        session: rpc.session,
        dir: "s2c",
        class: rpc.class.name,
        rpc: info.name,
        field_index: header.index,
        bits: rpc.bits,
        param_bits: header.payload_bits,
        hex: hex::encode(&rpc.bytes),
        source_ref,
    }))
}

const DESCRIPTION: &str = "Every s2c loot answer RPC field of the captures' zone sessions on the player's pawn (ModularPlayerCharacter_C): OpenLootContainer (a box's contents, TryToLootBox's answer), DropItemSucces (a taken slot, LootItem's answer), ClientReceiveLoot (an item received: a loot pick-up, Picket true, or a purchase, which the shop delivers with the same record, Picket false) and ChangeGoldClinetSend of Type 3 (gold picked up from a box), field header and parameters, bit for bit as the engine reassembles the bunches (ro-pcap walk-zone: whole sessions, reliable resends taken once, partial bunches appended). Each read with the catalog's layout to its last bit and written back to the same bits.";

const FIELDS: &str = "session: index of the zone session in its capture (chronological). dir: s2c. class: the class of the actor channel. rpc: the RPC. field_index: FieldNetIndex of the RPC. bits: bits of the field (WriteIntWrapped(FieldNetIndex, MaxIndex + 1), the packed parameter size, the parameters). param_bits: bits of the parameters. hex: the field, LSB first, the last byte padded with zeros. source_ref: <capture file>#<Wireshark frame number of the bunch (of its first piece, when partial)>.";

const METHOD: &str = "None of these parameters carries a name, an account or a token (item numbers, amounts, slots, the serials of the recording character's own items, gold and a box location are game data): nothing replaced. LootNotificationMultiCast, which names a player, is refused (none captured). Every field was scanned at all eight bit offsets for the token patterns (K125).";

fn loot_tables(summary: &LootConvertSummary, files: &str, min_samples: usize) -> String {
    let mut t = format!("\n{COMMENT}\n[udp-loot]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("source = \"{files}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str("\n[udp-loot.records_per_rpc]\n");
    for (rpc, n) in &summary.per_rpc {
        t.push_str(&format!("\"{rpc}\" = {n}\n"));
    }
    t.push_str(&format!(
        "\n[udp-loot.sanitization]\nmethod = \"{METHOD}\"\n"
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_net_ue::rpc::{class_info, write_rpc};
    use ro_protocol::rep::{RepContext, Rpc};
    use ro_protocol::ue::ObjectRef;
    use ro_protocol::{DecodeError, EncodeError};

    const PAWN: &str = "ModularPlayerCharacter_C";

    struct NoRefs;

    impl RepContext for NoRefs {
        fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
            Ok(())
        }
        fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
            Ok(())
        }
    }

    fn field<R: Rpc>(rpc: &R) -> CapturedRpc {
        let mut w = BitWriter::new();
        write_rpc(rpc, class_info(PAWN).unwrap(), &mut NoRefs, &mut w).unwrap();
        let bits = w.num_bits();
        CapturedRpc {
            session: 0,
            frame: 1,
            class: class_info(PAWN).unwrap(),
            bytes: w.finish(false),
            bits,
        }
    }

    fn gold(kind: u8) -> pawn::ChangeGoldClinetSendParams {
        pawn::ChangeGoldClinetSendParams {
            type_value: Some(kind),
            new_gold: Some(1265),
            current_gold: Some(1_680_263),
        }
    }

    #[test]
    fn the_loot_answers_are_kept_and_other_gold_changes_are_not() {
        let taken = convert_field(
            &field(&pawn::DropItemSuccesParams { slot: Some(1) }),
            "c#1".into(),
        )
        .unwrap()
        .unwrap();
        assert_eq!((taken.rpc, taken.param_bits), ("DropItemSucces", 33));
        let picked = convert_field(&field(&gold(3)), "c#2".into())
            .unwrap()
            .unwrap();
        assert_eq!(picked.rpc, "ChangeGoldClinetSend");
        assert!(
            convert_field(&field(&gold(1)), "c#3".into())
                .unwrap()
                .is_none()
        );
    }

    #[test]
    fn a_short_field_or_another_rpc_is_refused() {
        let mut short = field(&pawn::DropItemSuccesParams { slot: Some(7) });
        short.bits -= 1;
        assert!(convert_field(&short, "c#1".into()).is_err());
        let other = field(&pawn::RegeneServerParams {});
        assert_eq!(
            convert_field(&other, "c#2".into()).unwrap_err(),
            "the field is not a loot RPC"
        );
    }

    #[test]
    fn a_loot_notification_is_refused_for_its_name() {
        let notice = pawn::LootNotificationMultiCastParams {
            item_id: Some(389_020_000),
            count: Some(1),
            name: Some(ro_protocol::FString::new("Looter")),
        };
        assert!(convert_field(&field(&notice), "c#1".into()).is_err());
    }

    #[test]
    fn the_tables_name_the_fixture_and_its_counts() {
        let mut per_rpc = BTreeMap::new();
        per_rpc.insert("OpenLootContainer".to_owned(), 38);
        let text = loot_tables(
            &LootConvertSummary {
                written: 38,
                per_rpc,
            },
            "a.pcapng",
            5,
        );
        assert!(text.starts_with(&format!("\n{COMMENT}\n")));
        assert_eq!(output::convention_broken(&text), None);
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["udp-loot"]["min_samples"].as_integer(), Some(5));
        assert_eq!(
            t["udp-loot"]["records_per_rpc"]["OpenLootContainer"].as_integer(),
            Some(38)
        );
    }
}
