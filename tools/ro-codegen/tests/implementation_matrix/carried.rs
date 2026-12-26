//! The server records K363 carried from phase 8 on to phase 9 (K366 (5)): the plan's tasks called
//! them "never sent", no decision names them, and the official server sends them, so they are
//! researched and built in Phase 9 (`docs/superpowers/plans/2026-12-22-phase-8-hardening.md`,
//! "Carried to Phase 9"; rows P9-450 to P9-458 of `docs/phase-9/open-list.md`).
//!
//! K368 (4) closed two of the 39: `StartHelperClinet` is `never_sent` (a running assistant in the
//! official recording of 2026-12-22 and no call of it), back in phase 8; `multiCastRunMontage` is "not
//! in this build" (removed from the client in build 2026-12-17; the matrix shows `not in 17.0.0`). The
//! matrix closes a row only when it is implemented and tested (`MatrixRow::is_done`); being gone from
//! the served build closes nothing, so that row stays in phase 9 with its K368 note.
//!
//! K371 moved five phase 8 GM records to phase 9 ([`K371_MOVED`]): the type 6 skill table editor
//! (`Server_UpdateSkillType6` and its answer) and the class-to-class damage override stay not offered
//! until Phase 9 resolves them (the second an RE row), and `/ReLoadMagic` is no never-sent call: Phase
//! 9 builds the reload of the skill tables from the content database (Phase 9 rows P9-462..465).

use std::collections::BTreeSet;

use ro_codegen::matrix::VersionCheck;
use ro_codegen::model::ImplState;

use super::*;

/// The 37 records, in the order of the plan's table (Phase 8 Tasks 20, 21, 24, 26 and 27), without
/// the two that K368 closed ([`HELPER_START`], [`RUN_MONTAGE`]).
const CARRIED: [&str; 37] = [
    // T20: P9-450 (the macro captcha) and P9-451 (the anti-cheat message).
    "rpc:MMOPlayerController_C.ClientReceiveMacroReporting",
    "rpc:ModularPlayerCharacter_C.ClientRandomMacroCaptcha",
    "rpc:MMOPlayerController_C.AntiCheatMessageToClient",
    // T21: P9-452 (the spy mode) and P9-453 (the GM-side calls).
    "rpc:ModularPlayerCharacter_C.ClientSpyMod",
    "rpc:MMOOnlineBeaconClientServer.ClientGetUserInfo",
    "rpc:MMOOnlineBeaconClientServer.ClientGetUserInfoFailed",
    "rpc:ModularPlayerCharacter_C.ClientZblock",
    "rpc:ModularPlayerCharacter_C.ClientGetTargetPlayer",
    // T24: P9-454 (travel and server state).
    "rpc:MMOPlayerController_C.ClinetTravelZone",
    "rpc:MMOPlayerController_C.ClinetOpenServerState",
    "rpc:MMOPlayerController_C.ClinetOpenServerRemovePlayer",
    "tcp:0x17:client_mode_flag_toggle",
    "tcp:0x36:game_loading_screen",
    "tcp:0x79:login_push_tunnel_resume",
    // T26: P9-455 (level, info and helper), P9-456 (HP and MP) and P9-457 (combat calls).
    "rpc:ModularPlayerCharacter_C.SendMyInfo",
    "rpc:ModularPlayerCharacter_C.SendSkillPoint",
    "tcp:0x84:actor_hp_update",
    "tcp:0x84:actor_hp_update_alt",
    "tcp:0x84:actor_mp_update",
    "tcp:0x84:actor_mp_update_alt",
    "tcp:0x84:actor_res_hp_type_update",
    "tcp:0x84:actor_invisibility_update",
    "tcp:0x84:actor_player_helper_flag_update",
    "tcp:0x07:hp_set",
    "tcp:0x07:mp_set",
    "tcp:0x13:char_state_full_init",
    "tcp:0x15:name_message_hp_1",
    "tcp:0x15:name_message_mp",
    "rpc:ModularPlayerCharacter_C.Client_SetAreaMaxHPBonusResult",
    "rpc:ModularPlayerCharacter_C.ClinetDeatNotice",
    "rpc:ModularPlayerCharacter_C.Multi_PlayMontage",
    "rpc:ModularPlayerCharacter_C.Multi_PlaySound",
    // T27: P9-458 (bank and inventory).
    "rpc:ModularPlayerCharacter_C.BankaToBankaMoveClinet",
    "rpc:ModularPlayerCharacter_C.ClientBankaToInventory",
    "rpc:ModularPlayerCharacter_C.UpdateInventoryBanka",
    "rpc:ModularPlayerCharacter_C.MoveInventoryStackClinet",
    "tcp:0x34:item_durability_update_actor",
];

/// K368 (4): never sent, the official server answers a start with s2c 0x83.
const HELPER_START: &str = "rpc:CharacterHelperComponent_C.StartHelperClinet";
/// K368 (4): not in this build (removed from the client in build 2026-12-17).
/// The open research row K368 keeps on phase 9.
const ANTI_CHEAT: &str = "rpc:MMOPlayerController_C.AntiCheatMessageToClient";
const RUN_MONTAGE: &str = "rpc:ModularPlayerCharacter_C.multiCastRunMontage";
/// The note that closes [`HELPER_START`] in its `source`.
const K368_NEVER_SENT_NOTE: &str = "Owning phase 8 (K368: never_sent; the official recording of \
                                    2026-12-22 holds a running assistant";

/// The five records K371 moved from phase 8 to phase 9, each with the `impl` it keeps (the
/// not-offered answer of Phase 8 Task 21 to `/ReLoadMagic` stays until Phase 9 builds the reload) and
/// its direction.
const K371_MOVED: [(&str, ImplState, &str); 5] = [
    // P8-GMT-3: the type 6 skill table editor, not offered.
    (
        "rpc:SocialSystemComponent_C.Server_UpdateSkillType6",
        ImplState::None,
        "c2s",
    ),
    (
        "rpc:SocialSystemComponent_C.Client_UpdateSkillType6",
        ImplState::None,
        "s2c",
    ),
    // P8-GMT-4: the class-to-class damage override, not offered; an RE row.
    (
        "rpc:SocialSystemComponent_C.Server_ChangeDamageOverrideByClassToClass",
        ImplState::None,
        "c2s",
    ),
    // P8-GMT-5: `/ReLoadMagic` reloads the skill tables from the content database.
    (
        "rpc:SocialSystemComponent_C.ReloadMagicClinet",
        ImplState::None,
        "s2c",
    ),
    (
        "rpc:SocialSystemComponent_C.Server_SocialCommand_ReloadMagic",
        ImplState::Implemented,
        "c2s",
    ),
];

/// The records of phase 9 that carry `never_sent`.
fn never_sent_in_phase_nine(c: &Catalog) -> Vec<String> {
    let tcp = c.tcp.iter().flat_map(|o| {
        o.sub_opcodes
            .iter()
            .filter(move |m| m.phase.or(o.phase) == Some(9) && m.never_sent.is_some())
            .map(move |m| format!("tcp:{:#04x}:{}", o.id, m.name))
    });
    let rpcs = c
        .rpcs
        .iter()
        .filter(|r| r.phase == Some(9) && r.never_sent.is_some())
        .map(|r| format!("rpc:{}.{}", r.class, r.name));
    tcp.chain(rpcs).collect()
}

#[test]
fn the_k363_records_are_phase_nine_rows_and_not_never_sent() {
    let (c, matrix) = committed();
    let listed: BTreeSet<String> = CARRIED.iter().map(|id| (*id).to_owned()).collect();
    // Vacuum guard: the plan's table names 39 records, each once; K368 closed two of them.
    assert_eq!(listed.len(), 37);
    for id in CARRIED {
        let row = matrix.rows.iter().find(|r| r.record.id == id);
        assert!(row.is_some(), "{id}: no such record");
        let Some(row) = row else { continue };
        assert_eq!(row.record.phase, Some(9), "{id}");
        assert_eq!(row.record.impl_state, Some(ImplState::None), "{id}");
        assert_eq!(row.record.direction, "s2c", "{id}");
        assert!(
            source_of(&c, id).is_some_and(|s| s.contains(K366_NOTE)),
            "{id}: the source names the move"
        );
    }
    // K363: they are not never_sent.
    assert_eq!(never_sent_in_phase_nine(&c), [] as [&str; 0]);
    // Every record with the note is listed. Phase 9 owns these records, the K368 row that the served
    // build lacks and the five K371 moved (a later move to phase 9 names its decision in its own note
    // and is added here).
    let noted: BTreeSet<String> = sources(&c)
        .filter(|(_, s)| s.contains(K366_NOTE))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(noted, listed);
    let phase_nine: BTreeSet<String> = matrix
        .rows
        .iter()
        .filter(|r| r.record.phase == Some(9))
        .map(|r| r.record.id.clone())
        .collect();
    let mut want = listed.clone();
    want.insert(RUN_MONTAGE.to_owned());
    want.extend(K371_MOVED.iter().map(|(id, _, _)| (*id).to_owned()));
    assert_eq!(phase_nine, want);
    // A triage line that moved one of them to phase 8 stands for phase 9; any other line stands as
    // written.
    assert_eq!(carried_phase(&c, "tcp:0x07:hp_set", 8), 9);
    assert_eq!(carried_phase(&c, "tcp:0x07:hp_set", 4), 4);
    assert_eq!(
        carried_phase(&c, "rpc:NPC_C.Client_GateTeleportCostError", 8),
        8
    );
}

/// K371: the five GM records it moved are phase 9 rows with its note, not never_sent, and keep their
/// `impl`; the Phase 3 triage line that moved each to phase 8 stands for phase 9.
#[test]
fn the_k371_records_are_phase_nine_rows_and_not_never_sent() {
    let (c, matrix) = committed();
    let listed: BTreeSet<String> = K371_MOVED
        .iter()
        .map(|(id, _, _)| (*id).to_owned())
        .collect();
    // Vacuum guard: K371 names five records, each once.
    assert_eq!(listed.len(), 5);
    for (id, state, direction) in K371_MOVED {
        assert!(!CARRIED.contains(&id), "{id}: no K363 row");
        let row = matrix.rows.iter().find(|r| r.record.id == id);
        assert!(row.is_some(), "{id}: no such record");
        let Some(row) = row else { continue };
        assert_eq!(row.record.phase, Some(9), "{id}");
        assert_eq!(row.record.impl_state, Some(state), "{id}");
        assert_eq!(row.record.direction, direction, "{id}");
        assert!(
            source_of(&c, id).is_some_and(|s| s.contains(K371_NOTE) && !s.contains(K366_NOTE)),
            "{id}: the source names K371"
        );
        // The Phase 3 triage line that moved it to phase 8 stands for phase 9.
        assert_eq!(carried_phase(&c, id, 8), 9, "{id}");
        // Not never_sent (K371 (4): `/ReLoadMagic` is used in official play).
        let name = id.trim_start_matches("rpc:SocialSystemComponent_C.");
        let record = c
            .rpcs
            .iter()
            .find(|r| r.class == "SocialSystemComponent_C" && r.name == name);
        assert!(record.is_some_and(|r| r.never_sent.is_none()), "{id}");
    }
    // K371 adds no never_sent to phase 9.
    assert_eq!(never_sent_in_phase_nine(&c), [] as [&str; 0]);
    // Every record with the note is listed.
    let noted: BTreeSet<String> = sources(&c)
        .filter(|(_, s)| s.contains(K371_NOTE))
        .map(|(id, _)| id)
        .collect();
    assert_eq!(noted, listed);
}

/// K368 (4): the two records it closed are no K363 rows. `StartHelperClinet` is a phase 8 row,
/// `implemented` and `never_sent` by K368; `multiCastRunMontage` is gone from 17.0.0 and keeps phase 9
/// and `impl = "none"` (the matrix has no closure for a record the served build lacks), with its K368
/// note instead of the K366 one.
#[test]
fn the_two_k368_records_are_no_k363_rows() {
    let (c, matrix) = committed();
    let row = |id: &str| matrix.rows.iter().find(|r| r.record.id == id);
    for id in [HELPER_START, RUN_MONTAGE] {
        assert!(!CARRIED.contains(&id), "{id}");
        assert!(
            source_of(&c, id).is_some_and(|s| !s.contains(K366_NOTE)),
            "{id}: the K366 note is gone"
        );
    }

    let helper = row(HELPER_START);
    assert!(helper.is_some(), "{HELPER_START}: no such record");
    let Some(helper) = helper else { return };
    assert_eq!(helper.record.phase, Some(8));
    assert_ne!(helper.record.phase, Some(9));
    assert_eq!(helper.record.impl_state, Some(ImplState::Implemented));
    assert_eq!(helper.record.direction, "s2c");
    let mark = c
        .rpcs
        .iter()
        .find(|r| r.class == "CharacterHelperComponent_C" && r.name == "StartHelperClinet")
        .and_then(|r| r.never_sent.as_ref());
    assert_eq!(mark.map(|m| m.decision.as_str()), Some("K368"));
    assert!(
        source_of(&c, HELPER_START).is_some_and(|s| s.contains(K368_NEVER_SENT_NOTE)),
        "{HELPER_START}: the source names K368"
    );
    // Its never-sent proof outside the codecs (`ro-game` `item_services`, the running assistant).
    assert!(helper.is_handler_tested(), "{:?}", helper.tested_by);
    let current = c.matrix.as_ref().and_then(|s| s.current.as_ref());
    assert!(helper.is_done(current));

    let montage = row(RUN_MONTAGE);
    assert!(montage.is_some(), "{RUN_MONTAGE}: no such record");
    let Some(montage) = montage else { return };
    assert_eq!(montage.check_on("17.0.0"), VersionCheck::Gone);
    assert_eq!(montage.status_text(current), "not in 17.0.0");
    assert_eq!(montage.record.phase, Some(9));
    assert_eq!(montage.record.impl_state, Some(ImplState::None));
    // Gone from the served client: done without code (ruling on K368).
    assert!(
        montage.is_done(current),
        "a record gone from the served build is done"
    );
    assert!(
        source_of(&c, RUN_MONTAGE).is_some_and(|s| s.contains(K368_GONE_NOTE)),
        "{RUN_MONTAGE}: the source names K368"
    );
    // The Phase 3 triage line that moved it to phase 8 stands for phase 9.
    assert_eq!(carried_phase(&c, RUN_MONTAGE, 8), 9);
    assert_eq!(carried_phase(&c, HELPER_START, 8), 8);
}

/// Ruling on K368: a record removed from the served client build counts as done without code, a record
/// the build still has with `impl = "none"` does not, and without a named client nothing is gone.
#[test]
fn a_record_gone_from_the_served_build_is_done_and_a_present_open_one_is_not() {
    let (c, matrix) = committed();
    let current = c.matrix.as_ref().and_then(|s| s.current.as_ref());
    assert!(
        current.is_some(),
        "vacuum guard: the settings name the served client"
    );
    let row = |id: &str| matrix.rows.iter().find(|r| r.record.id == id);
    let gone = row(RUN_MONTAGE);
    let present = row(ANTI_CHEAT);
    assert!(gone.is_some() && present.is_some(), "both records exist");
    let (Some(gone), Some(present)) = (gone, present) else {
        return;
    };
    // Both are open rows by their keys: phase 9, no code.
    for r in [gone, present] {
        assert_eq!(
            r.record.impl_state,
            Some(ImplState::None),
            "{}",
            r.record.id
        );
        assert_eq!(r.record.phase, Some(9), "{}", r.record.id);
    }
    assert!(gone.is_done(current), "removed from the served build: done");
    assert!(
        !present.is_done(current),
        "still in the build, no code: open"
    );
    assert!(!gone.is_done(None), "no client named: nothing is gone");
}

/// The red cases: a carried record put back in phase 8, one that lost its note, and one marked
/// `never_sent`.
#[test]
fn a_k363_record_back_in_phase_eight_or_never_sent_is_found() {
    let (mut c, _) = committed();
    let deat = pawn_rpc(&mut c, "ClinetDeatNotice").unwrap();
    deat.meta.source = "class-net-field-tables.json".to_owned();
    assert_eq!(
        carried_phase(&c, "rpc:ModularPlayerCharacter_C.ClinetDeatNotice", 8),
        8
    );
    let spy = pawn_rpc(&mut c, "ClientSpyMod").unwrap();
    spy.never_sent = Some(ro_codegen::model::NeverSentMark {
        decision: "K207".to_owned(),
        reason: "why".to_owned(),
    });
    assert_eq!(
        never_sent_in_phase_nine(&c),
        ["rpc:ModularPlayerCharacter_C.ClientSpyMod"]
    );
    pawn_rpc(&mut c, "ClientZblock").unwrap().phase = Some(8);
    let matrix = Matrix::new(&c, &TestEvidence::default());
    assert_eq!(
        matrix
            .rows
            .iter()
            .find(|r| r.record.id == "rpc:ModularPlayerCharacter_C.ClientZblock")
            .and_then(|r| r.record.phase),
        Some(8)
    );
}
