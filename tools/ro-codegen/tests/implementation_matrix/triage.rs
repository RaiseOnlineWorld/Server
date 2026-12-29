//! Row triage (Phase 2 plan Task 35; Phase 3 plan Task 8).

use super::*;

/// What is wrong between the catalog and the triage document: a Phase 2 row without a kept line, a
/// kept line for a row that is not in Phase 2 or names no task, a moved row whose phase differs or
/// whose `source` lacks the K121 U-1 reason, a line for a record that does not exist, a duplicate.
fn triage_offenders(c: &Catalog, matrix: &Matrix, rows: &[(String, Triage)]) -> Vec<String> {
    let mut offenders = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (id, outcome) in rows {
        if !seen.insert(id.as_str()) {
            offenders.push(format!("{id}: listed twice"));
            continue;
        }
        let Some(phase) = matrix
            .rows
            .iter()
            .find(|r| r.record.id == *id)
            // a row K383 carried to phase 9 is judged by the phase it had (P9-533), also after K408 moved it
            // on to phase 11
            .map(|r| before_k383(id, before_k408(id, r.record.phase)))
        else {
            offenders.push(format!("{id}: no such record"));
            continue;
        };
        match outcome {
            Triage::Kept(owner) => {
                let names_a_task = owner
                    .strip_prefix("Task ")
                    .is_some_and(|n| n.starts_with(|ch: char| ch.is_ascii_digit()));
                if !names_a_task {
                    offenders.push(format!("{id}: kept without an owning task ({owner})"));
                }
                if phase != Some(2) {
                    offenders.push(format!("{id}: kept, but phase {phase:?}"));
                }
            }
            Triage::Moved(to) => {
                // A phase 8 row that K363 carried on stands in phase 9 (K366 (5)).
                if phase != Some(carried_phase(c, id, *to)) {
                    offenders.push(format!("{id}: moved to {to}, but phase {phase:?}"));
                }
                if !source_of(c, id).is_some_and(|s| s.contains("K121 U-1")) {
                    offenders.push(format!("{id}: moved without the K121 U-1 reason in source"));
                }
            }
        }
    }
    for row in &matrix.rows {
        if row.record.phase == Some(2) && !seen.contains(row.record.id.as_str()) {
            offenders.push(format!(
                "{}: phase 2 row not in row-triage.md",
                row.record.id
            ));
        }
    }
    offenders
}

#[test]
fn every_phase_two_row_is_triaged() {
    let (mut c, matrix) = committed();
    let text = std::fs::read_to_string(root().join("docs/phase-2/row-triage.md")).unwrap();
    let rows = triage_rows(&text);
    // Vacuum guard: the 187 Phase 2 rows of Task 1 are all listed (later tasks only add lines).
    assert!(rows.len() >= 187, "{}", rows.len());
    assert!(rows.iter().any(|(_, t)| matches!(t, Triage::Kept(_))));
    assert!(rows.iter().any(|(_, t)| matches!(t, Triage::Moved(_))));
    assert_eq!(triage_offenders(&c, &matrix, &rows), [] as [&str; 0]);
    // Red cases: a kept row moved without a document change, a moved row back in Phase 2, and a kept
    // line that names no task.
    let evidence = TestEvidence::default();
    pawn_rpc(&mut c, "ServerSaveShortCut").unwrap().phase = Some(3);
    pawn_rpc(&mut c, "ServerMove").unwrap().phase = Some(2);
    assert_eq!(
        triage_offenders(&c, &Matrix::new(&c, &evidence), &rows),
        [
            "rpc:ModularPlayerCharacter_C.ServerMove: moved to 8, but phase Some(2)",
            "rpc:ModularPlayerCharacter_C.ServerSaveShortCut: kept, but phase Some(3)",
        ]
    );
    pawn_rpc(&mut c, "ServerSaveShortCut").unwrap().phase = Some(2);
    pawn_rpc(&mut c, "ServerMove").unwrap().phase = Some(8);
    let finish = "rpc:ModularPlayerCharacter_C.ServerSaveShortCut";
    let ownerless: Vec<(String, Triage)> = rows
        .into_iter()
        .map(|(id, t)| {
            let t = if id == finish {
                Triage::Kept("soon".to_owned())
            } else {
                t
            };
            (id, t)
        })
        .collect();
    assert_eq!(
        triage_offenders(&c, &Matrix::new(&c, &evidence), &ownerless),
        [format!("{finish}: kept without an owning task (soon)")]
    );
    assert_eq!(
        triage_rows("| `rpc:X.Y` | moved | phase 8 | x |\n| `rpc:X.Z` | gone | - | x |"),
        [("rpc:X.Y".to_owned(), Triage::Moved(8))]
    );
}

/// The last task number of the Phase 3 plan; an owner cell names tasks up to it.
const LAST_PHASE_THREE_TASK: u8 = 42;

/// The `stays` lines of a triage document as `(record id, phase)`: rows of another phase that the
/// triage looked at and left there.
fn stays_rows(text: &str) -> Vec<(String, u8)> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let id = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            if *cells.get(2)? != "stays" {
                return None;
            }
            let phase = cells.get(3)?.strip_prefix("phase ")?.parse().ok()?;
            Some((id.to_owned(), phase))
        })
        .collect()
}

/// Whether an owner cell names tasks of the Phase 3 plan only: "Task 24", or "Task 16 + Task 24"
/// (Task 16 catalogs the record, the last task closes the row).
fn names_phase_three_tasks(owner: &str) -> bool {
    owner.split(" + ").all(|task| {
        task.strip_prefix("Task ")
            .and_then(|n| n.parse::<u8>().ok())
            .is_some_and(|n| (1..=LAST_PHASE_THREE_TASK).contains(&n))
    })
}

/// The phase of the row `id` as [`phase_of`] judges it; the outer `None` when no such record exists.
fn row_phase(matrix: &Matrix, id: &str) -> Option<Option<u8>> {
    matrix
        .rows
        .iter()
        .find(|r| r.record.id == id)
        .map(|r| before_k383(id, before_k408(id, r.record.phase)))
}

/// What is wrong between the catalog and the Phase 3 triage document: a phase 3 row without a line,
/// a kept line for a row that is not in phase 3 or that names no task of the plan, a moved line
/// whose phase differs or whose `source` lacks the Phase 3 note for that phase, a `stays` line
/// whose row changed phase, a line for a record that does not exist, a record listed twice, and a
/// record whose `source` carries a Phase 3 move note but has no line (a line that was dropped, or
/// one so broken that it is not parsed).
fn phase_three_triage_offenders(
    c: &Catalog,
    matrix: &Matrix,
    rows: &[(String, Triage)],
    stays: &[(String, u8)],
) -> Vec<String> {
    let mut offenders = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (id, outcome) in rows {
        if !seen.insert(id.as_str()) {
            offenders.push(format!("{id}: listed twice"));
            continue;
        }
        let Some(phase) = row_phase(matrix, id) else {
            offenders.push(format!("{id}: no such record"));
            continue;
        };
        match outcome {
            Triage::Kept(owner) => {
                if !names_phase_three_tasks(owner) {
                    offenders.push(format!("{id}: kept without an owning task ({owner})"));
                }
                if phase != Some(3) {
                    offenders.push(format!("{id}: kept, but phase {phase:?}"));
                }
            }
            Triage::Moved(to) => {
                if *to == 3 {
                    offenders.push(format!("{id}: moved to phase 3 (a phase 3 row is kept)"));
                }
                // A phase 8 row that K363 carried on stands in phase 9 (K366 (5)); its Phase 3
                // note keeps the phase of the triage.
                if phase != Some(carried_phase(c, id, *to)) {
                    offenders.push(format!("{id}: moved to {to}, but phase {phase:?}"));
                }
                let note = phase_three_move_note(*to);
                if !source_of(c, id).is_some_and(|s| s.contains(&note)) {
                    offenders.push(format!(
                        "{id}: moved without the Phase 3 note for phase {to} in source"
                    ));
                }
            }
        }
    }
    for (id, at) in stays {
        if !seen.insert(id.as_str()) {
            offenders.push(format!("{id}: listed twice"));
            continue;
        }
        match row_phase(matrix, id) {
            None => offenders.push(format!("{id}: no such record")),
            Some(_) if *at == 3 => {
                offenders.push(format!("{id}: stays in phase 3 (a phase 3 row is kept)"));
            }
            Some(phase) if phase != Some(*at) => {
                offenders.push(format!("{id}: stays in {at}, but phase {phase:?}"));
            }
            Some(_) => {}
        }
    }
    for row in &matrix.rows {
        if row.record.phase == Some(3) && !seen.contains(row.record.id.as_str()) {
            offenders.push(format!(
                "{}: phase 3 row not in row-triage.md",
                row.record.id
            ));
        }
    }
    for (id, source) in sources(c) {
        if source.contains(PHASE_THREE_NOTE_MARK) && !seen.contains(id.as_str()) {
            offenders.push(format!(
                "{id}: has a Phase 3 move note, but no line in row-triage.md"
            ));
        }
    }
    offenders
}

/// The RPC `name` of `class`.
fn rpc_of<'c>(
    c: &'c mut Catalog,
    class: &str,
    name: &str,
) -> Option<&'c mut ro_codegen::model::Rpc> {
    c.rpcs
        .iter_mut()
        .find(|r| r.class == class && r.name == name)
}

#[test]
fn every_phase_three_row_is_triaged() {
    let (mut c, matrix) = committed();
    let text = std::fs::read_to_string(root().join(PHASE_THREE_TRIAGE)).unwrap();
    let rows = triage_rows(&text);
    let stays = stays_rows(&text);
    // Vacuum guard: Task 8 wrote 262 lines: 258 kept or moved (the 247 phase 3 rows, the four rows
    // taken from phases 4 and 6, and the 7 GM editor rows of phase 4) and 4 `stays`. Later tasks
    // add lines or turn a `stays` line into a kept one; none is dropped.
    assert!(
        rows.len() + stays.len() >= 262,
        "{}",
        rows.len() + stays.len()
    );
    assert!(rows.iter().any(|(_, t)| matches!(t, Triage::Kept(_))));
    assert!(rows.iter().any(|(_, t)| matches!(t, Triage::Moved(_))));
    assert_eq!(
        phase_three_triage_offenders(&c, &matrix, &rows, &stays),
        [] as [&str; 0]
    );

    // Red cases, in the order of the document. A kept row moved without a document change, a moved
    // row whose source lost its note, a moved row back in phase 3, and a new phase 3 row.
    let evidence = TestEvidence::default();
    let (pawn, npc, social) = (
        "ModularPlayerCharacter_C",
        "NPC_C",
        "SocialSystemComponent_C",
    );
    rpc_of(&mut c, pawn, "ChangeExpClinet").unwrap().phase = Some(4);
    rpc_of(&mut c, npc, "ChangeExpClinet").unwrap().meta.source =
        "class-net-field-tables.json".to_owned();
    rpc_of(&mut c, social, "Server_UpdateSkillMain")
        .unwrap()
        .phase = Some(3);
    rpc_of(&mut c, pawn, "ServerHideHelmet").unwrap().phase = Some(3);
    assert_eq!(
        phase_three_triage_offenders(&c, &Matrix::new(&c, &evidence), &rows, &stays),
        [
            "rpc:ModularPlayerCharacter_C.ChangeExpClinet: kept, but phase Some(4)",
            "rpc:NPC_C.ChangeExpClinet: moved without the Phase 3 note for phase 8 in source",
            "rpc:SocialSystemComponent_C.Server_UpdateSkillMain: moved to 8, but phase Some(3)",
            "rpc:ModularPlayerCharacter_C.ServerHideHelmet: phase 3 row not in row-triage.md",
        ]
    );

    // Lines that are wrong in themselves, on the committed catalog: an owner that is no task of the
    // plan, a move to phase 3, a `stays` line whose row is elsewhere or in phase 3, a second line
    // for a record, and a record that does not exist.
    let (c, matrix) = committed();
    let exp = "rpc:ModularPlayerCharacter_C.ChangeExpClinet".to_owned();
    let shortcut = "rpc:ModularPlayerCharacter_C.ServerSaveShortCut".to_owned();
    let wrong_rows = [
        (exp.clone(), Triage::Kept("soon".to_owned())),
        (exp.clone(), Triage::Moved(3)),
        ("rpc:X.Y".to_owned(), Triage::Moved(8)),
    ];
    let wrong_stays = [(shortcut.clone(), 4), (shortcut, 3), (exp.clone(), 3)];
    let offenders = phase_three_triage_offenders(&c, &matrix, &wrong_rows, &wrong_stays);
    assert_eq!(
        offenders.get(..6).unwrap_or_default(),
        [
            format!("{exp}: kept without an owning task (soon)"),
            format!("{exp}: listed twice"),
            "rpc:X.Y: no such record".to_owned(),
            "rpc:ModularPlayerCharacter_C.ServerSaveShortCut: stays in 4, but phase Some(2)"
                .to_owned(),
            "rpc:ModularPlayerCharacter_C.ServerSaveShortCut: listed twice".to_owned(),
            format!("{exp}: listed twice"),
        ]
    );
    // A moved line that is dropped, or broken so that it is not parsed, is reported: its record
    // still carries the move note.
    let line = "| `rpc:NPC_C.ChangeExpClinet` | moved | phase 8 |";
    let broken = text.replace(line, "| `rpc:NPC_C.ChangeExpClinet` | moved | later |");
    assert_ne!(broken, text);
    assert_eq!(
        phase_three_triage_offenders(&c, &matrix, &triage_rows(&broken), &stays),
        ["rpc:NPC_C.ChangeExpClinet: has a Phase 3 move note, but no line in row-triage.md"]
    );
    let moved_to_three = [(exp.clone(), Triage::Moved(3))];
    let stays_in_three = [(exp.clone(), 3)];
    assert!(
        phase_three_triage_offenders(&c, &matrix, &moved_to_three, &[])
            .contains(&format!("{exp}: moved to phase 3 (a phase 3 row is kept)"))
    );
    assert!(
        phase_three_triage_offenders(&c, &matrix, &[], &stays_in_three)
            .contains(&format!("{exp}: stays in phase 3 (a phase 3 row is kept)"))
    );

    // The owner cell and the `stays` lines.
    for owner in ["Task 1", "Task 24", "Task 16 + Task 24", "Task 42"] {
        assert!(names_phase_three_tasks(owner), "{owner}");
    }
    for owner in [
        "soon",
        "Task",
        "Task 0",
        "Task 43",
        "Task 16 and Task 24",
        "Task 16 + later",
        "phase 8",
    ] {
        assert!(!names_phase_three_tasks(owner), "{owner}");
    }
    assert_eq!(
        stays_rows(
            "| `rpc:X.Y` | stays | phase 4 | x |\n| `rpc:X.Z` | kept | Task 1 | x |\n\
             | `rpc:X.W` | stays | later | x |"
        ),
        [("rpc:X.Y".to_owned(), 4)]
    );
}

/// The decisions the Phase 3 triage applies (plan Task 8): K132 Q9 (the GM content editors are
/// Phase 8), K132 Q1 (the anger gauge is Phase 7), K140 U-1 (the scripted boss turns are inert in
/// Phase 3; their rows are Phase 7), K129 (the awake level stays with upgrade in Phase 4), the
/// three 0x84 records of other systems, and the buff end: its record taken from phase 4, the party
/// status record that travels with it taken from phase 6, the party remove-skill record left there.
#[test]
fn phase_three_decisions_assign_their_rows() {
    let (_, matrix) = committed();
    let social = "rpc:SocialSystemComponent_C.";
    let mut editors = 0usize;
    for side in ["Client", "Server"] {
        for table in [
            "SkillMain",
            "SkillType1",
            "SkillType2",
            "SkillType3",
            "SkillType4",
            "SkillType5",
            "SkillType6",
            "SkillType7",
            "SkillType8",
            "SkillType9",
            "SkillType18",
            "MagicTrigger",
        ] {
            let id = format!("{social}{side}_Update{table}");
            // K371 moved the type 6 table's editor on to phase 9 (not offered until Phase 9 resolves
            // its column units).
            let want = if table == "SkillType6" { 9 } else { 8 };
            assert_eq!(phase_of(&matrix, &id), Some(want), "{id}");
            editors += 1;
        }
    }
    for name in [
        "Server_GetItemDataOnServer",
        "Client_GetItemDataOnServer",
        "Server_SetItemDataOnServer",
        "Server_GetSetItemDataOnServer",
        "Client_GetSetItemDataOnServer",
        "Server_SetSetItemDataOnServer",
        "Server_GetItemDropInfoOnServer",
        "Client_GetItemDropInfoOnServer",
        "Server_SetItemDropInfoOnServer",
    ] {
        assert_eq!(
            phase_of(&matrix, &format!("{social}{name}")),
            Some(8),
            "{name}"
        );
        editors += 1;
    }
    // Vacuum guard: the skill editor (22), the magic-trigger editor (2), the item, set-item and
    // drop-info editors (3 each; the drop-info reply goes to the GM panel's drop window).
    assert_eq!(editors, 33);
    for (id, want) in [
        ("rpc:ModularPlayerCharacter_C.ClinetUpdateAngerGauge", 7),
        ("rpc:MMOPlayerController_C.Client_CanAwakeLevelcHange", 4),
        ("rpc:MMOPlayerController_C.Server_CanAwakeLevelChange", 4),
        ("rpc:MMOPlayerController_C.Server_UpgradeAwakeLevel", 4),
        ("tcp:0x84:actor_merchant_state_update", 6),
        // Phase 8 by the triage; K363 carried it on to phase 9 (K366 (5)); K386 closed it as never
        // sent, back in phase 8.
        ("tcp:0x84:actor_player_helper_flag_update", 8),
        ("tcp:0x84:actor_team_id_update", 7),
        ("tcp:0x84:actor_ai_hp_turn_update", 7),
        ("rpc:NPC_C.MultiCastAgreModePlayAnim", 4),
        ("rpc:NPC_C.MultiCastAgreeAlanSkill", 4),
        ("rpc:NPC_C.MulticastAgreeReSpawmEmit", 7),
        ("rpc:NPC_C.MulticastAgreeReSpawmNiagara", 7),
        ("tcp:0x11:bp_u8_u32_u8_update", 3),
        ("tcp:0x08:party_member_status_update", 3),
        ("tcp:0x08:party_member_remove_skill", 6),
    ] {
        assert_eq!(phase_of(&matrix, id), Some(want), "{id}");
    }
}
