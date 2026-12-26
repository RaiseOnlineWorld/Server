//! Duplicate detection and the merge of the build layer into the base.
//!
//! Merging works on TOML tables, because a record of the build layer is partial: it holds its key,
//! `source`, `status` and what the build changes. Keys present in the layer win, absent ones keep
//! the base value, and lists of keyed entries (enum values, messages, fields, parameters) merge
//! entry by entry.
//!
//! A layer vouches only for what it contains. The merged record keeps the `source` and `status` of
//! the base, unless the layer restates every value of it; an entry without its own `status` keeps
//! that of the base record. [`Merged`] holds both provenances and the list of what the layer changed.
//!
//! A layer removes a record or an entry the build does not have with `removed = true` beside its key
//! (and its `source` and `status`, where the kind has them); nothing else may stand there. A record
//! that is gone is not in the catalog of the build: nothing is generated for it.
//!
//! A layer adds a record or an entry the base does not have with `added = true`; the record or entry
//! is then complete, as in the base. An added entry without its own `status` takes that of the layer
//! record, which vouches for it. Adding what the base has is a duplicate.
//!
//! `after = "<key>"` or `before = "<key>"` on an entry of a list places it directly behind or before
//! the entry with that key: an added entry (which comes last without them) or one of the base, which
//! is moved. The places are taken in the order the layer lists its entries. Records have no order.
//!
//! What a layer adds, the generated code of the other builds lacks. The server's source compiles for
//! every build (K248), so a field or call the code names stays in the base, and the layers of the
//! builds without it remove it or mark it `absent`; the tests of `build_layers` hold the builds to the
//! same names.
//!
//! Known limit: a layer cannot remove a single value.

use std::collections::BTreeMap;

use toml::{Table, Value};

use crate::kind::{Kind, text};
use crate::load::LoadError;
use crate::model::{Location, Merged, Origin, Status};
use crate::validate::ValidationError;

/// One record as it is written in a file.
#[derive(Debug)]
pub(crate) struct Entry {
    pub kind: Kind,
    pub key: String,
    pub table: Table,
    pub at: Location,
    /// The record of the build layer that was merged into this one.
    pub overridden_at: Option<Location>,
    /// What was merged, by the path of the record: `0x10` or, for a message, `0x10/0x01 s2c`.
    pub merged: BTreeMap<String, Merged>,
}

/// The records of one layer. Of records with the same key only the first is kept; files are read in
/// the order of their paths.
pub(crate) type Layer = BTreeMap<(Kind, String), Entry>;

/// Collects the records of one layer and reports duplicate keys, also within their lists.
pub(crate) fn collect(
    entries: Vec<Entry>,
    findings: &mut Vec<ValidationError>,
) -> Result<Layer, LoadError> {
    let mut groups: BTreeMap<(Kind, String), Vec<Entry>> = BTreeMap::new();
    for entry in entries {
        report_list_duplicates(entry.kind, &entry.key, &entry.table, &entry.at, findings)?;
        groups
            .entry((entry.kind, entry.key.clone()))
            .or_default()
            .push(entry);
    }
    let mut layer = Layer::new();
    for ((kind, key), group) in groups {
        if group.len() > 1 {
            findings.push(ValidationError::Duplicate {
                kind: kind.name(),
                key: key.clone(),
                locations: group.iter().map(|e| e.at.clone()).collect(),
            });
        }
        if let Some(first) = group.into_iter().next() {
            layer.insert((kind, key), first);
        }
    }
    Ok(layer)
}

fn report_list_duplicates(
    kind: Kind,
    path: &str,
    table: &Table,
    at: &Location,
    findings: &mut Vec<ValidationError>,
) -> Result<(), LoadError> {
    let Some((list, item_kind)) = kind.list() else {
        return Ok(());
    };
    let Some(items) = table.get(list) else {
        return Ok(());
    };
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for item in tables(items, list, at)? {
        let key = format!("{path}/{}", key_of(item_kind, item, at)?);
        report_list_duplicates(item_kind, &key, item, at, findings)?;
        *counts.entry(key).or_default() += 1;
    }
    for (key, _) in counts.into_iter().filter(|(_, count)| *count > 1) {
        findings.push(ValidationError::Duplicate {
            kind: item_kind.name(),
            key,
            locations: vec![at.clone()],
        });
    }
    Ok(())
}

/// Merges `layer` into `base` and reports overrides without counterpart.
pub(crate) fn merge(
    base: &mut Layer,
    layer: Layer,
    findings: &mut Vec<ValidationError>,
) -> Result<(), LoadError> {
    for (id, mut entry) in layer {
        require_meta(entry.kind, &entry.table, &entry.key, &entry.at)?;
        if is_removed(entry.kind, &entry.table, &entry.key, &entry.at)? {
            if base.remove(&id).is_none() {
                findings.push(ValidationError::DanglingOverride {
                    kind: entry.kind.name(),
                    key: entry.key,
                    location: entry.at,
                });
            }
            continue;
        }
        let (added, position) = placement(entry.kind, &entry.table, &entry.key, &entry.at)?;
        if position.is_some() {
            return Err(LoadError::at(
                &entry.at,
                format!(
                    "{} `{}`: records have no order, `{AFTER}` and `{BEFORE}` are for entries",
                    entry.kind.name(),
                    entry.key
                ),
            ));
        }
        if added {
            if let Some(there) = base.get(&id) {
                findings.push(ValidationError::Duplicate {
                    kind: entry.kind.name(),
                    key: entry.key,
                    locations: vec![there.at.clone(), entry.at],
                });
                continue;
            }
            entry.table = without_placement(&entry.table);
            base.insert(id, entry);
            continue;
        }
        match base.get_mut(&id) {
            Some(target) => {
                let mut merge = Merge {
                    at: &entry.at,
                    findings,
                    merged: &mut target.merged,
                    status: None,
                };
                merge.record(&mut target.table, &entry.table, entry.kind, &entry.key)?;
                target.overridden_at = Some(entry.at);
            }
            None => findings.push(ValidationError::DanglingOverride {
                kind: entry.kind.name(),
                key: entry.key,
                location: entry.at,
            }),
        }
    }
    Ok(())
}

/// The merge of one record of the layer.
struct Merge<'a> {
    at: &'a Location,
    findings: &'a mut Vec<ValidationError>,
    merged: &'a mut BTreeMap<String, Merged>,
    /// The status of the innermost layer record being merged, for the entries it adds.
    status: Option<Status>,
}

impl Merge<'_> {
    /// Merges a record: something with its own `source` and `status`.
    fn record(
        &mut self,
        base: &mut Table,
        over: &Table,
        kind: Kind,
        path: &str,
    ) -> Result<(), LoadError> {
        let (base_origin, layer_origin) = (self.origin(base)?, self.origin(over)?);
        let takes_over = restates(kind, base, over);
        if takes_over && base_origin.status != layer_origin.status {
            keep_status(kind, base, base_origin.status);
        }
        let mut changes = Vec::new();
        let outer = self.status.replace(layer_origin.status);
        let done = self.values(base, over, kind, path, "", &mut changes);
        self.status = outer;
        done?;
        if takes_over {
            for key in META_KEYS {
                if let Some(value) = over.get(key) {
                    base.insert(key.to_owned(), value.clone());
                }
            }
        }
        let merged = Merged {
            base: base_origin,
            layer: layer_origin,
            changes,
        };
        self.merged.insert(path.to_owned(), merged);
        Ok(())
    }

    /// Merges the values of a record or entry. `place` is the path within the record, with a final
    /// slash, for `changes`.
    fn values(
        &mut self,
        base: &mut Table,
        over: &Table,
        kind: Kind,
        path: &str,
        place: &str,
        changes: &mut Vec<String>,
    ) -> Result<(), LoadError> {
        for (name, value) in over {
            let is_key = kind.key_names().contains(&&**name);
            if is_key || (kind.has_meta() && is_meta(name)) || is_placement(name) {
                continue;
            }
            let Some((list, item_kind)) = kind.list().filter(|(list, _)| list == name) else {
                base.insert(name.clone(), value.clone());
                changes.push(format!("{place}{name}"));
                continue;
            };
            let mut done = Vec::new();
            for item in tables(value, list, self.at)? {
                let key = key_of(item_kind, item, self.at)?;
                let item_path = format!("{path}/{key}");
                require_meta(item_kind, item, &item_path, self.at)?;
                // A repeated entry was already reported as a duplicate; the first one counts.
                if done.contains(&key) {
                    continue;
                }
                if is_removed(item_kind, item, &item_path, self.at)? {
                    if remove_entry(base, list, item_kind, &key) {
                        changes.push(format!("{place}{list}/{key}/{REMOVED}"));
                    } else {
                        self.findings.push(ValidationError::DanglingOverride {
                            kind: item_kind.name(),
                            key: item_path,
                            location: self.at.clone(),
                        });
                    }
                    done.push(key);
                    continue;
                }
                let (added, position) = placement(item_kind, item, &item_path, self.at)?;
                if added {
                    if entry(base, list, item_kind, &key).is_some() {
                        self.findings.push(ValidationError::Duplicate {
                            kind: item_kind.name(),
                            key: item_path,
                            locations: vec![self.at.clone()],
                        });
                        done.push(key);
                        continue;
                    }
                    let mut new = without_placement(item);
                    if let Some(status) = self.status.filter(|_| item_kind.has_status()) {
                        if !new.contains_key("status") {
                            new.insert("status".to_owned(), status.as_str().into());
                        }
                        keep_status(item_kind, &mut new, status);
                    }
                    if !push_entry(base, list, new) {
                        return Err(LoadError::at(
                            self.at,
                            format!("`{list}` of `{path}` is not a list of tables"),
                        ));
                    }
                    changes.push(format!("{place}{list}/{key}/{ADDED}"));
                } else {
                    match entry_mut(base, list, item_kind, &key) {
                        Some(target) if item_kind.has_meta() => {
                            self.record(target, item, item_kind, &item_path)?;
                        }
                        Some(target) => {
                            let place = format!("{place}{list}/{key}/");
                            self.values(target, item, item_kind, &item_path, &place, changes)?;
                        }
                        None => {
                            self.findings.push(ValidationError::DanglingOverride {
                                kind: item_kind.name(),
                                key: item_path,
                                location: self.at.clone(),
                            });
                            done.push(key);
                            continue;
                        }
                    }
                }
                if let Some(position) = position {
                    move_entry(base, list, item_kind, &key, &position).map_err(|reason| {
                        let what = format!("{} `{item_path}`", item_kind.name());
                        LoadError::at(self.at, format!("{what}: {reason}"))
                    })?;
                    if !added {
                        changes.push(format!("{place}{list}/{key}/{MOVED}"));
                    }
                }
                done.push(key);
            }
        }
        Ok(())
    }

    fn origin(&self, record: &Table) -> Result<Origin, LoadError> {
        let source = text(record, "source").map(str::to_owned);
        let status = text(record, "status").and_then(|s| {
            Status::parse(s).ok_or_else(|| {
                format!("unknown status `{s}`, expected `verified`, `observed` or `guessed`")
            })
        });
        match (source, status) {
            (Ok(source), Ok(status)) => Ok(Origin { source, status }),
            (Err(reason), _) | (_, Err(reason)) => Err(LoadError::at(self.at, reason)),
        }
    }
}

const META_KEYS: [&str; 4] = ["source", "status", "decision", "decision_reason"];

/// The key with which a layer takes a record or an entry of the base away.
const REMOVED: &str = "removed";

/// The key with which a layer adds a record or an entry the base does not have.
const ADDED: &str = "added";

/// The keys with which a layer places an entry of a list directly behind or before another one.
const AFTER: &str = "after";
const BEFORE: &str = "before";

/// What [`Merged::changes`] says of an entry of the base that the layer moved.
const MOVED: &str = "moved";

/// Where a layer puts an entry of a list: next to the entry with the given key.
enum Position {
    After(String),
    Before(String),
}

fn is_placement(name: &str) -> bool {
    [ADDED, AFTER, BEFORE].contains(&name)
}

/// Whether the layer adds the record or entry, and where it places it. `added = false`, a key that is
/// no text and both `after` and `before` are errors.
fn placement(
    kind: Kind,
    entry: &Table,
    path: &str,
    at: &Location,
) -> Result<(bool, Option<Position>), LoadError> {
    let fail = |reason: String| LoadError::at(at, format!("{} `{path}`: {reason}", kind.name()));
    let added = match entry.get(ADDED) {
        None => false,
        Some(value) if value.as_bool() == Some(true) => true,
        Some(_) => return Err(fail(format!("`{ADDED}` can only be `true`"))),
    };
    let target_of = |name: &str| match entry.get(name) {
        None => Ok(None),
        Some(Value::String(target)) => Ok(Some(target.clone())),
        Some(_) => Err(fail(format!("`{name}` must be the key of another entry"))),
    };
    let position = match (target_of(AFTER)?, target_of(BEFORE)?) {
        (Some(_), Some(_)) => {
            return Err(fail(format!("`{AFTER}` and `{BEFORE}` exclude each other")));
        }
        (Some(target), None) => Some(Position::After(target)),
        (None, Some(target)) => Some(Position::Before(target)),
        (None, None) => None,
    };
    Ok((added, position))
}

/// The record or entry as the catalog holds it: without the keys that only say where it goes.
fn without_placement(entry: &Table) -> Table {
    let kept = entry.iter().filter(|(name, _)| !is_placement(name));
    kept.map(|(name, value)| (name.clone(), value.clone()))
        .collect()
}

/// Appends an entry to a list of the base, which gets the list if it has none; `false` when the
/// value of that name is no list.
fn push_entry(table: &mut Table, list: &str, item: Table) -> bool {
    let items = table
        .entry(list)
        .or_insert_with(|| Value::Array(Vec::new()));
    match items.as_array_mut() {
        Some(items) => {
            items.push(Value::Table(item));
            true
        }
        None => false,
    }
}

/// Moves the entry `key` of a list directly behind or before the entry `position` names.
fn move_entry(
    table: &mut Table,
    list: &str,
    kind: Kind,
    key: &str,
    position: &Position,
) -> Result<(), String> {
    let (target, behind, word) = match position {
        Position::After(target) => (target, true, AFTER),
        Position::Before(target) => (target, false, BEFORE),
    };
    let missing = || format!("`{word}` names `{target}`, which the list does not have");
    if target == key {
        return Err(format!("`{word}` names the entry itself"));
    }
    let Some(items) = table.get_mut(list).and_then(Value::as_array_mut) else {
        return Err(missing());
    };
    let index_of = |items: &[Value], wanted: &str| {
        items.iter().position(|item| {
            item.as_table()
                .is_some_and(|t| kind.key(t).is_ok_and(|k| k == wanted))
        })
    };
    let found = (
        index_of(items.as_slice(), key),
        index_of(items.as_slice(), target),
    );
    let (Some(from), Some(_)) = found else {
        return Err(missing());
    };
    let moved = items.remove(from);
    // The target is still there: only the entry itself was taken out.
    let to = index_of(items.as_slice(), target).unwrap_or(from);
    items.insert(if behind { to + 1 } else { to }, moved);
    Ok(())
}

/// Whether an entry of the layer removes its counterpart. `removed = false` and further values beside
/// `removed = true` are errors: they would have no effect.
fn is_removed(kind: Kind, entry: &Table, path: &str, at: &Location) -> Result<bool, LoadError> {
    let Some(value) = entry.get(REMOVED) else {
        return Ok(false);
    };
    let fail = |reason: String| LoadError::at(at, format!("{} `{path}`: {reason}", kind.name()));
    if value.as_bool() != Some(true) {
        return Err(fail(format!("`{REMOVED}` can only be `true`")));
    }
    let other = entry.keys().find(|name| {
        let is_key = kind.key_names().contains(&name.as_str());
        name.as_str() != REMOVED && !is_key && !(kind.has_meta() && is_meta(name))
    });
    match other {
        Some(name) => Err(fail(format!("`{name}` has no effect beside `{REMOVED}`"))),
        None => Ok(true),
    }
}

/// Removes the entry with `key` from a list of the base; `false` when there is none.
fn remove_entry(table: &mut Table, list: &str, kind: Kind, key: &str) -> bool {
    let Some(items) = table.get_mut(list).and_then(Value::as_array_mut) else {
        return false;
    };
    let is_it = |item: &Value| {
        item.as_table()
            .is_some_and(|t| kind.key(t).is_ok_and(|k| k == key))
    };
    match items.iter().position(is_it) {
        Some(index) => {
            items.remove(index);
            true
        }
        None => false,
    }
}

fn is_meta(name: &str) -> bool {
    META_KEYS.contains(&name)
}

/// Whether the layer repeats every value of the record itself, so that nothing of it is left from
/// the base. Entries with their own status do not count: they keep it. A record that consists of
/// such entries only, like a struct, is never taken over.
fn restates(kind: Kind, base: &Table, over: &Table) -> bool {
    let mut own_values = 0;
    let complete = base.iter().all(|(name, value)| {
        if is_meta(name) || kind.key_names().contains(&&**name) {
            return true;
        }
        match kind.list() {
            Some((list, item_kind)) if list == name => {
                if item_kind != Kind::EnumValue {
                    return true;
                }
                own_values += 1;
                let items = value.as_array().into_iter().flatten();
                items.filter_map(Value::as_table).all(|item| {
                    let key = item_kind.key(item).unwrap_or_default();
                    entry(over, list, item_kind, &key)
                        .is_some_and(|o| item.keys().all(|k| o.contains_key(k)))
                })
            }
            _ => {
                own_values += 1;
                over.contains_key(name)
            }
        }
    });
    complete && own_values > 0
}

/// Writes the status of the base record into its entries that have none, because they would inherit
/// that of the layer otherwise.
fn keep_status(kind: Kind, table: &mut Table, status: Status) {
    let Some((list, item_kind)) = kind.list().filter(|(_, k)| k.has_status()) else {
        return;
    };
    let items = table.get_mut(list).and_then(Value::as_array_mut);
    for item in items.into_iter().flatten().filter_map(Value::as_table_mut) {
        if !item.contains_key("status") {
            item.insert("status".to_owned(), status.as_str().into());
        }
        keep_status(item_kind, item, status);
    }
}

fn entry<'t>(table: &'t Table, list: &str, kind: Kind, key: &str) -> Option<&'t Table> {
    let items = table.get(list)?.as_array()?.iter();
    let mut items = items.filter_map(Value::as_table);
    items.find(|t| kind.key(t).is_ok_and(|k| k == key))
}

fn entry_mut<'t>(table: &'t mut Table, list: &str, kind: Kind, key: &str) -> Option<&'t mut Table> {
    let items = table.get_mut(list)?.as_array_mut()?.iter_mut();
    let mut items = items.filter_map(Value::as_table_mut);
    items.find(|t| kind.key(t).is_ok_and(|k| k == key))
}

/// The values of a base record that vary by build (R-PROTO-11).
pub(crate) fn build_values(kind: Kind, table: &Table) -> Vec<String> {
    let own = kind.build_keys().iter();
    let mut found: Vec<_> = own
        .filter(|key| table.contains_key(**key))
        .map(|key| (*key).to_owned())
        .collect();
    // A constant's value varies by build only when the record says so.
    let per_build = table.get("per_build").and_then(Value::as_bool) == Some(true);
    if kind == Kind::Constant && per_build && table.contains_key("value") {
        found.push("value".to_owned());
    }
    if let Some((list, item_kind)) = kind.list() {
        let items = table.get(list).and_then(Value::as_array);
        for item in items.into_iter().flatten().filter_map(Value::as_table) {
            let key = item_kind.key(item).unwrap_or_default();
            let values = build_values(item_kind, item).into_iter();
            found.extend(values.map(|value| format!("{list}/{key}/{value}")));
        }
    }
    found
}

/// A layer says itself what its values are based on; it never inherits that from the base.
fn require_meta(kind: Kind, entry: &Table, path: &str, at: &Location) -> Result<(), LoadError> {
    let missing = ["source", "status"]
        .into_iter()
        .find(|key| kind.has_meta() && !entry.contains_key(*key));
    match missing {
        Some(key) => Err(LoadError::at(
            at,
            format!("{} `{path}`: missing field `{key}`", kind.name()),
        )),
        None => Ok(()),
    }
}

fn key_of(kind: Kind, entry: &Table, at: &Location) -> Result<String, LoadError> {
    kind.key(entry)
        .map_err(|reason| LoadError::at(at, format!("{}: {reason}", kind.name())))
}

fn tables<'a>(value: &'a Value, list: &str, at: &Location) -> Result<Vec<&'a Table>, LoadError> {
    value
        .as_array()
        .and_then(|items| items.iter().map(Value::as_table).collect())
        .ok_or_else(|| LoadError::at(at, format!("`{list}` is not a list of tables")))
}
