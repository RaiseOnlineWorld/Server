//! Where the repository names the things that changed.

use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};

use crate::finding::Touches;

/// Which part of [`Touches`] a directory belongs to.
#[derive(Debug, Clone, Copy)]
enum Place {
    Catalog,
    Mapping,
    Migration,
    Code,
}

/// The directories that are searched, with the extensions of their files.
const SEARCHED: [(&str, &str, Place); 6] = [
    ("catalog", "toml", Place::Catalog),
    ("docs/data/mapping", "toml", Place::Mapping),
    ("migrations", "sql", Place::Migration),
    ("crates", "rs", Place::Code),
    ("crates", "lua", Place::Code),
    ("scripts/lua", "lua", Place::Code),
];

/// Directories that would only repeat what changed: the enum lists and build layers of the catalog,
/// generated code, and migrations that are no longer run.
const SKIPPED: [&str; 4] = [
    "catalog/enums",
    "catalog/builds",
    "crates/ro-protocol/src/generated",
    "migrations/archive",
];

/// Why the repository could not be searched.
#[derive(Debug, thiserror::Error)]
#[error("{path}: {source}", path = .path.display())]
pub struct UsageError {
    path: PathBuf,
    source: std::io::Error,
}

/// The places that name each searched word.
#[derive(Debug, Default)]
pub struct Usage {
    found: BTreeMap<String, Touches>,
    /// How many files were read (vacuum guard).
    pub files: usize,
}

impl Usage {
    /// Searches the repository at `root` for `words`. A word is an identifier or two of them joined by a
    /// dot; only whole identifiers count. A directory that does not exist is passed over.
    pub fn scan(root: &Path, words: &BTreeSet<String>) -> Result<Self, UsageError> {
        let mut usage = Self::default();
        for (directory, extension, place) in SEARCHED {
            let mut files = Vec::new();
            list(root, directory, extension, &mut files)?;
            for file in files {
                let path = root.join(&file);
                let bytes = std::fs::read(&path).map_err(|source| UsageError { path, source })?;
                usage.files += 1;
                usage.file(&file, &String::from_utf8_lossy(&bytes), place, words);
            }
        }
        Ok(usage)
    }

    fn file(&mut self, file: &str, text: &str, place: Place, words: &BTreeSet<String>) {
        // Word to its first line and the number of lines that name it.
        let mut hits: BTreeMap<&str, (usize, usize)> = BTreeMap::new();
        for (index, line) in text.lines().enumerate() {
            let named: BTreeSet<&str> = names(line).filter(|n| words.contains(*n)).collect();
            for name in named {
                hits.entry(name).or_insert((index + 1, 0)).1 += 1;
            }
        }
        for (name, (line, lines)) in hits {
            let at = match lines {
                1 => format!("{file}:{line}"),
                _ => format!("{file}:{line} (and {} more)", lines - 1),
            };
            let touches = self.found.entry(name.to_owned()).or_default();
            let list = match place {
                Place::Catalog => &mut touches.catalog,
                Place::Mapping => &mut touches.mappings,
                Place::Migration => &mut touches.migrations,
                Place::Code => &mut touches.code,
            };
            list.insert(at);
        }
    }

    /// Adds the places of every word to `touches`.
    pub fn add_to(&self, words: &BTreeSet<String>, touches: &mut Touches) {
        for found in words.iter().filter_map(|word| self.found.get(word)) {
            touches.catalog.extend(found.catalog.iter().cloned());
            touches.mappings.extend(found.mappings.iter().cloned());
            touches.migrations.extend(found.migrations.iter().cloned());
            touches.code.extend(found.code.iter().cloned());
        }
    }
}

/// The identifiers of a line, and every two that are joined by a dot.
fn names(line: &str) -> impl Iterator<Item = &str> {
    let is_part = |c: char| c.is_ascii_alphanumeric() || c == '_';
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut start = None;
    for (at, c) in line.char_indices().chain([(line.len(), ' ')]) {
        match (start, is_part(c)) {
            (None, true) => start = Some(at),
            (Some(from), false) => {
                spans.push((from, at));
                start = None;
            }
            _ => {}
        }
    }
    let joined: Vec<(usize, usize)> = spans
        .windows(2)
        .filter_map(|pair| match pair {
            [(from, end), (next, to)] if line.get(*end..*next) == Some(".") => Some((*from, *to)),
            _ => None,
        })
        .collect();
    spans
        .into_iter()
        .chain(joined)
        .filter_map(move |(from, to)| line.get(from..to))
}

/// The files below `directory` as paths from the root with `/`, sorted.
fn list(
    root: &Path,
    directory: &str,
    extension: &str,
    out: &mut Vec<String>,
) -> Result<(), UsageError> {
    let path = root.join(directory);
    if SKIPPED.contains(&directory) || !path.is_dir() {
        return Ok(());
    }
    let error = |source| UsageError {
        path: path.clone(),
        source,
    };
    let mut names = Vec::new();
    for entry in std::fs::read_dir(&path).map_err(error)? {
        let entry = entry.map_err(error)?;
        let is_dir = entry.file_type().map_err(error)?.is_dir();
        names.push((entry.file_name().to_string_lossy().into_owned(), is_dir));
    }
    names.sort();
    for (name, is_dir) in names {
        let below = format!("{directory}/{name}");
        if is_dir {
            if name != "target" {
                list(root, &below, extension, out)?;
            }
        } else if name.rsplit_once('.').is_some_and(|(_, e)| e == extension) {
            out.push(below);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_a_whole_identifier_or_two_joined_by_a_dot() {
        let found: Vec<&str> = names("FROM content.item_base b, x::Say(a.b.c) -- é").collect();
        assert_eq!(
            found,
            [
                "FROM",
                "content",
                "item_base",
                "b",
                "x",
                "Say",
                "a",
                "b",
                "c",
                "content.item_base",
                "a.b",
                "b.c",
            ]
        );
    }

    #[test]
    fn a_file_is_named_once_per_word_with_its_first_line() {
        let words: BTreeSet<String> = ["content.item", "Say"].map(str::to_owned).into();
        let mut usage = Usage::default();
        let text = "a\ncontent.item content.item\ncontent.items\nSay\ncontent.item";
        usage.file("crates/a.rs", text, Place::Code, &words);
        let mut touches = Touches::default();
        usage.add_to(&words, &mut touches);
        let code: Vec<_> = touches.code.iter().map(String::as_str).collect();
        assert_eq!(code, ["crates/a.rs:2 (and 1 more)", "crates/a.rs:4"]);
        assert!(touches.migrations.is_empty());
    }
}
