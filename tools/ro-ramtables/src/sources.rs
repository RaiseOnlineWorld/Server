//! Reading the raw rows of one table from its containers: game-DB maps, sharded maps and arrays (with
//! the reflected element struct), loaded data tables and arrays held by UObjects.

use crate::build::{ContainerKind, TableSpec};
use crate::error::{Error, Result};
use crate::extract::{INDEX_COLUMN, OBJECT_COLUMN, ROW_NAME_COLUMN};
use crate::inventory::{ContainerEntry, ElementEntry, Entry};
use crate::minidump::at as add;
use crate::reflect::{Kind, Layout};
use crate::ue::Ue;
use crate::value::Value;

/// Raw element: its TMap key (if any), owner info and decoded struct.
pub(crate) struct RawRow {
    /// Index of the container in `entry.containers`.
    pub(crate) container: usize,
    pub(crate) map_key: Option<i32>,
    pub(crate) prefix: Vec<(String, Value)>,
    pub(crate) value: Value,
}

fn hex(a: u64) -> String {
    format!("{a:#X}")
}

pub(crate) fn read_raw(
    ue: &Ue<'_>,
    t: &TableSpec,
    entry: &mut Entry,
) -> Result<(Layout, Vec<RawRow>)> {
    let mut raw = Vec::new();
    match t.container {
        ContainerKind::Map | ContainerKind::ShardedMap | ContainerKind::Array => {
            let sname = t
                .r#struct
                .as_deref()
                .ok_or_else(|| Error::Build(format!("{}: struct missing", t.name)))?;
            let layout = ue.layout(ue.find_struct(&t.package, sname)?)?;
            let (stride, value_offset) = if t.container == ContainerKind::Array {
                (layout.size, 0)
            } else {
                layout.map_element()
            };
            entry.element = Some(ElementEntry {
                r#struct: layout.name.clone(),
                size: layout.size,
                align: layout.align,
                stride,
                value_offset,
            });
            for &addr in &t.addresses {
                let (walk, counter) = match t.container {
                    ContainerKind::Map => (ue.walk_set(addr, stride)?, None),
                    ContainerKind::ShardedMap => {
                        let (w, c) = ue.walk_sharded(addr, stride)?;
                        (w, Some(i64::from(c)))
                    }
                    _ => (ue.walk_array(addr, stride)?, None),
                };
                entry.containers.push(ContainerEntry {
                    at: hex(addr),
                    declared: walk.declared,
                    read: walk.elements.len() as u64,
                    loader_counter: counter,
                });
                for el in walk.elements {
                    let map_key = if t.container == ContainerKind::Array {
                        None
                    } else {
                        Some(ue.dump.i32(el)?)
                    };
                    raw.push(RawRow {
                        container: entry.containers.len().saturating_sub(1),
                        map_key,
                        prefix: Vec::new(),
                        value: ue.decode_struct(add(el, value_offset)?, &layout)?,
                    });
                }
            }
            for &addr in &t.arrays {
                let walk = ue.walk_array(addr, layout.size)?;
                entry.containers.push(ContainerEntry {
                    at: hex(addr),
                    declared: walk.declared,
                    read: walk.elements.len() as u64,
                    loader_counter: None,
                });
                for el in walk.elements {
                    raw.push(RawRow {
                        container: entry.containers.len().saturating_sub(1),
                        map_key: None,
                        prefix: Vec::new(),
                        value: ue.decode_struct(el, &layout)?,
                    });
                }
            }
            Ok((layout, raw))
        }
        ContainerKind::Datatable => {
            let path = t
                .object
                .as_deref()
                .ok_or_else(|| Error::Build(format!("{}: object missing", t.name)))?;
            let obj = ue.find_object(path)?;
            let l = ue.layout;
            let layout = ue.layout(ue.dump.u64(add(obj, l.datatable_row_struct)?)?)?;
            // RowMap is TMap<FName, uint8*>: FName (8) + pointer (8) + hash link and index (8).
            let walk = ue.walk_set(add(obj, l.datatable_row_map)?, 24)?;
            entry.element = Some(ElementEntry {
                r#struct: layout.name.clone(),
                size: layout.size,
                align: layout.align,
                stride: 24,
                value_offset: 8,
            });
            entry.containers.push(ContainerEntry {
                at: path.to_owned(),
                declared: walk.declared,
                read: walk.elements.len() as u64,
                loader_counter: None,
            });
            for el in walk.elements {
                let name = ue.fname_at(el)?;
                let row = ue.dump.u64(add(el, 8)?)?;
                raw.push(RawRow {
                    container: entry.containers.len().saturating_sub(1),
                    map_key: None,
                    prefix: vec![(ROW_NAME_COLUMN.to_owned(), Value::Str(name))],
                    value: ue.decode_struct(row, &layout)?,
                });
            }
            Ok((layout, raw))
        }
        ContainerKind::ObjectArray => read_object_arrays(ue, t, entry),
    }
}

fn read_object_arrays(
    ue: &Ue<'_>,
    t: &TableSpec,
    entry: &mut Entry,
) -> Result<(Layout, Vec<RawRow>)> {
    let prop = t
        .property
        .as_deref()
        .ok_or_else(|| Error::Build(format!("{}: property missing", t.name)))?;
    let objects = match (&t.object, &t.class) {
        (Some(path), _) => vec![ue.find_object(path)?],
        (None, Some(class)) => ue.instances_of(class)?,
        (None, None) => return Err(Error::Build(format!("{}: object or class missing", t.name))),
    };
    let mut layout_seen: Option<Layout> = None;
    let mut raw = Vec::new();
    for obj in objects {
        let class = ue.dump.u64(add(obj, ue.layout.uobject_class)?)?;
        let class_layout = ue.layout(class)?;
        let field = class_layout
            .fields
            .iter()
            .find(|f| f.name == prop)
            .ok_or_else(|| Error::NotFound(format!("property {prop} of {}", class_layout.name)))?;
        let Kind::Array(inner) = &field.kind else {
            return Err(Error::invalid(
                obj,
                format!("{prop} is not an array property"),
            ));
        };
        let Kind::Struct(layout) = &inner.kind else {
            return Err(Error::invalid(
                obj,
                format!("{prop} is not an array of structs"),
            ));
        };
        let path = ue.object_path(obj)?;
        let walk = ue.walk_array(add(obj, field.offset)?, layout.size)?;
        entry.containers.push(ContainerEntry {
            at: path.clone(),
            declared: walk.declared,
            read: walk.elements.len() as u64,
            loader_counter: None,
        });
        for (i, el) in walk.elements.iter().enumerate() {
            let prefix = vec![
                (OBJECT_COLUMN.to_owned(), Value::Str(path.clone())),
                (INDEX_COLUMN.to_owned(), Value::UInt(i as u64)),
            ];
            raw.push(RawRow {
                container: entry.containers.len().saturating_sub(1),
                map_key: None,
                prefix,
                value: ue.decode_struct(*el, layout)?,
            });
        }
        if layout_seen.is_none() {
            entry.element = Some(ElementEntry {
                r#struct: layout.name.clone(),
                size: layout.size,
                align: layout.align,
                stride: layout.size,
                value_offset: 0,
            });
            layout_seen = Some((**layout).clone());
        }
    }
    let layout = layout_seen
        .ok_or_else(|| Error::NotFound(format!("{}: no object holds {prop}", t.name)))?;
    Ok((layout, raw))
}
