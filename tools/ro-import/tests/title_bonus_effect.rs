//! Extractor `title_bonus_effect` (`docs/data/tables/specific_title_bonus_effect.md` 2c) on small
//! hand-written lines, read through the real mapping of group 14e: the rows, their order and places, the
//! dropped list and the refusals. No database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::Fixture;
use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::source::{IdMaps, SourceFacts, read_table};
use ro_import::value::Cell;

const FILE: &str = "dump_ram_SPESIFIC_TITLE_BONUS.jsonl";

fn mapping() -> Mapping {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/data/mapping/specific_title_bonus_effect.toml");
    let text = fs::read_to_string(path).unwrap();
    parse_mapping(
        "specific_title_bonus_effect",
        &text,
        &ExtractorRegistry::builtin(),
    )
    .unwrap_or_else(|e| panic!("{e:?}"))
}

/// A line of the file: the `bonus` list is given as JSON text and written as a JSON string.
fn line(id: i64, bonus: &str) -> String {
    let bonus = serde_json::to_string(bonus).unwrap();
    format!(
        r#"{{"Id":{id},"title":"T{id}","rank_idx":{id},"rank_type":1,"description":"d","bonus":{bonus},"status":1}}"#
    )
}

fn read(lines: &[String]) -> Result<(Vec<Vec<Cell>>, SourceFacts), ImportError> {
    let mut fixture = Fixture::new();
    let mut text = lines.join("\n");
    text.push('\n');
    fixture.file(FILE, text);
    let mut rows = Vec::new();
    let facts = read_table(
        &mapping(),
        &fixture.snapshot(),
        &ExtractorRegistry::builtin(),
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

fn texts(rows: &[Vec<Cell>]) -> Vec<String> {
    rows.iter()
        .map(|row| {
            row.iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join(" ")
        })
        .collect()
}

#[test]
fn one_row_per_bonus_in_file_and_list_order() {
    let lines = [
        line(
            2,
            r#"{"titleBonuses":[{"tag":7,"value":100,"isPercent":false},{"isPercent":true,"value":-2,"tag":10}]}"#,
        ),
        line(
            1,
            r#"{"titleBonuses":[{"tag":22,"value":20,"isPercent":true}]}"#,
        ),
        // an empty list gives no row and is no error
        line(3, r#"{"titleBonuses":[]}"#),
    ];
    let (rows, facts) = read(&lines).unwrap();
    assert_eq!(
        texts(&rows),
        ["2 7 100 false", "2 10 -2 true", "1 22 20 true"]
    );
    let dropped: Vec<(String, u64, &str)> = facts
        .dropped
        .iter()
        .map(|d| (d.path.clone(), d.count, d.reason))
        .collect();
    let reason = "imported by content.specific_title_bonus from the same file";
    assert_eq!(
        dropped,
        ["description", "rank_idx", "rank_type", "status", "title"].map(|p| (
            p.to_owned(),
            3,
            reason
        ))
    );
}

/// The message of a refused read, with its location.
fn refusal(lines: &[String]) -> String {
    match read(lines) {
        Ok((rows, _)) => panic!("accepted: {:?}", texts(&rows)),
        Err(ImportError::Row {
            line,
            location,
            msg,
            ..
        }) => format!("{line} {} {msg}", location.unwrap_or_default()),
        Err(other) => format!("{other}"),
    }
}

#[test]
fn a_bonus_the_extractor_cannot_read_is_refused_with_its_place() {
    let ok = line(1, r#"{"titleBonuses":[]}"#);
    let cases = [
        // not a string, not JSON, another key
        (
            r#"{"Id":2,"title":"T","rank_idx":1,"rank_type":1,"description":"d","bonus":5,"status":1}"#.to_owned(),
            "2 $.bonus `bonus` must be a string",
        ),
        (line(2, "{not json"), "2 $.bonus `bonus` is not valid JSON"),
        (
            line(2, r#"{"titleBonuses":[],"other":1}"#),
            "2 $.bonus expected exactly the keys",
        ),
        (line(2, r#"{"titleBonuses":5}"#), "2 $.bonus.titleBonuses expected a list"),
        // an element with a missing, an unknown or a repeated key
        (
            line(2, r#"{"titleBonuses":[{"tag":7,"value":1}]}"#),
            "2 $.bonus.titleBonuses[0] expected exactly the keys",
        ),
        (
            line(
                2,
                r#"{"titleBonuses":[{"tag":7,"value":1,"isPercent":false,"x":0}]}"#,
            ),
            "2 $.bonus.titleBonuses[0] expected exactly the keys",
        ),
        (
            line(
                2,
                r#"{"titleBonuses":[{"tag":7,"tag":8,"value":1,"isPercent":false}]}"#,
            ),
            "2 $.bonus.titleBonuses[0]",
        ),
        // a value of the wrong type
        (
            line(
                2,
                r#"{"titleBonuses":[{"tag":7,"value":1.5,"isPercent":false}]}"#,
            ),
            "2 $.bonus.titleBonuses[0].value expected a JSON integer",
        ),
        (
            line(
                2,
                r#"{"titleBonuses":[{"tag":"7","value":1,"isPercent":false}]}"#,
            ),
            "2 $.bonus.titleBonuses[0].tag expected a JSON integer",
        ),
        (
            line(
                2,
                r#"{"titleBonuses":[{"tag":7,"value":1,"isPercent":1}]}"#,
            ),
            "2 $.bonus.titleBonuses[0].isPercent expected a JSON boolean",
        ),
        (
            r#"{"Id":"2","title":"T","rank_idx":1,"rank_type":1,"description":"d","bonus":"{\"titleBonuses\":[]}","status":1}"#.to_owned(),
            "2 $.Id expected a JSON integer",
        ),
    ];
    for (bad, expected) in &cases {
        let message = refusal(&[ok.clone(), bad.clone()]);
        assert!(message.starts_with(expected), "{bad}\n{message}");
    }
    // a key of the line that is neither read nor dropped
    let unknown = r#"{"Id":2,"title":"T","rank_idx":1,"rank_type":1,"description":"d","bonus":"{\"titleBonuses\":[]}","status":1,"extra":0}"#;
    let message = refusal(&[unknown.to_owned()]);
    assert!(message.contains("extra"), "{message}");
}
