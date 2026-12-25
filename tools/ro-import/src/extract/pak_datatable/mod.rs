//! Extractor `pak_datatable` (group 14g, contract `docs/data/pak-datatable-extractor.md`): the DataTables
//! of `data/database/pak_mmo_datatables.jsonl`. One generic extractor for every table; a mapping block
//! selects one or more DataTables by path and shapes their rows with parameters.
//!
//! The file holds one record per pak path (origin `uexport`, rulings P66 and P68); a path that occurs
//! twice is an error. The records of other DataTables are dropped unread, so a change in a table no
//! block reads never blocks an import.

mod params;
mod row;
mod value;

use std::collections::{BTreeMap, BTreeSet};

use params::Params;
use row::{Notes, OutputRow, RowReader};
pub(super) use value::object_reference;
use value::string;

use super::catalog_enum::EnumCatalog;
use super::{ExtractContext, Extractor, Node, ParamSpec};
use crate::error::ImportError;

/// The registered extractor.
pub(crate) const EXTRACTOR: Extractor = Extractor {
    name: "pak_datatable",
    params: &[
        required("path"),
        required("row_struct"),
        optional("array"),
        optional("parent"),
        optional("child"),
        optional("drop"),
        optional("assert_default"),
        optional("key_field"),
        optional("row_enum"),
        optional("enum_fields"),
        optional("identical"),
        optional("identical_to"),
        optional("skip_rows"),
    ],
    run,
};

const fn required(name: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: true,
    }
}

const fn optional(name: &'static str) -> ParamSpec {
    ParamSpec {
        name,
        required: false,
    }
}

/// Dropped-list reasons.
const OTHER_TABLE: &str =
    "another DataTable of the file; read only by the mapping blocks that name its path";
const OTHER_LINE: &str = "another DataTable of the file; whole record, not parsed";
const LOADER_INFORMATION: &str =
    "loader information (object flags and class), the same for every DataTable";
const IDENTICAL: &str =
    "rows identical to the DataTable of `identical_to`; compared value by value";
const STRUCT_MODULE: &str = "module of the row struct; the struct name is checked (row_struct)";

/// The pak path prefix and suffix of a record, and the object path prefix that replaces them.
const PAK_PREFIX: &str = "RiseOnline/Content/";
const PAK_SUFFIX: &str = ".uasset";
const OBJECT_PREFIX: &str = "/Game/";

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let params = Params::read(ctx)?;
    let catalog = EnumCatalog::get().map_err(|e| ctx.fail(e))?;
    let files = ctx.files();
    let [file] = files.as_slice() else {
        return Err(ctx.fail(format!(
            "needs exactly one input file (pak_mmo_datatables.jsonl), got {}",
            files.len()
        )));
    };
    let mut seen = BTreeSet::new();
    let mut tables: BTreeMap<String, Vec<OutputRow>> = BTreeMap::new();
    let mut notes = Notes::default();
    let wanted = wanted_lines(&params);
    ctx.for_each_wanted_line(file, &wanted, OTHER_LINE, &mut |ctx, record| {
        let Some((object_path, rows)) = read_record(record, &params, catalog, &mut notes)? else {
            return Ok(());
        };
        for (pattern, reason) in notes.new_drops.drain(..) {
            ctx.drop_path(&pattern, reason);
        }
        if !seen.insert(object_path.clone()) {
            return Err(record.error(format!(
                "the DataTable `{object_path}` occurs twice; the file must hold one record per path"
            )));
        }
        tables.insert(object_path, rows);
        Ok(())
    })?;
    for path in &params.paths {
        if !tables.contains_key(path) {
            return Err(ctx.fail(format!("no DataTable {path} in {file}")));
        }
    }
    for path in &params.identical {
        if !tables.contains_key(path) {
            return Err(ctx.fail(format!("no DataTable {path} in {file}")));
        }
    }
    params.check_matched(ctx, &notes.matched)?;
    if let Some(original) = &params.identical_to {
        let kept = tables.get(original).map(Vec::as_slice).unwrap_or_default();
        for path in &params.identical {
            let copy = tables.get(path).map(Vec::as_slice).unwrap_or_default();
            if let Some(index) = first_difference(kept, copy) {
                return Err(ctx.fail(format!(
                    "{path} is no copy of {original} any more: output row {index} differs"
                )));
            }
        }
    }
    for path in &params.paths {
        for row in tables.remove(path).unwrap_or_default() {
            let fields = row
                .fields
                .iter()
                .map(|(name, value)| (name.as_str(), value.clone()))
                .collect();
            ctx.emit(row.place, fields)?;
        }
    }
    Ok(())
}

/// The first position at which two tables give different rows, the table name aside.
fn first_difference(kept: &[OutputRow], copy: &[OutputRow]) -> Option<usize> {
    let values = |row: &OutputRow| -> Vec<(String, crate::value::Scalar)> {
        row.fields
            .iter()
            .filter(|(name, _)| name.as_str() != row::TABLE)
            .map(|(name, value)| (name.as_str().to_owned(), value.clone()))
            .collect()
    };
    let shorter = kept.len().min(copy.len());
    kept.iter()
        .zip(copy)
        .position(|(a, b)| values(a) != values(b))
        .or_else(|| (kept.len() != copy.len()).then_some(shorter))
}

/// How many bytes at the start of a line are searched for its pak path.
const HEAD: usize = 4096;

/// Accepts the lines that may hold a selected DataTable, on their raw bytes: the exporter writes the
/// key `path` first, so a line whose head has the key but none of the quoted pak paths of the block is
/// another DataTable and is not parsed. A line whose head lacks the key is parsed (a selected table
/// that is skipped by mistake would fail the import as missing, never silently).
fn wanted_lines(params: &Params) -> impl Fn(&[u8]) -> bool {
    let needles: Vec<Vec<u8>> = params
        .read_paths()
        .map(|path| {
            let pak = path.strip_prefix(OBJECT_PREFIX).unwrap_or(path);
            format!("\"{PAK_PREFIX}{pak}{PAK_SUFFIX}\"").into_bytes()
        })
        .collect();
    move |line: &[u8]| {
        let head = line.get(..HEAD).unwrap_or(line);
        let contains = |needle: &[u8]| head.windows(needle.len()).any(|w| w == needle);
        !contains(b"\"path\"") || needles.iter().any(|n| contains(n))
    }
}

/// The object path and output rows of a record of a selected DataTable; `None` for any other record,
/// whose exports are dropped.
fn read_record(
    record: &Node,
    params: &Params,
    catalog: &EnumCatalog,
    notes: &mut Notes,
) -> Result<Option<(String, Vec<OutputRow>)>, ImportError> {
    let keys: Vec<&str> = record.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    if keys != ["path", "exports"] {
        return Err(record.error(format!(
            "a record must have exactly the keys path and exports, found {keys:?}"
        )));
    }
    let path_node = record.field("path")?;
    let pak_path = string(path_node)?;
    let object_path = pak_path
        .strip_prefix(PAK_PREFIX)
        .and_then(|p| p.strip_suffix(PAK_SUFFIX))
        .map(|p| format!("{OBJECT_PREFIX}{p}"))
        .ok_or_else(|| {
            path_node.error(format!(
                "`{pak_path}` is not `{PAK_PREFIX}<path>{PAK_SUFFIX}`"
            ))
        })?;
    let exports = record.field("exports")?;
    if !params.read_paths().any(|path| *path == object_path) {
        exports.drop_with(OTHER_TABLE);
        return Ok(None);
    }
    let [export] = exports.items()? else {
        return Err(exports.error("a DataTable record must have exactly one export"));
    };
    if string(export.field("Type")?)? != "DataTable" {
        return Err(export.error("the export of the record is not a DataTable"));
    }
    let table = object_path
        .rsplit('/')
        .next()
        .unwrap_or_default()
        .to_owned();
    let name = export.field("Name")?;
    if string(name)? != table {
        return Err(name.error(format!(
            "the export name differs from the table name `{table}`"
        )));
    }
    // The package name may differ from the pak path in letter case only: the paths
    // `Gameplay/DT_PlayerAwakening` and `PET/DT_PetInfoDB` hold packages `GamePlay/...` and `Pet/...`.
    let package = export.field("Package")?;
    if !string(package)?.eq_ignore_ascii_case(&object_path) {
        return Err(package.error(format!("the package differs from `{object_path}`")));
    }
    export.field("Flags")?.drop_with(LOADER_INFORMATION);
    export.field("Class")?.drop_with(LOADER_INFORMATION);
    check_row_struct(export.field("Properties")?.field("RowStruct")?, params)?;
    let reader = RowReader {
        params,
        catalog,
        object_path: &object_path,
        table: &table,
    };
    let mut rows = Vec::new();
    let stored = export.field("Rows")?;
    for (key, row) in stored.entries()? {
        if let Some(reason) = params.skipped_row(key) {
            notes.matched.note(key);
            row.drop_with(reason);
            continue;
        }
        rows.extend(reader.rows(key, row, notes)?);
    }
    if params.identical.contains(&object_path) {
        // read for the comparison in `run`, which refuses a difference; never output
        stored.drop_with(IDENTICAL);
    }
    Ok(Some((object_path, rows)))
}

/// `RowStruct.ObjectName` is `<Kind>'<Name>'`; `<Name>` must be `row_struct`.
fn check_row_struct(row_struct: &Node, params: &Params) -> Result<(), ImportError> {
    let object_name = row_struct.field("ObjectName")?;
    let text = string(object_name)?;
    let name = text
        .split_once('\'')
        .and_then(|(_, rest)| rest.strip_suffix('\''));
    if name != Some(params.row_struct.as_str()) {
        return Err(object_name.error(format!(
            "row struct {text}, expected `{}` (param row_struct)",
            params.row_struct
        )));
    }
    row_struct.field("ObjectPath")?.drop_with(STRUCT_MODULE);
    Ok(())
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "test")]

    use super::params::covers;

    #[test]
    fn a_path_covers_itself_and_everything_below_it() {
        assert!(covers("Scale", "Scale"));
        assert!(covers("Scale", "Scale.X"));
        assert!(!covers("Scale", "ScaleX"));
        assert!(!covers("Scale.X", "Scale"));
        assert!(covers("[].Hex", "[].Hex"));
        assert!(!covers("[].Hex", "Hex"));
    }
}
