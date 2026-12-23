//! Byte-exact comparison with the Node oracle `tests/golden/2026-12-04/vectors/tcp-cipher.json`
//! (format: `tools/node-vectors/README.md`; R-TEST-3, R-TEST-4). The oracle is the prototype's
//! cipher (`riseonlinepoc/server/components/zone-tcp-server.js`), which decrypts the captured
//! sessions. The fixture cases cover every payload of the sanitized `tcp-frames.jsonl`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::BytesMut;
use ro_net_tcp::{CipherKey, FrameCodec, Nonce, SessionCipher, nonce_frame, read_nonce_frame};
use ro_pcap::{assert_non_vacuous, load_fixture};
use serde::Deserialize;
use tokio_util::codec::{Decoder, Encoder};

const VECTORS_PATH: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../tests/golden/2026-12-04/vectors/tcp-cipher.json"
);

/// Synthetic cases of the oracle file: lengths 0 to 513 and four large ones (README).
const SYNTHETIC_CASES: usize = 518;
/// Nonce frames of the oracle file.
const NONCE_FRAMES: usize = 20;

#[derive(Deserialize)]
struct Case {
    name: String,
    nonce: String,
    plaintext_hex: String,
    ciphertext_hex: String,
}

#[derive(Deserialize)]
struct NonceFrameCase {
    name: String,
    nonce: String,
    frame_hex: String,
}

#[derive(Deserialize)]
struct Vectors {
    main_key: String,
    cases: Vec<Case>,
    nonce_frames: Vec<NonceFrameCase>,
}

fn load() -> Vectors {
    let text = std::fs::read_to_string(VECTORS_PATH).unwrap();
    serde_json::from_str(&text).unwrap()
}

fn nonce_from_text(text: &str) -> Nonce {
    Nonce::from_bytes(text.as_bytes().try_into().unwrap())
}

#[test]
fn key_matches_the_oracle() {
    assert_eq!(
        CipherKey::from_facts().as_bytes().as_slice(),
        load().main_key.as_bytes()
    );
}

#[test]
fn cipher_matches_every_node_vector() {
    let vectors = load();
    let fx = load_fixture("2026-12-04", "tcp-frames");
    let key = CipherKey::from_facts();

    let mut fixture_compared = 0usize;
    let mut synthetic_compared = 0usize;
    let mut failing = Vec::new();
    for case in &vectors.cases {
        let nonce = nonce_from_text(&case.nonce);
        let cipher = SessionCipher::new(&key, &nonce);
        let plain = hex::decode(&case.plaintext_hex).unwrap();
        let expected = hex::decode(&case.ciphertext_hex).unwrap();

        let mut data = plain.clone();
        cipher.apply(&mut data);
        let encrypted_ok = data == expected;
        cipher.apply(&mut data);
        if !encrypted_ok || data != plain {
            failing.push(case.name.as_str());
            continue;
        }
        if let Some(index) = case.name.strip_prefix("fixture/") {
            // The oracle encrypted exactly the fixture's payload.
            let record = &fx.records[index.parse::<usize>().unwrap()];
            assert_eq!(
                record["payload_hex"].as_str().unwrap(),
                case.plaintext_hex,
                "{}",
                case.name
            );
            fixture_compared += 1;
        } else if case.name.starts_with("synthetic/") {
            synthetic_compared += 1;
        } else {
            panic!("unknown case group: {}", case.name);
        }
    }
    let total = vectors.cases.len();
    assert!(
        failing.is_empty(),
        "byte-exact: {}/{total}; first failing: {:?}",
        total - failing.len(),
        &failing[..failing.len().min(5)]
    );
    assert_eq!(fixture_compared, fx.records.len(), "every fixture payload");
    assert_eq!(synthetic_compared, SYNTHETIC_CASES);
    assert_non_vacuous(fixture_compared, &fx);
}

#[test]
fn nonce_frames_match_every_node_vector() {
    let vectors = load();
    assert_eq!(vectors.nonce_frames.len(), NONCE_FRAMES);
    for case in &vectors.nonce_frames {
        let wire = hex::decode(&case.frame_hex).unwrap();
        let nonce = nonce_from_text(&case.nonce);

        let mut built = BytesMut::new();
        FrameCodec::new(64)
            .encode(nonce_frame(&nonce), &mut built)
            .unwrap();
        assert_eq!(
            built.as_ref(),
            wire.as_slice(),
            "{}: built frame",
            case.name
        );

        let mut buf = BytesMut::from(wire.as_slice());
        let frame = FrameCodec::new(64).decode(&mut buf).unwrap().unwrap();
        assert!(buf.is_empty(), "{}", case.name);
        assert_eq!(
            read_nonce_frame(&frame),
            Ok(nonce),
            "{}: read back",
            case.name
        );
    }
}
