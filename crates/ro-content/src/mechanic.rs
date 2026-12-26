//! The named constants of the combat mechanics (`content.mechanic_setting`, D-7,
//! `docs/data/tables/mechanic_setting.md`).
//!
//! Every key the code reads is a variant of [`MechanicKey`] with its unit and its valid range; the
//! table holds exactly these keys. The loader refuses a missing key, a key the code does not know, a
//! unit that is not the key's, a whole-number key with a fraction and a value outside the range, so
//! the server never runs on a literal or a silent default (R-PROTO-5). Each value keeps its status
//! (`verified`, `observed`, `guessed`; R-PROTO-10).
//!
//! A task that needs a new constant adds a variant to [`MechanicKey`] (`mechanic/key.rs`, its unit
//! and range in `mechanic/ranges.rs`), a typed key of its unit (`mechanic/typed.rs`) and a seed
//! migration with the value, status and source (`mechanic_setting.md` section 2).

use ro_util::Gold;

use crate::ValueStatus;

mod event;
mod key;
mod ranges;
#[cfg(test)]
mod tests;
mod typed;

pub use event::{EventSettingKey, EventSettings};
pub use key::MechanicKey;
pub use typed::{CmKey, CountKey, FactorKey, GoldKey, MsKey, PercentKey};

/// The unit word of `content.mechanic_setting.unit`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MechanicUnit {
    /// `ms`: a duration in milliseconds, a whole number.
    Milliseconds,
    /// `cm`: a length in centimetres, a whole number.
    Centimetres,
    /// `percent`: a whole percent.
    Percent,
    /// `factor`: a fraction or multiplier.
    Factor,
    /// `count` or NULL: a dimensionless whole number.
    Count,
    /// `gold`: an amount of gold, a whole number.
    Gold,
}

impl MechanicUnit {
    /// Whether a stored `unit` text (NULL as `None`) names this unit; NULL is a dimensionless count
    /// only (`mechanic_setting.md` section 2).
    pub fn matches(self, stored: Option<&str>) -> bool {
        matches!(
            (self, stored),
            (Self::Count, None | Some("count"))
                | (Self::Milliseconds, Some("ms"))
                | (Self::Centimetres, Some("cm"))
                | (Self::Percent, Some("percent"))
                | (Self::Factor, Some("factor"))
                | (Self::Gold, Some("gold"))
        )
    }

    /// Whether the unit holds whole numbers only.
    pub fn is_whole(self) -> bool {
        self != Self::Factor
    }
}

/// A loaded value: the stored number and its status.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MechanicValue {
    /// The stored `value`.
    pub raw: f64,
    /// `status` of the row; a `Guessed` value is listed in the guessed-values register.
    pub status: ValueStatus,
}

/// Why a `content.mechanic_setting` row was refused.
#[derive(Debug, Clone, PartialEq, thiserror::Error)]
pub enum MechanicProblem {
    /// A key of [`MechanicKey`] has no row.
    #[error("the key has no row")]
    Missing,
    /// The row's key is not a [`MechanicKey`].
    #[error("the key is not known to the server")]
    Unknown,
    /// The stored `unit` is not the key's.
    #[error("unit {stored:?} is not the key's unit {expected:?}")]
    WrongUnit {
        /// The stored unit (NULL as `None`).
        stored: Option<String>,
        /// The key's unit.
        expected: MechanicUnit,
    },
    /// The value is not a number, or a whole-number key holds a fraction.
    #[error("value {value} is not a valid number for the key's unit")]
    NotANumber {
        /// The stored value as text.
        value: String,
    },
    /// The value lies outside the key's range.
    #[error("value {value} lies outside {minimum} ..= {maximum}")]
    OutOfRange {
        /// The stored value.
        value: f64,
        /// The lowest valid value.
        minimum: f64,
        /// The highest valid value.
        maximum: f64,
    },
    /// The status text is not a status.
    #[error("status {0:?} is not verified, observed or guessed")]
    Status(String),
}

/// A stored row as the loader reads it: key, value as text, unit, status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MechanicRow {
    /// `setting_key`.
    pub key: String,
    /// `value::text` (exact, as the database prints the numeric).
    pub value: String,
    /// `unit`.
    pub unit: Option<String>,
    /// `status`.
    pub status: String,
}

/// The value of every [`MechanicKey`], all present and valid.
#[derive(Debug, Clone, PartialEq)]
pub struct MechanicSettings {
    values: [MechanicValue; MechanicKey::ALL.len()],
    /// The whole-number form of each value (0 for a factor key).
    whole: [i64; MechanicKey::ALL.len()],
}

impl MechanicSettings {
    /// Checks the rows of `content.mechanic_setting` and builds the settings: the first problem
    /// found, with its key, is the error.
    pub fn from_rows(rows: &[MechanicRow]) -> Result<Self, (String, MechanicProblem)> {
        let mut found: [Option<(MechanicValue, i64)>; MechanicKey::ALL.len()] =
            [None; MechanicKey::ALL.len()];
        for row in rows {
            let key = MechanicKey::parse(&row.key)
                .ok_or_else(|| (row.key.clone(), MechanicProblem::Unknown))?;
            let checked = check_row(key, row).map_err(|problem| (row.key.clone(), problem))?;
            if let Some(slot) = found.get_mut(key.index()) {
                *slot = Some(checked);
            }
        }
        let mut values = [MechanicValue {
            raw: 0.0,
            status: ValueStatus::Guessed,
        }; MechanicKey::ALL.len()];
        let mut whole = [0; MechanicKey::ALL.len()];
        for key in MechanicKey::ALL {
            let (value, number) = found
                .get(key.index())
                .copied()
                .flatten()
                .ok_or_else(|| (key.name().to_owned(), MechanicProblem::Missing))?;
            if let (Some(v), Some(w)) = (values.get_mut(key.index()), whole.get_mut(key.index())) {
                *v = value;
                *w = number;
            }
        }
        Ok(Self { values, whole })
    }

    /// The value of `key` and its status.
    pub fn get(&self, key: MechanicKey) -> MechanicValue {
        self.values
            .get(key.index())
            .copied()
            // The array has one entry per key (`MechanicKey::index` covers `ALL`).
            .unwrap_or(MechanicValue {
                raw: 0.0,
                status: ValueStatus::Guessed,
            })
    }

    fn whole(&self, key: MechanicKey) -> i64 {
        self.whole.get(key.index()).copied().unwrap_or(0)
    }

    /// A duration key in milliseconds.
    pub fn ms(&self, key: MsKey) -> u32 {
        // The range check of the load keeps every millisecond key inside u32.
        u32::try_from(self.whole(key.into())).unwrap_or(u32::MAX)
    }

    /// A whole-number key.
    pub fn count(&self, key: CountKey) -> i64 {
        self.whole(key.into())
    }

    /// A gold key.
    pub fn gold(&self, key: GoldKey) -> Gold {
        Gold(self.whole(key.into()))
    }

    /// A percent key.
    pub fn percent(&self, key: PercentKey) -> u32 {
        // The range check of the load keeps every percent key inside 0 ..= 1000.
        u32::try_from(self.whole(key.into())).unwrap_or(u32::MAX)
    }

    /// A centimetre key.
    pub fn cm(&self, key: CmKey) -> u32 {
        // The range check of the load keeps every centimetre key inside u32.
        u32::try_from(self.whole(key.into())).unwrap_or(u32::MAX)
    }

    /// A factor key.
    pub fn factor(&self, key: FactorKey) -> f64 {
        self.get(key.into()).raw
    }

    /// The carried-gold cap (`GoldCarryCap`).
    pub fn gold_carry_cap(&self) -> Gold {
        self.gold(GoldKey::GoldCarryCap)
    }

    /// Number of keys (always every key of [`MechanicKey::ALL`]).
    pub fn len(&self) -> usize {
        self.values.len()
    }

    /// Always `false`: the settings hold every key.
    pub fn is_empty(&self) -> bool {
        self.values.is_empty()
    }
}

/// Checks one row of `key`: unit, number, whole-number rule, range, status.
fn check_row(key: MechanicKey, row: &MechanicRow) -> Result<(MechanicValue, i64), MechanicProblem> {
    let unit = key.unit();
    if !unit.matches(row.unit.as_deref()) {
        return Err(MechanicProblem::WrongUnit {
            stored: row.unit.clone(),
            expected: unit,
        });
    }
    let not_a_number = || MechanicProblem::NotANumber {
        value: row.value.clone(),
    };
    let raw: f64 = row.value.trim().parse().map_err(|_| not_a_number())?;
    if !raw.is_finite() {
        return Err(not_a_number());
    }
    let (minimum, maximum) = key.range();
    if raw < minimum || raw > maximum {
        return Err(MechanicProblem::OutOfRange {
            value: raw,
            minimum,
            maximum,
        });
    }
    let whole = if unit.is_whole() {
        whole_number(&row.value).ok_or_else(not_a_number)?
    } else {
        0
    };
    let status = ValueStatus::parse(&row.status)
        .ok_or_else(|| MechanicProblem::Status(row.status.clone()))?;
    Ok((MechanicValue { raw, status }, whole))
}

/// The whole number of a row whose unit is `unit`, inside `minimum ..= maximum`; its status is checked too.
fn parse_whole(
    row: &MechanicRow,
    unit: MechanicUnit,
    minimum: i64,
    maximum: i64,
) -> Result<i64, MechanicProblem> {
    if !unit.matches(row.unit.as_deref()) {
        return Err(MechanicProblem::WrongUnit {
            stored: row.unit.clone(),
            expected: unit,
        });
    }
    let value = whole_number(&row.value).ok_or_else(|| MechanicProblem::NotANumber {
        value: row.value.clone(),
    })?;
    if !(minimum..=maximum).contains(&value) {
        // Bounds far below 2^53: exact in f64.
        return Err(MechanicProblem::OutOfRange {
            value: value as f64,
            minimum: minimum as f64,
            maximum: maximum as f64,
        });
    }
    ValueStatus::parse(&row.status).ok_or_else(|| MechanicProblem::Status(row.status.clone()))?;
    Ok(value)
}

/// The whole number a numeric text holds (`3000`, `2100000000.000`), exactly; `None` for a fraction
/// or a text that is not a number.
fn whole_number(text: &str) -> Option<i64> {
    let text = text.trim();
    let (integer, fraction) = text.split_once('.').unwrap_or((text, ""));
    if !fraction.chars().all(|c| c == '0') {
        return None;
    }
    integer.parse().ok()
}
