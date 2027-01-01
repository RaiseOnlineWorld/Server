//! The TOTP of the account's two-factor authentication (K412 (2), K411 (5)): once it is on, the item lock
//! asks the account's 6-digit code instead of the seal password (official: F 17945, 2025-04-01). Pure
//! functions; the panel stores what [`seal`] gives, the seal desk of the game checks codes with [`verify`].
//!
//! **Codes** follow RFC 6238 with the parameters every authenticator app uses by default: HMAC-SHA1 over the
//! 30-second step since the Unix epoch, dynamic truncation (RFC 4226 section 5.3), 6 digits. A typed code
//! counts for the step before, the present one and the one after ([`DRIFT_STEPS`], guessed): a phone's
//! clock that is a little off, and the seconds between reading the code and the server's check.
//!
//! **The secret at rest.** The column holds the secret sealed under the server's key ([`TotpKey`], from
//! `RO_TOTP_KEY`), so a copy of the database alone gives no codes. The workspace has no AEAD crate and a new
//! dependency needs a reason (R-RUST-10), so the seal is built from HMAC-SHA256 alone, encrypt-then-MAC:
//!
//! - two keys derived from the server's secret: `enc = HMAC(secret, "…encryption")`,
//!   `mac = HMAC(secret, "…authentication")`;
//! - a keystream from HMAC-SHA256 as a PRF in counter mode: block `i` is `HMAC(enc, nonce || i)` (`i` a
//!   big-endian `u32`); the ciphertext is the secret XOR the stream;
//! - blob = version (1) || nonce (16 random bytes) || ciphertext (20 bytes) || tag (32 bytes), where
//!   `tag = HMAC(mac, version || nonce || ciphertext)`.
//!
//! [`open`] checks the tag first, in constant time ([`subtle`]), and only then decrypts: a changed byte, a
//! blob of another key, another length or another version gives `None`. A fresh nonce for every seal keeps
//! two blobs of one secret apart.
//!
//! **R-SEC-1.** No secret, key or code reaches a log line: [`TotpKey`] and [`TotpSecret`] print nothing of
//! themselves, and both are wiped from memory when dropped.

use hmac::{Hmac, KeyInit as _, Mac as _};
use rand::CryptoRng;
use sha1::Sha1;
use sha2::Sha256;
use subtle::ConstantTimeEq as _;
use zeroize::Zeroizing;

/// Bytes of a secret: 160 bits, as RFC 4226 section 4 recommends (and HMAC-SHA1's output length).
pub const SECRET_BYTES: usize = 20;
/// Seconds of one step (RFC 6238 section 4.1, the default every app uses).
pub const STEP_SECONDS: i64 = 30;
/// Digits of a code.
pub const CODE_DIGITS: usize = 6;
/// Steps a typed code may lie before or after the present one (guessed: one step of drift).
pub const DRIFT_STEPS: i64 = 1;

/// The version byte of a sealed blob.
const VERSION: u8 = 1;
/// Bytes of the random nonce of a sealed blob.
pub const NONCE_BYTES: usize = 16;
/// Bytes of the tag of a sealed blob.
const TAG_BYTES: usize = 32;
/// Bytes of a sealed blob.
pub const SEALED_BYTES: usize = 1 + NONCE_BYTES + SECRET_BYTES + TAG_BYTES;
/// 10^6: a code is the truncated value modulo this.
const CODE_MODULUS: u32 = 1_000_000;

/// The labels the two keys are derived under. Changing one makes every stored secret unreadable.
const ENCRYPTION_LABEL: &[u8] = b"rizeonline totp v1 encryption";
const AUTHENTICATION_LABEL: &[u8] = b"rizeonline totp v1 authentication";

/// RFC 4648 base32 alphabet.
const BASE32: &[u8; 32] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ234567";

type HmacSha256 = Hmac<Sha256>;
type HmacSha1 = Hmac<Sha1>;

/// The server's key the secrets are sealed under: the two keys derived from `RO_TOTP_KEY`.
#[derive(Clone)]
pub struct TotpKey {
    encryption: Zeroizing<[u8; 32]>,
    authentication: Zeroizing<[u8; 32]>,
}

impl TotpKey {
    /// The least bytes of the configured secret (as `RO_HARDWARE_KEY`).
    pub const SHORTEST: usize = 32;

    /// The key of the configured `secret`; `None` for one shorter than [`Self::SHORTEST`] bytes.
    pub fn new(secret: &str) -> Option<Self> {
        if secret.len() < Self::SHORTEST {
            return None;
        }
        Some(Self {
            encryption: Zeroizing::new(hmac_sha256(secret.as_bytes(), &[ENCRYPTION_LABEL])?),
            authentication: Zeroizing::new(hmac_sha256(
                secret.as_bytes(),
                &[AUTHENTICATION_LABEL],
            )?),
        })
    }
}

impl std::fmt::Debug for TotpKey {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TotpKey(<redacted>)")
    }
}

/// The readable secret of an account's TOTP. Lives in memory only, from [`open`] or [`TotpSecret::generate`]
/// to the check or the panel's page.
pub struct TotpSecret(Zeroizing<[u8; SECRET_BYTES]>);

impl TotpSecret {
    /// A new random secret.
    pub fn generate(rng: &mut (impl CryptoRng + ?Sized)) -> Self {
        let mut bytes = Zeroizing::new([0_u8; SECRET_BYTES]);
        rng.fill_bytes(bytes.as_mut_slice());
        Self(bytes)
    }

    /// The secret of these bytes (tests and the RFC vectors).
    pub fn from_bytes(bytes: [u8; SECRET_BYTES]) -> Self {
        Self(Zeroizing::new(bytes))
    }

    /// The secret as RFC 4648 base32 without padding, as an authenticator app takes it by hand.
    pub fn base32(&self) -> String {
        base32(self.0.as_slice())
    }

    /// The `otpauth://` URI an authenticator app takes: `issuer` and `account_label` are percent-encoded.
    pub fn otpauth_uri(&self, issuer: &str, account_label: &str) -> String {
        let issuer = percent_encoded(issuer);
        format!(
            "otpauth://totp/{issuer}:{}?secret={}&issuer={issuer}&algorithm=SHA1&digits={CODE_DIGITS}&period={STEP_SECONDS}",
            percent_encoded(account_label),
            self.base32(),
        )
    }
}

impl PartialEq for TotpSecret {
    fn eq(&self, other: &Self) -> bool {
        self.0.as_slice().ct_eq(other.0.as_slice()).into()
    }
}

impl Eq for TotpSecret {}

impl std::fmt::Debug for TotpSecret {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("TotpSecret(<redacted>)")
    }
}

/// HMAC-SHA256 of the concatenated `parts` under `key`; `None` cannot happen (HMAC takes a key of any
/// length) but is not unwrapped.
fn hmac_sha256(key: &[u8], parts: &[&[u8]]) -> Option<[u8; 32]> {
    let mut mac = HmacSha256::new_from_slice(key).ok()?;
    for part in parts {
        mac.update(part);
    }
    Some(mac.finalize().into_bytes().into())
}

/// The secret XOR the keystream of `nonce` (module documentation): encrypts and decrypts alike.
fn xor_stream(
    key: &TotpKey,
    nonce: &[u8; NONCE_BYTES],
    secret: &[u8; SECRET_BYTES],
) -> Option<Zeroizing<[u8; SECRET_BYTES]>> {
    let mut out = Zeroizing::new(*secret);
    for (block, chunk) in (0_u32..).zip(out.chunks_mut(32)) {
        let stream = Zeroizing::new(hmac_sha256(
            key.encryption.as_slice(),
            &[nonce.as_slice(), &block.to_be_bytes()],
        )?);
        for (byte, pad) in chunk.iter_mut().zip(stream.iter()) {
            *byte ^= pad;
        }
    }
    Some(out)
}

/// `secret` sealed under `key` with `nonce`, which must be fresh random bytes for every seal.
pub fn seal(key: &TotpKey, secret: &TotpSecret, nonce: [u8; NONCE_BYTES]) -> Vec<u8> {
    let mut blob = Vec::with_capacity(SEALED_BYTES);
    blob.push(VERSION);
    blob.extend_from_slice(&nonce);
    // Neither HMAC can fail; an empty blob would be refused by `open` and by the panel.
    let Some(ciphertext) = xor_stream(key, &nonce, &secret.0) else {
        return Vec::new();
    };
    blob.extend_from_slice(ciphertext.as_slice());
    let Some(tag) = hmac_sha256(key.authentication.as_slice(), &[blob.as_slice()]) else {
        return Vec::new();
    };
    blob.extend_from_slice(&tag);
    blob
}

/// `secret` sealed under `key` with a nonce drawn from `rng`.
pub fn seal_new(
    key: &TotpKey,
    secret: &TotpSecret,
    rng: &mut (impl CryptoRng + ?Sized),
) -> Vec<u8> {
    let mut nonce = [0_u8; NONCE_BYTES];
    rng.fill_bytes(&mut nonce);
    seal(key, secret, nonce)
}

/// The secret of a blob of [`seal`]; `None` for one of another length, version or key, or with any byte
/// changed.
pub fn open(key: &TotpKey, blob: &[u8]) -> Option<TotpSecret> {
    if blob.len() != SEALED_BYTES {
        return None;
    }
    let (sealed, tag) = blob.split_at_checked(SEALED_BYTES - TAG_BYTES)?;
    let expected = hmac_sha256(key.authentication.as_slice(), &[sealed])?;
    if !bool::from(expected.as_slice().ct_eq(tag)) {
        return None;
    }
    let (version, rest) = sealed.split_first()?;
    if *version != VERSION {
        return None;
    }
    let (nonce, ciphertext) = rest.split_at_checked(NONCE_BYTES)?;
    let nonce: &[u8; NONCE_BYTES] = nonce.try_into().ok()?;
    let ciphertext = Zeroizing::new(<[u8; SECRET_BYTES]>::try_from(ciphertext).ok()?);
    xor_stream(key, nonce, &ciphertext).map(TotpSecret)
}

/// The step of the Unix time `unix_s` (seconds); times before 1970 count backwards.
pub fn step_of(unix_s: i64) -> i64 {
    unix_s.div_euclid(STEP_SECONDS)
}

/// The code of the step `step` (RFC 4226 HOTP with the step as the counter).
fn code_of_step(secret: &TotpSecret, step: i64) -> u32 {
    // The counter is the step's 64 bits, big-endian (RFC 6238 section 4.2).
    let counter = step.to_be_bytes();
    let Ok(mut mac) = HmacSha1::new_from_slice(secret.0.as_slice()) else {
        return CODE_MODULUS;
    };
    mac.update(&counter);
    let hash: [u8; 20] = mac.finalize().into_bytes().into();
    let hash = Zeroizing::new(hash);
    // Dynamic truncation: the low four bits of the last byte pick four bytes, the top bit masked.
    let offset = usize::from(hash.last().map_or(0, |last| last & 0x0f));
    let picked = hash
        .get(offset..offset.saturating_add(4))
        .and_then(|four| <[u8; 4]>::try_from(four).ok())
        .map_or(0, u32::from_be_bytes);
    (picked & 0x7fff_ffff) % CODE_MODULUS
}

/// The 6-digit code of `secret` at the Unix time `unix_s` (seconds).
pub fn code_at(secret: &TotpSecret, unix_s: i64) -> u32 {
    code_of_step(secret, step_of(unix_s))
}

/// The ASCII digits of `code`, zero-padded to six.
fn code_digits(code: u32) -> [u8; CODE_DIGITS] {
    let mut digits = [b'0'; CODE_DIGITS];
    let mut rest = code;
    for digit in digits.iter_mut().rev() {
        // `rest % 10` is below 10.
        *digit = b'0'.saturating_add(u8::try_from(rest % 10).unwrap_or(0));
        rest /= 10;
    }
    digits
}

/// The step `typed` is the code of, among the present one and [`DRIFT_STEPS`] before and after; `None` for
/// anything but exactly six ASCII digits or a code of no such step. Every step is compared, each in constant
/// time, so the time taken tells nothing of the typed digits.
pub fn matched_step(secret: &TotpSecret, typed: &str, unix_s: i64) -> Option<i64> {
    let typed = typed.as_bytes();
    if typed.len() != CODE_DIGITS || !typed.iter().all(u8::is_ascii_digit) {
        return None;
    }
    let now = step_of(unix_s);
    let mut matched = None;
    for step in now.saturating_sub(DRIFT_STEPS)..=now.saturating_add(DRIFT_STEPS) {
        let expected = code_digits(code_of_step(secret, step));
        if bool::from(expected.as_slice().ct_eq(typed)) && matched.is_none() {
            matched = Some(step);
        }
    }
    matched
}

/// Whether `typed` is a code of `secret` at the Unix time `unix_s`, one step of drift allowed.
pub fn verify(secret: &TotpSecret, typed: &str, unix_s: i64) -> bool {
    matched_step(secret, typed, unix_s).is_some()
}

/// RFC 4648 base32 of `bytes`, without padding.
fn base32(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(5).saturating_mul(8));
    let (mut buffer, mut bits) = (0_u32, 0_u32);
    for byte in bytes {
        buffer = (buffer << 8) | u32::from(*byte);
        bits += 8;
        while bits >= 5 {
            bits -= 5;
            text.push(base32_letter(buffer >> bits));
        }
        buffer &= (1 << bits) - 1;
    }
    if bits > 0 {
        text.push(base32_letter(buffer << (5 - bits)));
    }
    text
}

fn base32_letter(value: u32) -> char {
    let index = usize::try_from(value & 0x1f).unwrap_or(0);
    BASE32.get(index).map_or('A', |letter| char::from(*letter))
}

/// `text` with every byte but the unreserved ones of RFC 3986 percent-encoded.
fn percent_encoded(text: &str) -> String {
    use std::fmt::Write as _;
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'.' | b'_' | b'~') {
            out.push(char::from(byte));
        } else {
            // Writing into a String cannot fail.
            let _ = write!(out, "%{byte:02X}");
        }
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

    use rand::SeedableRng as _;
    use rand::rngs::StdRng;

    use super::*;

    /// The secret of the RFC 6238 appendix B vectors for SHA-1: the ASCII text "12345678901234567890".
    fn rfc_secret() -> TotpSecret {
        TotpSecret::from_bytes(*b"12345678901234567890")
    }

    fn key(letter: &str) -> TotpKey {
        TotpKey::new(&letter.repeat(32)).unwrap()
    }

    /// RFC 6238 appendix B, SHA-1: the last six digits of the eight-digit codes.
    #[test]
    fn the_codes_are_those_of_rfc_6238() {
        let secret = rfc_secret();
        let vectors = [
            (59, 287_082),
            (1_111_111_109, 81_804),
            (1_111_111_111, 50_471),
            (1_234_567_890, 5_924),
            (2_000_000_000, 279_037),
        ];
        for (time, code) in vectors {
            assert_eq!(code_at(&secret, time), code, "T = {time}");
        }
        assert_eq!(vectors.len(), 5, "vacuum guard");
        assert_eq!(code_digits(5_924), *b"005924", "leading zeros");
    }

    #[test]
    fn a_code_counts_one_step_before_and_after_and_no_further() {
        let secret = rfc_secret();
        let now = 1_111_111_111;
        assert!(verify(&secret, "050471", now));
        // The code of 1111111109 is of the step before 1111111111's.
        assert_eq!(step_of(1_111_111_109) + 1, step_of(now));
        assert_eq!(matched_step(&secret, "081804", now), Some(step_of(now) - 1));
        let after = code_digits(code_at(&secret, now + STEP_SECONDS));
        assert!(verify(&secret, std::str::from_utf8(&after).unwrap(), now));
        for far in [-2, 2, 3] {
            let code = code_digits(code_at(&secret, now + far * STEP_SECONDS));
            let typed = std::str::from_utf8(&code).unwrap();
            if typed != "050471" && typed != "081804" {
                assert!(!verify(&secret, typed, now), "{far} steps away");
            }
        }
    }

    #[test]
    fn only_exactly_six_ascii_digits_are_a_code() {
        let secret = rfc_secret();
        let now = 1_111_111_111;
        for bad in [
            "50471",
            "0504710",
            " 050471",
            "05047a",
            "",
            "０５０４７１",
            "+50471",
        ] {
            assert!(!verify(&secret, bad, now), "{bad:?}");
        }
        assert!(verify(&secret, "050471", now), "vacuum guard");
    }

    #[test]
    fn the_secret_reads_as_rfc_4648_base32() {
        assert_eq!(rfc_secret().base32(), "GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ");
        // RFC 4648 section 10, without the padding.
        for (bytes, text) in [
            (&b""[..], ""),
            (b"f", "MY"),
            (b"fo", "MZXQ"),
            (b"foo", "MZXW6"),
            (b"foob", "MZXW6YQ"),
            (b"fooba", "MZXW6YTB"),
            (b"foobar", "MZXW6YTBOI"),
        ] {
            assert_eq!(base32(bytes), text);
        }
    }

    #[test]
    fn the_uri_names_issuer_label_and_parameters() {
        let uri = rfc_secret().otpauth_uri("Rise Online", "ali@example.org");
        assert_eq!(
            uri,
            "otpauth://totp/Rise%20Online:ali%40example.org?secret=GEZDGNBVGY3TQOJQGEZDGNBVGY3TQOJQ\
             &issuer=Rise%20Online&algorithm=SHA1&digits=6&period=30"
        );
    }

    #[test]
    fn a_sealed_secret_opens_with_its_key_only() {
        let secret = rfc_secret();
        let blob = seal(&key("a"), &secret, [7; NONCE_BYTES]);
        assert_eq!(blob.len(), SEALED_BYTES);
        assert_eq!(blob[0], VERSION);
        assert!(
            !blob
                .windows(SECRET_BYTES)
                .any(|w| w == b"12345678901234567890"),
            "the secret is not readable in the blob"
        );
        assert_eq!(open(&key("a"), &blob), Some(rfc_secret()));
        assert_eq!(open(&key("b"), &blob), None, "another key");
        for index in 0..blob.len() {
            let mut changed = blob.clone();
            changed[index] ^= 0x01;
            assert_eq!(open(&key("a"), &changed), None, "byte {index} changed");
        }
        assert_eq!(open(&key("a"), &blob[..SEALED_BYTES - 1]), None, "short");
        assert_eq!(open(&key("a"), &[]), None, "empty");
        let mut longer = blob.clone();
        longer.push(0);
        assert_eq!(open(&key("a"), &longer), None, "long");
    }

    #[test]
    fn every_seal_differs_by_its_nonce() {
        let mut rng = StdRng::seed_from_u64(7);
        let secret = TotpSecret::generate(&mut rng);
        let other = TotpSecret::generate(&mut rng);
        assert_ne!(secret, other, "two draws");
        let (first, second) = (
            seal_new(&key("a"), &secret, &mut rng),
            seal_new(&key("a"), &secret, &mut rng),
        );
        assert_ne!(first, second);
        assert_eq!(
            open(&key("a"), &first),
            Some(TotpSecret::from_bytes(*secret.0))
        );
        assert_eq!(
            open(&key("a"), &second),
            Some(TotpSecret::from_bytes(*secret.0))
        );
    }

    #[test]
    fn a_short_key_is_refused_and_nothing_secret_is_shown() {
        assert!(TotpKey::new(&"a".repeat(31)).is_none());
        assert!(TotpKey::new(&"a".repeat(32)).is_some());
        assert_eq!(format!("{:?}", key("a")), "TotpKey(<redacted>)");
        assert_eq!(format!("{:?}", rfc_secret()), "TotpSecret(<redacted>)");
    }

    #[test]
    fn a_percent_encoded_label_keeps_only_unreserved_bytes() {
        assert_eq!(percent_encoded("a-b.c_d~e"), "a-b.c_d~e");
        assert_eq!(percent_encoded("ş:/ ?"), "%C5%9F%3A%2F%20%3F");
    }
}
