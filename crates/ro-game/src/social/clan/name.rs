//! The texts of a clan that players write.

use super::ClanRules;
use crate::social::SocialRefusal;

/// The characters that print nothing although they are not control characters: Unicode format characters
/// (`Cf`: soft hyphen, zero-width spaces and joiners, direction marks, the word joiner, the byte order mark,
/// tags), the fillers of Hangul and the variation selectors (P9-424).
const PRINTS_NOTHING: [(char, char); 16] = [
    ('\u{00AD}', '\u{00AD}'),
    ('\u{034F}', '\u{034F}'),
    ('\u{061C}', '\u{061C}'),
    ('\u{115F}', '\u{1160}'),
    ('\u{17B4}', '\u{17B5}'),
    ('\u{180B}', '\u{180F}'),
    ('\u{200B}', '\u{200F}'),
    ('\u{202A}', '\u{202E}'),
    ('\u{2060}', '\u{206F}'),
    ('\u{3164}', '\u{3164}'),
    ('\u{FE00}', '\u{FE0F}'),
    ('\u{FEFF}', '\u{FEFF}'),
    ('\u{FFA0}', '\u{FFA0}'),
    ('\u{FFF9}', '\u{FFFB}'),
    ('\u{1D173}', '\u{1D17A}'),
    ('\u{E0000}', '\u{E0FFF}'),
];

/// Whether `c` shows nothing, or shows as a space other than the plain one, in a list or the chat.
fn prints_nothing(c: char) -> bool {
    (c.is_whitespace() && c != ' ')
        || PRINTS_NOTHING
            .iter()
            .any(|(first, last)| (*first..=*last).contains(&c))
}

/// Whether `name` can be a clan's name: its length in letters (C2), no space at an end, no control
/// character, no character that prints nothing (P9-424; the last three `guessed`). Whether it is free is
/// another question.
pub(super) fn check_name(rules: &ClanRules, name: &str) -> Result<(), SocialRefusal> {
    let letters = name.chars().count();
    let is_name = (rules.name_min..=rules.name_max).contains(&letters)
        && name.trim() == name
        && !name.chars().any(|c| c.is_control() || prints_nothing(c));
    if is_name {
        Ok(())
    } else {
        Err(SocialRefusal::BadName)
    }
}

/// Whether `text` can be a notice or a description: at most [`ClanRules::text_max`] letters, no control
/// character but the end of a line.
pub(super) fn check_text(rules: &ClanRules, text: &str) -> Result<(), SocialRefusal> {
    let is_text = text.chars().count() <= rules.text_max
        && !text
            .chars()
            .any(|c| c.is_control() && c != '\n' && c != '\r');
    if is_text {
        Ok(())
    } else {
        Err(SocialRefusal::Invalid)
    }
}

/// The form in which two names are the same.
pub(super) fn folded(name: &str) -> String {
    name.to_lowercase()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// P9-424: a character that prints nothing makes two names look the same in lists and chat.
    #[test]
    fn a_name_with_an_invisible_character_is_refused() {
        let rules = ClanRules::default();
        for name in [
            "Wol\u{200B}ves",
            "Wolves\u{FEFF}x",
            "Wo\u{00AD}lves",
            "Wol\u{2060}ves",
            "Wolf\u{3000}Pack",
            "Wolves\u{FE0F}x",
            "\u{3164}Wolves",
            "Wol\u{E0041}ves",
            "Wol\u{202E}ves",
        ] {
            assert_eq!(
                check_name(&rules, name),
                Err(SocialRefusal::BadName),
                "{name:?}"
            );
        }
        for name in ["Wolves", "Wolf Pack", "Kurtlar Ağı", "Ölüm Şövalyeleri"] {
            assert_eq!(check_name(&rules, name), Ok(()), "{name:?}");
        }
    }
}
