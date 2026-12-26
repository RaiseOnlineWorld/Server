//! One value of a content row as an edit names it, and the values a column takes.

use serde_json::{Number, Value};

/// The value of one column of one row.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum CellValue {
    /// SQL NULL: the column has no value.
    Null,
    /// A whole number (smallint, integer, bigint).
    Integer(i64),
    /// A `real`.
    Real(f32),
}

impl CellValue {
    /// The value as the jsonb columns store it; `None` for a real that is not finite.
    pub fn to_json(self) -> Option<Value> {
        match self {
            Self::Null => Some(Value::Null),
            Self::Integer(n) => Some(Value::from(n)),
            Self::Real(x) => Number::from_f64(f64::from(x)).map(Value::Number),
        }
    }

    /// Reads a stored value for a column of `kind`; `None` when it has another type.
    pub fn from_json(kind: ColumnKind, json: &Value) -> Option<Self> {
        if json.is_null() {
            return Some(Self::Null);
        }
        match kind {
            ColumnKind::Integer { .. } | ColumnKind::Codes(_) => json.as_i64().map(Self::Integer),
            ColumnKind::Real { .. } => json.as_f64().map(|x| Self::Real(narrow(x))),
        }
    }
}

/// The `real` a stored number stands for: it was written from an `f32`, so the nearest one is the same.
#[allow(
    clippy::cast_possible_truncation,
    reason = "the column is a real; a stored value was widened from one"
)]
pub(super) fn narrow(value: f64) -> f32 {
    value as f32
}

/// What a column takes.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ColumnKind {
    /// A whole number inside the bounds, both included.
    Integer {
        /// The lowest value.
        minimum: i64,
        /// The highest value.
        maximum: i64,
    },
    /// A finite number inside the bounds, both included.
    Real {
        /// The lowest value.
        minimum: f32,
        /// The highest value.
        maximum: f32,
    },
    /// One of these numbers.
    Codes(&'static [i64]),
}

/// Why a column does not take a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum ValueProblem {
    /// A real for a whole number, or the other way round.
    #[error("the value has the wrong type")]
    WrongType,
    /// Outside the column's bounds, not finite, or none of its codes.
    #[error("the value is outside the column's range")]
    OutOfRange,
    /// NULL for a column that always has a value.
    #[error("the column cannot be empty")]
    Empty,
}

/// One column that an edit may change.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct EditColumn {
    /// Its name in the `content` schema.
    pub name: &'static str,
    /// What it takes.
    pub kind: ColumnKind,
    /// Whether it may be empty.
    pub nullable: bool,
}

impl EditColumn {
    /// Whether the column takes `value`.
    ///
    /// # Errors
    /// [`ValueProblem`].
    pub fn check(&self, value: CellValue) -> Result<(), ValueProblem> {
        let inside = match (self.kind, value) {
            (_, CellValue::Null) if self.nullable => true,
            (_, CellValue::Null) => return Err(ValueProblem::Empty),
            (ColumnKind::Integer { minimum, maximum }, CellValue::Integer(n)) => {
                (minimum..=maximum).contains(&n)
            }
            (ColumnKind::Codes(codes), CellValue::Integer(n)) => codes.contains(&n),
            // A NaN is in no range.
            (ColumnKind::Real { minimum, maximum }, CellValue::Real(x)) => {
                (minimum..=maximum).contains(&x)
            }
            _ => return Err(ValueProblem::WrongType),
        };
        if inside {
            Ok(())
        } else {
            Err(ValueProblem::OutOfRange)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WHOLE: EditColumn = EditColumn {
        name: "whole",
        kind: ColumnKind::Integer {
            minimum: 0,
            maximum: 255,
        },
        nullable: false,
    };
    const REAL: EditColumn = EditColumn {
        name: "real",
        kind: ColumnKind::Real {
            minimum: 0.0,
            maximum: 3600.0,
        },
        nullable: false,
    };

    #[test]
    fn a_column_takes_only_its_type_and_range() {
        for (value, expected) in [
            (CellValue::Integer(0), Ok(())),
            (CellValue::Integer(255), Ok(())),
            (CellValue::Integer(256), Err(ValueProblem::OutOfRange)),
            (CellValue::Integer(-1), Err(ValueProblem::OutOfRange)),
            (CellValue::Real(1.0), Err(ValueProblem::WrongType)),
            (CellValue::Null, Err(ValueProblem::Empty)),
        ] {
            assert_eq!(WHOLE.check(value), expected, "{value:?}");
        }
        for (value, expected) in [
            (CellValue::Real(1.5), Ok(())),
            (CellValue::Real(f32::NAN), Err(ValueProblem::OutOfRange)),
            (
                CellValue::Real(f32::INFINITY),
                Err(ValueProblem::OutOfRange),
            ),
            (CellValue::Integer(1), Err(ValueProblem::WrongType)),
        ] {
            assert_eq!(REAL.check(value), expected, "{value:?}");
        }
        let empty = EditColumn {
            nullable: true,
            ..WHOLE
        };
        assert_eq!(empty.check(CellValue::Null), Ok(()));
        let codes = EditColumn {
            kind: ColumnKind::Codes(&[0, 5]),
            ..WHOLE
        };
        assert_eq!(codes.check(CellValue::Integer(5)), Ok(()));
        assert_eq!(
            codes.check(CellValue::Integer(4)),
            Err(ValueProblem::OutOfRange)
        );
    }

    #[test]
    fn a_stored_value_reads_back_as_it_was() {
        for (kind, value) in [
            (WHOLE.kind, CellValue::Integer(-42)),
            (WHOLE.kind, CellValue::Null),
            (REAL.kind, CellValue::Real(0.1)),
            (REAL.kind, CellValue::Real(2.0)),
        ] {
            let text = value.to_json().unwrap().to_string();
            let json: Value = serde_json::from_str(&text).unwrap();
            assert_eq!(CellValue::from_json(kind, &json), Some(value), "{text}");
        }
        assert_eq!(CellValue::Real(f32::NAN).to_json(), None);
        assert_eq!(
            CellValue::from_json(WHOLE.kind, &Value::from("12")),
            None,
            "a text is no number"
        );
        assert_eq!(CellValue::from_json(WHOLE.kind, &Value::from(1.5)), None);
    }
}
