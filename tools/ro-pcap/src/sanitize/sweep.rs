//! Second pass: every original learned anywhere is replaced everywhere, so a value met first in
//! one frame is also hidden where an earlier frame mentioned it without a known layout.

use super::Sanitizer;

/// Shortest original that is searched for as text (shorter ones would hit binary data).
const MIN_TEXT_LEN: usize = 4;
/// Shortest decimal id searched for as text.
const MIN_NUMERIC_TEXT_LEN: usize = 6;
/// Numeric ids below this are not searched for as binary integers.
const MIN_BINARY_ID: u32 = super::layout::MIN_BINARY_ID;

/// All patterns of one run, indexed by first byte.
pub(crate) struct Sweeper {
    patterns: Vec<(Vec<u8>, Vec<u8>)>,
    by_first: Vec<Vec<usize>>,
}

fn wide(bytes: &[u8]) -> Option<Vec<u8>> {
    bytes
        .iter()
        .all(u8::is_ascii)
        .then(|| bytes.iter().flat_map(|b| [*b, 0]).collect())
}

impl Sweeper {
    pub(crate) fn new(sanitizer: &Sanitizer) -> Self {
        let mut patterns: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
        for (original, synthetic, kind) in sanitizer.entries() {
            // Short decimal ids would match unrelated digits: they are replaced where layouts
            // name them, and by their 4-byte form from 10000 up, not as text.
            let text_len = if kind.is_numeric_id() {
                MIN_NUMERIC_TEXT_LEN
            } else {
                MIN_TEXT_LEN
            };
            if original.len() >= text_len {
                patterns.push((original.clone(), synthetic.clone()));
                if let (Some(o), Some(s)) = (wide(original), wide(synthetic)) {
                    patterns.push((o, s));
                }
            }
            if kind.is_numeric_id() {
                let parse = |b: &[u8]| std::str::from_utf8(b).ok()?.parse::<u32>().ok();
                if let (Some(o), Some(s)) = (parse(original), parse(synthetic))
                    && o >= MIN_BINARY_ID
                {
                    patterns.push((o.to_le_bytes().to_vec(), s.to_le_bytes().to_vec()));
                }
            }
        }
        // Longest first, so a long original wins over a shorter one that it contains.
        patterns.sort_by(|a, b| b.0.len().cmp(&a.0.len()).then_with(|| a.0.cmp(&b.0)));
        let mut by_first = vec![Vec::new(); 256];
        for (i, (original, _)) in patterns.iter().enumerate() {
            if let Some(first) = original.first()
                && let Some(list) = by_first.get_mut(usize::from(*first))
            {
                list.push(i);
            }
        }
        Self { patterns, by_first }
    }

    /// Replaces every occurrence in `buf`, all at once (a replacement is never searched again).
    pub(crate) fn sweep(&self, sanitizer: &mut Sanitizer, buf: &mut [u8]) -> Vec<(usize, usize)> {
        let mut changed = Vec::new();
        let mut i = 0;
        while i < buf.len() {
            let candidates = buf.get(i).and_then(|b| self.by_first.get(usize::from(*b)));
            let hit = candidates.and_then(|list| {
                list.iter().find_map(|k| {
                    let (original, synthetic) = self.patterns.get(*k)?;
                    (buf.get(i..i + original.len())? == original.as_slice()).then_some(synthetic)
                })
            });
            if let Some(synthetic) = hit {
                if let Some(slot) = buf.get_mut(i..i + synthetic.len()) {
                    slot.copy_from_slice(synthetic);
                }
                sanitizer.count_sweep();
                changed.push((i, i + synthetic.len()));
                i += synthetic.len();
            } else {
                i += 1;
            }
        }
        changed
    }
}
