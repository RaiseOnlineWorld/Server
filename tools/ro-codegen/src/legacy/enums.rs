//! `ro-codegen import-legacy enums`: the enum records of the UE5CEDumper dump to `catalog/enums/`.
//!
//! Every `kind == "enum"` record becomes one [`EnumDef`] with status `verified`. Corrections come
//! from `legacy/enum-fixes.toml`:
//!
//! - **Names in two packages** (`EAudioType` native and as a blueprint enum) both get
//!   `<first package segment>_<Name>` (`RiseOnline_EAudioType`, `UI_EAudioType`); `client_name`
//!   keeps the original.
//! - **Value names** that the dumper truncated (it drops `FName::Number`) are restored from the UHT
//!   tables of the client image; blueprint values (`NewEnumeratorN`) get their display names.
//! - **Values of a later build** (`later_build`): the catalog base follows the served client (K341), whose
//!   object dump added values to an enum that the imported dump of 2026-12-04 lacks (P9-534). They are
//!   appended, `_MAX` moves past them, and the note joins the `source`; the build layers of the older
//!   builds take them away again.
//! - A value name that would be a Rust keyword (`Self`) gets the suffix `Value`; `client_name`
//!   keeps it.
//!
//! Files follow the package: `/Script/RiseOnline/*` goes to `rise/<topic>.toml`, `/Game/*` to
//! `blueprint.toml`, any other module to `engine/<Module>.toml`. Grouping by name prefix is not
//! stable: game enum names share no prefix.

use std::collections::{BTreeMap, HashMap};
use std::path::Path;

use serde::Deserialize;

use super::{ImportSummary, LegacyError, emit, file_name, read, write_files};
use crate::ident::{self, IdentError};
use crate::model::{EnumDef, EnumValue, Meta, Status};

/// The committed corrections.
const FIXES: &str = include_str!("../../legacy/enum-fixes.toml");
const FIXES_NAME: &str = "legacy/enum-fixes.toml";

/// The dump file name starts with the name of the executable; the catalog names the dump itself.
const EXECUTABLE_PREFIX: &str = "RiseOnline-Win64-Shipping-";

/// The result of a conversion: enums by file (relative to `catalog/enums`), sorted by name.
#[derive(Debug, Clone, PartialEq)]
pub struct EnumImport {
    /// Relative file path → the enums of that file.
    pub files: BTreeMap<String, Vec<EnumDef>>,
    /// Enums that could be placed only in `rise/unsorted.toml`.
    pub warnings: Vec<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Fixes {
    #[serde(default)]
    restored: Vec<Restored>,
    #[serde(default)]
    blueprint: Vec<Blueprint>,
    #[serde(default)]
    later_build: Vec<LaterBuild>,
    rise_topics: BTreeMap<String, String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Restored {
    path: String,
    uht_table: String,
    values: Vec<RestoredValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestoredValue {
    value: i64,
    dump_name: String,
    name: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Blueprint {
    path: String,
    assets: Vec<String>,
    values: Vec<BlueprintValue>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BlueprintValue {
    value: i64,
    client_name: String,
    name: String,
}

/// Values a later client build added to an enum of the dump (P9-534).
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaterBuild {
    path: String,
    /// Where the values come from; appended to the enum's `source`.
    note: String,
    /// The added values, without their scope, in their order.
    values: Vec<LaterValue>,
    /// The new value of the enum's `_MAX` entry.
    max: i64,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct LaterValue {
    value: i64,
    name: String,
}

/// One record of the dump; other kinds than `enum` are skipped.
#[derive(Deserialize)]
struct Record {
    kind: String,
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    entries: Option<Vec<Entry>>,
}

#[derive(Deserialize)]
struct Entry {
    name: String,
    value: i64,
}

fn fixes() -> Result<Fixes, LegacyError> {
    toml::from_str(FIXES).map_err(|e| LegacyError::Fixes {
        table: FIXES_NAME,
        message: e.to_string(),
    })
}

/// An enum record with its normalised path (`/Script/Engine/EFoo`).
struct DumpEnum {
    line: usize,
    name: String,
    path: String,
    entries: Vec<Entry>,
}

fn read_dump(dump: &str, file: &str) -> Result<Vec<DumpEnum>, LegacyError> {
    let mut out = Vec::new();
    for (index, line) in dump.lines().enumerate() {
        let line_no = index + 1;
        if line.trim().is_empty() {
            continue;
        }
        let error = |message: String| LegacyError::Source {
            file: file.to_owned(),
            line: line_no,
            message,
        };
        let record: Record = serde_json::from_str(line).map_err(|e| error(e.to_string()))?;
        if record.kind != "enum" {
            continue;
        }
        let (Some(name), Some(path), Some(entries)) = (record.name, record.path, record.entries)
        else {
            return Err(error("enum record without name, path or entries".into()));
        };
        let path = format!("/{}", path.trim_start_matches('/'));
        out.push(DumpEnum {
            line: line_no,
            name,
            path,
            entries,
        });
    }
    Ok(out)
}

/// Converts the dump text. `file` is the dump's file name, used in messages and in `source`.
pub fn convert_enums(dump: &str, file: &str) -> Result<EnumImport, LegacyError> {
    let fixes = fixes()?;
    let records = read_dump(dump, file)?;
    let source = file
        .strip_prefix(EXECUTABLE_PREFIX)
        .unwrap_or(file)
        .to_owned();

    let mut name_count: HashMap<&str, usize> = HashMap::new();
    for r in &records {
        *name_count.entry(r.name.as_str()).or_default() += 1;
    }
    let restored: HashMap<&str, &Restored> = fixes
        .restored
        .iter()
        .map(|r| (r.path.as_str(), r))
        .collect();
    let blueprint: HashMap<&str, &Blueprint> = fixes
        .blueprint
        .iter()
        .map(|b| (b.path.as_str(), b))
        .collect();
    let later_build: HashMap<&str, &LaterBuild> = fixes
        .later_build
        .iter()
        .map(|l| (l.path.as_str(), l))
        .collect();

    let mut files: BTreeMap<String, Vec<EnumDef>> = BTreeMap::new();
    let mut warnings = Vec::new();
    let mut used_paths = Vec::new();
    for r in &records {
        let segments: Vec<&str> = r.path.trim_start_matches('/').split('/').collect();
        let (root, package) = match segments.as_slice() {
            [root, package, ..] => (*root, *package),
            _ => return Err(convert_error(file, r, "path has no package")),
        };
        let duplicated = name_count.get(r.name.as_str()).copied().unwrap_or(0) > 1;
        let (name, client_name) = if duplicated {
            (format!("{package}_{}", r.name), Some(r.name.clone()))
        } else {
            (r.name.clone(), None)
        };
        let relative = match (root, package) {
            ("Script", "RiseOnline") => match fixes.rise_topics.get(&r.name) {
                Some(topic) => format!("rise/{topic}.toml"),
                None => {
                    warnings.push(format!(
                        "{}: no topic in {FIXES_NAME}, written to rise/unsorted.toml",
                        r.path
                    ));
                    "rise/unsorted.toml".to_owned()
                }
            },
            ("Game", _) => "blueprint.toml".to_owned(),
            ("Script", module) => format!("engine/{module}.toml"),
            _ => return Err(convert_error(file, r, "path is neither /Script nor /Game")),
        };

        let mut meta_source = source.clone();
        let mut values: Vec<EnumValue> = r
            .entries
            .iter()
            .map(|e| EnumValue {
                name: e.name.clone(),
                client_name: None,
                value: e.value,
            })
            .collect();
        if let Some(fix) = restored.get(r.path.as_str()) {
            used_paths.push(fix.path.as_str());
            apply_restored(fix, &mut values).map_err(|m| convert_error(file, r, &m))?;
            let names: Vec<&str> = fix.values.iter().map(|v| v.name.as_str()).collect();
            meta_source.push_str(&format!(
                "; value names {} restored from the UHT enum table at {} in the client image (the \
                 dump drops FName numbers)",
                names.join(", "),
                fix.uht_table
            ));
        }
        if root == "Game" {
            let fix = blueprint.get(r.path.as_str()).ok_or_else(|| {
                convert_error(
                    file,
                    r,
                    &format!(
                        "blueprint enum {} has no display names in {FIXES_NAME}",
                        r.name
                    ),
                )
            })?;
            used_paths.push(fix.path.as_str());
            apply_blueprint(fix, &mut values).map_err(|m| convert_error(file, r, &m))?;
            meta_source.push_str(&format!(
                "; value names are the display names of the enum asset ({})",
                fix.assets.join(", ")
            ));
        }
        if let Some(fix) = later_build.get(r.path.as_str()) {
            used_paths.push(fix.path.as_str());
            apply_later_build(fix, &mut values).map_err(|m| convert_error(file, r, &m))?;
            meta_source.push_str("; ");
            meta_source.push_str(&fix.note);
        }
        rename_keywords(&mut values);
        files.entry(relative).or_default().push(EnumDef {
            name,
            client_name,
            underlying: None,
            meta: Meta {
                source: meta_source,
                status: Status::Verified,
                decision: None,
                decision_reason: None,
                merged: None,
            },
            values,
        });
    }

    let stale: Vec<&str> = restored
        .keys()
        .chain(blueprint.keys())
        .chain(later_build.keys())
        .filter(|p| !used_paths.contains(p))
        .copied()
        .collect();
    for path in stale {
        warnings.push(format!("{FIXES_NAME}: {path} is not in the dump"));
    }
    for enums in files.values_mut() {
        enums.sort_by(|a, b| a.name.cmp(&b.name));
    }
    warnings.sort();
    Ok(EnumImport { files, warnings })
}

fn convert_error(file: &str, r: &DumpEnum, message: &str) -> LegacyError {
    LegacyError::Source {
        file: file.to_owned(),
        line: r.line,
        message: format!("{}: {message}", r.path),
    }
}

/// `Scope::Name` → (`Scope::`, `Name`).
fn split_scope(name: &str) -> (&str, &str) {
    match name.rfind("::") {
        Some(i) => name.split_at(i + 2),
        None => ("", name),
    }
}

fn apply_restored(fix: &Restored, values: &mut [EnumValue]) -> Result<(), String> {
    for wanted in &fix.values {
        let value = values
            .iter_mut()
            .find(|v| v.value == wanted.value && split_scope(&v.name).1 == wanted.dump_name)
            .ok_or_else(|| {
                format!(
                    "no value {} named {} to restore; the fix table is stale",
                    wanted.value, wanted.dump_name
                )
            })?;
        let (scope, _) = split_scope(&value.name);
        value.name = format!("{scope}{}", wanted.name);
    }
    Ok(())
}

/// Appends the values of a later build and moves `_MAX` past them. A value the dump already has means
/// the dump is of that build, so the fix is stale and the import stops.
fn apply_later_build(fix: &LaterBuild, values: &mut Vec<EnumValue>) -> Result<(), String> {
    let max_at = values
        .iter()
        .position(|v| split_scope(&v.name).1.ends_with("_MAX"))
        .ok_or_else(|| "no _MAX value to move past the later build's values".to_owned())?;
    let mut max = values.remove(max_at);
    let (scope, _) = split_scope(&max.name);
    let scope = scope.to_owned();
    for wanted in &fix.values {
        if values.iter().any(|v| v.value == wanted.value) {
            return Err(format!(
                "value {} is already in the dump; the later-build fix is stale",
                wanted.value
            ));
        }
        values.push(EnumValue {
            name: format!("{scope}{}", wanted.name),
            client_name: None,
            value: wanted.value,
        });
    }
    if max.value >= fix.max {
        return Err(format!(
            "_MAX is {} in the dump, not below the later build's {}; the fix is stale",
            max.value, fix.max
        ));
    }
    max.value = fix.max;
    values.push(max);
    Ok(())
}

fn apply_blueprint(fix: &Blueprint, values: &mut [EnumValue]) -> Result<(), String> {
    for value in values.iter_mut() {
        let (scope, bare) = split_scope(&value.name);
        match fix.values.iter().find(|w| w.value == value.value) {
            Some(wanted) if wanted.client_name == bare => {
                let renamed = format!("{scope}{}", wanted.name);
                value.client_name = Some(std::mem::replace(&mut value.name, renamed));
            }
            Some(wanted) => {
                return Err(format!(
                    "value {} is {bare} in the dump but {} in the fix table",
                    value.value, wanted.client_name
                ));
            }
            // The editor appends the `_MAX` entry; it has no display name.
            None if bare.ends_with("_MAX") => {}
            None => {
                return Err(format!(
                    "value {} ({bare}) has no display name",
                    value.value
                ));
            }
        }
    }
    Ok(())
}

/// A value whose name becomes a Rust keyword gets the suffix `Value`.
fn rename_keywords(values: &mut [EnumValue]) {
    for value in values.iter_mut() {
        let (scope, bare) = split_scope(&value.name);
        if matches!(ident::camel(bare), Err(IdentError::Keyword(_))) {
            let renamed = format!("{scope}{bare}Value");
            let original = std::mem::replace(&mut value.name, renamed);
            value.client_name.get_or_insert(original);
        }
    }
}

/// Converts the dump at `dump` and writes the files below `out`.
pub fn import_enums(dump: &Path, out: &Path) -> Result<ImportSummary, LegacyError> {
    let file = file_name(dump);
    let import = convert_enums(&read(dump)?, &file)?;
    let header = format!(
        "Generated by `ro-codegen import-legacy enums` from {file} with {FIXES_NAME}.\nMay be \
         maintained by hand; a rerun overwrites the file."
    );
    let texts: BTreeMap<String, String> = import
        .files
        .iter()
        .map(|(path, enums)| (path.clone(), emit::enum_file(&header, enums)))
        .collect();
    let records = import.files.values().map(Vec::len).sum();
    let files = write_files(out, &texts)?;
    let mut warnings = import.warnings;
    warnings.extend(super::stale_files(out, &files)?);
    Ok(ImportSummary {
        files,
        records,
        warnings,
        notes: Vec::new(),
    })
}
