//! The rules of `[[range]]` blocks (`_format.md` section 5b).

use super::error::MappingError;
use super::model::{Column, Range, ReferenceCondition};
use super::raw::RawRange;
use super::validate_reference::fitting;
use crate::value::{self, ColumnType};

/// Checks the range blocks of one file against its columns. `range` numbers are 1-based.
pub(super) fn ranges(
    raw: Vec<RawRange>,
    columns: &[Column],
    errors: &mut Vec<MappingError>,
) -> Vec<Range> {
    let mut found: Vec<(usize, Range)> = Vec::new();
    for (index, raw) in raw.into_iter().enumerate() {
        let number = index + 1;
        let before = errors.len();
        let range = range(number, raw, columns, errors);
        if errors.len() > before {
            continue;
        }
        if let Some((first, _)) = found
            .iter()
            .find(|(_, r)| r.column == range.column && r.when == range.when)
        {
            errors.push(MappingError::RangeRepeated {
                range: number,
                first: *first,
            });
            continue;
        }
        found.push((number, range));
    }
    found.into_iter().map(|(_, r)| r).collect()
}

fn range(
    number: usize,
    raw: RawRange,
    columns: &[Column],
    errors: &mut Vec<MappingError>,
) -> Range {
    let mismatch = |reason: String| MappingError::RangeMismatch {
        range: number,
        reason,
    };
    let find = |name: &str, errors: &mut Vec<MappingError>| {
        let found = columns.iter().find(|c| c.target == name);
        if found.is_none() {
            errors.push(MappingError::RangeColumnUnknown {
                range: number,
                column: name.to_owned(),
            });
        }
        found
    };

    let column = find(&raw.column, errors);
    let (mut min, mut max) = (0.0, 0.0);
    if let Some(column) = column {
        if column.ty.is_numeric() {
            for (name, value, slot) in [("min", &raw.min, &mut min), ("max", &raw.max, &mut max)] {
                match bound(value, column.ty) {
                    Some(v) => *slot = v,
                    None => errors.push(mismatch(format!(
                        "`{name}` {value} is not a finite number that fits column `{}` ({})",
                        column.target,
                        column.ty.sql_name()
                    ))),
                }
            }
            if min > max {
                errors.push(mismatch(format!("`min` {min} is above `max` {max}")));
            }
        } else {
            errors.push(mismatch(format!(
                "column `{}` has type {}; a range needs a numeric column",
                column.target,
                column.ty.sql_name()
            )));
        }
    }

    let when = raw.when.and_then(|raw_when| {
        let when_column = find(&raw_when.column, errors)?;
        let equals = fitting(&raw_when.equals, when_column);
        if equals.is_none() {
            errors.push(mismatch(format!(
                "`when.equals` {} does not fit column `{}` ({})",
                raw_when.equals,
                when_column.target,
                when_column.ty.sql_name()
            )));
        }
        Some(ReferenceCondition {
            column: raw_when.column,
            equals: equals?,
        })
    });

    if raw.expected_outliers.is_some_and(|n| n < 0) {
        errors.push(mismatch("`expected_outliers` is negative".to_owned()));
    }

    Range {
        column: raw.column,
        min,
        max,
        when,
        expected_outliers: raw.expected_outliers,
    }
}

/// A bound as a number of the column: an integer column takes an integer in its range, a
/// floating-point column a finite integer or float.
#[expect(
    clippy::cast_precision_loss,
    reason = "bounds are small document values; the report compares in the column type"
)]
fn bound(value: &toml::Value, ty: ColumnType) -> Option<f64> {
    match value {
        toml::Value::Integer(i) if ty.is_integer() => {
            value::integer(&i.to_string(), ty).ok().map(|_| *i as f64)
        }
        toml::Value::Integer(i) => Some(*i as f64),
        toml::Value::Float(f) if !ty.is_integer() && f.is_finite() => Some(*f),
        _ => None,
    }
}
