//! The `?Name=Value` option strings of the zone logins (Unreal `FURL` options): the c2s 0x01 login
//! string (catalog `tcp/opcodes/login.toml#0x01`, format strings 0x149F1B1B0 and its siblings,
//! `?LoginType=%d?MyUserId=%d?...`) and the URL of NMT_Login (`udp.token.wire`).
//!
//! The text before the first `?` is the URL's map part and is not an option. An option is `Name`
//! or `Name=Value`; empty segments are skipped. A name that appears twice is refused: the client
//! writes every option once, and two values for one name would leave the server to guess which one
//! counts. Values are never logged (they include credentials, R-SEC-1).

/// Separator in front of every option (`FURL::ToString`).
const OPTION_SEPARATOR: char = '?';
/// Separator between the name and the value of an option.
const VALUE_SEPARATOR: char = '=';
/// The most options one string may hold; the client's logins hold about ten. Guessed. Every name is
/// compared with all before it, and an NMT_Login URL may be as long as a joined bunch (64 KiB, over
/// 20,000 names): without a bound a stranger's one message keeps the endpoint's socket task busy for
/// a good part of a second (Phase 8 Task 34).
const MAX_OPTIONS: usize = 64;

/// Why an option string was refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub(crate) enum OptionsError {
    /// The bytes are not UTF-8 text.
    #[error("option string is not UTF-8 text")]
    NotText,
    /// A name appears more than once.
    #[error("an option name appears twice")]
    Duplicate,
    /// An option has an empty name.
    #[error("an option has an empty name")]
    EmptyName,
    /// More than [`MAX_OPTIONS`] options.
    #[error("more than {MAX_OPTIONS} options")]
    TooMany,
}

/// The options of one string, in order.
#[derive(Clone, PartialEq, Eq)]
pub(crate) struct UrlOptions<'a> {
    options: Vec<(&'a str, Option<&'a str>)>,
}

impl std::fmt::Debug for UrlOptions<'_> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Names only: values are credentials (R-SEC-1).
        f.debug_list().entries(self.names()).finish()
    }
}

impl<'a> UrlOptions<'a> {
    /// Parses the options of `text`.
    pub(crate) fn parse(text: &'a str) -> Result<Self, OptionsError> {
        let mut options: Vec<(&str, Option<&str>)> = Vec::new();
        // The part before the first separator is the map, not an option.
        for segment in text.split(OPTION_SEPARATOR).skip(1) {
            if segment.is_empty() {
                continue;
            }
            let (name, value) = match segment.split_once(VALUE_SEPARATOR) {
                Some((name, value)) => (name, Some(value)),
                None => (segment, None),
            };
            if name.is_empty() {
                return Err(OptionsError::EmptyName);
            }
            if options.len() >= MAX_OPTIONS {
                return Err(OptionsError::TooMany);
            }
            if options.iter().any(|(n, _)| *n == name) {
                return Err(OptionsError::Duplicate);
            }
            options.push((name, value));
        }
        Ok(Self { options })
    }

    /// Parses the options of a byte string: trailing NUL bytes (a C string's terminator) are
    /// ignored, the rest must be UTF-8.
    pub(crate) fn parse_bytes(bytes: &'a [u8]) -> Result<Self, OptionsError> {
        let end = bytes.iter().rposition(|b| *b != 0).map_or(0, |i| i + 1);
        let text = bytes
            .get(..end)
            .and_then(|b| std::str::from_utf8(b).ok())
            .ok_or(OptionsError::NotText)?;
        Self::parse(text)
    }

    /// The value of the `Name=Value` option `name`; `None` when it is absent or has no value.
    pub(crate) fn value(&self, name: &str) -> Option<&'a str> {
        self.options
            .iter()
            .find(|(n, _)| *n == name)
            .and_then(|(_, v)| *v)
    }

    /// The option names, in order.
    pub(crate) fn names(&self) -> impl Iterator<Item = &'a str> + '_ {
        self.options.iter().map(|(n, _)| *n)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_after_the_map_part_are_parsed() {
        let o = UrlOptions::parse("/Game/Map?Name=Ali?GuidHash=AB-CD?Flag").unwrap();
        assert_eq!(o.value("Name"), Some("Ali"));
        assert_eq!(o.value("GuidHash"), Some("AB-CD"));
        assert_eq!(o.value("Flag"), None);
        assert_eq!(o.value("Map"), None);
        assert_eq!(o.names().collect::<Vec<_>>(), ["Name", "GuidHash", "Flag"]);
    }

    #[test]
    fn a_value_may_hold_the_value_separator_and_be_empty() {
        let o = UrlOptions::parse("?A=x=y?B=").unwrap();
        assert_eq!(o.value("A"), Some("x=y"));
        assert_eq!(o.value("B"), Some(""));
    }

    #[test]
    fn duplicates_and_empty_names_are_refused() {
        assert_eq!(UrlOptions::parse("?A=1?A=2"), Err(OptionsError::Duplicate));
        assert_eq!(UrlOptions::parse("?=1"), Err(OptionsError::EmptyName));
    }

    #[test]
    fn bytes_lose_trailing_nuls_and_must_be_text() {
        let o = UrlOptions::parse_bytes(b"?A=1\0\0").unwrap();
        assert_eq!(o.value("A"), Some("1"));
        assert_eq!(
            UrlOptions::parse_bytes(b"?A=\xff"),
            Err(OptionsError::NotText)
        );
        assert_eq!(UrlOptions::parse_bytes(b"").unwrap().names().count(), 0);
    }

    /// Phase 8 Task 34: the work of a string is bounded, whatever its length.
    #[test]
    fn a_string_with_too_many_options_is_refused() {
        let text = |count: usize| (0..count).map(|n| format!("?o{n}=1")).collect::<String>();
        let most = text(MAX_OPTIONS);
        assert_eq!(
            UrlOptions::parse(&most).unwrap().names().count(),
            MAX_OPTIONS
        );
        assert_eq!(
            UrlOptions::parse(&text(MAX_OPTIONS + 1)),
            Err(OptionsError::TooMany)
        );
        // As long as a joined control bunch may be.
        let longest = text(8_000);
        assert!(longest.len() > 60_000, "vacuum guard: {}", longest.len());
        assert_eq!(UrlOptions::parse(&longest), Err(OptionsError::TooMany));
        // Empty segments are no options and cost nothing.
        assert_eq!(
            UrlOptions::parse(&"?".repeat(60_000))
                .unwrap()
                .names()
                .count(),
            0
        );
    }

    #[test]
    fn debug_shows_names_only() {
        let o = UrlOptions::parse("?SessionKey=secret").unwrap();
        assert_eq!(format!("{o:?}"), "[\"SessionKey\"]");
    }
}
