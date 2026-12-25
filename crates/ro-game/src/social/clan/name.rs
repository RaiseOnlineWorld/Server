//! The texts of a clan that players write.

use super::ClanRules;
use crate::social::SocialRefusal;

/// Whether `name` can be a clan's name: its length in letters (C2), no space at an end, no control
/// character (the last two `guessed`). Whether it is free is another question.
pub(super) fn check_name(rules: &ClanRules, name: &str) -> Result<(), SocialRefusal> {
    let letters = name.chars().count();
    let is_name = (rules.name_min..=rules.name_max).contains(&letters)
        && name.trim() == name
        && !name.chars().any(char::is_control);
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
