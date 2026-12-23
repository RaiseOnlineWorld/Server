//! A JSON document that knows which of its values were read.
//!
//! Extractors read nested input only through [`Node`]. Every value is marked when it is read or
//! dropped, so the framework finds what an extractor overlooked (`_format.md` section 4, rule 2).
//! Values are parsed when they are first looked at; a dropped subtree is never parsed.

use std::cell::{Cell, OnceCell};
use std::sync::Arc;

use serde_json::value::RawValue;

use super::Place;
use super::dropped::{DropList, Segment, show_path};
use crate::error::ImportError;
use crate::json::{self, Field};
use crate::value::Scalar;

/// A value in a JSON document.
#[derive(Debug)]
pub struct Node {
    file: Arc<str>,
    line: usize,
    /// `$`, `$.Groups[1].Member`
    path: String,
    raw: Box<RawValue>,
    content: OnceCell<Content>,
    used: Cell<bool>,
    dropped: Cell<Option<&'static str>>,
}

#[derive(Debug)]
enum Content {
    Scalar(Scalar),
    List(Vec<Node>),
    Object(Vec<(String, Node)>),
}

impl Node {
    /// The root of the document `text`, which starts at `line` of `file`.
    pub(crate) fn root(file: &Arc<str>, line: usize, text: &[u8]) -> Result<Self, ImportError> {
        let raw = match std::str::from_utf8(text) {
            Ok(text) => serde_json::from_str::<Box<RawValue>>(text).map_err(|e| e.to_string()),
            Err(e) => Err(format!("invalid UTF-8 at byte {}", e.valid_up_to())),
        };
        let root = |raw| Self::new(Arc::clone(file), line, "$".to_owned(), raw);
        raw.map(root).map_err(|msg| ImportError::Row {
            file: file.to_string(),
            line,
            location: None,
            path: ".".to_owned(),
            msg,
        })
    }

    fn new(file: Arc<str>, line: usize, path: String, raw: Box<RawValue>) -> Self {
        Self {
            file,
            line,
            path,
            raw,
            content: OnceCell::new(),
            used: Cell::new(false),
            dropped: Cell::new(None),
        }
    }

    /// Where this value is; the place of the rows made from it.
    pub fn place(&self) -> Place {
        Place {
            file: Arc::clone(&self.file),
            line: self.line,
            path: Some(self.path.clone()),
        }
    }

    /// A row error at this value, for a value the extractor cannot handle.
    pub fn error(&self, msg: impl Into<String>) -> ImportError {
        ImportError::Row {
            file: self.file.to_string(),
            line: self.line,
            location: Some(self.path.clone()),
            path: ".".to_owned(),
            msg: msg.into(),
        }
    }

    /// The value of `key`, `None` if the object does not have it. An error if this is not an object.
    pub fn get(&self, key: &str) -> Result<Option<&Node>, ImportError> {
        match self.content()? {
            Content::Object(entries) => Ok(entries.iter().find(|(k, _)| k == key).map(|(_, v)| v)),
            _ => Err(self.error(format!("expected an object with `{key}`"))),
        }
    }

    /// The value of `key`, which must exist.
    pub fn field(&self, key: &str) -> Result<&Node, ImportError> {
        self.get(key)?
            .ok_or_else(|| self.error(format!("key `{key}` is missing")))
    }

    /// The scalar; marks it as read.
    pub fn scalar(&self) -> Result<Scalar, ImportError> {
        match self.content()? {
            Content::Scalar(scalar) => {
                self.used.set(true);
                Ok(scalar.clone())
            }
            _ => Err(self.error("expected a scalar, found a list or object")),
        }
    }

    /// The members of a list. The list itself counts as read, its members do not.
    pub fn items(&self) -> Result<&[Node], ImportError> {
        match self.content()? {
            Content::List(items) => {
                self.used.set(true);
                Ok(items)
            }
            _ => Err(self.error("expected a list")),
        }
    }

    /// The keys and values of an object. The object itself counts as read, its values do not.
    pub fn entries(&self) -> Result<&[(String, Node)], ImportError> {
        match self.content()? {
            Content::Object(entries) => {
                self.used.set(true);
                Ok(entries)
            }
            _ => Err(self.error("expected an object")),
        }
    }

    /// Clears the marks of this value and everything below it that was parsed: nothing counts as read
    /// or dropped any more; what was parsed stays parsed. For reading one document for several blocks
    /// ([`super::ExtractContext::for_each_line_shared`]).
    pub(super) fn reset_marks(&self) {
        self.used.set(false);
        self.dropped.set(None);
        match self.content.get() {
            Some(Content::List(items)) => items.iter().for_each(Self::reset_marks),
            Some(Content::Object(entries)) => entries.iter().for_each(|(_, v)| v.reset_marks()),
            Some(Content::Scalar(_)) | None => {}
        }
    }

    /// Puts this value and everything below it on the dropped list.
    pub fn drop_with(&self, reason: &'static str) {
        self.dropped.set(Some(reason));
    }

    fn content(&self) -> Result<&Content, ImportError> {
        if let Some(content) = self.content.get() {
            return Ok(content);
        }
        let parsed = self.parse().map_err(|msg| self.error(msg))?;
        Ok(self.content.get_or_init(|| parsed))
    }

    fn parse(&self) -> Result<Content, String> {
        let child = |path: String, raw: &RawValue| {
            Self::new(Arc::clone(&self.file), self.line, path, raw.to_owned())
        };
        if let Field::Scalar(scalar) = json::field(&self.raw)? {
            return Ok(Content::Scalar(scalar));
        }
        let text = self.raw.get();
        if text.starts_with('[') {
            let items: Vec<&RawValue> = serde_json::from_str(text).map_err(|e| e.to_string())?;
            return Ok(Content::List(
                items
                    .into_iter()
                    .enumerate()
                    .map(|(i, raw)| child(format!("{}[{i}]", self.path), raw))
                    .collect(),
            ));
        }
        let entries = json::raw_object(text.as_bytes())
            .map_err(|e| format!("key `{}`: {}", e.path, e.msg))?;
        Ok(Content::Object(
            entries
                .into_iter()
                .map(|(key, raw)| {
                    let node = child(format!("{}.{key}", self.path), raw);
                    (key, node)
                })
                .collect(),
        ))
    }

    /// Collects the paths of values that were neither read nor dropped, and counts the dropped ones.
    /// `at` is the path of this node.
    pub(super) fn unused(
        &self,
        at: &mut Vec<Segment>,
        dropped: &mut DropList,
        unknown: &mut Vec<String>,
    ) -> Result<(), ImportError> {
        if let Some(reason) = self.dropped.get() {
            dropped.count_node(at, reason);
            return Ok(());
        }
        if dropped.count_pattern(at) {
            return Ok(());
        }
        let is_leaf = match self.content()? {
            Content::Scalar(_) => true,
            Content::List(items) => {
                for item in items {
                    at.push(Segment::Index);
                    item.unused(at, dropped, unknown)?;
                    at.pop();
                }
                items.is_empty()
            }
            Content::Object(entries) => {
                for (key, value) in entries {
                    at.push(Segment::Key(key.clone()));
                    value.unused(at, dropped, unknown)?;
                    at.pop();
                }
                entries.is_empty()
            }
        };
        if is_leaf && !self.used.get() {
            let path = show_path(at);
            if !unknown.contains(&path) {
                unknown.push(path);
            }
        }
        Ok(())
    }
}
