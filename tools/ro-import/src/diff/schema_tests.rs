//! Reading and comparing the client's schema text.
#![allow(clippy::unwrap_used, reason = "test")]

use super::{SchemaChange, SchemaDiff, Table, Tables, diff, parse};

/// The spellings of the real file: quoted names, a comment line, a comma at the start of a line,
/// defaults in parentheses, a table constraint, an index.
const TEXT: &str = r#"
-- table A rootpage=1, with (a comma
CREATE TABLE "A" ("iNum" INTEGER NOT NULL
, Speed TINYINT  NOT NULL DEFAULT (0),
Name CHAR(30, 2) DEFAULT 'x, y', PRIMARY KEY ("iNum", Speed));
CREATE INDEX Num_Index ON A (iNum);
CREATE TABLE [B](Id INTEGER NOT NULL UNIQUE PRIMARY KEY, Value);
"#;

fn tables() -> Tables {
    parse(TEXT).unwrap()
}

#[test]
fn a_schema_text_gives_columns_and_primary_keys() {
    let columns = |list: &[(&str, &str)]| {
        list.iter()
            .map(|(name, declaration)| ((*name).to_owned(), (*declaration).to_owned()))
            .collect()
    };
    let want = Tables::from([
        (
            "A".to_owned(),
            Table {
                columns: columns(&[
                    ("iNum", "INTEGER NOT NULL"),
                    ("Speed", "TINYINT NOT NULL DEFAULT ( 0 )"),
                    ("Name", "CHAR ( 30 , 2 ) DEFAULT x, y"),
                ]),
                primary_key: vec!["iNum".to_owned(), "Speed".to_owned()],
            },
        ),
        (
            "B".to_owned(),
            Table {
                columns: columns(&[("Id", "INTEGER NOT NULL UNIQUE PRIMARY KEY"), ("Value", "")]),
                primary_key: vec!["Id".to_owned()],
            },
        ),
    ]);
    assert_eq!(tables(), want);
}

#[test]
fn a_text_without_tables_or_with_an_open_list_is_an_error() {
    assert!(parse("SELECT 1;").unwrap_err().contains("no CREATE TABLE"));
    let open = parse("CREATE TABLE Broken (a INTEGER").unwrap_err();
    assert!(open.contains("Broken"), "{open}");
}

#[test]
fn every_change_of_a_schema_is_reported_once() {
    let newer = TEXT
        .replace("Speed TINYINT  NOT NULL", "Speed SMALLINT NOT NULL")
        .replace(", Value)", ")")
        .replace("CREATE INDEX", "CREATE TABLE C (x INT);\nCREATE INDEX")
        .replace(
            "Name CHAR(30, 2) DEFAULT 'x, y'",
            "Name CHAR(30, 2) DEFAULT 'x, y', Rank INT",
        );
    let newer = parse(&newer).unwrap();
    let change = |table: &str, change| SchemaDiff {
        table: table.to_owned(),
        change,
    };
    let want = [
        change(
            "A",
            SchemaChange::ColumnChanged {
                column: "Speed".to_owned(),
                from: "TINYINT NOT NULL DEFAULT ( 0 )".to_owned(),
                to: "SMALLINT NOT NULL DEFAULT ( 0 )".to_owned(),
            },
        ),
        change(
            "A",
            SchemaChange::ColumnAdded {
                column: "Rank".to_owned(),
                declaration: "INT".to_owned(),
            },
        ),
        change(
            "B",
            SchemaChange::ColumnRemoved {
                column: "Value".to_owned(),
            },
        ),
        change("C", SchemaChange::TableAdded(vec!["x".to_owned()])),
    ];
    assert_eq!(diff(&tables(), &newer), want);
    assert_eq!(diff(&newer, &newer), []);
    assert_eq!(
        diff(&newer, &tables()).last(),
        Some(&change("C", SchemaChange::TableRemoved))
    );
}
