//! Typed reading of the resolved properties of a level export (`level-export.md` section 4): numbers
//! keep their JSON text until the column type is known (`crate::value`), so a position is stored as
//! the `f32` the level holds and an integer never passes through a float.

use std::cell::RefCell;
use std::collections::BTreeSet;

use super::dropped::Drop;
use crate::error::ImportError;
use crate::extract::Node;
use crate::value::{Cell, ColumnType, Convert, Scalar, convert};

/// The properties of one export, with the place (`level:actor`) every message names. Records the
/// members it reads, so [`Props::finish`] can refuse a member that is neither read nor dropped.
pub struct Props<'a> {
    node: &'a Node,
    at: String,
    read: RefCell<BTreeSet<String>>,
}

impl<'a> Props<'a> {
    pub fn new(node: &'a Node, at: &str) -> Self {
        Self {
            node,
            at: at.to_owned(),
            read: RefCell::new(BTreeSet::new()),
        }
    }

    fn mark(&self, key: &str) {
        self.read.borrow_mut().insert(key.to_owned());
    }

    /// A member that may be absent.
    pub fn optional(&self, key: &str) -> Result<Option<&'a Node>, ImportError> {
        self.mark(key);
        self.node.get(key)
    }

    /// The members that were not read, each with its reason from `drops`. A member in neither is an
    /// error naming the level, actor and member: a new member is never lost silently.
    pub fn finish(&self, drops: &[Drop]) -> Result<Vec<(String, &'static str)>, ImportError> {
        let read = self.read.borrow();
        let mut dropped = Vec::new();
        for (key, value) in self.node.entries()? {
            if read.contains(key) {
                continue;
            }
            match drops.iter().find(|d| d.members.contains(&key.as_str())) {
                Some(drop) => dropped.push((key.clone(), drop.reason)),
                None => {
                    return Err(value.error(format!(
                        "{}: member `{key}` is neither read nor dropped by the seed (level_spawner/dropped.rs, spawn_point.md 2b)",
                        self.at
                    )));
                }
            }
        }
        Ok(dropped)
    }

    pub fn node(&self) -> &'a Node {
        self.node
    }

    /// `level:actor`, for messages.
    pub fn at(&self) -> &str {
        &self.at
    }

    /// A property that must be present after the resolution of the export (level-export.md section 4
    /// step 5).
    pub fn required(&self, key: &str) -> Result<&'a Node, ImportError> {
        self.mark(key);
        self.node.get(key)?.ok_or_else(|| {
            self.node.error(format!(
                "{}: `{key}` is unresolved: absent after the resolution of the export (level-export.md section 4)",
                self.at
            ))
        })
    }

    pub fn text(&self, key: &str) -> Result<String, ImportError> {
        let node = self.required(key)?;
        match node.scalar()? {
            Scalar::Text(text) => Ok(text),
            other => Err(node.error(format!(
                "{}: `{key}` is {}, not a string",
                self.at,
                other.describe()
            ))),
        }
    }

    /// An FText: its CultureInvariantString, else its SourceString (a localized string that differs
    /// from the source string is an error).
    pub fn ftext(&self, key: &str) -> Result<String, ImportError> {
        let node = self.required(key)?;
        if let Ok(Scalar::Text(text)) = node.scalar() {
            return Ok(text);
        }
        let text_of = |member: &Node| -> Result<String, ImportError> {
            match member.scalar()? {
                Scalar::Text(text) => Ok(text),
                _ => Err(member.error(format!("{}: `{key}` is not a text", self.at))),
            }
        };
        if let Some(invariant) = node.get("CultureInvariantString")? {
            return text_of(invariant);
        }
        let source = text_of(node.field("SourceString")?)?;
        if let Some(localized) = node.get("LocalizedString")?
            && text_of(localized)? != source
        {
            return Err(localized.error(format!(
                "{}: `{key}`: the localized string differs from the source string",
                self.at
            )));
        }
        Ok(source)
    }

    pub fn int(&self, key: &str) -> Result<i64, ImportError> {
        Self::scalar_int(self.required(key)?, &self.at)
    }

    pub fn i32(&self, key: &str) -> Result<i32, ImportError> {
        Self::scalar_i32(self.required(key)?, &self.at)
    }

    /// A float property stored as `real`: an error if the `f32` cannot hold the written value.
    pub fn real(&self, key: &str) -> Result<f32, ImportError> {
        Self::scalar_real(self.required(key)?, &self.at)
    }

    /// A FloatProperty kept as its `f32`: the export writes some of them with six decimals
    /// (`3287.275391` for the f32 3287.275390625), a text that parses to exactly one `f32`. Only for
    /// members the package stores as float (not for engine vectors, which UE 5 stores as double).
    pub fn float_property(&self, key: &str) -> Result<f32, ImportError> {
        let node = self.required(key)?;
        match node.scalar()? {
            Scalar::Number(n) => n
                .parse::<f32>()
                .ok()
                .filter(|v| v.is_finite())
                .ok_or_else(|| node.error(format!("{}: `{key}` {n} is not a float", self.at))),
            other => Err(node.error(format!(
                "{}: `{key}` is {}, not a number",
                self.at,
                other.describe()
            ))),
        }
    }

    /// A DoubleProperty.
    pub fn double(&self, key: &str) -> Result<f64, ImportError> {
        let node = self.required(key)?;
        match convert(&node.scalar()?, ColumnType::DoublePrecision, Convert::None) {
            Ok(Cell::Double(value)) => Ok(value),
            Ok(_) => Err(node.error(format!("{}: not a double", self.at))),
            Err(msg) => Err(node.error(format!("{}: {msg}", self.at))),
        }
    }

    pub fn bool(&self, key: &str) -> Result<bool, ImportError> {
        let node = self.required(key)?;
        match node.scalar()? {
            Scalar::Bool(value) => Ok(value),
            other => Err(node.error(format!(
                "{}: `{key}` is {}, not a boolean",
                self.at,
                other.describe()
            ))),
        }
    }

    /// The member name of an enum property written `Enum::Member`.
    pub fn member(&self, key: &str, enum_name: &str) -> Result<String, ImportError> {
        Self::scalar_member(self.required(key)?, enum_name, &self.at)
    }

    pub fn scalar_text(node: &Node, at: &str) -> Result<String, ImportError> {
        match node.scalar()? {
            Scalar::Text(text) => Ok(text),
            other => Err(node.error(format!(
                "{at}: expected a string, found {}",
                other.describe()
            ))),
        }
    }

    pub fn scalar_int(node: &Node, at: &str) -> Result<i64, ImportError> {
        match node.scalar()? {
            Scalar::Number(n) if !n.contains(['.', 'e', 'E']) => n
                .parse()
                .map_err(|_| node.error(format!("{at}: {n} is out of range"))),
            other => Err(node.error(format!(
                "{at}: expected an integer, found {}",
                other.describe()
            ))),
        }
    }

    pub fn scalar_i32(node: &Node, at: &str) -> Result<i32, ImportError> {
        let value = Self::scalar_int(node, at)?;
        i32::try_from(value)
            .map_err(|_| node.error(format!("{at}: {value} is out of range for integer")))
    }

    pub fn scalar_real(node: &Node, at: &str) -> Result<f32, ImportError> {
        match convert(&node.scalar()?, ColumnType::Real, Convert::None) {
            Ok(Cell::Real(value)) => Ok(value),
            Ok(_) => Err(node.error(format!("{at}: not a real"))),
            Err(msg) => Err(node.error(format!("{at}: {msg}"))),
        }
    }

    pub fn scalar_member(node: &Node, enum_name: &str, at: &str) -> Result<String, ImportError> {
        let Scalar::Text(text) = node.scalar()? else {
            return Err(node.error(format!("{at}: expected a member of {enum_name}")));
        };
        text.strip_prefix(enum_name)
            .and_then(|rest| rest.strip_prefix("::"))
            .filter(|member| !member.is_empty())
            .map(str::to_owned)
            .ok_or_else(|| node.error(format!("{at}: `{text}` is not a member of {enum_name}")))
    }
}

/// The object name of a class reference: `RecastFilter_UseDefaultArea` of
/// `{"ObjectName": "Class'RecastFilter_UseDefaultArea'", ...}`.
pub fn object_name(reference: &Node, at: &str) -> Result<String, ImportError> {
    let node = reference.field("ObjectName")?;
    let Scalar::Text(text) = node.scalar()? else {
        return Err(node.error(format!("{at}: expected an object name")));
    };
    text.split_once('\'')
        .and_then(|(_, rest)| rest.strip_suffix('\''))
        .filter(|name| !name.is_empty() && !name.contains('\''))
        .map(str::to_owned)
        .ok_or_else(|| node.error(format!("{at}: `{text}` is not of the form Type'Name'")))
}
