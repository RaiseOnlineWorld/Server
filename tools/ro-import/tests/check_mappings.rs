//! `ro-import check-mappings`: every mapping file with the real parser, without a database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use std::fs;
use std::path::Path;
use std::process::Command;

use ro_import::check::{
    LaterBuild, MappingCheck, PendingFile, PlannedExtractor, check_mappings, check_mappings_with,
};
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, MappingError, load_mappings};
use ro_import::snapshot::{Manifest, UEXPORT_ORIGIN};
use tempfile::TempDir;

const RANK_ROW: &str = r#"
target = "content.rank_row"
kind = "imported"
status = "verified"
basis = "RAM rows"
key = ["level"]

[[source]]
file = "live_ram_LEVEL_UP.jsonl"
table = "LEVEL_UP"

[[column]]
target = "level"
source = "Level"
ty = "integer"
"#;

/// Uses an extractor that is planned but not registered (a test entry, [`check`]), with its own
/// parameters: the real planned extractors are registered one by one by the Task 14 groups.
const GATE_ROW: &str = r#"
target = "content.gate_row"
kind = "imported"
status = "verified"
basis = "level actors"
key = ["gate_id"]

[[source]]
file = "data/levels/level-actors.jsonl"
no_table_reason = "placed actors"
extractor = "test_planned"
params = { part = "gate" }

[[column]]
target = "gate_id"
source = "Id"
ty = "integer"
"#;

const SCHEMA_ONLY: &str = r#"
target = "game.character_note"
kind = "dynamic"
status = "guessed"
basis = "new"
origin = "none"

[[column]]
target = "character_id"
ty = "bigint"
"#;

const SHA: &str = "0000000000000000000000000000000000000000000000000000000000000000";

fn mapping_dir(files: &[(&str, &str)]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (name, text) in files {
        fs::write(dir.path().join(name), text).unwrap();
    }
    // never read: the format document and files of other types
    fs::write(dir.path().join("_format.md"), "# format").unwrap();
    fs::write(dir.path().join("_draft.toml"), "not toml [").unwrap();
    dir
}

fn manifest(paths: &[&str]) -> Manifest {
    let files: String = paths
        .iter()
        .map(|p| {
            let rows = if p.ends_with(".jsonl") {
                "rows = 1\n"
            } else {
                ""
            };
            format!(
                "[[file]]\npath = \"{p}\"\norigin = \"prototype\"\nsha256 = \"{SHA}\"\n{rows}\n"
            )
        })
        .collect();
    Manifest::parse(&format!(
        "client_build = \"b\"\ncreated_at = \"t\"\ngenerated_by = \"g\"\n\
         [source_root]\nprototype = \"p\"\n\n{files}"
    ))
    .unwrap()
}

/// The planned extractor of [`GATE_ROW`] and its group.
const PLANNED: (&str, &str) = ("test_planned", "14x");

/// `check-mappings` with the builtin extractors and the test's planned extractor.
fn check(dir: &TempDir, manifest: Option<&Manifest>) -> MappingCheck {
    let registry = ExtractorRegistry::builtin()
        .with_planned()
        .with_planned_extractor(PLANNED.0, PLANNED.1);
    check_mappings_with(dir.path(), manifest, &registry).unwrap()
}

/// The server's boot asks for an import of each of these tables (`ro_db::stale_imports`).
#[test]
fn the_server_knows_every_imported_table() {
    let mappings = load_mappings(
        &Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping"),
        &ExtractorRegistry::builtin(),
    )
    .unwrap();
    let mut imported: Vec<String> = mappings
        .iter()
        .filter(|m| m.kind == Kind::Imported)
        .map(|m| m.target.to_string())
        .collect();
    imported.sort();
    assert!(imported.len() > 100, "vacuum guard");
    assert_eq!(ro_db::IMPORTED_TABLES, imported);
}

#[test]
fn valid_mappings_pass_and_are_counted() {
    let dir = mapping_dir(&[
        ("rank_row.toml", RANK_ROW),
        ("character_note.toml", SCHEMA_ONLY),
    ]);
    let result = check(&dir, None);
    assert_eq!(result.mappings, 2);
    assert!(result.passed(), "{result:?}");
    assert!(result.problems.is_empty() && result.planned.is_empty());
}

#[test]
fn every_rule_error_of_every_file_is_reported() {
    let dir = mapping_dir(&[
        ("rank_row.toml", &RANK_ROW.replace("RAM rows", " ")),
        (
            "character_note.toml",
            &SCHEMA_ONLY.replace("bigint", "money"),
        ),
        ("other.toml", RANK_ROW),
    ]);
    let result = check(&dir, None);
    assert!(!result.passed());
    assert_eq!(result.mappings, 0);
    let files: Vec<&str> = result.problems.iter().map(|p| p.file.as_str()).collect();
    assert_eq!(
        files,
        ["character_note.toml", "other.toml", "rank_row.toml"]
    );
    assert!(matches!(
        result.problems[2].error,
        MappingError::Empty { .. }
    ));
    assert!(matches!(
        result.problems[1].error,
        MappingError::TargetNotFileName { .. }
    ));
}

#[test]
fn a_planned_extractor_is_reported_with_its_group_and_an_unknown_one_fails() {
    let dir = mapping_dir(&[("gate_row.toml", GATE_ROW)]);
    let result = check(&dir, None);
    assert!(result.passed(), "{result:?}");
    assert_eq!(result.mappings, 1);
    assert_eq!(
        result.planned,
        [PlannedExtractor {
            file: "gate_row.toml".to_owned(),
            block: 1,
            extractor: PLANNED.0.to_owned(),
            group: PLANNED.1,
        }]
    );
    assert_eq!(
        result.planned[0].to_string(),
        "gate_row.toml: source block 1: extractor `test_planned` is planned (group 14x)"
    );

    let dir = mapping_dir(&[(
        "gate_row.toml",
        &GATE_ROW.replace("test_planned", "test_plannedd"),
    )]);
    let result = check(&dir, None);
    assert!(!result.passed());
    assert!(matches!(
        &result.problems[0].error,
        MappingError::UnknownExtractor { name, .. } if name == "test_plannedd"
    ));

    // a planned extractor still needs scalar parameters
    let dir = mapping_dir(&[(
        "gate_row.toml",
        &GATE_ROW.replace("part = \"gate\"", "part = [1]"),
    )]);
    assert!(!check(&dir, None).passed());
}

#[test]
fn source_files_are_checked_against_the_manifest() {
    let dir = mapping_dir(&[("rank_row.toml", RANK_ROW), ("gate_row.toml", GATE_ROW)]);
    // the level actors are a planned output of the uexport origin: pending, not a failure
    let result = check(&dir, Some(&manifest(&["live_ram_LEVEL_UP.jsonl"])));
    assert!(result.passed(), "{result:?}");
    assert_eq!(
        result.pending,
        [PendingFile {
            file: "gate_row.toml".to_owned(),
            block: 1,
            pattern: "data/levels/level-actors.jsonl".to_owned(),
            origin: UEXPORT_ORIGIN,
        }]
    );

    let result = check(&dir, Some(&manifest(&["live_ram_LEVEL.jsonl"])));
    assert!(!result.passed());
    assert_eq!(result.missing.len(), 1);
    let missing = &result.missing[0];
    assert_eq!(
        (
            missing.file.as_str(),
            missing.block,
            missing.pattern.as_str()
        ),
        ("rank_row.toml", 1, "live_ram_LEVEL_UP.jsonl")
    );

    // one file matched by two patterns of one block would be read twice
    let twice = RANK_ROW.replace(
        "file = \"live_ram_LEVEL_UP.jsonl\"",
        "file = [\"live_ram_LEVEL_UP.jsonl\", \"live_ram_LEVEL_*.jsonl\"]",
    );
    let dir = mapping_dir(&[("rank_row.toml", &twice)]);
    let result = check(&dir, Some(&manifest(&["live_ram_LEVEL_UP.jsonl"])));
    assert!(!result.passed());
    assert_eq!(result.missing[0].pattern, "live_ram_LEVEL_*.jsonl");
}

/// `first_build` (K265): a table whose sources come with a later client build is not looked for in an
/// earlier manifest; from that build on it is checked like any other.
#[test]
fn a_mapping_of_a_later_build_is_not_looked_for_in_an_earlier_manifest() {
    let later = RANK_ROW.replace(
        "key = [\"level\"]",
        "key = [\"level\"]\nfirst_build = \"c\"",
    );
    let dir = mapping_dir(&[("rank_row.toml", &later)]);
    // the manifest of build "b" has no file of the table
    let result = check(&dir, Some(&manifest(&["other.jsonl"])));
    assert!(result.passed(), "{result:?}");
    assert_eq!(
        result.later_builds,
        [LaterBuild {
            file: "rank_row.toml".to_owned(),
            first_build: "c".to_owned(),
        }]
    );
    // from build "b" on: checked, and missing
    let from_b = RANK_ROW.replace(
        "key = [\"level\"]",
        "key = [\"level\"]\nfirst_build = \"b\"",
    );
    let dir = mapping_dir(&[("rank_row.toml", &from_b)]);
    let result = check(&dir, Some(&manifest(&["other.jsonl"])));
    assert_eq!((result.missing.len(), result.later_builds.len()), (1, 0));

    // not a build name, and not for a table without sources
    let bad = RANK_ROW.replace(
        "key = [\"level\"]",
        "key = [\"level\"]\nfirst_build = \"2026 12 17\"",
    );
    let not_imported = SCHEMA_ONLY.replace(
        "origin = \"none\"",
        "origin = \"none\"\nfirst_build = \"c\"",
    );
    let dir = mapping_dir(&[
        ("rank_row.toml", &bad),
        ("character_note.toml", &not_imported),
    ]);
    let result = check(&dir, None);
    let errors: Vec<&MappingError> = result.problems.iter().map(|p| &p.error).collect();
    assert!(
        errors.contains(&&MappingError::FirstBuild {
            value: "2026 12 17".to_owned()
        }),
        "{errors:?}"
    );
    assert!(
        errors.iter().any(|e| matches!(e, MappingError::NotAllowedForKind { element, .. } if element == "first_build")),
        "{errors:?}"
    );
}

/// `RANK_ROW` with a reference block.
fn rank_row_referring(reference: &str) -> String {
    format!("{RANK_ROW}\n[[reference]]\nkind = \"checked\"\n{reference}\n")
}

#[test]
fn reference_targets_are_mappings_of_the_directory_with_fitting_columns() {
    // a reference to a mapping of the directory, in another schema, and to itself
    let dir = mapping_dir(&[
        (
            "rank_row.toml",
            &rank_row_referring(
                "from = \"level\"\nto = [\"game.character_note(character_id)\", \"content.rank_row(level)\"]",
            ),
        ),
        ("character_note.toml", SCHEMA_ONLY),
    ]);
    let result = check(&dir, None);
    assert!(result.passed(), "{result:?}");
    assert_eq!(result.references, 1);

    let cases: [(&str, MappingError); 4] = [
        (
            "from = \"level\"\nto = \"content.level_table(level)\"",
            MappingError::ReferenceTargetUnknown {
                reference: 1,
                target: "content.level_table".to_owned(),
            },
        ),
        (
            "from = \"level\"\nto = \"game.character_note(character)\"",
            MappingError::ReferenceTargetColumn {
                reference: 1,
                target: "game.character_note".to_owned(),
                reason: "it has no column `character`".to_owned(),
            },
        ),
        (
            "from = \"level\"\nto = \"content.gate_row(gate_id)\"",
            MappingError::ReferenceTargetColumn {
                reference: 1,
                target: "content.gate_row".to_owned(),
                reason: "column `gate_id` is text, column `level` is integer".to_owned(),
            },
        ),
        (
            "from = \"level\"\nto = \"content.spot_row(source_row)\"",
            MappingError::ReferenceTargetColumn {
                reference: 1,
                target: "content.spot_row".to_owned(),
                reason: "column `source_row` is `$line`, whose numbers are not stable".to_owned(),
            },
        ),
    ];
    let spot_row = GATE_ROW
        .replace("gate_row", "spot_row")
        .replace("key = [\"gate_id\"]", "key = [\"source_row\"]")
        .replace(
            "target = \"gate_id\"\nsource = \"Id\"",
            "target = \"source_row\"\nsource = \"$line\"",
        );
    for (reference, expected) in cases {
        let dir = mapping_dir(&[
            ("rank_row.toml", &rank_row_referring(reference)),
            ("character_note.toml", SCHEMA_ONLY),
            (
                "gate_row.toml",
                &GATE_ROW.replace("ty = \"integer\"", "ty = \"text\""),
            ),
            ("spot_row.toml", &spot_row),
        ]);
        let result = check(&dir, None);
        assert!(!result.passed(), "{reference}");
        assert_eq!(result.mappings, 4, "{result:?}");
        let errors: Vec<&MappingError> = result
            .problems
            .iter()
            .filter(|p| p.file == "rank_row.toml")
            .map(|p| &p.error)
            .collect();
        assert_eq!(errors, [&expected], "{reference}");
    }

    // integer types of different widths may refer to each other
    let dir = mapping_dir(&[
        (
            "rank_row.toml",
            &rank_row_referring("from = \"level\"\nto = \"game.character_note(character_id)\""),
        ),
        ("character_note.toml", SCHEMA_ONLY),
    ]);
    assert!(check(&dir, None).passed());
}

#[test]
fn a_reference_target_is_no_rule_of_the_import_itself() {
    // the import and the report load only the mappings they are given (a group test copies its own);
    // a target without a mapping there is checked by check-mappings and, in the report, by the catalog
    let dir = mapping_dir(&[(
        "rank_row.toml",
        &rank_row_referring("from = \"level\"\nto = \"content.level_table(level)\""),
    )]);
    let registry = ro_import::extract::ExtractorRegistry::builtin();
    let mappings = ro_import::mapping::load_mappings(dir.path(), &registry).unwrap();
    assert_eq!(mappings[0].references.len(), 1);
}

#[test]
fn the_repository_mappings_can_be_checked() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/data/mapping");
    let result = check_mappings(&dir, None).unwrap();
    // vacuum guard: the directory holds the mappings of all Task 14 groups
    assert!(result.mappings + result.problems.len() > 150, "{result:?}");
}

// --- the command ------------------------------------------------------------------------------------

fn run(dir: &Path, extra: &[&str]) -> (i32, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_ro-import"))
        .arg("check-mappings")
        .arg("--mapping-dir")
        .arg(dir)
        .args(extra)
        .output()
        .unwrap();
    let text = String::from_utf8_lossy(&output.stdout).into_owned()
        + &String::from_utf8_lossy(&output.stderr);
    (output.status.code().unwrap(), text)
}

#[test]
fn the_command_exits_with_1_on_any_rule_error() {
    // the planned extractors of the binary change as the groups register theirs, so the command is
    // run on a mapping without one (the listing of planned uses is tested with `check`)
    let dir = mapping_dir(&[("rank_row.toml", RANK_ROW)]);
    let (code, text) = run(dir.path(), &[]);
    assert_eq!(code, 0, "{text}");
    assert!(text.contains("0 planned extractor use(s)"), "{text}");
    // without a manifest no file was checked, so no count of missing or pending files is shown
    assert!(text.contains("file check not run (no --build)"), "{text}");
    assert!(
        !text.contains("missing file") && !text.contains("pending file"),
        "{text}"
    );

    let dir = mapping_dir(&[("rank_row.toml", &RANK_ROW.replace("integer", "int"))]);
    let (code, text) = run(dir.path(), &[]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("rank_row.toml"), "{text}");
}

#[test]
fn the_command_checks_the_committed_manifest_of_a_build() {
    let builds = tempfile::tempdir().unwrap();
    let build = builds.path().join("b");
    fs::create_dir(&build).unwrap();
    let text = format!(
        "client_build = \"b\"\ncreated_at = \"t\"\ngenerated_by = \"g\"\n[source_root]\np = \"p\"\n\n\
         [[file]]\npath = \"live_ram_OTHER.jsonl\"\norigin = \"p\"\nsha256 = \"{SHA}\"\nrows = 1\n"
    );
    fs::write(build.join("manifest.toml"), text).unwrap();
    let dir = mapping_dir(&[("rank_row.toml", RANK_ROW)]);
    let builds_dir = builds.path().to_str().unwrap();
    let (code, text) = run(dir.path(), &["--build", "b", "--builds-dir", builds_dir]);
    assert_eq!(code, 1, "{text}");
    assert!(text.contains("live_ram_LEVEL_UP.jsonl"), "{text}");

    // the manifest of another build is refused
    let (code, text) = run(dir.path(), &["--build", "c", "--builds-dir", builds_dir]);
    assert_eq!(code, 2, "{text}");
}
