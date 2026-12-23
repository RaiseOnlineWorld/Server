//! Placeholder names (R-PROTO-1).

/// Words that say that the meaning is not known, whatever kind of value follows: `unk_3`,
/// `unknown_byte`, `unknownU32`.
const UNKNOWN: [&str; 3] = ["unknown", "unk", "dummy"];

/// Words that say nothing on their own and nothing with a number: `data`, `field7`, `flagA`.
/// `reserved` belongs here too, but is allowed with a position (R-PROTO-3).
const EMPTY: [&str; 6] = ["field", "val", "data", "flag", "tmp", "reserved"];

/// Words that are used as real names by the client (`Value`, `Flags`, `Params`), but not with a
/// number: `param1`, `flags2`.
const NUMBERED: [&str; 10] = [
    "value", "param", "params", "flags", "byte", "bytes", "word", "dword", "arg", "var",
];

/// Words for a type or a kind of value. They add no meaning to one of `UNKNOWN`.
const TYPE_WORDS: [&str; 30] = [
    "byte", "bytes", "word", "dword", "qword", "int", "uint", "short", "long", "float", "double",
    "bool", "str", "string", "ptr", "flag", "flags", "val", "value", "field", "data", "id", "u8",
    "i8", "u16", "i16", "u32", "i32", "u64", "i64",
];

/// Whether `name` is a placeholder. Upper and lower case do not matter, and for a dotted path only
/// the last part counts. `reserved_<position>` is allowed.
pub(super) fn is_placeholder(name: &str) -> bool {
    let last = name.rsplit('.').next().unwrap_or(name);
    let name = snake_case(last);
    let words: Vec<&str> = name.split('_').filter(|w| !w.is_empty()).collect();
    let Some((first, rest)) = words.split_first() else {
        return false;
    };
    let (stem, attached) = split_number(first);
    if stem == "reserved" && attached.is_empty() && matches!(rest, [n] if is_number(n)) {
        return false;
    }
    let only_counted = match rest {
        [] => !attached.is_empty(),
        [suffix] => attached.is_empty() && (is_number(suffix) || suffix.len() == 1),
        _ => false,
    };
    let bare = rest.is_empty() && attached.is_empty();
    if UNKNOWN.contains(&stem) {
        let mut rest = rest.iter();
        return rest.all(|w| {
            is_number(w) || w.len() == 1 || TYPE_WORDS.contains(w) || {
                let (stem, _) = split_number(w);
                TYPE_WORDS.contains(&stem)
            }
        });
    }
    (EMPTY.contains(&stem) && (bare || only_counted)) || (NUMBERED.contains(&stem) && only_counted)
}

/// `field7` → (`field`, `7`), `flag` → (`flag`, ``).
fn split_number(word: &str) -> (&str, &str) {
    let digits = word.trim_end_matches(|c: char| c.is_ascii_digit()).len();
    word.split_at(digits)
}

/// A decimal number or a hex number with `0x`.
fn is_number(s: &str) -> bool {
    match s.strip_prefix("0x") {
        Some(hex) => hex.bytes().all(|b| b.is_ascii_hexdigit()),
        None => !s.is_empty() && s.bytes().all(|b| b.is_ascii_digit()),
    }
}

/// `flagA` → `flag_a`, `unknownU32` → `unknown_u32`, `Data` → `data`, `DATA` → `data`.
fn snake_case(name: &str) -> String {
    let mut out = String::with_capacity(name.len() + 4);
    let mut previous_is_lower = false;
    for c in name.chars() {
        if c.is_ascii_uppercase() && previous_is_lower {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
        previous_is_lower = c.is_ascii_lowercase() || c.is_ascii_digit();
    }
    out
}
