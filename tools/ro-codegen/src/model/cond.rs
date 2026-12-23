//! The condition language of TCP layouts.
//!
//! ```text
//! cond       = all { "||" all }
//! all        = comparison { "&&" comparison }
//! comparison = field op integer
//! op         = "==" | "!=" | "<" | "<=" | ">" | ">=" | "&"
//! field      = ( letter | "_" ) { letter | digit | "_" }
//! integer    = [ "-" ] ( decimal | "0x" hex )
//! ```
//!
//! `field & mask` is true when at least one bit of the mask is set. `&&` binds tighter than `||`,
//! there are no parentheses. `field` names a field that was decoded earlier, in the same field list
//! or in an enclosing one; the innermost match wins. If that field has a condition itself, it can be
//! absent, so the condition of the user must repeat it: `has_target == 1 && target_kind == 2`. The
//! condition of an enclosing struct or array counts as repeated.

use std::fmt;

use serde::{Deserialize, Serialize};

/// A parsed condition: true when any of the groups holds; a group holds when all its comparisons
/// do. Neither list is ever empty after parsing.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct Cond {
    /// The groups joined with `||`, each a list of comparisons joined with `&&`.
    pub any_of: Vec<Vec<Comparison>>,
}

/// One comparison of a field with a constant.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Comparison {
    /// Name of the field.
    pub field: String,
    /// The operator.
    pub op: CmpOp,
    /// The constant on the right-hand side.
    pub value: i64,
}

/// Comparison operator.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[expect(missing_docs, reason = "the names say it, except for AnyBit")]
pub enum CmpOp {
    Eq,
    Ne,
    Lt,
    Le,
    Gt,
    Ge,
    /// `&`: at least one bit of the mask is set.
    AnyBit,
}

/// A condition that does not follow the grammar.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("`{0}` is not a comparison of the form `field op integer` (op: == != < <= > >= &)")]
pub struct CondError(String);

/// Longer operators come first, so that `<=` is not read as `<`.
const OPS: [(&str, CmpOp); 7] = [
    ("==", CmpOp::Eq),
    ("!=", CmpOp::Ne),
    ("<=", CmpOp::Le),
    (">=", CmpOp::Ge),
    ("<", CmpOp::Lt),
    (">", CmpOp::Gt),
    ("&", CmpOp::AnyBit),
];

impl Cond {
    /// Parses the grammar of this module.
    pub fn parse(text: &str) -> Result<Self, CondError> {
        let any_of = text
            .split("||")
            .map(|all| all.split("&&").map(Comparison::parse).collect())
            .collect::<Result<_, _>>()?;
        Ok(Self { any_of })
    }

    /// Whether the condition holds when every field in it has the value `value`. Meant for
    /// conditions on a single field.
    pub fn holds_for(&self, value: i64) -> bool {
        self.any_of
            .iter()
            .any(|all| all.iter().all(|c| c.holds_for(value)))
    }

    /// Whether this condition can only be true when `other` is true too, judged by the text: every
    /// `||` group contains all comparisons of some group of `other`.
    pub fn implies(&self, other: &Self) -> bool {
        self.any_of.iter().all(|all| {
            let mut groups = other.any_of.iter();
            groups.any(|group| group.iter().all(|c| all.contains(c)))
        })
    }

    /// All comparisons, in source order.
    pub fn comparisons(&self) -> impl Iterator<Item = &Comparison> {
        self.any_of.iter().flatten()
    }
}

impl Comparison {
    fn holds_for(&self, value: i64) -> bool {
        match self.op {
            CmpOp::Eq => value == self.value,
            CmpOp::Ne => value != self.value,
            CmpOp::Lt => value < self.value,
            CmpOp::Le => value <= self.value,
            CmpOp::Gt => value > self.value,
            CmpOp::Ge => value >= self.value,
            CmpOp::AnyBit => value & self.value != 0,
        }
    }

    fn parse(text: &str) -> Result<Self, CondError> {
        let error = || CondError(text.trim().to_owned());
        let (field, op, value) = OPS
            .iter()
            .find_map(|(token, op)| {
                text.split_once(token)
                    .map(|(l, r)| (l.trim(), *op, r.trim()))
            })
            .ok_or_else(error)?;
        if !is_identifier(field) {
            return Err(error());
        }
        Ok(Self {
            field: field.to_owned(),
            op,
            value: parse_int(value).ok_or_else(error)?,
        })
    }
}

/// `[A-Za-z_][A-Za-z0-9_]*`
pub(crate) fn is_identifier(s: &str) -> bool {
    !s.starts_with(|c: char| c.is_ascii_digit())
        && !s.is_empty()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

fn parse_int(text: &str) -> Option<i64> {
    let (sign, digits) = match text.strip_prefix('-') {
        Some(rest) => ("-", rest),
        None => ("", text),
    };
    let (radix, digits) = match digits.strip_prefix("0x") {
        Some(hex) => (16, hex),
        None => (10, digits),
    };
    // from_str_radix would also accept a second sign.
    if !digits.bytes().all(|b| b.is_ascii_hexdigit()) {
        return None;
    }
    i64::from_str_radix(&format!("{sign}{digits}"), radix).ok()
}

impl fmt::Display for Cond {
    /// The canonical text: single spaces, masks in hex, everything else in decimal.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (i, all) in self.any_of.iter().enumerate() {
            f.write_str(if i == 0 { "" } else { " || " })?;
            for (j, c) in all.iter().enumerate() {
                f.write_str(if j == 0 { "" } else { " && " })?;
                let op = OPS.iter().find(|(_, op)| *op == c.op).map_or("", |o| o.0);
                write!(f, "{} {op} ", c.field)?;
                if c.op == CmpOp::AnyBit && c.value >= 0 {
                    write!(f, "{:#04x}", c.value)?;
                } else {
                    write!(f, "{}", c.value)?;
                }
            }
        }
        Ok(())
    }
}

impl TryFrom<String> for Cond {
    type Error = CondError;

    fn try_from(s: String) -> Result<Self, Self::Error> {
        Self::parse(&s)
    }
}

impl From<Cond> for String {
    fn from(c: Cond) -> Self {
        c.to_string()
    }
}

super::string_schema!(
    Cond,
    "`field op integer`, joined with `&&` and `||` (`&&` binds tighter). op: == != < <= > >= and & \
     (at least one bit of the mask is set). `field` is an earlier field of the same or an enclosing \
     field list."
);

#[cfg(test)]
mod tests {
    use super::*;

    fn cmp(field: &str, op: CmpOp, value: i64) -> Comparison {
        Comparison {
            field: field.into(),
            op,
            value,
        }
    }

    #[test]
    fn parses_every_operator() {
        for (text, op, value) in [
            ("a == 1", CmpOp::Eq, 1),
            ("a != -1", CmpOp::Ne, -1),
            ("a < 2", CmpOp::Lt, 2),
            ("a<=2", CmpOp::Le, 2),
            ("a > 0x10", CmpOp::Gt, 16),
            ("a >= 3", CmpOp::Ge, 3),
            (" a & 0x20 ", CmpOp::AnyBit, 32),
        ] {
            let parsed = Cond::parse(text).unwrap();
            assert_eq!(parsed.any_of, [[cmp("a", op, value)]], "{text}");
        }
    }

    #[test]
    fn and_binds_tighter_than_or() {
        let c = Cond::parse("a == 0 || b == 1 && c & 0x02").unwrap();
        assert_eq!(
            c.any_of,
            [
                vec![cmp("a", CmpOp::Eq, 0)],
                vec![cmp("b", CmpOp::Eq, 1), cmp("c", CmpOp::AnyBit, 2)]
            ]
        );
    }

    #[test]
    fn display_is_canonical_and_round_trips() {
        let text = "a == 0 || b != -1 && c & 0x02";
        let c = Cond::parse("a==0x0||b  !=  -1&&c&2").unwrap();
        assert_eq!(c.to_string(), text);
        assert_eq!(Cond::parse(text).unwrap(), c);
    }

    #[test]
    fn rejects_text_outside_the_grammar() {
        for text in [
            "",
            "a",
            "a ==",
            "== 1",
            "a = 1",
            "a == b",
            "a == 1 &&",
            "(a == 1)",
            "a == --1",
            "a == +1",
            "a == 0x",
            "1a == 1",
            "a === 1",
            "a b == 1",
            "a == 9223372036854775808",
            "only for the owner",
        ] {
            assert!(Cond::parse(text).is_err(), "{text:?} was accepted");
        }
    }
}
