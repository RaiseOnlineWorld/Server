//! `ro-pcap convert-death` (Phase 3 Task 26, fix rounds 1 and 2; reviews I-3, N-1): the s2c death
//! and revive RPC fields of zone captures as a golden fixture (`udp-death.jsonl` and the
//! `[udp-death]` tables of `fixtures.toml`).
//!
//! The walker of `walk-zone` reassembles the bunches of whole sessions (every capture interface) as
//! the engine does and keeps each field of `DeathNotify` (on a spawned monster's channel,
//! `BP_NPC_Base_C`, whose RPCs are `NPC_C`'s, and on a player's pawn), `RespawnClient` and
//! `ClinetNativeDeatNotice` whole: the field header (`FieldNetIndex`, packed payload size) and the
//! parameters. Every field must read with the catalog's layout to its last bit.
//!
//! **Sanitization (K125).** `DeathNotify`'s only parameter `NewHp` is 0 at a death and not sent, and
//! `RespawnClient` has none: nothing to replace. A `ClinetNativeDeatNotice` carries two character
//! names, `DeatPlayerName` and `KillerActor`: each is replaced by the sanitizer's fixed-form name
//! placeholder of its length (`nxxxx12`: only the length and the name's number decide it, so no
//! letter case, digit or separator of the real name survives, Task 26 fix round 3, review S-1;
//! equal originals keep equal placeholders), and the field is written again by the generated codec; the field written from the
//! captured values must be the captured bits, and the sanitized one must have their length, so only
//! the names' bits change. The location and the nations are game data and stay. Every field is then
//! scanned at all eight bit offsets for every replaced name and for the token patterns before
//! anything is written.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::rpc::{read_field_header, rpc_info, write_rpc};
use ro_protocol::rep::RepContext;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::npc_c;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, FString};
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer};
use crate::zone_walk::{CapturedRpc, captured_rpcs_whole, rpc_class};

/// The comment line above the tables.
const COMMENT: &str = output::DEATH_COMMENT;

/// Fewest fields to write: the three `DeathNotify` calls of the 2026-12-06 capture D6B.
pub const MIN_SAMPLES_DEATH: usize = 3;

/// The RPCs the walker keeps.
const RPCS: [&str; 3] = [
    pawn::DeathNotifyParams::NAME,
    pawn::RespawnClientParams::NAME,
    pawn::ClinetNativeDeatNoticeParams::NAME,
];

/// The members of a death notice that hold placeholders.
const NOTICE_REPLACED: [&str; 2] = ["DeatPlayerName", "KillerActor"];

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct DeathConvertOptions {
    /// The pcapng captures with zone sessions, in this order (zone UDP is not encrypted: no session
    /// key is read).
    pub captures: Vec<PathBuf>,
    /// Build label of the output directory, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `udp-death.jsonl` is written there and the `[udp-death]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest fields to write.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct DeathConvertSummary {
    /// Fields written.
    pub written: usize,
    /// Fields per `<channel class>.<rpc>`.
    pub per_rpc: BTreeMap<String, usize>,
    /// Distinct player names replaced.
    pub player_names: usize,
}

/// One fixture record.
#[derive(Debug, Serialize)]
struct Row {
    session: usize,
    dir: &'static str,
    class: &'static str,
    rpc_class: &'static str,
    rpc: &'static str,
    field_index: u32,
    bits: usize,
    param_bits: usize,
    hex: String,
    replaced: Vec<&'static str>,
    source_ref: String,
}

/// A `RepContext` for parameters without object references.
struct NoRefs;

impl RepContext for NoRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// Converts the death and revive RPC fields of the captures into `udp-death.jsonl` and the
/// `[udp-death]` tables of `fixtures.toml`.
///
/// Order of work: capture guard, walk, sanitize in memory, scan the result for every original, and
/// only then write. On any error nothing is written. The result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a field that does not have the catalog's layout, or a death notice whose
/// names cannot be replaced in place, is [`ConvertError::Layout`].
pub fn convert_death(options: &DeathConvertOptions) -> Result<DeathConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let mut files = Vec::with_capacity(options.captures.len());
    let mut rows = Vec::new();
    let mut summary = DeathConvertSummary::default();
    let mut sanitizer = Sanitizer::new();
    let mut names: BTreeMap<Vec<u8>, FString> = BTreeMap::new();
    for capture in &options.captures {
        let (file, captured) = captured_rpcs_whole(capture, &RPCS)?;
        for rpc in &captured {
            let source_ref = format!("{file}#{}", rpc.frame);
            let row = convert_field(rpc, source_ref.clone(), &mut sanitizer, &mut names)
                .map_err(|reason| ConvertError::Layout { source_ref, reason })?;
            *summary
                .per_rpc
                .entry(format!("{}.{}", row.class, row.rpc))
                .or_default() += 1;
            rows.push(row);
        }
        files.push(file);
    }
    refuse_leaks(&sanitizer, &rows)?;
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "udp-death",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    summary.written = rows.len();
    summary.player_names = names.len();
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
    // The tables of an earlier conversion are replaced in place, with their comment line, so no
    // other writer of the same file moves them and they move no other writer's.
    let toml = output::put_part(
        &existing,
        "udp-death",
        &death_tables(&summary, &files.join(", "), options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("udp-death.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

/// Every field after sanitization, scanned at all eight bit offsets for every replaced name and
/// for the token patterns.
fn refuse_leaks(sanitizer: &Sanitizer, rows: &[Row]) -> Result<(), ConvertError> {
    let mut report = LeakReport::default();
    for row in rows {
        let bytes = hex::decode(&row.hex).map_err(|_| ConvertError::Layout {
            source_ref: row.source_ref.clone(),
            reason: "a field does not encode",
        })?;
        leak::scan(sanitizer, &bytes, true, &mut report);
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

/// The record of one captured field: its header names `DeathNotify`, `RespawnClient` or
/// `ClinetNativeDeatNotice` in the channel class's net cache, and its parameters read with the
/// generated codec to the last bit; a death notice's names are replaced ([`sanitize_notice`]).
fn convert_field(
    rpc: &CapturedRpc,
    source_ref: String,
    sanitizer: &mut Sanitizer,
    names: &mut BTreeMap<Vec<u8>, FString>,
) -> Result<Row, &'static str> {
    let mut r = BitReader::new(&rpc.bytes, rpc.bits);
    let header =
        read_field_header(&mut r, rpc.class).map_err(|_| "the field header does not read")?;
    let owner = rpc_class(rpc.class.name, header.index);
    let info = rpc_info(owner, header.index).ok_or("no RPC has this field index")?;
    if header.payload_bits != r.remaining() {
        return Err("the parameters do not fill the field");
    }
    let unread = |_| "the parameters do not read with the catalog layout";
    let mut replaced = Vec::new();
    let mut bytes = rpc.bytes.clone();
    match (owner, info.name) {
        ("NPC_C", "DeathNotify") => {
            npc_c::DeathNotifyParams::decode(&mut r).map_err(unread)?;
        }
        ("ModularPlayerCharacter_C", "DeathNotify") => {
            pawn::DeathNotifyParams::decode(&mut r).map_err(unread)?;
        }
        ("ModularPlayerCharacter_C", "RespawnClient") => {
            pawn::RespawnClientParams::decode(&mut r).map_err(unread)?;
        }
        ("ModularPlayerCharacter_C", "ClinetNativeDeatNotice") => {
            let original = pawn::ClinetNativeDeatNoticeParams::decode(&mut r).map_err(unread)?;
            bytes = sanitize_notice(rpc, &original, sanitizer, names)?;
            replaced = NOTICE_REPLACED.to_vec();
        }
        _ => return Err("the field is not a death or revive RPC"),
    }
    if r.remaining() != 0 {
        return Err("bits are left after the parameters");
    }
    Ok(Row {
        session: rpc.session,
        dir: "s2c",
        class: rpc.class.name,
        rpc_class: owner,
        rpc: info.name,
        field_index: header.index,
        bits: rpc.bits,
        param_bits: header.payload_bits,
        hex: hex::encode(&bytes),
        replaced,
        source_ref,
    })
}

/// The field of `params` on the captured channel's class, as the session writes it.
fn written(
    params: &pawn::ClinetNativeDeatNoticeParams,
    rpc: &CapturedRpc,
) -> Result<(Vec<u8>, usize), &'static str> {
    let mut w = BitWriter::new();
    write_rpc(params, rpc.class, &mut NoRefs, &mut w)
        .map_err(|_| "a death notice does not encode")?;
    let bits = w.num_bits();
    Ok((w.finish(false), bits))
}

/// The death notice field with both names replaced: the captured values written again must be the
/// captured bits, and the sanitized field has their length, so only the names' bits differ.
fn sanitize_notice(
    rpc: &CapturedRpc,
    original: &pawn::ClinetNativeDeatNoticeParams,
    sanitizer: &mut Sanitizer,
    names: &mut BTreeMap<Vec<u8>, FString>,
) -> Result<Vec<u8>, &'static str> {
    if written(original, rpc)? != (rpc.bytes.clone(), rpc.bits) {
        return Err("the captured death notice does not write back to its bits");
    }
    let mut sanitized = original.clone();
    sanitized.deat_player_name = Some(placeholder(
        original.deat_player_name.as_ref(),
        sanitizer,
        names,
    )?);
    sanitized.killer_actor = Some(placeholder(
        original.killer_actor.as_ref(),
        sanitizer,
        names,
    )?);
    let (bytes, bits) = written(&sanitized, rpc)?;
    if bits != rpc.bits {
        return Err("the sanitized death notice has another length");
    }
    Ok(bytes)
}

/// The fixed-form placeholder of a character name sent as an ANSI text: the sanitizer's name form
/// of its length.
fn placeholder(
    name: Option<&FString>,
    sanitizer: &mut Sanitizer,
    names: &mut BTreeMap<Vec<u8>, FString>,
) -> Result<FString, &'static str> {
    let units = name
        .and_then(FString::ansi_units)
        .ok_or("a death notice name is not an ANSI text")?;
    let (last, body) = units.split_last().ok_or("a death notice name is empty")?;
    if *last != 0 || body.is_empty() {
        return Err("a death notice name is not a terminated text");
    }
    // The sanitizer keeps its replacements: an equal name gets the equal placeholder.
    let made = sanitizer.replace(body, Kind::PlayerName);
    if made == body || made.len() != body.len() {
        return Err("a death notice name cannot be replaced");
    }
    let mut placeholder = made;
    placeholder.push(0);
    let value = FString::from_ansi_units(placeholder);
    names.insert(body.to_vec(), value.clone());
    Ok(value)
}

const DESCRIPTION: &str = "Every s2c DeathNotify RPC field (on a spawned monster's channel, BP_NPC_Base_C, whose RPCs are NPC_C's, and on a player's pawn, ModularPlayerCharacter_C), every s2c RespawnClient field and every s2c ClinetNativeDeatNotice field of the captures' zone sessions, field header and parameters, bit for bit as the engine reassembles the bunches (ro-pcap walk-zone: whole sessions, reliable resends taken once, partial bunches appended). Each read with the catalog's layout to its last bit.";

const FIELDS: &str = "session: index of the zone session in its capture (chronological). dir: s2c. class: the class of the actor channel. rpc_class: the class whose net cache holds the RPC (NPC_C for BP_NPC_Base_C). rpc: the RPC. field_index: FieldNetIndex of the RPC. bits: bits of the field (WriteIntWrapped(FieldNetIndex, MaxIndex + 1), the packed parameter size, the parameters). param_bits: bits of the parameters. hex: the field after sanitization, LSB first, the last byte padded with zeros. replaced: the members holding placeholders. source_ref: <capture file>#<Wireshark frame number of the bunch (of its first piece, when partial)>.";

const METHOD: &str = "DeathNotify's only parameter NewHp is 0 at a death and is not sent (one presence bit) and RespawnClient has no parameter: nothing replaced. A ClinetNativeDeatNotice names two characters (DeatPlayerName, KillerActor): each name was replaced by the fixed-form name placeholder of its length, n, then x up to the length, then the number of the distinct name in decimal (equal names keep equal placeholders), which keeps the name's length and nothing else (no letter case, digit or separator position) and the field was written again by the generated codec; the captured values written again gave the captured bits, and the sanitized field kept their length, so only the names' bits differ. The location and the nations are game data and stay. Every field was then scanned at all eight bit offsets for every replaced name and for the token patterns (K125); the originals are not stored anywhere.";

fn death_tables(summary: &DeathConvertSummary, files: &str, min_samples: usize) -> String {
    let mut t = format!("\n{COMMENT}\n[udp-death]\n");
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("source = \"{files}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str("\n[udp-death.records_per_rpc]\n");
    for (rpc, n) in &summary.per_rpc {
        t.push_str(&format!("\"{rpc}\" = {n}\n"));
    }
    t.push_str(&format!(
        "\n[udp-death.sanitization]\nmethod = \"{METHOD}\"\nplayer_names = {}\n",
        summary.player_names
    ));
    t
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_net_ue::rpc::class_info;
    use ro_protocol::enums::{EDeathNoticeType, Nation};
    use ro_protocol::rep::Rpc;
    use ro_protocol::ue::Vector;

    const PAWN: &str = "ModularPlayerCharacter_C";

    fn field<R: Rpc>(rpc: &R, net_cache: &str, channel: &str) -> CapturedRpc {
        let mut w = BitWriter::new();
        write_rpc(rpc, class_info(net_cache).unwrap(), &mut NoRefs, &mut w).unwrap();
        let bits = w.num_bits();
        CapturedRpc {
            session: 0,
            frame: 1,
            class: class_info(channel).unwrap(),
            bytes: w.finish(false),
            bits,
        }
    }

    fn convert(rpc: &CapturedRpc) -> Result<Row, &'static str> {
        convert_field(
            rpc,
            "c#1".into(),
            &mut Sanitizer::new(),
            &mut BTreeMap::new(),
        )
    }

    fn notice(dead: &str, killer: &str) -> pawn::ClinetNativeDeatNoticeParams {
        pawn::ClinetNativeDeatNoticeParams {
            notice_type: Some(EDeathNoticeType::DeathNoticeCoordinates),
            deat_player_name: Some(FString::new(dead)),
            killer_actor: Some(FString::new(killer)),
            location_pf: Some(Vector {
                x: 1250.5,
                y: -310.25,
                z: 96.0,
            }),
            bpp_deat_nation_pf: Some(Nation::Karus),
            bpp_killer_nation_pf: Some(Nation::Elmorad),
        }
    }

    fn read_notice(row: &Row) -> pawn::ClinetNativeDeatNoticeParams {
        let bytes = hex::decode(&row.hex).unwrap();
        let mut r = BitReader::new(&bytes, row.bits);
        read_field_header(&mut r, class_info(PAWN).unwrap()).unwrap();
        let params = pawn::ClinetNativeDeatNoticeParams::decode(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        params
    }

    fn text(name: Option<&FString>) -> String {
        name.unwrap().to_text().unwrap()
    }

    #[test]
    fn a_monster_channel_field_names_npc_cs_death_notify() {
        let notify = npc_c::DeathNotifyParams { new_hp: Some(0) };
        let row = convert(&field(&notify, "NPC_C", "BP_NPC_Base_C")).unwrap();
        assert_eq!(
            (row.class, row.rpc_class, row.rpc, row.param_bits),
            ("BP_NPC_Base_C", "NPC_C", "DeathNotify", 1)
        );
        assert!(row.replaced.is_empty());
        let respawn = pawn::RespawnClientParams {};
        let row = convert(&field(&respawn, PAWN, PAWN)).unwrap();
        assert_eq!((row.rpc, row.param_bits), ("RespawnClient", 0));
    }

    #[test]
    fn another_rpc_or_a_short_field_is_refused() {
        let other = field(&pawn::RegeneServerParams {}, PAWN, PAWN);
        assert_eq!(
            convert(&other).unwrap_err(),
            "the field is not a death or revive RPC"
        );
        let mut short = field(&pawn::DeathNotifyParams { new_hp: Some(7) }, PAWN, PAWN);
        short.bits -= 1;
        assert!(convert(&short).is_err());
    }

    #[test]
    fn a_death_notice_keeps_its_bits_but_both_names() {
        let original = notice("Victim", "TheKiller");
        let captured = field(&original, PAWN, PAWN);
        let row = convert(&captured).unwrap();
        // The index of the served build (107 in 2026-12-04, 113 since 2026-12-17).
        let index = <pawn::ClinetNativeDeatNoticeParams as ro_protocol::rep::Rpc>::INFO.index;
        assert_eq!(
            (row.rpc, Some(row.field_index)),
            ("ClinetNativeDeatNotice", index.map(u32::from))
        );
        assert_eq!(row.replaced, ["DeatPlayerName", "KillerActor"]);
        assert_eq!(row.bits, captured.bits);
        assert_ne!(row.hex, hex::encode(&captured.bytes));
        let sanitized = read_notice(&row);
        let (dead, killer) = (
            text(sanitized.deat_player_name.as_ref()),
            text(sanitized.killer_actor.as_ref()),
        );
        assert_eq!((dead.len(), killer.len()), (6, 9));
        assert_eq!((dead.as_str(), killer.as_str()), ("nxxxx1", "nxxxxxxx2"));
        // Everything but the names is as captured.
        assert_eq!(
            (
                sanitized.notice_type,
                sanitized.location_pf,
                sanitized.bpp_deat_nation_pf,
                sanitized.bpp_killer_nation_pf
            ),
            (
                None,
                original.location_pf,
                original.bpp_deat_nation_pf,
                original.bpp_killer_nation_pf
            )
        );
    }

    #[test]
    fn a_name_keeps_its_placeholder_across_notices() {
        let mut sanitizer = Sanitizer::new();
        let mut names = BTreeMap::new();
        let first = field(&notice("Alpha", "Bravo7"), PAWN, PAWN);
        let second = field(&notice("Bravo7", "Charlie"), PAWN, PAWN);
        let a = convert_field(&first, "c#1".into(), &mut sanitizer, &mut names).unwrap();
        let b = convert_field(&second, "c#2".into(), &mut sanitizer, &mut names).unwrap();
        assert_eq!(names.len(), 3);
        assert_eq!(
            text(read_notice(&a).killer_actor.as_ref()),
            text(read_notice(&b).deat_player_name.as_ref())
        );
        // The originals are found in a captured field, and nowhere in the sanitized ones.
        assert!(refuse_leaks(&sanitizer, &[a, b]).is_ok());
        let mut leaked = convert_field(&first, "c#3".into(), &mut sanitizer, &mut names).unwrap();
        leaked.hex = hex::encode(&first.bytes);
        assert!(matches!(
            refuse_leaks(&sanitizer, &[leaked]),
            Err(ConvertError::Leak { originals, .. }) if !originals.is_empty()
        ));
    }

    #[test]
    fn a_wide_name_or_a_field_that_does_not_write_back_is_refused() {
        let mut wide = notice("Victim", "TheKiller");
        wide.killer_actor = Some(FString::new("Kill\u{e9}r\u{3a9}"));
        assert_eq!(
            convert(&field(&wide, PAWN, PAWN)).unwrap_err(),
            "a death notice name is not an ANSI text"
        );
        let captured = field(&notice("Victim", "TheKiller"), PAWN, PAWN);
        assert_eq!(
            sanitize_notice(
                &captured,
                &notice("Victim", "OtherOne1"),
                &mut Sanitizer::new(),
                &mut BTreeMap::new()
            )
            .unwrap_err(),
            "the captured death notice does not write back to its bits"
        );
    }

    #[test]
    fn the_tables_name_the_fixture_and_its_counts() {
        let mut per_rpc = BTreeMap::new();
        per_rpc.insert("BP_NPC_Base_C.DeathNotify".to_owned(), 3);
        let text = death_tables(
            &DeathConvertSummary {
                written: 3,
                per_rpc,
                player_names: 2,
            },
            "a.pcapng, b.pcapng",
            3,
        );
        assert!(text.starts_with(&format!("\n{COMMENT}\n")));
        assert_eq!(output::convention_broken(&text), None);
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["udp-death"]["min_samples"].as_integer(), Some(3));
        assert_eq!(
            t["udp-death"]["source"].as_str(),
            Some("a.pcapng, b.pcapng")
        );
        assert_eq!(
            t["udp-death"]["records_per_rpc"]["BP_NPC_Base_C.DeathNotify"].as_integer(),
            Some(3)
        );
        assert_eq!(
            t["udp-death"]["sanitization"]["player_names"].as_integer(),
            Some(2)
        );
    }
}
