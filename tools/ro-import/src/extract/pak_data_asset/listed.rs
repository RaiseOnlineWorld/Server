//! The parameter `listed_active`: the DataTable that lists the assets of a class and switches each one on
//! (row struct `RiseDataAssetList`). Its rows are compared with the assets, never output.

use std::collections::BTreeSet;

use super::super::{ExtractContext, Node};
use super::{PACKAGE_PREFIX, PACKAGE_SUFFIX, asset_reference, text};
use crate::error::ImportError;
use crate::value::Scalar;

const OTHER_TABLE: &str = "another DataTable of the file; the block reads only its list of assets";
const LOADER_INFORMATION: &str = "loader information of the DataTable";
const CHECKED: &str =
    "the list of active assets; compared with the assets of the class, not imported";
const OBJECT_PREFIX: &str = "/Game/";
const ROW_STRUCT: &str = "Class'RiseDataAssetList'";
/// How many bytes at the start of a line hold its pak path (the exporter writes `path` first).
const HEAD: usize = 4096;

/// Refuses a list that names other assets than `assets`, names one twice or switches one off.
pub(super) fn check(
    ctx: &mut ExtractContext<'_>,
    file: &str,
    table: &str,
    assets: &BTreeSet<&str>,
) -> Result<(), ImportError> {
    let package = table.strip_prefix(OBJECT_PREFIX).unwrap_or(table);
    let pak_path = format!("{PACKAGE_PREFIX}{package}{PACKAGE_SUFFIX}");
    let needle = format!("\"{pak_path}\"").into_bytes();
    let wanted = move |line: &[u8]| {
        let head = line.get(..HEAD).unwrap_or(line);
        head.windows(needle.len()).any(|w| w == needle)
    };
    let mut listed: Option<BTreeSet<String>> = None;
    ctx.for_each_wanted_line(file, &wanted, OTHER_TABLE, &mut |_, record| {
        let path = record.field("path")?;
        if text(path)? != pak_path {
            return Err(path.error(format!("expected `{pak_path}`")));
        }
        if listed.is_some() {
            return Err(path.error(format!("the DataTable `{table}` occurs twice")));
        }
        let exports = record.field("exports")?;
        let [export] = exports.items()? else {
            return Err(exports.error("a DataTable record must have exactly one export"));
        };
        listed = Some(active_assets(export)?);
        Ok(())
    })?;
    let Some(listed) = listed else {
        return Err(ctx.fail(format!("no DataTable {table} in {file}")));
    };
    let listed: BTreeSet<&str> = listed.iter().map(String::as_str).collect();
    if let Some(asset) = assets.symmetric_difference(&listed).next() {
        let what = if assets.contains(asset) {
            "is not in"
        } else {
            "is no asset of the class, but is in"
        };
        return Err(ctx.fail(format!("`{asset}` {what} the list {table}")));
    }
    Ok(())
}

/// The assets the table names, every one of them switched on.
fn active_assets(export: &Node) -> Result<BTreeSet<String>, ImportError> {
    for key in ["Type", "Name", "Flags", "Class", "Package"] {
        export.field(key)?.drop_with(LOADER_INFORMATION);
    }
    let row_struct = export.field("Properties")?.field("RowStruct")?;
    let name = row_struct.field("ObjectName")?;
    if text(name)? != ROW_STRUCT {
        return Err(name.error(format!("the row struct is not {ROW_STRUCT}")));
    }
    row_struct
        .field("ObjectPath")?
        .drop_with(LOADER_INFORMATION);
    let rows = export.field("Rows")?;
    let mut assets = BTreeSet::new();
    for (key, row) in rows.entries()? {
        let reference = row.field("AssetData")?;
        let Scalar::Text(asset) = asset_reference(reference)? else {
            return Err(reference.error(format!("the row `{key}` names no asset")));
        };
        let active = row.field("IsActiveAsset")?;
        if active.scalar()? != Scalar::Bool(true) {
            return Err(active.error(format!(
                "`{asset}` is switched off in the client (`listed_active`); decide what the server does before importing it"
            )));
        }
        if !assets.insert(asset.clone()) {
            return Err(reference.error(format!("`{asset}` is listed twice")));
        }
    }
    rows.drop_with(CHECKED);
    Ok(assets)
}
