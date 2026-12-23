//! Findings from the client data: tables, columns, rows, texts, levels.

use std::collections::{BTreeMap, BTreeSet};

use ro_import::diff::readers::{Reader, Reading};
use ro_import::diff::rows::{FieldDiff, FieldKind, RowDiff, RowNote};
use ro_import::diff::schema::{SchemaChange, SchemaDiff};
use ro_import::diff::{ContentDiff, Presence, TableDiff};

use crate::finding::{Area, Danger, Finding, count};

/// Parts of a table or package name and the area they stand for; the first match counts. Compared
/// without case.
const AREAS: [(&str, Area); 40] = [
    ("quest", Area::Quests),
    ("rate_info_monster", Area::Monsters),
    ("monster", Area::Monsters),
    ("/npc", Area::Monsters),
    ("rate_info_exchange", Area::Shops),
    ("sellingitem", Area::Shops),
    ("premium", Area::Shops),
    ("craft", Area::Professions),
    ("exchange", Area::Shops),
    ("changeitem", Area::Shops),
    ("change_item", Area::Shops),
    ("magic", Area::Skills),
    ("skill", Area::Skills),
    ("gathering", Area::Professions),
    ("fish", Area::Professions),
    ("dismantle", Area::Professions),
    ("career", Area::Professions),
    ("/game/maps/", Area::Maps),
    ("worldmap", Area::Maps),
    ("teleportgate", Area::Maps),
    ("minimap", Area::Maps),
    ("zone", Area::Maps),
    ("dungeon", Area::Maps),
    ("mount", Area::Rules),
    ("petinfo", Area::Rules),
    ("item", Area::Items),
    ("rune", Area::Items),
    ("upgrade", Area::Items),
    ("armor", Area::Items),
    ("cloak", Area::Items),
    ("level_up", Area::Rules),
    ("coefficient", Area::Rules),
    ("bonus", Area::Rules),
    ("class_reduce", Area::Rules),
    ("rank", Area::Rules),
    ("character", Area::Rules),
    ("event", Area::Rules),
    ("awaken", Area::Rules),
    ("clan", Area::Rules),
    ("defaultgame", Area::Rules),
];

/// Files whose every table is of one area, whatever its name.
const FILE_AREAS: [(&str, Area); 4] = [
    ("data/levels/level-actors.jsonl", Area::Maps),
    ("data/worldmap/", Area::Maps),
    ("data/quests/", Area::Quests),
    ("data/database/monster-info.jsonl", Area::Monsters),
];

fn area(file: &str, table: &str) -> Area {
    if let Some((_, area)) = FILE_AREAS.iter().find(|(name, _)| file.starts_with(name)) {
        return *area;
    }
    let table = table.to_ascii_lowercase();
    AREAS
        .iter()
        .find(|(part, _)| table.contains(part))
        .map_or(Area::Other, |(_, area)| *area)
}

/// The findings of a snapshot comparison, in no order.
pub fn findings(diff: &ContentDiff) -> Vec<Finding> {
    let mut out: Vec<Finding> = diff.tables.iter().flat_map(table).collect();
    for change in &diff.schema {
        let readers = diff.schema_readers.get(&change.table);
        out.push(schema(
            change,
            readers.map(Vec::as_slice).unwrap_or_default(),
        ));
    }
    for note in &diff.files_removed {
        let danger = if note.readers.is_empty() {
            Danger::Unknown
        } else {
            Danger::Breaks
        };
        let mut finding = Finding::new(
            danger,
            Area::Tables,
            format!("The file `{}` is missing in the new snapshot", note.file),
            "Either the new client has no such table any more, or an extraction step was left out. The \
             import stops while a mapping reads the file.",
        );
        touch(&mut finding, &note.readers);
        out.push(finding);
    }
    for note in &diff.files_added {
        let mut finding = Finding::new(
            Danger::Unknown,
            Area::Tables,
            format!("The file `{}` is new in the snapshot", note.file),
            "Look what it holds, then map it or write down why it is not needed.",
        );
        touch(&mut finding, &note.readers);
        out.push(finding);
    }
    for file in &diff.unread {
        out.push(Finding::new(
            Danger::Unknown,
            Area::Tables,
            format!("The file `{file}` differs, and this tool cannot read its kind"),
            "Compare the two files by hand.",
        ));
    }
    out
}

/// Names the mappings that read a table and the tables of ours they fill.
fn touch(finding: &mut Finding, readers: &[Reader]) {
    for reader in readers {
        let mapping = format!(
            "docs/data/mapping/{} fills {}",
            reader.mapping_file(),
            reader.target
        );
        finding.touches.mappings.insert(mapping);
        finding.words.insert(reader.target.clone());
    }
}

fn schema(diff: &SchemaDiff, readers: &[Reader]) -> Finding {
    let table = &diff.table;
    let reads = |column: &str| {
        readers
            .iter()
            .any(|r| matches!(r.reading(column), Reading::Column(_)))
    };
    let unused = "No mapping reads it.";
    let (danger, title, advice) = match &diff.change {
        SchemaChange::TableAdded(columns) => (
            Danger::Unknown,
            format!("New client table {table} ({})", columns.join(", ")),
            "Add it to the build file of `ro-ramtables`, look at its rows, then map it or write down why \
             it is not needed.",
        ),
        SchemaChange::TableRemoved if readers.is_empty() => (
            Danger::Harmless,
            format!("The client table {table} is gone"),
            unused,
        ),
        SchemaChange::TableRemoved => (
            Danger::Breaks,
            format!("The client table {table} is gone, and the import reads it"),
            "Find out where the client keeps this data now, then change the mapping.",
        ),
        SchemaChange::ColumnAdded {
            column,
            declaration,
        } => (
            if readers.is_empty() {
                Danger::Unknown
            } else {
                Danger::Breaks
            },
            format!("New column {table}.{column} ({declaration})"),
            "The import stops until the mapping of the table maps the column or names it as ignored, with \
             the reason. A mapped column needs a migration (user's approval) and the code that reads it.",
        ),
        SchemaChange::ColumnRemoved { column } if reads(column) => (
            Danger::Breaks,
            format!("The column {table}.{column} is gone, and the import reads it"),
            "The import stops until the mapping no longer reads it. Decide what our column holds from now \
             on.",
        ),
        SchemaChange::ColumnRemoved { column } => (
            if readers.is_empty() {
                Danger::Harmless
            } else {
                Danger::PlaysWrong
            },
            format!("The column {table}.{column} is gone"),
            "Remove it from the ignored columns of the mapping.",
        ),
        SchemaChange::ColumnChanged { column, from, to } => (
            if reads(column) {
                Danger::PlaysWrong
            } else {
                Danger::Harmless
            },
            format!("The column {table}.{column} is declared `{to}` instead of `{from}`"),
            "Check that our column still holds every value (naming standard: the declared type decides).",
        ),
    };
    let mut finding = Finding::new(danger, Area::Tables, title, advice);
    touch(&mut finding, readers);
    finding
}

/// The findings of one table: its shape, its values, its texts, its rows.
fn table(diff: &TableDiff) -> Vec<Finding> {
    let area = area(&diff.file, &diff.table);
    let name = &diff.table;
    let mut out = Vec::new();
    match diff.presence {
        Presence::Added => {
            let mut finding = Finding::new(
                Danger::Unknown,
                area,
                format!("`{name}` is new ({})", count(diff.added.len(), "row")),
                "Look what it is for, then map it or write down why it is not needed \
                 (docs/data/pak-datatable-classification.md).",
            );
            finding.details = diff.added.iter().map(ToString::to_string).collect();
            touch(&mut finding, &diff.readers);
            return vec![finding];
        }
        Presence::Removed => {
            let danger = if diff.readers.is_empty() {
                Danger::Harmless
            } else {
                Danger::Breaks
            };
            let mut finding = Finding::new(
                danger,
                area,
                format!("`{name}` is gone ({})", count(diff.removed.len(), "row")),
                "Find out where the client keeps this data now. The import stops while a mapping names it.",
            );
            finding.details = diff.removed.iter().map(ToString::to_string).collect();
            touch(&mut finding, &diff.readers);
            return vec![finding];
        }
        Presence::Both => {}
    }
    out.extend(shape(diff, area));
    let is_text = |f: &&FieldDiff| f.kind == FieldKind::Text;
    out.extend(values(diff, area, "other texts", is_text));
    out.extend(values(diff, area, "other values", |f| !is_text(f)));
    out.extend(rows(diff, area, "new", &diff.added));
    out.extend(rows(diff, area, "gone", &diff.removed));
    for finding in &mut out {
        touch(finding, &diff.readers);
    }
    out
}

/// Fields that rows gained or lost, which the import must know about. Not a whole new row: that is no
/// change of the table's shape.
fn shape(diff: &TableDiff, area: Area) -> Vec<Finding> {
    let mut gained: BTreeMap<String, usize> = BTreeMap::new();
    let mut lost: BTreeMap<String, usize> = BTreeMap::new();
    for field in diff.changed.iter().flat_map(|row| &row.fields) {
        // An element of a list that came or went is a value, not a field.
        if field.path.ends_with("[]") {
            continue;
        }
        match (&field.from, &field.to) {
            (None, Some(_)) => *gained.entry(field.field()).or_default() += 1,
            (Some(_), None) => *lost.entry(field.field()).or_default() += 1,
            _ => {}
        }
    }
    let readings =
        |field: &str| -> Vec<Reading> { diff.readers.iter().map(|r| r.reading(field)).collect() };
    let not_named = |field: &str| readings(field).contains(&Reading::NotNamed);
    let mapped = |field: &str| {
        let readings = readings(field);
        readings.iter().any(|r| matches!(r, Reading::Column(_)))
    };
    let is_exact = diff.readers.iter().any(|r| r.exact);
    let list = |fields: &BTreeMap<String, usize>| -> Vec<String> {
        fields
            .iter()
            .map(|(field, n)| format!("{field}: in {}", count(*n, "row")))
            .collect()
    };
    let name = &diff.table;
    let mut out = Vec::new();
    if !gained.is_empty() {
        let unknown = gained.keys().any(|f| not_named(f));
        let danger = match (diff.readers.is_empty(), unknown, is_exact) {
            (true, ..) | (_, false, _) => Danger::Harmless,
            (false, true, true) => Danger::Breaks,
            (false, true, false) => Danger::Unknown,
        };
        let mut finding = Finding::new(
            danger,
            area,
            format!("`{name}` has new fields"),
            "The import stops at a field its mapping does not name. Find out what it means, then map it \
             (with a migration, after the user's approval) or name it as ignored.",
        );
        finding.details = list(&gained);
        out.push(finding);
    }
    if !lost.is_empty() {
        let danger = if lost.keys().any(|f| mapped(f)) {
            Danger::Breaks
        } else {
            Danger::Harmless
        };
        let mut finding = Finding::new(
            danger,
            area,
            format!("`{name}` lost fields"),
            "The import stops when a field it reads is missing, or fills our column with a default. Change \
             the mapping.",
        );
        finding.details = list(&lost);
        out.push(finding);
    }
    out
}

/// The rows with changed values that `select` picks.
fn values(
    diff: &TableDiff,
    area: Area,
    what: &str,
    select: impl Fn(&&FieldDiff) -> bool,
) -> Option<Finding> {
    let mut details = Vec::new();
    let mut fields: BTreeMap<String, usize> = BTreeMap::new();
    let mut is_text = true;
    for RowDiff { row, fields: all } in &diff.changed {
        let picked: Vec<&FieldDiff> = all.iter().filter(&select).collect();
        if picked.is_empty() {
            continue;
        }
        for name in picked.iter().map(|f| f.field()).collect::<BTreeSet<_>>() {
            *fields.entry(name).or_default() += 1;
        }
        is_text &= picked.iter().all(|f| f.kind == FieldKind::Text);
        let changes: Vec<String> = picked.iter().map(ToString::to_string).collect();
        details.push(format!("{row}: {}", changes.join("; ")));
    }
    if details.is_empty() {
        return None;
    }
    let is_ignored = |field: &String| {
        diff.readers
            .iter()
            .all(|r| r.reading(field) == Reading::Ignored)
    };
    let (danger, advice) = if diff.readers.is_empty() {
        (
            Danger::Harmless,
            "Our server does not read this table; only the client uses it.",
        )
    } else if fields.keys().all(is_ignored) {
        (
            Danger::Harmless,
            "The mapping leaves these fields out on purpose.",
        )
    } else if is_text {
        (
            Danger::Harmless,
            "The import of the new snapshot takes the texts over.",
        )
    } else {
        (
            Danger::PlaysWrong,
            "The import of the new snapshot takes the values over. Check rules and settings of ours that \
             were derived from the old ones.",
        )
    };
    let title = format!(
        "{} of `{}` with {what}",
        count(details.len(), "row"),
        diff.table
    );
    let mut finding = Finding::new(danger, area, title, advice);
    if fields.len() > 1 {
        let sums: Vec<String> = fields.iter().map(|(f, n)| format!("{f} ({n})")).collect();
        finding.details.push(format!("fields: {}", sums.join(", ")));
    }
    finding.details.extend(details);
    Some(finding)
}

fn rows(diff: &TableDiff, area: Area, what: &str, rows: &[RowNote]) -> Option<Finding> {
    if rows.is_empty() {
        return None;
    }
    let (danger, advice) = match (diff.readers.is_empty(), what) {
        (true, _) => (
            Danger::Harmless,
            "Our server does not read this table; only the client uses it.",
        ),
        (false, "gone") => (
            Danger::PlaysWrong,
            "Players may own or have done what is gone: the import refuses to delete a row that others \
             refer to. Decide what they get instead.",
        ),
        (false, _) => (
            Danger::PlaysWrong,
            "The import of the new snapshot adds them. What only the server knows (drops, chances, prices, \
             monster values, spawns) has to be written by hand.",
        ),
    };
    let title = format!("{} of `{}` {what}", count(rows.len(), "row"), diff.table);
    let mut finding = Finding::new(danger, area, title, advice);
    finding.details = rows.iter().map(ToString::to_string).collect();
    Some(finding)
}
