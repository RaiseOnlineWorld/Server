//! The static rules for one `[[column]]` (`_format.md` sections 5 and 6).

use super::error::MappingError;
use super::model::{Column, Kind, Unit, ValueSource};
use super::raw::{RawColumn, RawConvert};
use super::validate::{Defaults, PSEUDO_PREFIX, effective_status, require_text};
use crate::ident::{Schema, TableName, is_identifier};
use crate::value::{self, Cell, ColumnType, Convert};

/// Checks a column. `None` if it is too broken to be used by the rules of the table.
pub(super) fn column(
    raw: RawColumn,
    defaults: &Defaults<'_>,
    errors: &mut Vec<MappingError>,
) -> Option<Column> {
    let target = raw.target.clone();
    if !is_identifier(&target) {
        errors.push(MappingError::ColumnName {
            target: target.clone(),
        });
    }
    let what = format!("column {target}");
    let ty = ColumnType::parse(&raw.ty)
        .filter(|ty| ty.is_importable() || defaults.kind != Kind::Imported);
    if ty.is_none() {
        errors.push(MappingError::TypeNotAllowed {
            column: target.clone(),
            ty: raw.ty.clone(),
            kind: defaults.kind,
        });
    }

    let (status, basis) = effective_status(raw.status, raw.basis.clone(), &what, defaults, errors);
    if let Some(ty) = ty {
        check_enum(&raw, ty, errors);
        check_unit(&target, raw.unit, ty, errors);
    }
    let (value, id_map) = if defaults.kind == Kind::Imported {
        (imported_value(&raw, ty, errors), id_map(&raw, ty, errors))
    } else {
        (documented_value(&raw, defaults.kind, errors), None)
    };

    Some(Column {
        target,
        ty: ty?,
        value: value?,
        nullable: raw.nullable,
        enum_name: raw.enum_name,
        unit: raw.unit,
        id_map,
        status,
        basis,
        note: raw.note,
    })
}

/// Non-imported kinds only document a column.
fn documented_value(
    raw: &RawColumn,
    kind: Kind,
    errors: &mut Vec<MappingError>,
) -> Option<ValueSource> {
    for (present, key) in [
        (raw.source.is_some(), "source"),
        (raw.constant.is_some(), "const"),
        (raw.null_reason.is_some(), "null_reason"),
        (raw.convert.is_some(), "convert"),
        (raw.id_map.is_some(), "id_map"),
    ] {
        if present {
            errors.push(MappingError::NotAllowedForKind {
                element: format!("column {}: {key}", raw.target),
                kind,
            });
        }
    }
    if let Some(original) = &raw.original {
        require_text(
            original,
            || format!("column {}: original", raw.target),
            errors,
        );
    }
    Some(ValueSource::NotImported {
        original: raw.original.clone(),
    })
}

/// The registry of an `id_map` column (`_format.md` section 5): only with a real `source`, an integer
/// type, no `convert` and no `enum`. Whether it names a registry mapping is checked by `load_mappings`.
fn id_map(
    raw: &RawColumn,
    ty: Option<ColumnType>,
    errors: &mut Vec<MappingError>,
) -> Option<TableName> {
    let name = raw.id_map.as_ref()?;
    let mut mismatch = |reason| {
        errors.push(MappingError::IdMapMismatch {
            column: raw.target.clone(),
            reason,
        });
    };
    let registry = TableName::parse(name).filter(|t| t.schema() == Schema::Content);
    if registry.is_none() {
        mismatch("it must name a table `content.<table>`");
    }
    match &raw.source {
        None => mismatch("only a column with a `source` is looked up"),
        Some(source) if source.starts_with(PSEUDO_PREFIX) => {
            mismatch("a pseudo-source is no registry value");
        }
        Some(_) => {}
    }
    if raw.convert.is_some() {
        mismatch("an id is looked up, never converted");
    }
    if raw.enum_name.is_some() {
        mismatch("an id is no enum value");
    }
    if ty.is_some_and(|ty| !ty.is_integer()) {
        mismatch("the id needs an integer type");
    }
    registry
}

fn imported_value(
    raw: &RawColumn,
    ty: Option<ColumnType>,
    errors: &mut Vec<MappingError>,
) -> Option<ValueSource> {
    let column = || raw.target.clone();
    if raw.original.is_some() {
        errors.push(MappingError::NotAllowedForKind {
            element: format!("column {}: original", raw.target),
            kind: Kind::Imported,
        });
    }
    match (&raw.source, &raw.constant, &raw.null_reason) {
        (Some(source), None, None) => source_value(raw, source, ty?, errors),
        (None, Some(constant), None) => {
            if raw.convert.is_some() {
                errors.push(MappingError::ConvertMismatch {
                    column: column(),
                    reason: "a constant is not converted",
                });
            }
            match constant_cell(constant, ty?) {
                Ok(cell) => Some(ValueSource::Const(cell)),
                Err(reason) => {
                    errors.push(MappingError::ConstMismatch {
                        column: column(),
                        reason,
                    });
                    None
                }
            }
        }
        (None, None, Some(reason)) => {
            require_text(
                reason,
                || format!("column {}: null_reason", raw.target),
                errors,
            );
            if !raw.nullable {
                errors.push(MappingError::NullReasonNotNullable { column: column() });
            }
            if raw.convert.is_some() {
                errors.push(MappingError::ConvertMismatch {
                    column: column(),
                    reason: "a column without a source has nothing to convert",
                });
            }
            Some(ValueSource::AlwaysNull {
                reason: reason.clone(),
            })
        }
        (source, constant, null_reason) => {
            errors.push(MappingError::ValueSourceCount {
                column: column(),
                found: usize::from(source.is_some())
                    + usize::from(constant.is_some())
                    + usize::from(null_reason.is_some()),
            });
            None
        }
    }
}

fn source_value(
    raw: &RawColumn,
    source: &str,
    ty: ColumnType,
    errors: &mut Vec<MappingError>,
) -> Option<ValueSource> {
    let column = || raw.target.clone();
    let convert = match raw.convert {
        None | Some(RawConvert::None) => Convert::None,
        Some(RawConvert::StrToInt) => Convert::StrToInt,
        Some(RawConvert::IntToBool) => Convert::IntToBool,
    };
    let mismatch = match convert {
        Convert::None => None,
        _ if source.starts_with(PSEUDO_PREFIX) => Some("a pseudo-source is not converted"),
        Convert::StrToInt if !ty.is_integer() => Some("str_to_int needs an integer type"),
        Convert::IntToBool if ty != ColumnType::Boolean => Some("int_to_bool needs boolean"),
        Convert::StrToInt | Convert::IntToBool => None,
    };
    if let Some(reason) = mismatch {
        errors.push(MappingError::ConvertMismatch {
            column: column(),
            reason,
        });
    }
    require_text(source, || format!("column {}: source", raw.target), errors);

    let wrong_type = |source_name, needed| MappingError::PseudoSourceType {
        column: column(),
        source_name,
        needed,
    };
    match source {
        "$line" => {
            if !ty.is_integer() {
                errors.push(wrong_type("$line", "smallint, integer or bigint"));
            }
            Some(ValueSource::Line)
        }
        "$status" => {
            if ty != ColumnType::Text {
                errors.push(wrong_type("$status", "text"));
            }
            Some(ValueSource::Status)
        }
        _ if source.starts_with(PSEUDO_PREFIX) => {
            errors.push(MappingError::UnknownPseudoSource {
                column: column(),
                source_name: source.to_owned(),
            });
            None
        }
        _ => Some(ValueSource::Key {
            name: source.to_owned(),
            convert,
        }),
    }
}

fn constant_cell(constant: &toml::Value, ty: ColumnType) -> Result<Cell, String> {
    /// Integers up to this size have an exact `f64`.
    const MAX_EXACT_IN_F64: u64 = 1 << f64::MANTISSA_DIGITS;

    let real_or_double = |x: f64| match ty {
        _ if !x.is_finite() => Err(format!("{x} is not a finite number")),
        ColumnType::Real => value::real(x)
            .map(Cell::Real)
            .ok_or_else(|| format!("{x} cannot be stored as real without loss")),
        _ => Ok(Cell::Double(x)),
    };
    match (ty, constant) {
        (_, toml::Value::Integer(i)) if ty.is_integer() => value::integer(&i.to_string(), ty),
        (ColumnType::Real | ColumnType::DoublePrecision, toml::Value::Float(x)) => {
            real_or_double(*x)
        }
        (ColumnType::Real | ColumnType::DoublePrecision, toml::Value::Integer(i)) => {
            if i.unsigned_abs() > MAX_EXACT_IN_F64 {
                return Err(format!("{i} has no exact floating-point value"));
            }
            #[expect(clippy::cast_precision_loss, reason = "checked above")]
            real_or_double(*i as f64)
        }
        (ColumnType::Boolean, toml::Value::Boolean(b)) => Ok(Cell::Boolean(*b)),
        (ColumnType::Text, toml::Value::String(t)) => value::text(t).map(Cell::Text),
        _ => Err(format!(
            "a {} is not a value for {}",
            constant.type_str(),
            ty.sql_name()
        )),
    }
}

fn check_enum(raw: &RawColumn, ty: ColumnType, errors: &mut Vec<MappingError>) {
    if let Some(name) = &raw.enum_name
        && (name.trim().is_empty() || !ty.is_integer())
    {
        errors.push(MappingError::EnumMismatch {
            column: raw.target.clone(),
        });
    }
}

/// The unit words in a column name and the unit each one stands for (naming standard N-13 to N-15).
/// A name can contain two of them (`percent_bonus_duration_seconds`); then either unit is right.
fn units_in_name(name: &str) -> Vec<(Unit, &'static str)> {
    let mut units = Vec::new();
    if name.split('_').any(|word| word == "percent") {
        units.push((Unit::PercentX1, "percent_x1"));
    }
    for (suffix, unit, text) in [
        ("_basis_points", Unit::BasisPoints, "basis_points"),
        ("_seconds", Unit::Sec, "sec"),
        ("_milliseconds", Unit::Ms, "ms"),
        ("_minutes", Unit::Minutes, "minutes"),
        ("_hours", Unit::Hours, "hours"),
    ] {
        if name.ends_with(suffix) {
            units.push((unit, text));
        }
    }
    units
}

/// The abbreviated unit words the naming standard used before K53, and the word that replaces each:
/// `pct` anywhere in the name, `bp`, `sec` and `ms` as its last word.
fn abbreviated_units(name: &str) -> Vec<(&'static str, &'static str)> {
    let mut found = Vec::new();
    if name.split('_').any(|word| word == "pct") {
        found.push(("pct", "percent"));
    }
    let last = name.rsplit('_').next().unwrap_or(name);
    for (abbreviation, word) in [
        ("bp", "basis_points"),
        ("sec", "seconds"),
        ("ms", "milliseconds"),
    ] {
        if last == abbreviation {
            found.push((abbreviation, word));
        }
    }
    found
}

fn check_unit(name: &str, unit: Option<Unit>, ty: ColumnType, errors: &mut Vec<MappingError>) {
    let abbreviated = abbreviated_units(name);
    if !abbreviated.is_empty() {
        for (abbreviation, word) in abbreviated {
            errors.push(MappingError::UnitAbbreviated {
                column: name.to_owned(),
                abbreviation,
                word,
            });
        }
        return;
    }
    let named = units_in_name(name);
    let Some(unit) = unit else {
        // Only a number has a unit: a flag or text may carry the word (`is_percent`).
        if let Some((_, expected)) = named.first().filter(|_| ty.is_numeric()) {
            errors.push(MappingError::UnitRequired {
                column: name.to_owned(),
                expected,
            });
        }
        return;
    };
    let reason = if named.is_empty() && unit != Unit::Unresolved {
        Some("a known unit must be part of the column name; otherwise only `unresolved` is allowed")
    } else if !named.is_empty() && !named.iter().any(|(u, _)| *u == unit) {
        Some("it does not match the column name")
    } else if matches!(unit, Unit::PercentX1 | Unit::BasisPoints) && !ty.is_integer() {
        Some("percents and basis points are integers")
    } else if !ty.is_numeric() {
        Some("only a number has a unit")
    } else {
        None
    };
    if let Some(reason) = reason {
        errors.push(MappingError::UnitMismatch {
            column: name.to_owned(),
            reason: reason.to_owned(),
        });
    }
}
