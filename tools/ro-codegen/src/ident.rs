//! How catalog names become Rust identifiers in the generated code.
//!
//! A name is split into words: characters that are not ASCII letters or digits separate words, a
//! lower-case letter or digit followed by an upper-case letter starts a new word (`fooBar`), and so
//! does the last upper-case letter of a run that is followed by a lower-case one (`HTTPServer` is
//! `HTTP` `Server`). Digits stay with the word before them (`Slot1`, `u32`). The words are then
//! joined in one of three cases: `snake_case` for fields and modules, `UpperCamelCase` for types and
//! enum variants, `SCREAMING_SNAKE_CASE` for constants.
//!
//! A name cannot become an identifier when it has no letters or digits (`_`), contains a character
//! outside ASCII, starts with a digit, or becomes a Rust keyword (`self`, `type`, `Self`). Two names
//! of one namespace that become the same identifier (`fooBar` and `foo_bar`) collide. Validation
//! reports all of these as [`InvalidIdentifier`](crate::ValidationError::InvalidIdentifier), so the
//! generator can rely on every identifier being valid and unique.

use std::collections::BTreeMap;
use std::fmt;

use crate::model::{Catalog, Dir, TcpField};

/// Why a name cannot become an identifier.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum IdentError {
    /// No ASCII letter or digit at all.
    NoWords,
    /// A character outside ASCII.
    NonAscii,
    /// The identifier would start with a digit.
    LeadingDigit,
    /// The identifier is a Rust keyword.
    Keyword(String),
}

impl fmt::Display for IdentError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NoWords => f.write_str("has no letters or digits"),
            Self::NonAscii => f.write_str("contains a character outside ASCII"),
            Self::LeadingDigit => f.write_str("would start with a digit"),
            Self::Keyword(k) => write!(f, "would become the Rust keyword `{k}`"),
        }
    }
}

/// Strict and reserved keywords of Rust 2024. Weak keywords (`union`, `raw`, `safe`) are valid
/// identifiers.
const KEYWORDS: [&str; 52] = [
    "as", "break", "const", "continue", "crate", "else", "enum", "extern", "false", "fn", "for",
    "if", "impl", "in", "let", "loop", "match", "mod", "move", "mut", "pub", "ref", "return",
    "self", "Self", "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where",
    "while", "async", "await", "dyn", "abstract", "become", "box", "do", "final", "macro",
    "override", "priv", "typeof", "unsized", "virtual", "yield", "try", "gen",
];

/// The words of a name, in lower case.
pub fn words(name: &str) -> Result<Vec<String>, IdentError> {
    if !name.is_ascii() {
        return Err(IdentError::NonAscii);
    }
    let chars: Vec<char> = name.chars().collect();
    let mut words = Vec::new();
    let mut current = String::new();
    for (i, &c) in chars.iter().enumerate() {
        if !c.is_ascii_alphanumeric() {
            if !current.is_empty() {
                words.push(std::mem::take(&mut current));
            }
            continue;
        }
        let previous = i.checked_sub(1).and_then(|p| chars.get(p)).copied();
        let next = chars.get(i + 1).copied();
        let starts_word = c.is_ascii_uppercase()
            && previous.is_some_and(|p| {
                p.is_ascii_lowercase()
                    || p.is_ascii_digit()
                    || (p.is_ascii_uppercase() && next.is_some_and(|n| n.is_ascii_lowercase()))
            });
        if starts_word && !current.is_empty() {
            words.push(std::mem::take(&mut current));
        }
        current.push(c.to_ascii_lowercase());
    }
    if !current.is_empty() {
        words.push(current);
    }
    if words.is_empty() {
        return Err(IdentError::NoWords);
    }
    if words
        .first()
        .is_some_and(|w| w.starts_with(|c: char| c.is_ascii_digit()))
    {
        return Err(IdentError::LeadingDigit);
    }
    Ok(words)
}

fn checked(ident: String) -> Result<String, IdentError> {
    if KEYWORDS.contains(&ident.as_str()) {
        Err(IdentError::Keyword(ident))
    } else {
        Ok(ident)
    }
}

/// `snake_case`, for fields and modules.
pub fn snake(name: &str) -> Result<String, IdentError> {
    checked(words(name)?.join("_"))
}

/// `UpperCamelCase`, for types and enum variants.
pub fn camel(name: &str) -> Result<String, IdentError> {
    let mut out = String::with_capacity(name.len());
    for word in words(name)? {
        let mut chars = word.chars();
        if let Some(first) = chars.next() {
            out.push(first.to_ascii_uppercase());
            out.extend(chars);
        }
    }
    checked(out)
}

/// `SCREAMING_SNAKE_CASE`, for constants.
pub fn screaming(name: &str) -> Result<String, IdentError> {
    checked(words(name)?.join("_").to_ascii_uppercase())
}

/// The name of an enum value without the scope of its enum (`EFoo::Bar` is `Bar`).
pub fn scope_free(name: &str) -> &str {
    name.rsplit("::").next().unwrap_or(name)
}

/// The name of the dispatcher enum, which no message type may take.
pub const TCP_DISPATCH_TYPE: &str = "TcpMessage";

/// The type name of every TCP message, by (opcode index, message index).
///
/// The name is `UpperCamelCase` of the message `name`. Message names are unique within an opcode,
/// but not in the catalog, so when several messages of the catalog get the same name, each of them
/// gets the suffix `Op<opcode in two hex digits>`, and when that is still not unique also the
/// direction (`S2c`, `C2s`). A name that cannot be converted is an error.
pub fn tcp_type_names(c: &Catalog) -> BTreeMap<(usize, usize), Result<String, IdentError>> {
    let mut names = BTreeMap::new();
    for (o, opcode) in c.tcp.iter().enumerate() {
        for (m, message) in opcode.sub_opcodes.iter().enumerate() {
            names.insert((o, m), camel(&message.name));
        }
    }
    let suffixes: [&dyn Fn(usize, usize) -> String; 2] = [
        &|o, _| {
            let id = c.tcp.get(o).map_or(0, |op| op.id);
            format!("Op{id:02X}")
        },
        &|o, m| {
            let dir = c.tcp.get(o).and_then(|op| op.sub_opcodes.get(m));
            match dir.map(|message| message.direction) {
                Some(Dir::S2C) => "S2c".to_owned(),
                _ => "C2s".to_owned(),
            }
        },
    ];
    for suffix in suffixes {
        let mut count: BTreeMap<String, usize> = BTreeMap::new();
        for name in names.values().flatten() {
            *count.entry(name.clone()).or_default() += 1;
        }
        for (&(o, m), name) in &mut names {
            if let Ok(name) = name
                && count.get(name.as_str()).is_some_and(|n| *n > 1)
            {
                name.push_str(&suffix(o, m));
            }
        }
    }
    names
}

/// Type name of a struct or array element nested in a TCP message: the message type followed by
/// the field path in `UpperCamelCase`, for example `ActorListEntriesCharacter`.
pub fn nested_type_name(message_type: &str, path: &[&TcpField]) -> String {
    let mut out = message_type.to_owned();
    for f in path {
        out.push_str(&camel(&f.name).unwrap_or_default());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_split_into_words_at_case_changes_and_punctuation() {
        for (name, snake_case, camel_case, screaming_case) in [
            (
                "bReplicateMovement",
                "b_replicate_movement",
                "BReplicateMovement",
                "B_REPLICATE_MOVEMENT",
            ),
            (
                "MMOPlayerController_C",
                "mmo_player_controller_c",
                "MmoPlayerControllerC",
                "MMO_PLAYER_CONTROLLER_C",
            ),
            ("ENetRole", "e_net_role", "ENetRole", "E_NET_ROLE"),
            ("ECLANYETKI", "eclanyetki", "Eclanyetki", "ECLANYETKI"),
            (
                "ROLE_SimulatedProxy",
                "role_simulated_proxy",
                "RoleSimulatedProxy",
                "ROLE_SIMULATED_PROXY",
            ),
            ("IsAccepted?", "is_accepted", "IsAccepted", "IS_ACCEPTED"),
            ("Slot1", "slot1", "Slot1", "SLOT1"),
            ("Vector2D", "vector2_d", "Vector2D", "VECTOR2_D"),
            (
                "tcp.zlib.level",
                "tcp_zlib_level",
                "TcpZlibLevel",
                "TCP_ZLIB_LEVEL",
            ),
            (
                "AttachmentReplication.AttachParent",
                "attachment_replication_attach_parent",
                "AttachmentReplicationAttachParent",
                "ATTACHMENT_REPLICATION_ATTACH_PARENT",
            ),
            ("unit_type", "unit_type", "UnitType", "UNIT_TYPE"),
        ] {
            assert_eq!(snake(name).as_deref(), Ok(snake_case), "{name}");
            assert_eq!(camel(name).as_deref(), Ok(camel_case), "{name}");
            assert_eq!(screaming(name).as_deref(), Ok(screaming_case), "{name}");
        }
    }

    #[test]
    fn names_that_cannot_become_identifiers_are_rejected() {
        assert_eq!(snake("_"), Err(IdentError::NoWords));
        assert_eq!(snake("?"), Err(IdentError::NoWords));
        assert_eq!(snake("3d_pos"), Err(IdentError::LeadingDigit));
        assert_eq!(snake("größe"), Err(IdentError::NonAscii));
        assert_eq!(snake("self"), Err(IdentError::Keyword("self".into())));
        assert_eq!(snake("Type"), Err(IdentError::Keyword("type".into())));
        assert_eq!(camel("self"), Err(IdentError::Keyword("Self".into())));
        assert!(snake("union").is_ok(), "weak keywords are identifiers");
    }

    #[test]
    fn names_that_differ_only_in_style_collide() {
        assert_eq!(snake("fooBar"), snake("foo_bar"));
        assert_eq!(camel("FOO_BAR"), camel("fooBar"));
    }
}
