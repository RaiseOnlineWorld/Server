//! Decoding of the values of a DataTable row (`docs/data/pak-datatable-extractor.md` section 4): the
//! value shapes of the export, enum member names, and the default test of `assert_default`.

use crate::error::ImportError;
use crate::extract::Node;
use crate::extract::catalog_enum::EnumCatalog;
use crate::value::Scalar;

/// Dropped-list reasons of the fixed decoding.
const LOCALIZATION_KEY: &str =
    "localization namespace and key of a text; the client translates itself";
const LOCALIZED_STRING: &str = "equal to SourceString (checked for every text)";
const EMPTY_SUB_PATH: &str = "empty in every soft object path (checked)";

/// The members of a decoded special value that go to the dropped list: member name and reason.
pub(super) type Parts = &'static [(&'static str, &'static str)];

const TEXT_PARTS: Parts = &[
    ("Namespace", LOCALIZATION_KEY),
    ("Key", LOCALIZATION_KEY),
    ("LocalizedString", LOCALIZED_STRING),
];
const SOFT_PATH_PARTS: Parts = &[("SubPathString", EMPTY_SUB_PATH)];

/// Keys that only the value shapes of the export use: an object with one of them that is none of the
/// known shapes is another text history or reference form, which is an error.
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

/// A value of a row, by its JSON shape.
pub(super) enum Shape<'n> {
    /// A number, bool, string or null.
    Scalar(Scalar),
    /// An array.
    List(&'n [Node]),
    /// A text, an object reference, a soft path or a gameplay tag: decoded to one scalar; the members
    /// that are not output go to the dropped list.
    Special(Scalar, Parts),
    /// Any other object: its members are values of their own.
    Struct(&'n [(String, Node)]),
}

/// The shape of `node`; special objects are decoded (and their parts marked read or dropped).
pub(super) fn shape(node: &Node) -> Result<Shape<'_>, ImportError> {
    if let Ok(entries) = node.entries() {
        return Ok(match special(node, entries)? {
            Some((value, parts)) => Shape::Special(value, parts),
            None => Shape::Struct(entries),
        });
    }
    if let Ok(items) = node.items() {
        return Ok(Shape::List(items));
    }
    Ok(Shape::Scalar(node.scalar()?))
}

/// The value of a plain scalar that is not declared as an enum: any string with `::` is refused,
/// because enums are declared in `enum_fields`, never recognised by the look of a string.
pub(super) fn plain(node: &Node, value: Scalar) -> Result<Scalar, ImportError> {
    match &value {
        Scalar::Text(text) if text.contains("::") => Err(node.error(format!(
            "string with `::` outside enum_fields: `{text}` (declare the enum field in enum_fields)"
        ))),
        _ => Ok(value),
    }
}

/// The integer of the enum member name at `node`, which must be exactly one member `E::M` of a
/// catalog enum.
pub(super) fn enum_member(node: &Node, catalog: &EnumCatalog) -> Result<Scalar, ImportError> {
    let Scalar::Text(member) = node.scalar()? else {
        return Err(node.error("an enum field must be a member name `E::M`"));
    };
    let Some((enum_name, name)) = member.split_once("::") else {
        return Err(node.error(format!("enum field `{member}` is not a member name `E::M`")));
    };
    let word = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    if !word(enum_name) || !word(name) {
        return Err(node.error(format!(
            "enum field `{member}` is not a single member name `E::M` (bit flags are not supported)"
        )));
    }
    catalog
        .value(enum_name, &member)
        .map(Scalar::integer)
        .map_err(|e| node.error(format!("unknown enum member: {e}")))
}

/// Whether `node` holds the default value: empty string, 0, false, null, an empty array, or a struct
/// whose members are all defaults. Every part is marked read.
pub(super) fn is_default(node: &Node) -> Result<bool, ImportError> {
    if let Ok(entries) = node.entries() {
        for (_, member) in entries {
            if !is_default(member)? {
                return Ok(false);
            }
        }
        return Ok(true);
    }
    if let Ok(items) = node.items() {
        return Ok(items.is_empty());
    }
    Ok(match node.scalar()? {
        Scalar::Null | Scalar::Bool(false) => true,
        Scalar::Bool(true) => false,
        Scalar::Text(text) => text.is_empty(),
        Scalar::Number(text) => text.parse::<f64>().is_ok_and(|n| n == 0.0),
    })
}

/// The decoded value of a special object, `None` for a plain struct.
fn special(
    node: &Node,
    entries: &[(String, Node)],
) -> Result<Option<(Scalar, Parts)>, ImportError> {
    let keys: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    let is = |expected: &[&str]| {
        keys.len() == expected.len() && expected.iter().all(|k| keys.contains(k))
    };
    if is(&["Namespace", "Key", "SourceString", "LocalizedString"]) {
        return Ok(Some((text(node)?, TEXT_PARTS)));
    }
    if is(&["CultureInvariantString"]) {
        return match node.field("CultureInvariantString")?.scalar()? {
            Scalar::Null => Ok(Some((Scalar::Text(String::new()), &[]))),
            value @ Scalar::Text(_) => Ok(Some((value, &[]))),
            _ => Err(node.error("CultureInvariantString must be a string or null")),
        };
    }
    if is(&["ObjectName", "ObjectPath"]) {
        return Ok(Some((object_reference(node)?, &[])));
    }
    if is(&["AssetPathName", "SubPathString"]) {
        let sub_path = node.field("SubPathString")?;
        if !string(sub_path)?.is_empty() {
            return Err(sub_path.error("SubPathString is not empty"));
        }
        let path = Scalar::Text(string(node.field("AssetPathName")?)?);
        return Ok(Some((path, SOFT_PATH_PARTS)));
    }
    if is(&["TagName"]) {
        return Ok(Some((Scalar::Text(string(node.field("TagName")?)?), &[])));
    }
    if keys.iter().any(|k| RESERVED_KEYS.contains(k)) {
        return Err(node.error(format!("unknown reference/text shape {keys:?}")));
    }
    Ok(None)
}

/// An FText with a source string: the source string, which the localized string must equal.
fn text(node: &Node) -> Result<Scalar, ImportError> {
    let source = string(node.field("SourceString")?)?;
    let localized = node.field("LocalizedString")?;
    if string(localized)? != source {
        return Err(localized.error("LocalizedString differs from SourceString"));
    }
    Ok(Scalar::Text(source))
}

/// `{"ObjectName": "<Class>'<Name>'", "ObjectPath": "<package>.<n>"}` as `<package>.<Name>`.
pub(in crate::extract) fn object_reference(node: &Node) -> Result<Scalar, ImportError> {
    let name_node = node.field("ObjectName")?;
    let object_name = string(name_node)?;
    let name = object_name
        .split_once('\'')
        .and_then(|(_, rest)| rest.strip_suffix('\''))
        .filter(|name| !name.is_empty() && !name.contains('\''))
        .ok_or_else(|| {
            name_node.error(format!(
                "ObjectName `{object_name}` is not `<Class>'<Name>'`"
            ))
        })?;
    let path_node = node.field("ObjectPath")?;
    let object_path = string(path_node)?;
    let package = object_path
        .rsplit_once('.')
        .filter(|(package, index)| {
            !package.is_empty() && !index.is_empty() && index.chars().all(|c| c.is_ascii_digit())
        })
        .map(|(package, _)| package)
        .ok_or_else(|| {
            path_node.error(format!(
                "ObjectPath `{object_path}` is not `<package>.<index>`"
            ))
        })?;
    Ok(Scalar::Text(format!("{package}.{name}")))
}

/// The string at `node`.
pub(super) fn string(node: &Node) -> Result<String, ImportError> {
    match node.scalar()? {
        Scalar::Text(text) => Ok(text),
        other => Err(node.error(format!("expected a string, found {}", other.describe()))),
    }
}
