//! The quest paths of a build (`quest_map.md` section 4, "Input"): the object paths of the Quest
//! assets, read through the extractor `quest_asset` (part `quest`), and `AssetPath` of every
//! `QUEST_MANAGER` row.

use std::collections::BTreeMap;
use std::sync::Arc;

use crate::error::ImportError;
use crate::extract::ExtractorRegistry;
use crate::json::{self, Field};
use crate::mapping::Param;
use crate::snapshot::{FileEntry, ManifestLines, Snapshot};
use crate::value::Scalar;

/// The quest assets of the paks.
pub(crate) const QUEST_ASSETS: &str = "data/quests/pak_quest_assets.jsonl";
/// The quest registrations of the client RAM.
pub(crate) const QUEST_MANAGER: &str = "dump_ram_QUEST_MANAGER.jsonl";

/// What the registry copies from a quest asset, and what its report needs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Asset {
    pub name: String,
    pub quest_hash: i32,
    pub quest_nation: i16,
    pub is_account_quest: bool,
    /// Object path of `LockQuest`.
    pub lock_path: Option<String>,
}

/// P: every quest path of the build; `None` for a path that only a registration names.
pub(crate) type BuildPaths = BTreeMap<String, Option<Asset>>;

/// Reads P from the two input files of the step.
pub(crate) fn read(
    snapshot: &Snapshot,
    files: &[FileEntry],
    extractors: &ExtractorRegistry,
) -> Result<BuildPaths, ImportError> {
    let file = |name: &str| {
        files
            .iter()
            .find(|f| f.path == name)
            .ok_or_else(|| super::problem(format!("the step needs the input file `{name}`")))
    };
    let mut paths = BuildPaths::new();
    read_assets(snapshot, file(QUEST_ASSETS)?, extractors, &mut paths)?;
    read_registrations(snapshot, file(QUEST_MANAGER)?, &mut paths)?;
    Ok(paths)
}

fn read_assets(
    snapshot: &Snapshot,
    file: &FileEntry,
    extractors: &ExtractorRegistry,
    paths: &mut BuildPaths,
) -> Result<(), ImportError> {
    let extractor = extractors.get("quest_asset").ok_or_else(|| {
        super::problem("the extractor `quest_asset` is not registered".to_owned())
    })?;
    let params = BTreeMap::from([("part".to_owned(), Param::Text("quest".to_owned()))]);
    extractor.extract(snapshot, std::slice::from_ref(file), &params, &mut |row| {
        let field = |name: &str| {
            row.fields
                .iter()
                .find(|(key, _)| key == name)
                .and_then(|(_, value)| match value {
                    Field::Scalar(scalar) => Some(scalar),
                    Field::Nested(_) => None,
                })
                .ok_or_else(|| super::problem(format!("a quest row has no scalar `{name}`")))
        };
        let text = |name: &str| match field(name)? {
            Scalar::Text(text) => Ok(text.clone()),
            other => Err(super::problem(format!(
                "`{name}` is {other:?}, not a string"
            ))),
        };
        let number = |name: &str| match field(name)? {
            Scalar::Number(text) => text
                .parse::<i64>()
                .map_err(|e| super::problem(format!("`{name}` = {text}: {e}"))),
            other => Err(super::problem(format!(
                "`{name}` is {other:?}, not a number"
            ))),
        };
        let quest_hash = i32::try_from(number("QuestHash")?)
            .map_err(|e| super::problem(format!("QuestHash: {e}")))?;
        let quest_nation = i16::try_from(number("QuestNation")?)
            .map_err(|e| super::problem(format!("QuestNation: {e}")))?;
        let is_account_quest = match field("IsAccountQuest")? {
            Scalar::Bool(value) => *value,
            other => return Err(super::problem(format!("IsAccountQuest is {other:?}"))),
        };
        let lock_path = match field("LockQuest")? {
            Scalar::Null => None,
            Scalar::Text(path) => Some(path.clone()),
            other => return Err(super::problem(format!("LockQuest is {other:?}"))),
        };
        let asset = Asset {
            name: text("Name")?,
            quest_hash,
            quest_nation,
            is_account_quest,
            lock_path,
        };
        let path = text("AssetPath")?;
        if paths.insert(path.clone(), Some(asset)).is_some() {
            return Err(super::problem(format!(
                "two quest assets have the path `{path}`"
            )));
        }
        Ok(())
    })?;
    Ok(())
}

fn read_registrations(
    snapshot: &Snapshot,
    file: &FileEntry,
    paths: &mut BuildPaths,
) -> Result<(), ImportError> {
    let name: Arc<str> = file.path.as_str().into();
    let mut lines = ManifestLines::open(snapshot, file)?;
    let mut text = Vec::new();
    for line in 1.. {
        if !lines.next_line(&mut text)? {
            break;
        }
        let row_error = |path: &str, msg: String| ImportError::Row {
            file: name.to_string(),
            line,
            location: None,
            path: path.to_owned(),
            msg,
        };
        let fields = json::parse_object(&text).map_err(|e| row_error(&e.path, e.msg))?;
        match fields.into_iter().find(|(key, _)| key == "AssetPath") {
            Some((_, Field::Scalar(Scalar::Text(path)))) => {
                paths.entry(path).or_insert(None);
            }
            _ => return Err(row_error("AssetPath", "expected a string".to_owned())),
        }
    }
    Ok(())
}
