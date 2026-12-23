//! Comparing the values of two rows.

use serde_json::Value;

/// Keys whose value is a position in the package or a note of the exporter, not a value of the game.
pub const POSITION_KEYS: [&str; 3] = ["index", "origins", "outerIndex"];

/// The columns and properties that name a row, best first.
const NAME_KEYS: [&str; 14] = [
    "strName",
    "EnName",
    "SetName",
    "name",
    "Name",
    "label",
    "displayName",
    "Label",
    "title",
    "Title",
    "QuestName",
    "ItemName",
    "Description",
    "description",
];

/// The keys that hold a text within an Unreal text object.
const TEXT_OBJECT_KEYS: [&str; 3] = ["LocalizedString", "SourceString", "CultureInvariantString"];

/// The longest value that is written out in full.
const SHOWN_CHARS: usize = 400;

/// A row only one build has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowNote {
    /// Its key, `a/b` when it has several parts.
    pub key: String,
    /// What the client calls it, if it says so.
    pub name: Option<String>,
}

/// A row with other values.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RowDiff {
    /// The row, with the name of the newer build.
    pub row: RowNote,
    /// The values that differ.
    pub fields: Vec<FieldDiff>,
}

/// What kind of value differs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum FieldKind {
    /// A number or a switch.
    Number,
    /// A text people read.
    Text,
    /// Anything else: an enum value, a reference, a list.
    Other,
}

/// A value that differs. A missing side means that the row has no such value in that build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FieldDiff {
    /// The place in the row, for example `Damage` or `RewardItems[2].Amount`.
    pub path: String,
    /// The value in the older build.
    pub from: Option<String>,
    /// The value in the newer build.
    pub to: Option<String>,
    /// What kind of value it is.
    pub kind: FieldKind,
}

impl FieldDiff {
    /// The path without list positions, which is what a mapping names: `RewardItems.Amount`.
    pub fn field(&self) -> String {
        let mut out = String::with_capacity(self.path.len());
        let mut inside = false;
        for c in self.path.chars() {
            match c {
                '[' => inside = true,
                ']' => inside = false,
                c if !inside => out.push(c),
                _ => {}
            }
        }
        out
    }
}

/// The name of a row: the first of its naming columns that holds a text.
pub(super) fn name_of(row: &Value) -> Option<String> {
    let own = |object: &Value| NAME_KEYS.iter().find_map(|key| text(object.get(key)?));
    own(row).or_else(|| {
        ["Properties", "properties"]
            .iter()
            .find_map(|k| own(row.get(k)?))
    })
}

fn text(value: &Value) -> Option<String> {
    let found = match value {
        Value::String(text) => Some(text.as_str()),
        Value::Object(object) => TEXT_OBJECT_KEYS
            .iter()
            .find_map(|key| object.get(*key).and_then(Value::as_str)),
        _ => None,
    };
    found.filter(|t| !t.trim().is_empty()).map(shorten)
}

/// The differences between two rows.
pub(super) fn compare(from: &Value, to: &Value) -> Vec<FieldDiff> {
    let mut out = Vec::new();
    walk(String::new(), Some(from), Some(to), &mut out);
    for field in &mut out {
        for prefix in ["Properties.", "properties."] {
            if let Some(rest) = field.path.strip_prefix(prefix) {
                field.path = rest.to_owned();
            }
        }
    }
    out
}

fn walk(path: String, from: Option<&Value>, to: Option<&Value>, out: &mut Vec<FieldDiff>) {
    match (from, to) {
        (Some(Value::Object(a)), Some(Value::Object(b))) => {
            let only_new = b.iter().filter(|(key, _)| !a.contains_key(*key));
            let pairs = a
                .iter()
                .map(|(key, value)| (key, Some(value), b.get(key)))
                .chain(only_new.map(|(key, value)| (key, None, Some(value))));
            for (key, a, b) in pairs {
                if POSITION_KEYS.contains(&key.as_str()) {
                    continue;
                }
                let place = if path.is_empty() {
                    key.clone()
                } else {
                    format!("{path}.{key}")
                };
                walk(place, a, b, out);
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) if a.len() == b.len() => {
            for (index, (a, b)) in a.iter().zip(b).enumerate() {
                walk(format!("{path}[{index}]"), Some(a), Some(b), out);
            }
        }
        (Some(Value::Array(a)), Some(Value::Array(b))) => lists(&path, a, b, out),
        (Some(a), Some(b)) if same(&path, a, b) => {}
        (None, None) => {}
        (from, to) => out.push(FieldDiff {
            kind: kind(&path, from, to),
            from: from.map(show),
            to: to.map(show),
            path,
        }),
    }
}

/// Lists of different lengths: the elements only one side has. Comparing by position would report
/// every element behind an inserted one.
fn lists(path: &str, from: &[Value], to: &[Value], out: &mut Vec<FieldDiff>) {
    let mut left: Vec<&Value> = to.iter().collect();
    let mut gone = Vec::new();
    for value in from {
        match left.iter().position(|v| same_deep(v, value)) {
            Some(index) => {
                left.remove(index);
            }
            None => gone.push(value),
        }
    }
    let element = |from: Option<&Value>, to: Option<&Value>| FieldDiff {
        path: format!("{path}[]"),
        from: from.map(show),
        to: to.map(show),
        kind: FieldKind::Other,
    };
    out.extend(gone.into_iter().map(|v| element(Some(v), None)));
    out.extend(left.into_iter().map(|v| element(None, Some(v))));
}

fn same_deep(a: &Value, b: &Value) -> bool {
    let mut out = Vec::new();
    walk(String::new(), Some(a), Some(b), &mut out);
    out.is_empty()
}

fn same(path: &str, a: &Value, b: &Value) -> bool {
    if a == b {
        return true;
    }
    match (a, b) {
        (Value::String(a), Value::String(b)) if path.ends_with("ObjectPath") => {
            without_export_index(a) == without_export_index(b)
        }
        // 1 and 1.0 are one value in two spellings.
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64() && !both_integers(a, b),
        _ => false,
    }
}

fn both_integers(a: &serde_json::Number, b: &serde_json::Number) -> bool {
    !a.is_f64() && !b.is_f64()
}

/// `/Game/Maps/L_Dorion.817` without the number of the export.
fn without_export_index(path: &str) -> &str {
    match path.rsplit_once('.') {
        Some((package, index))
            if !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()) =>
        {
            package
        }
        _ => path,
    }
}

fn kind(path: &str, from: Option<&Value>, to: Option<&Value>) -> FieldKind {
    let is_number = |v: &Value| v.is_number() || v.is_boolean();
    let sides = || from.into_iter().chain(to);
    if sides().all(is_number) {
        return FieldKind::Number;
    }
    let last = path.rsplit('.').next().unwrap_or(path);
    let last = last.split('[').next().unwrap_or(last);
    let is_name = NAME_KEYS.contains(&last)
        || TEXT_OBJECT_KEYS.contains(&last)
        || last.ends_with("Desc")
        || last.ends_with("Text")
        || last == "KrName";
    if is_name && sides().all(|v| v.is_string() || v.is_null() || text(v).is_some()) {
        FieldKind::Text
    } else {
        FieldKind::Other
    }
}

fn show(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{}\"", shorten(text)),
        other => shorten(&other.to_string()),
    }
}

/// A long value ends in its length, so nobody takes the part for the whole.
fn shorten(text: &str) -> String {
    match text.char_indices().nth(SHOWN_CHARS) {
        Some((end, _)) => format!(
            "{}… ({} characters)",
            text.get(..end).unwrap_or(text),
            text.chars().count()
        ),
        None => text.to_owned(),
    }
}
