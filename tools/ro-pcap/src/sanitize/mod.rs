//! In-memory sanitizer for frames and NMT bodies (R-SEC-1).
//!
//! Originals live only in this struct, in memory, and are never written, logged or put in an
//! error. A replacement has the original's byte length, and one original always maps to one
//! synthetic value so packets still refer to each other consistently. Most kinds also keep the
//! character class of every position (`synth`). A character or clan name does not
//! ([`Kind::is_name`]): its placeholder has one fixed form that only the byte length and a counter
//! decide ([`name_placeholder`]), because a name's shape alone (the case of each letter, its digits
//! and separators) can single out the real name in a public list (Phase 3 Task 26 fix round 3,
//! review S-1; K125).
//!
//! Knowledge first: `tcp` and `nmt` replace the fields the layouts name (login key-value blob,
//! session GUID, cipher nonce, player and clan names, session key, NMT Login and Challenge
//! strings). `net` is only a safety net for token patterns, and `leak` proves afterwards that
//! none of the originals survived.

mod kv;
mod layout;
pub(crate) mod leak;
mod net;
pub(crate) mod nmt;
mod sweep;
mod synth;
pub(crate) mod tcp;

use std::collections::{BTreeMap, BTreeSet};

pub(crate) use sweep::Sweeper;

/// What kind of value was replaced (only kinds and counts are ever reported).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) enum Kind {
    SessionGuid,
    CipherNonce,
    SessionKey,
    PlayerName,
    ClanName,
    BinaryId,
    LoginKvNumericId,
    LoginKvAccountName,
    LoginKvSessionKey,
    LoginKvTeleportHash,
    LoginKvToken,
    LoginKvDeviceId,
    LoginKvOther,
    NmtClientResponse,
    NmtChallenge,
    Email,
    Jwt,
    IpAddress,
    HexId,
    LongToken,
    /// The 20-byte cookie of a stateless connect handshake (an HMAC made with a server secret).
    HandshakeCookie,
    HttpAccountName,
    HttpPassword,
    HttpSecret,
    HttpTicket,
    HttpToken,
    HttpSessionKey,
    HttpHardwareId,
    HttpNumericId,
    /// `BeaconTeleportUser.TeleportGuid`: the teleport token of a zone change (UDP RPC).
    TeleportGuid,
    /// A player's session index on a zone server (`BeaconTeleportUser.PlayerSesIdx`).
    SessionIndex,
    /// A character id in a Socket.IO payload or a UDP RPC parameter.
    CharacterId,
    /// A clan id in a Socket.IO payload.
    ClanId,
    /// The text of a chat line.
    ChatText,
    /// The source port of a client address.
    Port,
}

impl Kind {
    /// Kinds whose placeholder has the fixed name form ([`name_placeholder`]): a character name
    /// or a clan name.
    pub(crate) fn is_name(self) -> bool {
        matches!(self, Self::PlayerName | Self::ClanName)
    }

    /// Kinds whose value is a decimal id that also appears as a little-endian u32.
    pub(crate) fn is_numeric_id(self) -> bool {
        matches!(
            self,
            Self::LoginKvNumericId
                | Self::BinaryId
                | Self::HttpNumericId
                | Self::SessionIndex
                | Self::CharacterId
                | Self::ClanId
        )
    }

    /// Stable name used as the key in `fixtures.toml`.
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::SessionGuid => "session_guid",
            Self::CipherNonce => "cipher_nonce",
            Self::SessionKey => "session_key",
            Self::PlayerName => "player_name",
            Self::ClanName => "clan_name",
            Self::BinaryId => "binary_numeric_id",
            Self::LoginKvNumericId => "login_kv_numeric_id",
            Self::LoginKvAccountName => "login_kv_account_name",
            Self::LoginKvSessionKey => "login_kv_session_key",
            Self::LoginKvTeleportHash => "login_kv_teleport_hash",
            Self::LoginKvToken => "login_kv_token",
            Self::LoginKvDeviceId => "login_kv_device_id",
            Self::LoginKvOther => "login_kv_other",
            Self::NmtClientResponse => "nmt_client_response",
            Self::NmtChallenge => "nmt_challenge",
            Self::Email => "email",
            Self::Jwt => "jwt",
            Self::IpAddress => "ip_address",
            Self::HexId => "hex_id",
            Self::LongToken => "long_token",
            Self::HandshakeCookie => "handshake_cookie",
            Self::HttpAccountName => "http_account_name",
            Self::HttpPassword => "http_password",
            Self::HttpSecret => "http_secret",
            Self::HttpTicket => "http_ticket",
            Self::HttpToken => "http_token",
            Self::HttpSessionKey => "http_session_key",
            Self::HttpHardwareId => "http_hardware_id",
            Self::HttpNumericId => "http_numeric_id",
            Self::TeleportGuid => "teleport_guid",
            Self::SessionIndex => "session_index",
            Self::CharacterId => "character_id",
            Self::ClanId => "clan_id",
            Self::ChatText => "chat_text",
            Self::Port => "port",
        }
    }
}

/// A frame or NMT body does not have the layout the sanitizer needs. Carries a fixed reason
/// only, never data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct LayoutError(pub(crate) &'static str);

fn fits_u32(digits: &[u8]) -> bool {
    std::str::from_utf8(digits).is_ok_and(|t| t.parse::<u32>().is_ok())
}

/// Numbers [`Sanitizer::replace_fixed`] tries before it gives up.
const MAX_FIXED_ATTEMPTS: usize = 1_000;

/// The first character of a name placeholder.
const NAME_STEM: u8 = b'n';
/// The filler between the stem and the counter of a name placeholder.
const NAME_FILL: u8 = b'x';

/// The fixed-form placeholder of a name of `len` bytes, numbered `n` (from 1): `n`, then `x` up
/// to the length, then `n` in decimal (`nxxxx12` for the twelfth name of seven bytes). When the
/// stem and the number do not fit, the number alone in decimal fills the length (`12` for two
/// bytes). Nothing but the length and the number decides it: no byte of the original is read, so
/// neither its letters, their case, its digits, its separators nor its non-ASCII bytes survive.
/// `None` when the number has more digits than the length.
pub(crate) fn name_placeholder(len: usize, n: usize) -> Option<Vec<u8>> {
    let digits = n.to_string().into_bytes();
    if n == 0 || digits.len() > len {
        return None;
    }
    let Some(fill) = len.checked_sub(digits.len() + 1) else {
        return Some(digits);
    };
    let mut out = Vec::with_capacity(len);
    out.push(NAME_STEM);
    out.extend(std::iter::repeat_n(NAME_FILL, fill));
    out.extend(digits);
    Some(out)
}

/// True if `text` has the fixed form of a name placeholder ([`name_placeholder`]): `n`, any
/// number of `x`, a decimal number without a leading zero; or that number alone; or `x` (or `n`)
/// repeated, the last resort when every number of the length is taken.
pub fn is_name_placeholder(text: &[u8]) -> bool {
    let number = |digits: &[u8]| {
        digits.first().is_some_and(|d| (b'1'..=b'9').contains(d))
            && digits.iter().all(u8::is_ascii_digit)
    };
    let repeated = |b: u8| !text.is_empty() && text.iter().all(|t| *t == b);
    if repeated(NAME_FILL) || repeated(NAME_STEM) {
        return true;
    }
    match text.split_first() {
        Some((&NAME_STEM, rest)) => {
            let fill = rest.iter().take_while(|b| **b == NAME_FILL).count();
            rest.get(fill..).is_some_and(number)
        }
        _ => number(text),
    }
}

/// True if `text` holds nothing to hide (no letter, digit or non-ASCII byte): the sanitizer keeps
/// such a text as it is, also in a name field (an underscore placeholder, an empty text).
pub fn holds_no_identity(text: &[u8]) -> bool {
    !synth::varies(text)
}

/// Replacement table plus counters.
#[derive(Debug)]
pub(crate) struct Sanitizer {
    rng: synth::Rng,
    map: BTreeMap<Vec<u8>, (Vec<u8>, Kind)>,
    /// Originals replaced by [`Sanitizer::replace_opaque`]: (original, replacement, kind).
    opaque: Vec<(Vec<u8>, Vec<u8>, Kind)>,
    synthetic: BTreeSet<Vec<u8>>,
    counts: BTreeMap<&'static str, usize>,
}

impl Sanitizer {
    pub(crate) fn new() -> Self {
        Self {
            rng: synth::Rng::new(),
            map: BTreeMap::new(),
            opaque: Vec::new(),
            synthetic: BTreeSet::new(),
            counts: BTreeMap::new(),
        }
    }

    /// The synthetic value for `original`. A value without letters, digits or non-ASCII bytes is
    /// not an identity and is returned unchanged. A name ([`Kind::is_name`]) gets the fixed name
    /// form ([`Sanitizer::replace_name`]); any other kind a value drawn from the generator with
    /// the original's character classes.
    pub(crate) fn replace(&mut self, original: &[u8], kind: Kind) -> Vec<u8> {
        if let Some((replacement, _)) = self.map.get(original) {
            let replacement = replacement.clone();
            self.bump(kind);
            return replacement;
        }
        if kind.is_name() {
            return self.replace_name(original, kind);
        }
        let Self {
            rng,
            synthetic,
            map,
            ..
        } = self;
        // A numeric id that fits u32 must keep fitting, so its binary form can be replaced too.
        let numeric = kind.is_numeric_id();
        let must_fit = numeric && fits_u32(original);
        let accept = |candidate: &[u8]| {
            !synthetic.contains(candidate)
                && !map.contains_key(candidate)
                && (!numeric || candidate.first() != Some(&b'0'))
                && (!must_fit || fits_u32(candidate))
        };
        let made = if kind == Kind::IpAddress {
            synth::synthesize_ipv4(rng, original, accept)
        } else {
            let hexlike = original.iter().filter(|b| b.is_ascii_hexdigit()).count() >= 8
                && original.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-');
            synth::synthesize(rng, original, hexlike, accept)
        };
        let Some(replacement) = made else {
            return original.to_vec();
        };
        self.map
            .insert(original.to_vec(), (replacement.clone(), kind));
        self.synthetic.insert(replacement.clone());
        self.bump(kind);
        replacement
    }

    /// The fixed-form placeholder of a name ([`name_placeholder`]) of the original's byte length,
    /// numbered among the distinct names of `kind`. The generator is not drawn, so a name changes
    /// no other replacement. A text without letters, digits or non-ASCII bytes is kept. When every
    /// number of the length is taken (more than nine names of one byte, more than 99 of two), the
    /// placeholder is `x` repeated, shared by those names: such a name is no identity anyone can
    /// look up, and it is still never written as it was.
    fn replace_name(&mut self, original: &[u8], kind: Kind) -> Vec<u8> {
        if !synth::varies(original) {
            return original.to_vec();
        }
        let len = original.len();
        if let Some(made) = self.replace_fixed(original, kind, |n| name_placeholder(len, n)) {
            return made;
        }
        let fill = vec![NAME_FILL; len];
        let made = if fill == original {
            vec![NAME_STEM; len]
        } else {
            fill
        };
        self.map.insert(original.to_vec(), (made.clone(), kind));
        self.synthetic.insert(made.clone());
        self.bump(kind);
        made
    }

    /// Replaces a secret with a value that has no relation to it: `make` gets only the 1-based
    /// number of the replacement among the opaque replacements of `kind`, never the original, so
    /// neither its length, its characters nor its equality with another value survive. The
    /// original is kept for the leak scan. An empty original stays empty.
    pub(crate) fn replace_opaque(
        &mut self,
        original: &[u8],
        kind: Kind,
        make: impl Fn(usize) -> Vec<u8>,
    ) -> Vec<u8> {
        if original.is_empty() {
            return Vec::new();
        }
        let earlier = self.opaque.iter().filter(|(_, _, k)| *k == kind).count();
        let replacement = make(earlier.saturating_add(1));
        self.opaque
            .push((original.to_vec(), replacement.clone(), kind));
        self.synthetic.insert(replacement.clone());
        self.bump(kind);
        replacement
    }

    /// A fixed-form placeholder for `original` that the caller makes: `make` gets the 1-based number
    /// of the placeholder among the distinct originals of `kind` (a number that is taken, or a
    /// placeholder equal to the original or to another value, is skipped). One original always
    /// gets the same placeholder; the leak scan looks for the original. `None` when `make` finds no
    /// usable placeholder.
    pub(crate) fn replace_fixed(
        &mut self,
        original: &[u8],
        kind: Kind,
        make: impl Fn(usize) -> Option<Vec<u8>>,
    ) -> Option<Vec<u8>> {
        if let Some((replacement, _)) = self.map.get(original) {
            let replacement = replacement.clone();
            self.bump(kind);
            return Some(replacement);
        }
        let taken = self.map.values().filter(|(_, k)| *k == kind).count();
        let made = (1..=MAX_FIXED_ATTEMPTS)
            .filter_map(|i| make(taken.saturating_add(i)))
            .find(|candidate| {
                candidate.as_slice() != original
                    && !self.synthetic.contains(candidate)
                    && !self.map.contains_key(candidate)
            })?;
        self.map.insert(original.to_vec(), (made.clone(), kind));
        self.synthetic.insert(made.clone());
        self.bump(kind);
        Some(made)
    }

    /// A binary replacement for `original`: the first `keep` bytes stay, the others are drawn
    /// from the generator as whole bytes. One original always gets the same replacement, and
    /// two originals never share one.
    pub(crate) fn replace_binary(&mut self, original: &[u8], keep: usize, kind: Kind) -> Vec<u8> {
        if let Some((replacement, _)) = self.map.get(original) {
            let replacement = replacement.clone();
            self.bump(kind);
            return replacement;
        }
        let keep = keep.min(original.len());
        let made = loop {
            let mut candidate = original.get(..keep).unwrap_or_default().to_vec();
            candidate.extend(self.rng.bytes(original.len() - keep));
            if candidate != original
                && !self.synthetic.contains(&candidate)
                && !self.map.contains_key(&candidate)
            {
                break candidate;
            }
            if keep == original.len() {
                return original.to_vec();
            }
        };
        self.map.insert(original.to_vec(), (made.clone(), kind));
        self.synthetic.insert(made.clone());
        self.bump(kind);
        made
    }

    fn bump(&mut self, kind: Kind) {
        let slot = self.counts.entry(kind.as_str()).or_insert(0);
        *slot = slot.saturating_add(1);
    }

    /// True if `bytes` is a value this sanitizer produced.
    pub(crate) fn is_synthetic(&self, bytes: &[u8]) -> bool {
        self.synthetic.contains(bytes)
    }

    /// Replaces the token patterns of the safety net in `buf` (ASCII and UTF-16LE runs) and
    /// returns the byte ranges it changed.
    pub(crate) fn net(&mut self, buf: &mut [u8]) -> Vec<(usize, usize)> {
        net::apply(self, buf)
    }

    /// Token pattern kinds still present in `buf` that are not synthetic.
    pub(crate) fn detect_tokens(&self, buf: &[u8]) -> Vec<Kind> {
        net::detect(self, buf)
    }

    pub(crate) fn counts(&self) -> &BTreeMap<&'static str, usize> {
        &self.counts
    }

    /// Counts a replacement made by the sweep (a repeat of an already known original).
    pub(crate) fn count_sweep(&mut self) {
        let slot = self.counts.entry("repeat_sweep").or_insert(0);
        *slot = slot.saturating_add(1);
    }

    pub(crate) fn entries(&self) -> impl Iterator<Item = (&Vec<u8>, &Vec<u8>, Kind)> {
        let opaque = self.opaque.iter().map(|(o, s, k)| (o, s, *k));
        self.map.iter().map(|(o, (s, k))| (o, s, *k)).chain(opaque)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_original_equal_to_an_earlier_synthetic_is_still_replaced() {
        let mut s = Sanitizer::new();
        let synthetic = s.replace(b"Mirvaldo", Kind::PlayerName);
        let again = s.replace(&synthetic, Kind::PlayerName);
        assert_ne!(
            again, synthetic,
            "a real value that looks synthetic was kept"
        );
        assert_eq!(again.len(), synthetic.len());
    }

    #[test]
    fn equal_originals_share_a_replacement_and_different_ones_do_not() {
        let mut s = Sanitizer::new();
        let a = s.replace(b"Mirvaldo", Kind::PlayerName);
        assert_eq!(a, s.replace(b"Mirvaldo", Kind::ClanName));
        assert_ne!(a, s.replace(b"Mirvaldp", Kind::PlayerName));
    }

    #[test]
    fn fixed_placeholders_are_numbered_per_kind_and_stable_per_original() {
        let mut s = Sanitizer::new();
        let make = |n: usize| Some(format!("id-{n}").into_bytes());
        assert_eq!(
            s.replace_fixed(b"secret-a", Kind::TeleportGuid, make),
            Some(b"id-1".to_vec())
        );
        assert_eq!(
            s.replace_fixed(b"secret-b", Kind::TeleportGuid, make),
            Some(b"id-2".to_vec())
        );
        // The same original keeps its placeholder.
        assert_eq!(
            s.replace_fixed(b"secret-a", Kind::TeleportGuid, make),
            Some(b"id-1".to_vec())
        );
        // A placeholder equal to the original or already taken is skipped.
        assert_eq!(
            s.replace_fixed(b"id-3", Kind::TeleportGuid, make),
            Some(b"id-4".to_vec())
        );
        assert_eq!(
            s.replace_fixed(b"x", Kind::SessionIndex, |_| Some(b"id-1".to_vec())),
            None
        );
        assert!(s.is_synthetic(b"id-2"));
        assert_eq!(s.counts()["teleport_guid"], 4);
        // The leak scan knows the originals.
        assert!(
            s.entries()
                .any(|(o, r, _)| o == b"secret-b" && r == b"id-2")
        );
    }

    #[test]
    fn a_name_placeholder_depends_only_on_the_length_and_its_number() {
        // Two player names of one length and different shapes: one form, numbered in order.
        let mut s = Sanitizer::new();
        assert_eq!(s.replace(b"Mir_Valdo7", Kind::PlayerName), b"nxxxxxxxx1");
        assert_eq!(s.replace(b"zorblaxorr", Kind::PlayerName), b"nxxxxxxxx2");
        assert_eq!(
            Sanitizer::new().replace(b"zorblaxorr", Kind::PlayerName),
            b"nxxxxxxxx1"
        );
        // A clan name has the same form.
        assert_eq!(s.replace(b"Clan9", Kind::ClanName), b"nxxx1");
        // A UTF-8 name and a CP1254 name keep their byte length only: no byte of 0x80 and up.
        let utf8 = "Ay\u{15f}e".as_bytes();
        assert_eq!(s.replace(utf8, Kind::PlayerName), b"nxxx3");
        let cp1254 = [b'A', 0xfe, b'k', b'i'];
        assert_eq!(s.replace(&cp1254, Kind::PlayerName), b"nxx4");
        // One original keeps its placeholder, and the leak scan knows it.
        assert_eq!(s.replace(b"Mir_Valdo7", Kind::PlayerName), b"nxxxxxxxx1");
        assert!(s.entries().any(|(o, _, _)| o == b"Mir_Valdo7"));
    }

    #[test]
    fn a_name_draws_nothing_from_the_generator() {
        let mut with_names = Sanitizer::new();
        with_names.replace(b"Mirvaldo", Kind::PlayerName);
        with_names.replace(b"Clanname", Kind::ClanName);
        assert_eq!(
            with_names.replace(b"accountname42", Kind::LoginKvAccountName),
            Sanitizer::new().replace(b"accountname42", Kind::LoginKvAccountName)
        );
    }

    #[test]
    fn short_names_get_a_number_and_the_last_resort_is_shared() {
        let mut s = Sanitizer::new();
        assert_eq!(s.replace(b"A", Kind::PlayerName), b"1");
        assert_eq!(s.replace(b"Bo", Kind::PlayerName), b"n2");
        // Nothing to hide: kept.
        assert_eq!(s.replace(b"_", Kind::PlayerName), b"_");
        // The one-byte numbers run out at 9; the names after share `x`.
        let made: Vec<Vec<u8>> = (b'C'..=b'L')
            .map(|c| s.replace(&[c], Kind::PlayerName))
            .collect();
        let numbers: Vec<Vec<u8>> = (b'3'..=b'9').map(|d| vec![d]).collect();
        assert_eq!(made[..7], numbers[..]);
        assert!(made[7..].iter().all(|m| m == b"x"));
        assert!(made.iter().all(|m| is_name_placeholder(m)));
        // An original that is the last resort itself gets the other repeated byte.
        let mut full = Sanitizer::new();
        for c in b'A'..=b'I' {
            full.replace(&[c], Kind::PlayerName);
        }
        assert_eq!(full.replace(b"x", Kind::PlayerName), b"n");
    }

    #[test]
    fn the_fixed_name_form_is_told_from_a_shaped_name() {
        for good in ["nxxxxxx12", "nx3", "n1", "12", "7", "xxxx", "n"] {
            assert!(is_name_placeholder(good.as_bytes()), "{good}");
        }
        for shaped in [
            "HzmjWxgtvceu67",
            "Taydwk22",
            "nxxxx01",
            "nxx",
            "nXx1",
            "pxxx1",
            "",
        ] {
            assert!(!is_name_placeholder(shaped.as_bytes()), "{shaped}");
        }
        assert!(holds_no_identity(b"__") && holds_no_identity(b""));
        assert!(!holds_no_identity(b"_a"));
    }

    #[test]
    fn opaque_replacements_are_numbered_per_kind() {
        let mut s = Sanitizer::new();
        let number = |n: usize| format!("{n}").into_bytes();
        // Interleaved kinds: each counts its own replacements (G-Q-34).
        assert_eq!(s.replace_opaque(b"pw-a", Kind::HttpPassword, number), b"1");
        assert_eq!(s.replace_opaque(b"key-a", Kind::HttpSecret, number), b"1");
        assert_eq!(s.replace_opaque(b"pw-b", Kind::HttpPassword, number), b"2");
        assert_eq!(s.replace_opaque(b"key-b", Kind::HttpSecret, number), b"2");
        assert_eq!(s.replace_opaque(b"pw-a", Kind::HttpPassword, number), b"3");
        // An empty original stays empty and is not counted.
        assert_eq!(s.replace_opaque(b"", Kind::HttpSecret, number), b"");
        assert_eq!(s.replace_opaque(b"key-c", Kind::HttpSecret, number), b"3");
        assert_eq!(s.counts.get("http_password"), Some(&3));
        assert_eq!(s.counts.get("http_secret"), Some(&3));
    }

    #[test]
    fn numeric_ids_keep_their_digit_count_and_fit_u32() {
        let mut s = Sanitizer::new();
        for original in ["4000000000", "123456", "98765432"] {
            let r = s.replace(original.as_bytes(), Kind::BinaryId);
            let text = String::from_utf8(r).unwrap();
            assert_eq!(text.len(), original.len());
            assert!(text.parse::<u32>().is_ok() && !text.starts_with('0'));
        }
    }
}
