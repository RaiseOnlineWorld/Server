//! The key of a quest in the scripts and the logs: its asset path without the parts that every quest
//! shares. The one place of this rule (Phase 5 Task 2): the content loader, the script host and the
//! script generator all use [`QuestKey::from_asset_path`].

use std::borrow::Borrow;
use std::fmt;

/// The folder every quest asset lies in.
pub const QUEST_ASSET_FOLDER: &str = "/Game/MMO/Quests/";

/// `content.quest_map.quest_path` without [`QUEST_ASSET_FOLDER`] and without the repeated name after
/// the dot: `/Game/MMO/Quests/Haddar/85Quest/Kesme/SweepingUndeads.SweepingUndeads` is
/// `Haddar/85Quest/Kesme/SweepingUndeads`. Upper and lower case count.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct QuestKey(String);

/// Why a path is not the asset path of a quest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum QuestKeyError {
    /// The path does not start with [`QUEST_ASSET_FOLDER`].
    #[error("the path is not below /Game/MMO/Quests/")]
    OutsideFolder,
    /// A folder or the name is empty.
    #[error("the path has an empty part")]
    EmptyPart,
    /// The path is not `<package>.<name>` with the package's last part as the name.
    #[error("the path does not end with its asset name, a dot and the same name")]
    NameNotRepeated,
}

impl QuestKey {
    /// The key of the quest at `asset_path` (`<package>.<name>`).
    pub fn from_asset_path(asset_path: &str) -> Result<Self, QuestKeyError> {
        let inner = asset_path
            .strip_prefix(QUEST_ASSET_FOLDER)
            .ok_or(QuestKeyError::OutsideFolder)?;
        let (package, name) = inner
            .split_once('.')
            .ok_or(QuestKeyError::NameNotRepeated)?;
        if package.split('/').any(str::is_empty) {
            return Err(QuestKeyError::EmptyPart);
        }
        // `rsplit` always yields at least one part.
        if package.rsplit('/').next() != Some(name) {
            return Err(QuestKeyError::NameNotRepeated);
        }
        Ok(Self(package.to_owned()))
    }

    /// The asset path the key came from.
    pub fn asset_path(&self) -> String {
        let name = self.0.rsplit('/').next().unwrap_or_default();
        format!("{QUEST_ASSET_FOLDER}{}.{name}", self.0)
    }

    /// The key as text.
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for QuestKey {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

/// A map keyed by `QuestKey` answers for a plain text (the scripts name quests by text).
impl Borrow<str> for QuestKey {
    fn borrow(&self) -> &str {
        &self.0
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use super::*;

    #[test]
    fn the_key_is_the_path_without_folder_and_repeated_name() {
        for (path, key) in [
            (
                "/Game/MMO/Quests/Haddar/85Quest/Kesme/SweepingUndeads.SweepingUndeads",
                "Haddar/85Quest/Kesme/SweepingUndeads",
            ),
            (
                "/Game/MMO/Quests/LunaskarQuest/NewQuest/Kesme/One-EyedGiants.One-EyedGiants",
                "LunaskarQuest/NewQuest/Kesme/One-EyedGiants",
            ),
            ("/Game/MMO/Quests/Single.Single", "Single"),
        ] {
            let parsed = QuestKey::from_asset_path(path).unwrap();
            assert_eq!(parsed.as_str(), key);
            assert_eq!(parsed.to_string(), key);
            assert_eq!(parsed.asset_path(), path);
        }
    }

    #[test]
    fn a_path_that_is_no_quest_asset_has_no_key() {
        for (path, error) in [
            ("", QuestKeyError::OutsideFolder),
            ("/Game/MMO/Items/A.A", QuestKeyError::OutsideFolder),
            ("/game/mmo/quests/A.A", QuestKeyError::OutsideFolder),
            ("Haddar/A.A", QuestKeyError::OutsideFolder),
            ("/Game/MMO/Quests/Haddar/A", QuestKeyError::NameNotRepeated),
            (
                "/Game/MMO/Quests/Haddar/A.B",
                QuestKeyError::NameNotRepeated,
            ),
            (
                "/Game/MMO/Quests/Haddar/A.a",
                QuestKeyError::NameNotRepeated,
            ),
            (
                "/Game/MMO/Quests/Haddar/A.A.A",
                QuestKeyError::NameNotRepeated,
            ),
            ("/Game/MMO/Quests/Haddar//A.A", QuestKeyError::EmptyPart),
            ("/Game/MMO/Quests/.", QuestKeyError::EmptyPart),
        ] {
            assert_eq!(QuestKey::from_asset_path(path), Err(error), "{path:?}");
        }
    }

    #[test]
    fn a_map_of_keys_answers_for_text() {
        let key = QuestKey::from_asset_path("/Game/MMO/Quests/Haddar/A.A").unwrap();
        let map = BTreeMap::from([(key, 7)]);
        assert_eq!(map.get("Haddar/A"), Some(&7));
        assert_eq!(map.get("haddar/a"), None);
    }
}
