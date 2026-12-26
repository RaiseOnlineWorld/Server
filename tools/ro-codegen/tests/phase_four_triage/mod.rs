//! The row triage of the Phase 4 first wave (Phase 4 plan Task 6, K124, K121 U-1):
//! `docs/phase-4/row-triage.md` against the catalog.

use ro_codegen::Catalog;
use ro_codegen::matrix::{Matrix, TestEvidence};

use super::{carried_phase, committed, pawn_rpc, phase_of, root, sources};

/// The triage document of the Phase 4 first wave.
const PHASE_FOUR_TRIAGE: &str = "docs/phase-4/row-triage.md";

/// What the note that Task 6 or Task 35 (K206) appends to the `source` of a row it moves carries,
/// whatever the phase.
const PHASE_FOUR_NOTE_MARKS: [&str; 2] = [
    "(K121 U-1, Phase 4 Task 6, docs/phase-4/row-triage.md)",
    "(K121 U-1, Phase 4 Task 35, docs/phase-4/row-triage.md)",
];

/// The start of those notes for a move to `phase`. They follow the legacy cut point
/// " Owning phase ", so the legacy rerun comparison never sees them.
fn phase_four_move_notes(phase: u8) -> [String; 2] {
    PHASE_FOUR_NOTE_MARKS.map(|mark| format!("Owning phase {phase} {mark}"))
}

/// One line of the triage table: `(record id, old phase, new phase)`.
fn lines(text: &str) -> Vec<(String, u8, u8)> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let id = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            let old = cells.get(2)?.strip_prefix("phase ")?.parse().ok()?;
            let new = cells.get(3)?.strip_prefix("phase ")?.parse().ok()?;
            Some((id.to_owned(), old, new))
        })
        .collect()
}

/// What is wrong between the catalog and the triage document: a line for a record that does not
/// exist or that is listed twice, a line whose new phase is not the catalog phase, a changed line
/// whose `source` lacks the Task 6 note for its new phase, and a record whose `source` carries that
/// note without a changed line here.
fn offenders(c: &Catalog, matrix: &Matrix, lines: &[(String, u8, u8)]) -> Vec<String> {
    let mut out = Vec::new();
    let mut seen = std::collections::BTreeSet::new();
    for (id, old, new) in lines {
        if !seen.insert(id.as_str()) {
            out.push(format!("{id}: listed twice"));
            continue;
        }
        if !matrix.rows.iter().any(|r| r.record.id == *id) {
            out.push(format!("{id}: no such record"));
            continue;
        }
        let phase = phase_of(matrix, id);
        // A phase 8 row that K363 carried on stands in phase 9 (K366 (5)).
        if phase != Some(carried_phase(c, id, *new)) {
            out.push(format!("{id}: new phase {new}, but phase {phase:?}"));
        }
        let noted = sources(c)
            .find(|(rid, _)| rid == id)
            .is_some_and(|(_, s)| phase_four_move_notes(*new).iter().any(|n| s.contains(n)));
        if old != new && !noted {
            out.push(format!(
                "{id}: moved without the Task 6 note for phase {new} in source"
            ));
        }
    }
    let changed: std::collections::BTreeSet<&str> = lines
        .iter()
        .filter(|(_, old, new)| old != new)
        .map(|(id, _, _)| id.as_str())
        .collect();
    for (id, source) in sources(c) {
        if PHASE_FOUR_NOTE_MARKS.iter().any(|m| source.contains(m))
            && !changed.contains(id.as_str())
        {
            out.push(format!(
                "{id}: has a Task 6 note, but no changed line in row-triage.md"
            ));
        }
    }
    out
}

#[test]
fn every_phase_four_first_wave_line_matches_the_catalog() {
    let (mut c, matrix) = committed();
    let text = std::fs::read_to_string(root().join(PHASE_FOUR_TRIAGE)).unwrap();
    let rows = lines(&text);
    // Vacuum guard: Task 6 reviewed 104 rows of the six systems and moved 41: the 21 trade RPCs of
    // the player's pawn from phase 6 to phase 4, and 20 `NPC_C` copies to phase 8 (11 trade copies
    // from phase 6, 5 bank and 4 upgrade copies from phase 4). Task 8 moved three bank RPCs of the
    // player's pawn to phase 8: the official handlers never send them. Task 35 moved 29 rows
    // out of phase 4 (K206, K207, K210 and the coverage review): 10 NFT rows, 2 GM calls, 5 rows
    // without evidence and 2 `NPC_C` copies to phase 8, 3 trade rows of Task 6 and the title bonuses to phase 7, the 2 clan cape rows to
    // phase 6, the 3 rune socket records and the gathering request to phase 5. It also moved the 34 `NPC_C`
    // copies of phases 5 to 7 to phase 8 and the 7 ranking rows to phase 7 (K207). Task 33 moved three rows of the player
    // helper: two to phase 8, the party target to phase 6. Task 31 took `ClientUpdateAnimal` back from phase 8, and
    // the closing scan moved `ServerPremiumReloadShop` there. Phase 5 (K269, the profession foods) took
    // `Client_CraftingProcessSpeedChange` of the player's pawn from phase 8 to phase 5: its line is 4 to 5 now.
    assert_eq!(rows.len(), 172);
    let moves = |from: u8, to: u8| {
        rows.iter()
            .filter(|(_, o, n)| (*o, *n) == (from, to))
            .count()
    };
    assert_eq!((moves(6, 4), moves(6, 8), moves(4, 8)), (18, 34, 32));
    assert_eq!((moves(6, 7), moves(4, 7), moves(4, 6)), (10, 1, 3));
    assert_eq!((moves(5, 8), moves(7, 8), moves(4, 5)), (8, 3, 5));
    assert_eq!(rows.iter().filter(|(_, o, n)| o != n).count(), 114);
    assert_eq!(offenders(&c, &matrix, &rows), [] as [&str; 0]);

    // Red cases: a moved row put back without a document change, a moved row whose source lost its
    // note, a line for a record that does not exist, and a record listed twice.
    pawn_rpc(&mut c, "ServerTradeItem").unwrap().phase = Some(6);
    pawn_rpc(&mut c, "ServerTradeGold").unwrap().meta.source =
        "class-net-field-tables.json".to_owned();
    let evidence = TestEvidence::default();
    let mut wrong = rows.clone();
    wrong.push(("rpc:X.Y".to_owned(), 6, 4));
    wrong.push(rows[0].clone());
    assert_eq!(
        offenders(&c, &Matrix::new(&c, &evidence), &wrong),
        [
            "rpc:ModularPlayerCharacter_C.ServerTradeGold: moved without the Task 6 note for phase 4 in source",
            "rpc:ModularPlayerCharacter_C.ServerTradeItem: new phase 4, but phase Some(6)",
            "rpc:X.Y: no such record",
            "rpc:ModularPlayerCharacter_C.ClinetTradeBaslatilmadi: listed twice",
        ]
    );
    // A changed line that is dropped is reported: its record still carries the note.
    let (c, matrix) = committed();
    let dropped: Vec<_> = rows
        .iter()
        .filter(|(id, _, _)| {
            id != "rpc:NPC_C.ServerBankaIslem" && id != "rpc:MMOPlayerController_C.CreateNftCharter"
        })
        .cloned()
        .collect();
    assert_eq!(
        offenders(&c, &matrix, &dropped),
        [
            "rpc:MMOPlayerController_C.CreateNftCharter: has a Task 6 note, but no changed line in row-triage.md",
            "rpc:NPC_C.ServerBankaIslem: has a Task 6 note, but no changed line in row-triage.md",
        ]
    );
    // A Task 35 move whose source lost its note is reported like a Task 6 one.
    let (mut c, matrix) = committed();
    c.rpcs
        .iter_mut()
        .find(|r| r.class == "MMOPlayerController_C" && r.name == "ClinetSendDeleteNft")
        .unwrap()
        .meta
        .source = "class-net-field-tables.json".to_owned();
    assert_eq!(
        offenders(&c, &matrix, &rows),
        [
            "rpc:MMOPlayerController_C.ClinetSendDeleteNft: moved without the Task 6 note for phase 8 in source"
        ]
    );
    assert_eq!(
        lines("| `rpc:X.Y` | phase 6 | phase 4 | x | y |\n| `rpc:X.Z` | kept | Task 1 | x |"),
        [("rpc:X.Y".to_owned(), 6, 4)]
    );
}
