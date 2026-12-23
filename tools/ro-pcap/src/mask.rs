//! Text never leaves a walker report: what `ro-pcap walk-tcp` and `walk-zone` print of a decoded
//! value goes through [`mask_debug`] first (K125: a player's name, a chat line or any other free
//! text of a capture is shown as its length only).
//!
//! The walkers print decoded records and parameters with their derived `Debug` text, and the text
//! types of the protocol keep their bytes or units in a `Vec`, which `Debug` prints as a list of
//! numbers. The mask therefore denies by shape, not by a list of known types: **every** list of
//! plain integers and **every** quoted string is replaced by a count. A list of structures, a
//! number, an enum name and a float stay as they are. So a byte array that is no text is hidden
//! too, and a new text type is hidden without being named here; the names below only decide
//! whether the count is called characters.

use std::fmt::Write as _;

/// The `Debug` openers of the protocol's text types (`ro_protocol::text`, the units of
/// `ro_protocol::FString`): the list after one of them is a text, counted in characters.
const TEXT_OPENERS: [&str; 5] = [
    "Ansi(",
    "Utf16(",
    "AnsiString(",
    "Utf8String(",
    "RawString(",
];

/// The opener of a UTF-16 unit list.
const UTF16_OPENER: &str = "Utf16(";

/// The characters a list of plain integers is made of.
fn is_number_list(content: &str) -> bool {
    !content.trim().is_empty()
        && content
            .chars()
            .all(|c| c.is_ascii_digit() || matches!(c, ',' | ' ' | '-'))
}

/// The characters of a text given as its `Debug` number list: UTF-16 units or bytes, without the
/// terminator an `FString` carries.
fn text_chars(content: &str, utf16: bool) -> usize {
    let mut units: Vec<u32> = content
        .split(',')
        .filter_map(|item| item.trim().parse::<u32>().ok())
        .collect();
    if units.last() == Some(&0) {
        units.pop();
    }
    if utf16 {
        let wide = units.iter().map(|u| u16::try_from(*u).unwrap_or(u16::MAX));
        char::decode_utf16(wide).count()
    } else {
        let bytes: Vec<u8> = units
            .iter()
            .map(|u| u8::try_from(*u).unwrap_or(u8::MAX))
            .collect();
        String::from_utf8_lossy(&bytes).chars().count()
    }
}

/// The characters of the content of a `Debug` string literal (an escape counts as one) and the
/// text after its closing quote; a literal that is cut short runs to the end.
fn quoted(body: &str) -> (usize, &str) {
    let mut count = 0usize;
    let mut chars = body.char_indices();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' => return (count, body.get(at.saturating_add(1)..).unwrap_or_default()),
            '\\' => {
                // `\u{...}` runs to its brace; any other escape is one more character.
                if matches!(chars.next(), Some((_, 'u'))) {
                    for (_, inner) in chars.by_ref() {
                        if inner == '}' {
                            break;
                        }
                    }
                }
                count = count.saturating_add(1);
            }
            _ => count = count.saturating_add(1),
        }
    }
    (count, "")
}

/// `debug` with every quoted string and every list of plain integers replaced by a count:
/// `<n chars>` for a text (a string, or the list of a text type), `<n numbers>` for any other list
/// of integers.
pub(crate) fn mask_debug(debug: &str) -> String {
    let mut out = String::with_capacity(debug.len());
    let mut rest = debug;
    while let Some(at) = rest.find(['"', '[']) {
        let (before, from) = rest.split_at(at);
        out.push_str(before);
        let body = from.get(1..).unwrap_or_default();
        if from.starts_with('"') {
            let (count, after) = quoted(body);
            let _ = write!(out, "<{count} chars>");
            rest = after;
            continue;
        }
        let (content, after) = match body.split_once(']') {
            Some((content, after)) => (content, after),
            None => (body, ""),
        };
        if is_number_list(content) {
            if TEXT_OPENERS.iter().any(|opener| out.ends_with(opener)) {
                let chars = text_chars(content, out.ends_with(UTF16_OPENER));
                let _ = write!(out, "<{chars} chars>");
            } else {
                let _ = write!(out, "<{} numbers>", content.split(',').count());
            }
            rest = after;
        } else if content.trim().is_empty() && !content.contains('[') {
            // An empty list holds nothing to hide; of a text type it is the empty text.
            if TEXT_OPENERS.iter().any(|opener| out.ends_with(opener)) {
                out.push_str("<0 chars>");
            } else {
                out.push_str("[]");
            }
            rest = after;
        } else {
            // A list of structures: its bracket stays and its elements are masked in turn.
            out.push('[');
            rest = body;
        }
    }
    out.push_str(rest);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::FString;
    use ro_protocol::text::{AnsiString, RawString, Utf8String};

    #[test]
    fn a_text_is_shown_as_its_character_count() {
        assert_eq!(
            mask_debug("FString { units: Ansi([90, 111, 114, 0]) }"),
            "FString { units: Ansi(<3 chars>) }"
        );
        assert_eq!(
            mask_debug("A { n: FString { units: Utf16([286, 97, 0]) }, m: AnsiString([]), k: 7 }"),
            "A { n: FString { units: Utf16(<2 chars>) }, m: AnsiString(<0 chars>), k: 7 }"
        );
        // Two bytes of UTF-8 are one character.
        assert_eq!(
            mask_debug("Utf8String([196, 159, 97])"),
            "Utf8String(<2 chars>)"
        );
        assert_eq!(
            mask_debug(r#"B { s: "Zo\"r\u{11e}", t: "" } x"#),
            "B { s: <5 chars>, t: <0 chars> } x"
        );
        // Cut short: nothing after the opener is shown.
        assert_eq!(mask_debug("Ansi([90, 111"), "Ansi(<2 chars>");
        assert_eq!(mask_debug(r#"x: "Zor"#), "x: <3 chars>");
    }

    #[test]
    fn any_list_of_integers_is_hidden_and_everything_else_stays() {
        // A byte array that is no text type is hidden all the same: it could be one.
        assert_eq!(
            mask_debug("S { skipped: [90, 111, 114, 98], name: Some([90, 111]) }"),
            "S { skipped: <4 numbers>, name: Some(<2 numbers>) }"
        );
        // Numbers, enum names, floats and lists of structures stay; the lists inside them do not.
        let kept =
            "E { kind: PartyInvite, x: 1.5, id: -20, flags: [true, false], pos: [1.5, 2.0] }";
        assert_eq!(mask_debug(kept), kept);
        assert_eq!(
            mask_debug(
                "L { entries: [P { id: 7, name: Utf8String([90, 111]) }, P { id: 8, raw: [1] }], none: [] }"
            ),
            "L { entries: [P { id: 7, name: Utf8String(<2 chars>) }, P { id: 8, raw: <1 numbers> }], none: [] }"
        );
        assert_eq!(mask_debug(""), "");
    }

    #[test]
    fn the_text_types_of_the_protocol_never_show_their_text() {
        // The mask relies on how these types print. If one of them gets another `Debug` form,
        // this test fails before a walker shows a text.
        let name = "Zorblaxor";
        let shown = [
            format!("{:?}", AnsiString::from_ascii(name)),
            format!("{:?}", Utf8String::from(name)),
            format!("{:?}", RawString::from_bytes(name.as_bytes().to_vec())),
            format!("{:?}", FString::new(name)),
            format!("{:?}", FString::new("Zorblaxo\u{11e}")),
            format!("{:?}", name),
            format!("{:?}", name.as_bytes()),
        ];
        for debug in shown {
            let masked = mask_debug(&debug);
            assert!(masked.contains(" chars>") || masked.contains(" numbers>"));
            assert!(!masked.contains("Zorb"), "a text survives as text");
            assert!(!masked.contains("90, 111"), "a text survives as numbers");
            assert!(!masked.contains('['), "a list survives");
        }
    }
}
