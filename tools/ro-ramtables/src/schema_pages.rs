//! The client's own database schema (`sqlite_master`) from the SQLite page cache of a dump.
//!
//! `sqlite_master` is the b-tree that starts at page 1. Its records hold the `CREATE` texts; a text that
//! does not fit its page continues on overflow pages, and those are usually no longer cached: in the
//! in-zone dump of build 2026-12-04 all 49 b-tree pages were there, and of all 54 long texts not even the
//! first overflow page.
//! But every record keeps its beginning, the root page and the **length** of its text on the b-tree
//! page. So a text that cannot be read whole is compared with an already known one: the same root page,
//! the same length and the same beginning mean the same text ([`Origin::Known`]). Anything else is an
//! [`Unread`] entry, which names a table the new client changed.
//!
//! The output has the form [`Schema::parse`](crate::schema::Schema::parse) reads: a comment
//! `-- table <name> rootpage=<n>` before every statement, in the order of the b-tree. The texts are
//! byte for byte those of the database, also their line ends, because their length is compared the
//! next time.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt::Write as _;

use crate::build::BuildSpec;
use crate::error::{Error, Result};
use crate::minidump::Minidump;
use crate::pages::{PAGE1_HEADER, scan};
use crate::sqlite_page::{Cell, Page, Stored, leaf_cells, parse_children, record_prefix};

/// The root page of `sqlite_master`.
const SCHEMA_ROOT: u32 = 1;
/// The columns of `sqlite_master`: type, name, tbl_name, rootpage, sql.
const NAME: usize = 1;
const ROOT_PAGE: usize = 3;
const SQL: usize = 4;
/// Why the b-tree walk stops: no real schema is this large.
const MAX_PAGES: usize = 10_000;

/// Where a text comes from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Origin {
    /// Read whole from the dump.
    Read,
    /// The known text, whose root page, length and beginning equal those in the dump.
    Known,
}

/// A table or index of the client's database.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Entry {
    /// `table` or `index`.
    pub kind: String,
    /// Its name.
    pub name: String,
    /// The root page of its b-tree.
    pub root_page: i64,
    /// Its `CREATE` text.
    pub sql: String,
    /// Where the text comes from.
    pub origin: Origin,
}

/// A table or index whose text cannot be given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unread {
    /// Its name.
    pub name: String,
    /// How long its text is, in bytes.
    pub length: usize,
    /// The beginning that is on the b-tree page.
    pub beginning: String,
    /// Why the known text could not be used.
    pub why: String,
}

/// What a dump holds of the client's schema.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ClientSchema {
    /// The entries with a text, in the order of the b-tree.
    pub entries: Vec<Entry>,
    /// The entries without one.
    pub unread: Vec<Unread>,
    /// B-tree pages of `sqlite_master` that are not cached or damaged: their entries are not known at
    /// all, not even by name.
    pub missing_pages: Vec<u32>,
}

impl ClientSchema {
    /// Whether every entry of the client's database has its text.
    pub fn is_complete(&self) -> bool {
        self.unread.is_empty() && self.missing_pages.is_empty() && !self.entries.is_empty()
    }

    /// The schema text.
    pub fn text(&self) -> String {
        let mut out = String::new();
        for e in &self.entries {
            // Writing to a String never fails.
            let _ = write!(
                out,
                "-- {} {} rootpage={}\n{};\n\n",
                e.kind, e.name, e.root_page, e.sql
            );
        }
        out
    }
}

/// The texts of an earlier schema file: name to (root page, text).
type Known = BTreeMap<String, (i64, String)>;

/// Reads a schema text of this module or of the prototype (the same form). The prototype wrote its file
/// on Windows in text mode, which puts a carriage return before every line feed: its headings end in
/// one. Taking them out again gives the texts of the database, some of which have their own.
fn known_texts(text: &str) -> Known {
    let in_text_mode = text
        .split_inclusive('\n')
        .find(|line| heading(line).is_some())
        .is_some_and(|line| line.ends_with("\r\n"));
    let restored = text.replace("\r\n", "\n");
    let text = if in_text_mode { &restored } else { text };
    let mut known = Known::new();
    let mut current: Option<(String, i64, String)> = None;
    let mut finish = |entry: Option<(String, i64, String)>| {
        if let Some((name, root, sql)) = entry {
            let sql = sql.trim_end();
            let sql = sql.strip_suffix(';').unwrap_or(sql);
            known.insert(name, (root, sql.to_owned()));
        }
    };
    for line in text.split_inclusive('\n') {
        if let Some((name, root)) = heading(line) {
            finish(current.take());
            current = Some((name, root, String::new()));
        } else if let Some((_, _, sql)) = &mut current {
            sql.push_str(line);
        }
    }
    finish(current);
    known
}

/// `-- table <name> rootpage=<n>` or `-- index …`.
fn heading(line: &str) -> Option<(String, i64)> {
    let mut words = line.strip_prefix("-- ")?.split_whitespace();
    let kind = words.next()?;
    let name = words.next()?;
    let root = words.next()?.strip_prefix("rootpage=")?.parse().ok()?;
    ["table", "index"]
        .contains(&kind)
        .then(|| (name.to_owned(), root))
}

/// The cached pages by number; a page can be cached in several versions, some of them damaged.
type Pages = BTreeMap<u32, Vec<Vec<u8>>>;

/// Reads the client's schema from the page cache of `dump`. `known` is an earlier schema text.
pub fn read_schema(dump: &Minidump, spec: &BuildSpec, known: &str) -> Result<ClientSchema> {
    let p = spec
        .pages
        .ok_or_else(|| Error::Build("the build file has no [pages] section".into()))?;
    let (_, raw) = scan(dump, &p)?;
    let mut pages = Pages::new();
    for (number, bytes) in raw {
        pages.entry(number).or_default().push(bytes);
    }
    Ok(from_pages(&pages, &known_texts(known)))
}

fn from_pages(pages: &Pages, known: &Known) -> ClientSchema {
    let mut out = ClientSchema::default();
    let mut cells: Vec<Cell> = Vec::new();
    let mut visited = BTreeSet::new();
    // Depth first with the left child on top, so the cells come in the order of the b-tree.
    let mut open = vec![SCHEMA_ROOT];
    while let Some(number) = open.pop() {
        if !visited.insert(number) || visited.len() > MAX_PAGES {
            continue;
        }
        let header = if number == SCHEMA_ROOT {
            PAGE1_HEADER
        } else {
            0
        };
        let versions = pages.get(&number).map(Vec::as_slice).unwrap_or_default();
        let interior = versions.iter().find_map(|v| parse_children(v, header).ok());
        let leaf = || versions.iter().find_map(|v| leaf_cells(v, header).ok());
        if let Some(Page::Interior { children }) = interior {
            open.extend(children.into_iter().rev());
        } else if let Some(found) = leaf() {
            cells.extend(found);
        } else {
            out.missing_pages.push(number);
        }
    }
    for cell in cells {
        add(&mut out, &cell, pages, known);
    }
    out
}

/// The payload of a cell: whole when every overflow page is cached, else as far as it goes.
fn payload(cell: &Cell, pages: &Pages) -> Vec<u8> {
    let mut bytes = cell.local.clone();
    let mut next = cell.overflow;
    let mut seen = BTreeSet::new();
    while let Some(number) = next.filter(|n| *n != 0 && bytes.len() < cell.payload) {
        // An overflow page has no mark of its own, so of several versions none can be chosen.
        let page = match pages.get(&number).map(Vec::as_slice) {
            Some([page]) if seen.insert(number) => page,
            _ => break,
        };
        let Some((head, content)) = page.split_first_chunk::<4>() else {
            break;
        };
        let wanted = content.len().min(cell.payload - bytes.len());
        bytes.extend(content.iter().take(wanted));
        next = Some(u32::from_be_bytes(*head));
    }
    bytes
}

fn add(out: &mut ClientSchema, cell: &Cell, pages: &Pages, known: &Known) {
    let bytes = payload(cell, pages);
    let Ok(record) = record_prefix(&bytes) else {
        return out.unread.push(Unread {
            name: format!("(row {})", cell.rowid),
            length: cell.payload,
            beginning: String::new(),
            why: "its record cannot be read".to_owned(),
        });
    };
    let text = |index: usize| match record.values.get(index) {
        Some(Stored::Text(text)) => Some(text.clone()),
        _ => None,
    };
    let (kind, name) = (text(0), text(NAME));
    let root_page = match record.values.get(ROOT_PAGE) {
        Some(Stored::Int(page)) => Some(*page),
        _ => None,
    };
    let (Some(kind), Some(name), Some(root_page)) = (kind, name, root_page) else {
        return out.unread.push(Unread {
            name: format!("(row {})", cell.rowid),
            length: cell.payload,
            beginning: String::new(),
            why: "its name is not on the b-tree page".to_owned(),
        });
    };
    let mut entry = |sql: String, origin| {
        out.entries.push(Entry {
            kind: kind.clone(),
            name: name.clone(),
            root_page,
            sql,
            origin,
        });
    };
    match (record.values.get(SQL), record.cut) {
        // SQLite's own index of a UNIQUE column has no text.
        (Some(Stored::Null), _) => {}
        (Some(Stored::Text(sql)), _) => entry(sql.clone(), Origin::Read),
        (None, Some((length, beginning))) => {
            let why = match known.get(&name) {
                None => "it is not in the known schema".to_owned(),
                Some((root, _)) if *root != root_page => {
                    format!("its root page was {root} and is {root_page}")
                }
                Some((_, sql)) if sql.len() != length => {
                    format!("the known text has {} bytes", sql.len())
                }
                Some((_, sql)) if !sql.as_bytes().starts_with(&beginning) => {
                    "the known text begins differently".to_owned()
                }
                Some((_, sql)) => return entry(sql.clone(), Origin::Known),
            };
            out.unread.push(Unread {
                name,
                length,
                beginning: String::from_utf8_lossy(&beginning).into_owned(),
                why,
            });
        }
        _ => out.unread.push(Unread {
            name,
            length: 0,
            beginning: String::new(),
            why: "its text is not a text".to_owned(),
        }),
    }
}
