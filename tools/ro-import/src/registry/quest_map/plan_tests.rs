//! The registry rules without a database (`quest_map.md` section 4).
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use super::super::declarations::parse;
use super::super::input::{Asset, BuildPaths};
use super::{FormerPath, MapRow, Plan, State, plan};

fn asset(name: &str, hash: i32) -> Option<Asset> {
    Some(Asset {
        name: name.to_owned(),
        quest_hash: hash,
        quest_nation: 1,
        is_account_quest: false,
        lock_path: None,
    })
}

fn build_paths(entries: &[(&str, Option<Asset>)]) -> BuildPaths {
    entries
        .iter()
        .map(|(p, a)| ((*p).to_owned(), a.clone()))
        .collect()
}

/// The registry after a first import of `paths` in build "b1".
fn first(paths: &BuildPaths) -> State {
    let plan = plan(&State::default(), "b1", paths, &parse("").unwrap()).unwrap();
    State {
        rows: plan.rows,
        ..State::default()
    }
}

fn ids(plan: &Plan) -> Vec<(i32, &str, Option<&str>)> {
    plan.rows
        .iter()
        .map(|r| {
            (
                r.quest_id,
                r.quest_path.as_str(),
                r.removed_in_build.as_deref(),
            )
        })
        .collect()
}

#[test]
fn the_first_import_numbers_the_paths_in_byte_order_and_keeps_registration_only_paths_without_copies()
 {
    // "/Game/b" sorts after "/Game/Z" in byte order
    let paths = build_paths(&[
        ("/Game/b.b", asset("B", 2)),
        ("/Game/Z.Z", asset("Z", 1)),
        ("/Game/R.R", None),
    ]);
    let plan = plan(&State::default(), "b1", &paths, &parse("").unwrap()).unwrap();
    assert_eq!(
        ids(&plan),
        [
            (1, "/Game/R.R", None),
            (2, "/Game/Z.Z", None),
            (3, "/Game/b.b", None)
        ]
    );
    let registration_only = &plan.rows[0];
    assert_eq!(
        (&registration_only.name, registration_only.quest_hash),
        (&None, None)
    );
    assert_eq!(plan.rows[1].name.as_deref(), Some("Z"));
    assert_eq!(
        (
            plan.rows[2].first_build.as_str(),
            plan.rows[2].last_seen_build.as_str()
        ),
        ("b1", "b1")
    );
    assert!(plan.missing.is_empty() && plan.hash_changes.is_empty());
    assert!(
        plan.report
            .contains(&"new: /Game/b.b (quest_id 3)".to_owned())
    );
}

#[test]
fn a_reimport_of_the_same_build_changes_nothing() {
    let paths = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/R.R", None)]);
    let state = first(&paths);
    let again = plan(&state, "b1", &paths, &parse("").unwrap()).unwrap();
    assert_eq!(again.rows, state.rows);
    assert!(again.former_added.is_empty() && again.missing.is_empty());
}

#[test]
fn a_missing_path_is_removed_and_gets_its_id_back_when_it_returns() {
    let paths = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/B.B", asset("B", 2))]);
    let state = first(&paths);
    let without_b = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/C.C", asset("C", 3))]);
    let removed = plan(&state, "b2", &without_b, &parse("").unwrap()).unwrap();
    assert_eq!(
        ids(&removed),
        [
            (1, "/Game/A.A", None),
            (2, "/Game/B.B", Some("b2")),
            (3, "/Game/C.C", None)
        ]
    );
    assert_eq!(removed.missing.len(), 1);
    assert_eq!(removed.missing[0].declared, None);
    // the removed row keeps its copies and its last build
    assert_eq!(removed.rows[1].last_seen_build, "b1");
    assert_eq!(removed.rows[1].name.as_deref(), Some("B"));

    let state = State {
        rows: removed.rows,
        ..State::default()
    };
    let back = plan(&state, "b3", &paths, &parse("").unwrap()).unwrap();
    assert_eq!(ids(&back)[1], (2, "/Game/B.B", None));
    assert_eq!(back.rows[1].last_seen_build, "b3");
    // C is gone now; B's return gives no new id
    assert_eq!(back.rows.len(), 3);
    assert!(
        back.report
            .iter()
            .any(|l| l.starts_with("returned: /Game/B.B"))
    );
}

#[test]
fn a_declared_move_keeps_the_id_and_records_the_former_path() {
    let paths = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/B.B", asset("B", 2))]);
    let state = first(&paths);
    let moved_paths = build_paths(&[
        ("/Game/A.A", asset("A", 1)),
        ("/Game/New/B.B", asset("B", 2)),
    ]);
    // undeclared: B is missing and the new path is a candidate
    let undeclared = plan(&state, "b2", &moved_paths, &parse("").unwrap()).unwrap();
    assert_eq!(undeclared.missing[0].candidates, ["/Game/New/B.B"]);
    assert_eq!(undeclared.rows[2].quest_id, 3);

    let declarations = parse("[[move]]\nfrom = \"/Game/B.B\"\nto = \"/Game/New/B.B\"\n").unwrap();
    let moved = plan(&state, "b2", &moved_paths, &declarations).unwrap();
    assert_eq!(
        ids(&moved),
        [(1, "/Game/A.A", None), (2, "/Game/New/B.B", None)]
    );
    assert_eq!(
        moved.former_added,
        [FormerPath {
            quest_path: "/Game/B.B".to_owned(),
            quest_id: 2,
            replaced_in_build: "b2".to_owned(),
        }]
    );
    assert!(moved.missing.is_empty());
}

#[test]
fn a_former_path_that_comes_back_needs_a_declaration() {
    let state = State {
        rows: vec![MapRow {
            quest_id: 1,
            quest_path: "/Game/New/B.B".to_owned(),
            name: Some("B".to_owned()),
            quest_hash: Some(2),
            quest_nation: Some(1),
            first_build: "b1".to_owned(),
            last_seen_build: "b2".to_owned(),
            removed_in_build: None,
        }],
        former: vec![FormerPath {
            quest_path: "/Game/B.B".to_owned(),
            quest_id: 1,
            replaced_in_build: "b2".to_owned(),
        }],
        ..State::default()
    };
    let back = build_paths(&[
        ("/Game/New/B.B", asset("B", 2)),
        ("/Game/b.B", asset("X", 9)),
    ]);
    // differs only in case from the former path: still the former path
    let error = plan(&state, "b3", &back, &parse("").unwrap()).unwrap_err();
    assert!(error.contains("comes back undeclared"), "{error}");
    let declared = parse("[[new]]\npath = \"/Game/b.B\"\n").unwrap();
    let fresh = plan(&state, "b3", &back, &declared).unwrap();
    assert_eq!(fresh.rows[1].quest_id, 2);
    // a move back to the former path is allowed too
    let back_home = build_paths(&[("/Game/B.B", asset("B", 2))]);
    let declared = parse("[[move]]\nfrom = \"/Game/New/B.B\"\nto = \"/Game/B.B\"\n").unwrap();
    assert_eq!(
        ids(&plan(&state, "b3", &back_home, &declared).unwrap()),
        [(1, "/Game/B.B", None)]
    );
}

#[test]
fn declarations_that_do_not_fit_are_refused() {
    let paths = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/B.B", asset("B", 2))]);
    let state = first(&paths);
    let next = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/C.C", asset("C", 2))]);
    let refused = |text: &str, expected: &str| {
        let error = plan(&state, "b2", &next, &parse(text).unwrap()).unwrap_err();
        assert!(error.contains(expected), "{text}: {error}");
    };
    refused(
        "[[move]]\nfrom = \"/Game/A.A\"\nto = \"/Game/C.C\"\n",
        "still in the build",
    );
    refused(
        "[[move]]\nfrom = \"/Game/B.B\"\nto = \"/Game/D.D\"\n",
        "not in the build",
    );
    refused(
        "[[move]]\nfrom = \"/Game/X.X\"\nto = \"/Game/C.C\"\n",
        "path of no quest id",
    );
    refused(
        "[[move]]\nfrom = \"/Game/B.B\"\nto = \"/Game/C.C\"\n[[move]]\nfrom = \"/Game/B.B\"\nto = \"/Game/A.A\"\n",
        "repeats a path",
    );
    refused(
        "[[remove]]\npath = \"/Game/A.A\"\nreason = \"r\"\n",
        "is no current path that is missing",
    );
    refused("[[new]]\npath = \"/Game/A.A\"\n", "no new path");
    // moving onto the current path of another id
    let both = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/C.C", asset("C", 2))]);
    let state_ac = first(&both);
    let error = plan(
        &state_ac,
        "b2",
        &build_paths(&[("/Game/C.C", asset("C", 2))]),
        &parse("[[move]]\nfrom = \"/Game/A.A\"\nto = \"/Game/C.C\"\n").unwrap(),
    )
    .unwrap_err();
    assert!(error.contains("path of another quest id"), "{error}");
}

#[test]
fn a_declared_removal_carries_its_reason_and_hash_changes_are_listed() {
    let paths = build_paths(&[("/Game/A.A", asset("A", 1)), ("/Game/B.B", asset("B", 2))]);
    let state = first(&paths);
    let next = build_paths(&[("/Game/A.A", asset("A", 5))]);
    let declarations = parse("[[remove]]\npath = \"/Game/B.B\"\nreason = \"patch\"\n").unwrap();
    let plan = plan(&state, "b2", &next, &declarations).unwrap();
    assert_eq!(plan.missing[0].declared.as_deref(), Some("patch"));
    assert_eq!(plan.hash_changes.len(), 1);
    assert_eq!((plan.hash_changes[0].old, plan.hash_changes[0].new), (1, 5));
    assert_eq!(plan.rows[0].quest_hash, Some(5));
}

#[test]
fn the_report_names_removed_lock_quests_and_account_quest_changes() {
    let mut locked = asset("A", 1).unwrap();
    locked.lock_path = Some("/Game/Gone.Gone".to_owned());
    locked.is_account_quest = true;
    let paths = build_paths(&[("/Game/A.A", Some(locked))]);
    let state = State {
        account_quest: [("/Game/A.A".to_owned(), false)].into_iter().collect(),
        ..State::default()
    };
    let plan = plan(&state, "b1", &paths, &parse("").unwrap()).unwrap();
    assert!(
        plan.report.contains(
            &"lock quest removed: /Game/A.A needs /Game/Gone.Gone, which has no quest asset in this build"
                .to_owned()
        )
    );
    assert!(
        plan.report
            .contains(&"is_account_quest changed: /Game/A.A false -> true".to_owned())
    );
}

#[test]
fn a_lock_quest_named_only_by_a_registration_is_reported_and_one_with_asset_is_not() {
    let mut locked = asset("A", 1).unwrap();
    locked.lock_path = Some("/Game/Reg.Reg".to_owned());
    let mut fine = asset("B", 2).unwrap();
    fine.lock_path = Some("/Game/A.A".to_owned());
    let paths = build_paths(&[
        ("/Game/A.A", Some(locked)),
        ("/Game/B.B", Some(fine)),
        ("/Game/Reg.Reg", None),
    ]);
    let plan = plan(&State::default(), "b1", &paths, &parse("").unwrap()).unwrap();
    let locks: Vec<&String> = plan
        .report
        .iter()
        .filter(|l| l.starts_with("lock quest removed"))
        .collect();
    assert_eq!(
        locks,
        [
            "lock quest removed: /Game/A.A needs /Game/Reg.Reg, which has no quest asset in this build"
        ]
    );
}
