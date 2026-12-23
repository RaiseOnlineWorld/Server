//! The committed UDP fixtures (`udp-packets.jsonl`, `udp-bunches.jsonl`) against the generated
//! packet codecs of `ro_protocol::packet`, and the capture guard.
//!
//! A test corpus only (R-PROTO-9): these tests read the fixtures, production code never does.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_bitstream::{BitReader, BitWriter};
use ro_pcap::{
    ConvertError, Fixture, assert_non_vacuous, check_capture, holds_no_identity,
    is_name_placeholder, load_fixture,
};
use ro_protocol::Dir;
use ro_protocol::packet::{BunchHeader, HandshakePacket, PacketHeader, StatelessHeader};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap};
use std::path::Path;

const BUILD: &str = "2026-12-04";

fn packets() -> Fixture {
    load_fixture(BUILD, "udp-packets")
}

fn bunches() -> Fixture {
    load_fixture(BUILD, "udp-bunches")
}

fn text<'a>(v: &'a Value, key: &str) -> &'a str {
    v[key]
        .as_str()
        .unwrap_or_else(|| panic!("{key} is not text"))
}

fn num(v: &Value, key: &str) -> u64 {
    v[key]
        .as_u64()
        .unwrap_or_else(|| panic!("{key} is not a number"))
}

fn flag(v: &Value, key: &str) -> bool {
    v[key]
        .as_bool()
        .unwrap_or_else(|| panic!("{key} is not a bool"))
}

fn usize_of(v: &Value, key: &str) -> usize {
    usize::try_from(num(v, key)).unwrap()
}

fn dir(v: &Value) -> Dir {
    match text(v, "dir") {
        "c2s" => Dir::C2S,
        "s2c" => Dir::S2C,
        other => panic!("unknown dir {other}"),
    }
}

fn opt_u64(v: &Value) -> Option<u64> {
    if v.is_null() { None } else { v.as_u64() }
}

/// Session and source_ref identify one captured datagram.
fn packet_key(v: &Value) -> (u64, String) {
    (num(v, "session"), text(v, "source_ref").to_owned())
}

fn check_data_header(rec: &Value, sh: &StatelessHeader, ph: &PacketHeader) {
    let h = &rec["header"];
    assert_eq!(num(h, "session_id"), u64::from(sh.session_id));
    assert_eq!(num(h, "client_id"), u64::from(sh.client_id));
    assert_eq!(
        num(h, "history_word_count_code"),
        u64::from(ph.history_word_count_code)
    );
    assert_eq!(num(h, "acked_seq"), u64::from(ph.acked_seq));
    assert_eq!(num(h, "seq"), u64::from(ph.seq));
    let history: Vec<u64> = h["history"]
        .as_array()
        .unwrap()
        .iter()
        .map(|w| w.as_u64().unwrap())
        .collect();
    assert_eq!(
        history,
        ph.history.iter().map(|w| u64::from(*w)).collect::<Vec<_>>()
    );
    assert_eq!(num(h, "acked_history_seq"), u64::from(ph.acked_history_seq));
    assert_eq!(flag(h, "has_packet_info"), ph.has_packet_info);
    assert_eq!(
        opt_u64(&h["jitter_clock_ms"]),
        ph.jitter_clock_ms.map(u64::from)
    );
    assert_eq!(flag(h, "has_server_frame_time"), ph.has_server_frame_time);
    assert_eq!(
        opt_u64(&h["server_frame_time_ms"]),
        ph.server_frame_time_ms.map(u64::from)
    );
}

fn check_handshake_header(rec: &Value, sh: &StatelessHeader, hp: &HandshakePacket) {
    let h = &rec["header"];
    assert_eq!(num(h, "session_id"), u64::from(sh.session_id));
    assert_eq!(num(h, "client_id"), u64::from(sh.client_id));
    assert_eq!(flag(h, "restart_handshake"), hp.restart_handshake);
    assert_eq!(num(h, "min_version"), u64::from(hp.min_version));
    assert_eq!(num(h, "cur_version"), u64::from(hp.cur_version));
    assert_eq!(num(h, "packet_type"), u64::from(u8::from(hp.packet_type)));
    assert_eq!(num(h, "sent_count"), u64::from(hp.sent_count));
    assert_eq!(
        opt_u64(&h["network_version"]),
        hp.network_version.map(u64::from)
    );
    assert_eq!(
        opt_u64(&h["network_features"]),
        hp.network_features.map(u64::from)
    );
    assert_eq!(opt_u64(&h["secret_id"]), hp.secret_id.map(u64::from));
    assert_eq!(
        opt_u64(&h["timestamp_bits"]),
        hp.timestamp.map(f64::to_bits)
    );
    let cookie = h["cookie"].as_str().map(|c| hex::decode(c).unwrap());
    assert_eq!(cookie, hp.cookie.map(|c| c.to_vec()));
    let orig = h["orig_cookie"].as_str().map(|c| hex::decode(c).unwrap());
    assert_eq!(orig, hp.orig_cookie.map(|c| c.to_vec()));
    assert_eq!(
        hex::decode(text(h, "random_padding")).unwrap(),
        hp.random_padding
    );
}

/// Checks the bunch record's own header fields against a decode of its bits; returns the header.
fn check_bunch_record(b: &Value) -> BunchHeader {
    let bytes = hex::decode(text(b, "hex")).unwrap();
    let bits = usize_of(b, "bits");
    assert_eq!(
        bytes.len(),
        bits.div_ceil(8),
        "hex holds exactly the bunch bits"
    );
    let mut r = BitReader::new(&bytes, bits);
    let h = BunchHeader::decode(&mut r).unwrap();
    assert_eq!(r.remaining(), usize_of(b, "data_bits"));
    assert_eq!(u64::from(h.bunch_data_bits), num(b, "data_bits"));
    assert_eq!(u64::from(h.ch_index), num(b, "channel"));
    assert_eq!(h.open, flag(b, "open"));
    assert_eq!(h.close, flag(b, "close"));
    assert_eq!(h.reliable, flag(b, "reliable"));
    assert_eq!(h.partial, flag(b, "partial"));
    assert_eq!(h.partial_initial, flag(b, "partial_initial"));
    assert_eq!(h.partial_final, flag(b, "partial_final"));
    assert_eq!(
        h.partial_custom_exports_final,
        flag(b, "partial_custom_exports_final")
    );
    assert_eq!(
        h.has_package_map_exports,
        flag(b, "has_package_map_exports")
    );
    assert_eq!(
        h.has_must_be_mapped_guids,
        flag(b, "has_must_be_mapped_guids")
    );
    assert_eq!(h.is_replication_paused, flag(b, "is_replication_paused"));
    assert_eq!(h.ch_sequence.map(u64::from), opt_u64(&b["ch_seq"]));
    assert_eq!(
        h.close_reason.map(|c| u64::from(u8::from(c))),
        opt_u64(&b["close_reason"])
    );
    // The encoder writes the same header bits.
    let mut w = BitWriter::new();
    h.encode(&mut w).unwrap();
    let encoded = w.finish(false);
    let header_bits = bits - usize_of(b, "data_bits");
    let mut original = BitWriter::new();
    original.write_raw_bits(&bytes, header_bits).unwrap();
    assert_eq!(encoded, original.finish(false), "bunch header re-encodes");
    h
}

#[test]
fn converted_bunches_reassemble_to_the_captured_packets() {
    let pk = packets();
    let bn = bunches();
    let mut by_packet: BTreeMap<(u64, String), Vec<&Value>> = BTreeMap::new();
    for b in &bn.records {
        check_bunch_record(b);
        by_packet.entry(packet_key(b)).or_default().push(b);
    }
    let mut reassembled = 0usize;
    let mut bunches_placed = 0usize;
    let mut kinds: HashMap<&str, usize> = HashMap::new();
    for p in &pk.records {
        let bytes = hex::decode(text(p, "hex")).unwrap();
        let bits = usize_of(p, "bits");
        let mut r = BitReader::new(&bytes, bits);
        let sh = StatelessHeader::decode(&mut r).unwrap();
        let mut w = BitWriter::new();
        sh.encode(&mut w).unwrap();
        let kind = text(p, "kind");
        *kinds.entry(kind).or_insert(0) += 1;
        match kind {
            "handshake" => {
                assert!(sh.is_handshake);
                let hp = HandshakePacket::decode(&mut r).unwrap();
                assert_eq!(r.remaining(), 0, "handshake ends at the padding");
                check_handshake_header(p, &sh, &hp);
                hp.encode(&mut w).unwrap();
                assert!(
                    !by_packet.contains_key(&packet_key(p)),
                    "a handshake packet has no bunches"
                );
            }
            "data" => {
                assert!(!sh.is_handshake);
                let ph = PacketHeader::decode(dir(p), &mut r).unwrap();
                check_data_header(p, &sh, &ph);
                ph.encode(dir(p), &mut w).unwrap();
                let list = by_packet.get(&packet_key(p)).cloned().unwrap_or_default();
                assert_eq!(
                    list.len(),
                    usize_of(&p["header"], "bunches"),
                    "every bunch of {} is in the fixture",
                    text(p, "source_ref")
                );
                let mut sorted = list.clone();
                sorted.sort_by_key(|b| num(b, "index"));
                for (i, b) in sorted.iter().enumerate() {
                    assert_eq!(usize_of(b, "index"), i);
                    assert_eq!(text(b, "dir"), text(p, "dir"));
                    let bb = hex::decode(text(b, "hex")).unwrap();
                    w.write_raw_bits(&bb, usize_of(b, "bits")).unwrap();
                    bunches_placed += 1;
                }
                // UNetConnection's termination bit; PacketHandler adds the second below.
                w.write_bit(true);
            }
            other => panic!("unknown kind {other}"),
        }
        assert_eq!(w.num_bits(), bits + usize::from(kind == "data"));
        assert_eq!(
            w.finish(true),
            bytes,
            "{} does not reassemble",
            text(p, "source_ref")
        );
        reassembled += 1;
    }
    assert_eq!(
        bunches_placed,
        bn.records.len(),
        "every bunch has its packet"
    );
    assert!(kinds.get("handshake").copied().unwrap_or(0) > 0);
    assert!(kinds.get("data").copied().unwrap_or(0) > 0);
    assert_non_vacuous(reassembled, &pk);
    assert_non_vacuous(bunches_placed, &bn);
}

#[test]
fn guid_normalization_is_consistent_within_a_session() {
    let bn = bunches();
    let mut sessions: BTreeMap<u64, (HashMap<u64, u64>, u64)> = BTreeMap::new();
    let mut checked = 0usize;
    let mut with_guids = 0usize;
    for b in &bn.records {
        let (map, next) = sessions.entry(num(b, "session")).or_default();
        let pairs = b["guid_map"].as_array().unwrap();
        let mut seen_here = Vec::new();
        for pair in pairs {
            let pair = pair.as_array().unwrap();
            assert_eq!(pair.len(), 2);
            let captured = pair[0].as_u64().unwrap();
            assert_ne!(captured, 0, "the null NetGUID is never mapped");
            assert!(
                !seen_here.contains(&captured),
                "a GUID is listed once per bunch"
            );
            seen_here.push(captured);
            // Packet mates keep their NetGUIDs but take no part in the numbering.
            if text(b, "role") == "packet_mate" {
                assert!(pair[1].is_null(), "a packet mate has no normalized index");
                continue;
            }
            let normalized = pair[1].as_u64().unwrap();
            match map.get(&captured) {
                Some(known) => assert_eq!(*known, normalized, "GUID {captured} changed index"),
                None => {
                    assert_eq!(normalized, *next, "indices follow the order of first use");
                    map.insert(captured, normalized);
                    *next += 1;
                }
            }
        }
        if !pairs.is_empty() {
            with_guids += 1;
        }
        // An opened dynamic actor always names its actor, archetype and level.
        if text(b, "role") == "actor_open" && flag(b, "open") {
            assert!(
                !pairs.is_empty(),
                "open without GUIDs: {}",
                text(b, "source_ref")
            );
        }
        checked += 1;
    }
    assert!(with_guids > 0, "no bunch carries a NetGUID");
    assert_non_vacuous(checked, &bn);
}

#[test]
fn control_bunches_agree_with_the_nmt_fixture() {
    // The same NMT messages were sanitized once: the control bunches carry the bodies of nmt.jsonl.
    let nmt = load_fixture(BUILD, "nmt");
    let by_ref: HashMap<&str, &Value> = nmt
        .records
        .iter()
        .map(|r| (text(r, "source_ref"), r))
        .collect();
    let bn = bunches();
    let mut compared = 0usize;
    for b in bn.records.iter().filter(|b| text(b, "role") == "control") {
        let Some(n) = by_ref.get(text(b, "source_ref")) else {
            continue;
        };
        let bytes = hex::decode(text(b, "hex")).unwrap();
        let bits = usize_of(b, "bits");
        let data_bits = usize_of(b, "data_bits");
        let mut r = BitReader::new(&bytes, bits);
        BunchHeader::decode(&mut r).unwrap();
        let mut body = BitWriter::new();
        let mut left = data_bits;
        while left > 0 {
            let step = left.min(32);
            let n = u32::try_from(step).unwrap();
            body.write_bits(r.read_bits(n).unwrap(), n);
            left -= step;
        }
        assert_eq!(usize_of(n, "bits"), data_bits);
        assert_eq!(body.finish(false), hex::decode(text(n, "hex")).unwrap());
        compared += 1;
    }
    // Every NMT record of the reference session's join window is among the control bunches.
    let pk = packets();
    let reference = pk
        .records
        .iter()
        .find(|p| num(p, "session") == 0)
        .map(|p| text(p, "source_ref").split('#').next().unwrap().to_owned())
        .unwrap();
    let frame_of = |r: &str| r.rsplit('#').next().unwrap().parse::<u64>().unwrap();
    let last_join_frame = pk
        .records
        .iter()
        .filter(|p| num(p, "session") == 0 && text(p, "window") == "join")
        .map(|p| frame_of(text(p, "source_ref")))
        .max()
        .unwrap();
    // nmt.jsonl repeats some records (the prototype's corpus holds them twice): count datagrams.
    let expected = nmt
        .records
        .iter()
        .map(|r| text(r, "source_ref"))
        .filter(|s| s.starts_with(&format!("{reference}#")) && frame_of(s) <= last_join_frame)
        .collect::<std::collections::BTreeSet<_>>()
        .len();
    assert!(
        expected > 0,
        "nmt.jsonl has no record of the reference join"
    );
    assert_eq!(
        compared, expected,
        "every NMT record of the reference join is matched"
    );
}

fn block(kind: u32, body: &[u8]) -> Vec<u8> {
    let len = u32::try_from(12 + body.len()).unwrap();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend(len.to_le_bytes());
    out.extend(body);
    out.extend(len.to_le_bytes());
    out
}

fn section_header() -> Vec<u8> {
    let mut body = 0x1a2b_3c4d_u32.to_le_bytes().to_vec();
    body.extend(1u16.to_le_bytes());
    body.extend(0u16.to_le_bytes());
    body.extend((-1i64).to_le_bytes());
    block(0x0a0d_0d0a, &body)
}

fn write(path: &Path, bytes: &[u8]) {
    std::fs::create_dir_all(path.parent().unwrap()).unwrap();
    std::fs::write(path, bytes).unwrap();
}

fn refused(path: &Path) -> bool {
    matches!(
        check_capture(path),
        Err(ConvertError::ForbiddenInput { .. })
    )
}

#[test]
fn captures_with_session_keys_are_refused() {
    let d = tempfile::tempdir().unwrap();
    let root = d.path().join("captures");
    // The session key notes next to the captures are never opened.
    write(&root.join("session-keys-20261206.md"), b"not read");
    assert!(refused(&root.join("session-keys-20261206.md")));
    assert!(refused(&root.join("SESSION-KEYS-1.pcapng")));
    // A capture that embeds TLS session keys (pcapng Decryption Secrets Block) is refused.
    let mut with_keys = section_header();
    let mut dsb = 0x544c_534b_u32.to_le_bytes().to_vec(); // secrets type TLS key log
    dsb.extend(4u32.to_le_bytes());
    dsb.extend(b"KEYS");
    with_keys.extend(block(0x0000_000a, &dsb));
    write(&root.join("with-keys.pcapng"), &with_keys);
    assert!(refused(&root.join("with-keys.pcapng")));
    // Anything in a captures directory that is not a capture file is refused.
    write(&root.join("notes.md"), b"text");
    assert!(refused(&root.join("notes.md")));
    // A text file named like a capture, and a broken block structure, are refused.
    write(&root.join("text.pcapng"), b"this is not a capture at all");
    assert!(refused(&root.join("text.pcapng")));
    let mut truncated = section_header();
    truncated.extend(1u32.to_le_bytes());
    truncated.extend(64u32.to_le_bytes()); // a block length beyond the file
    write(&root.join("truncated.pcapng"), &truncated);
    assert!(refused(&root.join("truncated.pcapng")));
    let mut odd = section_header();
    odd.extend(block(1, &[0u8; 6])[..4].to_vec());
    odd.extend(13u32.to_le_bytes()); // not a multiple of 4
    odd.extend([0u8; 5]);
    write(&root.join("odd.pcapng"), &odd);
    assert!(refused(&root.join("odd.pcapng")));
    // A path that only passes through a session-keys directory is refused as written.
    write(&root.join("plain.pcapng"), &section_header());
    std::fs::create_dir_all(root.join("session-keys-dir")).unwrap();
    let base = root.to_str().unwrap().to_owned();
    assert!(refused(Path::new(&format!(
        "{base}/session-keys-dir/../plain.pcapng"
    ))));
    // A plain capture is accepted, in a captures directory too.
    write(&root.join("plain.pcapng"), &section_header());
    assert!(check_capture(&root.join("plain.pcapng")).is_ok());
}

#[test]
fn udp_fixtures_record_min_samples_and_their_sessions() {
    let meta: toml::Table = std::fs::read_to_string(
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04/fixtures.toml"),
    )
    .unwrap()
    .parse()
    .unwrap();
    let pk = packets();
    let bn = bunches();
    for (name, fx) in [("udp-packets", &pk), ("udp-bunches", &bn)] {
        let t = meta[name].as_table().unwrap();
        assert_eq!(
            usize::try_from(t["records"].as_integer().unwrap()).unwrap(),
            fx.records.len()
        );
        assert_eq!(
            fx.min_samples,
            fx.records.len(),
            "{name}: every record is compared"
        );
    }
    let sessions = meta["udp-packets"]["sessions"].as_integer().unwrap();
    let mut seen: Vec<u64> = pk.records.iter().map(|p| num(p, "session")).collect();
    seen.dedup();
    seen.sort_unstable();
    seen.dedup();
    assert_eq!(i64::try_from(seen.len()).unwrap(), sessions);
    assert_eq!(sessions, 8, "the eight captured zone sessions");
}

/// The `data` folder of the prototype checkout the identity check reads (full data, R-TEST-2:
/// missing fails): `RO_LEGACY_ROOT`, by default `C:/riseonlinepoc` (G-P8-04).
fn prototype_data() -> std::path::PathBuf {
    std::env::var_os("RO_LEGACY_ROOT")
        .filter(|v| !v.is_empty())
        .map_or_else(
            || std::path::PathBuf::from("C:/riseonlinepoc"),
            std::path::PathBuf::from,
        )
        .join("data")
}

/// The reference capture of the prototype's walks.
const REFERENCE: &str = "zone-20261204-141121-multi_00001_20261204141122.pcap";

/// An identity property the walker decoded: the open it belongs to, where its value starts in
/// the walk's payload, and the value. Never printed.
struct Walked {
    channel: u64,
    frame: u64,
    payload: Vec<u8>,
    payload_bits: usize,
    /// (value bit start, original bytes as they sit in the bits: name characters after the
    /// length field, or the 4-byte id).
    values: Vec<(usize, Vec<u8>)>,
    /// (bit start, byte length) of the names among `values`.
    names: Vec<(usize, usize)>,
}

fn is_identity(cmd: &str) -> Option<bool> {
    let name = cmd.rsplit('.').next().unwrap_or(cmd);
    if name == "PlayerName" || name == "PlayerNamePrivate" {
        Some(true)
    } else if name == "PlayerID" || name.starts_with("Title") || name.contains("OwnerClan") {
        Some(false)
    } else {
        None
    }
}

/// Identities the prototype's walker decoded for the reference capture: names and machine ids
/// as text, and every identity property with its position.
fn walked_identities() -> (Vec<Vec<u8>>, Vec<Walked>) {
    let mut texts = Vec::new();
    let mut walked = Vec::new();
    let opens = std::fs::read_to_string(prototype_data().join("pcap-actor-opens-walk.jsonl"))
        .expect("prototype data is required for this full-data test");
    for line in opens.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        if v["pcap"].as_str() != Some(REFERENCE) || v["sna"].is_null() {
            continue;
        }
        let mut values = Vec::new();
        let mut names = Vec::new();
        for f in v["fields"].as_array().into_iter().flatten() {
            let start = usize::try_from(f["valueBitStart"].as_u64().unwrap_or(0)).unwrap();
            match is_identity(f["cmd"].as_str().unwrap_or_default()) {
                Some(true) => {
                    let t = f["value"].as_str().unwrap().as_bytes().to_vec();
                    texts.push(t.clone());
                    names.push((start + 32, t.len()));
                    values.push((start + 32, t));
                }
                Some(false) => {
                    let id = f["value"].as_i64().unwrap();
                    if id != 0 && id != -1 {
                        let id = i32::try_from(id).unwrap();
                        values.push((start, id.to_le_bytes().to_vec()));
                    }
                }
                None => {}
            }
        }
        walked.push(Walked {
            channel: v["chIdx"].as_u64().unwrap(),
            frame: v["frame"].as_u64().unwrap(),
            payload: hex::decode(v["payloadHex"].as_str().unwrap()).unwrap(),
            payload_bits: usize::try_from(v["numPayloadBits"].as_u64().unwrap()).unwrap(),
            values,
            names,
        });
    }
    let rpcs = std::fs::read_to_string(prototype_data().join("pcap-rpc-sequence.jsonl")).unwrap();
    for line in rpcs.lines().filter(|l| !l.trim().is_empty()) {
        let v: Value = serde_json::from_str(line).unwrap();
        for block in v["blocks"].as_array().into_iter().flatten() {
            for field in block["fields"].as_array().into_iter().flatten() {
                for key in ["MacAddrStr", "HardwareIDStr"] {
                    if let Some(t) = field["params"][key].as_str() {
                        texts.push(t.as_bytes().to_vec());
                    }
                }
            }
        }
    }
    (texts, walked)
}

/// The bits of `bytes` from bit `k` on, as bytes.
fn shift(bytes: &[u8], k: u32) -> Vec<u8> {
    (0..bytes.len())
        .map(|i| {
            let hi = bytes.get(i + 1).copied().unwrap_or(0);
            (bytes[i] >> k) | hi.checked_shl(8 - k).unwrap_or(0)
        })
        .collect()
}

fn contains(hay: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty() && hay.windows(needle.len()).any(|w| w == needle)
}

fn bit(bytes: &[u8], pos: usize) -> bool {
    (bytes[pos / 8] >> (pos % 8)) & 1 == 1
}

fn data_bits_of(b: &Value) -> (Vec<u8>, usize) {
    let bytes = hex::decode(text(b, "hex")).unwrap();
    let bits = usize_of(b, "bits");
    let mut r = BitReader::new(&bytes, bits);
    BunchHeader::decode(&mut r).unwrap();
    let mut w = BitWriter::new();
    let mut left = usize_of(b, "data_bits");
    while left > 0 {
        let n = u32::try_from(left.min(32)).unwrap();
        w.write_bits(r.read_bits(n).unwrap(), n);
        left -= left.min(32);
    }
    let n = w.num_bits();
    (w.finish(false), n)
}

/// (session, dir, channel, frame of the first piece) of a logical bunch.
type BunchKey = (u64, String, u64, u64);

/// Merged payloads of the logical bunches of the fixture: a partial bunch's pieces joined, a
/// whole bunch as it is. Keyed by (session, dir, channel, frame of the first piece).
fn merged_payloads(bn: &Fixture) -> Vec<(BunchKey, Vec<u8>, usize)> {
    let mut open: HashMap<(u64, String, u64), (u64, BitWriter)> = HashMap::new();
    let mut out = Vec::new();
    let frame_of = |b: &Value| {
        text(b, "source_ref")
            .rsplit('#')
            .next()
            .unwrap()
            .parse::<u64>()
            .unwrap()
    };
    for b in &bn.records {
        let key = (
            num(b, "session"),
            text(b, "dir").to_owned(),
            num(b, "channel"),
        );
        let (data, n) = data_bits_of(b);
        if !flag(b, "partial") {
            out.push(((key.0, key.1, key.2, frame_of(b)), data, n));
            continue;
        }
        if flag(b, "partial_initial") {
            open.insert(key.clone(), (frame_of(b), BitWriter::new()));
        }
        if let Some((_, w)) = open.get_mut(&key) {
            w.write_raw_bits(&data, n).unwrap();
        }
        if flag(b, "partial_final")
            && let Some((first, w)) = open.remove(&key)
        {
            let n = w.num_bits();
            out.push(((key.0, key.1, key.2, first), w.finish(false), n));
        }
    }
    out
}

/// Positions where `payload` occurs in `data`, ignoring the bits of the identity values.
fn find_masked(data: &[u8], bits: usize, w: &Walked) -> Vec<usize> {
    let masked = |i: usize| w.values.iter().any(|(s, v)| *s <= i && i < s + v.len() * 8);
    let Some(last) = bits.checked_sub(w.payload_bits) else {
        return Vec::new();
    };
    (0..=last)
        .filter(|pos| {
            (0..w.payload_bits).all(|i| masked(i) || bit(data, pos + i) == bit(&w.payload, i))
        })
        .collect()
}

#[test]
#[ignore = "full data: reads the data folder of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn no_identity_decoded_by_the_walk_survives_in_the_udp_fixtures() {
    let (texts, walked) = walked_identities();
    assert!(
        !texts.is_empty() && !walked.is_empty(),
        "the walk decoded no identity"
    );
    let pk = packets();
    let bn = bunches();
    let merged = merged_payloads(&bn);
    // 1. Names and machine ids, as text at any bit offset of every datagram and merged payload.
    let mut buffers: Vec<Vec<u8>> = pk
        .records
        .iter()
        .map(|p| hex::decode(text(p, "hex")).unwrap())
        .collect();
    buffers.extend(merged.iter().map(|m| m.1.clone()));
    let mut leaks = 0usize;
    for buf in &buffers {
        for k in 0..8 {
            let view = shift(buf, k);
            leaks += texts
                .iter()
                .filter(|t| t.len() >= 3 && contains(&view, t))
                .count();
        }
    }
    // Counts only: the values are identities and are never printed.
    assert_eq!(leaks, 0, "{leaks} name occurrences survived");
    // 2. Every identity property of every written open, at the position the walk names; a name
    //    in the fixed name form (Phase 3 Task 26 fix round 3, review S-1).
    let mut opens_checked = 0usize;
    let mut values_checked = 0usize;
    let mut names_checked = 0usize;
    for w in walked.iter().filter(|w| !w.values.is_empty()) {
        let Some((_, data, bits)) = merged
            .iter()
            .find(|m| m.0 == (0, "s2c".to_owned(), w.channel, w.frame))
        else {
            continue; // this open is not among the written bunches
        };
        let found = find_masked(data, *bits, w);
        assert_eq!(
            found.len(),
            1,
            "the walk's payload is not in its open exactly once"
        );
        let bytes_at = |pos: usize, len: usize| -> Vec<u8> {
            (0..len)
                .map(|j| {
                    (0..8).fold(0u8, |acc, b| {
                        acc | (u8::from(bit(data, pos + j * 8 + b)) << b)
                    })
                })
                .collect()
        };
        for (start, original) in &w.values {
            let now = bytes_at(found[0] + start, original.len());
            // assert! rather than assert_ne!: a failure must not print the identity.
            assert!(now != *original, "an identity survived at its position");
            values_checked += 1;
        }
        for (start, len) in &w.names {
            let now = bytes_at(found[0] + start, *len);
            assert!(
                holds_no_identity(&now) || is_name_placeholder(&now),
                "a name is not in the fixed name form"
            );
            names_checked += 1;
        }
        opens_checked += 1;
    }
    assert!(
        opens_checked > 0 && values_checked > 0 && names_checked > 0,
        "no written open has an identity or a name"
    );
    assert_non_vacuous(pk.records.len(), &pk);
}
