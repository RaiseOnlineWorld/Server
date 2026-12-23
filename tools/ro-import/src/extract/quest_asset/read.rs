//! Reading the values of a quest asset: the value shapes of the export tool, the class defaults of
//! properties Unreal did not store, and the exact key sets of structs (`quest.md` section 7).

use crate::error::ImportError;
use crate::extract::catalog_enum::EnumCatalog;
use crate::extract::{Node, Place};
use crate::value::Scalar;

/// The fields of one output row, under the names the mappings read.
pub(super) type Fields = Vec<(&'static str, Scalar)>;

/// One output row and where it comes from.
#[derive(Debug, Clone)]
pub(super) struct Row {
    pub place: Place,
    pub fields: Fields,
}

/// Dropped-list reasons (printed by `ro-import report`).
const LOCALIZATION_KEY: &str = "localization key; the client translates itself";
const LOCALIZED_STRING: &str = "equal to SourceString (checked for every text)";
const NULL_TEXT: &str =
    "text without a value (CultureInvariantString null), stored as an empty string";

/// The shape of a value.
#[derive(Debug, Clone, Copy)]
pub(super) enum Kind {
    /// A JSON integer.
    Int,
    /// A JSON boolean.
    Bool,
    /// A JSON string (FString).
    Str,
    /// An FText object; the output is its source string.
    Text,
    /// A member name `E::M` of the catalog enum; the output is its integer.
    Enum(&'static str),
    /// An object reference to a quest; the output is the object path `<package>.<name>`.
    QuestReference,
}

/// The value of a property Unreal did not store.
#[derive(Debug, Clone, Copy)]
pub(super) enum Default {
    /// No usable class default: a missing property is a row error.
    Required,
    Int(i64),
    Bool(bool),
    EmptyText,
    Null,
    /// The value of this member of the property's catalog enum (`Kind::Enum`).
    Member(&'static str),
}

/// A scalar property of an asset class, with the default of the client constructor.
#[derive(Debug, Clone, Copy)]
pub(super) struct Property {
    pub name: &'static str,
    pub kind: Kind,
    pub default: Default,
}

/// Fails if `properties` has a key that is neither a scalar property nor a list of the class.
pub(super) fn check_property_names(
    properties: &Node,
    scalars: &[Property],
    lists: &[&str],
) -> Result<(), ImportError> {
    for (key, value) in properties.entries()? {
        let known = scalars.iter().any(|p| p.name == key) || lists.contains(&key.as_str());
        if !known {
            return Err(value.error(format!("unknown property `{key}`")));
        }
    }
    Ok(())
}

/// The value of a scalar property, or its class default.
pub(super) fn property(
    properties: &Node,
    property: &Property,
    catalog: &EnumCatalog,
) -> Result<Scalar, ImportError> {
    if let Some(node) = properties.get(property.name)? {
        return value(node, property.kind, catalog);
    }
    match (property.default, property.kind) {
        (Default::Required, _) => Err(properties.error(format!(
            "property `{}` is missing and has no class default",
            property.name
        ))),
        (Default::Int(value), _) => Ok(Scalar::integer(value)),
        (Default::Bool(value), _) => Ok(Scalar::Bool(value)),
        (Default::EmptyText, _) => Ok(Scalar::Text(String::new())),
        (Default::Null, _) => Ok(Scalar::Null),
        (Default::Member(member), Kind::Enum(name)) => catalog
            .value(name, member)
            .map(Scalar::integer)
            .map_err(|e| properties.error(format!("class default of `{}`: {e}", property.name))),
        (Default::Member(_), _) => Err(properties.error(format!(
            "class default of `{}` is an enum member, but the property is no enum",
            property.name
        ))),
    }
}

/// The members of a list property; an absent list is empty (class default).
pub(super) fn list<'n>(properties: &'n Node, name: &str) -> Result<&'n [Node], ImportError> {
    match properties.get(name)? {
        Some(node) => node.items(),
        None => Ok(&[]),
    }
}

/// Fails unless the object has exactly the keys `expected` (in any order).
pub(super) fn exact_keys(node: &Node, expected: &[&str]) -> Result<(), ImportError> {
    let entries = node.entries()?;
    let found: Vec<&str> = entries.iter().map(|(k, _)| k.as_str()).collect();
    let missing: Vec<&str> = expected
        .iter()
        .copied()
        .filter(|k| !found.contains(k))
        .collect();
    let extra: Vec<&str> = found
        .iter()
        .copied()
        .filter(|k| !expected.contains(k))
        .collect();
    if missing.is_empty() && extra.is_empty() && found.len() == expected.len() {
        return Ok(());
    }
    Err(node.error(format!(
        "expected exactly the keys {expected:?}; missing {missing:?}, unknown {extra:?}"
    )))
}

/// The fields `spec` of a struct, under their source names.
pub(super) fn struct_fields(
    node: &Node,
    spec: &[(&'static str, Kind)],
    catalog: &EnumCatalog,
) -> Result<Fields, ImportError> {
    spec.iter()
        .map(|(name, kind)| Ok((*name, value(node.field(name)?, *kind, catalog)?)))
        .collect()
}

/// A JSON string.
pub(super) fn string(node: &Node) -> Result<String, ImportError> {
    match node.scalar()? {
        Scalar::Text(text) => Ok(text),
        other => Err(node.error(format!("expected a string, found {other:?}"))),
    }
}

/// A list position as an output value.
pub(super) fn position(index: usize) -> Scalar {
    // A position that does not fit is out of range of every column type, so the row is refused there.
    Scalar::integer(i64::try_from(index).unwrap_or(i64::MAX))
}

/// A value of `kind`.
pub(super) fn value(node: &Node, kind: Kind, catalog: &EnumCatalog) -> Result<Scalar, ImportError> {
    match kind {
        Kind::Int => match node.scalar()? {
            Scalar::Number(text) if text.parse::<i64>().is_ok() => Ok(Scalar::Number(text)),
            other => Err(node.error(format!("expected an integer, found {other:?}"))),
        },
        Kind::Bool => match node.scalar()? {
            Scalar::Bool(value) => Ok(Scalar::Bool(value)),
            other => Err(node.error(format!("expected a boolean, found {other:?}"))),
        },
        Kind::Str => string(node).map(Scalar::Text),
        Kind::Text => text(node),
        Kind::Enum(name) => {
            let member = string(node)?;
            catalog
                .value(name, &member)
                .map(Scalar::integer)
                .map_err(|e| node.error(e))
        }
        Kind::QuestReference => quest_reference(node),
    }
}

/// An FText: `{Namespace, Key, SourceString, LocalizedString}` gives the source string,
/// `{CultureInvariantString}` its string or, for null, an empty string.
fn text(node: &Node) -> Result<Scalar, ImportError> {
    if let Some(invariant) = node.get("CultureInvariantString")? {
        exact_keys(node, &["CultureInvariantString"])?;
        return match invariant.scalar()? {
            Scalar::Null => {
                invariant.drop_with(NULL_TEXT);
                Ok(Scalar::Text(String::new()))
            }
            Scalar::Text(text) => Ok(Scalar::Text(text)),
            other => Err(invariant.error(format!("expected a string or null, found {other:?}"))),
        };
    }
    if node.entries()?.len() != 4 || node.get("SourceString")?.is_none() {
        let keys: Vec<&str> = node.entries()?.iter().map(|(k, _)| k.as_str()).collect();
        return Err(node.error(format!("unknown text shape with the keys {keys:?}")));
    }
    exact_keys(
        node,
        &["Namespace", "Key", "SourceString", "LocalizedString"],
    )?;
    let source = string(node.field("SourceString")?)?;
    let localized = node.field("LocalizedString")?;
    if string(localized)? != source {
        return Err(localized.error("differs from SourceString, so dropping it would lose a value"));
    }
    localized.drop_with(LOCALIZED_STRING);
    node.field("Namespace")?.drop_with(LOCALIZATION_KEY);
    node.field("Key")?.drop_with(LOCALIZATION_KEY);
    Ok(Scalar::Text(source))
}

/// `{ObjectName: "Quest'X'", ObjectPath: "/Game/.../X.0"}` becomes `/Game/.../X.X`; null stays null.
fn quest_reference(node: &Node) -> Result<Scalar, ImportError> {
    if let Ok(Scalar::Null) = node.scalar() {
        return Ok(Scalar::Null);
    }
    exact_keys(node, &["ObjectName", "ObjectPath"])?;
    let name_node = node.field("ObjectName")?;
    let object_name = string(name_node)?;
    let object_path = string(node.field("ObjectPath")?)?;
    let name = object_name
        .strip_prefix("Quest'")
        .and_then(|n| n.strip_suffix('\''))
        .ok_or_else(|| name_node.error(format!("`{object_name}` is no reference to a Quest")))?;
    let package = object_path
        .rsplit_once('.')
        .filter(|(_, index)| !index.is_empty() && index.bytes().all(|b| b.is_ascii_digit()))
        .map(|(package, _)| package)
        .ok_or_else(|| node.error(format!("`{object_path}` is no `<package>.<index>` path")))?;
    if package.rsplit('/').next() != Some(name) {
        return Err(node.error(format!(
            "the object name `{name}` and the path `{object_path}` disagree"
        )));
    }
    Ok(Scalar::Text(format!("{package}.{name}")))
}
