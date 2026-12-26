//! `ro-import local-values`: event values the operator keeps outside the repository (K220 (4)). Rows of
//! the player guide never enter the repository; whoever wants to use them on an own server writes them
//! into `event-values.toml` in the folder `RO_LOCAL_VALUES_DIR` and runs this command after the seed.
//! Without the variable nothing is read and nothing changes.
//!
//! ```toml
//! [[event]]
//! code = "svaland_dungeon"            # event_definition.code
//! duration_minutes = 45               # each of these is optional
//! # minimum_level, maximum_level, minimum_battle_point, preparation_minutes, winning_score
//! configuration = '{"entry": {"daily": 2}}'   # replaces these keys, keeps the others
//!
//! [[king_title]]                      # what a title of the king gives; the file replaces it whole
//! title_id = 3
//! # required_class (1 to 4), required_gender (1 or 2)
//! bonus = [{ bonus_type = 7, value = 1, is_percent = false }]   # EExternalBonusTypes
//! ```
//!
//! Every changed event is `guessed` and says in `row_basis` where the values come from. The keys of
//! `configuration` are checked by the server when it loads the events (docs/data/event-configuration.md).

use std::path::{Path, PathBuf};

use ro_db::PgPool;
use serde::Deserialize;
use serde_json::{Map, Value};

/// The variable that names the folder.
pub const LOCAL_VALUES_VARIABLE: &str = "RO_LOCAL_VALUES_DIR";
/// The file in it.
pub const EVENT_VALUES_FILE: &str = "event-values.toml";
/// What `row_basis` says of a changed row; appended once.
const BASIS: &str = "; values of the operator's local file (guessed)";

/// Why the local values were not written. Nothing is written then.
#[derive(Debug, thiserror::Error)]
pub enum LocalValuesError {
    /// The folder is named, but the file cannot be read.
    #[error("{}: {error}", .path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// The reason.
        error: std::io::Error,
    },
    /// The file does not have the form of the module documentation.
    #[error("{}: {problem}", .path.display())]
    Format {
        /// The file.
        path: PathBuf,
        /// What is wrong.
        problem: String,
    },
    /// The file names an event the database does not have.
    #[error("no event has the code {0:?}")]
    UnknownEvent(String),
    /// The file names a title the database does not have.
    #[error("the king has no title {0}")]
    UnknownTitle(i16),
    /// The database refused the values.
    #[error("database error: {0}")]
    Db(#[from] sqlx::Error),
}

/// The values of one event.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct EventValues {
    /// `event_definition.code`.
    pub code: String,
    #[serde(default)]
    pub minimum_level: Option<i32>,
    #[serde(default)]
    pub maximum_level: Option<i32>,
    #[serde(default)]
    pub minimum_battle_point: Option<i32>,
    #[serde(default)]
    pub duration_minutes: Option<i32>,
    #[serde(default)]
    pub preparation_minutes: Option<i32>,
    #[serde(default)]
    pub winning_score: Option<i32>,
    /// A JSON object; its keys replace those of the event.
    #[serde(default)]
    pub configuration: Option<String>,
}

/// One bonus of a title (`content.king_title_bonus`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleBonusValues {
    /// `EExternalBonusTypes`.
    pub bonus_type: i32,
    /// Percent points or an amount.
    pub value: i32,
    /// Whether it is a percentage.
    pub is_percent: bool,
}

/// What a title of the king gives and asks for (`content.king_title`).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct TitleValues {
    /// `king_title.title_id`.
    pub title_id: i16,
    /// `ClassType`, 1 to 4.
    #[serde(default)]
    pub required_class: Option<i16>,
    /// `ECharacterGender`, 1 or 2.
    #[serde(default)]
    pub required_gender: Option<i16>,
    /// Its bonuses; those stored before are deleted.
    #[serde(default, rename = "bonus")]
    pub bonuses: Vec<TitleBonusValues>,
}

/// The content of the file.
#[derive(Debug, Clone, Default, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct LocalValues {
    /// One entry per event.
    #[serde(default, rename = "event")]
    pub events: Vec<EventValues>,
    /// One entry per title.
    #[serde(default, rename = "king_title")]
    pub king_titles: Vec<TitleValues>,
}

/// Reads the file of `folder`; without a folder there are no local values.
pub fn read_local_values(folder: Option<&Path>) -> Result<LocalValues, LocalValuesError> {
    let Some(folder) = folder else {
        return Ok(LocalValues::default());
    };
    let path = folder.join(EVENT_VALUES_FILE);
    let text = match std::fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => return Err(LocalValuesError::Read { path, error }),
    };
    parse(&text).map_err(|problem| LocalValuesError::Format { path, problem })
}

fn parse(text: &str) -> Result<LocalValues, String> {
    let values: LocalValues = toml::from_str(text).map_err(|e| e.to_string())?;
    for (index, event) in values.events.iter().enumerate() {
        if values
            .events
            .iter()
            .skip(index + 1)
            .any(|other| other.code == event.code)
        {
            return Err(format!("the event {:?} stands there twice", event.code));
        }
        if let Some(configuration) = &event.configuration {
            serde_json::from_str::<Map<String, Value>>(configuration)
                .map_err(|e| format!("{}: configuration is no JSON object: {e}", event.code))?;
        }
    }
    for (index, title) in values.king_titles.iter().enumerate() {
        if values
            .king_titles
            .iter()
            .skip(index + 1)
            .any(|other| other.title_id == title.title_id)
        {
            return Err(format!("the title {} stands there twice", title.title_id));
        }
    }
    Ok(values)
}

/// Writes the values in one transaction and returns the number of changed events and titles.
pub async fn apply_local_values(
    pool: &PgPool,
    values: &LocalValues,
) -> Result<usize, LocalValuesError> {
    if values.events.is_empty() && values.king_titles.is_empty() {
        return Ok(0);
    }
    let mut tx = pool.begin().await?;
    for event in &values.events {
        let changed = sqlx::query!(
            "UPDATE content.event_definition SET \
                 minimum_level = coalesce($2, minimum_level), \
                 maximum_level = coalesce($3, maximum_level), \
                 minimum_battle_point = coalesce($4, minimum_battle_point), \
                 duration_minutes = coalesce($5, duration_minutes), \
                 preparation_minutes = coalesce($6, preparation_minutes), \
                 winning_score = coalesce($7, winning_score), \
                 configuration = configuration || coalesce($8::text::jsonb, '{}'::jsonb), \
                 row_status = 'guessed', \
                 row_basis = CASE WHEN strpos(row_basis, $9) > 0 THEN row_basis ELSE row_basis || $9 END \
             WHERE code = $1",
            event.code,
            event.minimum_level,
            event.maximum_level,
            event.minimum_battle_point,
            event.duration_minutes,
            event.preparation_minutes,
            event.winning_score,
            event.configuration.as_deref(),
            BASIS,
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if changed == 0 {
            return Err(LocalValuesError::UnknownEvent(event.code.clone()));
        }
    }
    for title in &values.king_titles {
        write_title(&mut tx, title).await?;
    }
    tx.commit().await?;
    Ok(values.events.len() + values.king_titles.len())
}

/// Replaces the conditions and the bonuses of one title.
async fn write_title(
    tx: &mut sqlx::PgConnection,
    title: &TitleValues,
) -> Result<(), LocalValuesError> {
    let changed = sqlx::query!(
        "UPDATE content.king_title SET required_class = $2, required_gender = $3 WHERE title_id = $1",
        title.title_id,
        title.required_class,
        title.required_gender,
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if changed == 0 {
        return Err(LocalValuesError::UnknownTitle(title.title_id));
    }
    sqlx::query!(
        "DELETE FROM content.king_title_bonus WHERE title_id = $1",
        title.title_id
    )
    .execute(&mut *tx)
    .await?;
    for bonus in &title.bonuses {
        sqlx::query!(
            "INSERT INTO content.king_title_bonus (title_id, bonus_type, value, is_percent) \
             VALUES ($1, $2, $3, $4)",
            title.title_id,
            bonus.bonus_type,
            bonus.value,
            bonus.is_percent,
        )
        .execute(&mut *tx)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn without_a_folder_there_are_no_values() {
        assert_eq!(read_local_values(None).unwrap(), LocalValues::default());
    }

    #[test]
    fn a_folder_without_the_file_is_an_error_not_an_empty_list() {
        let folder = tempfile::tempdir().unwrap();
        let error = read_local_values(Some(folder.path())).unwrap_err();
        assert!(matches!(error, LocalValuesError::Read { .. }), "{error}");
    }

    #[test]
    fn the_file_is_read() {
        let folder = tempfile::tempdir().unwrap();
        std::fs::write(
            folder.path().join(EVENT_VALUES_FILE),
            "[[event]]\ncode = \"a\"\nduration_minutes = 45\nconfiguration = '{\"x\": 1}'\n",
        )
        .unwrap();
        let values = read_local_values(Some(folder.path())).unwrap();
        let [event] = values.events.as_slice() else {
            panic!("{values:?}")
        };
        assert_eq!(
            (event.code.as_str(), event.duration_minutes),
            ("a", Some(45))
        );
        assert_eq!(event.configuration.as_deref(), Some("{\"x\": 1}"));
        assert_eq!(event.minimum_level, None);
    }

    #[test]
    fn wrong_files_are_refused() {
        for (text, part) in [
            ("[[event]]\nduration_minutes = 45\n", "code"),
            (
                "[[event]]\ncode = \"a\"\nduration = 45\n",
                "unknown field `duration`",
            ),
            (
                "[[event]]\ncode = \"a\"\n[[event]]\ncode = \"a\"\n",
                "stands there twice",
            ),
            (
                "[[event]]\ncode = \"a\"\nconfiguration = '[1]'\n",
                "no JSON object",
            ),
            (
                "[[king_title]]\ntitle_id = 3\n[[king_title]]\ntitle_id = 3\n",
                "stands there twice",
            ),
            (
                "[[king_title]]\ntitle_id = 3\nbonus = [{ bonus_type = 7, value = 1 }]\n",
                "is_percent",
            ),
        ] {
            let error = parse(text).unwrap_err();
            assert!(error.contains(part), "{text}: {error}");
        }
    }

    /// K220 (4): no data file of the repository holds a source key of the player guide (`RR-` and a
    /// letter) or the address of one of its pages. `tools/guide-rows/check.py` looks further, also at
    /// values; this test runs without Python.
    #[test]
    fn no_tracked_data_file_names_a_guide_source() {
        let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut folders = vec![
            root.join("docs/research/web"),
            root.join("docs/data"),
            root.join("docs/phase-7"),
            root.join("migrations"),
            root.join("catalog"),
        ];
        let mut read = 0;
        let mut found = Vec::new();
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    folders.push(path);
                    continue;
                }
                let is_data = path
                    .extension()
                    .and_then(|e| e.to_str())
                    .is_some_and(|e| ["csv", "json", "jsonl", "toml", "sql"].contains(&e));
                if !is_data {
                    continue;
                }
                read += 1;
                let text = String::from_utf8_lossy(&std::fs::read(&path).unwrap()).into_owned();
                let followed_by_a_letter = |mark: &str| {
                    text.match_indices(mark).any(|(at, _)| {
                        text[at + mark.len()..].starts_with(|c: char| c.is_ascii_lowercase())
                    })
                };
                if followed_by_a_letter("RR-") || followed_by_a_letter("riserehberi.com/") {
                    found.push(path.display().to_string());
                }
            }
        }
        // vacuum guard: the web tables alone are more than 20 files
        assert!(read > 100, "only {read} files read");
        assert!(found.is_empty(), "{found:#?}");
    }
}
