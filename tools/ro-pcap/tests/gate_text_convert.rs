//! `ro-pcap convert-gate-text` (Phase 2 gate level text, review I-1): the level-range gate refusals
//! of a zone capture become the `tcp-gate-text` fixture, so a regeneration reproduces it.
//!
//! The capture here is built in the test: a zone TCP stream whose server sends the nonce frame,
//! then one s2c 0x27/0x15 gate level refusal (encrypted with the session cipher, its first TCP
//! segment sent twice as a retransmission) and one other 0x27/0x15 line. The full-data test
//! converts official session 2 again and compares with the committed fixture.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use bytes::BytesMut;
use ro_net_tcp::{CipherKey, Frame, FrameCodec, FrameType, Nonce, SessionCipher, nonce_frame};
use ro_pcap::{GateTextConvertOptions, MIN_SAMPLES_GATE_TEXT, convert_gate_text};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType};
use ro_protocol::tcp::WriteLogFromServer;
use tokio_util::codec::Encoder;

const SERVER: [u8; 4] = [203, 0, 113, 7];
const CLIENT: [u8; 4] = [198, 51, 100, 9];
const SERVER_PORT: u16 = 22_000;
const CLIENT_PORT: u16 = 53_613;
/// pcapng block types and the raw-IPv4 link type.
const SHB: u32 = 0x0a0d_0d0a;
const IDB: u32 = 1;
const EPB: u32 = 6;
const LINK_RAW: u16 = 101;

fn block(kind: u32, body: &[u8]) -> Vec<u8> {
    let mut body = body.to_vec();
    while !body.len().is_multiple_of(4) {
        body.push(0);
    }
    let len = u32::try_from(12 + body.len()).unwrap();
    let mut out = kind.to_le_bytes().to_vec();
    out.extend(len.to_le_bytes());
    out.extend(&body);
    out.extend(len.to_le_bytes());
    out
}

fn header() -> Vec<u8> {
    let mut shb = 0x1a2b_3c4d_u32.to_le_bytes().to_vec();
    shb.extend([1, 0, 0, 0]);
    shb.extend((-1i64).to_le_bytes());
    let mut file = block(SHB, &shb);
    let mut idb = LINK_RAW.to_le_bytes().to_vec();
    idb.extend([0, 0, 0, 0, 0, 0]);
    file.extend(block(IDB, &idb));
    file
}

/// An Enhanced Packet Block with an IPv4/TCP packet from `src` to `dst`.
fn tcp_packet(src: ([u8; 4], u16), dst: ([u8; 4], u16), seq: u32, payload: &[u8]) -> Vec<u8> {
    let total = u16::try_from(40 + payload.len()).unwrap();
    let mut ip = vec![0x45, 0];
    ip.extend(total.to_be_bytes());
    ip.extend([0, 0, 0, 0, 64, 6, 0, 0]);
    ip.extend(src.0);
    ip.extend(dst.0);
    ip.extend(src.1.to_be_bytes());
    ip.extend(dst.1.to_be_bytes());
    ip.extend(seq.to_be_bytes());
    ip.extend(0u32.to_be_bytes());
    ip.extend([0x50, 0x18, 0xff, 0xff, 0, 0, 0, 0]);
    ip.extend(payload);
    let mut body = 0u32.to_le_bytes().to_vec();
    body.extend(0u32.to_le_bytes());
    body.extend(1u32.to_le_bytes());
    let n = u32::try_from(ip.len()).unwrap();
    body.extend(n.to_le_bytes());
    body.extend(n.to_le_bytes());
    body.extend(&ip);
    block(EPB, &body)
}

fn wire(frame: Frame) -> Vec<u8> {
    let mut out = BytesMut::new();
    FrameCodec::new(u16::MAX).encode(frame, &mut out).unwrap();
    out.to_vec()
}

fn line(text: &str, group: ELogWindowTypeGroup) -> Vec<u8> {
    let msg = TcpMessage::WriteLogFromServer(WriteLogFromServer {
        message_type: EPlayerStateMessageType::ErrorMsg,
        log_text: text.into(),
        system_message_type: u8::from(ENativeSystemMessageType::Error),
        reset_pvp: false,
        log_window_type_group: u8::from(group),
    });
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    bytes
}

fn encrypted(cipher: &SessionCipher, plain: &[u8]) -> Frame {
    let mut payload = plain.to_vec();
    cipher.apply(&mut payload);
    Frame {
        frame_type: FrameType::Cipher,
        payload: payload.into(),
    }
}

#[test]
fn the_level_refusals_of_a_zone_stream_become_the_fixture() {
    let nonce = Nonce::from_bytes(*b"TESTNONC");
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce);
    let refusal = line(
        "You are not allowed to enter this gate at your current level Min=59 / Max=85",
        ELogWindowTypeGroup::Status,
    );
    let other = line("Not a gate line", ELogWindowTypeGroup::Item);
    let mut stream = wire(nonce_frame(&nonce));
    let gate_at = stream.len();
    stream.extend(wire(encrypted(&cipher, &refusal)));
    let other_at = stream.len();
    stream.extend(wire(encrypted(&cipher, &other)));

    let (server, client) = ((SERVER, SERVER_PORT), (CLIENT, CLIENT_PORT));
    let isn = 1_000_u32;
    let seq = |at: usize| isn.wrapping_add(u32::try_from(at).unwrap());
    let mut file = header();
    // frame 1: a client segment; frames 2-5: the server stream in three segments, the second sent
    // twice (frame 4 is the retransmission of frame 3).
    file.extend(tcp_packet(client, server, 7, b"c2s bytes"));
    file.extend(tcp_packet(server, client, seq(0), &stream[..gate_at]));
    file.extend(tcp_packet(
        server,
        client,
        seq(gate_at),
        &stream[gate_at..other_at],
    ));
    file.extend(tcp_packet(
        server,
        client,
        seq(gate_at),
        &stream[gate_at..other_at],
    ));
    file.extend(tcp_packet(
        server,
        client,
        seq(other_at),
        &stream[other_at..],
    ));

    let dir = tempfile::tempdir().unwrap();
    let capture = dir.path().join("zone-test.pcapng");
    std::fs::write(&capture, &file).unwrap();
    let out = dir.path().join("2026-12-04");
    std::fs::create_dir_all(&out).unwrap();
    std::fs::write(
        out.join("fixtures.toml"),
        "build = \"2026-12-04\"\n\n[nmt]\nmin_samples = 1\n",
    )
    .unwrap();
    let summary = convert_gate_text(&GateTextConvertOptions {
        capture,
        build: "2026-12-04".to_owned(),
        out: out.clone(),
        min_samples: MIN_SAMPLES_GATE_TEXT,
    })
    .unwrap();
    assert_eq!(summary.written, 1, "only the gate line, once");

    let jsonl = std::fs::read_to_string(out.join("tcp-gate-text.jsonl")).unwrap();
    let rows: Vec<serde_json::Value> = jsonl
        .lines()
        .map(|l| serde_json::from_str(l).unwrap())
        .collect();
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0]["dir"], "s2c");
    assert_eq!(rows[0]["payload_hex"], hex::encode(&refusal));
    assert_eq!(rows[0]["min_level"], 59);
    assert_eq!(rows[0]["max_level"], 85);
    assert_eq!(rows[0]["source_ref"], "zone-test.pcapng#3");

    let toml_text = std::fs::read_to_string(out.join("fixtures.toml")).unwrap();
    assert!(toml_text.ends_with('\n') && !toml_text.contains('\r'));
    assert!(toml_text.contains("# Generated by `ro-pcap convert-gate-text`; do not edit by hand."));
    let table: toml::Table = toml_text.parse().unwrap();
    assert_eq!(
        table["nmt"]["min_samples"].as_integer(),
        Some(1),
        "other tables kept"
    );
    let own = &table["tcp-gate-text"];
    assert_eq!(own["records"].as_integer(), Some(1));
    assert_eq!(own["min_samples"].as_integer(), Some(1));
    assert_eq!(own["source"].as_str(), Some("zone-test.pcapng"));
    assert!(own["sanitization"]["method"].as_str().is_some());

    // A second run replaces its own tables and keeps the rest byte for byte.
    convert_gate_text(&GateTextConvertOptions {
        capture: dir.path().join("zone-test.pcapng"),
        build: "2026-12-04".to_owned(),
        out: out.clone(),
        min_samples: MIN_SAMPLES_GATE_TEXT,
    })
    .unwrap();
    assert_eq!(
        std::fs::read_to_string(out.join("fixtures.toml")).unwrap(),
        toml_text
    );

    // Fewer lines than min_samples: refused, nothing written.
    let refused = convert_gate_text(&GateTextConvertOptions {
        capture: dir.path().join("zone-test.pcapng"),
        build: "2026-12-04".to_owned(),
        out,
        min_samples: 2,
    });
    assert!(refused.is_err());
}

#[test]
#[ignore = "full data: reads captures/session2-game.pcapng of RO_LEGACY_ROOT (default C:/riseonlinepoc)"]
fn official_session_two_reproduces_the_committed_fixture() {
    let root = std::env::var("RO_LEGACY_ROOT").unwrap_or_else(|_| "C:/riseonlinepoc".to_owned());
    let capture = std::path::Path::new(&root).join("captures/session2-game.pcapng");
    let committed =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/golden/2026-12-04");
    let dir = tempfile::tempdir().unwrap();
    std::fs::copy(
        committed.join("fixtures.toml"),
        dir.path().join("fixtures.toml"),
    )
    .unwrap();
    convert_gate_text(&GateTextConvertOptions {
        capture,
        build: "2026-12-04".to_owned(),
        out: dir.path().to_path_buf(),
        min_samples: MIN_SAMPLES_GATE_TEXT,
    })
    .unwrap();
    for file in ["tcp-gate-text.jsonl", "fixtures.toml"] {
        assert_eq!(
            std::fs::read_to_string(dir.path().join(file)).unwrap(),
            std::fs::read_to_string(committed.join(file)).unwrap(),
            "{file}"
        );
    }
}
