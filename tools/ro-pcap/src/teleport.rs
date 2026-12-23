//! `ro-pcap convert-teleport` (Phase 2 Task 34 step 3): the s2c `TeleportUserSucces` fields of a
//! zone capture as a sanitized golden fixture (`udp-teleport.jsonl` and the `[udp-teleport]` tables
//! of `fixtures.toml`).
//!
//! The walker of `walk-zone` reassembles the old zone's bunches as the engine does and keeps each
//! `MMOPlayerState_C.TeleportUserSucces` field whole: its field header (`FieldNetIndex`, packed
//! payload size) and its parameters. The members of `BeaconTeleportUser` that carry a secret or an
//! identity are replaced at their exact bit positions by fixed-form placeholders of the same
//! length, so the bit layout and every other bit stay as captured (R-SEC-1, K125):
//! - `TeleportGuid` (the teleport token, secret): `teleport-guid-placeholder-<n>` padded with
//!   zeros to the original's length;
//! - `PlayerID` (a character id): `100000 + n`;
//! - `PlayerSesIdx` (a session index): `n`;
//! - `ZoneAdress` (the official zone server's IPv4 address): an address of the documentation ranges
//!   (RFC 5737) with the original's length.
//!
//! `n` numbers the distinct originals of each kind, so equal originals keep equal placeholders. The
//! generated codec then reads the sanitized field back and must find every captured value with the
//! placeholders in their places, and the output is scanned for every original and for the token
//! patterns at all eight bit offsets before anything is written.

use std::collections::BTreeMap;
use std::path::PathBuf;

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::rpc::{read_field_header, rpc_info};
use ro_protocol::FString;
use ro_protocol::bits::{read_int, read_present, write_int};
use ro_protocol::rpcs::mmo_player_state_c::TeleportUserSuccesParams;
use ro_protocol::structs::BeaconTeleportUser;
use serde::Serialize;

use crate::convert::ConvertError;
use crate::fixture::valid_name;
use crate::output;
use crate::sanitize::leak::{self, LeakReport};
use crate::sanitize::{Kind, Sanitizer};
use crate::zone_walk::{CapturedRpc, captured_rpcs};

/// Fewest `TeleportUserSucces` fields to write: the two zone changes of official session 2
/// (`docs/phase-2/blockers.md` R-05 #3).
pub const MIN_SAMPLES_TELEPORT: usize = 2;

/// The RPCs the walker keeps.
const RPCS: [&str; 1] = [TeleportUserSuccesParams::NAME];

/// The members the converter replaces, in field order.
const REPLACED: [&str; 4] = [
    "TeleportInfo.TeleportGuid",
    "TeleportInfo.PlayerID",
    "TeleportInfo.PlayerSesIdx",
    "TeleportInfo.ZoneAdress",
];

/// The start of a `TeleportGuid` placeholder.
const GUID_STEM: &str = "teleport-guid-placeholder-";

/// `PlayerID` placeholders are this plus their number.
const PLAYER_ID_BASE: i64 = 100_000;

/// The IPv4 documentation ranges (RFC 5737), tried in this order for a placeholder address.
const DOCUMENTATION_PREFIXES: [&str; 3] = ["203.0.113.", "198.51.100.", "192.0.2."];

/// What to convert and where to put it.
#[derive(Debug, Clone)]
pub struct TeleportConvertOptions {
    /// A pcapng capture with zone sessions (zone UDP is not encrypted: no session key is read).
    pub capture: PathBuf,
    /// Build label of the output directory, e.g. `2026-12-04`.
    pub build: String,
    /// Output directory: `udp-teleport.jsonl` is written there and the `[udp-teleport]` tables of
    /// `fixtures.toml` are replaced (the other tables are kept).
    pub out: PathBuf,
    /// Fewest fields to write.
    pub min_samples: usize,
}

/// What a conversion wrote (counts only).
#[derive(Debug, Clone, Default)]
pub struct TeleportConvertSummary {
    /// Fields written.
    pub written: usize,
    /// Replacements per kind.
    pub counts: BTreeMap<&'static str, usize>,
}

/// One fixture record.
#[derive(Serialize)]
struct Row {
    session: usize,
    dir: &'static str,
    class: &'static str,
    rpc: &'static str,
    field_index: u32,
    bits: usize,
    param_bits: usize,
    hex: String,
    replaced: [&'static str; 4],
    source_ref: String,
}

/// A sanitized field.
#[derive(Debug)]
struct Sanitized {
    bytes: Vec<u8>,
    bits: usize,
    param_bits: usize,
    index: u32,
}

/// Converts the `TeleportUserSucces` fields of the capture into `udp-teleport.jsonl` and the
/// `[udp-teleport]` tables of `fixtures.toml`.
///
/// Order of work: capture guard, walk, sanitize in memory, read every sanitized field back, scan
/// the result for every original, and only then write. On any error nothing is written. The
/// result is deterministic.
///
/// # Errors
/// See [`ConvertError`]; a field that does not have the catalog's layout is
/// [`ConvertError::Layout`].
pub fn convert_teleport(
    options: &TeleportConvertOptions,
) -> Result<TeleportConvertSummary, ConvertError> {
    if !valid_name(&options.build) {
        return Err(ConvertError::BadBuild);
    }
    if options.min_samples == 0 {
        return Err(ConvertError::ZeroMinSamples);
    }
    let (file, captured) = captured_rpcs(&options.capture, &RPCS)?;
    let mut sanitizer = Sanitizer::new();
    let mut rows = Vec::with_capacity(captured.len());
    let mut fields = Vec::with_capacity(captured.len());
    for rpc in &captured {
        let source_ref = format!("{file}#{}", rpc.frame);
        let field = sanitize_field(rpc, &mut sanitizer).map_err(|reason| ConvertError::Layout {
            source_ref: source_ref.clone(),
            reason,
        })?;
        rows.push(Row {
            session: rpc.session,
            dir: "s2c",
            class: TeleportUserSuccesParams::CLASS,
            rpc: TeleportUserSuccesParams::NAME,
            field_index: field.index,
            bits: field.bits,
            param_bits: field.param_bits,
            hex: hex::encode(&field.bytes),
            replaced: REPLACED,
            source_ref,
        });
        fields.push(field);
    }
    if rows.len() < options.min_samples {
        return Err(ConvertError::TooFewSamples {
            what: "udp-teleport",
            records: rows.len(),
            min_samples: options.min_samples,
        });
    }
    let jsonl = output::jsonl(&rows)?;
    // The fields are scanned as bit streams; the jsonl holds nothing else from the capture (its
    // hexadecimal text of the fields would read as a hex id to the token net).
    let mut report = LeakReport::default();
    for field in &fields {
        leak::scan(&sanitizer, &field.bytes, true, &mut report);
    }
    if !report.is_clean() {
        return Err(ConvertError::Leak {
            originals: report.originals,
            tokens: report.tokens,
        });
    }
    let summary = TeleportConvertSummary {
        written: rows.len(),
        counts: sanitizer.counts().clone(),
    };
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
    let toml = output::put_part(
        &existing,
        "udp-teleport",
        &teleport_tables(&summary, &file, options.min_samples),
    );
    output::write_all(
        &options.out,
        &[("udp-teleport.jsonl", jsonl), ("fixtures.toml", toml)],
    )?;
    Ok(summary)
}

const DESCRIPTION: &str = "Every s2c MMOPlayerState_C.TeleportUserSucces RPC field of the capture's zone sessions (the old zone's answer to a zone or channel change: the destination and the teleport token, BeaconTeleportUser), field header and parameters, bit for bit as the engine reassembles the bunches (ro-pcap walk-zone: reliable resends taken once, partial bunches appended). The capture is of 2026-12-10 (official session 2, docs/phase-2/official-session.md) and decodes with this build's tables.";

const FIELDS: &str = "session: index of the zone session in the capture (chronological). dir: s2c. class and rpc: the RPC. field_index: FieldNetIndex of the RPC in the class net cache. bits: bits of the field (WriteIntWrapped(FieldNetIndex, MaxIndex + 1), the packed parameter size, the parameters). param_bits: bits of the parameters. hex: the field after sanitization, LSB first, the last byte padded with zeros. replaced: the members holding placeholders. source_ref: <capture file>#<Wireshark frame number of the bunch (of its first piece, when partial)>.";

const METHOD: &str = "The members that carry a secret or an identity were replaced in memory at their exact bit positions by fixed-form placeholders of the same length, so the bit layout and every other bit are as captured: TeleportGuid (the teleport token) by teleport-guid-placeholder-<n> padded with zeros to its length, PlayerID (a character id) by 100000 + n, PlayerSesIdx (a session index) by n, ZoneAdress (the zone server's IPv4 address) by an address of the documentation ranges (RFC 5737) of the same length; n numbers the distinct originals of each kind. The generated codec read every sanitized field back and found the captured values with the placeholders in their places. The result was scanned for every replaced original and for the token patterns at all eight bit offsets; the originals are not stored anywhere.";

fn teleport_tables(summary: &TeleportConvertSummary, file: &str, min_samples: usize) -> String {
    let mut t = format!("\n{}\n[udp-teleport]\n", output::TELEPORT_COMMENT);
    t.push_str(&format!("min_samples = {min_samples}\n"));
    t.push_str(&format!("records = {}\n", summary.written));
    t.push_str(&format!("source = \"{file}\"\n"));
    t.push_str(&format!("description = \"{DESCRIPTION}\"\n"));
    t.push_str(&format!("fields = \"{FIELDS}\"\n"));
    t.push_str(&format!(
        "\n[udp-teleport.sanitization]\nmethod = \"{METHOD}\"\n"
    ));
    t.push_str("\n[udp-teleport.sanitization.counts]\n");
    for (kind, n) in &summary.counts {
        t.push_str(&format!("{kind} = {n}\n"));
    }
    t
}

/// `stem`, zeros and the decimal `n`, `len` characters in all; the stem is cut when it does not
/// fit.
fn fixed_text(stem: &str, n: usize, len: usize) -> Option<Vec<u8>> {
    let digits = n.to_string();
    let room = len.checked_sub(digits.len())?;
    let stem = stem.get(..stem.len().min(room))?;
    let zeros = "0".repeat(room.saturating_sub(stem.len()));
    Some(format!("{stem}{zeros}{digits}").into_bytes())
}

/// An IPv4 address of the documentation ranges with `len` characters, numbered `n` (from 1).
fn fixed_ipv4(n: usize, len: usize) -> Option<Vec<u8>> {
    DOCUMENTATION_PREFIXES.iter().find_map(|prefix| {
        let width = len.checked_sub(prefix.len())?;
        let low = match width {
            1 => 0,
            2 => 10,
            3 => 100,
            _ => return None,
        };
        let octet = n.checked_add(low)?;
        let text = octet.to_string();
        (octet <= 255 && text.len() == width).then(|| format!("{prefix}{text}").into_bytes())
    })
}

/// The field being sanitized: the bits read so far up to `mark` are already in `out`.
struct Patch<'a> {
    bytes: &'a [u8],
    bits: usize,
    r: BitReader<'a>,
    out: BitWriter,
    mark: usize,
}

impl<'a> Patch<'a> {
    fn new(bytes: &'a [u8], bits: usize) -> Self {
        Self {
            bytes,
            bits,
            r: BitReader::new(bytes, bits),
            out: BitWriter::new(),
            mark: 0,
        }
    }

    /// Copies the captured bits read since the last mark.
    fn keep(&mut self) -> Result<(), &'static str> {
        let to = self.r.position();
        let mut from = BitReader::new(self.bytes, self.bits);
        for _ in 0..self.mark {
            from.read_bit()
                .map_err(|_| "a bit range beyond the field")?;
        }
        for _ in self.mark..to {
            let bit = from
                .read_bit()
                .map_err(|_| "a bit range beyond the field")?;
            self.out.write_bit(bit);
        }
        self.mark = to;
        Ok(())
    }

    /// Puts `replacement` in place of the bits read since the last mark; it must have as many.
    fn put(&mut self, replacement: &BitWriter) -> Result<(), &'static str> {
        let to = self.r.position();
        if replacement.num_bits() != to.saturating_sub(self.mark) {
            return Err("a placeholder does not have the original's bit length");
        }
        self.out.append(replacement);
        self.mark = to;
        Ok(())
    }
}

/// The ANSI text of a non-empty `FString` whose last unit is its terminator, printable ASCII only
/// (the placeholders are, so the bit length stays).
fn ansi_text(value: &FString, what: &'static str) -> Result<Vec<u8>, &'static str> {
    let units = value.ansi_units().ok_or(what)?;
    let (last, body) = units.split_last().ok_or(what)?;
    if *last != 0 || body.is_empty() || !body.iter().all(u8::is_ascii_graphic) {
        return Err(what);
    }
    Ok(body.to_vec())
}

/// The bits of an ANSI `FString` with `text` and a terminator.
fn fstring_bits(text: &[u8]) -> Result<(FString, BitWriter), &'static str> {
    let mut units = text.to_vec();
    units.push(0);
    let value = FString::from_ansi_units(units);
    let mut w = BitWriter::new();
    value
        .write_bits(&mut w, "placeholder")
        .map_err(|_| "a placeholder does not encode")?;
    Ok((value, w))
}

/// The bits of an `i32`.
fn int_bits(value: i32) -> Result<BitWriter, &'static str> {
    let mut w = BitWriter::new();
    write_int(&mut w, value, None, "placeholder").map_err(|_| "a placeholder does not encode")?;
    Ok(w)
}

/// A placeholder number for the decimal `original`: `base + n`, as an `i32`.
fn fixed_int(
    sanitizer: &mut Sanitizer,
    original: i32,
    kind: Kind,
    base: i64,
) -> Result<i32, &'static str> {
    let made = sanitizer
        .replace_fixed(original.to_string().as_bytes(), kind, |n| {
            let value = i64::try_from(n).ok()?.checked_add(base)?;
            i32::try_from(value)
                .ok()
                .map(|v| v.to_string().into_bytes())
        })
        .ok_or("no placeholder number is free")?;
    std::str::from_utf8(&made)
        .ok()
        .and_then(|t| t.parse::<i32>().ok())
        .ok_or("no placeholder number is free")
}

const F: &str = "TeleportUserSucces";

/// Sanitizes one `TeleportUserSucces` field (see the module documentation).
fn sanitize_field(rpc: &CapturedRpc, sanitizer: &mut Sanitizer) -> Result<Sanitized, &'static str> {
    let rd = |_| "the parameters do not read with the catalog layout";
    let mut p = Patch::new(&rpc.bytes, rpc.bits);
    let header =
        read_field_header(&mut p.r, rpc.class).map_err(|_| "the field header does not read")?;
    let info = rpc_info(rpc.class.name, header.index).ok_or("no RPC has this field index")?;
    if info.class != TeleportUserSuccesParams::CLASS || info.name != TeleportUserSuccesParams::NAME
    {
        return Err("the field is not TeleportUserSucces");
    }
    if header.payload_bits != p.r.remaining() {
        return Err("the parameters do not fill the field");
    }
    let params_start = p.r.position();
    let original = {
        let mut r = BitReader::new(&rpc.bytes, rpc.bits);
        for _ in 0..params_start {
            r.read_bit().map_err(|_| "a bit range beyond the field")?;
        }
        let params = TeleportUserSuccesParams::decode(&mut r).map_err(rd)?;
        if r.remaining() != 0 {
            return Err("bits are left after the parameters");
        }
        params
    };
    let mut expected = original.teleport_info.clone().ok_or("no TeleportInfo")?;

    if !read_present(&mut p.r, F).map_err(rd)? {
        return Err("no TeleportInfo");
    }
    FString::read_bits(&mut p.r, F).map_err(rd)?; // TeleportError: kept.

    p.keep()?;
    let guid = ansi_text(
        &FString::read_bits(&mut p.r, F).map_err(rd)?,
        "TeleportGuid is not printable ANSI text",
    )?;
    let made = sanitizer
        .replace_fixed(&guid, Kind::TeleportGuid, |n| {
            fixed_text(GUID_STEM, n, guid.len())
        })
        .ok_or("no TeleportGuid placeholder fits")?;
    let (value, bits) = fstring_bits(&made)?;
    p.put(&bits)?;
    expected.teleport_guid = value;

    let player = read_int::<i32>(&mut p.r, None, F).map_err(rd)?;
    let player = fixed_int(sanitizer, player, Kind::CharacterId, PLAYER_ID_BASE)?;
    p.put(&int_bits(player)?)?;
    expected.player_id = player;

    let session = read_int::<i32>(&mut p.r, None, F).map_err(rd)?;
    let session = fixed_int(sanitizer, session, Kind::SessionIndex, 0)?;
    p.put(&int_bits(session)?)?;
    expected.player_ses_idx = session;

    read_int::<i32>(&mut p.r, None, F).map_err(rd)?; // ZoneID: kept.
    read_int::<i32>(&mut p.r, None, F).map_err(rd)?; // ZonePort: kept.

    p.keep()?;
    let address = ansi_text(
        &FString::read_bits(&mut p.r, F).map_err(rd)?,
        "ZoneAdress is not printable ANSI text",
    )?;
    let made = sanitizer
        .replace_fixed(&address, Kind::IpAddress, |n| fixed_ipv4(n, address.len()))
        .ok_or("no ZoneAdress placeholder fits")?;
    let (value, bits) = fstring_bits(&made)?;
    p.put(&bits)?;
    expected.zone_adress = value;

    read_int::<i32>(&mut p.r, None, F).map_err(rd)?; // ZoneKanalID: kept.
    if read_present(&mut p.r, F).map_err(rd)? {
        FString::read_bits(&mut p.r, F).map_err(rd)?; // ZoneNamePacket: kept.
    }
    if p.r.remaining() != 0 {
        return Err("bits are left after the parameters");
    }
    p.keep()?;

    let bits = p.out.num_bits();
    if bits != rpc.bits {
        return Err("the sanitized field has another length");
    }
    let bytes = p.out.finish(false);
    check_read_back(&bytes, bits, params_start, &original, expected)?;
    Ok(Sanitized {
        bytes,
        bits,
        param_bits: header.payload_bits,
        index: header.index,
    })
}

/// The generated codec reads the sanitized parameters as the captured ones with the placeholders
/// in their places, and nothing is left.
fn check_read_back(
    bytes: &[u8],
    bits: usize,
    params_start: usize,
    original: &TeleportUserSuccesParams,
    expected: BeaconTeleportUser,
) -> Result<(), &'static str> {
    let mut r = BitReader::new(bytes, bits);
    for _ in 0..params_start {
        r.read_bit().map_err(|_| "a bit range beyond the field")?;
    }
    let back = TeleportUserSuccesParams::decode(&mut r)
        .map_err(|_| "the sanitized parameters do not read")?;
    let want = TeleportUserSuccesParams {
        teleport_info: Some(expected),
        zone_name_packet: original.zone_name_packet.clone(),
    };
    if back != want || r.remaining() != 0 {
        return Err(
            "the sanitized parameters do not read back as the captured ones with the placeholders",
        );
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_net_ue::rpc::{class_info, write_rpc};
    use ro_protocol::rep::RepContext;
    use ro_protocol::ue::ObjectRef;
    use ro_protocol::{DecodeError, EncodeError};

    struct NoRefs;

    impl RepContext for NoRefs {
        fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
            Ok(())
        }
        fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
            Ok(())
        }
    }

    fn params(guid: &str, player: i32, session: i32, address: &str) -> TeleportUserSuccesParams {
        TeleportUserSuccesParams {
            teleport_info: Some(BeaconTeleportUser {
                teleport_error: FString::default(),
                teleport_guid: FString::new(guid),
                player_id: player,
                player_ses_idx: session,
                zone_id: 7001,
                zone_port: 7001,
                zone_adress: FString::new(address),
                zone_kanal_id: 1,
            }),
            zone_name_packet: Some(FString::new("L_Dorion")),
        }
    }

    fn field(p: &TeleportUserSuccesParams) -> CapturedRpc {
        let class = class_info(TeleportUserSuccesParams::CLASS).unwrap();
        let mut w = BitWriter::new();
        write_rpc(p, class, &mut NoRefs, &mut w).unwrap();
        let bits = w.num_bits();
        CapturedRpc {
            session: 0,
            frame: 1,
            class,
            bytes: w.finish(false),
            bits,
        }
    }

    #[test]
    fn placeholders_have_the_original_length() {
        assert_eq!(
            fixed_text(GUID_STEM, 1, 35).unwrap(),
            b"teleport-guid-placeholder-000000001"
        );
        assert_eq!(fixed_text(GUID_STEM, 12, 5).unwrap(), b"tel12");
        assert_eq!(fixed_text(GUID_STEM, 123, 2), None);
        assert_eq!(fixed_ipv4(1, 12).unwrap(), b"203.0.113.11");
        assert_eq!(fixed_ipv4(2, 11).unwrap(), b"203.0.113.2");
        assert_eq!(fixed_ipv4(1, 14).unwrap(), b"198.51.100.101");
        assert_eq!(fixed_ipv4(1, 9).unwrap(), b"192.0.2.1");
        assert_eq!(fixed_ipv4(1, 7), None);
        assert_eq!(fixed_ipv4(300, 12), None);
    }

    #[test]
    fn the_secret_members_get_placeholders_in_place_and_the_rest_stays() {
        let guid = "0A1B2C3D-4E5F-6071-8293-A4B5C6D7E8F";
        let captured = field(&params(guid, 765_432, 17, "198.51.100.4"));
        let mut s = Sanitizer::new();
        let out = sanitize_field(&captured, &mut s).unwrap();
        assert_eq!(out.bits, captured.bits);
        assert_eq!(out.index, 48);
        // Exactly the bits our writer gives for the placeholders.
        let want = field(&params(
            "teleport-guid-placeholder-000000001",
            100_001,
            1,
            "203.0.113.11",
        ));
        assert_eq!(out.bits, want.bits);
        assert_eq!(out.bytes, want.bytes);
        // The original is gone, at every bit offset.
        let mut report = LeakReport::default();
        leak::scan(&s, &out.bytes, true, &mut report);
        assert!(report.is_clean(), "{report:?}");
        leak::scan(&s, &captured.bytes, true, &mut report);
        assert!(!report.is_clean(), "the scan does not see the originals");
        // A second field of the same player keeps the player's placeholder.
        let second = field(&params(
            guid.replace('0', "9").as_str(),
            765_432,
            3,
            "198.51.100.5",
        ));
        let out = sanitize_field(&second, &mut s).unwrap();
        let want = field(&params(
            "teleport-guid-placeholder-000000002",
            100_001,
            2,
            "203.0.113.12",
        ));
        assert_eq!(out.bytes, want.bytes);
    }

    #[test]
    fn another_rpc_or_an_unprintable_token_is_refused() {
        let mut s = Sanitizer::new();
        let mut other = field(&params("abc", 1, 1, "198.51.100.6"));
        other.class = class_info("MMOPlayerController_C").unwrap();
        assert!(sanitize_field(&other, &mut s).is_err());
        let empty = field(&params("", 765_432, 1, "198.51.100.4"));
        assert_eq!(
            sanitize_field(&empty, &mut s).unwrap_err(),
            "TeleportGuid is not printable ANSI text"
        );
        let wide = field(&params("ğüş-token", 765_432, 1, "198.51.100.4"));
        assert_eq!(
            sanitize_field(&wide, &mut s).unwrap_err(),
            "TeleportGuid is not printable ANSI text"
        );
    }

    #[test]
    fn the_tables_name_the_fixture_and_its_counts() {
        let mut counts = BTreeMap::new();
        counts.insert("teleport_guid", 2);
        let text = teleport_tables(
            &TeleportConvertSummary { written: 2, counts },
            "capture.pcapng",
            2,
        );
        assert!(text.starts_with(&format!("\n{}\n", output::TELEPORT_COMMENT)));
        assert_eq!(output::convention_broken(&text), None);
        let t: toml::Table = text.parse().unwrap();
        assert_eq!(t["udp-teleport"]["min_samples"].as_integer(), Some(2));
        assert_eq!(t["udp-teleport"]["records"].as_integer(), Some(2));
        assert_eq!(
            t["udp-teleport"]["sanitization"]["counts"]["teleport_guid"].as_integer(),
            Some(2)
        );
    }
}
