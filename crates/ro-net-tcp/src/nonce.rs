//! Connection nonce and the nonce frame (catalog `tcp.cipher.nonce_*`, `tcp.cipher.nonce_frame_*`).
//!
//! The server sends the nonce of the connection as the first frame, before the cipher starts
//! (`tcp.cipher.nonce_frame_before_start`). Payload: opcode `tcp.cipher.nonce_opcode`, then a body
//! encrypted with the fixed key and nonce of the nonce frame (`payload-without-opcode`: the opcode
//! stays plain). Body after decryption (`opcode-reserved-u16le-len-nonce`): inner opcode, reserved
//! byte (`reserved_1`, skipped by the client), nonce length (u16le), nonce.
//!
//! The nonce is a session secret (R-SEC-1): `Debug` does not print it.

use bytes::{BufMut, BytesMut};
use rand::RngExt;
use ro_protocol::facts;

use crate::cipher::{CipherKey, NONCE_LEN, SessionCipher};
use crate::{Frame, FrameType, fact_is, fact_u8, fact_u16};

const _: () = assert!(
    fact_is(facts::TCP_CIPHER_NONCE_CHARSET, "upper-alphanumeric"),
    "nonce characters are A-Z and 0-9"
);
const _: () = assert!(
    fact_is(
        facts::TCP_CIPHER_NONCE_FRAME_MIXER_LEN,
        "payload-without-opcode"
    ),
    "the nonce frame encrypts its body only"
);
const _: () = assert!(
    fact_is(
        facts::TCP_CIPHER_NONCE_FRAME_LAYOUT,
        "opcode-reserved-u16le-len-nonce"
    ),
    "body layout of the nonce frame"
);

/// `upper-alphanumeric` (`tcp.cipher.nonce_charset`).
const UPPER_ALPHANUMERIC: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

const NONCE_OPCODE: u8 = fact_u8(facts::TCP_CIPHER_NONCE_OPCODE);
const INNER_OPCODE: u8 = fact_u8(facts::TCP_CIPHER_NONCE_FRAME_INNER_OPCODE);
const RESERVED_1: u8 = fact_u8(facts::TCP_CIPHER_NONCE_FRAME_RESERVED_1);
const NONCE_LEN_FIELD: u16 = fact_u16(facts::TCP_CIPHER_NONCE_LEN);

const OPCODE_LEN: usize = size_of::<u8>();
/// Inner opcode, reserved byte, u16 nonce length.
const BODY_HEADER_LEN: usize = size_of::<u8>() + size_of::<u8>() + size_of::<u16>();
const BODY_LEN: usize = BODY_HEADER_LEN + NONCE_LEN;
/// Payload of the nonce frame: opcode and body.
pub const NONCE_FRAME_PAYLOAD_LEN: usize = OPCODE_LEN + BODY_LEN;

/// Fixed key of the nonce frame (`tcp.cipher.nonce_frame_key`).
const NONCE_FRAME_KEY: CipherKey =
    CipherKey::from_ascii(ascii_array(facts::TCP_CIPHER_NONCE_FRAME_KEY));
/// Fixed nonce of the nonce frame (`tcp.cipher.nonce_frame_nonce`).
const NONCE_FRAME_NONCE: Nonce = Nonce(ascii_array(facts::TCP_CIPHER_NONCE_FRAME_NONCE));

/// The bytes of an ASCII fact as an array; a length other than `N` fails the build.
const fn ascii_array<const N: usize>(text: &str) -> [u8; N] {
    let bytes = text.as_bytes();
    assert!(bytes.len() == N, "fact has the wrong length");
    let mut out = [0u8; N];
    let mut i = 0;
    while i < N {
        out[i] = bytes[i];
        i += 1;
    }
    out
}

/// Nonce of one connection: `NONCE_LEN` ASCII characters chosen by the server.
#[derive(Clone, PartialEq, Eq)]
pub struct Nonce([u8; NONCE_LEN]);

impl Nonce {
    /// A fresh nonce from the injected RNG (R-ARCH-8), in the charset of the official server.
    #[must_use]
    pub fn generate(rng: &mut impl rand::Rng) -> Self {
        let mut nonce = [0u8; NONCE_LEN];
        for slot in &mut nonce {
            let index = rng.random_range(0..UPPER_ALPHANUMERIC.len());
            // `index` is below the length, so the fallback is never taken.
            *slot = UPPER_ALPHANUMERIC.get(index).copied().unwrap_or_default();
        }
        Self(nonce)
    }

    /// A nonce from its bytes (tests, a test client). The server itself only uses [`Nonce::generate`].
    #[must_use]
    pub const fn from_bytes(bytes: [u8; NONCE_LEN]) -> Self {
        Self(bytes)
    }

    /// The nonce bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; NONCE_LEN] {
        &self.0
    }
}

impl std::fmt::Debug for Nonce {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Nonce(..)")
    }
}

/// Why a frame is not a valid nonce frame.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CipherError {
    /// The frame is a plain frame; the nonce frame is a cipher frame.
    #[error("nonce frame with frame type {found:?}")]
    WrongFrameType {
        /// The frame type found.
        found: FrameType,
    },
    /// The payload does not have the length of a nonce frame.
    #[error("nonce frame payload of {len} bytes, expected {expected}")]
    BadPayloadLength {
        /// Payload length found.
        len: usize,
        /// Payload length of a nonce frame.
        expected: usize,
    },
    /// The opcode is not the nonce frame opcode.
    #[error("opcode {found:#04x} is not the nonce frame")]
    WrongOpcode {
        /// The opcode found.
        found: u8,
    },
    /// The decrypted body does not start with the inner opcode.
    #[error("inner opcode {found:#04x} is not the nonce message")]
    WrongInnerOpcode {
        /// The inner opcode found.
        found: u8,
    },
    /// The length field of the nonce is not the nonce length.
    #[error("nonce length {found}, expected {expected}")]
    BadNonceLength {
        /// The length field found.
        found: u16,
        /// The nonce length.
        expected: u16,
    },
}

/// The nonce frame that announces `nonce`: the first frame the server sends.
#[must_use]
pub fn nonce_frame(nonce: &Nonce) -> Frame {
    let mut body = [0u8; BODY_LEN];
    let (header, nonce_bytes) = body.split_at_mut(BODY_HEADER_LEN);
    let [length_lo, length_hi] = NONCE_LEN_FIELD.to_le_bytes();
    header.copy_from_slice(&[INNER_OPCODE, RESERVED_1, length_lo, length_hi]);
    nonce_bytes.copy_from_slice(nonce.as_bytes());
    SessionCipher::new(&NONCE_FRAME_KEY, &NONCE_FRAME_NONCE).apply(&mut body);

    let mut payload = BytesMut::with_capacity(NONCE_FRAME_PAYLOAD_LEN);
    payload.put_u8(NONCE_OPCODE);
    payload.put_slice(&body);
    Frame {
        frame_type: FrameType::Cipher,
        payload: payload.freeze(),
    }
}

/// The nonce announced by a nonce frame. The reserved byte is not checked: the client skips it.
///
/// # Errors
/// [`CipherError`] when type, length, opcode, inner opcode or nonce length differ from a nonce frame.
pub fn read_nonce_frame(frame: &Frame) -> Result<Nonce, CipherError> {
    if frame.frame_type != FrameType::Cipher {
        return Err(CipherError::WrongFrameType {
            found: frame.frame_type,
        });
    }
    let bad_length = || CipherError::BadPayloadLength {
        len: frame.payload.len(),
        expected: NONCE_FRAME_PAYLOAD_LEN,
    };
    let (&opcode, body) = frame.payload.split_first().ok_or_else(bad_length)?;
    if opcode != NONCE_OPCODE {
        return Err(CipherError::WrongOpcode { found: opcode });
    }
    let mut body: [u8; BODY_LEN] = body.try_into().map_err(|_| bad_length())?;
    SessionCipher::new(&NONCE_FRAME_KEY, &NONCE_FRAME_NONCE).apply(&mut body);

    let (header, nonce_bytes) = body.split_at(BODY_HEADER_LEN);
    let &[inner_opcode, _reserved_1, length_lo, length_hi] = header else {
        return Err(bad_length());
    };
    if inner_opcode != INNER_OPCODE {
        return Err(CipherError::WrongInnerOpcode {
            found: inner_opcode,
        });
    }
    let length = u16::from_le_bytes([length_lo, length_hi]);
    if length != NONCE_LEN_FIELD {
        return Err(CipherError::BadNonceLength {
            found: length,
            expected: NONCE_LEN_FIELD,
        });
    }
    let nonce: [u8; NONCE_LEN] = nonce_bytes.try_into().map_err(|_| bad_length())?;
    Ok(Nonce(nonce))
}
