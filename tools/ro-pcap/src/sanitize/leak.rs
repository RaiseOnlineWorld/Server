//! Final proof (R-SEC-1): the output holds none of the originals and no token pattern that is
//! not a synthetic value. Reports kinds and counts only.

use super::Sanitizer;

/// Shortest original that is searched for anywhere (shorter ones only as whole words).
const MIN_ANYWHERE: usize = 4;

/// What the scan found: counts only.
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LeakReport {
    /// Originals still present, by the kind they were replaced as.
    pub(crate) originals: Vec<(&'static str, usize)>,
    /// Token patterns still present that are not synthetic, by kind.
    pub(crate) tokens: Vec<(&'static str, usize)>,
}

impl LeakReport {
    pub(crate) fn is_clean(&self) -> bool {
        self.originals.is_empty() && self.tokens.is_empty()
    }
}

fn find_at(hay: &[u8], needle: &[u8], whole_word: bool) -> bool {
    if needle.is_empty() {
        return false;
    }
    hay.windows(needle.len()).enumerate().any(|(i, w)| {
        w == needle
            && (!whole_word
                || (!i
                    .checked_sub(1)
                    .and_then(|p| hay.get(p))
                    .is_some_and(u8::is_ascii_alphanumeric)
                    && !hay
                        .get(i + needle.len())
                        .is_some_and(u8::is_ascii_alphanumeric)))
    })
}

/// Bits of `bytes` shifted down by `k` (0..8) positions, to see byte-unaligned strings.
fn shifted(bytes: &[u8], k: u32) -> Vec<u8> {
    (0..bytes.len())
        .map(|i| {
            let hi = bytes.get(i + 1).copied().unwrap_or(0);
            (bytes[i] >> k) | hi.checked_shl(8 - k).unwrap_or(0)
        })
        .collect()
}

fn tally(list: &mut Vec<(&'static str, usize)>, kind: &'static str) {
    if let Some(entry) = list.iter_mut().find(|(k, _)| *k == kind) {
        entry.1 = entry.1.saturating_add(1);
    } else {
        list.push((kind, 1));
    }
}

/// Scans one buffer. `bit_stream` also looks at the seven unaligned bit offsets.
pub(crate) fn scan(sanitizer: &Sanitizer, buf: &[u8], bit_stream: bool, report: &mut LeakReport) {
    let views: Vec<Vec<u8>> = if bit_stream {
        (0..8).map(|k| shifted(buf, k)).collect()
    } else {
        vec![buf.to_vec()]
    };
    for (original, _, kind) in sanitizer.entries() {
        // Short decimal ids are proven by the layout check, not by searching for their text.
        let text_check = original.len() >= 3 && !(kind.is_numeric_id() && original.len() < 6);
        let whole_word = original.len() < MIN_ANYWHERE;
        let wide: Vec<u8> = original.iter().flat_map(|b| [*b, 0]).collect();
        let binary = kind
            .is_numeric_id()
            .then(|| std::str::from_utf8(original).ok()?.parse::<u32>().ok())
            .flatten()
            .filter(|v| *v >= super::layout::MIN_BINARY_ID)
            .map(u32::to_le_bytes);
        let present = views.iter().any(|v| {
            (text_check
                && (find_at(v, original, whole_word)
                    || (original.iter().all(u8::is_ascii) && find_at(v, &wide, whole_word))))
                || binary.is_some_and(|b| find_at(v, &b, false))
        });
        if present {
            tally(&mut report.originals, kind.as_str());
        }
    }
    for view in &views {
        for kind in sanitizer.detect_tokens(view) {
            tally(&mut report.tokens, kind.as_str());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sanitize::Kind;

    #[test]
    fn finds_an_original_that_survived_and_ignores_a_clean_buffer() {
        let mut s = Sanitizer::new();
        let synthetic = s.replace(b"Zorblaxor", Kind::PlayerName);
        assert_ne!(synthetic, b"Zorblaxor");
        let mut report = LeakReport::default();
        scan(&s, &[1, 2, 3, 4, 5], false, &mut report);
        assert!(report.is_clean());
        let mut leaky = vec![0, 0];
        leaky.extend(b"Zorblaxor");
        scan(&s, &leaky, false, &mut report);
        assert_eq!(report.originals, vec![("player_name", 1)]);
    }

    #[test]
    fn finds_utf16_and_bit_shifted_copies() {
        let mut s = Sanitizer::new();
        s.replace(b"Zorblaxor", Kind::PlayerName);
        let wide: Vec<u8> = b"Zorblaxor".iter().flat_map(|b| [*b, 0]).collect();
        let mut report = LeakReport::default();
        scan(&s, &wide, false, &mut report);
        assert_eq!(report.originals.len(), 1);
        // The same text shifted left by three bits inside a bit stream.
        let mut bits = vec![0u8; 12];
        for (i, b) in b"Zorblaxor".iter().enumerate() {
            for bit in 0..8 {
                let pos = 3 + i * 8 + bit;
                bits[pos / 8] |= ((b >> bit) & 1) << (pos % 8);
            }
        }
        let mut shifted_report = LeakReport::default();
        scan(&s, &bits, false, &mut shifted_report);
        assert!(
            shifted_report.is_clean(),
            "unaligned text is invisible without bit_stream"
        );
        scan(&s, &bits, true, &mut shifted_report);
        assert_eq!(shifted_report.originals.len(), 1);
    }

    #[test]
    fn reports_token_patterns_that_are_not_synthetic() {
        let s = Sanitizer::new();
        let mut report = LeakReport::default();
        scan(&s, b"\x01 someone@example.org \x02", false, &mut report);
        assert_eq!(report.tokens, vec![("email", 1)]);
    }

    #[test]
    fn short_originals_match_only_as_whole_words() {
        let mut s = Sanitizer::new();
        s.replace(b"Abc", Kind::PlayerName);
        let mut report = LeakReport::default();
        scan(&s, b"xxAbcdxx", false, &mut report);
        assert!(report.is_clean());
        scan(&s, b"xx Abc xx", false, &mut report);
        assert_eq!(report.originals.len(), 1);
    }
}
