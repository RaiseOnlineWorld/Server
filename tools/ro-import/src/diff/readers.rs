//! Which mappings read a client table, and what they do with a field.

use std::collections::{BTreeMap, BTreeSet};

use super::TABLE_PREFIXES;
use crate::mapping::{Mapping, Param, SourceBlock, ValueSource};
use crate::paths::matches_pattern;

/// Extractor parameters that name the packages or the export class a block reads.
const PATH_PARAM: &str = "path";
const CLASS_PARAM: &str = "class";
/// Extractor parameter with the fields a block leaves out on purpose (`a|b=reason;c=reason`).
const DROP_PARAM: &str = "drop";

/// One mapping that reads a table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Reader {
    /// The table of our database, with its schema: `content.item_base`.
    pub target: String,
    /// Client field to the column it fills. A `^` before the field (value of the parent row) is left out.
    pub columns: BTreeMap<String, String>,
    /// Client fields the mapping leaves out on purpose.
    pub ignored: BTreeSet<String>,
    /// The mapping reads the rows as they are: the import stops when a field is missing or not named.
    /// Unset for a mapping that reads through an extractor, which has its own rules.
    pub exact: bool,
}

/// What a mapping does with a client field.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Reading {
    /// It fills this column.
    Column(String),
    /// It is left out on purpose.
    Ignored,
    /// The mapping does not name it.
    NotNamed,
}

impl Reader {
    /// The mapping file, below the mapping directory.
    pub fn mapping_file(&self) -> String {
        let table = self.target.rsplit('.').next().unwrap_or(&self.target);
        format!("{table}.toml")
    }

    /// What the mapping does with a field, given without list positions ([`FieldDiff::field`]). An
    /// extractor may name a field from the element of a list on, so the longest matching end counts.
    ///
    /// [`FieldDiff::field`]: super::rows::FieldDiff::field
    pub fn reading(&self, field: &str) -> Reading {
        let mut rest = field;
        loop {
            if let Some(column) = self.columns.get(rest) {
                return Reading::Column(column.clone());
            }
            // A mapping that leaves out a struct leaves out its members.
            let mut whole = rest;
            loop {
                if self.ignored.contains(whole) {
                    return Reading::Ignored;
                }
                match whole.rsplit_once('.') {
                    Some((parent, _)) => whole = parent,
                    None => break,
                }
            }
            match rest.split_once('.') {
                Some((_, tail)) if !self.exact => rest = tail,
                _ => return Reading::NotNamed,
            }
        }
    }
}

/// The mappings that read `file`, whatever part of it.
pub fn of_file(mappings: &[Mapping], file: &str) -> Vec<Reader> {
    select(mappings, file, |_| true)
}

/// The mappings that read the rows of a table of the client's own schema.
pub fn of_client_table(mappings: &[Mapping], table: &str) -> Vec<Reader> {
    TABLE_PREFIXES
        .iter()
        .flat_map(|prefix| of_file(mappings, &format!("{prefix}{table}.jsonl")))
        .collect()
}

/// The mappings that read a package of `file`: those that name its path or a class of its exports, and
/// those whose extractor picks its exports itself.
pub fn of_package(
    mappings: &[Mapping],
    file: &str,
    package: &str,
    classes: &BTreeSet<String>,
) -> Vec<Reader> {
    select(mappings, file, |block| {
        let text = |name: &str| match block.params.get(name) {
            Some(Param::Text(text)) => Some(text.as_str()),
            _ => None,
        };
        let names_path = text(PATH_PARAM).map(|paths| paths.split('|').any(|p| p == package));
        let names_class = text(CLASS_PARAM).map(|class| classes.contains(class));
        names_path.or(names_class).unwrap_or(true)
    })
}

fn select(mappings: &[Mapping], file: &str, reads: impl Fn(&SourceBlock) -> bool) -> Vec<Reader> {
    let mut readers = Vec::new();
    for mapping in mappings {
        let blocks: Vec<&SourceBlock> = mapping
            .sources
            .iter()
            .filter(|b| b.files.iter().any(|p| matches_pattern(p, file)) && reads(b))
            .collect();
        if blocks.is_empty() {
            continue;
        }
        let columns = mapping
            .columns
            .iter()
            .filter_map(|c| match &c.value {
                ValueSource::Key { name, .. } => {
                    Some((name.trim_start_matches('^').to_owned(), c.target.clone()))
                }
                _ => None,
            })
            .collect();
        let ignored = blocks
            .iter()
            .flat_map(|b| {
                let listed = b.ignored.iter().map(|i| i.source.clone());
                listed.chain(dropped(b))
            })
            .collect();
        readers.push(Reader {
            target: mapping.target.to_string(),
            columns,
            ignored,
            exact: blocks.iter().all(|b| b.extractor.is_none()),
        });
    }
    readers
}

/// The fields of the `drop` parameter, without list marks.
fn dropped(block: &SourceBlock) -> Vec<String> {
    let Some(Param::Text(text)) = block.params.get(DROP_PARAM) else {
        return Vec::new();
    };
    text.split(';')
        .map(|group| group.split_once('=').map_or(group, |(names, _)| names))
        .flat_map(|names| names.split('|'))
        .map(|name| {
            let name = name.trim().replace("[]", "");
            name.trim_start_matches('.').to_owned()
        })
        .filter(|name| !name.is_empty())
        .collect()
}
