//! Character creation rules and level-1 values (Phase 1 Task 20): the checks of a creation request
//! ([`validate`]) and the new character it makes ([`initial_character`]), from the content only. The
//! name's uniqueness, the account's nation and the free slot are the repository's (K68).
//!
//! Sources: `docs/phase-1/character-values.md` (K93, K97, K98), `docs/data/tables/class_start.md`,
//! `docs/data/tables/character_new_*.md` (K101). Kurian is not creatable (K45): no `content.class_start`
//! row has its class.

mod appearance;
mod initial_values;
mod name;

pub use appearance::{
    DEFAULT_FADE_DISTANCE, DEFAULT_MASK_SCALAR, NO_TATTOO, default_appearance, validate_appearance,
};
pub use initial_values::{derived_max_health, derived_max_mana, initial_character};
pub use name::{MAX_NAME_CHARS, MIN_NAME_CHARS, validate_name};
use ro_db::Appearance;

use crate::{CharacterClass, ClassStart, Content, Nation, Race};

/// A creation request in its validated form (the `/create-character` body, Task 28): what the player
/// chose. The stored class id follows from the row of `content.class_start` (class_start.md decision 3).
#[derive(Debug, Clone, PartialEq)]
pub struct CreateRequest {
    /// Character name.
    pub name: String,
    /// Nation of the request.
    pub nation: Nation,
    /// Race (race, class family and sex in one value).
    pub race: Race,
    /// Class as the client sends it (`classid`, 0 Warrior .. 3 Priest).
    pub character_class: CharacterClass,
    /// The chosen appearance.
    pub appearance: Appearance,
}

/// Why a creation request is refused. One reason per variant (HDKO `WireCharCreate.h`, inspiration):
/// the HTTP layer maps each to the official error envelope (Task 28).
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum CreateRejection {
    /// Fewer than 3 characters, or a character other than `A-Z a-z 0-9 _` (K97).
    #[error("character name is not valid")]
    NameInvalid,
    /// More than 20 characters.
    #[error("character name is too long")]
    NameTooLong,
    /// The race does not belong to the nation and class of the request.
    #[error("race, nation and class do not form a creatable combination")]
    ComboNotAllowed,
    /// An appearance value outside the race's lists or its byte range; names the field.
    #[error("appearance value `{field}` is out of range")]
    AppearanceOutOfRange {
        /// The field (column name of `game.character`).
        field: &'static str,
    },
    /// No race of this class can be created (Kurian, K45), or the content lacks what the class needs.
    #[error("this class cannot be created")]
    ClassNotCreatable,
}

/// The checks of a request, in this order: name, class, combination, appearance.
pub fn validate(req: &CreateRequest, content: &Content) -> Result<(), CreateRejection> {
    validate_name(&req.name)?;
    class_start(req, content)?;
    validate_appearance(req.race, &req.appearance, &content.appearance)
}

/// The `content.class_start` row of the request: [`CreateRejection::ClassNotCreatable`] if no row has
/// the class at all, [`CreateRejection::ComboNotAllowed`] if the race's row has another nation or class.
pub(crate) fn class_start<'a>(
    req: &CreateRequest,
    content: &'a Content,
) -> Result<&'a ClassStart, CreateRejection> {
    if !content
        .classes
        .starts()
        .any(|s| s.character_class == req.character_class)
    {
        return Err(CreateRejection::ClassNotCreatable);
    }
    content
        .classes
        .starts()
        .find(|s| {
            s.race == req.race && s.nation == req.nation && s.character_class == req.character_class
        })
        .ok_or(CreateRejection::ComboNotAllowed)
}
