//! XOR key-table cipher of the zone TCP stream (catalog `tcp.cipher.*`, formula above
//! `tcp.cipher.key_md5_input`):
//!
//! `out[i] = in[i] ^ table[i % table_len] ^ (seed_i >> 8 & 0xff) ^ (len * length_multiplier & 0xff)`
//! with `table[i] = key[i % key_len] ^ nonce[i % nonce_len]`, `seed_0 = mixer_seed`,
//! `seed_(i+1) = seed_i * mixer_multiplier` (wrapping u32).
//!
//! Encryption and decryption are the same operation. Seed and index start again for every frame
//! (`tcp.cipher.state_scope = frame`), so a [`SessionCipher`] is immutable and frames can be
//! processed in any order. Both directions share one cipher (`tcp.cipher.shared_by_directions`).

use md5::{Digest, Md5};
use ro_protocol::facts;

use crate::{fact_is, fact_u32, fact_usize};

const _: () = assert!(
    fact_is(facts::TCP_CIPHER_KEY_FORM, "md5-lowercase-hex-ascii"),
    "the key is the lower-case hex text of an MD5 digest"
);
const _: () = assert!(
    fact_is(facts::TCP_CIPHER_STATE_SCOPE, "frame"),
    "the mixer state is local to one frame"
);
const _: () = assert!(
    fact_is(facts::TCP_CIPHER_MIXER_LEN, "payload"),
    "normal frames run the whole payload (opcode included) through the mixer"
);
const _: () = assert!(
    facts::TCP_CIPHER_SHARED_BY_DIRECTIONS,
    "one cipher serves both directions"
);

/// Key length in bytes (`tcp.cipher.key_len`).
pub const KEY_LEN: usize = fact_usize(facts::TCP_CIPHER_KEY_LEN);
/// Nonce length in bytes (`tcp.cipher.nonce_len`).
pub const NONCE_LEN: usize = fact_usize(facts::TCP_CIPHER_NONCE_LEN);
/// Entries of the key table (`tcp.cipher.table_len`).
pub const TABLE_LEN: usize = fact_usize(facts::TCP_CIPHER_TABLE_LEN);

const MIXER_SEED: u32 = fact_u32(facts::TCP_CIPHER_MIXER_SEED);
const MIXER_MULTIPLIER: u32 = fact_u32(facts::TCP_CIPHER_MIXER_MULTIPLIER);
const LENGTH_MULTIPLIER: usize = fact_usize(facts::TCP_CIPHER_LENGTH_MULTIPLIER);

/// Size of an MD5 digest; its hex text is two characters per byte.
const MD5_DIGEST_LEN: usize = 16;
const _: () = assert!(
    KEY_LEN == 2 * MD5_DIGEST_LEN,
    "the key is the whole hex text of the digest"
);

/// Cipher key: ASCII bytes. The session key is the same for every connection (a client constant,
/// K47); the nonce frame uses its own fixed key (`tcp.cipher.nonce_frame_key`).
#[derive(Clone, PartialEq, Eq)]
pub struct CipherKey([u8; KEY_LEN]);

impl CipherKey {
    /// The session key: the lower-case hex text of the MD5 of `tcp.cipher.key_md5_input`.
    #[must_use]
    pub fn from_facts() -> Self {
        let digest: [u8; MD5_DIGEST_LEN] = Md5::digest(facts::TCP_CIPHER_KEY_MD5_INPUT).into();
        let mut key = [0u8; KEY_LEN];
        let (pairs, _) = key.as_chunks_mut::<2>();
        for (pair, byte) in pairs.iter_mut().zip(digest) {
            *pair = lower_hex(byte);
        }
        Self(key)
    }

    /// A key from its ASCII bytes (the fixed key of the nonce frame).
    #[must_use]
    pub(crate) const fn from_ascii(bytes: [u8; KEY_LEN]) -> Self {
        Self(bytes)
    }

    /// The key bytes.
    #[must_use]
    pub const fn as_bytes(&self) -> &[u8; KEY_LEN] {
        &self.0
    }
}

impl std::fmt::Debug for CipherKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("CipherKey(..)")
    }
}

/// The two lower-case hex digits of a byte.
fn lower_hex(byte: u8) -> [u8; 2] {
    let digit = |nibble: u8| match nibble {
        0..=9 => b'0' + nibble,
        _ => b'a' + (nibble - 10),
    };
    [digit(byte >> 4), digit(byte & 0x0f)]
}

/// Key table of one connection: built once from key and nonce, then applied to every frame.
#[derive(Clone, PartialEq, Eq)]
pub struct SessionCipher {
    table: [u8; TABLE_LEN],
}

impl SessionCipher {
    /// The table of `key` and `nonce`.
    #[must_use]
    pub fn new(key: &CipherKey, nonce: &crate::Nonce) -> Self {
        let mut table = [0u8; TABLE_LEN];
        let pairs = key
            .as_bytes()
            .iter()
            .cycle()
            .zip(nonce.as_bytes().iter().cycle());
        for (entry, (k, n)) in table.iter_mut().zip(pairs) {
            *entry = k ^ n;
        }
        Self { table }
    }

    /// Encrypts or decrypts `payload` in place (the operation is its own inverse). The length that
    /// enters the formula is the length of `payload`.
    pub fn apply(&self, payload: &mut [u8]) {
        // Only the low byte of len * length_multiplier is used, so wrapping does not change it.
        let [length_byte, ..] = payload.len().wrapping_mul(LENGTH_MULTIPLIER).to_le_bytes();
        let mut seed = MIXER_SEED;
        for (byte, entry) in payload.iter_mut().zip(self.table.iter().cycle()) {
            let [_, seed_byte, ..] = seed.to_le_bytes();
            *byte ^= entry ^ seed_byte ^ length_byte;
            seed = seed.wrapping_mul(MIXER_MULTIPLIER);
        }
    }
}

impl std::fmt::Debug for SessionCipher {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("SessionCipher(..)")
    }
}
