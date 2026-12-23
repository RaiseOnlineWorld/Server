//! Safety net: token patterns that must never survive, wherever they sit in a frame.
//!
//! Finds e-mail addresses, JWTs (`eyJ...`), public IPv4 addresses, long hexadecimal ids (also
//! GUID style) and long base64-like tokens inside printable ASCII runs and inside UTF-16LE runs
//! of ASCII characters. The structured rules in `tcp` and `nmt` run first; this net only catches
//! what they did not know about.

use super::{Kind, Sanitizer};

/// Shortest printable run that is worth tokenizing.
const MIN_RUN: usize = 6;

/// One token pattern hit inside a run.
#[derive(Debug, Clone, Copy)]
pub(super) struct Finding {
    pub(super) start: usize,
    pub(super) end: usize,
    pub(super) kind: Kind,
}

fn printable(b: u8) -> bool {
    (0x20..=0x7e).contains(&b)
}

fn is_token_char(b: u8) -> bool {
    b.is_ascii_alphanumeric() || matches!(b, b'.' | b'_' | b'@' | b'+' | b'-')
}

fn is_public_ipv4(octets: [u32; 4]) -> bool {
    let [a, b, _, _] = octets;
    !(a == 0
        || a == 10
        || a == 127
        || a >= 224
        || (a == 169 && b == 254)
        || (a == 172 && (16..=31).contains(&b))
        || (a == 192 && b == 168))
}

fn find_ipv4(run: &[u8], out: &mut Vec<Finding>) {
    let mut i = 0;
    while i < run.len() {
        let at_digit = run.get(i).is_some_and(u8::is_ascii_digit);
        let boundary = i == 0
            || !run
                .get(i - 1)
                .is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'.');
        if !(at_digit && boundary) {
            i += 1;
            continue;
        }
        let mut j = i;
        while run.get(j).is_some_and(|b| b.is_ascii_digit() || *b == b'.') {
            j += 1;
        }
        let candidate = run.get(i..j).unwrap_or_default();
        let after_ok = !run.get(j).is_some_and(u8::is_ascii_alphanumeric);
        let groups: Vec<&[u8]> = candidate.split(|b| *b == b'.').collect();
        let octets: Option<Vec<u32>> = groups
            .iter()
            .map(|g| {
                if g.is_empty() || g.len() > 3 {
                    return None;
                }
                std::str::from_utf8(g)
                    .ok()?
                    .parse::<u32>()
                    .ok()
                    .filter(|v| *v <= 255)
            })
            .collect();
        if after_ok
            && let Some(o) = octets
            && let Ok(o) = <[u32; 4]>::try_from(o)
            && is_public_ipv4(o)
        {
            out.push(Finding {
                start: i,
                end: j,
                kind: Kind::IpAddress,
            });
        }
        i = j.max(i + 1);
    }
}

fn classify(token: &[u8]) -> Option<Kind> {
    if let Some(at) = token.iter().position(|b| *b == b'@') {
        let domain = token.get(at + 1..).unwrap_or_default();
        let tld = domain.rsplit(|b| *b == b'.').next().unwrap_or_default();
        if at > 0
            && domain.contains(&b'.')
            && tld.len() >= 2
            && tld.iter().all(u8::is_ascii_alphabetic)
        {
            return Some(Kind::Email);
        }
    }
    if token.len() >= 8 && token.starts_with(b"eyJ") {
        return Some(Kind::Jwt);
    }
    let hex_digits = token.iter().filter(|b| b.is_ascii_hexdigit()).count();
    if hex_digits >= 16 && token.iter().all(|b| b.is_ascii_hexdigit() || *b == b'-') {
        return Some(Kind::HexId);
    }
    let base64ish = token
        .iter()
        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'_' | b'-'));
    if token.len() >= 32
        && base64ish
        && token.iter().any(u8::is_ascii_digit)
        && token.iter().any(u8::is_ascii_alphabetic)
    {
        return Some(Kind::LongToken);
    }
    None
}

/// All findings inside one printable ASCII run, ordered and non-overlapping.
pub(super) fn find_in_run(run: &[u8]) -> Vec<Finding> {
    let mut found = Vec::new();
    find_ipv4(run, &mut found);
    let mut i = 0;
    while i < run.len() {
        if !run.get(i).copied().is_some_and(is_token_char) {
            i += 1;
            continue;
        }
        let mut j = i;
        while run.get(j).copied().is_some_and(is_token_char) {
            j += 1;
        }
        let token = run.get(i..j).unwrap_or_default();
        if let Some(kind) = classify(token)
            && !found.iter().any(|f| f.start < j && i < f.end)
        {
            found.push(Finding {
                start: i,
                end: j,
                kind,
            });
        }
        i = j;
    }
    found.sort_by_key(|f| f.start);
    found
}

/// A run located inside a buffer: `step` 1 for ASCII, 2 for UTF-16LE ASCII characters.
struct Run {
    start: usize,
    step: usize,
    chars: Vec<u8>,
}

fn runs(buf: &[u8]) -> Vec<Run> {
    let mut out = Vec::new();
    let mut i = 0;
    while i < buf.len() {
        // UTF-16LE run: printable, 0x00, printable, 0x00, ...
        let mut wide = Vec::new();
        let mut j = i;
        while let (Some(c), Some(0)) = (buf.get(j).copied(), buf.get(j + 1).copied()) {
            if !printable(c) {
                break;
            }
            wide.push(c);
            j += 2;
        }
        if wide.len() >= MIN_RUN {
            out.push(Run {
                start: i,
                step: 2,
                chars: wide,
            });
            i = j;
            continue;
        }
        let mut ascii = Vec::new();
        let mut k = i;
        while let Some(c) = buf.get(k).copied().filter(|c| printable(*c)) {
            ascii.push(c);
            k += 1;
        }
        if ascii.len() >= MIN_RUN {
            out.push(Run {
                start: i,
                step: 1,
                chars: ascii,
            });
            i = k;
            continue;
        }
        i += 1;
    }
    out
}

/// Replaces every finding in `buf` in place and returns the byte ranges it changed. Findings
/// that are already synthetic are left.
pub(super) fn apply(sanitizer: &mut Sanitizer, buf: &mut [u8]) -> Vec<(usize, usize)> {
    let mut changed = Vec::new();
    for run in runs(buf) {
        for f in find_in_run(&run.chars) {
            let Some(original) = run.chars.get(f.start..f.end) else {
                continue;
            };
            if sanitizer.is_synthetic(original) {
                continue;
            }
            let replacement = sanitizer.replace(original, f.kind);
            for (k, byte) in replacement.iter().enumerate() {
                let pos = run.start + (f.start + k) * run.step;
                if let Some(slot) = buf.get_mut(pos) {
                    *slot = *byte;
                }
            }
            changed.push((run.start + f.start * run.step, run.start + f.end * run.step));
        }
    }
    changed
}

/// Kinds of token patterns still present in `buf` that are not synthetic values.
pub(super) fn detect(sanitizer: &Sanitizer, buf: &[u8]) -> Vec<Kind> {
    let mut kinds = Vec::new();
    for run in runs(buf) {
        for f in find_in_run(&run.chars) {
            let Some(token) = run.chars.get(f.start..f.end) else {
                continue;
            };
            if !sanitizer.is_synthetic(token) {
                kinds.push(f.kind);
            }
        }
    }
    kinds
}
