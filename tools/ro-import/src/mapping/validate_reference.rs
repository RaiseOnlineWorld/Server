//! The rules of `[[reference]]` blocks (`_format.md` section 5a): within one file, and across the
//! directory for `check-mappings`.

use super::error::{MappingError, MappingProblem};
use super::model::{
    Column, Mapping, Reference, ReferenceCondition, ReferenceTarget, ReferenceValue, ValueSource,
};
use super::raw::RawReference;
use crate::ident::{TableName, is_identifier};
use crate::value::{self, ColumnType};

/// Checks the reference blocks of one file against its columns. `reference` numbers are 1-based.
pub(super) fn references(
    raw: Vec<RawReference>,
    columns: &[Column],
    errors: &mut Vec<MappingError>,
) -> Vec<Reference> {
    let mut found: Vec<(usize, Reference)> = Vec::new();
    for (index, raw) in raw.into_iter().enumerate() {
        let number = index + 1;
        let before = errors.len();
        let reference = reference(number, raw, columns, errors);
        if errors.len() > before {
            continue;
        }
        if let Some((first, _)) = found.iter().find(|(_, r)| {
            r.from == reference.from && r.to == reference.to && r.when == reference.when
        }) {
            errors.push(MappingError::ReferenceRepeated {
                reference: number,
                first: *first,
            });
            continue;
        }
        found.push((number, reference));
    }
    found.into_iter().map(|(_, r)| r).collect()
}

fn reference(
    number: usize,
    raw: RawReference,
    columns: &[Column],
    errors: &mut Vec<MappingError>,
) -> Reference {
    let mismatch = |reason: String| MappingError::ReferenceMismatch {
        reference: number,
        reason,
    };
    let column_of = |name: &str, errors: &mut Vec<MappingError>| {
        let found = columns.iter().find(|c| c.target == name);
        if found.is_none() {
            errors.push(MappingError::ReferenceColumnUnknown {
                reference: number,
                column: name.to_owned(),
            });
        }
        found
    };

    let from = raw.from.into_vec();
    if from.is_empty() {
        errors.push(mismatch("`from` is empty".to_owned()));
    }
    let mut from_columns = Vec::new();
    for (i, name) in from.iter().enumerate() {
        if from[..i].contains(name) {
            errors.push(mismatch(format!(
                "column `{name}` is listed twice in `from`"
            )));
            continue;
        }
        if let Some(column) = column_of(name, errors) {
            if column.ty.is_integer() || column.ty == ColumnType::Text {
                from_columns.push(column);
            } else {
                errors.push(mismatch(format!(
                    "column `{name}` has type {}; a reference needs an integer or text column",
                    column.ty.sql_name()
                )));
            }
        }
    }

    let to_texts = raw.to.into_vec();
    if to_texts.is_empty() {
        errors.push(mismatch("`to` is empty".to_owned()));
    }
    let mut to = Vec::new();
    for text in to_texts {
        match parse_target(&text) {
            None => errors.push(MappingError::ReferenceTarget {
                reference: number,
                to: text,
            }),
            Some(target) if !from.is_empty() && target.columns.len() != from.len() => {
                errors.push(mismatch(format!(
                    "`{text}` has {} column(s), `from` has {}",
                    target.columns.len(),
                    from.len()
                )));
            }
            Some(target) => to.push(target),
        }
    }

    let mut none_values = Vec::new();
    if let Some(raw_none) = raw.none_value {
        let values = match raw_none {
            toml::Value::Array(values) => values,
            single => vec![single],
        };
        if values.is_empty() {
            errors.push(mismatch("`none_value` is an empty list".to_owned()));
        } else if from.len() != 1 {
            errors.push(mismatch(
                "`none_value` needs exactly one `from` column".to_owned(),
            ));
        } else if let [column] = from_columns.as_slice() {
            for value in values {
                match fitting(&value, column) {
                    None => errors.push(mismatch(format!(
                        "`none_value` {value} does not fit column `{}` ({})",
                        column.target,
                        column.ty.sql_name()
                    ))),
                    Some(fit) if none_values.contains(&fit) => {
                        errors.push(mismatch(format!("`none_value` {value} is listed twice")));
                    }
                    Some(fit) => none_values.push(fit),
                }
            }
        }
    }

    let when = raw.when.and_then(|raw_when| {
        let column = column_of(&raw_when.column, errors)?;
        let equals = fitting(&raw_when.equals, column);
        if equals.is_none() {
            errors.push(mismatch(format!(
                "`when.equals` {} does not fit column `{}` ({})",
                raw_when.equals,
                column.target,
                column.ty.sql_name()
            )));
        }
        Some(ReferenceCondition {
            column: raw_when.column,
            equals: equals?,
        })
    });

    if raw.expected_violations.is_some_and(|n| n < 0) {
        errors.push(mismatch("`expected_violations` is negative".to_owned()));
    }

    Reference {
        from,
        to,
        none_values,
        when,
        expected_violations: raw.expected_violations,
    }
}

/// `content.<table>(<column>, ...)` or `game.<table>(...)`; spaces are allowed around column names.
pub(crate) fn parse_target(text: &str) -> Option<ReferenceTarget> {
    let (table, rest) = text.split_once('(')?;
    let inner = rest.strip_suffix(')')?;
    let table = TableName::parse(table)?;
    let columns: Vec<String> = inner.split(',').map(|c| c.trim().to_owned()).collect();
    columns
        .iter()
        .all(|c| is_identifier(c))
        .then_some(ReferenceTarget { table, columns })
}

/// The value as a value of `column`, if it fits its type and range.
pub(super) fn fitting(value: &toml::Value, column: &Column) -> Option<ReferenceValue> {
    match (column.ty, value) {
        (ty, toml::Value::Integer(i)) if ty.is_integer() => value::integer(&i.to_string(), ty)
            .ok()
            .map(|_| ReferenceValue::Integer(*i)),
        (ColumnType::Text, toml::Value::String(t)) => value::text(t).ok().map(ReferenceValue::Text),
        (ColumnType::Boolean, toml::Value::Boolean(b)) => Some(ReferenceValue::Boolean(*b)),
        _ => None,
    }
}

/// `true` if a column of type `a` can refer to one of type `b`: the same type, or two integer types.
pub(crate) fn comparable(a: ColumnType, b: ColumnType) -> bool {
    a == b || (a.is_integer() && b.is_integer())
}

/// Every reference target must be a mapping of the directory, with columns of comparable types that
/// are not `$line` (`_format.md` section 8, rule 11). Only `check-mappings` applies it: an import or a
/// report may be given part of the directory, and the report checks the real tables.
pub(crate) fn reference_targets(mappings: &[Mapping]) -> Vec<MappingProblem> {
    let mut problems = Vec::new();
    for mapping in mappings {
        let file = format!("{}.toml", mapping.target.table());
        for (index, reference) in mapping.references.iter().enumerate() {
            let number = index + 1;
            for target in &reference.to {
                let mut push = |error| {
                    problems.push(MappingProblem {
                        file: file.clone(),
                        error,
                    });
                };
                let Some(target_mapping) = mappings.iter().find(|m| m.target == target.table)
                else {
                    push(MappingError::ReferenceTargetUnknown {
                        reference: number,
                        target: target.table.to_string(),
                    });
                    continue;
                };
                for (from, to) in reference.from.iter().zip(&target.columns) {
                    let reason = match (
                        mapping.columns.iter().find(|c| c.target == *from),
                        target_mapping.columns.iter().find(|c| c.target == *to),
                    ) {
                        (_, None) => format!("it has no column `{to}`"),
                        (_, Some(t)) if t.value == ValueSource::Line => {
                            format!("column `{to}` is `$line`, whose numbers are not stable")
                        }
                        (Some(f), Some(t)) if !comparable(f.ty, t.ty) => format!(
                            "column `{to}` is {}, column `{from}` is {}",
                            t.ty.sql_name(),
                            f.ty.sql_name()
                        ),
                        _ => continue,
                    };
                    push(MappingError::ReferenceTargetColumn {
                        reference: number,
                        target: target.table.to_string(),
                        reason,
                    });
                }
            }
        }
    }
    problems
}
