//! The differences as `ro-import diff` prints them: one line per table, row and value.

use std::fmt;

use super::rows::{FieldDiff, RowNote};
use super::schema::{SchemaChange, SchemaDiff};
use super::{ContentDiff, FileNote, Presence, TableDiff};

impl fmt::Display for RowNote {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match &self.name {
            Some(name) => write!(f, "{} \"{name}\"", self.key),
            None => f.write_str(&self.key),
        }
    }
}

impl fmt::Display for FieldDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = if self.path.is_empty() {
            "value"
        } else {
            &self.path
        };
        match (&self.from, &self.to) {
            (Some(from), Some(to)) => write!(f, "{path} {from} -> {to}"),
            (None, Some(to)) => write!(f, "{path} new: {to}"),
            (Some(from), None) => write!(f, "{path} gone, was {from}"),
            (None, None) => f.write_str(path),
        }
    }
}

impl fmt::Display for SchemaDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let table = &self.table;
        match &self.change {
            SchemaChange::TableAdded(columns) => {
                write!(f, "{table}: new table ({})", columns.join(", "))
            }
            SchemaChange::TableRemoved => write!(f, "{table}: the table is gone"),
            SchemaChange::ColumnAdded {
                column,
                declaration,
            } => write!(f, "{table}.{column}: new column ({declaration})"),
            SchemaChange::ColumnRemoved { column } => {
                write!(f, "{table}.{column}: the column is gone")
            }
            SchemaChange::ColumnChanged { column, from, to } => {
                write!(f, "{table}.{column}: {from} -> {to}")
            }
        }
    }
}

fn readers(names: &[super::Reader]) -> String {
    if names.is_empty() {
        return "read by no mapping".to_owned();
    }
    let names: Vec<&str> = names.iter().map(|r| r.target.as_str()).collect();
    format!("read by {}", names.join(", "))
}

fn files(f: &mut fmt::Formatter<'_>, title: &str, notes: &[FileNote]) -> fmt::Result {
    if notes.is_empty() {
        return Ok(());
    }
    writeln!(f, "{title}: {}", notes.len())?;
    for note in notes {
        writeln!(f, "  {} ({})", note.file, readers(&note.readers))?;
    }
    Ok(())
}

impl fmt::Display for TableDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let presence = match self.presence {
            Presence::Added => " (new)",
            Presence::Removed => " (gone)",
            Presence::Both => "",
        };
        writeln!(
            f,
            "{}{presence}: {} added, {} removed, {} changed; {}; {}",
            self.table,
            self.added.len(),
            self.removed.len(),
            self.changed.len(),
            self.file,
            readers(&self.readers)
        )?;
        for row in &self.added {
            writeln!(f, "  + {row}")?;
        }
        for row in &self.removed {
            writeln!(f, "  - {row}")?;
        }
        for row in &self.changed {
            let fields: Vec<String> = row.fields.iter().map(ToString::to_string).collect();
            writeln!(f, "  ~ {}: {}", row.row, fields.join("; "))?;
        }
        Ok(())
    }
}

impl fmt::Display for ContentDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        writeln!(
            f,
            "client data {} -> {}: {} file(s) equal, {} table(s) differ",
            self.from,
            self.to,
            self.equal_files,
            self.tables.len()
        )?;
        for (origin, root) in &self.same_source {
            writeln!(
                f,
                "WARNING: both snapshots took their `{origin}` files from `{root}`"
            )?;
        }
        files(
            f,
            "not read again (old prototype files, equal in both)",
            &self.not_refreshed,
        )?;
        files(f, "files gone", &self.files_removed)?;
        files(f, "files new", &self.files_added)?;
        for file in &self.unread {
            writeln!(f, "differs, but cannot be read by this tool: {file}")?;
        }
        for file in &self.same_values {
            writeln!(f, "written differently, same values: {file}")?;
        }
        for change in &self.schema {
            writeln!(f, "client schema: {change}")?;
        }
        for table in &self.tables {
            write!(f, "{table}")?;
        }
        Ok(())
    }
}
