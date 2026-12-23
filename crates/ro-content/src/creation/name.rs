//! The character name rule (K91 item 4, K93, K97): ASCII letters, digits and underscore, 3 to 20
//! characters, `^[A-Za-z0-9_]{3,20}$` (the `character_name_check` of `game.character`). The user's rule,
//! final, not guessed. The client checks only the length (character-values.md §4); uniqueness is the
//! repository's (K68).

use super::CreateRejection;

/// Fewest characters of a name (client "Player Name Min 3 Max 20").
pub const MIN_NAME_CHARS: usize = 3;
/// Most characters of a name (the client truncates its input at 20).
pub const MAX_NAME_CHARS: usize = 20;

/// Checks `name` against the rule. A name longer than 20 characters is [`CreateRejection::NameTooLong`]
/// whatever its characters; every other breach is [`CreateRejection::NameInvalid`].
pub fn validate_name(name: &str) -> Result<(), CreateRejection> {
    let chars = name.chars().count();
    if chars > MAX_NAME_CHARS {
        return Err(CreateRejection::NameTooLong);
    }
    if chars < MIN_NAME_CHARS || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(CreateRejection::NameInvalid);
    }
    Ok(())
}
