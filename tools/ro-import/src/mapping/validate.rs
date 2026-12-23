//! The static rules for the table and its source blocks; the column rules are in `validate_column`.

use std::collections::{BTreeMap, BTreeSet};

use super::error::MappingError;
use super::model::{
    Column, Duplicates, Ignored, Kind, Mapping, Param, SourceBlock, SourceTable, Status,
    ValueSource,
};
use super::raw::{OneOrMany, RawMapping, RawSource};
use super::validate_column::column;
use super::validate_range::ranges;
use super::validate_reference::references;
use crate::extract::ExtractorRegistry;
use crate::ident::{Schema, TableName};
use crate::paths::check_pattern;
use ro_util::ClientBuild;

/// First character of pseudo-sources; no source key may start with it.
pub(crate) const PSEUDO_PREFIX: char = '$';

/// Tables the import itself writes.
const BOOKKEEPING_TABLES: [&str; 2] = ["import_meta", "build_info"];

/// The table defaults a column or block can override.
pub(super) struct Defaults<'a> {
    pub kind: Kind,
    pub status: Status,
    pub basis: &'a str,
}

/// Parses and checks one mapping file. `stem` is the file name without `.toml`. All broken rules are
/// returned together; a TOML error is returned alone, because nothing else can be checked then.
pub fn parse_mapping(
    stem: &str,
    text: &str,
    registry: &ExtractorRegistry,
) -> Result<Mapping, Vec<MappingError>> {
    let raw: RawMapping =
        toml::from_str(text).map_err(|e| vec![MappingError::Toml(e.to_string())])?;
    let mut errors = Vec::new();

    let target = target(stem, &raw, &mut errors);
    let kind = raw.kind;
    require_text(&raw.basis, || "basis".to_owned(), &mut errors);
    check_elements(&raw, &mut errors);

    let defaults = Defaults {
        kind,
        status: raw.status,
        basis: &raw.basis,
    };
    let columns = columns(raw.column.unwrap_or_default(), &defaults, &mut errors);
    let references = references(raw.reference, &columns, &mut errors);
    let ranges = ranges(raw.range, &columns, &mut errors);
    let (key, sources) = if kind == Kind::Imported {
        let key = raw.key.unwrap_or_default();
        let sources: Vec<SourceBlock> = raw
            .source
            .unwrap_or_default()
            .into_iter()
            .enumerate()
            .filter_map(|(i, s)| source_block(i + 1, s, &defaults, registry, &mut errors))
            .collect();
        check_key(&key, &columns, sources.len(), &mut errors);
        for (i, block) in sources.iter().enumerate() {
            check_block_keys(i + 1, block, &columns, raw.status, &mut errors);
        }
        (key, sources)
    } else {
        (Vec::new(), Vec::new())
    };

    let first_build = raw
        .first_build
        .as_deref()
        .and_then(|value| match ClientBuild::new(value) {
            Ok(build) => Some(build),
            Err(_) => {
                errors.push(MappingError::FirstBuild {
                    value: value.to_owned(),
                });
                None
            }
        });

    match target {
        Some(target) if errors.is_empty() => Ok(Mapping {
            target,
            kind,
            status: raw.status,
            basis: raw.basis,
            origin: raw.origin,
            key,
            duplicates: raw.duplicates.unwrap_or(Duplicates::Error),
            first_build,
            sources,
            columns,
            references,
            ranges,
        }),
        _ => Err(errors),
    }
}

/// Reports an empty or blank text.
pub(super) fn require_text(
    text: &str,
    what: impl FnOnce() -> String,
    errors: &mut Vec<MappingError>,
) {
    if text.trim().is_empty() {
        errors.push(MappingError::Empty { what: what() });
    }
}

/// The effective status and basis of a column or block (`_format.md` section 7).
pub(super) fn effective_status(
    status: Option<Status>,
    basis: Option<String>,
    what: &str,
    defaults: &Defaults<'_>,
    errors: &mut Vec<MappingError>,
) -> (Status, String) {
    if let Some(basis) = &basis {
        require_text(basis, || format!("{what}: basis"), errors);
    } else if status.is_some_and(|s| s != defaults.status) {
        errors.push(MappingError::BasisMissing {
            what: what.to_owned(),
        });
    }
    (
        status.unwrap_or(defaults.status),
        basis.unwrap_or_else(|| defaults.basis.to_owned()),
    )
}

fn target(stem: &str, raw: &RawMapping, errors: &mut Vec<MappingError>) -> Option<TableName> {
    let Some(target) = TableName::parse(&raw.target) else {
        errors.push(MappingError::TargetInvalid {
            target: raw.target.clone(),
        });
        return None;
    };
    if target.table() != stem {
        errors.push(MappingError::TargetNotFileName {
            target: raw.target.clone(),
            stem: stem.to_owned(),
        });
    }
    let wrong_schema = matches!(
        (raw.kind, target.schema()),
        (Kind::Imported | Kind::Registry, Schema::Game) | (Kind::Dynamic, Schema::Content)
    );
    if wrong_schema {
        errors.push(MappingError::KindNotInSchema {
            kind: raw.kind,
            target: raw.target.clone(),
        });
    }
    if target.schema() == Schema::Content && BOOKKEEPING_TABLES.contains(&target.table()) {
        errors.push(MappingError::TargetReserved {
            target: raw.target.clone(),
        });
    }
    Some(target)
}

/// Which top-level elements a kind needs and forbids (`_format.md` section 1).
fn check_elements(raw: &RawMapping, errors: &mut Vec<MappingError>) {
    let kind = raw.kind;
    let required = |element: &str| MappingError::RequiredForKind {
        element: element.to_owned(),
        kind,
    };
    let forbidden = |element: &str| MappingError::NotAllowedForKind {
        element: element.to_owned(),
        kind,
    };
    if raw.column.as_ref().is_none_or(Vec::is_empty) {
        errors.push(required("column"));
    }
    if kind == Kind::Imported {
        if raw.key.as_ref().is_none_or(Vec::is_empty) {
            errors.push(required("key"));
        }
        if raw.source.as_ref().is_none_or(Vec::is_empty) {
            errors.push(required("source"));
        }
        if raw.origin.is_some() {
            errors.push(forbidden("origin"));
        }
    } else {
        match &raw.origin {
            None => errors.push(required("origin")),
            Some(origin) => require_text(origin, || "origin".to_owned(), errors),
        }
        for (present, element) in [
            (raw.key.is_some(), "key"),
            (raw.duplicates.is_some(), "duplicates"),
            (raw.first_build.is_some(), "first_build"),
            (raw.source.is_some(), "source"),
        ] {
            if present {
                errors.push(forbidden(element));
            }
        }
    }
}

fn columns(
    raw: Vec<super::raw::RawColumn>,
    defaults: &Defaults<'_>,
    errors: &mut Vec<MappingError>,
) -> Vec<Column> {
    let mut seen = BTreeSet::new();
    let mut columns = Vec::new();
    for raw_column in raw {
        if !seen.insert(raw_column.target.clone()) {
            errors.push(MappingError::DuplicateColumn {
                target: raw_column.target.clone(),
            });
        }
        columns.extend(column(raw_column, defaults, errors));
    }
    columns
}

fn check_key(key: &[String], columns: &[Column], blocks: usize, errors: &mut Vec<MappingError>) {
    let mut seen = BTreeSet::new();
    for entry in key {
        let entry = entry.clone();
        if !seen.insert(entry.clone()) {
            errors.push(MappingError::KeyRepeated { entry });
            continue;
        }
        match columns.iter().find(|c| c.target == entry) {
            None => errors.push(MappingError::KeyUnknown { entry }),
            Some(c) if matches!(c.value, ValueSource::Const(_)) => {
                errors.push(MappingError::KeyConst { entry });
            }
            Some(c) if c.nullable => errors.push(MappingError::KeyNullable { entry }),
            Some(c) if c.value == ValueSource::Line && blocks > 1 => {
                errors.push(MappingError::LineKeyInSeveralBlocks { entry });
            }
            Some(_) => {}
        }
    }
}

/// Checks everything of a block that does not depend on the columns. `None` if the block has no table.
fn source_block(
    block: usize,
    raw: RawSource,
    defaults: &Defaults<'_>,
    registry: &ExtractorRegistry,
    errors: &mut Vec<MappingError>,
) -> Option<SourceBlock> {
    let what = format!("source block {block}");
    let files = match raw.file {
        OneOrMany::One(file) => vec![file],
        OneOrMany::Many(files) => files,
    };
    if files.is_empty() {
        errors.push(MappingError::FilePattern {
            block,
            pattern: String::new(),
            reason: "the list is empty",
        });
    }
    for pattern in &files {
        if let Err(reason) = check_pattern(pattern) {
            errors.push(MappingError::FilePattern {
                block,
                pattern: pattern.clone(),
                reason,
            });
        }
    }

    let table = match (raw.table, raw.no_table_reason) {
        (Some(name), None) => {
            require_text(&name, || format!("{what}: table"), errors);
            Some(SourceTable::Client(name))
        }
        (None, Some(reason)) => {
            require_text(&reason, || format!("{what}: no_table_reason"), errors);
            Some(SourceTable::None { reason })
        }
        _ => {
            errors.push(MappingError::TableOrReason { block });
            None
        }
    };

    let params = params(
        block,
        raw.extractor.as_deref(),
        raw.params,
        registry,
        errors,
    );
    let (status, basis) = effective_status(raw.status, raw.basis, &what, defaults, errors);

    let ignored = raw
        .ignored
        .into_iter()
        .map(|i| {
            require_text(&i.source, || format!("{what}: ignored source"), errors);
            require_text(
                &i.reason,
                || format!("{what}: ignored {}: reason", i.source),
                errors,
            );
            Ignored {
                source: i.source,
                reason: i.reason,
                may_differ: i.may_differ,
            }
        })
        .collect();

    Some(SourceBlock {
        files,
        table: table?,
        extractor: raw.extractor,
        params,
        status,
        basis,
        absent: raw.absent,
        ignored,
    })
}

fn params(
    block: usize,
    extractor: Option<&str>,
    raw: Option<toml::Table>,
    registry: &ExtractorRegistry,
    errors: &mut Vec<MappingError>,
) -> BTreeMap<String, Param> {
    let mut params = BTreeMap::new();
    let Some(name) = extractor else {
        if raw.is_some() {
            errors.push(MappingError::ParamsWithoutExtractor { block });
        }
        return params;
    };
    let raw = raw.unwrap_or_default();
    let Some(spec) = registry.get(name) else {
        if registry.planned_group(name).is_some() {
            // its parameters are not known yet; they must still be scalars
            for (param, value) in raw {
                if let Some(value) = scalar(value) {
                    params.insert(param, value);
                } else {
                    errors.push(MappingError::ParamNotScalar { block, param });
                }
            }
        } else {
            errors.push(MappingError::UnknownExtractor {
                block,
                name: name.to_owned(),
            });
        }
        return params;
    };
    for param in spec.params {
        if param.required && !raw.contains_key(param.name) {
            errors.push(MappingError::MissingParam {
                block,
                extractor: name.to_owned(),
                param: param.name.to_owned(),
            });
        }
    }
    for (param, value) in raw {
        if !spec.params.iter().any(|p| p.name == param) {
            errors.push(MappingError::UnknownParam {
                block,
                extractor: name.to_owned(),
                param,
            });
            continue;
        }
        match scalar(value) {
            Some(value) => {
                params.insert(param, value);
            }
            None => errors.push(MappingError::ParamNotScalar { block, param }),
        }
    }
    params
}

fn scalar(value: toml::Value) -> Option<Param> {
    match value {
        toml::Value::String(v) => Some(Param::Text(v)),
        toml::Value::Integer(v) => Some(Param::Integer(v)),
        toml::Value::Float(v) => Some(Param::Float(v)),
        toml::Value::Boolean(v) => Some(Param::Boolean(v)),
        _ => None,
    }
}

/// The rules that connect a block with the columns (`_format.md` sections 2 and 3).
fn check_block_keys(
    block: usize,
    source: &SourceBlock,
    columns: &[Column],
    table_status: Status,
    errors: &mut Vec<MappingError>,
) {
    let readers = |key: &str| {
        columns
            .iter()
            .filter(|c| matches!(&c.value, ValueSource::Key { name, .. } if name == key))
            .collect::<Vec<_>>()
    };
    let mut seen = BTreeSet::new();
    let mut listed = |key: &String, errors: &mut Vec<MappingError>| {
        let key = key.clone();
        if key.starts_with(PSEUDO_PREFIX) {
            errors.push(MappingError::ReservedSourceKey { block, key });
            false
        } else if !seen.insert(key.clone()) {
            errors.push(MappingError::KeyListedTwice { block, key });
            false
        } else {
            true
        }
    };
    for ignored in &source.ignored {
        let key = &ignored.source;
        if listed(key, errors) && !readers(key).is_empty() {
            errors.push(MappingError::MappedAndIgnored {
                block,
                key: key.clone(),
            });
        }
    }
    for key in &source.absent {
        if !listed(key, errors) {
            continue;
        }
        let readers = readers(key);
        if readers.is_empty() {
            errors.push(MappingError::AbsentNotMapped {
                block,
                key: key.clone(),
            });
        }
        for column in readers.iter().filter(|c| !c.nullable) {
            errors.push(MappingError::AbsentNotNullable {
                block,
                key: key.clone(),
                column: column.target.clone(),
            });
        }
    }
    if source.status != table_status && !columns.iter().any(|c| c.value == ValueSource::Status) {
        errors.push(MappingError::StatusColumnMissing { block });
    }
}
