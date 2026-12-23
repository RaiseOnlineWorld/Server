//! One DataTable row to output rows (`docs/data/pak-datatable-extractor.md` section 3): row mode gives
//! one output row, array mode one output row per element of each exploded array.
//!
//! Values that are not output are never marked dropped one by one: their path in the record, with
//! `*` for the row key and `[*]` for array positions, goes to the dropped list as a pattern, so the
//! list names each path once with the number of values (`exports[*].Rows.*.Image`).

use std::collections::{BTreeMap, BTreeSet};

use super::params::{Matched, Params};
use super::value::{Parts, Shape, enum_member, is_default, plain, shape};
use crate::error::ImportError;
use crate::extract::catalog_enum::EnumCatalog;
use crate::extract::{Node, Place};
use crate::value::Scalar;

/// The output field that names the DataTable when a block outputs several.
pub(super) const TABLE: &str = "_table";
/// Dropped-list reasons of the walk.
const ASSERTED: &str = "default in every row; checked";
const CHILD: &str = "exploded by another block of this mapping";

/// The element path prefix (`[].Hex`), and the path of a scalar element (`[]`).
const ELEMENT: &str = "[]";
/// The record path of a row, with `*` for the row key.
const ROW_PATTERN: &str = "exports[*].Rows.*";

/// One output row.
#[derive(Debug)]
pub(super) struct OutputRow {
    pub place: Place,
    pub fields: Vec<(String, Scalar)>,
}

/// What the walk notes beside the rows: the declared paths that matched, and the dropped-list
/// patterns (each pattern once).
#[derive(Debug, Default)]
pub(super) struct Notes {
    pub matched: Matched,
    known: BTreeSet<String>,
    /// Patterns not yet handed to the extract context.
    pub new_drops: Vec<(String, &'static str)>,
}

impl Notes {
    fn drop(&mut self, pattern: String, reason: &'static str) {
        if self.known.insert(pattern.clone()) {
            self.new_drops.push((pattern, reason));
        }
    }
}

/// What a row is read with.
pub(super) struct RowReader<'a> {
    pub params: &'a Params,
    pub catalog: &'a EnumCatalog,
    /// `/Game/...` path of the DataTable.
    pub object_path: &'a str,
    /// Last path segment, the value of `_table`.
    pub table: &'a str,
}

/// The parts of a row found by the walk.
#[derive(Default)]
struct Walked<'n> {
    /// Row mode: the output fields.
    fields: Vec<(String, Scalar)>,
    /// `^<path>` fields, in row order.
    parents: Vec<(String, Scalar)>,
    /// The exploded arrays by row path.
    arrays: BTreeMap<String, &'n [Node]>,
    key: Option<Scalar>,
}

impl RowReader<'_> {
    /// The output rows of the DataTable row `key`.
    pub fn rows(
        &self,
        key: &str,
        row: &Node,
        notes: &mut Notes,
    ) -> Result<Vec<OutputRow>, ImportError> {
        let mut walked = Walked::default();
        let Shape::Struct(members) = shape(row)? else {
            return Err(row.error("a DataTable row must be an object"));
        };
        self.walk(members, "", &mut walked, notes)?;
        self.check_key(key, row, walked.key.as_ref())?;
        let mut leading = vec![("_row".to_owned(), Scalar::Text(key.to_owned()))];
        if self.params.several_tables() {
            leading.push((TABLE.to_owned(), Scalar::Text(self.table.to_owned())));
        }
        if let Some(enum_name) = &self.params.row_enum {
            let value = self
                .catalog
                .value(enum_name, &format!("{enum_name}::{key}"))
                .map_err(|e| row.error(format!("row_enum: {e}")))?;
            leading.push(("_row_enum".to_owned(), Scalar::integer(value)));
        }
        let location = format!("{}#{key}", self.object_path);
        if self.params.arrays.is_empty() {
            leading.append(&mut walked.fields);
            return Ok(vec![OutputRow {
                place: place(row, location),
                fields: leading,
            }]);
        }
        for parent in &self.params.parents {
            let found = walked
                .parents
                .iter()
                .any(|(name, _)| name.strip_prefix('^') == Some(parent.as_str()));
            if !found {
                return Err(row.error(format!("parent `{parent}` not found in row `{key}`")));
            }
        }
        let mut rows = Vec::new();
        for entry in &self.params.arrays {
            let mut lists = Vec::new();
            for part in &entry.parts {
                let list = walked
                    .arrays
                    .get(part)
                    .ok_or_else(|| row.error(format!("array `{part}` not found in row `{key}`")))?;
                lists.push((part.as_str(), *list));
            }
            let length = lists.first().map_or(0, |(_, list)| list.len());
            if lists.iter().any(|(_, list)| list.len() != length) {
                return Err(row.error(format!(
                    "parallel arrays {} have different lengths",
                    entry.name
                )));
            }
            for index in 0..length {
                let mut fields = leading.clone();
                fields.push(("_array".to_owned(), Scalar::Text(entry.name.clone())));
                let position =
                    i64::try_from(index).map_err(|_| row.error("array position out of range"))?;
                fields.push(("_index".to_owned(), Scalar::integer(position)));
                fields.extend(walked.parents.iter().cloned());
                let single = lists.len() == 1;
                for (part, list) in &lists {
                    let element = list
                        .get(index)
                        .ok_or_else(|| row.error("array element out of range"))?;
                    if single {
                        self.element(element, part, &mut fields, notes)?;
                    } else {
                        let value = match shape(element)? {
                            Shape::Struct(_) | Shape::List(_) => {
                                return Err(element.error(format!(
                                    "parallel arrays {} must hold scalar elements",
                                    entry.name
                                )));
                            }
                            other => self.decoded(element, other, ELEMENT, Some(part), notes)?,
                        };
                        fields.push(((*part).to_owned(), value));
                    }
                }
                rows.push(OutputRow {
                    place: place(row, format!("{location}.{}[{index}]", entry.name)),
                    fields,
                });
            }
        }
        Ok(rows)
    }

    /// Walks the members of a struct at row path `prefix` (empty for the row itself).
    fn walk<'n>(
        &self,
        members: &'n [(String, Node)],
        prefix: &str,
        walked: &mut Walked<'n>,
        notes: &mut Notes,
    ) -> Result<(), ImportError> {
        let params = self.params;
        for (member, value) in members {
            reserved(member, value)?;
            let path = join(prefix, member);
            if self.skipped(&path, None, value, notes)? {
                continue;
            }
            if params.is_exploded(&path) {
                let Shape::List(items) = shape(value)? else {
                    return Err(value.error(format!("exploded path `{path}` is not an array")));
                };
                walked.arrays.insert(path, items);
                continue;
            }
            if params.parents.contains(&path) {
                notes.matched.note(&path);
                let scalar = self.leaf(value, &path, None, notes)?;
                walked.parents.push((format!("^{path}"), scalar));
                continue;
            }
            if params.key_field.as_deref() == Some(path.as_str()) {
                walked.key = Some(self.leaf(value, &path, None, notes)?);
                continue;
            }
            match shape(value)? {
                Shape::Struct(inner) => self.walk(inner, &path, walked, notes)?,
                Shape::List(_) => {
                    return Err(value.error(format!(
                        "array {path} is not exploded, dropped, asserted default or child"
                    )));
                }
                Shape::Scalar(_) | Shape::Special(..) if !params.arrays.is_empty() => {
                    return Err(value.error(format!(
                        "row path {path} is neither parent, exploded, dropped, asserted nor child"
                    )));
                }
                Shape::Scalar(_) | Shape::Special(..) => {
                    let scalar = self.leaf(value, &path, None, notes)?;
                    walked.fields.push((path, scalar));
                }
            }
        }
        Ok(())
    }

    /// The output fields of one element of the array at row path `array`.
    fn element(
        &self,
        element: &Node,
        array: &str,
        fields: &mut Vec<(String, Scalar)>,
        notes: &mut Notes,
    ) -> Result<(), ImportError> {
        match shape(element)? {
            Shape::Struct(members) => self.element_members(members, "", array, fields, notes),
            Shape::List(_) => Err(element.error("an exploded array holds arrays")),
            Shape::Scalar(_) | Shape::Special(..) => {
                let value = self.leaf(element, ELEMENT, Some(array), notes)?;
                fields.push(("_value".to_owned(), value));
                Ok(())
            }
        }
    }

    /// The members of a struct element at relative path `prefix`; their paths in the parameters are
    /// `[].<relative path>`.
    fn element_members(
        &self,
        members: &[(String, Node)],
        prefix: &str,
        array: &str,
        fields: &mut Vec<(String, Scalar)>,
        notes: &mut Notes,
    ) -> Result<(), ImportError> {
        for (member, value) in members {
            reserved(member, value)?;
            let relative = join(prefix, member);
            let path = format!("{ELEMENT}.{relative}");
            if self.skipped(&path, Some(array), value, notes)? {
                continue;
            }
            match shape(value)? {
                Shape::Struct(inner) => {
                    self.element_members(inner, &relative, array, fields, notes)?;
                }
                Shape::List(_) => {
                    return Err(value.error(format!(
                        "nested array {path} inside an exploded element is not dropped or asserted"
                    )));
                }
                Shape::Scalar(_) | Shape::Special(..) => {
                    let scalar = self.leaf(value, &path, Some(array), notes)?;
                    fields.push((relative, scalar));
                }
            }
        }
        Ok(())
    }

    /// Puts the value on the dropped list if `drop`, `assert_default` or `child` covers `path`; `true`
    /// if it did. An asserted value is read and must be the default.
    fn skipped(
        &self,
        path: &str,
        array: Option<&str>,
        value: &Node,
        notes: &mut Notes,
    ) -> Result<bool, ImportError> {
        let (declared, reason) = if let Some((declared, reason)) = self.params.dropped(path) {
            (declared, reason)
        } else if let Some(declared) = self.params.asserted(path) {
            if !is_default(value)? {
                return Err(value.error(format!(
                    "assert_default `{declared}`: {path} is not the default"
                )));
            }
            (declared, ASSERTED)
        } else if let Some(declared) = self.params.child(path) {
            (declared, CHILD)
        } else {
            return Ok(false);
        };
        notes.matched.note(declared);
        notes.drop(pattern(path, array), reason);
        Ok(true)
    }

    /// The scalar at `path` (in the element of `array` for an element path): an enum member when
    /// `enum_fields` declares the path.
    fn leaf(
        &self,
        value: &Node,
        path: &str,
        array: Option<&str>,
        notes: &mut Notes,
    ) -> Result<Scalar, ImportError> {
        if self.params.enum_fields.iter().any(|e| e == path) {
            notes.matched.note(path);
            return enum_member(value, self.catalog);
        }
        let shape = shape(value)?;
        if let Shape::Struct(_) | Shape::List(_) = shape {
            return Err(value.error(format!("{path} must be a single value")));
        }
        self.decoded(value, shape, path, array, notes)
    }

    /// The value of a scalar or special shape; the unused members of a special value go to the
    /// dropped list.
    fn decoded(
        &self,
        value: &Node,
        shape: Shape<'_>,
        path: &str,
        array: Option<&str>,
        notes: &mut Notes,
    ) -> Result<Scalar, ImportError> {
        match shape {
            Shape::Scalar(scalar) => plain(value, scalar),
            Shape::Special(scalar, parts) => {
                note_parts(parts, &pattern(path, array), notes);
                Ok(scalar)
            }
            Shape::Struct(_) | Shape::List(_) => {
                Err(value.error(format!("{path} must be a single value")))
            }
        }
    }

    /// `key_field`: its value, written as text, must equal the row key.
    fn check_key(&self, key: &str, row: &Node, value: Option<&Scalar>) -> Result<(), ImportError> {
        let Some(field) = &self.params.key_field else {
            return Ok(());
        };
        let text = match value {
            None => return Err(row.error(format!("key_field `{field}` is missing in row `{key}`"))),
            Some(Scalar::Text(text)) => text.clone(),
            Some(Scalar::Number(number)) => number.to_string(),
            Some(other) => {
                return Err(row.error(format!(
                    "key_field `{field}` is {}, not a text or number",
                    other.describe()
                )));
            }
        };
        if text != key {
            return Err(row.error(format!(
                "key_field `{field}` = `{text}` differs from the row key `{key}`"
            )));
        }
        Ok(())
    }
}

fn note_parts(parts: Parts, base: &str, notes: &mut Notes) {
    for (member, reason) in parts {
        notes.drop(format!("{base}.{member}"), reason);
    }
}

/// The dropped-list pattern of a row path, or of an element path (`[]`, `[].X`) of the array at row
/// path `array`.
fn pattern(path: &str, array: Option<&str>) -> String {
    match (path.strip_prefix(ELEMENT), array) {
        (Some(rest), Some(array)) => format!("{ROW_PATTERN}.{array}[*]{rest}"),
        _ => format!("{ROW_PATTERN}.{path}"),
    }
}

fn join(prefix: &str, member: &str) -> String {
    if prefix.is_empty() {
        member.to_owned()
    } else {
        format!("{prefix}.{member}")
    }
}

/// Member names starting with `_` or `^` would collide with the output fields.
fn reserved(member: &str, value: &Node) -> Result<(), ImportError> {
    if member.starts_with('_') || member.starts_with('^') {
        return Err(value.error(format!(
            "struct member name `{member}` is reserved for output fields"
        )));
    }
    Ok(())
}

fn place(node: &Node, location: String) -> Place {
    let at = node.place();
    Place {
        file: at.file,
        line: at.line,
        path: Some(location),
    }
}
