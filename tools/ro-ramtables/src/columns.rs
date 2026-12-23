//! The column summary of the inventory (stored type, declared type, range, distinct count) and the
//! value helpers the extraction checks use.

use std::collections::BTreeSet;

use crate::build::TableSpec;
use crate::extract::LOAD_INDEX_COLUMN;
use crate::inventory::ColumnEntry;
use crate::reflect::{Field, Kind, Layout};
use crate::schema::Table;
use crate::value::Value;

pub(crate) fn int_of(v: &Value) -> Option<i64> {
    match v {
        Value::Int(i) => Some(*i),
        Value::UInt(u) => i64::try_from(*u).ok(),
        _ => None,
    }
}

pub(crate) fn is_default(v: &Value) -> bool {
    match v {
        Value::Null => true,
        Value::Bool(b) => !b,
        Value::Int(i) => *i == 0,
        Value::UInt(u) => *u == 0,
        Value::F32(f) => *f == 0.0,
        Value::F64(f) => *f == 0.0,
        Value::Str(s) => s.is_empty(),
        Value::Array(a) => a.is_empty(),
        Value::Object(m) => m.iter().all(|(_, v)| is_default(v)),
    }
}

fn stored_name(f: &Field) -> String {
    match &f.kind {
        Kind::Int(n) => format!("int{}", u32::from(*n) * 8),
        Kind::UInt(n) => format!("uint{}", u32::from(*n) * 8),
        Kind::Enum(n) => format!("enum{}", u32::from(*n) * 8),
        Kind::Bool { .. } => "bool".into(),
        Kind::Float => "float32".into(),
        Kind::Double => "float64".into(),
        Kind::Str => "string".into(),
        Kind::Name => "name".into(),
        Kind::Text => "text".into(),
        Kind::Object => "object_path".into(),
        Kind::SoftObject => "soft_object_path".into(),
        Kind::Struct(l) => format!("struct {}", l.name),
        Kind::Array(i) => format!("array of {}", stored_name(i)),
        Kind::Unsupported(c) => c.clone(),
    }
}

pub(crate) fn column_entries(
    t: &TableSpec,
    table: Option<&Table>,
    layout: &Layout,
    rows: &[Value],
) -> Vec<ColumnEntry> {
    let mut cols = Vec::new();
    for f in &layout.fields {
        let (name, decl) = match table {
            Some(tb) => match tb.column_ci(&f.name) {
                Some(c) => (c.name.clone(), Some(c.decl_type.clone())),
                None => continue,
            },
            None => (f.name.clone(), None),
        };
        let values: Vec<&Value> = rows.iter().filter_map(|r| r.get(&name)).collect();
        let distinct: BTreeSet<String> = values.iter().map(|v| v.to_json()).collect();
        let (mut min, mut max): (Option<&Value>, Option<&Value>) = (None, None);
        let mut lens: Option<(usize, usize)> = None;
        for v in &values {
            match v {
                Value::Int(_) | Value::UInt(_) | Value::F32(_) | Value::F64(_) => {
                    if min.is_none_or(|m| v.sort_cmp(m).is_lt()) {
                        min = Some(v);
                    }
                    if max.is_none_or(|m| v.sort_cmp(m).is_gt()) {
                        max = Some(v);
                    }
                }
                Value::Str(s) => {
                    let n = s.chars().count();
                    lens = Some(lens.map_or((n, n), |(a, b)| (a.min(n), b.max(n))));
                }
                _ => {}
            }
        }
        let num = |v: Option<&Value>| {
            v.and_then(|v| serde_json::from_str::<serde_json::Value>(&v.to_json()).ok())
        };
        let (min, max) = match lens {
            Some((a, b)) if min.is_none() => (
                Some(serde_json::Value::from(a)),
                Some(serde_json::Value::from(b)),
            ),
            _ => (num(min), num(max)),
        };
        cols.push(ColumnEntry {
            name,
            member: f.name.clone(),
            stored: stored_name(f),
            decl_type: decl,
            min,
            max,
            distinct: distinct.len() as u64,
        });
    }
    if t.emit_load_index {
        cols.push(ColumnEntry {
            name: LOAD_INDEX_COLUMN.into(),
            member: "TMap key".into(),
            stored: "int32".into(),
            decl_type: None,
            min: None,
            max: None,
            distinct: rows.len() as u64,
        });
    }
    cols
}
