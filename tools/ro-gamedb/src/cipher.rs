//! The page cipher of the client's game database (`Content/Database/pakchunk0-game.pak`).
//!
//! Every page of the SQLite file is AES-128-CBC on its own, with a key and an IV of its own
//! (docs/tools/ro-gamedb.md section 2; the scheme of the RE peer's round 41, the public KuGou
//! KGMusicV3 / wxSQLite3 class):
//!
//! - key of page `n` (1-based): `MD5(master key ‖ n as u32 LE ‖ 0x546C4173 as u32 LE)`;
//! - IV of page `n`: four steps of `x = x·0x9EF4 − ⌊x / 0xCE26⌋·0x7FFFFF07` (mod 2³², plus 0x7FFFFF07
//!   when the result is negative as an i32) from `x = n + 1`, then `MD5` of the four values as u32 LE;
//! - page 1 keeps bytes 16..24 (part of the SQLite header) in plain text: its cipher text is bytes
//!   8..16 followed by 24..1024, and after deciphering bytes 16..24 must equal the plain ones, which
//!   proves the key. Bytes 0..16 become the SQLite magic.
//!
//! The master key comes from the environment only (`RO_GAMEDB_KEY`, R-SEC-1): it is never written,
//! printed or logged, and [`Key`] shows nothing of it.

use aes::Aes128;
use aes::cipher::{BlockDecrypt, BlockEncrypt, KeyInit};
use md5::{Digest, Md5};
use zeroize::Zeroize;

use crate::Error;

/// Page size of the client's game database (`PRAGMA page_size`, both builds read so far).
pub const PAGE_SIZE: usize = 1024;

/// The SQLite file magic, which page 1 holds in place of its first 16 cipher bytes.
pub const SQLITE_MAGIC: &[u8; 16] = b"SQLite format 3\0";

const BLOCK: usize = 16;
/// The second word of every page key ("sAlT" read as u32 LE).
const KEY_SALT: u32 = 0x546C_4173;
const IV_MULTIPLIER: u32 = 0x9EF4;
const IV_DIVISOR: u32 = 0xCE26;
const IV_MODULUS: u32 = 0x7FFF_FF07;
const IV_STEPS: usize = 4;
/// Page 1: plain header bytes `PLAIN_START..PLAIN_END`; the first 16 bytes are replaced by the magic.
const PLAIN_START: usize = 16;
const PLAIN_END: usize = 24;
const PAGE1_CIPHER_FROM: usize = 8;

/// The 16-byte master key. Its value never leaves the program: `Debug` hides it and it is wiped when dropped.
#[derive(Clone)]
pub struct Key([u8; BLOCK]);

impl Drop for Key {
    fn drop(&mut self) {
        self.0.zeroize();
    }
}

impl Key {
    /// The key from 32 hexadecimal digits. The error never shows the text.
    pub fn from_hex(text: &str) -> Result<Self, Error> {
        let mut bytes = [0u8; BLOCK];
        let decoded = hex::decode_to_slice(text.trim(), &mut bytes);
        let key = Self(bytes);
        bytes.zeroize();
        decoded.map_err(|_| Error::KeyFormat)?;
        Ok(key)
    }

    /// A key from its bytes (the tests use a made-up one).
    pub fn from_bytes(bytes: [u8; BLOCK]) -> Self {
        Self(bytes)
    }
}

impl std::fmt::Debug for Key {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Key(hidden)")
    }
}

/// The key of page `page` (1-based).
fn page_key(key: &Key, page: u32) -> [u8; BLOCK] {
    let mut md5 = Md5::new();
    md5.update(key.0);
    md5.update(page.to_le_bytes());
    md5.update(KEY_SALT.to_le_bytes());
    md5.finalize().into()
}

/// One step of the IV generator; modulo 2³², exactly as the client computes it.
fn iv_step(x: u32) -> u32 {
    let value = x
        .wrapping_mul(IV_MULTIPLIER)
        .wrapping_sub((x / IV_DIVISOR).wrapping_mul(IV_MODULUS));
    if value & 0x8000_0000 != 0 {
        value.wrapping_add(IV_MODULUS)
    } else {
        value
    }
}

/// The IV of page `page` (1-based).
fn page_iv(page: u32) -> [u8; BLOCK] {
    let mut x = page.wrapping_add(1);
    let mut md5 = Md5::new();
    for _ in 0..IV_STEPS {
        x = iv_step(x);
        md5.update(x.to_le_bytes());
    }
    md5.finalize().into()
}

/// CBC over whole blocks; `data` is a multiple of the block size (pages and page 1's tail are).
fn cbc_decrypt(data: &mut [u8], key: &[u8; BLOCK], iv: &[u8; BLOCK]) {
    let cipher = Aes128::new(key.into());
    let mut previous = *iv;
    let (blocks, _) = data.as_chunks_mut::<BLOCK>();
    for block in blocks {
        let current = *block;
        cipher.decrypt_block(block.into());
        for (out, c) in block.iter_mut().zip(previous.iter()) {
            *out ^= c;
        }
        previous = current;
    }
}

fn cbc_encrypt(data: &mut [u8], key: &[u8; BLOCK], iv: &[u8; BLOCK]) {
    let cipher = Aes128::new(key.into());
    let mut previous = *iv;
    let (blocks, _) = data.as_chunks_mut::<BLOCK>();
    for block in blocks {
        for (b, c) in block.iter_mut().zip(previous.iter()) {
            *b ^= c;
        }
        cipher.encrypt_block(block.into());
        previous = *block;
    }
}

fn pages(len: usize) -> Result<u32, Error> {
    if len == 0 || !len.is_multiple_of(PAGE_SIZE) {
        return Err(Error::FileSize(len));
    }
    u32::try_from(len / PAGE_SIZE).map_err(|_| Error::FileSize(len))
}

/// Deciphers a whole database file. A wrong key is refused on page 1 ([`Error::WrongKey`]).
pub fn decrypt(data: &[u8], key: &Key) -> Result<Vec<u8>, Error> {
    pages(data.len())?;
    let mut out = data.to_vec();
    let (whole, _) = out.as_chunks_mut::<PAGE_SIZE>();
    for (index, page) in whole.iter_mut().enumerate() {
        let number = u32::try_from(index + 1).map_err(|_| Error::FileSize(data.len()))?;
        let (key_n, iv_n) = (page_key(key, number), page_iv(number));
        if number == 1 {
            let mut plain = [0u8; PLAIN_END - PLAIN_START];
            plain.copy_from_slice(&page[PLAIN_START..PLAIN_END]);
            page.copy_within(PAGE1_CIPHER_FROM..PLAIN_START, PLAIN_START);
            cbc_decrypt(&mut page[PLAIN_START..], &key_n, &iv_n);
            if page[PLAIN_START..PLAIN_END] != plain {
                return Err(Error::WrongKey);
            }
            page[..PLAIN_START].copy_from_slice(SQLITE_MAGIC);
        } else {
            cbc_decrypt(page.as_mut_slice(), &key_n, &iv_n);
        }
    }
    Ok(out)
}

/// Enciphers a database file the way the client's file is enciphered: the inverse of [`decrypt`]. The
/// tests make their synthetic `pak` with it; bytes 0..8 of page 1 are not read back and stay 0.
pub fn encrypt(plain: &[u8], key: &Key) -> Result<Vec<u8>, Error> {
    pages(plain.len())?;
    let mut out = Vec::with_capacity(plain.len());
    let (whole, _) = plain.as_chunks::<PAGE_SIZE>();
    for (index, page) in whole.iter().enumerate() {
        let number = u32::try_from(index + 1).map_err(|_| Error::FileSize(plain.len()))?;
        let (key_n, iv_n) = (page_key(key, number), page_iv(number));
        if number == 1 {
            let mut cipher = page[PLAIN_START..].to_vec();
            cbc_encrypt(&mut cipher, &key_n, &iv_n);
            let mut stored = vec![0u8; PAGE_SIZE];
            stored[PAGE1_CIPHER_FROM..PLAIN_START]
                .copy_from_slice(&cipher[..PLAIN_END - PLAIN_START]);
            stored[PLAIN_START..PLAIN_END].copy_from_slice(&page[PLAIN_START..PLAIN_END]);
            stored[PLAIN_END..].copy_from_slice(&cipher[PLAIN_END - PLAIN_START..]);
            out.extend_from_slice(&stored);
        } else {
            let mut stored = page.to_vec();
            cbc_encrypt(&mut stored, &key_n, &iv_n);
            out.extend_from_slice(&stored);
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Values of `tests/fixtures/reference_cipher.py` (the reference written from the RE peer's formulas)
    /// for the made-up test key.
    #[test]
    fn page_key_and_iv_are_those_of_the_reference() {
        let key = Key::from_bytes(*b"ro-gamedb tests!");
        assert_eq!(hex::encode(page_iv(2)), "b2547aac5270eef583e1d267a725d988");
        assert_eq!(
            hex::encode(page_key(&key, 2)),
            "726f390eb86d01ed204862470f0714fb"
        );
    }

    #[test]
    fn the_key_never_shows() {
        let key = Key::from_bytes(*b"ro-gamedb tests!");
        assert_eq!(format!("{key:?}"), "Key(hidden)");
        assert!(matches!(Key::from_hex("00"), Err(Error::KeyFormat)));
        assert!(matches!(
            Key::from_hex(&"g".repeat(32)),
            Err(Error::KeyFormat)
        ));
        assert!(Key::from_hex(&"0a".repeat(16)).is_ok());
    }

    #[test]
    fn a_file_that_is_not_whole_pages_is_refused() {
        let key = Key::from_bytes([1; BLOCK]);
        assert!(matches!(
            decrypt(&[0; 1000], &key),
            Err(Error::FileSize(1000))
        ));
        assert!(matches!(decrypt(&[], &key), Err(Error::FileSize(0))));
    }
}
