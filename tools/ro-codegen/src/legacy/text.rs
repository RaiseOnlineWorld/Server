//! Texts taken from the legacy sources: removing captured values (R-SEC-1, user decision D4) and the
//! guard that refuses secret-shaped text.
//!
//! The matrix `evidence` texts mix client-code references (handler addresses, offsets, SDK lines)
//! with observations from the captures (frame numbers, player names, ids, coordinates). Only the
//! first kind may enter the catalog: [`sanitize_evidence`] keeps the clauses that describe code and
//! shapes. [`guard_hits`] is the last line of defence for every imported text.

/// Words that mark a clause as an observation from a capture. Such a clause is dropped whole.
const CAPTURE_WORDS: [&str; 11] = [
    "frame",
    "pcap",
    "captur",
    "dorion",
    "lunaskar",
    "deathvalley",
    "proxy",
    "observ",
    "sample",
    "seen",
    "session",
];

/// How the matrix starts a summary of captured values: `self 3; remote 3 for …`. The code
/// descriptions write `self:` or `Remote branch`, which stay.
const SUMMARY_STARTS: [&str; 2] = ["self ", "remote "];

/// Decimal numbers with at least this many digits are replaced: ids, timestamps and coordinates
/// have more, offsets and small constants are written in hex or have fewer.
const MASKED_DIGITS: usize = 3;

/// In a value source, decimal numbers of at least this many digits are example values of the
/// captured character (item ids, durabilities, skill ids). Shorter ones are constants of the
/// description (`128 = standing`, `family-180`).
const VALUE_SOURCE_MASKED_DIGITS: usize = 4;

/// The evidence text without captured values, or `None` when nothing but observations is left.
///
/// Clauses (ending in `.` or `;` before white space) that mention a capture, summarise captured
/// values or match the secret guard are dropped. In the others, quoted literals become `"<text>"` and decimal numbers of
/// [`MASKED_DIGITS`] or more digits become `<n>`, except a line number after `line`.
pub fn sanitize_evidence(text: &str) -> Option<String> {
    let text = drop_heap_addresses(text);
    let kept: Vec<String> = clauses(&text)
        .into_iter()
        .filter(|c| {
            let lower = c.to_ascii_lowercase();
            let summary = SUMMARY_STARTS.iter().any(|s| c.starts_with(s));
            !summary && !CAPTURE_WORDS.iter().any(|w| lower.contains(w)) && guard_hits(c).is_empty()
        })
        .map(|c| mask_numbers(&mask_quotes(c), MASKED_DIGITS))
        .collect();
    let joined = kept.join(" ");
    let joined = joined.trim();
    (!joined.is_empty()).then(|| joined.to_owned())
}

/// Words that mark a parenthesised remark in a meaning or value source as an observation from a
/// capture (`(pcap 1964)`, `(0 in capture)`). Unlike [`CAPTURE_WORDS`] they leave map names alone:
/// `7000 = Dorion 1` is game data.
const REMARK_WORDS: [&str; 4] = ["pcap", "captur", "observ", "sample"];

/// Words that mark a whole clause of a meaning as an observation. Narrower than [`REMARK_WORDS`],
/// because a meaning may say "when the state was captured".
const CLAUSE_WORDS: [&str; 4] = ["pcap", "observ", "sample", "in the capture"];

/// `frame` directly followed by a number: a frame of a capture, not a wire frame. Also `c2s` or
/// `s2c` directly followed by a number (`reply to c2s 1612`), which cites a frame the same way.
fn cites_frame(lower: &str) -> bool {
    ["frame", "c2s", "s2c"].iter().any(|word| {
        lower.match_indices(word).any(|(i, _)| {
            let rest = lower.get(i + word.len()..).unwrap_or_default();
            let after_word = rest.trim_start_matches([' ', 's', '#']);
            // `c2s 0x03` is an opcode, not a frame; only a space separates word and number.
            (*word == "frame" || rest.starts_with(' '))
                && after_word.starts_with(|c: char| c.is_ascii_digit())
                && !after_word.starts_with("0x")
        })
    })
}

fn is_observation(text: &str, words: &[&str]) -> bool {
    let lower = text.to_ascii_lowercase();
    words.iter().any(|w| lower.contains(w)) || cites_frame(&lower)
}

/// A parenthesised remark that lists examples (`(e.g. …)`): the examples are values of the captured
/// character.
fn is_example(remark: &str) -> bool {
    remark
        .trim_start_matches('(')
        .trim_start()
        .to_ascii_lowercase()
        .starts_with("e.g.")
}

/// A meaning or value source without the remarks about captured values: parenthesised remarks that
/// cite a capture or list examples, and clauses that cite a capture are removed (`character row pos
/// X (pcap …)` → `character row pos X`); heap addresses of the dumped process are removed. When
/// nothing would be left, the text without the parenthesised remarks is kept.
///
/// Numbers are not masked here: a meaning carries game data and constants (enum lists, zone ids,
/// clamps). For value sources use [`scrub_value_source`].
pub fn scrub_observations(text: &str) -> String {
    let text = drop_heap_addresses(text);
    let mut without_remarks = String::with_capacity(text.len());
    let mut depth = 0usize;
    let mut group = String::new();
    for c in text.chars() {
        match c {
            '(' => {
                depth += 1;
                group.push(c);
            }
            ')' if depth > 0 => {
                depth -= 1;
                group.push(c);
                if depth == 0 {
                    if !is_observation(&group, &REMARK_WORDS) && !is_example(&group) {
                        without_remarks.push_str(&group);
                    }
                    group.clear();
                }
            }
            c if depth > 0 => group.push(c),
            c => without_remarks.push(c),
        }
    }
    without_remarks.push_str(&group);
    // Within a clause, a part after ` — ` that cites a capture (`… — pcap frame 1620, data/x.json`)
    // is dropped on its own.
    let kept: Vec<String> = clauses(&without_remarks)
        .into_iter()
        .filter_map(|c| {
            let parts: Vec<&str> = c
                .split(" — ")
                .filter(|p| !is_observation(p, &CLAUSE_WORDS))
                .collect();
            (!parts.is_empty()).then(|| parts.join(" — "))
        })
        .collect();
    let joined = if kept.is_empty() {
        without_remarks
    } else {
        kept.join(" ")
    };
    tidy(&joined)
}

/// A value source after [`scrub_observations`], with decimal numbers of
/// [`VALUE_SOURCE_MASKED_DIGITS`] or more digits replaced by `<n>`: a value source says where a value
/// comes from, a concrete number in it is an observed value.
pub fn scrub_value_source(text: &str) -> String {
    mask_numbers(&scrub_observations(text), VALUE_SOURCE_MASKED_DIGITS)
}

/// `text` as one sentence for joining with others: trimmed, a trailing `;` or `,` becomes `.`, and
/// a missing final `.`, `!` or `?` is added.
pub(crate) fn sentence(text: &str) -> String {
    let trimmed = text.trim().trim_end_matches([';', ',']).trim_end();
    if trimmed.is_empty() || trimmed.ends_with(['.', '!', '?']) {
        trimmed.to_owned()
    } else {
        format!("{trimmed}.")
    }
}

/// Joins texts as sentences, skipping empty ones.
pub(crate) fn join_sentences<'a>(parts: impl IntoIterator<Item = &'a str>) -> String {
    parts
        .into_iter()
        .map(sentence)
        .filter(|s| !s.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Position and length of the next heap address of the dumped process at or after `from`: `0x7F`
/// followed by ten hex digits (12 in all), not part of a longer word, with a leading `@`.
fn heap_address(chars: &[char], from: usize) -> Option<(usize, usize)> {
    (from..chars.len()).find_map(|i| {
        let previous = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        if previous.is_some_and(|p| p.is_ascii_alphanumeric()) {
            return None;
        }
        let head = chars.get(i..i + 4)?;
        if !matches!(head, ['0', 'x' | 'X', '7', 'F' | 'f']) {
            return None;
        }
        let digits = run(chars, i + 2, |c| c.is_ascii_hexdigit());
        if digits != 12 || chars.get(i + 2 + digits).copied().is_some_and(is_word) {
            return None;
        }
        let at = if previous == Some('@') { i - 1 } else { i };
        Some((at, i + 2 + digits - at))
    })
}

/// Removes heap addresses (`@0x7FE8DE1A5388`): they are object addresses of one run of the client
/// process, not code. A remark left as `(, live)` becomes `(live)`.
pub(crate) fn drop_heap_addresses(text: &str) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut at = 0;
    while let Some((start, len)) = heap_address(&chars, at) {
        out.extend(chars.get(at..start).unwrap_or_default());
        at = start + len;
    }
    out.extend(chars.get(at..).unwrap_or_default());
    tidy(&out.replace("(, ", "(").replace("( ", "("))
}

/// Collapses runs of spaces and removes spaces before punctuation left by removed remarks.
fn tidy(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for word in text.split_whitespace() {
        let glue = word.starts_with([',', '.', ';', ':', ')']);
        if !out.is_empty() && !glue {
            out.push(' ');
        }
        out.push_str(word);
    }
    out
}

/// Splits after `.` or `;` that are followed by white space or the end; `e.g.` and `i.e.` do not
/// end a clause.
fn clauses(text: &str) -> Vec<&str> {
    let mut out = Vec::new();
    let mut start = 0;
    let bytes = text.as_bytes();
    for (i, &b) in bytes.iter().enumerate() {
        let next_is_space = bytes.get(i + 1).is_none_or(u8::is_ascii_whitespace);
        let abbreviation =
            b == b'.' && i >= 3 && matches!(text.get(i - 3..=i), Some("e.g." | "i.e."));
        if (b == b'.' || b == b';') && next_is_space && !abbreviation {
            if let Some(clause) = text.get(start..=i) {
                out.push(clause.trim());
            }
            start = i + 1;
        }
    }
    if let Some(rest) = text.get(start..)
        && !rest.trim().is_empty()
    {
        out.push(rest.trim());
    }
    out
}

fn mask_quotes(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut parts = text.split('"');
    if let Some(first) = parts.next() {
        out.push_str(first);
    }
    let mut inside = true;
    for part in parts {
        if inside {
            out.push_str("\"<text>\"");
        } else {
            out.push_str(part);
        }
        inside = !inside;
    }
    out
}

fn is_word(c: char) -> bool {
    c.is_ascii_alphanumeric() || c == '_'
}

fn mask_numbers(text: &str, min_digits: usize) -> String {
    let chars: Vec<char> = text.chars().collect();
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while let Some(&c) = chars.get(i) {
        let previous = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let starts_token = c.is_ascii_digit() && !previous.is_some_and(is_word);
        if !starts_token {
            out.push(c);
            i += 1;
            continue;
        }
        // A hex number stays as it is.
        if c == '0' && matches!(chars.get(i + 1), Some('x' | 'X')) {
            while let Some(&h) = chars.get(i).filter(|h| is_word(**h)) {
                out.push(h);
                i += 1;
            }
            continue;
        }
        let start = i;
        let mut digits = 0;
        while chars.get(i).is_some_and(char::is_ascii_digit) {
            i += 1;
            digits += 1;
        }
        if chars.get(i) == Some(&'.') && chars.get(i + 1).is_some_and(char::is_ascii_digit) {
            i += 1;
            while chars.get(i).is_some_and(char::is_ascii_digit) {
                i += 1;
                digits += 1;
            }
        }
        let token: String = chars.get(start..i).unwrap_or_default().iter().collect();
        let glued = chars.get(i).is_some_and(|n| is_word(*n));
        let after_line = out.trim_end().to_ascii_lowercase().ends_with("line");
        if digits >= min_digits && !glued && !after_line {
            out.push_str("<n>");
        } else {
            out.push_str(&token);
        }
    }
    out
}

/// A test for one secret shape.
type Check = fn(&[char]) -> bool;

/// The names of the secret shapes found in `text`, in a fixed order: `guid`, `ipv4`, `url`, `jwt`,
/// `hex_run` (16 or more hex digits), `hex_bytes` (8 or more two-digit hex bytes), `pcap_literal`
/// (a quoted literal after `pcap`), `heap_address` (an object address of the dumped process). Empty
/// when the text is clean.
pub fn guard_hits(text: &str) -> Vec<&'static str> {
    let checks: [(&'static str, Check); 8] = [
        ("guid", has_guid),
        ("ipv4", has_ipv4),
        ("url", has_url),
        ("jwt", has_jwt),
        ("hex_run", has_hex_run),
        ("hex_bytes", has_hex_bytes),
        ("pcap_literal", has_pcap_literal),
        ("heap_address", |chars| heap_address(chars, 0).is_some()),
    ];
    let chars: Vec<char> = text.chars().collect();
    checks
        .into_iter()
        .filter(|(_, check)| check(&chars))
        .map(|(name, _)| name)
        .collect()
}

/// Positions where a word starts.
fn word_starts(chars: &[char]) -> impl Iterator<Item = usize> + '_ {
    (0..chars.len()).filter(|&i| {
        chars.get(i).copied().is_some_and(is_word)
            && !i
                .checked_sub(1)
                .and_then(|p| chars.get(p))
                .copied()
                .is_some_and(is_word)
    })
}

/// Number of characters from `at` that satisfy `pred`.
fn run(chars: &[char], at: usize, pred: impl Fn(char) -> bool) -> usize {
    chars.iter().skip(at).take_while(|c| pred(**c)).count()
}

fn has_guid(chars: &[char]) -> bool {
    let hex = |c: char| c.is_ascii_hexdigit();
    word_starts(chars).any(|start| {
        let mut at = start;
        for (i, (min, max)) in [(8, 8), (4, 8), (4, 8), (4, 12)].into_iter().enumerate() {
            let n = run(chars, at, hex);
            if n < min || (i == 0 && n > max) {
                return false;
            }
            at += n.min(max);
            if i < 3 {
                if chars.get(at) != Some(&'-') {
                    return false;
                }
                at += 1;
            }
        }
        true
    })
}

fn has_ipv4(chars: &[char]) -> bool {
    word_starts(chars).any(|start| {
        let mut at = start;
        for part in 0..4 {
            let n = run(chars, at, |c| c.is_ascii_digit());
            if !(1..=3).contains(&n) {
                return false;
            }
            at += n;
            if part < 3 {
                if chars.get(at) != Some(&'.') {
                    return false;
                }
                at += 1;
            }
        }
        !chars.get(at).copied().is_some_and(is_word)
    })
}

fn has_url(chars: &[char]) -> bool {
    chars
        .windows(4)
        .any(|w| matches!(w, [s, ':', '/', '/'] if s.is_ascii_lowercase() || s.is_ascii_digit()))
}

fn has_jwt(chars: &[char]) -> bool {
    chars.windows(3).enumerate().any(|(i, w)| {
        w == ['e', 'y', 'J']
            && run(chars, i + 3, |c| {
                c.is_ascii_alphanumeric() || c == '_' || c == '-'
            }) >= 10
    })
}

fn has_hex_run(chars: &[char]) -> bool {
    (0..chars.len()).any(|i| {
        let previous = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        if previous.is_some_and(|p| p.is_ascii_alphanumeric()) {
            return false;
        }
        let mut at = i;
        if chars.get(i) == Some(&'0') && chars.get(i + 1) == Some(&'x') {
            at += 2;
        }
        let n = run(chars, at, |c| c.is_ascii_hexdigit());
        n >= 16 && !chars.get(at + n).is_some_and(char::is_ascii_alphanumeric)
    })
}

fn has_hex_bytes(chars: &[char]) -> bool {
    word_starts(chars).any(|start| {
        let mut at = start;
        let mut count = 0;
        loop {
            let pair = chars
                .get(at..at + 2)
                .is_some_and(|p| p.iter().all(char::is_ascii_hexdigit));
            if !pair || chars.get(at + 2).copied().is_some_and(is_word) {
                break;
            }
            count += 1;
            match chars.get(at + 2) {
                Some(' ' | ':') if chars.get(at + 3).copied().is_some_and(is_word) => at += 3,
                _ => break,
            }
        }
        count >= 8
    })
}

fn has_pcap_literal(chars: &[char]) -> bool {
    let text: String = chars.iter().collect();
    text.match_indices("pcap").any(|(i, _)| {
        let rest = text.get(i + 4..).unwrap_or_default();
        let before_stop = rest.split(['.', ';', ')']).next().unwrap_or_default();
        before_stop
            .split_once('"')
            .and_then(|(_, after)| after.split_once('"'))
            .is_some_and(|(quoted, _)| !quoted.is_empty())
    })
}
