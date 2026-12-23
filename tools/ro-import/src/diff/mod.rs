//! What changed in the client data between two build snapshots (`ro-import diff`, K36).
//!
//! The snapshots are compared as they are, before any mapping: a table no mapping reads is compared
//! like every other, so nothing the client changed stays unseen. The mappings only say who reads a
//! table ([`readers`]) and which keys identify its rows. No database is used.
//!
//! - Row files (`dump_ram_*.jsonl`, …): rows are matched by the key of their mapping, else by the
//!   primary key of the client's own schema, else by a usual id column, else as a whole.
//! - Package files (`{path, exports}`): every package is a table; the rows of a DataTable are its rows,
//!   the exports of any other package are (a level: its placed actors and their parts).
//! - `.json`: the top-level keys are the rows; `.ini`: the keys of every section; `.sql`: the tables and
//!   columns of the client's schema ([`schema`]).
//!
//! Not compared, because they change whenever a package is saved again: the position of an export in
//! its package, also at the end of an object path, and the note from which template a level value came
//! ([`rows::POSITION_KEYS`]).

mod display;
mod files;
pub mod readers;
pub mod rows;
pub mod schema;
mod tables;

use std::collections::{BTreeMap, BTreeSet};
use std::path::PathBuf;

use ro_util::ClientBuild;

use crate::error::ImportError;
use crate::extract::ExtractorRegistry;
use crate::mapping::load_mappings;
use crate::snapshot::{FileEntry, PROTOTYPE_ORIGIN, RAMTABLES_PREFIX, SCHEMA_TARGET, Snapshot};
use readers::Reader;
use rows::{RowDiff, RowNote};
use schema::SchemaDiff;

/// Prefixes of the row files before the name of the client table.
const TABLE_PREFIXES: [&str; 3] = [RAMTABLES_PREFIX, "live_ram_", "pcache_"];

/// The client's own schema in a snapshot.
const SCHEMA_FILE: &str = SCHEMA_TARGET;

/// What to compare.
#[derive(Debug, Clone)]
pub struct DiffOptions {
    /// The directory of all snapshots.
    pub builds_dir: PathBuf,
    /// The older build.
    pub from: ClientBuild,
    /// The newer build.
    pub to: ClientBuild,
    /// The directory of the mapping files.
    pub mapping_dir: PathBuf,
}

/// Whether a table is in both builds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Presence {
    /// Only the newer build has it.
    Added,
    /// Only the older build has it.
    Removed,
    /// Both have it.
    Both,
}

/// One client table or package that differs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TableDiff {
    /// The snapshot file.
    pub file: String,
    /// The table (`ITEMBASE`) or the package (`/Game/MMO/DataTables/Mount/DT_MountInfoDB`).
    pub table: String,
    /// Whether both builds have it.
    pub presence: Presence,
    /// The classes of the exports of a package that differ.
    pub classes: BTreeSet<String>,
    /// Rows only the newer build has.
    pub added: Vec<RowNote>,
    /// Rows only the older build has.
    pub removed: Vec<RowNote>,
    /// Rows both have, with other values.
    pub changed: Vec<RowDiff>,
    /// The mappings that read it.
    pub readers: Vec<Reader>,
}

/// A file only one of the snapshots has.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileNote {
    /// The snapshot path.
    pub file: String,
    /// The mappings that read it.
    pub readers: Vec<Reader>,
}

/// The differences between two snapshots.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ContentDiff {
    /// The older build.
    pub from: ClientBuild,
    /// The newer build.
    pub to: ClientBuild,
    /// Files with the same content in both.
    pub equal_files: usize,
    /// Files only the older snapshot has.
    pub files_removed: Vec<FileNote>,
    /// Files only the newer snapshot has.
    pub files_added: Vec<FileNote>,
    /// The tables that differ, by file and table.
    pub tables: Vec<TableDiff>,
    /// Tables and columns of the client's own schema that differ.
    pub schema: Vec<SchemaDiff>,
    /// The mappings that read the rows of each table in `schema`.
    pub schema_readers: BTreeMap<String, Vec<Reader>>,
    /// Files that differ in a form this tool cannot read.
    pub unread: Vec<String>,
    /// Files that differ as text but hold the same values.
    pub same_values: Vec<String>,
    /// Files that are the same in both and come from the old prototype, which no tool of this
    /// repository reads again: they may be the old build's files, copied. With the tables that read
    /// them. Empty for snapshots taken since the prototype's files left the list (G-K36-04, G-K36-05).
    pub not_refreshed: Vec<FileNote>,
    /// Origins whose files came from a directory of the same name in both snapshots.
    pub same_source: BTreeMap<String, String>,
}

impl ContentDiff {
    /// Whether no value, table, column or file differs. The notes about files that were not read
    /// again stay.
    pub fn is_empty(&self) -> bool {
        self.files_removed.is_empty()
            && self.files_added.is_empty()
            && self.tables.is_empty()
            && self.schema.is_empty()
            && self.unread.is_empty()
    }
}

/// Compares the snapshots of two builds. Every file is checked against its manifest while it is read.
pub fn diff_builds(options: &DiffOptions) -> Result<ContentDiff, ImportError> {
    let open =
        |build: &ClientBuild| Snapshot::open(&options.builds_dir.join(build.as_str()), build);
    let (from, to) = (open(&options.from)?, open(&options.to)?);
    let mappings = load_mappings(&options.mapping_dir, &ExtractorRegistry::builtin())?;

    let mut out = ContentDiff {
        from: options.from.clone(),
        to: options.to.clone(),
        equal_files: 0,
        files_removed: Vec::new(),
        files_added: Vec::new(),
        tables: Vec::new(),
        schema: Vec::new(),
        schema_readers: BTreeMap::new(),
        unread: Vec::new(),
        same_values: Vec::new(),
        not_refreshed: Vec::new(),
        same_source: same_source(&from, &to),
    };
    let note = |file: &FileEntry| FileNote {
        file: file.path.clone(),
        readers: readers::of_file(&mappings, &file.path),
    };
    let client_schema = client_schema(&from, &to)?;
    for old in &from.manifest().files {
        let Some(new) = entry(&to, &old.path) else {
            out.files_removed.push(note(old));
            continue;
        };
        if old.sha256 == new.sha256 {
            from.verify(std::slice::from_ref(old))?;
            to.verify(std::slice::from_ref(new))?;
            out.equal_files += 1;
            if old.origin == PROTOTYPE_ORIGIN && options.from != options.to {
                out.not_refreshed.push(note(old));
            }
            continue;
        }
        if old.path == SCHEMA_FILE {
            out.schema = schema::diff(&client_schema.from, &client_schema.to);
            for change in &out.schema {
                let readers = readers::of_client_table(&mappings, &change.table);
                out.schema_readers.insert(change.table.clone(), readers);
            }
            if out.schema.is_empty() {
                out.same_values.push(old.path.clone());
            }
            continue;
        }
        let keys = tables::KeySource {
            mappings: &mappings,
            schema: &client_schema.to,
        };
        match tables::diff_file((&from, old), (&to, new), &keys)? {
            Some(found) if found.is_empty() => out.same_values.push(old.path.clone()),
            Some(found) => out.tables.extend(found),
            None => out.unread.push(old.path.clone()),
        }
    }
    for new in &to.manifest().files {
        if entry(&from, &new.path).is_none() {
            out.files_added.push(note(new));
        }
    }
    out.tables
        .sort_by(|a, b| (&a.file, &a.table).cmp(&(&b.file, &b.table)));
    Ok(out)
}

struct ClientSchema {
    from: schema::Tables,
    to: schema::Tables,
}

/// The client's schema of both builds; empty where a snapshot has no schema file.
fn client_schema(from: &Snapshot, to: &Snapshot) -> Result<ClientSchema, ImportError> {
    let read = |snapshot: &Snapshot| -> Result<schema::Tables, ImportError> {
        match entry(snapshot, SCHEMA_FILE) {
            Some(file) => {
                let text = files::read_text(snapshot, file)?;
                schema::parse(&text).map_err(|msg| files::row_error(SCHEMA_FILE, 1, msg))
            }
            None => Ok(schema::Tables::new()),
        }
    };
    Ok(ClientSchema {
        from: read(from)?,
        to: read(to)?,
    })
}

fn entry<'s>(snapshot: &'s Snapshot, path: &str) -> Option<&'s FileEntry> {
    snapshot.manifest().files.iter().find(|f| f.path == path)
}

/// Two builds are never read from one memory dump or export, so the same name is a sign that the newer
/// snapshot was filled with the older build's files. The prototype always has the same name.
fn same_source(from: &Snapshot, to: &Snapshot) -> BTreeMap<String, String> {
    let (old, new) = (from.manifest(), to.manifest());
    if old.client_build == new.client_build {
        return BTreeMap::new();
    }
    old.source_root
        .iter()
        .filter(|(origin, root)| {
            origin.as_str() != PROTOTYPE_ORIGIN && new.source_root.get(*origin) == Some(*root)
        })
        .map(|(origin, root)| (origin.clone(), root.clone()))
        .collect()
}
