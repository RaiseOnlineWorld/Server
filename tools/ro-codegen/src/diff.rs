//! What changed between the catalogs of two client builds (`ro-codegen diff`, K36, spec §18.4).
//!
//! Both catalogs are compared record by record as the TOML they are written in, so a key added to a
//! record type later is compared without a change here. A TCP message is its own record. Records are
//! matched by name; a TCP message or Socket.IO event whose name is gone is matched by its number (or
//! by its name in the other direction), so a changed number is one change and not two.
//!
//! Keys that only we use ([`NOTE_KEYS`]: phase, meaning, remarks, …) do not travel on the wire. A
//! difference in them is reported with [`ValueDiff::wire`] unset. `source` and `status` are not
//! compared; [`CatalogDiff::lost_verified`] and [`CatalogDiff::unproven`] say what they mean for the
//! implementation matrix: a record of the base layer is the same in both builds because both read
//! the same file, which proves nothing about the new client (spec §18.4).

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

use ro_util::ClientBuild;
use serde::Serialize;
use toml::{Table, Value};

use crate::kind::{Kind, event_key, opcode_key, rpc_key};
use crate::matrix::{MatrixRecord, records as matrix_records};
use crate::model::{Catalog, Meta, Status};
use crate::validate::ValidationError;

/// Keys that describe a record for us and are not on the wire. `name` is compared only where a record
/// was matched by its number: the names of TCP messages are ours.
const NOTE_KEYS: [&str; 15] = [
    "client_name",
    "group",
    "impl",
    "implemented_in_node",
    "meaning",
    "module",
    "name",
    "note",
    "opcode_name",
    "phase",
    "per_build",
    "range",
    "sensitive",
    "unit",
    "value_source",
];

/// Provenance: never compared as a value.
const PROVENANCE_KEYS: [&str; 4] = ["decision", "decision_reason", "source", "status"];

/// Why two catalogs could not be compared.
#[derive(Debug, thiserror::Error)]
pub enum DiffError {
    /// Without its layer a build has no handles, indices and checksums: every one would look removed.
    #[error("the catalog has no layer `builds/{0}`: there is nothing to compare for that build")]
    NoLayer(ClientBuild),
    /// A record could not be written as TOML (a bug of this module).
    #[error("{record}: {message}")]
    Record {
        /// The record.
        record: String,
        /// What failed.
        message: String,
    },
}

/// One value that differs. A missing side means that the value or entry is not there in that build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ValueDiff {
    /// The place in the record, for example `fields/RemoteRole/handle` or `values/PM_Fly/value`;
    /// `fields (order)` when the same entries are in another order.
    pub path: String,
    /// The value in the older build.
    pub from: Option<String>,
    /// The value in the newer build.
    pub to: Option<String>,
    /// Whether it can change bytes on the wire; unset for our own notes.
    pub wire: bool,
}

/// What happened to a record.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecordChange {
    /// Only the newer build has it.
    Added,
    /// Only the older build has it.
    Removed,
    /// Both have it, with these differences.
    Changed(Vec<ValueDiff>),
}

/// One record that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecordDiff {
    /// The record kind as validation names it, for example `rpc` or `tcp_message`.
    pub kind: &'static str,
    /// The key in the newer build, or in the older one for a removed record.
    pub key: String,
    /// The name without its number, for example `login_result`.
    pub name: String,
    /// What happened.
    pub change: RecordChange,
    /// The matrix row of a message, of the newer build if it is there (its `phase` and `impl` are
    /// the same file's in both).
    pub message: Option<MatrixRecord>,
    /// The ids of the messages and the names of the replicated classes that use this enum, struct or
    /// HTTP object, directly or through others, in either build.
    pub used_by: BTreeSet<String>,
    /// `file:line` of the record and of its build layer, relative to the catalog.
    pub at: Vec<String>,
}

impl RecordDiff {
    /// Whether something changed that can change bytes on the wire.
    pub fn is_wire(&self) -> bool {
        match &self.change {
            RecordChange::Added | RecordChange::Removed => true,
            RecordChange::Changed(values) => values.iter().any(|v| v.wire),
        }
    }
}

/// The differences between the catalogs of two builds.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CatalogDiff {
    /// The older build.
    pub from: ClientBuild,
    /// The newer build.
    pub to: ClientBuild,
    /// How many records of the older build were compared (vacuum guard of the caller).
    pub compared: usize,
    /// The records that differ, by kind and key.
    pub records: Vec<RecordDiff>,
    /// Matrix rows that were `verified` and no longer are, with the reason.
    pub lost_verified: BTreeMap<String, String>,
    /// Matrix rows that are `verified`, look the same and have no record in the layer of the newer
    /// build: nobody has checked them against the new client yet.
    pub unproven: BTreeSet<String>,
}

impl CatalogDiff {
    /// Whether no record differs. [`Self::unproven`] can still have entries.
    pub fn is_empty(&self) -> bool {
        self.records.is_empty()
    }
}

/// A record in the form that is compared.
struct Rec {
    kind: Kind,
    /// What identifies it across builds.
    id: String,
    /// What identifies it when the first is gone: its number, or its name without a direction.
    second_id: Option<String>,
    key: String,
    name: String,
    message: Option<String>,
    /// The status of its record in the build layer, if there is one.
    layer: Option<Status>,
    at: Vec<String>,
    table: Table,
}

/// Compares two catalogs. Both must have the layer of their build.
pub fn diff(from: &Catalog, to: &Catalog) -> Result<CatalogDiff, DiffError> {
    for catalog in [from, to] {
        let missing = |f: &ValidationError| matches!(f, ValidationError::NoBuildLayer { .. });
        if catalog.load_findings.iter().any(missing) {
            return Err(DiffError::NoLayer(catalog.build.clone()));
        }
    }
    let (old, new) = (collect(from)?, collect(to)?);
    let rows = |c: &Catalog| -> BTreeMap<String, MatrixRecord> {
        let rows = matrix_records(c).into_iter();
        rows.map(|r| (r.id.clone(), r)).collect()
    };
    let (old_rows, new_rows) = (rows(from), rows(to));
    let mut used_by = users(&old);
    for (used, by) in users(&new) {
        used_by.entry(used).or_default().extend(by);
    }

    let mut records = Vec::new();
    let mut lost: BTreeMap<String, String> = BTreeMap::new();
    let mut unproven = BTreeSet::new();
    for (a, b) in pair(&old, &new) {
        let Some(shown) = b.or(a) else { continue };
        let change = match (a, b) {
            (Some(a), Some(b)) => {
                let mut values = Vec::new();
                compare(a.kind, "", &a.table, &b.table, &mut values);
                if values.is_empty() {
                    None
                } else {
                    Some(RecordChange::Changed(values))
                }
            }
            (None, _) => Some(RecordChange::Added),
            (_, None) => Some(RecordChange::Removed),
        };
        let (old_row, new_row) = (row(a, &old_rows), row(b, &new_rows));
        let was_verified = old_row.is_some_and(|r| r.status == Status::Verified)
            && a.is_some_and(|a| a.layer.is_none_or(|s| s == Status::Verified));
        if let Some(row) = old_row.filter(|_| was_verified) {
            match new_row {
                None => {
                    lost.insert(row.id.clone(), "the message is gone".to_owned());
                }
                Some(now) if now.status != Status::Verified => {
                    let why = format!("its status is now `{}`", now.status.as_str());
                    lost.insert(now.id.clone(), why);
                }
                Some(now) => match b.and_then(|b| b.layer) {
                    Some(Status::Verified) => {}
                    Some(status) => {
                        let why = format!("its build layer is `{}`", status.as_str());
                        lost.insert(now.id.clone(), why);
                    }
                    None if from.build != to.build => {
                        unproven.insert(now.id.clone());
                    }
                    None => {}
                },
            }
        }
        let Some(change) = change else { continue };
        let record = RecordDiff {
            kind: shown.kind.name(),
            key: shown.key.clone(),
            name: shown.name.clone(),
            change,
            message: new_row.or(old_row).cloned(),
            used_by: used_by
                .get(&(shown.kind, shown.name.clone()))
                .cloned()
                .unwrap_or_default(),
            at: shown.at.clone(),
        };
        if record.is_wire() {
            let why = format!("{} `{}` changed", record.kind, record.key);
            // The id of a message changes with its opcode, so its own row is not looked up again.
            if let Some(message) = record.message.as_ref().filter(|_| was_verified) {
                lost.entry(message.id.clone())
                    .or_insert_with(|| why.clone());
            }
            for id in &record.used_by {
                let row = old_rows.get(id);
                if row.is_some_and(|r| r.status == Status::Verified) {
                    lost.entry(id.clone()).or_insert_with(|| why.clone());
                }
            }
        }
        records.push(record);
    }
    unproven.retain(|id| !lost.contains_key(id));
    records.sort_by(|a, b| (a.kind, &a.key).cmp(&(b.kind, &b.key)));
    Ok(CatalogDiff {
        from: from.build.clone(),
        to: to.build.clone(),
        compared: old.len(),
        records,
        lost_verified: lost,
        unproven,
    })
}

/// The matrix row of a message record.
fn row<'r>(
    record: Option<&Rec>,
    rows: &'r BTreeMap<String, MatrixRecord>,
) -> Option<&'r MatrixRecord> {
    rows.get(record?.message.as_ref()?)
}

/// Every record of a catalog.
fn collect(c: &Catalog) -> Result<Vec<Rec>, DiffError> {
    let mut out = Collector {
        catalog: c,
        records: Vec::new(),
    };
    for r in &c.enums {
        out.plain(Kind::Enum, &r.name, r, &r.meta)?;
    }
    for r in &c.structs {
        out.plain(Kind::Struct, &r.name, r, &r.meta)?;
    }
    for opcode in &c.tcp {
        let number = opcode_key(i64::from(opcode.id));
        for m in &opcode.sub_opcodes {
            let key = crate::generate::tcp_message_key(opcode, m);
            let mut rec = out.record(Kind::TcpMessage, &key, &m.name, m, &m.meta)?;
            rec.id = format!("{}.{}", opcode.name, m.name);
            rec.second_id = Some(key);
            rec.message = Some(format!("tcp:{:#04x}:{}", opcode.id, m.name));
            rec.at = out.places(Kind::TcpOpcode, &number);
            rec.table
                .insert("opcode".to_owned(), Value::String(number.clone()));
            rec.table
                .insert("opcode_name".to_owned(), opcode.name.clone().into());
            out.records.push(rec);
        }
        if opcode.sub_opcodes.is_empty() {
            let mut rec =
                out.record(Kind::TcpOpcode, &number, &opcode.name, opcode, &opcode.meta)?;
            rec.id.clone_from(&opcode.name);
            rec.second_id = Some(number);
            out.records.push(rec);
        }
    }
    for r in &c.udp_classes {
        out.plain(Kind::UdpClass, &r.name, r, &r.meta)?;
    }
    for r in &c.rpcs {
        let key = rpc_key(&r.class, &r.name);
        let mut rec = out.record(Kind::Rpc, &key, &r.name, r, &r.meta)?;
        rec.message = Some(format!("rpc:{key}"));
        out.records.push(rec);
    }
    for r in &c.nmt {
        let mut rec = out.record(Kind::Nmt, &r.name, &r.name, r, &r.meta)?;
        rec.message = Some(format!("nmt:{}", r.name));
        out.records.push(rec);
    }
    for r in &c.socketio_services {
        out.plain(Kind::SocketService, r.name.as_str(), r, &r.meta)?;
    }
    for r in &c.socketio_events {
        let key = event_key(r.service.as_str(), r.direction.as_str(), &r.name);
        let mut rec = out.record(Kind::SocketEvent, &key, &r.name, r, &r.meta)?;
        rec.second_id = Some(format!("{}.{}", r.service.as_str(), r.name));
        rec.message = Some(format!("socketio:{key}"));
        out.records.push(rec);
    }
    for r in &c.packets {
        out.plain(Kind::Packet, &r.name, r, &r.meta)?;
    }
    for r in &c.constants {
        out.plain(Kind::Constant, &r.name, r, &r.meta)?;
    }
    for r in &c.facts {
        out.plain(Kind::Fact, &r.key, r, &r.meta)?;
    }
    for r in &c.endpoints {
        let mut rec = out.record(Kind::Endpoint, &r.name, &r.name, r, &r.meta)?;
        rec.message = Some(format!("http:{}", r.name));
        out.records.push(rec);
    }
    for r in &c.http_objects {
        out.plain(Kind::HttpObject, &r.name, r, &r.meta)?;
    }
    Ok(out.records)
}

struct Collector<'c> {
    catalog: &'c Catalog,
    records: Vec<Rec>,
}

impl Collector<'_> {
    fn plain(
        &mut self,
        kind: Kind,
        name: &str,
        record: &impl Serialize,
        meta: &Meta,
    ) -> Result<(), DiffError> {
        let rec = self.record(kind, name, name, record, meta)?;
        self.records.push(rec);
        Ok(())
    }

    fn record(
        &self,
        kind: Kind,
        key: &str,
        name: &str,
        record: &impl Serialize,
        meta: &Meta,
    ) -> Result<Rec, DiffError> {
        let table = Table::try_from(record).map_err(|e| DiffError::Record {
            record: format!("{} `{key}`", kind.name()),
            message: e.to_string(),
        })?;
        Ok(Rec {
            kind,
            id: key.to_owned(),
            second_id: None,
            key: key.to_owned(),
            name: name.to_owned(),
            message: None,
            layer: meta.merged.as_ref().map(|m| m.layer.status),
            at: self.places(kind, key),
            table,
        })
    }

    fn places(&self, kind: Kind, key: &str) -> Vec<String> {
        self.catalog
            .origins
            .get(&(kind.name(), key.to_owned()))
            .into_iter()
            .flatten()
            .map(ToString::to_string)
            .collect()
    }
}

type Pair<'r> = (Option<&'r Rec>, Option<&'r Rec>);

/// Matches the records of two builds: by their id, and what is left over by the second id where it
/// is the only one of its kind on both sides.
fn pair<'r>(old: &'r [Rec], new: &'r [Rec]) -> Vec<Pair<'r>> {
    let by_id: BTreeMap<_, _> = new.iter().map(|r| ((r.kind, r.id.as_str()), r)).collect();
    let old_ids: BTreeSet<_> = old.iter().map(|r| (r.kind, r.id.as_str())).collect();
    let mut pairs = Vec::new();
    let mut gone = Vec::new();
    for r in old {
        match by_id.get(&(r.kind, r.id.as_str())) {
            Some(b) => pairs.push((Some(r), Some(*b))),
            None => gone.push(r),
        }
    }
    let mut come: Vec<&Rec> = new
        .iter()
        .filter(|r| !old_ids.contains(&(r.kind, r.id.as_str())))
        .collect();
    for &a in &gone {
        let index = come
            .iter()
            .position(|b| b.kind == a.kind && b.second_id == a.second_id)
            .filter(|_| is_single(&gone, a) && is_single(&come, a));
        match index {
            Some(index) => pairs.push((Some(a), Some(come.remove(index)))),
            None => pairs.push((Some(a), None)),
        }
    }
    pairs.extend(come.into_iter().map(|b| (None, Some(b))));
    pairs
}

/// Whether exactly one record of `list` has the second id of `r`.
fn is_single(list: &[&Rec], r: &Rec) -> bool {
    let same = list
        .iter()
        .filter(|o| o.kind == r.kind && o.second_id == r.second_id);
    r.second_id.is_some() && same.count() == 1
}

/// Collects the values of `a` and `b` that differ. `place` is empty or ends in `/`.
fn compare(kind: Kind, place: &str, a: &Table, b: &Table, out: &mut Vec<ValueDiff>) {
    let names: BTreeSet<&String> = a.keys().chain(b.keys()).collect();
    for name in names {
        if PROVENANCE_KEYS.contains(&name.as_str()) {
            continue;
        }
        let (from, to) = (a.get(name), b.get(name));
        if from == to {
            continue;
        }
        if let Some((list, item)) = kind.list().filter(|(list, _)| list == name) {
            compare_list(item, &format!("{place}{list}"), from, to, out);
            continue;
        }
        out.push(ValueDiff {
            path: format!("{place}{name}"),
            from: from.map(plain),
            to: to.map(plain),
            wire: !NOTE_KEYS.contains(&name.as_str()),
        });
    }
}

fn compare_list(
    item: Kind,
    path: &str,
    from: Option<&Value>,
    to: Option<&Value>,
    out: &mut Vec<ValueDiff>,
) {
    let (old, new) = (entries(item, from), entries(item, to));
    for (index, (key, entry)) in old.iter().enumerate() {
        match entry_of(&new, key) {
            Some(now) => compare(item, &format!("{path}/{key}/"), entry, now, out),
            None => out.push(ValueDiff {
                path: format!("{path}/{key}"),
                from: Some(describe(entry, index, old.len())),
                to: None,
                wire: true,
            }),
        }
    }
    for (index, (key, entry)) in new.iter().enumerate() {
        if entry_of(&old, key).is_none() {
            out.push(ValueDiff {
                path: format!("{path}/{key}"),
                from: None,
                to: Some(describe(entry, index, new.len())),
                wire: true,
            });
        }
    }
    let (a, b) = (common_keys(&old, &new), common_keys(&new, &old));
    if a != b {
        out.push(ValueDiff {
            path: format!("{path} (order)"),
            from: Some(a.join(", ")),
            to: Some(b.join(", ")),
            wire: true,
        });
    }
}

/// An entry of a list with its key.
type Entry<'t> = (String, &'t Table);

fn entry_of<'t>(list: &[Entry<'t>], key: &str) -> Option<&'t Table> {
    list.iter()
        .find(|(own, _)| own == key)
        .map(|(_, table)| *table)
}

/// The keys of `list` that `other` has too, in the order of `list`.
fn common_keys(list: &[Entry<'_>], other: &[Entry<'_>]) -> Vec<String> {
    list.iter()
        .filter(|(key, _)| entry_of(other, key).is_some())
        .map(|(key, _)| key.clone())
        .collect()
}

/// The entries of a list with their keys. An entry without a key cannot be loaded, so none is lost.
fn entries(kind: Kind, list: Option<&Value>) -> Vec<Entry<'_>> {
    let items = list.and_then(Value::as_array).into_iter().flatten();
    items
        .filter_map(Value::as_table)
        .map(|t| (kind.key(t).unwrap_or_default(), t))
        .collect()
}

/// What an added or removed entry is: its place and its wire values.
fn describe(entry: &Table, index: usize, count: usize) -> String {
    let values: Vec<String> = entry
        .iter()
        .filter(|(name, value)| {
            let name = name.as_str();
            !NOTE_KEYS.contains(&name) && !PROVENANCE_KEYS.contains(&name) && !value.is_array()
        })
        .map(|(name, value)| format!("{name} {}", plain(value)))
        .collect();
    format!(
        "place {} of {count}: {}",
        index.saturating_add(1),
        values.join(", ")
    )
}

/// A value as a person reads it: a string without quotes.
fn plain(value: &Value) -> String {
    match value {
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Which messages and replicated classes use an enum, struct or HTTP object.
fn users(records: &[Rec]) -> BTreeMap<(Kind, String), BTreeSet<String>> {
    let refs: BTreeMap<(Kind, &str), BTreeSet<(Kind, String)>> = records
        .iter()
        .map(|r| {
            let mut found = BTreeSet::new();
            references(r.kind, &r.table, &mut found);
            ((r.kind, r.id.as_str()), found)
        })
        .collect();
    let mut out: BTreeMap<(Kind, String), BTreeSet<String>> = BTreeMap::new();
    for r in records {
        let user = match (&r.message, r.kind) {
            (Some(id), _) => id.clone(),
            (None, Kind::UdpClass | Kind::Packet) => r.name.clone(),
            _ => continue,
        };
        let mut open: Vec<(Kind, String)> = refs
            .get(&(r.kind, r.id.as_str()))
            .into_iter()
            .flatten()
            .cloned()
            .collect();
        let mut seen = BTreeSet::new();
        while let Some(used) = open.pop() {
            if !seen.insert(used.clone()) {
                continue;
            }
            let inner = refs.get(&(used.0, used.1.as_str()));
            open.extend(inner.into_iter().flatten().cloned());
            out.entry(used).or_default().insert(user.clone());
        }
    }
    out
}

/// The records a table names directly: `enum = "X"`, and `enum:X`, `struct:X`, `object:X` and
/// `list:X` in a type, also as array elements. The struct names of TCP fields are not records: their
/// members stand in the message.
fn references(kind: Kind, table: &Table, out: &mut BTreeSet<(Kind, String)>) {
    let is_tcp = matches!(kind, Kind::TcpMessage | Kind::TcpOpcode);
    for (name, value) in table {
        match value {
            Value::String(text) if name == "enum" => {
                out.insert((Kind::Enum, text.clone()));
            }
            Value::String(text) if name == "type" && !is_tcp => {
                let mut ty = text.as_str();
                while let Some(element) = ty.strip_prefix("array:") {
                    ty = element;
                }
                let target = match ty.split_once(':') {
                    Some(("enum", x)) => Some((Kind::Enum, x)),
                    Some(("struct", x)) => Some((Kind::Struct, x)),
                    Some(("object" | "list", x)) => Some((Kind::HttpObject, x)),
                    _ => None,
                };
                out.extend(target.map(|(kind, x)| (kind, x.to_owned())));
            }
            Value::String(text)
                if kind == Kind::Endpoint
                    && matches!(name.as_str(), "request" | "response" | "error") =>
            {
                out.insert((Kind::HttpObject, text.clone()));
            }
            Value::Array(items) => {
                for item in items.iter().filter_map(Value::as_table) {
                    references(kind, item, out);
                }
            }
            _ => {}
        }
    }
}

impl fmt::Display for ValueDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match (&self.from, &self.to) {
            (Some(from), Some(to)) => write!(f, "{}: {from} -> {to}", self.path),
            (None, Some(to)) => write!(f, "{}: new ({to})", self.path),
            (Some(from), None) => write!(f, "{}: gone (was {from})", self.path),
            (None, None) => f.write_str(&self.path),
        }
    }
}

impl fmt::Display for CatalogDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "catalog {} -> {}: {} of {} records differ",
            self.from,
            self.to,
            self.records.len(),
            self.compared
        )?;
        for record in &self.records {
            let what = match &record.change {
                RecordChange::Added => "added",
                RecordChange::Removed => "removed",
                RecordChange::Changed(_) if record.is_wire() => "changed",
                RecordChange::Changed(_) => "changed (our notes only)",
            };
            writeln!(f, "{} {}: {what}", record.kind, record.key)?;
            if let RecordChange::Changed(values) = &record.change {
                for value in values {
                    writeln!(f, "  {value}")?;
                }
            }
        }
        writeln!(
            f,
            "matrix rows that lose `verified`: {}",
            self.lost_verified.len()
        )?;
        for (id, why) in &self.lost_verified {
            writeln!(f, "  {id}: {why}")?;
        }
        writeln!(
            f,
            "matrix rows `verified` for {} and not yet checked against {}: {}",
            self.from,
            self.to,
            self.unproven.len()
        )?;
        for id in &self.unproven {
            writeln!(f, "  {id}")?;
        }
        Ok(())
    }
}
