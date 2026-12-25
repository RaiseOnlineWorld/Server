//! The parameters of `pak_datatable` (`docs/data/pak-datatable-extractor.md` section 2) and the record
//! of which declared paths matched something.

use std::collections::BTreeSet;
use std::sync::{Mutex, OnceLock, PoisonError};

use crate::error::ImportError;
use crate::extract::ExtractContext;

/// Separates the entries of a list parameter.
const LIST: char = '|';
/// Separates the groups of `drop` and `skip_rows`.
const GROUP: char = ';';
/// Separates the paths (or row keys) of a group from its reason.
const REASON: char = '=';
/// Joins parallel arrays in one `array` entry.
const PARALLEL: char = '+';

/// One entry of `array`: one array, or parallel arrays exploded together.
#[derive(Debug, Clone)]
pub(super) struct ArrayEntry {
    /// The entry verbatim; the output field `_array`.
    pub name: String,
    /// The row paths of its arrays (one, or several for `A+B`).
    pub parts: Vec<String>,
}

/// The parsed parameters of one source block.
#[derive(Debug, Clone)]
pub(super) struct Params {
    pub paths: Vec<String>,
    pub row_struct: String,
    /// Empty: row mode.
    pub arrays: Vec<ArrayEntry>,
    pub parents: Vec<String>,
    pub children: Vec<String>,
    /// Path and reason; the reason is interned (the dropped list keeps `&'static str`).
    pub drops: Vec<(String, &'static str)>,
    /// Row keys that give no output row, and the reason.
    pub skipped_rows: Vec<(String, &'static str)>,
    pub asserted: Vec<String>,
    pub key_field: Option<String>,
    pub row_enum: Option<String>,
    pub enum_fields: Vec<String>,
    /// DataTables that must hold the same rows as `identical_to`; compared, not output.
    pub identical: Vec<String>,
    pub identical_to: Option<String>,
}

impl Params {
    /// Reads and checks the parameters of the block.
    pub fn read(ctx: &ExtractContext<'_>) -> Result<Self, ImportError> {
        let arrays = list(ctx, "array")?
            .into_iter()
            .map(|name| {
                let parts: Vec<String> = name.split(PARALLEL).map(str::to_owned).collect();
                if parts.iter().any(String::is_empty) {
                    return Err(ctx.fail(format!("array entry `{name}` has an empty part")));
                }
                Ok(ArrayEntry { name, parts })
            })
            .collect::<Result<Vec<_>, _>>()?;
        let parents = list(ctx, "parent")?;
        if arrays.is_empty() && !parents.is_empty() {
            return Err(ctx.fail("`parent` needs array mode (parameter `array`)"));
        }
        let paths = list(ctx, "path")?;
        if paths.is_empty() {
            return Err(ctx.fail("parameter `path` names no DataTable"));
        }
        let identical = list(ctx, "identical")?;
        let identical_to = optional(ctx, "identical_to")?;
        match &identical_to {
            Some(original) if !paths.contains(original) => {
                return Err(ctx.fail(format!("`identical_to` {original} is not in `path`")));
            }
            Some(_) if identical.is_empty() => {
                return Err(ctx.fail("`identical_to` needs the list `identical`"));
            }
            None if !identical.is_empty() => {
                return Err(ctx.fail("`identical` needs the table it repeats (`identical_to`)"));
            }
            _ => {}
        }
        if let Some(path) = identical.iter().find(|p| paths.contains(p)) {
            return Err(ctx.fail(format!("{path} is in `path` and in `identical`")));
        }
        Ok(Self {
            paths,
            row_struct: ctx.text_param("row_struct")?,
            arrays,
            parents,
            children: list(ctx, "child")?,
            drops: groups(ctx, "drop", "path")?,
            skipped_rows: groups(ctx, "skip_rows", "row key")?,
            asserted: list(ctx, "assert_default")?,
            key_field: optional(ctx, "key_field")?,
            row_enum: optional(ctx, "row_enum")?,
            enum_fields: list(ctx, "enum_fields")?,
            identical,
            identical_to,
        })
    }

    /// Every DataTable the block reads: the output ones and their copies.
    pub fn read_paths(&self) -> impl Iterator<Item = &String> {
        self.paths.iter().chain(&self.identical)
    }

    /// Whether more than one DataTable is output (then every row gets `_table`).
    pub fn several_tables(&self) -> bool {
        self.paths.len() > 1
    }

    /// The `drop` path covering `path`, with its reason.
    pub fn dropped(&self, path: &str) -> Option<(&str, &'static str)> {
        self.drops
            .iter()
            .find(|(declared, _)| covers(declared, path))
            .map(|(declared, reason)| (declared.as_str(), *reason))
    }

    /// Why the DataTable row `key` gives no output row; `None` for one that does.
    pub fn skipped_row(&self, key: &str) -> Option<&'static str> {
        self.skipped_rows
            .iter()
            .find(|(skipped, _)| skipped == key)
            .map(|(_, reason)| *reason)
    }

    /// The `assert_default` path covering `path`.
    pub fn asserted(&self, path: &str) -> Option<&str> {
        first_covering(&self.asserted, path)
    }

    /// The `child` path covering `path`.
    pub fn child(&self, path: &str) -> Option<&str> {
        first_covering(&self.children, path)
    }

    /// Whether `path` is an array exploded by this block.
    pub fn is_exploded(&self, path: &str) -> bool {
        self.arrays
            .iter()
            .any(|entry| entry.parts.iter().any(|part| part == path))
    }

    /// Every path that must match at least once, with the parameter that declares it.
    fn declared(&self) -> Vec<(&'static str, &str)> {
        let mut declared: Vec<(&'static str, &str)> = self
            .drops
            .iter()
            .map(|(p, _)| ("drop", p.as_str()))
            .collect();
        declared.extend(
            self.skipped_rows
                .iter()
                .map(|(key, _)| ("skip_rows", key.as_str())),
        );
        for (param, paths) in [
            ("assert_default", &self.asserted),
            ("child", &self.children),
            ("parent", &self.parents),
            ("enum_fields", &self.enum_fields),
        ] {
            declared.extend(paths.iter().map(|p| (param, p.as_str())));
        }
        declared
    }

    /// Fails if a declared path matched nothing in the selected tables: a renamed field never
    /// disappears silently.
    pub fn check_matched(
        &self,
        ctx: &ExtractContext<'_>,
        matched: &Matched,
    ) -> Result<(), ImportError> {
        let unmatched: Vec<String> = self
            .declared()
            .into_iter()
            .filter(|(_, path)| !matched.0.contains(*path))
            .map(|(param, path)| format!("{param} `{path}`"))
            .collect();
        if unmatched.is_empty() {
            return Ok(());
        }
        Err(ctx.fail(format!(
            "param path matches nothing in the selected tables: {}",
            unmatched.join(", ")
        )))
    }
}

/// The declared paths that matched at least once.
#[derive(Debug, Default)]
pub(super) struct Matched(BTreeSet<String>);

impl Matched {
    pub fn note(&mut self, declared: &str) {
        if !self.0.contains(declared) {
            self.0.insert(declared.to_owned());
        }
    }
}

/// `declared` covers `path` if they are equal or `path` lies below it (`Scale` covers `Scale.X`).
pub(super) fn covers(declared: &str, path: &str) -> bool {
    path.strip_prefix(declared)
        .is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
}

fn first_covering<'p>(declared: &'p [String], path: &str) -> Option<&'p str> {
    declared
        .iter()
        .find(|d| covers(d, path))
        .map(String::as_str)
}

fn optional(ctx: &ExtractContext<'_>, name: &str) -> Result<Option<String>, ImportError> {
    if ctx.param(name).is_none() {
        return Ok(None);
    }
    let text = ctx.text_param(name)?;
    if text.is_empty() {
        return Err(ctx.fail(format!("parameter `{name}` is empty")));
    }
    Ok(Some(text))
}

/// The entries of a `|`-separated list parameter; empty when the parameter is not given.
fn list(ctx: &ExtractContext<'_>, name: &str) -> Result<Vec<String>, ImportError> {
    let Some(text) = optional(ctx, name)? else {
        return Ok(Vec::new());
    };
    let entries: Vec<String> = text.split(LIST).map(str::to_owned).collect();
    if entries.iter().any(String::is_empty) {
        return Err(ctx.fail(format!("parameter `{name}` has an empty entry")));
    }
    Ok(entries)
}

/// The groups `entries=reason` of the parameter `name`, separated by `;`; each entry is a `what`.
fn groups(
    ctx: &ExtractContext<'_>,
    name: &str,
    what: &str,
) -> Result<Vec<(String, &'static str)>, ImportError> {
    let Some(text) = optional(ctx, name)? else {
        return Ok(Vec::new());
    };
    let mut entries = Vec::new();
    for group in text.split(GROUP) {
        let Some((paths, reason)) = group.split_once(REASON) else {
            return Err(ctx.fail(format!("{name} group without reason: `{group}`")));
        };
        if reason.trim().is_empty() || reason.contains(REASON) {
            return Err(ctx.fail(format!(
                "{name} group `{group}`: the reason must be non-empty and must not contain `=`"
            )));
        }
        let reason = intern(reason);
        for entry in paths.split(LIST) {
            if entry.is_empty() {
                return Err(ctx.fail(format!("{name} group `{group}` has an empty {what}")));
            }
            entries.push((entry.to_owned(), reason));
        }
    }
    Ok(entries)
}

/// The text with a `'static` lifetime, kept once per distinct text for the life of the process: the
/// dropped list holds `&'static str` reasons, and these reasons come from the mapping files, so their
/// number is bounded by the mapping files read.
fn intern(text: &str) -> &'static str {
    static TEXTS: OnceLock<Mutex<BTreeSet<&'static str>>> = OnceLock::new();
    let mut texts = TEXTS
        .get_or_init(Mutex::default)
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    if let Some(known) = texts.get(text) {
        return known;
    }
    let kept: &'static str = Box::leak(text.to_owned().into_boxed_str());
    texts.insert(kept);
    kept
}
