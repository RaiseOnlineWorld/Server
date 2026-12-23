//! Quick tests of the zone TCP cipher and the nonce frame (catalog `tcp.cipher.*`).
//! The byte-exact comparison with the Node oracle is `cipher_vectors.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use bytes::{Bytes, BytesMut};
use proptest::prelude::*;
use rand::SeedableRng;
use rand::rngs::SmallRng;
use ro_net_tcp::{
    CipherError, CipherKey, FrameCodec, FrameType, KEY_LEN, NONCE_FRAME_PAYLOAD_LEN, NONCE_LEN,
    Nonce, SessionCipher, nonce_frame, read_nonce_frame,
};
use ro_protocol::facts;
use tokio_util::codec::{Decoder, Encoder};

fn nonce(seed: u64) -> Nonce {
    Nonce::generate(&mut SmallRng::seed_from_u64(seed))
}

#[test]
fn key_is_the_lowercase_hex_md5_of_the_fact() {
    let key = CipherKey::from_facts();
    assert_eq!(key.as_bytes().len(), 32);
    assert_eq!(KEY_LEN, 32);
    assert!(
        key.as_bytes()
            .iter()
            .all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(b)),
        "lower-case hex text"
    );
    // Independent value: MD5("Getlasterror() = 1042019"), as written in the prototype
    // (riseonlinepoc server/components/zone-tcp-server.js:58-59).
    assert_eq!(key.as_bytes(), b"d05268728c8f898101efbc346c33165c");
}

#[test]
fn generated_nonce_is_upper_alphanumeric_and_seed_deterministic() {
    assert_eq!(NONCE_LEN, 8);
    for seed in 0..200 {
        let n = nonce(seed);
        assert!(
            n.as_bytes()
                .iter()
                .all(|b| b.is_ascii_uppercase() || b.is_ascii_digit()),
            "seed {seed}"
        );
        assert_eq!(n, nonce(seed), "same seed, same nonce");
    }
    assert_ne!(nonce(1), nonce(2));
}

#[test]
fn nonce_generation_uses_the_whole_charset() {
    let mut rng = SmallRng::seed_from_u64(7);
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..500 {
        seen.extend(Nonce::generate(&mut rng).as_bytes().iter().copied());
    }
    assert_eq!(seen.len(), 36, "A-Z and 0-9");
}

#[test]
fn debug_output_does_not_reveal_the_nonce_or_key() {
    let n = nonce(3);
    let text = format!("{n:?} {:?}", CipherKey::from_facts());
    assert!(!text.contains(std::str::from_utf8(n.as_bytes()).unwrap()));
    assert!(!text.contains("d05268"));
}

#[test]
fn apply_twice_is_identity_for_a_known_payload() {
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce(9));
    let plain: Vec<u8> = (0..=600u16).map(|i| i.to_le_bytes()[0]).collect();
    let mut data = plain.clone();
    cipher.apply(&mut data);
    assert_ne!(data, plain, "the cipher changes the bytes");
    cipher.apply(&mut data);
    assert_eq!(data, plain);
}

#[test]
fn cipher_state_is_per_frame() {
    // tcp.cipher.state_scope = frame: the same payload encrypts the same way every time.
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce(11));
    let mut a = *b"\x01hello";
    let mut b = *b"\x01hello";
    cipher.apply(&mut a);
    cipher.apply(&mut [0u8; 50]);
    cipher.apply(&mut b);
    assert_eq!(a, b);
}

#[test]
fn empty_payload_is_left_alone() {
    let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce(1));
    let mut empty: [u8; 0] = [];
    cipher.apply(&mut empty);
}

proptest! {
    #[test]
    fn apply_twice_is_identity(
        payload in proptest::collection::vec(any::<u8>(), 0..2000),
        seed in any::<u64>(),
    ) {
        let cipher = SessionCipher::new(&CipherKey::from_facts(), &nonce(seed));
        let mut data = payload.clone();
        cipher.apply(&mut data);
        cipher.apply(&mut data);
        prop_assert_eq!(data, payload);
    }

    #[test]
    fn nonce_frame_roundtrips_for_any_nonce(seed in any::<u64>()) {
        let n = nonce(seed);
        prop_assert_eq!(read_nonce_frame(&nonce_frame(&n)), Ok(n));
    }
}

/// The decrypted body of a nonce frame, with the fixed key and nonce of the catalog.
fn decrypted_body(payload: &[u8]) -> Vec<u8> {
    let key: [u8; 32] = facts::TCP_CIPHER_NONCE_FRAME_KEY
        .as_bytes()
        .try_into()
        .unwrap();
    let mut body = payload[1..].to_vec();
    // Same formula as the main cipher, built here from the facts (independent of the crate's
    // fixed nonce-frame constants).
    let table: Vec<u8> = (0..256)
        .map(|i| key[i % 32] ^ facts::TCP_CIPHER_NONCE_FRAME_NONCE.as_bytes()[i % 8])
        .collect();
    let len_byte = (body.len() * 0x7d).to_le_bytes()[0];
    let mut seed: u32 = 0x1d9f;
    for (i, b) in body.iter_mut().enumerate() {
        *b ^= table[i % 256] ^ seed.to_le_bytes()[1] ^ len_byte;
        seed = seed.wrapping_mul(0x11a9);
    }
    body
}

#[test]
fn nonce_frame_roundtrips_and_has_reserved_byte_from_facts() {
    let n = nonce(42);
    let frame = nonce_frame(&n);
    assert_eq!(frame.frame_type, FrameType::Cipher);
    assert_eq!(frame.payload.len(), NONCE_FRAME_PAYLOAD_LEN);
    assert_eq!(NONCE_FRAME_PAYLOAD_LEN, 13);
    assert_eq!(i64::from(frame.payload[0]), facts::TCP_CIPHER_NONCE_OPCODE);

    let body = decrypted_body(&frame.payload);
    assert_eq!(
        i64::from(body[0]),
        facts::TCP_CIPHER_NONCE_FRAME_INNER_OPCODE
    );
    assert_eq!(i64::from(body[1]), facts::TCP_CIPHER_NONCE_FRAME_RESERVED_1);
    assert_eq!(&body[2..4], &[8, 0], "u16le nonce length");
    assert_eq!(&body[4..], n.as_bytes());

    // Through the frame codec and back.
    let mut wire = BytesMut::new();
    let mut codec = FrameCodec::new(64);
    codec.encode(frame.clone(), &mut wire).unwrap();
    let decoded = codec.decode(&mut wire).unwrap().unwrap();
    assert_eq!(decoded, frame);
    assert_eq!(read_nonce_frame(&decoded), Ok(n));
}

#[test]
fn nonce_frame_ignores_the_reserved_byte_like_the_client() {
    let n = nonce(5);
    let frame = nonce_frame(&n);
    // Flip the reserved byte in the ciphertext: the XOR cipher maps it to another plaintext value.
    let mut payload = frame.payload.to_vec();
    payload[2] ^= 0x40;
    let changed = ro_net_tcp::Frame {
        frame_type: FrameType::Cipher,
        payload: Bytes::from(payload),
    };
    assert_eq!(read_nonce_frame(&changed), Ok(n));
}

fn with_payload(payload: Vec<u8>) -> ro_net_tcp::Frame {
    ro_net_tcp::Frame {
        frame_type: FrameType::Cipher,
        payload: Bytes::from(payload),
    }
}

#[test]
fn nonce_frame_with_bad_length_is_an_error() {
    let good = nonce_frame(&nonce(8)).payload.to_vec();
    for len in [0usize, 1, 4, 12, 14, 40] {
        let mut payload = good.clone();
        payload.resize(len, 0);
        assert_eq!(
            read_nonce_frame(&with_payload(payload)),
            Err(CipherError::BadPayloadLength { len, expected: 13 }),
            "len {len}"
        );
    }
}

#[test]
fn nonce_frame_with_bad_nonce_length_field_is_an_error() {
    let mut payload = nonce_frame(&nonce(8)).payload.to_vec();
    payload[3] ^= 0x01; // nonce length 8 -> 9 after decryption
    assert_eq!(
        read_nonce_frame(&with_payload(payload)),
        Err(CipherError::BadNonceLength {
            found: 9,
            expected: 8
        })
    );
}

#[test]
fn nonce_frame_with_wrong_opcodes_or_type_is_an_error() {
    let good = nonce_frame(&nonce(8));

    let mut payload = good.payload.to_vec();
    payload[0] = 0x01;
    assert_eq!(
        read_nonce_frame(&with_payload(payload)),
        Err(CipherError::WrongOpcode { found: 0x01 })
    );

    let mut payload = good.payload.to_vec();
    payload[1] ^= 0x79 ^ 0x01; // inner opcode 0x79 -> 0x01 after decryption
    assert_eq!(
        read_nonce_frame(&with_payload(payload)),
        Err(CipherError::WrongInnerOpcode { found: 0x01 })
    );

    let plain = ro_net_tcp::Frame {
        frame_type: FrameType::Plain,
        payload: good.payload.clone(),
    };
    assert_eq!(
        read_nonce_frame(&plain),
        Err(CipherError::WrongFrameType {
            found: FrameType::Plain
        })
    );
}
