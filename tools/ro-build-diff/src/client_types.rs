//! Findings from the client's own type list: what the game itself says about its calls, replicated
//! fields, structs and enums.
//!
//! The input is the JSONL file UE5CEDumper writes (`*-dump-*-Ingame.jsonl`), one per build. It is the
//! only machine-made list of the network calls, so it also shows a call our catalog has never heard
//! of. It has no numbers: the index of a call follows from the names of all network fields of its
//! class, so one new or missing name moves the numbers of others. TCP, web and Socket.IO messages are
//! not in it; they have no type the client registers.

use std::collections::{BTreeMap, BTreeSet};
use std::io::{BufRead, BufReader};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::finding::{Area, Danger, Finding, count};

/// `EFunctionFlags` of the engine (`Script.h`).
const FUNC_NET: u64 = 0x40;
const FUNC_NET_RELIABLE: u64 = 0x80;
const FUNC_NET_MULTICAST: u64 = 0x4000;
const FUNC_NET_SERVER: u64 = 0x0020_0000;
const FUNC_NET_CLIENT: u64 = 0x0100_0000;
/// `CPF_Net` of the engine (`ObjectMacros.h`): the property is replicated.
const PROPERTY_NET: u64 = 0x20;

/// Why a type list could not be read.
#[derive(Debug, thiserror::Error)]
pub enum TypesError {
    /// The file could not be read.
    #[error("{path}: {source}", path = .path.display())]
    Io {
        /// The file.
        path: PathBuf,
        /// The cause.
        source: std::io::Error,
    },
    /// A line is not a record of the dumper.
    #[error("{path}, line {line}: {message}", path = .path.display())]
    Line {
        /// The file.
        path: PathBuf,
        /// Counted from 1.
        line: usize,
        /// What is wrong.
        message: String,
    },
    /// The list has no network call: not a dump of the running game.
    #[error("{path}: no network call found; take the dump while the game is running", path = .0.display())]
    Empty(PathBuf),
}

/// Name and path of a type. A few names exist twice (`ECommandType`, once in the game and once in a
/// Blueprint), so the name alone would hide one of them.
type TypeKey = (String, String);

/// A type list.
#[derive(Debug, Default)]
pub struct ClientTypes {
    /// The hash of the client's program file, if the dump names it.
    pub program: Option<String>,
    /// Errors the dumper itself counted.
    pub errors: u64,
    /// Call to its form: `(class, name)` to `server to client, reliable (a: int, b: Foo)`.
    calls: BTreeMap<(String, String), String>,
    /// Replicated field to its type.
    fields: BTreeMap<(String, String), String>,
    /// Struct to its members in order.
    structs: BTreeMap<TypeKey, Vec<String>>,
    /// Enum to its values.
    enums: BTreeMap<TypeKey, BTreeMap<String, i64>>,
    /// The names of the structs that calls and replicated fields use, also through others.
    sent_structs: BTreeSet<String>,
}

#[derive(Deserialize)]
struct Record {
    kind: String,
    #[serde(default)]
    name: String,
    #[serde(default)]
    path: String,
    #[serde(default)]
    pe_hash: Option<String>,
    #[serde(default)]
    errors: u64,
    #[serde(default)]
    props: Vec<Property>,
    #[serde(default)]
    funcs: Vec<Function>,
    #[serde(default)]
    entries: Vec<EnumEntry>,
}

#[derive(Deserialize)]
struct EnumEntry {
    name: String,
    value: i64,
}

#[derive(Deserialize)]
struct Function {
    name: String,
    #[serde(default)]
    flags: String,
    #[serde(default)]
    params: Vec<Property>,
}

/// A property of a class or struct, or a parameter.
#[derive(Deserialize)]
struct Property {
    name: String,
    #[serde(rename = "type")]
    ty: String,
    #[serde(default)]
    prop_flags: String,
    #[serde(default)]
    struct_type: Option<String>,
    #[serde(default)]
    obj_class: Option<String>,
    #[serde(default)]
    inner_type: Option<String>,
    #[serde(default)]
    inner_struct_type: Option<String>,
    #[serde(default, rename = "enum")]
    enum_name: Option<String>,
    #[serde(default)]
    array_dim: Option<u32>,
}

impl Property {
    /// `Items: Array of ItemInfo`.
    fn describe(&self) -> String {
        format!("{}: {}", self.name, self.type_name())
    }

    fn type_name(&self) -> String {
        let plain = |ty: &str| ty.strip_suffix("Property").unwrap_or(ty).to_owned();
        let mut out = plain(&self.ty);
        let inner = self.inner_struct_type.clone();
        if let Some(inner) = inner.or_else(|| self.inner_type.as_deref().map(plain)) {
            out = format!("{out} of {inner}");
        }
        let named = [&self.struct_type, &self.enum_name, &self.obj_class];
        for name in named.into_iter().flatten() {
            out = format!("{out} {name}");
        }
        match self.array_dim {
            Some(n) if n > 1 => format!("{out}[{n}]"),
            _ => out,
        }
    }

    fn structs(&self) -> impl Iterator<Item = &String> {
        self.struct_type.iter().chain(&self.inner_struct_type)
    }
}

/// A flag word of the dumper, `0x…`; 0 when there is none.
fn flags(text: &str) -> Result<u64, String> {
    if text.is_empty() {
        return Ok(0);
    }
    text.strip_prefix("0x")
        .and_then(|digits| u64::from_str_radix(digits, 16).ok())
        .ok_or_else(|| format!("`{text}` is not a hex number"))
}

impl ClientTypes {
    /// Reads a type list.
    pub fn read(path: &Path) -> Result<Self, TypesError> {
        let io = |source| TypesError::Io {
            path: path.to_owned(),
            source,
        };
        let mut types = Self::default();
        let mut used: BTreeSet<String> = BTreeSet::new();
        // Struct to the structs of its members.
        let mut members: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (index, line) in BufReader::new(std::fs::File::open(path).map_err(io)?)
            .lines()
            .enumerate()
        {
            let line = line.map_err(io)?;
            let bad = |message: String| TypesError::Line {
                path: path.to_owned(),
                line: index + 1,
                message,
            };
            let record: Record = serde_json::from_str(&line).map_err(|e| bad(e.to_string()))?;
            match record.kind.as_str() {
                "meta" => types.program = record.pe_hash.filter(|hash| !hash.is_empty()),
                "summary" => types.errors = record.errors,
                "enum" => {
                    let values = record.entries.into_iter().map(|e| (e.name, e.value));
                    types
                        .enums
                        .insert((record.name, record.path), values.collect());
                }
                "struct" => {
                    let inner = record.props.iter().flat_map(Property::structs).cloned();
                    members
                        .entry(record.name.clone())
                        .or_default()
                        .extend(inner);
                    let fields = record.props.iter().map(Property::describe).collect();
                    types.structs.insert((record.name, record.path), fields);
                }
                "class" => types.class(&record, &mut used).map_err(bad)?,
                other => return Err(bad(format!("unknown kind `{other}`"))),
            }
        }
        if types.calls.is_empty() {
            return Err(TypesError::Empty(path.to_owned()));
        }
        let mut open: Vec<String> = used.into_iter().collect();
        while let Some(name) = open.pop() {
            if types.sent_structs.insert(name.clone()) {
                open.extend(members.get(&name).into_iter().flatten().cloned());
            }
        }
        Ok(types)
    }

    fn class(&mut self, class: &Record, used: &mut BTreeSet<String>) -> Result<(), String> {
        for property in &class.props {
            if flags(&property.prop_flags)? & PROPERTY_NET != 0 {
                used.extend(property.structs().cloned());
                let key = (class.name.clone(), property.name.clone());
                self.fields.insert(key, property.type_name());
            }
        }
        for function in &class.funcs {
            let flags = flags(&function.flags)?;
            if flags & FUNC_NET == 0 {
                continue;
            }
            used.extend(function.params.iter().flat_map(Property::structs).cloned());
            let direction = if flags & FUNC_NET_SERVER != 0 {
                "client to server"
            } else if flags & FUNC_NET_CLIENT != 0 {
                "server to client"
            } else if flags & FUNC_NET_MULTICAST != 0 {
                "server to every client"
            } else {
                "direction not marked"
            };
            let reliable = if flags & FUNC_NET_RELIABLE != 0 {
                ", reliable"
            } else {
                ""
            };
            let params: Vec<String> = function.params.iter().map(Property::describe).collect();
            self.calls.insert(
                (class.name.clone(), function.name.clone()),
                format!("{direction}{reliable} ({})", params.join(", ")),
            );
        }
        Ok(())
    }
}

/// Compares two type lists.
pub fn findings(from: &ClientTypes, to: &ClientTypes) -> Vec<Finding> {
    let mut out = members(&from.calls, &to.calls, "Call");
    out.extend(members(&from.fields, &to.fields, "Replicated field"));
    out.extend(moved_numbers(from, to));
    out.extend(structs(from, to));
    out.extend(enums(&from.enums, &to.enums));
    out
}

type Members = BTreeMap<(String, String), String>;

/// The names that are only in one map or differ, with what happened.
fn changes<'m, K: Ord, V: PartialEq>(
    from: &'m BTreeMap<K, V>,
    to: &'m BTreeMap<K, V>,
) -> Vec<(&'m K, Option<&'m V>, Option<&'m V>)> {
    let keys: BTreeSet<&K> = from.keys().chain(to.keys()).collect();
    keys.into_iter()
        .map(|key| (key, from.get(key), to.get(key)))
        .filter(|(_, old, new)| old != new)
        .collect()
}

/// Changed calls or replicated fields. A child class repeats the members of its parents, so the same
/// change of the same name is one finding with all its classes.
fn members(from: &Members, to: &Members, what: &str) -> Vec<Finding> {
    let mut grouped: BTreeMap<_, Vec<&str>> = BTreeMap::new();
    for ((class, name), old, new) in changes(from, to) {
        grouped
            .entry((name, old, new))
            .or_default()
            .push(class.as_str());
    }
    let mut out = Vec::new();
    for ((name, old, new), classes) in grouped {
        let known_as = match classes.as_slice() {
            [class] => format!("{what} `{class}.{name}`"),
            [class, others @ ..] => {
                format!("{what} `{class}.{name}` (and in {} more)", others.len())
            }
            [] => continue,
        };
        let (danger, title, advice) = match (old, new) {
            (None, _) => (
                Danger::Unknown,
                format!("{known_as} is new in the client"),
                "Find out what it does before it is coded (R-PROTO-1), then add it to the catalog.",
            ),
            (_, None) => (
                Danger::Unknown,
                format!("{known_as} is gone from the client"),
                "The server must not send or expect it any more.",
            ),
            _ => (
                Danger::Unknown,
                format!("{known_as} has another form in the client"),
                "Take the new form over into the catalog.",
            ),
        };
        let mut finding = Finding::new(danger, Area::Messages, title, advice);
        // A name that our catalog or code has is one the server uses.
        finding.if_used = old.is_some().then_some(Danger::Breaks);
        finding
            .details
            .extend(old.map(|old| format!("before: {old}")));
        finding.details.extend(new.map(|new| format!("now: {new}")));
        if classes.len() > 1 {
            finding
                .details
                .push(format!("classes: {}", classes.join(", ")));
        }
        finding.words.insert(name.clone());
        out.push(finding);
    }
    out
}

/// The classes whose network members have other names than before: their numbers must be read again.
fn moved_numbers(from: &ClientTypes, to: &ClientTypes) -> Option<Finding> {
    let names = |types: &ClientTypes| {
        let mut found: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
        for (class, name) in types.calls.keys().chain(types.fields.keys()) {
            found.entry(class.clone()).or_default().insert(name.clone());
        }
        found
    };
    let (old, new) = (names(from), names(to));
    let moved: Vec<String> = changes(&old, &new)
        .into_iter()
        .filter(|(_, old, new)| old.is_some() && new.is_some())
        .map(|(class, _, _)| class.clone())
        .collect();
    if moved.is_empty() {
        return None;
    }
    let mut finding = Finding::new(
        Danger::Unknown,
        Area::Messages,
        format!(
            "Classes whose calls and fields need their numbers read again: {}",
            moved.len()
        ),
        "The client numbers the network members of a class by its own list. A new or missing name moves \
         the numbers of others, also of calls that did not change.",
    );
    finding.if_used = Some(Danger::Breaks);
    finding.words = moved.iter().cloned().collect();
    finding.details = moved;
    Some(finding)
}

fn structs(from: &ClientTypes, to: &ClientTypes) -> Vec<Finding> {
    let mut out = Vec::new();
    let mut unsent = Vec::new();
    for ((name, path), old, new) in changes(&from.structs, &to.structs) {
        let is_sent = from.sent_structs.contains(name) || to.sent_structs.contains(name);
        if !is_sent {
            unsent.push(name.clone());
            continue;
        }
        let what = match (old, new) {
            (None, _) => "is new",
            (_, None) => "is gone",
            _ => "has other members",
        };
        let mut finding = Finding::new(
            Danger::Unknown,
            Area::Messages,
            format!(
                "Struct `{name}`, which calls or replicated fields carry, {what} in the client"
            ),
            "Every message that carries it has other bytes. Take the new members over into the catalog.",
        );
        finding.if_used = old.is_some().then_some(Danger::Breaks);
        let (old, new) = (
            old.cloned().unwrap_or_default(),
            new.cloned().unwrap_or_default(),
        );
        let gone = old.iter().filter(|m| !new.contains(m));
        let come = new.iter().filter(|m| !old.contains(m));
        finding.details = gone
            .map(|m| format!("gone: {m}"))
            .chain(come.map(|m| format!("new: {m}")))
            .collect();
        if !path.is_empty() {
            finding.details.push(format!("path: {path}"));
        }
        let is_one_sided = |m: &String| old.contains(m) != new.contains(m);
        if !old.iter().chain(&new).any(is_one_sided) {
            finding
                .details
                .push(format!("the order is now {}", new.join(", ")));
        }
        finding.words.insert(name.clone());
        out.push(finding);
    }
    if !unsent.is_empty() {
        let mut finding = Finding::new(
            Danger::Harmless,
            Area::Other,
            format!(
                "{} that no message carries changed",
                count(unsent.len(), "client struct")
            ),
            "They matter only where an extraction tool reads one of them (a table's row struct).",
        );
        finding.if_used = Some(Danger::PlaysWrong);
        finding.words = unsent.iter().cloned().collect();
        finding.details = unsent;
        out.push(finding);
    }
    out
}

fn enums(
    from: &BTreeMap<TypeKey, BTreeMap<String, i64>>,
    to: &BTreeMap<TypeKey, BTreeMap<String, i64>>,
) -> Vec<Finding> {
    let mut out = Vec::new();
    for ((name, path), old, new) in changes(from, to) {
        let what = match (old, new) {
            (None, _) => "is new",
            (_, None) => "is gone",
            _ => "has other values",
        };
        let mut finding = Finding::new(
            Danger::Harmless,
            Area::Enums,
            format!("Enum `{name}` {what} in the client"),
            "Nothing of ours names it.",
        );
        let empty = BTreeMap::new();
        for (value, old, new) in changes(old.unwrap_or(&empty), new.unwrap_or(&empty)) {
            finding.details.push(match (old, new) {
                (Some(old), Some(new)) => format!("{value}: {old} -> {new}"),
                (None, Some(new)) => format!("{value}: new ({new})"),
                (Some(old), None) => format!("{value}: gone (was {old})"),
                (None, None) => value.clone(),
            });
        }
        if !path.is_empty() {
            finding.details.push(format!("path: {path}"));
        }
        finding.if_used = Some(match (old, new) {
            (None, _) => Danger::Unknown,
            _ => Danger::Breaks,
        });
        finding.words.insert(name.clone());
        out.push(finding);
    }
    out
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use super::*;

    /// A type list with one call that carries `Info`, the given members of `Info`, and two enums of one
    /// name in different places.
    fn types(info: &str, second: i64) -> ClientTypes {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("types.jsonl");
        let text = format!(
            r#"{{"kind":"meta"}}
{{"kind":"enum","name":"EKind","path":"/A/EKind","entries":[{{"name":"X","value":0}}]}}
{{"kind":"enum","name":"EKind","path":"/B/EKind","entries":[{{"name":"X","value":{second}}}]}}
{{"kind":"struct","name":"Info","props":[{info}]}}
{{"kind":"struct","name":"Inner","props":[{{"name":"n","type":"IntProperty"}}]}}
{{"kind":"class","name":"C","props":[{{"name":"Hp","type":"IntProperty","prop_flags":"0x20"}},{{"name":"Local","type":"IntProperty","prop_flags":"0x1"}}],"funcs":[{{"name":"Say","flags":"0x4040","params":[{{"name":"i","type":"ArrayProperty","inner_type":"StructProperty","inner_struct_type":"Info"}}]}},{{"name":"Local","flags":"0x1"}}]}}
"#
        );
        std::fs::write(&path, text).unwrap();
        ClientTypes::read(&path).unwrap()
    }

    const A: &str = r#"{"name":"a","type":"IntProperty"}"#;
    const INNER: &str = r#"{"name":"in","type":"StructProperty","struct_type":"Inner"}"#;

    #[test]
    fn only_network_members_and_the_structs_they_carry_are_listed() {
        let types = types(&format!("{A},{INNER}"), 0);
        let key = |name: &str| ("C".to_owned(), name.to_owned());
        assert_eq!(
            types.calls,
            BTreeMap::from([(
                key("Say"),
                "server to every client (i: Array of Info)".to_owned()
            )])
        );
        assert_eq!(
            types.fields,
            BTreeMap::from([(key("Hp"), "Int".to_owned())])
        );
        let sent = ["Info", "Inner"].map(str::to_owned);
        assert_eq!(types.sent_structs, BTreeSet::from(sent));
    }

    #[test]
    fn a_struct_with_other_members_or_another_order_is_reported() {
        let details = |to: &str| {
            let found = findings(&types(&format!("{A},{INNER}"), 0), &types(to, 0));
            assert_eq!(found.len(), 1, "{found:?}");
            found.into_iter().map(|f| f.details).next().unwrap()
        };
        assert_eq!(details(A), ["gone: in: Struct Inner"]);
        assert_eq!(
            details(&format!("{INNER},{A}")),
            ["the order is now in: Struct Inner, a: Int"]
        );
    }

    #[test]
    fn of_two_enums_with_one_name_the_changed_one_is_reported() {
        let found = findings(&types(A, 0), &types(A, 1));
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!(found[0].details, ["X: 0 -> 1", "path: /B/EKind"]);
        assert!(findings(&types(A, 0), &types(A, 0)).is_empty());
    }
}
