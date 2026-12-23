//! Synthetic replacements.
//!
//! A replacement is drawn from a generator and depends on nothing but the generator state, the
//! length of the original and the character class of each position (lower case, upper case,
//! digit, hexadecimal letter, non-ASCII width). It is never computed from the original
//! characters: no per-character offset, no "differs at every position" rule. Two inputs that
//! differ only in the content of identity fields (same lengths, classes and equality pattern)
//! therefore produce the same output, and publishing the generator's seed reveals nothing.
//!
//! The generator state advances by the number of characters drawn plus the redraws. A redraw
//! happens only if the whole candidate equals the original, equals an earlier replacement
//! (identities must not merge) or fails a caller check (a numeric id must still fit `u32`);
//! those events depend on earlier synthetic values and on lengths, not on original content
//! beyond what the output shows anyway.

/// Deterministic generator (SplitMix64) with a fixed public seed.
#[derive(Debug)]
pub(super) struct Rng(u64);

/// Attempts before a candidate that is only "not equal to the original" is accepted (tiny
/// character spaces cannot always avoid an earlier replacement).
const MAX_ATTEMPTS: usize = 10_000;

impl Rng {
    pub(super) fn new() -> Self {
        Self(0x5249_5345_5341_4e49)
    }

    fn next(&mut self) -> u64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        z ^ (z >> 31)
    }

    /// `n` whole bytes from the generator.
    pub(super) fn bytes(&mut self, n: usize) -> Vec<u8> {
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            for b in self.next().to_le_bytes() {
                if out.len() < n {
                    out.push(b);
                }
            }
        }
        out
    }

    /// Value in `0..n` (`n > 0`; the modulo bias is irrelevant here).
    fn below(&mut self, n: u32) -> u32 {
        u32::try_from(self.next() % u64::from(n.max(1))).unwrap_or(0)
    }
}

fn hex_letter(v: u32, upper: bool) -> u8 {
    let base = if upper { b'A' } else { b'a' };
    base + u8::try_from(v % 6).unwrap_or(0)
}

/// A fresh character of the same class as `b`; the value of `b` is not read, only its class.
fn draw_ascii(rng: &mut Rng, b: u8, hexlike: bool) -> u8 {
    match b {
        b'0'..=b'9' => b'0' + u8::try_from(rng.below(10)).unwrap_or(0),
        b'a'..=b'f' | b'A'..=b'F' if hexlike => hex_letter(rng.below(6), b.is_ascii_uppercase()),
        b'a'..=b'z' => b'a' + u8::try_from(rng.below(26)).unwrap_or(0),
        b'A'..=b'Z' => b'A' + u8::try_from(rng.below(26)).unwrap_or(0),
        other => other,
    }
}

/// A fresh non-ASCII character with the same UTF-8 width as `c`.
fn draw_wide(rng: &mut Rng, c: char) -> char {
    let (base, span) = match c.len_utf8() {
        2 => (0x00c0, 0x40),
        3 => (0x4e00, 0x5200),
        _ => (0x1f300, 0x300),
    };
    loop {
        let candidate = base + rng.below(span);
        if candidate != 0xd7
            && candidate != 0xf7
            && let Some(ch) = char::from_u32(candidate)
        {
            return ch;
        }
    }
}

pub(super) fn varies(original: &[u8]) -> bool {
    original
        .iter()
        .any(|b| b.is_ascii_alphanumeric() || !b.is_ascii())
}

/// Draws a replacement for `original` that `accept` takes (and that differs from `original`).
/// `hexlike` keeps hexadecimal text hexadecimal. `None` if there is nothing to hide (no letter,
/// digit or non-ASCII character).
pub(super) fn synthesize(
    rng: &mut Rng,
    original: &[u8],
    hexlike: bool,
    accept: impl Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    if !varies(original) {
        return None;
    }
    let mut last = None;
    for _ in 0..MAX_ATTEMPTS {
        let candidate: Vec<u8> = match std::str::from_utf8(original) {
            Ok(text) => {
                let mut s = String::with_capacity(original.len());
                for c in text.chars() {
                    if c.is_ascii()
                        && let Ok(b) = u8::try_from(u32::from(c))
                    {
                        s.push(char::from(draw_ascii(rng, b, hexlike)));
                        continue;
                    }
                    s.push(draw_wide(rng, c));
                }
                s.into_bytes()
            }
            Err(_) => original
                .iter()
                .map(|b| draw_ascii(rng, *b, hexlike))
                .collect(),
        };
        if candidate.len() != original.len() || candidate == original {
            continue;
        }
        if accept(&candidate) {
            return Some(candidate);
        }
        last = Some(candidate);
    }
    last
}

/// Draws a dotted quad whose groups have the same digit counts as `original`'s and are valid
/// octets. `None` if `original` is not a dotted quad.
pub(super) fn synthesize_ipv4(
    rng: &mut Rng,
    original: &[u8],
    accept: impl Fn(&[u8]) -> bool,
) -> Option<Vec<u8>> {
    let text = std::str::from_utf8(original).ok()?;
    let widths: Vec<usize> = text.split('.').map(str::len).collect();
    if widths.len() != 4 || widths.iter().any(|w| !(1..=3).contains(w)) {
        return None;
    }
    let mut last = None;
    for _ in 0..MAX_ATTEMPTS {
        let groups: Vec<String> = widths
            .iter()
            .map(|w| {
                let (lo, hi) = match w {
                    1 => (0, 9),
                    2 => (10, 99),
                    _ => (100, 255),
                };
                (lo + rng.below(hi - lo + 1)).to_string()
            })
            .collect();
        let candidate = groups.join(".").into_bytes();
        if candidate == original {
            continue;
        }
        if accept(&candidate) {
            return Some(candidate);
        }
        last = Some(candidate);
    }
    last
}
