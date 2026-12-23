//! The parameters of a `pak_data_asset` block and the path patterns they are written in
//! (`docs/data/profession-sources.md` section 3).

use std::collections::BTreeSet;
use std::fmt;
use std::sync::{Mutex, PoisonError};

use super::super::ExtractContext;
use crate::error::ImportError;
use crate::value::Scalar;

/// Prefix of element paths in the parameters (`[].ItemNum`).
pub(super) const ELEMENT: &str = "[].";
/// The only element member of an array of plain values.
pub(super) const VALUE: &str = "_value";

/// Structs whose members `<member>.*=default` stands for, with their type defaults (SDK).
const STRUCT_DEFAULTS: [(&str, &[(&str, TypeDefault)]); 1] = [(
    // ItemRuinSlot: four rune sockets of seven members
    "ItemRuinSlot",
    &[
        ("isSlotEmpty", TypeDefault::Bool(false)),
        ("isSlotOpen", TypeDefault::Bool(false)),
        ("SlotType", TypeDefault::Int(0)),
        ("SlotValue", TypeDefault::Int(0)),
        ("LimitedSlot", TypeDefault::Int(0)),
        ("RuinFlag", TypeDefault::Int(0)),
        ("RuinExpirationTime", TypeDefault::Int(0)),
    ],
)];
/// The members `<member>.*` may name, and their struct.
const STRUCT_MEMBERS: [(&str, &str, &[&str]); 1] = [(
    "RuneDetails",
    "ItemRuinSlot",
    &["Slot1", "Slot2", "Slot3", "Slot4"],
)];

/// The type default of a struct member ([`STRUCT_DEFAULTS`]).
#[derive(Debug, Clone, Copy)]
enum TypeDefault {
    Bool(bool),
    Int(i64),
}

/// An exploded array: `Outer`, or `Outer.Inner` for an array inside the elements of `Outer`.
pub(super) struct ArrayPath {
    pub(super) outer: String,
    pub(super) inner: Option<String>,
}

impl fmt::Display for ArrayPath {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.outer)?;
        match &self.inner {
            Some(inner) => write!(f, ".{inner}"),
            None => Ok(()),
        }
    }
}

/// The parameters of a block.
pub(super) struct Spec {
    pub(super) class: String,
    /// Scalar members of the asset and their native class default, in output order (row mode).
    pub(super) fields: Vec<(String, Scalar)>,
    /// Exploded arrays, in output order.
    pub(super) arrays: Vec<ArrayPath>,
    /// Members of the outer element every row of a nested array repeats.
    pub(super) parent: Vec<String>,
    /// Element members and their defaults, in output order (array mode).
    pub(super) element_fields: Vec<(String, Scalar)>,
    pub(super) enum_fields: Vec<String>,
    zero_is_null: Vec<String>,
    /// Path patterns and reasons.
    drop: Vec<(String, &'static str)>,
    /// Paths whose value must be the default.
    asserted: Vec<String>,
    /// Members of the asset and the value each must hold in every asset of the class.
    pub(super) expected: Vec<(String, Scalar)>,
    /// The DataTable that must list every asset of the class as active.
    pub(super) listed_active: Option<String>,
    pub(super) child: Vec<String>,
}

impl Spec {
    pub(super) fn read(ctx: &ExtractContext<'_>) -> Result<Self, ImportError> {
        let optional = |name: &str| -> Result<String, ImportError> {
            match ctx.param(name) {
                None => Ok(String::new()),
                Some(_) => ctx.text_param(name),
            }
        };
        let fields = defaults(&optional("fields")?).map_err(|e| ctx.fail(e))?;
        let arrays: Vec<ArrayPath> = list(&optional("array")?)
            .iter()
            .map(|path| match path.split_once('.') {
                Some((outer, inner)) => ArrayPath {
                    outer: outer.to_owned(),
                    inner: Some(inner.to_owned()),
                },
                None => ArrayPath {
                    outer: path.clone(),
                    inner: None,
                },
            })
            .collect();
        if arrays.is_empty() && fields.is_empty() {
            return Err(ctx.fail("a block without `array` needs `fields`"));
        }
        let expected = defaults(&optional("expect")?).map_err(|e| ctx.fail(e))?;
        if let Some((name, _)) = expected.iter().find(|(name, _)| name.contains(['.', '['])) {
            return Err(ctx.fail(format!("`expect` takes members of the asset, not `{name}`")));
        }
        let listed_active = Some(optional("listed_active")?).filter(|path| !path.is_empty());
        let parent = list(&optional("parent")?);
        if !parent.is_empty() && arrays.iter().any(|a| a.inner.is_none()) {
            return Err(ctx.fail("`parent` needs arrays of the form `Outer.Inner`"));
        }
        let element_fields = defaults(&optional("element_fields")?).map_err(|e| ctx.fail(e))?;
        if arrays.is_empty() != element_fields.is_empty() {
            return Err(ctx.fail("`array` and `element_fields` go together"));
        }
        if element_fields.len() > 1 && element_fields.iter().any(|(name, _)| name == VALUE) {
            return Err(ctx.fail(format!(
                "`{VALUE}` stands for a plain array value and allows no other element field"
            )));
        }
        let mut drop = Vec::new();
        for group in optional("drop")?.split(';').filter(|g| !g.is_empty()) {
            let (paths, reason) = group
                .split_once('=')
                .filter(|(p, r)| !p.is_empty() && !r.trim().is_empty())
                .ok_or_else(|| ctx.fail(format!("drop group `{group}` is not `paths=reason`")))?;
            let reason = intern(reason.trim());
            for path in list(paths) {
                drop.push((path, reason));
            }
        }
        let spec = Self {
            class: ctx.text_param("class")?,
            fields,
            arrays,
            parent,
            element_fields,
            enum_fields: list(&optional("enum_fields")?),
            zero_is_null: list(&optional("zero_is_null")?),
            drop,
            asserted: list(&optional("assert_default")?),
            expected,
            listed_active,
            child: list(&optional("child")?),
        };
        for (name, _) in &spec.fields {
            if name.starts_with(ELEMENT) || name.starts_with('_') {
                return Err(ctx.fail(format!("`{name}` is no asset member name")));
            }
        }
        Ok(spec)
    }

    /// Whether the exploded arrays hold plain values instead of structs.
    pub(super) fn is_value_array(&self) -> bool {
        self.element_fields.iter().any(|(name, _)| name == VALUE)
    }

    /// Whether `assert_default` covers `path`.
    pub(super) fn asserted(&self, path: &str) -> bool {
        self.asserted.iter().any(|pattern| covers(pattern, path))
    }

    /// The drop reason of `path`, if a `drop` pattern covers it.
    pub(super) fn dropped(&self, path: &str) -> Option<&'static str> {
        self.drop
            .iter()
            .find(|(pattern, _)| covers(pattern, path))
            .map(|(_, reason)| *reason)
    }

    /// `value`, or NULL if it is the integer 0 at a `zero_is_null` path.
    pub(super) fn null_if_zero(&self, path: &str, value: Scalar) -> Scalar {
        let zero = matches!(&value, Scalar::Number(n) if n.as_ref() == "0");
        if zero && self.zero_is_null.iter().any(|p| matches(p, path)) {
            Scalar::Null
        } else {
            value
        }
    }
}

/// `a|b|c`, without empty entries.
fn list(text: &str) -> Vec<String> {
    text.split('|')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// `Name=default|...`; `Member.*=default` stands for the members of its struct with their type
/// defaults ([`STRUCT_MEMBERS`]).
fn defaults(text: &str) -> Result<Vec<(String, Scalar)>, String> {
    let mut out: Vec<(String, Scalar)> = Vec::new();
    for entry in list(text) {
        let (name, default) = entry
            .split_once('=')
            .ok_or_else(|| format!("`{entry}` is not `Name=default`"))?;
        if let Some(member) = name.strip_suffix(".*") {
            if default != "default" {
                return Err(format!("`{entry}`: a struct takes `=default`"));
            }
            let (_, struct_name, slots) = STRUCT_MEMBERS
                .iter()
                .find(|(m, _, _)| *m == member)
                .ok_or_else(|| format!("`{member}.*`: no known struct member"))?;
            let (_, members) = STRUCT_DEFAULTS
                .iter()
                .find(|(s, _)| s == struct_name)
                .ok_or_else(|| format!("struct {struct_name} has no type defaults"))?;
            for slot in *slots {
                for (field, value) in *members {
                    let scalar = match value {
                        TypeDefault::Bool(b) => Scalar::Bool(*b),
                        TypeDefault::Int(i) => Scalar::integer(*i),
                    };
                    out.push((format!("{member}.{slot}.{field}"), scalar));
                }
            }
            continue;
        }
        if name.is_empty() {
            return Err(format!("`{entry}` has no name"));
        }
        out.push((name.to_owned(), default_value(default)));
    }
    let mut seen = BTreeSet::new();
    if let Some((name, _)) = out.iter().find(|(n, _)| !seen.insert(n.clone())) {
        return Err(format!("the field `{name}` is listed twice"));
    }
    Ok(out)
}

/// A default as written in `fields`: `true`, `false`, `null`, a number, else a string (`Name=` is
/// the empty string).
fn default_value(text: &str) -> Scalar {
    match text {
        "true" => Scalar::Bool(true),
        "false" => Scalar::Bool(false),
        "null" => Scalar::Null,
        number if is_number(number) => Scalar::Number(number.into()),
        other => Scalar::Text(other.to_owned()),
    }
}

fn is_number(text: &str) -> bool {
    let digits = text.strip_prefix('-').unwrap_or(text);
    let (whole, fraction) = digits.split_once('.').unwrap_or((digits, "0"));
    !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit())
        && !fraction.is_empty()
        && fraction.bytes().all(|b| b.is_ascii_digit())
}

/// `true` if the pattern matches `path` exactly; `*` in a segment matches any text of that segment.
pub(super) fn matches(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('.').collect();
    let path: Vec<&str> = path.split('.').collect();
    pattern.len() == path.len() && pattern.iter().zip(&path).all(|(p, s)| segment(p, s))
}

/// `true` if the pattern matches `path` or a path above it (`Scale` covers `Scale.X`).
pub(super) fn covers(pattern: &str, path: &str) -> bool {
    let pattern: Vec<&str> = pattern.split('.').collect();
    let path: Vec<&str> = path.split('.').collect();
    pattern.len() <= path.len() && pattern.iter().zip(&path).all(|(p, s)| segment(p, s))
}

/// One segment with `*` wildcards.
fn segment(pattern: &str, text: &str) -> bool {
    let Some((first, rest)) = pattern.split_once('*') else {
        return pattern == text;
    };
    let Some(mut remaining) = text.strip_prefix(first) else {
        return false;
    };
    let parts: Vec<&str> = rest.split('*').collect();
    let Some((last, middle)) = parts.split_last() else {
        return true;
    };
    for part in middle {
        match remaining.find(part) {
            Some(at) => remaining = &remaining[at + part.len()..],
            None => return false,
        }
    }
    remaining.len() >= last.len() && remaining.ends_with(last)
}

/// A drop reason of the parameters as a `'static` text, which the dropped list needs
/// ([`crate::extract::DroppedPath::reason`] is `&'static str`). Each distinct reason is leaked once and
/// kept in a process-wide set, so repeated imports reuse it: the memory is bounded by the distinct
/// `drop` texts of the mapping files (a few dozen short strings). The set is the only shared state of
/// the tool; the lock is held only to look up or insert one text.
fn intern(reason: &str) -> &'static str {
    static REASONS: Mutex<BTreeSet<&'static str>> = Mutex::new(BTreeSet::new());
    let mut reasons = REASONS.lock().unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = reasons.get(reason) {
        return known;
    }
    let leaked: &'static str = Box::leak(reason.to_owned().into_boxed_str());
    reasons.insert(leaked);
    leaked
}

#[cfg(test)]
mod tests {
    use super::{covers, default_value, matches, segment};
    use crate::value::Scalar;

    #[test]
    fn patterns_match_segments_with_wildcards() {
        assert!(segment("Slot*", "Slot1"));
        assert!(!segment("Slot*", "Rune1"));
        assert!(segment("*", "anything"));
        assert!(matches(
            "[].RuneDetails.Slot*.SlotType",
            "[].RuneDetails.Slot3.SlotType"
        ));
        assert!(!matches(
            "[].RuneDetails.Slot*",
            "[].RuneDetails.Slot3.SlotType"
        ));
        assert!(covers("Description", "Description"));
        assert!(covers("Scale", "Scale.X"));
        assert!(!covers("Scale.X", "Scale"));
        assert!(!covers("Name", "NameX"));
    }

    #[test]
    fn defaults_are_typed_by_their_text() {
        assert_eq!(default_value("true"), Scalar::Bool(true));
        assert_eq!(default_value("null"), Scalar::Null);
        assert_eq!(default_value("1"), Scalar::Number("1".into()));
        assert_eq!(default_value("-2.5"), Scalar::Number("-2.5".into()));
        assert_eq!(default_value(""), Scalar::Text(String::new()));
        assert_eq!(default_value("1."), Scalar::Text("1.".to_owned()));
    }
}
