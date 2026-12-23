//! Column types, source values and the exact conversion between them (`_format.md` section 6).
//!
//! A source number is kept as its JSON text until the column type is known, so an integer never passes
//! through a floating-point type.

use std::fmt;

/// A PostgreSQL column type that a mapping may name.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ColumnType {
    SmallInt,
    Integer,
    BigInt,
    Real,
    DoublePrecision,
    Boolean,
    Text,
    /// Not for imported tables.
    Date,
    /// Not for imported tables.
    TimestampTz,
    /// Not for imported tables.
    Uuid,
    /// Not for imported tables.
    Bytea,
    /// Not for imported tables.
    Jsonb,
}

impl ColumnType {
    /// The type named `name` in a mapping file.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "smallint" => Self::SmallInt,
            "integer" => Self::Integer,
            "bigint" => Self::BigInt,
            "real" => Self::Real,
            "double precision" => Self::DoublePrecision,
            "boolean" => Self::Boolean,
            "text" => Self::Text,
            "date" => Self::Date,
            "timestamptz" => Self::TimestampTz,
            "uuid" => Self::Uuid,
            "bytea" => Self::Bytea,
            "jsonb" => Self::Jsonb,
            _ => return None,
        })
    }

    /// The name in SQL, as `format_type()` prints it.
    pub fn sql_name(self) -> &'static str {
        match self {
            Self::SmallInt => "smallint",
            Self::Integer => "integer",
            Self::BigInt => "bigint",
            Self::Real => "real",
            Self::DoublePrecision => "double precision",
            Self::Boolean => "boolean",
            Self::Text => "text",
            Self::Date => "date",
            Self::TimestampTz => "timestamp with time zone",
            Self::Uuid => "uuid",
            Self::Bytea => "bytea",
            Self::Jsonb => "jsonb",
        }
    }

    /// `true` for the types an imported table may use.
    pub fn is_importable(self) -> bool {
        !matches!(
            self,
            Self::Date | Self::TimestampTz | Self::Uuid | Self::Bytea | Self::Jsonb
        )
    }

    /// `true` for the integer types.
    pub fn is_integer(self) -> bool {
        matches!(self, Self::SmallInt | Self::Integer | Self::BigInt)
    }

    /// `true` for integer and floating-point types.
    pub fn is_numeric(self) -> bool {
        self.is_integer() || matches!(self, Self::Real | Self::DoublePrecision)
    }
}

/// A scalar of a source row.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Scalar {
    Null,
    Bool(bool),
    /// The number exactly as written in the JSON text.
    Number(Box<str>),
    Text(String),
}

impl Scalar {
    /// An integer scalar, for extractors that compute a value.
    pub fn integer(value: i64) -> Self {
        Self::Number(value.to_string().into())
    }

    /// A floating-point scalar, for extractors that compute a value. `None` for NaN and infinities,
    /// which JSON does not have. The text always has the form of a float (`3.0`, never `3`).
    pub fn float(value: f64) -> Option<Self> {
        value
            .is_finite()
            .then(|| Self::Number(format!("{value:?}").into()))
    }

    /// The value as it is shown in messages. A long text is shortened.
    pub(crate) fn describe(&self) -> String {
        const SHOWN_CHARS: usize = 60;
        match self {
            Self::Null => "null".to_owned(),
            Self::Bool(b) => b.to_string(),
            Self::Number(n) => format!("number {n}"),
            Self::Text(t) if t.chars().count() > SHOWN_CHARS => {
                let start: String = t.chars().take(SHOWN_CHARS).collect();
                format!("string {start:?}...")
            }
            Self::Text(t) => format!("string {t:?}"),
        }
    }
}

/// How a source value becomes a column value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum Convert {
    #[default]
    None,
    /// A string of decimal digits becomes an integer.
    StrToInt,
    /// The integers 0 and 1 become `false` and `true`.
    IntToBool,
}

/// A value of an imported column.
#[derive(Debug, Clone, PartialEq)]
pub enum Cell {
    Null,
    SmallInt(i16),
    Integer(i32),
    BigInt(i64),
    Real(f32),
    Double(f64),
    Boolean(bool),
    Text(String),
}

impl fmt::Display for Cell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Null => f.write_str("NULL"),
            Self::SmallInt(v) => v.fmt(f),
            Self::Integer(v) => v.fmt(f),
            Self::BigInt(v) => v.fmt(f),
            Self::Real(v) => v.fmt(f),
            Self::Double(v) => v.fmt(f),
            Self::Boolean(v) => v.fmt(f),
            Self::Text(v) => f.write_str(v),
        }
    }
}

/// Converts a scalar. The error is the message of a row error.
pub fn convert(scalar: &Scalar, ty: ColumnType, how: Convert) -> Result<Cell, String> {
    match (how, scalar) {
        (_, Scalar::Null) => Ok(Cell::Null),
        (Convert::StrToInt, Scalar::Text(text)) => {
            let digits = text.strip_prefix('-').unwrap_or(text);
            if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
                return Err(format!(
                    "{} is not a decimal integer (str_to_int)",
                    scalar.describe()
                ));
            }
            integer(text, ty)
        }
        (Convert::StrToInt, _) => Err(format!(
            "expected a string of digits (str_to_int), found {}",
            scalar.describe()
        )),
        (Convert::IntToBool, Scalar::Number(n)) if &**n == "0" => Ok(Cell::Boolean(false)),
        (Convert::IntToBool, Scalar::Number(n)) if &**n == "1" => Ok(Cell::Boolean(true)),
        (Convert::IntToBool, _) => Err(format!(
            "expected 0 or 1 (int_to_bool), found {}",
            scalar.describe()
        )),
        (Convert::None, _) => plain(scalar, ty),
    }
}

fn plain(scalar: &Scalar, ty: ColumnType) -> Result<Cell, String> {
    match (ty, scalar) {
        (ColumnType::SmallInt | ColumnType::Integer | ColumnType::BigInt, Scalar::Number(n)) => {
            if n.contains(['.', 'e', 'E']) {
                return Err(format!(
                    "{n} is a float, {} needs an integer",
                    ty.sql_name()
                ));
            }
            integer(n, ty)
        }
        (ColumnType::Real, Scalar::Number(n)) => real_text(n)?
            .map(Cell::Real)
            .ok_or_else(|| format!("{n} cannot be stored as real without loss")),
        (ColumnType::DoublePrecision, Scalar::Number(n)) => Ok(Cell::Double(float(n)?)),
        (ColumnType::Boolean, Scalar::Bool(b)) => Ok(Cell::Boolean(*b)),
        (ColumnType::Text, Scalar::Text(t)) => text(t).map(Cell::Text),
        _ => Err(format!(
            "expected a value for {}, found {}",
            ty.sql_name(),
            scalar.describe()
        )),
    }
}

/// PostgreSQL cannot store NUL in `text`.
pub(crate) fn text(t: &str) -> Result<String, String> {
    if t.contains('\0') {
        return Err("the string contains a NUL character".to_owned());
    }
    Ok(t.to_owned())
}

/// `digits` matches `-?[0-9]+`.
pub(crate) fn integer(digits: &str, ty: ColumnType) -> Result<Cell, String> {
    let cell = match ty {
        ColumnType::SmallInt => digits.parse().ok().map(Cell::SmallInt),
        ColumnType::Integer => digits.parse().ok().map(Cell::Integer),
        ColumnType::BigInt => digits.parse().ok().map(Cell::BigInt),
        _ => return Err(format!("{} is not an integer type", ty.sql_name())),
    };
    cell.ok_or_else(|| format!("{digits} is out of range for {}", ty.sql_name()))
}

/// The nearest `f64`. Overflow to infinity and underflow of a non-zero number to zero are errors.
fn float(n: &str) -> Result<f64, String> {
    let value: f64 = n.parse().map_err(|_| format!("{n} is not a number"))?;
    let mantissa = n.split(['e', 'E']).next().unwrap_or(n);
    let is_zero = !mantissa.bytes().any(|b| matches!(b, b'1'..=b'9'));
    if !value.is_finite() || (value == 0.0 && !is_zero) {
        return Err(format!("{n} is out of range for double precision"));
    }
    Ok(value)
}

/// `x` as `f32` if nothing is lost: the `f32` equals `x`, or `x` is the shortest decimal that
/// round-trips that `f32`.
pub(crate) fn real(x: f64) -> Option<f32> {
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the result is compared with the input below"
    )]
    let narrow = x as f32;
    if !narrow.is_finite() {
        return None;
    }
    let shortest: f64 = narrow.to_string().parse().ok()?;
    (f64::from(narrow) == x || shortest == x).then_some(narrow)
}

/// The JSON number `n` as `f32` if nothing is lost ([`real`]), or if `n` is one of the shortest
/// decimals of that `f32`: it parses to the same `f32`, has no more significant digits than the
/// shortest form Rust prints, and is one of the two decimals of that length nearest to the `f32`. The
/// last condition matters only for an exact tie (`252.078125` lies exactly between `252.07812` and
/// `252.07813`): a writer that rounds half to even prints the other neighbour than Rust does.
fn real_text(n: &str) -> Result<Option<f32>, String> {
    let x = float(n)?;
    if let Some(value) = real(x) {
        return Ok(Some(value));
    }
    let Ok(narrow) = n.parse::<f32>() else {
        return Ok(None);
    };
    if !narrow.is_finite() {
        return Ok(None);
    }
    let (Some(written), Some(shortest), Some(exact)) = (
        decimal(n),
        decimal(&narrow.to_string()),
        decimal(&exact_decimal(narrow)),
    ) else {
        return Ok(None);
    };
    Ok(is_tie_neighbour(&written, &shortest, &exact).then_some(narrow))
}

/// The exact decimal value of `x` (every `f32` has a finite decimal expansion of at most 149
/// fraction digits).
fn exact_decimal(x: f32) -> String {
    format!("{:.149}", f64::from(x))
}

/// `true` if `written` has the length of `shortest` and is a neighbour of `exact`, which lies exactly
/// half way between two decimals of that length (one more significant digit, a final 5).
fn is_tie_neighbour(
    written: &(bool, String, i32),
    shortest: &(bool, String, i32),
    exact: &(bool, String, i32),
) -> bool {
    let (sign, digits, point) = exact;
    let length = shortest.1.len();
    if written.0 != *sign || written.1.len() > length || digits.len() != length + 1 {
        return false;
    }
    if !digits.ends_with('5') {
        return false;
    }
    let below = digits.get(..length).unwrap_or_default();
    let candidates = [trimmed(below, *point), round_up(below, *point)];
    candidates
        .iter()
        .any(|(d, p)| *d == written.1 && *p == written.2)
}

/// Digits without trailing zeros, with their exponent.
fn trimmed(digits: &str, point: i32) -> (String, i32) {
    (digits.trim_end_matches('0').to_owned(), point)
}

/// The next decimal of the same length above `digits` (`0.<digits> x 10^point`), trimmed.
fn round_up(digits: &str, point: i32) -> (String, i32) {
    let mut bytes = digits.as_bytes().to_vec();
    for b in bytes.iter_mut().rev() {
        if *b == b'9' {
            *b = b'0';
        } else {
            *b = b.saturating_add(1);
            return trimmed(&String::from_utf8_lossy(&bytes), point);
        }
    }
    // every digit was 9: 0.99.. rounds up to 0.1 x 10^(point + 1)
    ("1".to_owned(), point.saturating_add(1))
}

/// A decimal number as sign, significant digits (no leading or trailing zeros) and the exponent `e`
/// of `0.<digits> x 10^e`. `None` if `n` is not a plain decimal (`-12.5`, `1e-3`).
fn decimal(n: &str) -> Option<(bool, String, i32)> {
    let (negative, rest) = match n.strip_prefix('-') {
        Some(rest) => (true, rest),
        None => (false, n),
    };
    let (mantissa, exponent) = match rest.split_once(['e', 'E']) {
        Some((m, e)) => (m, e.parse::<i32>().ok()?),
        None => (rest, 0),
    };
    let (whole, fraction) = mantissa.split_once('.').unwrap_or((mantissa, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let all = format!("{whole}{fraction}");
    let leading = all.len() - all.trim_start_matches('0').len();
    let digits = all.trim_matches('0').to_owned();
    if digits.is_empty() {
        return Some((false, digits, 0));
    }
    let whole_len = i32::try_from(whole.len()).ok()?;
    let leading = i32::try_from(leading).ok()?;
    let point = whole_len.checked_sub(leading)?.checked_add(exponent)?;
    Some((negative, digits, point))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn num(n: &str) -> Scalar {
        Scalar::Number(n.into())
    }

    fn plainly(s: &Scalar, ty: ColumnType) -> Result<Cell, String> {
        convert(s, ty, Convert::None)
    }

    #[test]
    fn integers_are_exact_at_the_limits_of_every_width() {
        assert_eq!(
            plainly(&num("32767"), ColumnType::SmallInt),
            Ok(Cell::SmallInt(i16::MAX))
        );
        assert_eq!(
            plainly(&num("-2147483648"), ColumnType::Integer),
            Ok(Cell::Integer(i32::MIN))
        );
        // 2^63-1 and 2^53+1 have no exact f64.
        assert_eq!(
            plainly(&num("9223372036854775807"), ColumnType::BigInt),
            Ok(Cell::BigInt(i64::MAX))
        );
        assert_eq!(
            plainly(&num("9007199254740993"), ColumnType::BigInt),
            Ok(Cell::BigInt(9_007_199_254_740_993))
        );
        for (n, ty) in [
            ("32768", ColumnType::SmallInt),
            ("-32769", ColumnType::SmallInt),
            ("2147483648", ColumnType::Integer),
            ("9223372036854775808", ColumnType::BigInt),
            ("18446744073709551616", ColumnType::BigInt),
        ] {
            let e = plainly(&num(n), ty).unwrap_err();
            assert!(e.contains("out of range") && e.contains(n), "{e}");
        }
    }

    #[test]
    fn floats_and_strings_are_not_integers() {
        for s in [
            num("3.0"),
            num("1e3"),
            Scalar::Text("3".into()),
            Scalar::Bool(true),
        ] {
            assert!(plainly(&s, ColumnType::Integer).is_err(), "{s:?}");
        }
    }

    #[test]
    fn str_to_int_accepts_only_decimal_digits_in_range() {
        let f = |t: &str, ty| convert(&Scalar::Text(t.into()), ty, Convert::StrToInt);
        assert_eq!(
            f("8787513576", ColumnType::BigInt),
            Ok(Cell::BigInt(8_787_513_576))
        );
        assert_eq!(f("-7", ColumnType::SmallInt), Ok(Cell::SmallInt(-7)));
        for bad in ["", "-", "+5", " 5", "5 ", "1.0", "1_000", "٣", "0x1", "--1"] {
            assert!(f(bad, ColumnType::BigInt).is_err(), "{bad:?}");
        }
        assert!(
            f("8787513576", ColumnType::Integer)
                .unwrap_err()
                .contains("out of range")
        );
        assert!(convert(&num("5"), ColumnType::BigInt, Convert::StrToInt).is_err());
    }

    #[test]
    fn int_to_bool_accepts_only_zero_and_one() {
        let f = |s: &Scalar| convert(s, ColumnType::Boolean, Convert::IntToBool);
        assert_eq!(f(&num("0")), Ok(Cell::Boolean(false)));
        assert_eq!(f(&num("1")), Ok(Cell::Boolean(true)));
        for bad in [num("2"), num("-1"), num("1.0"), Scalar::Bool(true)] {
            assert!(f(&bad).is_err(), "{bad:?}");
        }
        // without the conversion a 0/1 integer is not a boolean
        assert!(plainly(&num("1"), ColumnType::Boolean).is_err());
        assert_eq!(
            plainly(&Scalar::Bool(true), ColumnType::Boolean),
            Ok(Cell::Boolean(true))
        );
    }

    #[test]
    fn real_accepts_exact_values_and_shortest_decimals_only() {
        let f = |n: &str| plainly(&num(n), ColumnType::Real);
        assert_eq!(f("0.5"), Ok(Cell::Real(0.5)));
        assert_eq!(f("5736.9683"), Ok(Cell::Real(5736.9683)));
        // the same f32 written as its exact f64 expansion
        assert_eq!(f("0.10000000149011612"), Ok(Cell::Real(0.1)));
        assert_eq!(f("9.99e-05"), Ok(Cell::Real(9.99e-5)));
        assert_eq!(f("3"), Ok(Cell::Real(3.0)));
        for bad in ["5736.96831", "0.123456789012", "16777217", "1e39", "1e-60"] {
            assert!(f(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn real_accepts_both_shortest_decimals_of_an_exact_tie() {
        let f = |n: &str| plainly(&num(n), ColumnType::Real);
        // 252.078125 lies exactly between 252.07812 and 252.07813: both are shortest decimals of it;
        // Rust prints the second, an exporter that rounds half to even writes the first
        assert_eq!(f("252.07812"), Ok(Cell::Real(252.078_13)));
        assert_eq!(f("252.07813"), Ok(Cell::Real(252.078_13)));
        assert_eq!(f("-252.07812"), Ok(Cell::Real(-252.078_13)));
        assert_eq!(f("2.5207812e2"), Ok(Cell::Real(252.078_13)));
        // (252.078_13 is how Rust writes that f32)
        // the same length and the same f32 (5736.96826171875), but not one of the two nearest
        // decimals of a tie: refused (252.07811 is no such case: it is the shortest form of the f32
        // just below, 252.07811)
        assert!(f("5736.9682").is_err());
        assert_eq!(f("252.07811"), Ok(Cell::Real(252.078_11)));
        // more digits than the shortest form
        assert!(f("252.078124").is_err());
    }

    #[test]
    fn decimals_split_into_significant_digits_and_exponent() {
        assert_eq!(
            decimal("252.07812"),
            Some((false, "25207812".to_owned(), 3))
        );
        assert_eq!(decimal("-0.00120"), Some((true, "12".to_owned(), -2)));
        assert_eq!(decimal("9.99e-05"), Some((false, "999".to_owned(), -4)));
        assert_eq!(decimal("1000"), Some((false, "1".to_owned(), 4)));
        assert_eq!(decimal("0"), Some((false, String::new(), 0)));
        assert_eq!(decimal("1x"), None);
    }

    #[test]
    fn double_precision_rejects_only_what_has_no_finite_value() {
        let f = |n: &str| plainly(&num(n), ColumnType::DoublePrecision);
        assert_eq!(f("0.123456789012"), Ok(Cell::Double(0.123_456_789_012)));
        assert_eq!(f("0"), Ok(Cell::Double(0.0)));
        assert_eq!(f("0e5"), Ok(Cell::Double(0.0)));
        assert!(f("1e400").is_err());
        assert!(f("1e-400").is_err());
    }

    #[test]
    fn text_keeps_empty_strings_and_rejects_nul() {
        assert_eq!(
            plainly(&Scalar::Text(String::new()), ColumnType::Text),
            Ok(Cell::Text(String::new()))
        );
        let e = plainly(&Scalar::Text("a\0b".into()), ColumnType::Text).unwrap_err();
        assert!(e.contains("NUL"), "{e}");
        assert!(plainly(&num("1"), ColumnType::Text).is_err());
    }

    #[test]
    fn computed_scalars_keep_their_kind() {
        assert_eq!(Scalar::integer(-3), num("-3"));
        assert_eq!(Scalar::float(3.0), Some(num("3.0")));
        assert_eq!(Scalar::float(f64::NAN), None);
    }
}
