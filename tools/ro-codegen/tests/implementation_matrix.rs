//! The protocol implementation matrix (user decision K112): the catalog keys `phase` and `impl`,
//! the coverage markers that fill the `tested` column, the generated document and the gate that
//! every phase acceptance checks.

#![allow(clippy::unwrap_used, reason = "test helpers outside #[test] functions")]

mod common;
// The row triage of the Phase 4 first wave (Phase 4 plan Task 6).
mod phase_four_triage;

use std::path::Path;

use common::{META, b, opcode, write};
use ro_codegen::generate::{MATRIX_DOC, generate_with};
use ro_codegen::matrix::{Matrix, TestEvidence, marker_ids};
use ro_codegen::{Catalog, Severity, ValidationError, load, validate};

#[path = "implementation_matrix/carried.rs"]
mod carried;
#[path = "implementation_matrix/k129.rs"]
mod k129;
#[path = "implementation_matrix/model.rs"]
mod model;
#[path = "implementation_matrix/phase_two.rs"]
mod phase_two;
#[path = "implementation_matrix/refusals.rs"]
mod refusals;
#[path = "implementation_matrix/triage.rs"]
mod triage;

/// The matrix settings with the given closed phase.
fn settings(closed: u8) -> String {
    format!("closed_phase = {closed}\n")
}

fn matrix_errors(c: &Catalog) -> Vec<String> {
    validate(c)
        .into_iter()
        .filter(|f| matches!(f, ValidationError::MatrixKey { .. }))
        .inspect(|f| assert_eq!(f.severity(), Severity::Error))
        .map(|f| f.to_string())
        .collect()
}

fn load_dir(dir: &Path) -> Catalog {
    load(dir, &b("x")).unwrap()
}

// ---------------------------------------------------------------- the committed catalog

fn root() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn committed() -> (Catalog, Matrix) {
    let c = load(&root().join("catalog"), &b("2026-12-04")).unwrap();
    let evidence = TestEvidence::scan(&root()).unwrap();
    let matrix = Matrix::new(&c, &evidence);
    (c, matrix)
}

#[test]
fn every_record_has_a_phase() {
    let (c, matrix) = committed();
    assert!(
        c.matrix.is_some(),
        "catalog/implementation-matrix.toml is missing"
    );
    // Vacuum guard: the matrix holds every message of the catalog (144 TCP, 848 RPCs, 21 NMT,
    // 8 HTTP, 23 Socket.IO at Task 39b).
    assert!(matrix.rows.len() > 1000, "{}", matrix.rows.len());
    assert_eq!(matrix.unassigned(), [] as [&str; 0]);
    assert_eq!(matrix_errors(&c), [] as [&str; 0]);
}

#[test]
fn closed_phase_records_are_implemented_and_tested() {
    let (c, matrix) = committed();
    let closed = c.matrix.as_ref().map_or(0, |s| s.closed_phase);
    assert!(closed >= 1, "phase 1 is closed (Task 39b)");
    let closed_rows: Vec<_> = matrix
        .rows
        .iter()
        .filter(|r| r.record.phase.is_some_and(|p| p <= closed))
        .collect();
    // Vacuum guard: the closed phases own rows on every carrier the phase 1 server speaks.
    assert!(closed_rows.len() > 50, "{}", closed_rows.len());
    for carrier in ["tcp:", "rpc:", "nmt:", "http:"] {
        assert!(
            closed_rows.iter().any(|r| r.record.id.starts_with(carrier)),
            "no closed {carrier} row"
        );
    }
    assert_eq!(
        matrix.open_in_closed_phases(),
        [] as [&str; 0],
        "rows of a closed phase that are not implemented and tested"
    );
    assert_eq!(
        matrix.unknown_markers,
        [] as [&str; 0],
        "markers that name no record"
    );
    assert_eq!(
        matrix.misplaced_markers,
        [] as [&str; 0],
        "markers that sit above no test that runs"
    );
    assert_eq!(matrix.duplicate_ids, [] as [&str; 0]);
}

// ---------------------------------------------------------------- phase 2 (Phase 2 plan Task 1)

/// The phase of the row `id`, as the phase that gave it its phase knew it: a row K408 moved to phase 11 at
/// the close of Phase 9 counts with phase 9 ([`before_k408`]), and a row K383 carried to phase 9 at the close
/// of Phases 6 to 8 with the phase its note names ([`before_k383`]).
fn phase_of(matrix: &Matrix, id: &str) -> Option<u8> {
    matrix
        .rows
        .iter()
        .find(|r| r.record.id == id)
        .and_then(|r| before_k383(id, before_k408(id, r.record.phase)))
}

/// The note appended to the `source` of each record K408 moved to phase 11 at the close of Phase 9 (every row
/// of phase 9 that was not implemented and tested then), and to the `evidence` of each such unnamed message.
/// Like the [`K383_NOTE`] it follows the legacy cut point " Owning phase ".
const K408_NOTE: &str = "Owning phase 11 (K408: moved from phase 9, open at its close)";

/// `phase`, or 9 for a record K408 moved to phase 11 that is still there: the tests of Phase 9 and of the
/// phases before it keep checking the phase they gave.
fn before_k408(id: &str, phase: Option<u8>) -> Option<u8> {
    static MOVED: std::sync::OnceLock<std::collections::BTreeSet<String>> =
        std::sync::OnceLock::new();
    let moved = MOVED.get_or_init(|| {
        let (c, _) = committed();
        sources(&c)
            .filter(|(_, source)| source.contains(K408_NOTE))
            .map(|(id, _)| id)
            .collect()
    });
    if phase == Some(11) && moved.contains(id) {
        Some(9)
    } else {
        phase
    }
}

/// The start of the note appended to the `source` of each record K383 carried to phase 9 (P9-533): every
/// row of Phases 6, 7 and 8 that was not implemented and tested at their close; the old phase follows it.
/// It follows the legacy cut point " Owning phase ", like the [`K366_NOTE`].
const K383_NOTE: &str = "K383: moved from phase ";

/// `phase`, or for a record K383 carried to phase 9 the phase it had before: the tests of the earlier
/// triages and decisions keep checking the phase they gave.
fn before_k383(id: &str, phase: Option<u8>) -> Option<u8> {
    static MOVED: std::sync::OnceLock<std::collections::BTreeMap<String, u8>> =
        std::sync::OnceLock::new();
    let moved = MOVED.get_or_init(|| {
        let (c, _) = committed();
        sources(&c)
            .filter_map(|(id, source)| {
                let at = source.find(K383_NOTE)? + K383_NOTE.len();
                let digit = source.get(at..)?.chars().next()?.to_digit(10)?;
                Some((id, u8::try_from(digit).ok()?))
            })
            .collect()
    });
    moved.get(id).copied().or(phase)
}

/// The matrix id of every TCP, RPC, NMT, Socket.IO and HTTP record with its `source`.
fn sources(c: &Catalog) -> impl Iterator<Item = (String, &str)> {
    let tcp = c.tcp.iter().flat_map(|o| {
        o.sub_opcodes.iter().map(move |m| {
            (
                format!("tcp:{:#04x}:{}", o.id, m.name),
                m.meta.source.as_str(),
            )
        })
    });
    let rpcs = c.rpcs.iter().map(|r| {
        (
            format!("rpc:{}.{}", r.class, r.name),
            r.meta.source.as_str(),
        )
    });
    let nmt = c
        .nmt
        .iter()
        .map(|n| (format!("nmt:{}", n.name), n.meta.source.as_str()));
    let sio = c.socketio_events.iter().map(|e| {
        let key = format!("{}.{}.{}", e.service.as_str(), e.direction.as_str(), e.name);
        (format!("socketio:{key}"), e.meta.source.as_str())
    });
    // An HTTP endpoint carries none of the move notes; it is here for the records Phase 11 added (`http:security`).
    let http = c
        .endpoints
        .iter()
        .map(|e| (format!("http:{}", e.name), e.meta.source.as_str()));
    tcp.chain(rpcs).chain(nmt).chain(sio).chain(http)
}

/// The `source` of the record with the matrix id `id`.
fn source_of<'c>(c: &'c Catalog, id: &str) -> Option<&'c str> {
    sources(c)
        .find(|(rid, _)| rid == id)
        .map(|(_, source)| source)
}

// ---------------------------------------------------------------- the K363 rows carried to phase 9

/// The note appended to the `source` of each phase 8 server record that K363 carried on to phase 9
/// (K366 (5); the list: `docs/superpowers/plans/2026-12-22-phase-8-hardening.md`, "Carried to
/// Phase 9"). It follows the legacy cut point " Owning phase ", so the rerun comparison never sees
/// it and `hand-edits.txt` needs no entry.
const K366_NOTE: &str = "Owning phase 9 (K363, K366: not never_sent; to be researched and built)";

/// The note of the phase 8 record that K368 (4) found gone from the client of build 2026-12-17
/// (`multiCastRunMontage`): it was a K363 row, and the matrix closes no row for being absent from the
/// served build, so it stays in phase 9.
const K368_GONE_NOTE: &str =
    "Owning phase 9 (K368: removed from the client in build 2026-12-17; not in this build)";

/// The start of the note appended to the `source` of each phase 8 GM record that K371 moved to phase 9
/// (`Server_UpdateSkillType6` and its answer, `Server_ChangeDamageOverrideByClassToClass`, and the two
/// `/ReLoadMagic` calls); the reason of each record follows it. Like the [`K366_NOTE`] it follows the
/// legacy cut point " Owning phase ", so `hand-edits.txt` needs no entry.
const K371_NOTE: &str = "Owning phase 9 (K371: ";

/// The note of a phase 8 never_sent row that K385 section F reopened in phase 9 because the official
/// recordings show it sent (docs/phase-9/re-k385-section-f-reopens.md).
const K385_REOPEN_NOTE: &str =
    "K385 section F (2026-12-27, docs/phase-9/re-k385-section-f-reopens.md)";

/// The note `tools/capture-inventory/compare_catalog.py --reopen` appends to the `source` of a never_sent or
/// refused record that a recording holds (K398 (1)). After the close of Phase 9 such a record of a closed phase
/// stands in phase 11, the phase of the recording leftovers (K408; phase 10 is the Linux port and owns no
/// record). It follows the legacy cut point " Owning phase ", so `hand-edits.txt` needs no entry.
const K398_REOPEN_NOTE: &str = "Reopened by compare_catalog.py --reopen (K398 (1))";

/// The phase of the recording leftovers (K408), where a record a recording reopened stands.
const RECORDING_LEFTOVERS_PHASE: u8 = 11;

/// The phase that a triage line moving `id` to `to` stands for now: a record a recording reopened (the
/// [`K398_REOPEN_NOTE`]) is a phase 11 row; a phase 8 row that K363 carried on (the [`K366_NOTE`] in its
/// `source`), that K368 left there (the [`K368_GONE_NOTE`]) or that K371 moved (the [`K371_NOTE`]) is a
/// phase 9 row; every other move stands as written.
fn carried_phase(c: &Catalog, id: &str, to: u8) -> u8 {
    if source_of(c, id).is_some_and(|s| s.contains(K398_REOPEN_NOTE)) {
        RECORDING_LEFTOVERS_PHASE
    } else if to == 8
        && source_of(c, id).is_some_and(|s| {
            s.contains(K366_NOTE)
                || s.contains(K368_GONE_NOTE)
                || s.contains(K371_NOTE)
                || s.contains(K385_REOPEN_NOTE)
        })
    {
        9
    } else {
        to
    }
}

/// The K112 rows of the Phase 2 plan ("K112 matrix rows Phase 2 owns") that exist in the catalog,
/// with the RE verdict that may reassign a conditional row (`None`: unconditional). Rows the plan
/// names that are not catalog records yet (the c2s 0x05/0x03 gate request, the s2c `chatMessage`
/// and `pmBlock` events, the GM `Get*` reply RPCs) are created by Tasks 15 and 16 with
/// `phase = 2`. The plan's extensions of Phase 1 records are in [`PHASE_ONE_ROWS_EXTENDED_IN_PHASE_TWO`].
/// At Task 1 the R-01, R-04 and R-05 verdicts were open; Task 35 (K121 U-1, docs/phase-2/row-triage.md)
/// moved every listed row that Phase 2 does not fully implement, with the verdict or `K121 U-1` in its
/// `source` (the second element), and `every_phase_two_row_is_triaged` checks all Phase 2 rows. K136
/// moved the last unimplemented rows at the Phase 2 acceptance (Task 34), among them the GM notice
/// candidate `chat_gm_message_28`.
const PHASE_TWO_ROWS: &[(&str, Option<&str>)] = &[
    // TCP
    ("tcp:0x03:actor_spawn_compact_remote_list", None),
    ("tcp:0x02:position_set_facing_yaw", Some("R-04")),
    ("tcp:0x02:position_smoothsync_broadcast", None),
    ("tcp:0x05:actor_init_transform", None),
    ("tcp:0x05:town_return_request", None),
    ("tcp:0x03:actor_self_setup_complete", Some("K121 U-1")),
    ("tcp:0x24:actor_max_walk_speed_set", None),
    ("tcp:0x38:town_teleport_reject", None),
    ("tcp:0x29:equip_item_visual_multicast", None),
    ("tcp:0x27:chat_say_send", Some("K121 U-1")),
    ("tcp:0x27:chat_yell_send", Some("K121 U-1")),
    ("tcp:0x27:chat_general_send", Some("K121 U-1")),
    ("tcp:0x27:chat_clan_send", Some("K121 U-1")),
    ("tcp:0x27:chat_private_send", Some("K121 U-1")),
    ("tcp:0x27:chat_say_receive", Some("K121 U-1")),
    ("tcp:0x27:chat_yell_receive", Some("K121 U-1")),
    ("tcp:0x27:chat_general_receive", Some("K121 U-1")),
    ("tcp:0x27:chat_clan_receive", Some("K121 U-1")),
    ("tcp:0x27:chat_private_receive", Some("K121 U-1")),
    ("tcp:0x27:chat_gm_message_27", Some("K121 U-1")),
    ("tcp:0x27:chat_gm_message_28", Some("K136")),
    ("tcp:0x36:game_loading_screen", Some("R-05")),
    ("tcp:0x17:client_mode_flag_toggle", Some("R-05")),
    // UDP RPCs
    ("rpc:MMOPlayerState_C.TeleportUserSucces", None),
    (
        "rpc:MMOPlayerController_C.ClinetTravelZone",
        Some("K121 U-1"),
    ),
    (
        "rpc:MMOPlayerController_C.ClientCancelPendingMapChange",
        Some("R-05"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.TeleportFinishServer",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.Client_GateTeleportCostError",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.Client_TeleportBlockStatusRep",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.serverSetMovementMode",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.multiCastSetMovementMode",
        Some("K121 U-1"),
    ),
    ("rpc:ModularPlayerCharacter_C.ServerMove", Some("K121 U-1")),
    (
        "rpc:ModularPlayerCharacter_C.ServerMoveDual",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ServerMoveDualHybridRootMotion",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ServerMoveDualNoBase",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ServerMoveNoBase",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ServerMoveOld",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ServerMovePacked",
        Some("K121 U-1"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientAdjustPosition",
        Some("R-04"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionPosition",
        Some("R-04"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientAdjustRootMotionSourcePosition",
        Some("R-04"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientVeryShortAdjustPosition",
        Some("R-04"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientAckGoodMove",
        Some("R-04"),
    ),
    (
        "rpc:ModularPlayerCharacter_C.ClientMoveResponsePacked",
        Some("R-04"),
    ),
    ("rpc:ModularPlayerCharacter_C.ServerSaveShortCut", None),
    (
        "rpc:ModularPlayerCharacter_C.ChatWhoResponse",
        Some("K121 U-1"),
    ),
    ("rpc:CharacterHelperComponent_C.TownForce", Some("K121 U-1")),
    (
        "rpc:SocialSystemComponent_C.Server_JoinChannelID",
        Some("K121 U-1"),
    ),
    ("rpc:SocialSystemComponent_C.Server_GmTeleport", None),
    (
        "rpc:SocialSystemComponent_C.Server_GmUpdateUserPositionByValue",
        None,
    ),
    ("rpc:SocialSystemComponent_C.Server_GmNotice", None),
    ("rpc:SocialSystemComponent_C.Server_GmNoticeGlobal", None),
    (
        "rpc:SocialSystemComponent_C.Server_GmDisconnectPlayer",
        None,
    ),
    (
        "rpc:SocialSystemComponent_C.Server_GmGetUserInfo",
        Some("K121 U-1"),
    ),
    ("rpc:SocialSystemComponent_C.ReportPMChat", Some("K121 U-1")),
    ("rpc:ChatArea_Base_C.ReloadZoneClinet", Some("K121 U-1")),
    ("rpc:ChatAreaMaradon_C.ReloadZoneClinet", Some("K121 U-1")),
    // NMT
    ("nmt:DestructionInfo", Some("R-01")),
    // Socket.IO
    ("socketio:chat_auction.c2s.client_registration", None),
    ("socketio:chat_auction.c2s.chat_message", None),
];

/// The RPC `name` of `ModularPlayerCharacter_C`.
fn pawn_rpc<'c>(c: &'c mut Catalog, name: &str) -> Option<&'c mut ro_codegen::model::Rpc> {
    c.rpcs
        .iter_mut()
        .find(|r| r.class == "ModularPlayerCharacter_C" && r.name == name)
}

// ---------------------------------------------------------------- row triage (Phase 2 plan Task 35)

/// One line of `docs/phase-2/row-triage.md`.
#[derive(Debug, PartialEq)]
enum Triage {
    /// Kept in Phase 2; the owning task ("Task 22").
    Kept(String),
    /// Moved to this phase.
    Moved(u8),
}

/// The rows of `docs/phase-2/row-triage.md`: a table line whose first cell is a record id in backticks,
/// then `kept` and the owning task, or `moved` and `phase P`; in file order.
fn triage_rows(text: &str) -> Vec<(String, Triage)> {
    text.lines()
        .filter_map(|line| {
            let cells: Vec<&str> = line.split('|').map(str::trim).collect();
            let id = cells.get(1)?.strip_prefix('`')?.strip_suffix('`')?;
            let outcome = match (*cells.get(2)?, *cells.get(3)?) {
                ("kept", owner) => Triage::Kept(owner.to_owned()),
                ("moved", phase) => Triage::Moved(phase.strip_prefix("phase ")?.parse().ok()?),
                _ => return None,
            };
            Some((id.to_owned(), outcome))
        })
        .collect()
}

// ---------------------------------------------------------------- row triage (Phase 3 plan Task 8)

/// The triage document of Phase 3 (plan Task 8).
const PHASE_THREE_TRIAGE: &str = "docs/phase-3/row-triage.md";

/// The start of the note a Phase 3 task appends to the `source` of a row it moves to `phase`. The
/// note follows the legacy cut point " Owning phase ", so the rerun comparison never sees it and
/// `hand-edits.txt` needs no entry.
fn phase_three_move_note(phase: u8) -> String {
    format!("Owning phase {phase} {PHASE_THREE_NOTE_MARK}")
}

/// What every such note carries, whatever its phase and its task.
const PHASE_THREE_NOTE_MARK: &str = "(K121 U-1, Phase 3 Task ";
