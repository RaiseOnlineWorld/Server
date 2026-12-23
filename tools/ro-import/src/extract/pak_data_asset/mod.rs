//! Extractor `pak_data_asset` (group 14i, `docs/data/profession-sources.md` section 3): the data assets
//! of `data/assets/pak_data_assets.jsonl` (recipes, career curves, dismantle rules, fish, rods,
//! gathering tools), one output row per asset or per element of the exploded arrays.
//!
//! A mapping block selects one export class (`class`) and names every member it knows: the scalar
//! members with their native class default (`fields`; UE stores only values that differ from the
//! class default object, section 3a), the element members of the exploded arrays (`element_fields`),
//! the members it does not output (`drop`, or `assert_default` when they must stay at their default)
//! and the arrays another mapping explodes (`child`). A stored member that is none of these fails the
//! import, so a new client member never disappears silently. `Outer.Inner` explodes an array inside
//! the elements of another one.
//! Values are decoded as `pak_datatable` decodes them (`pak-datatable-extractor.md` section 4).
//!
//! The file holds one record per pak path (the `uexport` origin, ruling P66): a path that occurs twice
//! is an error. Assets are emitted in the byte order of their object paths.

use std::collections::{BTreeMap, BTreeSet};

use self::params::{ArrayPath, ELEMENT, Spec, VALUE, covers, matches};
use super::catalog_enum::EnumCatalog;
use super::{ExtractContext, Extractor, Node, ParamSpec, Place};
use crate::error::ImportError;
use crate::value::Scalar;

mod listed;
mod params;

/// The registered extractor.
pub(crate) const EXTRACTOR: Extractor = Extractor {
    name: "pak_data_asset",
    params: &[
        ParamSpec {
            name: "class",
            required: true,
        },
        ParamSpec {
            name: "fields",
            required: false,
        },
        ParamSpec {
            name: "array",
            required: false,
        },
        ParamSpec {
            name: "parent",
            required: false,
        },
        ParamSpec {
            name: "element_fields",
            required: false,
        },
        ParamSpec {
            name: "enum_fields",
            required: false,
        },
        ParamSpec {
            name: "zero_is_null",
            required: false,
        },
        ParamSpec {
            name: "assert_default",
            required: false,
        },
        ParamSpec {
            name: "expect",
            required: false,
        },
        ParamSpec {
            name: "listed_active",
            required: false,
        },
        ParamSpec {
            name: "drop",
            required: false,
        },
        ParamSpec {
            name: "child",
            required: false,
        },
    ],
    run,
};

const OTHER_EXPORT: &str = "export of another class: read by the mappings of that class, or not mapped (Blueprints, widgets, textures, functions and DataTables matched by the export filter)";
const LOADER_INFORMATION: &str = "loader information, the same for every asset of the class";
const CHILD: &str = "exploded by another mapping";
const ASSERTED: &str = "default in every asset; checked";
const EXPECTED: &str =
    "holds the value the mapping expects (`expect`) in every asset; checked, not imported";
const OUTER_MEMBER: &str = "member of the outer element; output by the mapping of the outer array";
const PARENT_MEMBER: &str =
    "member of the asset, named in `fields`; output by the mapping of the asset row";
const LOCALIZATION_KEY: &str = "localization key of the text; the client translates itself";
const LOCALIZED_STRING: &str = "equal to SourceString (checked for every text)";
const NULL_TEXT: &str =
    "text without a value (CultureInvariantString null), output as an empty string";
const REFERENCE_CLASS: &str =
    "class name of the object reference; the object path names the object";
const EMPTY_SUB_PATH: &str = "empty sub path of a soft object path (checked)";

/// Prefix and suffix of the pak paths of the records.
const PACKAGE_PREFIX: &str = "RiseOnline/Content/";
const PACKAGE_SUFFIX: &str = ".uasset";
/// The keys of every export of a selected class.
const EXPORT_KEYS: [&str; 6] = ["Type", "Name", "Flags", "Class", "Package", "Properties"];
/// Keys that mark a JSON object as a reference or text form, never as a struct.
const RESERVED_KEYS: [&str; 13] = [
    "ObjectName",
    "ObjectPath",
    "AssetPathName",
    "SubPathString",
    "Namespace",
    "Key",
    "SourceString",
    "LocalizedString",
    "CultureInvariantString",
    "TableId",
    "HistoryType",
    "TagName",
    "GameplayTags",
];

fn run(ctx: &mut ExtractContext<'_>) -> Result<(), ImportError> {
    let spec = Spec::read(ctx)?;
    let catalog = EnumCatalog::get().map_err(|e| ctx.fail(e))?;
    let files = ctx.files();
    // the byte order of the paths puts the assets before the DataTables
    let (file, list) = match (files.as_slice(), &spec.listed_active) {
        ([file], None) => (file, None),
        ([file, tables], Some(table)) => (file, Some((tables, table))),
        (files, _) => {
            return Err(ctx.fail(format!(
                "needs pak_data_assets.jsonl, and pak_mmo_datatables.jsonl with `listed_active` only; got {} files",
                files.len()
            )));
        }
    };
    let mut seen = BTreeSet::new();
    let mut assets: BTreeMap<String, Vec<Row>> = BTreeMap::new();
    ctx.for_each_line(file, &mut |_, record| {
        let path_node = record.field("path")?;
        let path = text(path_node)?;
        if !path.starts_with(PACKAGE_PREFIX) || !path.ends_with(PACKAGE_SUFFIX) {
            return Err(path_node.error(format!("`{path}` is no pak package path")));
        }
        if !seen.insert(path.clone()) {
            return Err(path_node.error(format!(
                "the pak path `{path}` occurs twice; the file must hold one record per path"
            )));
        }
        for export in record.field("exports")?.items()? {
            if text(export.field("Type")?)? != spec.class {
                export.drop_with(OTHER_EXPORT);
                continue;
            }
            let (object_path, rows) = asset_rows(export, &spec, catalog)?;
            if assets.insert(object_path.clone(), rows).is_some() {
                return Err(export.error(format!("the asset `{object_path}` occurs twice")));
            }
        }
        Ok(())
    })?;
    if assets.is_empty() {
        return Err(ctx.fail(format!("no export of the class `{}`", spec.class)));
    }
    if let Some((tables, table)) = list {
        let names = assets.keys().map(String::as_str).collect();
        listed::check(ctx, tables, table, &names)?;
    }
    for row in assets.into_values().flatten() {
        let fields = row
            .fields
            .iter()
            .map(|(name, value)| (name.as_str(), value.clone()))
            .collect();
        ctx.emit(row.place, fields)?;
    }
    Ok(())
}

/// One output row.
struct Row {
    place: Place,
    fields: Vec<(String, Scalar)>,
}

/// The rows of one asset export, and its object path `<package>.<name>`.
fn asset_rows(
    export: &Node,
    spec: &Spec,
    catalog: &EnumCatalog,
) -> Result<(String, Vec<Row>), ImportError> {
    for (key, value) in export.entries()? {
        if !EXPORT_KEYS.contains(&key.as_str()) {
            return Err(value.error(format!("unknown export key `{key}`")));
        }
    }
    export.field("Flags")?.drop_with(LOADER_INFORMATION);
    export.field("Class")?.drop_with(LOADER_INFORMATION);
    let object_path = format!(
        "{}.{}",
        text(export.field("Package")?)?,
        text(export.field("Name")?)?
    );
    let asset = Scalar::Text(object_path.clone());
    // an asset that stores no member has no `Properties`: every member takes its default
    let entries: &[(String, Node)] = match export.get("Properties")? {
        Some(properties) => properties.entries()?,
        None => &[],
    };
    let mut scalars = BTreeMap::new();
    let mut arrays: BTreeMap<&str, &[Node]> = BTreeMap::new();
    for (key, node) in entries {
        if skipped(node, key, spec, catalog)? {
            continue;
        }
        if spec.arrays.iter().any(|a| a.outer == *key) {
            arrays.insert(key.as_str(), node.items()?);
        } else if node.items().is_ok() {
            return Err(node.error(format!(
                "the array `{key}` is neither exploded (`array`), a `child` nor dropped"
            )));
        } else if spec.arrays.is_empty() {
            decode(node, key, spec, false, catalog, &mut scalars)?;
        } else if spec.fields.iter().any(|(name, _)| covers(key, name)) {
            // array mode: the asset row is another mapping's; its members are named, not decoded
            node.drop_with(PARENT_MEMBER);
        } else {
            return Err(node.error(format!(
                "the stored member `{key}` of `{object_path}` is neither in `fields`, `drop` nor `child`"
            )));
        }
    }
    for (name, _) in &spec.expected {
        if !entries.iter().any(|(key, _)| key == name) {
            return Err(export.error(format!(
                "`{object_path}` does not store `{name}`, which the mapping expects (`expect`)"
            )));
        }
    }
    for path in scalars.keys() {
        if !spec.fields.iter().any(|(name, _)| name == path) {
            return Err(export.error(format!(
                "the stored member `{path}` of `{object_path}` is neither in `fields`, `drop` nor `child`"
            )));
        }
    }
    if spec.arrays.is_empty() {
        let mut fields = vec![("_asset".to_owned(), asset)];
        for (name, default) in &spec.fields {
            let value = scalars.remove(name).unwrap_or_else(|| default.clone());
            fields.push((name.clone(), spec.null_if_zero(name, value)));
        }
        let row = Row {
            place: export.place(),
            fields,
        };
        return Ok((object_path, vec![row]));
    }
    let mut rows = Vec::new();
    for array in &spec.arrays {
        let Some(items) = arrays.get(array.outer.as_str()) else {
            continue;
        };
        let source = ElementSource {
            spec,
            catalog,
            array,
            object_path: &object_path,
        };
        for (index, item) in items.iter().enumerate() {
            match &array.inner {
                None => rows.push(source.row(item, vec![position("_index", index)])?),
                Some(inner) => rows.extend(source.nested_rows(item, index, inner)?),
            }
        }
    }
    Ok((object_path, rows))
}

/// A position field. One that does not fit is out of range of every column type, so the row is refused
/// there.
fn position(name: &str, index: usize) -> (String, Scalar) {
    let value = i64::try_from(index).unwrap_or(i64::MAX);
    (name.to_owned(), Scalar::integer(value))
}

/// What the rows of one exploded array of one asset share.
struct ElementSource<'a> {
    spec: &'a Spec,
    catalog: &'a EnumCatalog,
    array: &'a ArrayPath,
    object_path: &'a str,
}

impl ElementSource<'_> {
    /// The rows of the array `inner` inside the element `outer` at `outer_index`.
    fn nested_rows(
        &self,
        outer: &Node,
        outer_index: usize,
        inner: &str,
    ) -> Result<Vec<Row>, ImportError> {
        let mut parents = BTreeMap::new();
        let mut items = None;
        for (key, node) in outer.entries()? {
            if key == inner {
                items = Some(node.items()?);
            } else if self.spec.parent.contains(key) {
                parents.insert(key.as_str(), node.scalar()?);
            } else {
                node.drop_with(OUTER_MEMBER);
            }
        }
        let items = items.ok_or_else(|| {
            outer.error(format!(
                "an element of `{}` of `{}` has no array `{inner}`",
                self.array.outer, self.object_path
            ))
        })?;
        let mut leading = vec![position("_parent_index", outer_index)];
        for name in &self.spec.parent {
            let value = parents.remove(name.as_str()).ok_or_else(|| {
                outer.error(format!(
                    "`{}` of `{}` does not store the `parent` member `{name}`",
                    self.array, self.object_path
                ))
            })?;
            leading.push((format!("^{name}"), value));
        }
        let mut rows = Vec::with_capacity(items.len());
        for (index, item) in items.iter().enumerate() {
            let mut fields = leading.clone();
            fields.push(position("_index", index));
            rows.push(self.row(item, fields)?);
        }
        Ok(rows)
    }

    /// The row of one array element; `positions` are the fields that say where it stands.
    fn row(&self, item: &Node, positions: Vec<(String, Scalar)>) -> Result<Row, ImportError> {
        let mut members = self.members(item)?;
        let mut fields = vec![(
            "_asset".to_owned(),
            Scalar::Text(self.object_path.to_owned()),
        )];
        fields.extend(positions);
        if self.spec.arrays.len() > 1 {
            fields.push(("_array".to_owned(), Scalar::Text(self.array.to_string())));
        }
        for (name, default) in &self.spec.element_fields {
            let path = format!("{ELEMENT}{name}");
            let value = members.remove(&path).unwrap_or_else(|| default.clone());
            fields.push((name.clone(), self.spec.null_if_zero(&path, value)));
        }
        Ok(Row {
            place: item.place(),
            fields,
        })
    }

    /// The decoded members of one element by path, every one of them declared.
    fn members(&self, item: &Node) -> Result<BTreeMap<String, Scalar>, ImportError> {
        let spec = self.spec;
        let mut members = BTreeMap::new();
        if spec.is_value_array() {
            let path = format!("{ELEMENT}{VALUE}");
            let scalar = item.scalar().map_err(|_| {
                item.error(format!(
                    "`{}` of `{}` is declared as an array of plain values (`{VALUE}`), found a struct or an array",
                    self.array, self.object_path
                ))
            })?;
            let value = scalar_value(item, scalar, &path, spec, self.catalog)?;
            members.insert(path, value);
            return Ok(members);
        }
        for (key, node) in item.entries()? {
            decode(
                node,
                &format!("{ELEMENT}{key}"),
                spec,
                true,
                self.catalog,
                &mut members,
            )?;
        }
        for path in members.keys() {
            let relative = path.strip_prefix(ELEMENT).unwrap_or(path);
            if !spec.element_fields.iter().any(|(name, _)| name == relative) {
                return Err(item.error(format!(
                    "the stored element member `{relative}` of `{}.{}` is neither in `element_fields` nor `drop`",
                    self.object_path, self.array
                )));
            }
        }
        Ok(members)
    }
}

/// Puts the value on the dropped list if `expect`, `drop`, `assert_default` or `child` covers `path`;
/// `true` if it did. An expected or asserted value is read first and must be what the mapping says.
fn skipped(
    node: &Node,
    path: &str,
    spec: &Spec,
    catalog: &EnumCatalog,
) -> Result<bool, ImportError> {
    if let Some((_, expected)) = spec.expected.iter().find(|(name, _)| name == path) {
        let stored = node.scalar()?;
        if stored != *expected {
            return Err(node.error(format!(
                "`{path}` is {stored:?}, the mapping expects {expected:?} (`expect`); decide what the server does before importing it"
            )));
        }
        node.drop_with(EXPECTED);
    } else if let Some(reason) = spec.dropped(path) {
        node.drop_with(reason);
    } else if spec.asserted(path) {
        check_default(node, path, spec, catalog)?;
        node.drop_with(ASSERTED);
    } else if spec.child.iter().any(|c| covers(c, path)) {
        node.drop_with(CHILD);
    } else {
        return Ok(false);
    }
    Ok(true)
}

/// Refuses a value that is not the default: 0, false, null, an empty text or array, the enum member of
/// value 0, or a struct of these.
fn check_default(
    node: &Node,
    path: &str,
    spec: &Spec,
    catalog: &EnumCatalog,
) -> Result<(), ImportError> {
    if let Ok(entries) = node.entries() {
        for (key, member) in entries {
            check_default(member, &format!("{path}.{key}"), spec, catalog)?;
        }
        return Ok(());
    }
    let is_default = match node.items() {
        Ok(items) => items.is_empty(),
        Err(_) => match scalar_value(node, node.scalar()?, path, spec, catalog)? {
            Scalar::Null | Scalar::Bool(false) => true,
            Scalar::Bool(true) => false,
            Scalar::Text(text) => text.is_empty(),
            Scalar::Number(number) => number.parse::<f64>().is_ok_and(|n| n == 0.0),
        },
    };
    if is_default {
        Ok(())
    } else {
        Err(node.error(format!("assert_default: `{path}` is not the default")))
    }
}

/// Decodes the value at `path` (a member, or `[].member` of an element) into flat scalar paths.
fn decode(
    node: &Node,
    path: &str,
    spec: &Spec,
    in_element: bool,
    catalog: &EnumCatalog,
    out: &mut BTreeMap<String, Scalar>,
) -> Result<(), ImportError> {
    if skipped(node, path, spec, catalog)? {
        return Ok(());
    }
    if node.items().is_ok() {
        return Err(node.error(format!(
            "the array `{path}` inside {} is not handled (only `drop` can take it)",
            if in_element { "an element" } else { "a struct" }
        )));
    }
    let value = match node.scalar() {
        Ok(scalar) => scalar_value(node, scalar, path, spec, catalog)?,
        Err(_) => {
            let entries = node.entries()?;
            let is_reference = entries
                .iter()
                .any(|(k, _)| RESERVED_KEYS.contains(&k.as_str()));
            if !is_reference {
                for (key, member) in entries {
                    if key.starts_with('_') || key.starts_with('^') {
                        return Err(member.error(format!(
                            "the member name `{key}` is reserved for output fields"
                        )));
                    }
                    decode(
                        member,
                        &format!("{path}.{key}"),
                        spec,
                        in_element,
                        catalog,
                        out,
                    )?;
                }
                return Ok(());
            }
            reference_or_text(node)?
        }
    };
    let name = path.to_owned();
    if out.insert(name, value).is_some() {
        return Err(node.error(format!("the member `{path}` occurs twice")));
    }
    Ok(())
}

/// A JSON scalar: enums only through `enum_fields`.
fn scalar_value(
    node: &Node,
    scalar: Scalar,
    path: &str,
    spec: &Spec,
    catalog: &EnumCatalog,
) -> Result<Scalar, ImportError> {
    let is_enum = spec.enum_fields.iter().any(|p| matches(p, path));
    match scalar {
        Scalar::Text(member) if is_enum => {
            let enum_name = member.split_once("::").map(|(e, _)| e).ok_or_else(|| {
                node.error(format!(
                    "`{member}` at the enum field `{path}` is no `Enum::Member`"
                ))
            })?;
            catalog
                .value(enum_name, &member)
                .map(Scalar::integer)
                .map_err(|e| node.error(e))
        }
        Scalar::Text(text) if text.contains("::") => Err(node.error(format!(
            "`{text}` at `{path}` looks like an enum member, but `{path}` is not in `enum_fields`"
        ))),
        other if is_enum => Err(node.error(format!(
            "the enum field `{path}` holds {other:?}, not an enum member name"
        ))),
        other => Ok(other),
    }
}

/// An object reference (`<package>.<name>`), a soft object path, or an FText (its source string).
fn reference_or_text(node: &Node) -> Result<Scalar, ImportError> {
    let keys: Vec<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    match keys.as_slice() {
        ["ObjectName", "ObjectPath"] => asset_reference(node),
        ["AssetPathName", "SubPathString"] => {
            let sub = node.field("SubPathString")?;
            if !text(sub)?.is_empty() {
                return Err(sub.error("a soft object path with a sub path is not handled"));
            }
            sub.drop_with(EMPTY_SUB_PATH);
            Ok(Scalar::Text(text(node.field("AssetPathName")?)?))
        }
        ["CultureInvariantString"] => {
            let invariant = node.field("CultureInvariantString")?;
            match invariant.scalar()? {
                Scalar::Null => {
                    invariant.drop_with(NULL_TEXT);
                    Ok(Scalar::Text(String::new()))
                }
                Scalar::Text(t) => Ok(Scalar::Text(t)),
                other => {
                    Err(invariant.error(format!("expected a string or null, found {other:?}")))
                }
            }
        }
        ["Namespace", "Key", "SourceString", "LocalizedString"] => {
            let source = text(node.field("SourceString")?)?;
            let localized = node.field("LocalizedString")?;
            if text(localized)? != source {
                return Err(
                    localized.error("differs from SourceString, so dropping it would lose a value")
                );
            }
            localized.drop_with(LOCALIZED_STRING);
            node.field("Namespace")?.drop_with(LOCALIZATION_KEY);
            node.field("Key")?.drop_with(LOCALIZATION_KEY);
            Ok(Scalar::Text(source))
        }
        other => Err(node.error(format!(
            "unknown reference or text shape with the keys {other:?}"
        ))),
    }
}

/// An object reference `{ObjectName: "<Class>'<Name>'", ObjectPath: "<package>.<index>"}` as the
/// object path `<package>.<Name>`; JSON null stays null. Also read by the 14i `level_actor` parts.
pub(crate) fn asset_reference(node: &Node) -> Result<Scalar, ImportError> {
    if let Ok(Scalar::Null) = node.scalar() {
        return Ok(Scalar::Null);
    }
    let keys: Vec<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
    if keys != ["ObjectName", "ObjectPath"] {
        return Err(node.error(format!(
            "expected an object reference, found the keys {keys:?}"
        )));
    }
    let name_node = node.field("ObjectName")?;
    let object_name = text(name_node)?;
    let object_path = text(node.field("ObjectPath")?)?;
    let name = object_name
        .split_once('\'')
        .and_then(|(_, rest)| rest.strip_suffix('\''))
        .filter(|n| !n.is_empty())
        .ok_or_else(|| {
            name_node.error(format!("`{object_name}` is no `<Class>'<Name>'` reference"))
        })?;
    let package = object_path
        .rsplit_once('.')
        .filter(|(_, i)| !i.is_empty() && i.bytes().all(|b| b.is_ascii_digit()))
        .map(|(package, _)| package)
        .ok_or_else(|| node.error(format!("`{object_path}` is no `<package>.<index>` path")))?;
    name_node.drop_with(REFERENCE_CLASS);
    Ok(Scalar::Text(format!("{package}.{name}")))
}

/// A JSON string.
fn text(node: &Node) -> Result<String, ImportError> {
    match node.scalar()? {
        Scalar::Text(text) => Ok(text),
        other => Err(node.error(format!("expected a string, found {other:?}"))),
    }
}
