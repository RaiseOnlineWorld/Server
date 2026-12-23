//! Phase 2 (Phase 2 plan Task 1): the rows assigned to phase 2 and the records of phase 4.

use super::*;

/// Records the Phase 2 plan extends that Phase 1 owns and closed (Task 39b review M-7): the c2s
/// 0x03/0x05 player-id path, s2c 0x09 to observers, c2s/s2c 0x01 LoginType 2 and the "Teleport
/// Wait" refusal, s2c 0x35 per channel. The Phase 2 gate cannot see them as open rows; the tasks
/// that extend them prove the extension with their own tests and markers.
const PHASE_ONE_ROWS_EXTENDED_IN_PHASE_TWO: [&str; 5] = [
    "tcp:0x03:actor_list_request",
    "tcp:0x09:actor_state_delta",
    "tcp:0x01:login_request",
    "tcp:0x01:login_result",
    "tcp:0x35:zone_info",
];

/// The listed Phase 2 rows that are wrong: absent, or with another phase without a source naming
/// the row's RE verdict.
fn phase_two_offenders(c: &Catalog, matrix: &Matrix) -> Vec<String> {
    PHASE_TWO_ROWS
        .iter()
        .filter_map(|(id, verdict)| match phase_of(matrix, id) {
            None => Some(format!("{id}: no such record")),
            Some(2) => None,
            Some(other) => {
                let reassigned = verdict
                    .is_some_and(|v| source_of(c, id).is_some_and(|source| source.contains(v)));
                (!reassigned).then(|| format!("{id}: phase {other}"))
            }
        })
        .collect()
}

#[test]
fn phase_two_rows_are_assigned() {
    let (mut c, matrix) = committed();
    assert_eq!(phase_two_offenders(&c, &matrix), [] as [&str; 0]);
    for id in PHASE_ONE_ROWS_EXTENDED_IN_PHASE_TWO {
        assert_eq!(phase_of(&matrix, id), Some(1), "{id}");
    }
    // Red cases: an unconditional row in another phase is reported; a conditional row moved with
    // its verdict in `source` is accepted, without it it is reported.
    let evidence = TestEvidence::default();
    let offenders = |c: &Catalog| phase_two_offenders(c, &Matrix::new(c, &evidence));
    pawn_rpc(&mut c, "ServerSaveShortCut").unwrap().phase = Some(3);
    assert_eq!(
        offenders(&c),
        ["rpc:ModularPlayerCharacter_C.ServerSaveShortCut: phase 3"]
    );
    pawn_rpc(&mut c, "ServerSaveShortCut").unwrap().phase = Some(2);
    let adjust = pawn_rpc(&mut c, "ClientAdjustPosition").unwrap();
    adjust.phase = Some(8);
    adjust.meta.source = "class-net-field-tables.json".to_owned();
    assert_eq!(
        offenders(&c),
        ["rpc:ModularPlayerCharacter_C.ClientAdjustPosition: phase 8"]
    );
    pawn_rpc(&mut c, "ClientAdjustPosition")
        .unwrap()
        .meta
        .source
        .push_str(" Moved by the R-04 verdict.");
    assert_eq!(offenders(&c), [] as [&str; 0]);
}

#[test]
fn appearance_rpcs_belong_to_phase_four() {
    // K113 Q12: helmet and cape display go with the equipment (Phase 4).
    let (_, matrix) = committed();
    for id in [
        "rpc:ModularPlayerCharacter_C.ServerHideHelmet",
        "rpc:ModularPlayerCharacter_C.HelmetHidingEquip_Server",
        "rpc:ModularPlayerCharacter_C.ChangeCapeSkinBonusType",
    ] {
        assert_eq!(phase_of(&matrix, id), Some(4), "{id}");
    }
    // The `NPC_C` copy can never be sent (K207 (1), Phase 4 Task 35).
    let copy = "rpc:NPC_C.ChangeCapeSkinBonusType";
    assert_eq!(phase_of(&matrix, copy), Some(8));
}

#[test]
fn mount_records_belong_to_phase_four() {
    // K113 Q9: Phase 2 builds the 0x24 speed push; the mount summon (0x33) is Phase 4.
    let (_, matrix) = committed();
    for id in [
        "tcp:0x33:player_change_mount_request",
        "tcp:0x33:player_change_mount",
    ] {
        assert_eq!(phase_of(&matrix, id), Some(4), "{id}");
    }
    assert_eq!(
        phase_of(&matrix, "tcp:0x24:actor_max_walk_speed_set"),
        Some(2)
    );
}
