//! The matrix on synthetic catalogs: the keys `phase` and `impl`, the records, the coverage markers,
//! the evidence of the registered binaries, the gate and the generated document.

use super::*;

#[test]
fn a_catalog_with_matrix_settings_needs_phase_and_impl_on_every_message() {
    let bare = opcode("", "");
    let with = |file: &str| {
        let dir = write(&[
            ("tcp.toml", file),
            ("implementation-matrix.toml", &settings(0)),
        ]);
        matrix_errors(&load_dir(dir.path()))
    };
    assert_eq!(
        with(&bare),
        [
            "tcp_message `0x10/- s2c`: no `phase`: every message record has an owning phase (K112)",
            "tcp_message `0x10/- s2c`: no `impl` (`none`, `stub` or `implemented`, K112)",
        ]
    );
    assert_eq!(
        with(&opcode("phase = 2\nimpl = \"stub\"", "")),
        [] as [&str; 0]
    );
    // The opcode's phase is the phase of its messages that have none.
    let inherited =
        opcode("impl = \"none\"", "").replace("group = \"g\"\n", "group = \"g\"\nphase = 3\n");
    assert_eq!(with(&inherited), [] as [&str; 0]);
    // Without settings the catalog has no matrix: the same records are valid.
    let dir = write(&[("tcp.toml", &bare)]);
    assert_eq!(matrix_errors(&load_dir(dir.path())), [] as [&str; 0]);
}

#[test]
fn every_carrier_is_a_matrix_record() {
    let files = [
        ("tcp.toml", opcode("", "")),
        (
            "rpc.toml",
            format!("[[rpc]]\nclass = \"C\"\nname = \"R\"\ndirection = \"c2s\"\n{META}"),
        ),
        (
            "nmt.toml",
            format!("[[nmt]]\nid = 0\nname = \"Hello\"\ndirection = \"c2s\"\n{META}"),
        ),
        ("implementation-matrix.toml", settings(0)),
    ];
    let files: Vec<(&str, &str)> = files.iter().map(|(p, t)| (*p, t.as_str())).collect();
    let dir = write(&files);
    let c = load_dir(dir.path());
    let ids: Vec<String> = ro_codegen::matrix::records(&c)
        .into_iter()
        .map(|r| r.id)
        .collect();
    assert_eq!(ids, ["tcp:0x10:msg", "rpc:C.R", "nmt:Hello"]);
    // Two keys missing per record.
    assert_eq!(matrix_errors(&c).len(), 6);
}

#[test]
fn a_phase_outside_one_to_eleven_is_an_error() {
    // Phase 9 owned the records K363 carried there (K366 (5)); phase 11 takes the open rows of phase 9 at its
    // close (K408), and phase 10 (the Linux port) is in the range although no record names it.
    for (phase, bad) in [
        (0, true),
        (1, false),
        (8, false),
        (9, false),
        (10, false),
        (11, false),
        (12, true),
    ] {
        let file = opcode(&format!("phase = {phase}\nimpl = \"none\""), "");
        let dir = write(&[("tcp.toml", &file)]);
        let found = matrix_errors(&load_dir(dir.path()));
        if bad {
            assert_eq!(
                found,
                [format!(
                    "tcp_message `0x10/- s2c`: `phase` {phase} is outside 1..=11"
                )]
            );
        } else {
            assert_eq!(found, [] as [&str; 0], "phase {phase}");
        }
    }
    let dir = write(&[
        ("tcp.toml", &opcode("phase = 1\nimpl = \"none\"", "")),
        ("implementation-matrix.toml", &settings(12)),
    ]);
    assert_eq!(
        matrix_errors(&load_dir(dir.path())),
        ["implementation_matrix `closed_phase`: `closed_phase` 12 is outside 0..=11"]
    );
    // The last phase closes without a finding.
    let dir = write(&[
        ("tcp.toml", &opcode("phase = 1\nimpl = \"none\"", "")),
        ("implementation-matrix.toml", &settings(11)),
    ]);
    assert_eq!(matrix_errors(&load_dir(dir.path())), [] as [&str; 0]);
}

#[test]
fn an_unknown_impl_value_or_setting_does_not_load() {
    let dir = write(&[("tcp.toml", &opcode("phase = 1\nimpl = \"done\"", ""))]);
    let err = load(dir.path(), &b("x")).err().map(|e| e.to_string());
    assert!(
        err.as_deref().is_some_and(|e| e.contains("done")),
        "{err:?}"
    );
    let dir = write(&[
        ("tcp.toml", &opcode("phase = 1\nimpl = \"stub\"", "")),
        ("implementation-matrix.toml", "closed_phase = 1\nopen = 2\n"),
    ]);
    let err = load(dir.path(), &b("x")).err().map(|e| e.to_string());
    assert!(
        err.as_deref()
            .is_some_and(|e| e.contains("implementation-matrix.toml")),
        "{err:?}"
    );
}

#[test]
fn markers_are_line_comments_that_start_with_covers() {
    assert_eq!(
        marker_ids("// covers: tcp:0x01:a rpc:C.R"),
        ["tcp:0x01:a", "rpc:C.R"]
    );
    assert_eq!(
        marker_ids("    /// covers: nmt:Hello, nmt:Join"),
        ["nmt:Hello", "nmt:Join"]
    );
    assert_eq!(marker_ids("//! covers: http:login"), ["http:login"]);
    assert_eq!(
        marker_ids("let x = 1; // covers: tcp:0x01:a"),
        [] as [&str; 0]
    );
    assert_eq!(marker_ids("/// no index covers: this"), [] as [&str; 0]);
    assert_eq!(marker_ids("// covers:"), [] as [&str; 0]);
}

#[test]
fn a_marker_counts_only_directly_above_a_test_that_runs() {
    let source = r##"//! covers: tcp:0x10:module
use std::io;

// covers: tcp:0x10:helper
fn helper() {}

// covers: tcp:0x10:ignored
#[test]
#[ignore = "full data"]
fn ignored() {}

const TEXT: &str = r#"
// covers: tcp:0x10:raw_string
#[test]
"#;
const PLAIN: &str = "
// covers: tcp:0x10:string
";
/*
// covers: tcp:0x10:block_comment
#[test]
fn in_comment() {}
*/
const QUOTE: char = '"';

// covers: tcp:0x10:plain
#[test]
fn plain() {}

// covers: tcp:0x10:sqlx
/// A doc comment.
#[sqlx::test(migrations = "x")]
#[allow(clippy::panic, reason = "test")]
async fn database() {}

// covers: tcp:0x10:tokio
#[tokio::test(flavor = "multi_thread")]
async fn runtime() {}

// covers: tcp:0x10:attribute_only
#[cfg(test)]
mod tests {}

// covers: tcp:0x10:multi_line
#[sqlx::test(
    migrations = "x",
    fixtures("a", "b[0]")
)]
async fn multi_line() {}

// covers: tcp:0x10:conditionally_ignored
#[test]
#[cfg_attr(not(feature = "full"), ignore = "full data")]
fn conditionally_ignored() {}
"##;
    let mut evidence = TestEvidence::default();
    evidence.add_markers("c1::t", "t.rs", source);
    let ids: Vec<&str> = evidence.markers.iter().map(|m| m.id.as_str()).collect();
    // An attribute over several lines and a conditional `ignore` (G-Q-56).
    assert_eq!(
        ids,
        [
            "tcp:0x10:plain",
            "tcp:0x10:sqlx",
            "tcp:0x10:tokio",
            "tcp:0x10:multi_line"
        ]
    );
    assert_eq!(
        evidence.misplaced,
        [
            "t.rs:1: an inner doc comment marks no test",
            "t.rs:4: not above a test function",
            "t.rs:7: above an ignored test",
            "t.rs:40: not above a test function",
            "t.rs:51: above an ignored test",
        ]
    );
}

#[test]
fn two_records_with_one_matrix_id_are_an_error() {
    let message = |direction: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = 1\ndirection = \"{direction}\"\nname = \"same\"\nphase = 1\nimpl = \"none\"\n{META}fields = []\n"
        )
    };
    let file = format!(
        "[[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}\n{}{}",
        message("s2c"),
        message("c2s")
    );
    let dir = write(&[
        ("tcp.toml", &file),
        ("implementation-matrix.toml", &settings(0)),
    ]);
    let c = load_dir(dir.path());
    assert_eq!(
        matrix_errors(&c),
        ["tcp_message `0x10/0x01 c2s`: another record has the matrix id `tcp:0x10:same`"]
    );
    let matrix = Matrix::new(&c, &TestEvidence::default());
    assert_eq!(matrix.duplicate_ids, ["tcp:0x10:same"]);
}

/// A repository with a registry: `c1::t` and the unit tests of `c1` are registered, `c1::u` and
/// the shared helpers are not; `c2::bin/x` and patterns are skipped.
fn repository() -> tempfile::TempDir {
    write(&[
        (
            ".config/nextest.toml",
            "[profile.default]\n[profile.quick]\ndefault-filter = \"\"\"\nbinary_id(c1::t) | binary_id(c1)\n| binary_id(c2::bin/x) | binary_id(/^c1::g[a-z]$/)\n\"\"\"\n[profile.golden]\ndefault-filter = \"binary_id(c1::m)\"\n",
        ),
        ("crates/c1/Cargo.toml", "[package]\nname = \"c1\"\n"),
        (
            "crates/c1/tests/t.rs",
            "// covers: tcp:0x10:msg\n#[test]\nfn t() {}\n",
        ),
        (
            "crates/c1/tests/m/main.rs",
            "// covers: tcp:0x10:other\n#[tokio::test]\nasync fn m() {}\n",
        ),
        (
            "crates/c1/tests/u.rs",
            "// covers: tcp:0x10:unregistered\n#[test]\nfn u() {}\n",
        ),
        (
            "crates/c1/tests/common/mod.rs",
            "// covers: tcp:0x10:shared\n#[test]\nfn s() {}\n",
        ),
        (
            "crates/c1/src/lib.rs",
            "// covers: tcp:0x10:production\npub fn p() {}\n#[cfg(test)]\nmod tests {\n    // covers: tcp:0x10:unit\n    #[test]\n    fn u() {}\n}\n",
        ),
    ])
}

#[test]
fn evidence_comes_from_the_registered_binaries_only() {
    let repo = repository();
    let evidence = TestEvidence::scan(repo.path()).unwrap();
    let found: Vec<(&str, &str, &str)> = evidence
        .markers
        .iter()
        .map(|m| (m.id.as_str(), m.binary.as_str(), m.at.as_str()))
        .collect();
    assert_eq!(
        found,
        [
            ("tcp:0x10:msg", "c1::t", "crates/c1/tests/t.rs:1"),
            ("tcp:0x10:other", "c1::m", "crates/c1/tests/m/main.rs:1"),
            ("tcp:0x10:unit", "c1", "crates/c1/src/lib.rs:5"),
        ]
    );
    // Production code of a scanned library is no test.
    assert_eq!(
        evidence.misplaced,
        ["crates/c1/src/lib.rs:1: not above a test function"]
    );
    // A root without a registry has no evidence.
    let empty = tempfile::tempdir().unwrap();
    assert_eq!(
        TestEvidence::scan(empty.path()).unwrap(),
        TestEvidence::default()
    );
}

/// Messages of opcode 0x10: `msg` (phase 1, implemented), `other` (phase 1, stub) and `later`
/// (phase 2, none), with the settings `closed_phase = closed`.
fn gate_catalog(closed: u8) -> tempfile::TempDir {
    let message = |sub: u8, name: &str, keys: &str| {
        format!(
            "[[opcode.sub_opcodes]]\nsub_id = {sub}\ndirection = \"s2c\"\nname = \"{name}\"\n{keys}\n{META}fields = []\n"
        )
    };
    let file = format!(
        "[[opcode]]\nid = 0x10\nname = \"op\"\ngroup = \"g\"\n{META}\n{}{}{}",
        message(1, "msg", "phase = 1\nimpl = \"implemented\""),
        message(2, "other", "phase = 1\nimpl = \"stub\""),
        message(3, "later", "phase = 2\nimpl = \"none\""),
    );
    write(&[
        ("tcp.toml", &file),
        ("implementation-matrix.toml", &settings(closed)),
    ])
}

#[test]
fn the_gate_lists_the_rows_of_closed_phases_that_are_not_implemented_and_tested() {
    let repo = repository();
    let evidence = TestEvidence::scan(repo.path()).unwrap();
    let closed = load_dir(gate_catalog(1).path());
    let matrix = Matrix::new(&closed, &evidence);
    assert_eq!(matrix.unassigned(), [] as [&str; 0]);
    assert_eq!(
        matrix.open_in_closed_phases(),
        ["tcp:0x10:other (phase 1): impl stub"]
    );
    assert_eq!(
        matrix.unknown_markers,
        ["tcp:0x10:unit (crates/c1/src/lib.rs:5)"]
    );
    assert_eq!(
        matrix.misplaced_markers,
        ["crates/c1/src/lib.rs:1: not above a test function"]
    );
    assert_eq!(
        matrix.report_lines(),
        [
            "phase 1 (closed): 1 of 2 rows not implemented+tested",
            "phase 2: 1 of 1 rows not implemented+tested",
        ]
    );
    // Without evidence the implemented row is open too.
    let untested = Matrix::new(&closed, &TestEvidence::default());
    assert_eq!(
        untested.open_in_closed_phases(),
        [
            "tcp:0x10:msg (phase 1): not tested",
            "tcp:0x10:other (phase 1): impl stub, not tested",
        ]
    );
    // A codec test alone leaves it open as well (Phase 4 Task 20, M-7).
    let mut codec_only = evidence.clone();
    for marker in &mut codec_only.markers {
        marker.binary = "ro-protocol::codec".to_owned();
    }
    assert_eq!(
        Matrix::new(&closed, &codec_only).open_in_closed_phases(),
        [
            "tcp:0x10:msg (phase 1): only its codec tested",
            "tcp:0x10:other (phase 1): impl stub, only its codec tested",
        ]
    );
    // An open phase reports its rows but has no offenders.
    let open = Matrix::new(&load_dir(gate_catalog(0).path()), &evidence);
    assert_eq!(open.open_in_closed_phases(), [] as [&str; 0]);
    assert_eq!(open.report_lines().len(), 2);
}

#[test]
fn the_document_has_totals_and_a_table_per_carrier() {
    let repo = repository();
    let evidence = TestEvidence::scan(repo.path()).unwrap();
    let c = load_dir(gate_catalog(1).path());
    let generated = generate_with(&c, &evidence).unwrap();
    let doc = &generated.docs[MATRIX_DOC];
    for line in [
        "Closed phases: 1.",
        "| 1 (closed) | 2 | 0 | 1 | 1 | 2 | 1 |",
        "| 2 | 1 | 1 | 0 | 0 | 0 | 0 |",
        "| all | 3 | 1 | 1 | 1 | 2 | 1 |",
        "## TCP messages (3)",
        "| `tcp:0x10:msg` | s2c | 1 | implemented | verified | c1::t |",
        "| `tcp:0x10:other` | s2c | 1 | stub | verified | c1::m |",
        "| `tcp:0x10:later` | s2c | 2 | none | verified | no |",
        "## UDP RPCs (0)",
    ] {
        assert!(doc.contains(line), "missing `{line}` in\n{doc}");
    }
    assert!(generated.docs["index.md"].contains(MATRIX_DOC));
    // A catalog without settings gets no matrix document.
    let dir = write(&[("tcp.toml", &opcode("", ""))]);
    let plain = generate_with(&load_dir(dir.path()), &evidence).unwrap();
    assert!(!plain.docs.contains_key(MATRIX_DOC));
    assert!(!plain.docs["index.md"].contains(MATRIX_DOC));
}

/// Settings with `closed_phase = closed` and one unnamed message of phase 2.
fn with_unnamed(closed: u8, id: &str, direction: &str, phase: u8, question: &str) -> String {
    format!(
        "{}\n[[unnamed]]\nid = \"{id}\"\ndirection = \"{direction}\"\nphase = {phase}\nevidence = \"3 times, 1 bit\"\nquestion = \"{question}\"\n",
        settings(closed)
    )
}

#[test]
fn an_unnamed_message_is_a_row_of_its_own_and_no_total_counts_it() {
    let load_with = |closed: u8| {
        let tcp = opcode("phase = 1\nimpl = \"implemented\"", "");
        let text = with_unnamed(closed, "rpc:C:c2s:x:7", "c2s", 2, "name?");
        load_dir(write(&[("tcp.toml", &tcp), ("implementation-matrix.toml", &text)]).path())
    };
    let c = load_with(1);
    assert_eq!(matrix_errors(&c), [] as [&str; 0]);
    let generated = generate_with(&c, &TestEvidence::default()).unwrap();
    let doc = &generated.docs[MATRIX_DOC];
    for line in [
        "| all | 1 | 0 | 0 | 1 | 0 | 0 |",
        "## Seen in a recording, no name yet (1)",
        "| `rpc:C:c2s:x:7` | c2s | 2 | 3 times, 1 bit | name? |",
    ] {
        assert!(doc.contains(line), "missing `{line}` in\n{doc}");
    }
    // Its phase cannot close while it has no name.
    let row = "rpc:C:c2s:x:7 (phase 2): no name".to_owned();
    let offenders =
        |closed| Matrix::new(&load_with(closed), &TestEvidence::default()).open_in_closed_phases();
    assert!(!offenders(1).contains(&row));
    assert!(offenders(2).contains(&row));
}

#[test]
fn an_unnamed_message_needs_a_phase_a_direction_and_a_question() {
    let text = format!(
        "{}{}",
        with_unnamed(0, "a", "both", 12, " "),
        with_unnamed(0, "a", "s2c", 1, "name?").replace(&settings(0), "")
    );
    let dir = write(&[("implementation-matrix.toml", &text)]);
    assert_eq!(
        matrix_errors(&load_dir(dir.path())).len(),
        4,
        "phase, direction, question, listed twice"
    );
}

/// The gate catalog with client version 17.0.0 and the marks `(id, version, how)`.
fn marked_catalog(marks: &[(&str, &str, &str)]) -> Catalog {
    let dir = gate_catalog(0);
    let current = "\n[current]\nversion = \"17.0.0\"\nbuild = \"2026-12-17\"\nprevious_build = \"2026-12-04\"\n";
    std::fs::write(
        dir.path().join("implementation-matrix.toml"),
        settings(0) + current,
    )
    .unwrap();
    let text: String = marks
        .iter()
        .map(|(id, version, how)| {
            format!(
                "[[verified]]\nid = \"{id}\"\nversion = \"{version}\"\nhow = \"{how}\"\nevidence = \"e\"\n"
            )
        })
        .collect();
    std::fs::write(dir.path().join("verified-on.toml"), text).unwrap();
    load_dir(dir.path())
}

#[test]
fn the_status_carries_the_client_version_it_was_checked_on() {
    let c = marked_catalog(&[
        ("tcp:0x10:msg", "17.0.0", "recording"),
        ("tcp:0x10:msg", "17.0.0", "unchanged"),
        ("tcp:0x10:msg", "16.0.0", "test"),
        ("tcp:0x10:other", "16.0.0", "recording"),
        ("tcp:0x10:later", "17.0.0", "removed"),
    ]);
    assert_eq!(matrix_errors(&c), [] as [&str; 0]);
    let generated = generate_with(&c, &TestEvidence::default()).unwrap();
    let doc = &generated.docs[MATRIX_DOC];
    for line in [
        "Client version: 17.0.0 (build 2026-12-17).",
        "| `tcp:0x10:msg` | s2c | 1 | implemented | verified (17.0.0) | recording, unchanged since 2026-12-04 | no |",
        "| `tcp:0x10:other` | s2c | 1 | stub | to check again (17.0.0) | recording on 16.0.0 | no |",
        "| `tcp:0x10:later` | s2c | 2 | none | not in 17.0.0 | removed | no |",
        "| 1 | 2 | 0 | 1 | 1 | 0 | 0 | 1 | 0 | 1 | 0 |",
        // `tcp:0x10:later` is `removed` on the served 17.0.0, so it counts as implemented + tested
        // with no code (ruling on K368, `MatrixRow::is_done`).
        "| 2 | 1 | 1 | 0 | 0 | 0 | 1 | 0 | 0 | 0 | 1 |",
        "| all | 3 | 1 | 1 | 1 | 0 | 1 | 1 | 0 | 1 | 1 |",
    ] {
        assert!(doc.contains(line), "missing `{line}` in\n{doc}");
    }
    let matrix = Matrix::new(&c, &TestEvidence::default());
    let open: Vec<&str> = matrix
        .need_a_trial()
        .iter()
        .map(|row| row.record.id.as_str())
        .collect();
    assert_eq!(open, ["tcp:0x10:other"]);
}

/// A patch changes the version in one place: no old mark counts any more.
#[test]
fn a_new_client_version_opens_every_row_again() {
    let mut c = marked_catalog(&[("tcp:0x10:msg", "17.0.0", "recording")]);
    let open = |c: &Catalog| {
        Matrix::new(c, &TestEvidence::default())
            .need_a_trial()
            .len()
    };
    assert_eq!(open(&c), 2);
    let current = c.matrix.as_mut().unwrap().current.as_mut().unwrap();
    current.version = "17.1.0".to_owned();
    assert_eq!(open(&c), 3);
}

/// K256: only a trial, or nothing changed since it was verified, verifies a record.
#[test]
fn the_client_files_alone_check_the_layout_only() {
    use ro_codegen::model::Status::{Guessed, Observed, Verified};

    let text = |status, how: &str| {
        let c = marked_catalog(&[("tcp:0x10:msg", "17.0.0", how)]);
        let matrix = Matrix::new(&c, &TestEvidence::default());
        let mut row = matrix.rows[0].clone();
        row.record.status = status;
        row.status_text(matrix.current.as_ref())
    };
    for how in ["recording", "test", "unchanged"] {
        assert_eq!(text(Verified, how), "verified (17.0.0)", "{how}");
        // What the catalog only guesses is not proven by a message that reads.
        assert_eq!(text(Guessed, how), "layout checked (17.0.0), guessed");
        assert_eq!(text(Observed, how), "layout checked (17.0.0), observed");
    }
    assert_eq!(text(Verified, "client_files"), "layout checked (17.0.0)");
    assert_eq!(text(Verified, "removed"), "not in 17.0.0");
}

#[test]
fn a_wrong_mark_is_an_error() {
    let mark = ("tcp:0x10:msg", "17.0.0", "test");
    let errors = |marks: &[(&str, &str, &str)]| matrix_errors(&marked_catalog(marks)).len();
    assert_eq!(errors(&[mark]), 0);
    assert_eq!(errors(&[mark, mark]), 1, "twice");
    assert_eq!(
        errors(&[("tcp:0x10:gone", "17.0.0", "test")]),
        1,
        "no record"
    );
    assert_eq!(errors(&[("tcp:0x10:msg", "17", "test")]), 1, "no version");
}

/// The committed marks name the current version (vacuum guard: some rows are proven, some open).
#[test]
fn the_committed_matrix_names_the_current_client_version() {
    let (c, matrix) = committed();
    assert_eq!(matrix_errors(&c), [] as [&str; 0]);
    assert!(matrix.current.is_some(), "K254");
    let all = matrix.totals().values().fold([0; 3], |a, t| {
        [
            a[0] + t.verified,
            a[1] + t.layout_checked,
            a[2] + t.to_check,
        ]
    });
    assert!(all.iter().all(|n| *n > 0), "{all:?}");
}
