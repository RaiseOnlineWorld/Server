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
//! (`Server_UpdateSkillType6` and its answer, built in Phase 9 once the RE resolved the units of its
//! columns, P9-464) and the class-to-class damage override (not offered, an RE row, P9-465), and
//! `/ReLoadMagic` is no never-sent call: Phase 9 builds the reload of the skill tables from the content
//! database (Phase 9 rows P9-462..465).
//!
//! K408 (2) moved every row of phase 9 that was not implemented and tested at the close of Phase 9 on to
//! phase 11, each with the [`K408_NOTE`]: the tests here count such a row with phase 9 ([`before_k408`]), and
//! [`the_k408_records_are_the_open_phase_nine_rows_in_phase_eleven`] pins the move.

use std::collections::BTreeSet;

use ro_codegen::matrix::VersionCheck;
use ro_codegen::model::ImplState;

use super::*;

/// The 30 records, in the order of the plan's table (Phase 8 Tasks 20, 21, 24, 26 and 27), without
/// the two that K368 closed ([`HELPER_START`], [`RUN_MONTAGE`]) and the seven s2c 0x84 records that K386
/// made never_sent (back in phase 8).
const CARRIED: [&str; 14] = [
    // T20: P9-450 (the macro captcha) and P9-451 (the anti-cheat message).
    "rpc:MMOPlayerController_C.ClientReceiveMacroReporting",
    "rpc:ModularPlayerCharacter_C.ClientRandomMacroCaptcha",
    "rpc:MMOPlayerController_C.AntiCheatMessageToClient",
    // T21: P9-452 (the spy mode) and P9-453 (the GM-side calls).
    "rpc:ModularPlayerCharacter_C.ClientSpyMod",
    "rpc:ModularPlayerCharacter_C.ClientZblock",
    "rpc:ModularPlayerCharacter_C.ClientGetTargetPlayer",
    // T24: P9-454 (travel and server state).
    "rpc:MMOPlayerController_C.ClinetOpenServerState",
    "rpc:MMOPlayerController_C.ClinetOpenServerRemovePlayer",
    "tcp:0x79:login_push_tunnel_resume",
    // T26: P9-455 (level, info and helper), P9-456 (HP and MP) and P9-457 (combat calls).
    "rpc:ModularPlayerCharacter_C.SendMyInfo",
    "rpc:ModularPlayerCharacter_C.SendSkillPoint",
    "rpc:ModularPlayerCharacter_C.Client_SetAreaMaxHPBonusResult",
    // T27: P9-458 (bank and inventory).
    "rpc:ModularPlayerCharacter_C.BankaToBankaMoveClinet",
    "rpc:ModularPlayerCharacter_C.ClientBankaToInventory",
];

/// K368 (4): never sent, the official server answers a start with s2c 0x83.
const HELPER_START: &str = "rpc:CharacterHelperComponent_C.StartHelperClinet";
/// K368 (4): not in this build (removed from the client in build 2026-12-17).
/// The open research row K368 keeps on phase 9.
const ANTI_CHEAT: &str = "rpc:MMOPlayerController_C.AntiCheatMessageToClient";
/// The rows Phase 9 itself added or reopened (K383 groups, K384, K385 section F), by the commit that put
/// each in phase 9: no K363 or K383 carry, so [`the_k363_records_are_phase_nine_rows_and_not_never_sent`]
/// expects them by name, and a row moved into phase 9 any other way fails it.
const ADDED_IN_PHASE_NINE: [&str; 23] = [
    // b2e7075b4 (G6, K385 section F): the engine's streaming status at every join, reopened from phase 8.
    "rpc:MMOPlayerController_C.ClientFlushLevelStreaming",
    "rpc:MMOPlayerController_C.ClientUpdateMultipleLevelsStreamingStatus",
    // f917aa1c6 (G10, K384 (5)): the clan name change by guess.
    "socketio:clan.c2s.clan_name_change_item",
    // 2d9e1ce7a (G10, K384 (5)): the clan nation change, from phase 6 (K376), built by guess, and its price.
    "socketio:clan.c2s.nation_change",
    // de8cfe6c6 (G5, P9-342, P9-502): the clan boss window's records.
    "socketio:clan.s2c.clan_dungeon_reply",
    // f917aa1c6 (G10, K384 (5)).
    "socketio:clan.s2c.clan_name_change_price",
    // de8cfe6c6 (G5, P9-342).
    "socketio:clan.s2c.guild_boss_state",
    // 7375e780c (G4, P9-495): the lucky draw, spin and kingdom payloads.
    "socketio:clan.s2c.king_current",
    "socketio:clan.s2c.king_line",
    "socketio:clan.s2c.king_list",
    "socketio:clan.s2c.lucky_detail",
    "socketio:clan.s2c.lucky_joined_list",
    "socketio:clan.s2c.lucky_joined_news",
    "socketio:clan.s2c.lucky_line",
    "socketio:clan.s2c.lucky_list",
    "socketio:clan.s2c.lucky_participants",
    "socketio:clan.s2c.lucky_winners",
    // 2d9e1ce7a (G10, K384 (5)).
    "socketio:clan.s2c.nation_change_price",
    // 7375e780c (G4, P9-495).
    "socketio:clan.s2c.spin_balance",
    "socketio:clan.s2c.spin_games",
    "socketio:clan.s2c.spin_history",
    "socketio:clan.s2c.spin_line",
    "socketio:clan.s2c.spin_won",
];

const RUN_MONTAGE: &str = "rpc:ModularPlayerCharacter_C.multiCastRunMontage";
/// The note that closes [`HELPER_START`] in its `source`.
const K368_NEVER_SENT_NOTE: &str = "Owning phase 8 (K368: never_sent; the official recording of \
                                    2026-12-22 holds a running assistant";

/// The five records K371 moved from phase 8 to phase 9, each with the `impl` it keeps (the
/// not-offered answer of Phase 8 Task 21 to `/ReLoadMagic` stays until Phase 9 builds the reload) and
/// its direction.
const K371_MOVED: [(&str, ImplState, &str); 5] = [
    // P8-GMT-3: the type 6 skill table editor, built in Phase 9 (P9-464: the units of its columns).
    (
        "rpc:SocialSystemComponent_C.Server_UpdateSkillType6",
        ImplState::Implemented,
        "c2s",
    ),
    (
        "rpc:SocialSystemComponent_C.Client_UpdateSkillType6",
        ImplState::Implemented,
        "s2c",
    ),
    // P8-GMT-4: the class-to-class damage override, not offered (a full GM reads a line, like the other
    // buttons of `gm/not_offered.rs`; matrix audit M2); the official rule stays the RE row P9-465.
    (
        "rpc:SocialSystemComponent_C.Server_ChangeDamageOverrideByClassToClass",
        ImplState::Implemented,
        "c2s",
    ),
    // P8-GMT-5: `/ReLoadMagic` reloads the skill tables from the content database.
    // Built in Phase 9 (K371): the instances tell their clients after a reload.
    (
        "rpc:SocialSystemComponent_C.ReloadMagicClinet",
        ImplState::Implemented,
        "s2c",
    ),
    (
        "rpc:SocialSystemComponent_C.Server_SocialCommand_ReloadMagic",
        ImplState::Implemented,
        "c2s",
    ),
];

/// The carried records Phase 9 built (K368: the spy watch and the Z block of an unsolved captcha; P9-450: the
/// report passed on to the reported client, matrix-86 #18; K403 (1): the pawn twin of the check of the keys and
/// the two bank move records; K403 (2): the own stat and skill point values).
const BUILT_IN_PHASE_9: [&str; 8] = [
    "rpc:ModularPlayerCharacter_C.ClientSpyMod",
    "rpc:ModularPlayerCharacter_C.ClientZblock",
    "rpc:MMOPlayerController_C.ClientReceiveMacroReporting",
    // K403 (1): the pawn twin of the check of the keys and the two bank move records.
    "rpc:ModularPlayerCharacter_C.ClientRandomMacroCaptcha",
    "rpc:ModularPlayerCharacter_C.BankaToBankaMoveClinet",
    "rpc:ModularPlayerCharacter_C.ClientBankaToInventory",
    // K403 (2): sent after a stat or skill point change.
    "rpc:ModularPlayerCharacter_C.SendMyInfo",
    "rpc:ModularPlayerCharacter_C.SendSkillPoint",
];

/// The records of phase 9 (or moved on to phase 11 by K408) that carry `never_sent`.
fn never_sent_in_phase_nine(c: &Catalog) -> Vec<String> {
    let tcp = c.tcp.iter().flat_map(|o| {
        o.sub_opcodes
            .iter()
            .filter(|m| m.never_sent.is_some())
            .map(move |m| (format!("tcp:{:#04x}:{}", o.id, m.name), m.phase.or(o.phase)))
    });
    let rpcs = c
        .rpcs
        .iter()
        .filter(|r| r.never_sent.is_some())
        .map(|r| (format!("rpc:{}.{}", r.class, r.name), r.phase));
    tcp.chain(rpcs)
        .filter(|(id, phase)| before_k408(id, *phase) == Some(9))
        .map(|(id, _)| id)
        .collect()
}

#[test]
fn the_k363_records_are_phase_nine_rows_and_not_never_sent() {
    let (c, matrix) = committed();
    let listed: BTreeSet<String> = CARRIED.iter().map(|id| (*id).to_owned()).collect();
    // Vacuum guard: the plan's table names 39 records, each once; K368 closed two of them and K386 the seven
    // s2c 0x84 records (never_sent, back in phase 8); K398 (1) and K401 (4) closed 15 more and K403 (1)
    // `UpdateInventoryBanka` (never_sent, back in phase 8, matrix audit M2).
    assert_eq!(listed.len(), 14);
    for id in CARRIED {
        let row = matrix.rows.iter().find(|r| r.record.id == id);
        assert!(row.is_some(), "{id}: no such record");
        let Some(row) = row else { continue };
        // A row still open at the close of Phase 9 is in phase 11 with the K408 note.
        assert_eq!(before_k408(id, row.record.phase), Some(9), "{id}");
        let state = if BUILT_IN_PHASE_9.contains(&id) {
            ImplState::Implemented
        } else {
            ImplState::None
        };
        assert_eq!(row.record.impl_state, Some(state), "{id}");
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
    // The rows of phase 9, with those K408 moved on to phase 11 at its close.
    let phase_nine: BTreeSet<String> = matrix
        .rows
        .iter()
        .filter(|r| before_k408(&r.record.id, r.record.phase) == Some(9))
        .map(|r| r.record.id.clone())
        .collect();
    let mut want = listed.clone();
    want.insert(RUN_MONTAGE.to_owned());
    want.extend(K371_MOVED.iter().map(|(id, _, _)| (*id).to_owned()));
    // K383 (P9-533): the rows of Phases 6 to 8 that were open at their close, each with its note.
    let moved: BTreeSet<String> = sources(&c)
        .filter(|(_, s)| s.contains(K383_NOTE))
        .map(|(id, _)| id)
        .collect();
    // Vacuum guard: 30 of Phase 6, 60 of Phase 7, 44 of Phase 8, less the 13 K384 sent back to their phase as
    // never_sent (the zone chat copies and four loot or move messages), the two K386 sent back to phase 7
    // (the 0x84 team id and AI HP turn records) and the two K207 sent back to phase 7
    // (NPC_C.sendPlayerDeathMatchInitPacket, NPC_C.MulticatCommandModeStop), the two K403 (1) sent back
    // to phase 8 (ClinetMonsterLocation, a client-local call; Client_UpdateSkillCooldownReduceOrAdd, an empty
    // client stub), K398 (1) and (2) and K401 (4) sent 12 more back to their phase as never_sent, K403 (1)
    // `ClinetGuiInviteUI` back to phase 6 (matrix audit M2), the two spin board results K397 (6) sent back to
    // phase 7 and the three engine control messages K403 (1) sent back to phase 8 (NetGUIDAssign, GameSpecific,
    // DestructionInfo).
    assert_eq!(moved.len(), 97);
    want.extend(moved);
    // Phase 9 holds the carried rows and, by name, the rows it added or reopened itself.
    let missing: Vec<&String> = want.difference(&phase_nine).collect();
    assert_eq!(missing, [] as [&String; 0]);
    let added: Vec<&str> = phase_nine.difference(&want).map(String::as_str).collect();
    assert_eq!(added, ADDED_IN_PHASE_NINE);
    // A triage line that moved one of them to phase 8 stands for phase 9; any other line stands as
    // written.
    assert_eq!(carried_phase(&c, "tcp:0x79:login_push_tunnel_resume", 8), 9);
    assert_eq!(carried_phase(&c, "tcp:0x79:login_push_tunnel_resume", 4), 4);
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
        // `ReloadMagicClinet` was open at the close of Phase 9 (only its codec tested): K408 moved it on.
        assert_eq!(before_k408(id, row.record.phase), Some(9), "{id}");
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
        assert_eq!(
            before_k408(&r.record.id, r.record.phase),
            Some(9),
            "{}",
            r.record.id
        );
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

/// The records Phase 11 added itself, by the work that added each: new records of the protocol, never moved, so
/// they carry neither the [`K408_NOTE`] nor the [`K398_REOPEN_NOTE`]. A later addition is listed here by name.
const ADDED_IN_PHASE_ELEVEN: [&str; 16] = [
    // forum-character (6cb7f6e0d, F 20690, RE-3.1): the four answers of the skill bar profiles on the clan
    // socket's character-shortcuts, whose request is a K408 row.
    "socketio:clan.s2c.character_shortcuts_error",
    "socketio:clan.s2c.character_shortcuts_profiles",
    "socketio:clan.s2c.character_shortcuts_removed",
    "socketio:clan.s2c.character_shortcuts_saved",
    // BATCH17-B (K415 (3), RE A3 and af8fe7df3): the three answers of the stat presets on the same event.
    "socketio:clan.s2c.character_shortcuts_preset_removed",
    "socketio:clan.s2c.character_shortcuts_preset_saved",
    "socketio:clan.s2c.character_shortcuts_presets",
    // The login 2FA package (K414 (4), the A2 correction 7ea0a8f37): the game login's second step, `/security`.
    "http:security",
    // BATCH18-G: the Sevenfold gate window's requests on the clan socket (`event-action`: get_info, travel_request)
    // and the answer to get_info (RE 9ec40555f).
    "socketio:clan.c2s.event_action",
    "socketio:clan.s2c.sevenfold_gate_info",
    // BATCH19-H (P11-034): the Clan Bank log window's request and its two answers on the clan socket.
    "socketio:clan.c2s.clan_bank",
    "socketio:clan.s2c.clan_bank_info_reply",
    "socketio:clan.s2c.clan_bank_log_reply",
    // BATCH20-J (P11-104, RE ed81c7d1b): the castle tax window's request and its answer on the clan socket (`cdw`).
    "socketio:clan.c2s.castle_tax_window",
    "socketio:clan.s2c.castle_tax_window_reply",
    // BATCH21-L (RE c3ed68fb5): the portal gate's SpawnInit, which turns its FX on.
    "rpc:BP_PortalGate_C.SpawnInit",
];

/// What is wrong with the K408 move: a phase 11 row or unnamed message without the [`K408_NOTE`] (or, for a
/// record a recording reopened after the close of Phase 9, the [`K398_REOPEN_NOTE`]; or a record Phase 11
/// added, [`ADDED_IN_PHASE_ELEVEN`]), a record with the K408 note in another phase, and a row in phase 10
/// (the Linux port, which owns no record).
fn k408_offenders(c: &Catalog, matrix: &Matrix) -> Vec<String> {
    let noted: BTreeSet<String> = sources(c)
        .filter(|(_, s)| s.contains(K408_NOTE))
        .map(|(id, _)| id)
        .collect();
    let reopened: BTreeSet<String> = sources(c)
        .filter(|(_, s)| s.contains(K398_REOPEN_NOTE))
        .map(|(id, _)| id)
        .collect();
    let mut out = Vec::new();
    for row in &matrix.rows {
        let id = &row.record.id;
        match row.record.phase {
            Some(10) => out.push(format!("{id}: in phase 10")),
            Some(11)
                if !noted.contains(id)
                    && !reopened.contains(id)
                    && !ADDED_IN_PHASE_ELEVEN.contains(&id.as_str()) =>
            {
                out.push(format!("{id}: phase 11 without the note"));
            }
            Some(11) => {}
            phase if noted.contains(id) => out.push(format!("{id}: the note in phase {phase:?}")),
            _ => {}
        }
    }
    for u in c.matrix.iter().flat_map(|s| &s.unnamed) {
        if (u.phase == 11) != u.evidence.contains(K408_NOTE) {
            out.push(format!("{}: unnamed in phase {}", u.id, u.phase));
        }
    }
    out.sort();
    out
}

/// K408 (2): every row of phase 9 that was not implemented and tested at the close of Phase 9 is in phase 11
/// with the [`K408_NOTE`]; phase 9 is closed and holds no open row (the gate test checks every row of it).
#[test]
fn the_k408_records_are_the_open_phase_nine_rows_in_phase_eleven() {
    let (c, matrix) = committed();
    assert_eq!(c.matrix.as_ref().map(|s| s.closed_phase), Some(9));
    assert_eq!(k408_offenders(&c, &matrix), [] as [&str; 0]);
    // K398 (1) after the close of Phase 9: a record of a closed phase that a recording reopened stands in phase
    // 11 with the reopen note. Vacuum guard: the spectator location call the recordings of 2026-12-25 and
    // 2026-12-26 hold (P11 follow-ups) is one of them.
    let reopened: Vec<String> = sources(&c)
        .filter(|(_, s)| s.contains(K398_REOPEN_NOTE))
        .map(|(id, _)| id)
        .collect();
    assert!(
        reopened
            .iter()
            .any(|id| id == "rpc:MMOPlayerController_C.ServerSetSpectatorLocation"),
        "{reopened:?}"
    );
    for id in &reopened {
        assert_eq!(
            phase_of(&matrix, id),
            Some(RECORDING_LEFTOVERS_PHASE),
            "{id}"
        );
    }
    // Vacuum guard: every record Phase 11 added is a phase 11 row without the K408 or the reopen note.
    for id in ADDED_IN_PHASE_ELEVEN {
        assert_eq!(phase_of(&matrix, id), Some(11), "{id}");
        assert!(
            source_of(&c, id)
                .is_some_and(|s| !s.contains(K408_NOTE) && !s.contains(K398_REOPEN_NOTE)),
            "{id}: added, not moved or reopened"
        );
    }
    let moved: BTreeSet<String> = sources(&c)
        .filter(|(_, s)| s.contains(K408_NOTE))
        .map(|(id, _)| id)
        .collect();
    let of_kind = |prefix: &str| moved.iter().filter(|id| id.starts_with(prefix)).count();
    // Vacuum guard: K408 moved 25 records (3 TCP, 20 RPCs, no NMT, 2 Socket.IO events) and the two unnamed
    // TCP messages of K385; 18 of the records had come from Phases 6 to 8 with K383, 6 are K363 rows (K366)
    // and one is a K371 row (`ReloadMagicClinet`).
    assert_eq!(moved.len(), 25);
    assert_eq!(
        [
            of_kind("tcp:"),
            of_kind("rpc:"),
            of_kind("nmt:"),
            of_kind("socketio:")
        ],
        [3, 20, 0, 2]
    );
    let with = |note: &str| {
        moved
            .iter()
            .filter(|id| source_of(&c, id).is_some_and(|s| s.contains(note)))
            .count()
    };
    assert_eq!(
        [with(K383_NOTE), with(K366_NOTE), with(K371_NOTE)],
        [18, 6, 1]
    );
    let unnamed = c
        .matrix
        .iter()
        .flat_map(|s| &s.unnamed)
        .filter(|u| u.phase == 11)
        .count();
    assert_eq!(unnamed, 2);
    // Each counts with phase 9 for the tests of Phase 9 and before.
    for id in &moved {
        let row = matrix.rows.iter().find(|r| &r.record.id == id);
        assert!(
            row.is_some_and(|r| r.record.phase == Some(11)),
            "{id}: phase 11"
        );
        assert_eq!(before_k408(id, Some(11)), Some(9), "{id}");
    }
    // Phase 9 keeps its done rows: implemented and tested, or gone from the served build.
    let current = c.matrix.as_ref().and_then(|s| s.current.as_ref());
    let nine: Vec<_> = matrix
        .rows
        .iter()
        .filter(|r| r.record.phase == Some(9))
        .collect();
    assert!(!nine.is_empty());
    assert!(
        nine.iter().all(|r| r.is_done(current)),
        "{:?}",
        nine.iter()
            .filter(|r| !r.is_done(current))
            .map(|r| &r.record.id)
            .collect::<Vec<_>>()
    );
}

/// The red cases of the K408 move: a moved row put back in phase 9, a phase 11 row without the note and a row
/// in phase 10 (also a reopened one) are found; a moved row back in phase 9 no longer counts as a K408 row.
#[test]
fn a_k408_row_out_of_phase_eleven_or_without_its_note_is_found() {
    let (mut c, _) = committed();
    let who = "rpc:ModularPlayerCharacter_C.ChatWhoResponse";
    pawn_rpc(&mut c, "ChatWhoResponse").unwrap().phase = Some(9);
    assert_eq!(before_k408(who, Some(9)), Some(9));
    pawn_rpc(&mut c, "ClientSpyMod").unwrap().phase = Some(11);
    pawn_rpc(&mut c, "ClientZblock").unwrap().phase = Some(10);
    // A reopened record in phase 10, where `compare_catalog.py --reopen` put it before it knew K408.
    let spectator = "ServerSetSpectatorLocation";
    c.rpcs
        .iter_mut()
        .find(|r| r.class == "MMOPlayerController_C" && r.name == spectator)
        .unwrap()
        .phase = Some(10);
    let matrix = Matrix::new(&c, &TestEvidence::default());
    assert_eq!(
        k408_offenders(&c, &matrix),
        [
            "rpc:MMOPlayerController_C.ServerSetSpectatorLocation: in phase 10",
            "rpc:ModularPlayerCharacter_C.ChatWhoResponse: the note in phase Some(9)",
            "rpc:ModularPlayerCharacter_C.ClientSpyMod: phase 11 without the note",
            "rpc:ModularPlayerCharacter_C.ClientZblock: in phase 10",
        ]
    );
}
