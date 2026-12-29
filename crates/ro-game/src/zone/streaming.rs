//! The streaming sublevels of a level (Phase 5 Task 5c): what the client says about them and what it is
//! answered. Shape and order: `docs/phase-5/narun-tower.md` section 2, from the engine's source (UE
//! 5.8.2) and the client's level file.
//!
//! - **What the client loads.** Its level decides. Every sublevel of Narun Tower, the one level with
//!   any, is a `LevelStreamingAlwaysLoaded`: the client loads and shows all of them with the level, before
//!   it sends NMT_Join, and never unloads one. So a floor is there before a player can be put on it, at
//!   the login as at a floor gate.
//! - **What the server sends.** Nothing about a floor. `ClientUpdateLevelStreamingStatus` is never sent
//!   (K320): a level with `bUseClientSideLevelStreamingVolumes` (the tower has it set) leaves streaming to
//!   its client. At every join the official server still sends `ClientUpdateMultipleLevelsStreamingStatus`
//!   with an empty list and `ClientFlushLevelStreaming` (K385 section F corrects K320: 1 to 5 times in
//!   every recorded session, with `ClientEnableNetworkVoice`), and so does ours, on every level, the
//!   tower included (guessed: no recording enters the tower; `zone::udp_join`).
//! - **What the client says.** `ServerUpdateMultipleLevelsVisibility` once after the join, with every
//!   sublevel visible; `ServerUpdateLevelVisibility` for a later change. An entry with a request of the
//!   client is answered with `ClientAckUpdateLevelVisibility`, the request id repeated
//!   (`APlayerController::ServerUpdateLevelVisibility_Implementation`); the others get no answer.
//! - **What it changes.** Nothing: no field of the server keeps it. Who sees whom, where a player stands
//!   and which gate it may use follow the server's own positions, so a client that claims a level it does
//!   not have gains nothing by it.
//! - **World Partition cells.** Client 17.0.0 cooks six maps (Dorion, Lunaskar New, Protean New,
//!   Hagard New, Haddar New, Isle of Conquest; `docs/tools/level-data-17.0.0.md`) as World Partition
//!   levels and reports the cells it streams by their packages, `<level>/_Generated_/<cell>` (the trial
//!   server's wire log of 2026-12-23, `docs/data/tables/map_anvil.md`). A cell of the instance's own level
//!   is answered like a sublevel and changes nothing either.
//! - **A package that is neither a sublevel nor a cell of the level** is a violation and gets no answer.
//!   The engine closes the connection there; one line in the log is enough, because the claim has no
//!   effect.

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::{LevelVisibilityInfo, Name};

/// The most entries of one `ServerUpdateMultipleLevelsVisibility` (guessed, our bound). The client names
/// each package it shows once: Narun Tower has 20 sublevels, and the largest World Partition level of
/// client 17.0.0, Lunaskar New, 301 cells (`docs/tools/level-data-17.0.0.md` section 1), which a report
/// after the join may list all at once; the bound leaves room above that.
pub(crate) const MAX_VISIBILITY_ENTRIES: usize = 512;

/// Why a visibility message is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum VisibilityRefusal {
    /// More than [`MAX_VISIBILITY_ENTRIES`] entries.
    TooMany,
    /// An entry names a package that is no sublevel of the level.
    UnknownPackage,
}

impl VisibilityRefusal {
    /// The violation's detail.
    pub(crate) fn detail(self) -> &'static str {
        match self {
            Self::TooMany => "level visibility list too long",
            Self::UnknownPackage => "level visibility of a package the level does not stream",
        }
    }
}

/// The folder of a World Partition level's cell packages under the level's own package (client 17.0.0,
/// `docs/tools/ro-uexport.md` section 4d; the same folder as `level_actors::CELL_FOLDER`).
const CELL_FOLDER: &str = "/_Generated_/";

/// The answers to one visibility message about the level `level_path` with the sublevels `sublevels`,
/// in entry order. A message with one entry that is refused is refused whole.
pub(crate) fn answers(
    level_path: &str,
    sublevels: &[String],
    entries: &[LevelVisibilityInfo],
) -> Result<Vec<pc::ClientAckUpdateLevelVisibilityParams>, VisibilityRefusal> {
    if entries.len() > MAX_VISIBILITY_ENTRIES {
        return Err(VisibilityRefusal::TooMany);
    }
    if !entries
        .iter()
        .all(|e| is_streamed(level_path, sublevels, &e.package_name))
    {
        return Err(VisibilityRefusal::UnknownPackage);
    }
    Ok(entries
        .iter()
        .filter(|entry| entry.visibility_request_id.is_client_instigator)
        .map(|entry| pc::ClientAckUpdateLevelVisibilityParams {
            package_name: Some(entry.package_name.clone()),
            transaction_id: Some(entry.visibility_request_id),
            // The world does not use making-visible requests (the engine's default), so the engine
            // answers every request, also one to hide, with true.
            b_client_ack_can_make_visible: true,
        })
        .collect())
}

/// Whether `name` is one of the level's sublevels or one World Partition cell of the level itself:
/// `<level_path>/_Generated_/<cell>` with one non-empty cell name. Names compare without case, as the
/// engine's do; the number of a package name is 0.
fn is_streamed(level_path: &str, sublevels: &[String], name: &Name) -> bool {
    let Name::Text { name, number: 0 } = name else {
        return false;
    };
    name.to_text().is_ok_and(|text| {
        sublevels.iter().any(|p| p.eq_ignore_ascii_case(&text)) || is_cell_of(level_path, &text)
    })
}

/// Whether `package` is one cell package of the level `level_path`.
fn is_cell_of(level_path: &str, package: &str) -> bool {
    let prefix_len = level_path.len().saturating_add(CELL_FOLDER.len());
    let (Some(level), Some(folder), Some(cell)) = (
        package.get(..level_path.len()),
        package.get(level_path.len()..prefix_len),
        package.get(prefix_len..),
    ) else {
        return false;
    };
    !level_path.is_empty()
        && level.eq_ignore_ascii_case(level_path)
        && folder.eq_ignore_ascii_case(CELL_FOLDER)
        && !cell.is_empty()
        && !cell.contains('/')
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::FString;
    use ro_protocol::ue::{CookPackageName, LevelVisibilityTransactionId};

    const FLOOR: &str = "/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat1_P";
    const TOWER: &str = "/Game/Maps/NarunTower/L_NarunTower";

    fn sublevels() -> Vec<String> {
        vec![
            FLOOR.to_owned(),
            "/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat2_P".to_owned(),
        ]
    }

    fn package(name: &str, number: u32) -> Name {
        Name::Text {
            name: FString::new(name),
            number,
        }
    }

    fn entry(package_name: Name, request: Option<u32>) -> LevelVisibilityInfo {
        LevelVisibilityInfo {
            package_name,
            file_name: None,
            cook_package_name: CookPackageName::None,
            is_visible: request.is_none(),
            try_make_visible: false,
            visibility_request_id: LevelVisibilityTransactionId {
                is_client_instigator: request.is_some(),
                transaction_index: request.unwrap_or(0),
            },
        }
    }

    #[test]
    fn ack_repeats_the_request_id() {
        let list = [
            entry(package(FLOOR, 0), None),
            entry(package(FLOOR, 0), Some(7)),
        ];
        let acks = answers(TOWER, &sublevels(), &list).unwrap();
        assert_eq!(acks.len(), 1, "a report without a request gets no answer");
        assert_eq!(acks[0].package_name, Some(package(FLOOR, 0)));
        assert_eq!(
            acks[0].transaction_id,
            Some(LevelVisibilityTransactionId {
                is_client_instigator: true,
                transaction_index: 7,
            })
        );
        assert!(acks[0].b_client_ack_can_make_visible);
    }

    #[test]
    fn unknown_package_is_refused() {
        let known = entry(package(&FLOOR.to_ascii_lowercase(), 0), Some(1));
        assert_eq!(
            answers(TOWER, &sublevels(), std::slice::from_ref(&known))
                .unwrap()
                .len(),
            1
        );
        for unknown in [
            package("/Game/Maps/Dorion/L_Dorion", 0),
            package(FLOOR, 1),
            package("", 0),
            Name::Hardcoded(5),
        ] {
            let list = [known.clone(), entry(unknown.clone(), Some(2))];
            assert_eq!(
                answers(TOWER, &sublevels(), &list),
                Err(VisibilityRefusal::UnknownPackage),
                "{unknown:?}"
            );
        }
        // An ordinary level streams nothing, so it knows no package.
        assert_eq!(
            answers(TOWER, &[], &[known]),
            Err(VisibilityRefusal::UnknownPackage)
        );
    }

    /// B-2: client 17.0.0 cooks six maps (Dorion among them) as World Partition levels and reports
    /// the cells it streams, `<level>/_Generated_/<cell>`, observed on the trial server's wire log of
    /// 2026-12-23 (`docs/data/tables/map_anvil.md`). A cell of the instance's own level is answered like
    /// a sublevel; a cell of another level, or anything that is not one cell, stays a violation.
    #[test]
    fn a_cell_of_the_own_world_partition_level_is_answered() {
        const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
        const CELL: &str = "/Game/Maps/Dorion/L_Dorion/_Generated_/CQ9638SQU9EVWAMYF7597TGU7";
        let cells = [
            entry(package(CELL, 0), Some(4)),
            entry(package(&CELL.to_ascii_lowercase(), 0), None),
        ];
        let acks = answers(DORION, &[], &cells).unwrap();
        assert_eq!(acks.len(), 1, "vacuum guard: the request is answered");
        assert_eq!(acks[0].package_name, Some(package(CELL, 0)));
        for other in [
            "/Game/Maps/Lunaskar/L_Lunaskar/_Generated_/CQ9638SQU9EVWAMYF7597TGU7",
            "/Game/Maps/Dorion/L_Dorion2/_Generated_/CQ9638SQU9EVWAMYF7597TGU7",
            "/Game/Maps/Dorion/L_Dorion/_Generated_/",
            "/Game/Maps/Dorion/L_Dorion/_Generated_/CQ9638SQU9EVWAMYF7597TGU7/B",
            "/Game/Maps/Dorion/L_Dorion/CQ9638SQU9EVWAMYF7597TGU7",
            DORION,
        ] {
            assert_eq!(
                answers(DORION, &[], &[entry(package(other, 0), Some(5))]),
                Err(VisibilityRefusal::UnknownPackage),
                "{other}"
            );
        }
        // The number of a package name is 0 for a cell as for a sublevel.
        assert_eq!(
            answers(DORION, &[], &[entry(package(CELL, 1), Some(6))]),
            Err(VisibilityRefusal::UnknownPackage)
        );
        // A cell of the level is answered in a level that also has sublevels.
        assert_eq!(
            answers(
                DORION,
                &sublevels(),
                &[entry(package(FLOOR, 0), Some(1)), cells[0].clone()]
            )
            .unwrap()
            .len(),
            2
        );
    }

    /// A client of a World Partition level may report every cell it shows in one message after the
    /// join; the largest such level of build 2026-12-17, Lunaskar New, has 301 cells
    /// (`docs/tools/level-data-17.0.0.md` section 1). Such a report is no violation.
    #[test]
    fn the_bound_holds_every_cell_of_the_largest_world_partition_level() {
        const LUNASKAR: &str = "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew";
        let cells: Vec<LevelVisibilityInfo> = (0..301)
            .map(|i| entry(package(&format!("{LUNASKAR}/_Generated_/CELL{i}"), 0), None))
            .collect();
        assert_eq!(answers(LUNASKAR, &[], &cells), Ok(Vec::new()));
    }

    #[test]
    fn visibility_list_is_bounded() {
        let list = |n: usize| vec![entry(package(FLOOR, 0), Some(1)); n];
        assert_eq!(
            answers(TOWER, &sublevels(), &list(MAX_VISIBILITY_ENTRIES))
                .unwrap()
                .len(),
            MAX_VISIBILITY_ENTRIES
        );
        assert_eq!(
            answers(TOWER, &sublevels(), &list(MAX_VISIBILITY_ENTRIES + 1)),
            Err(VisibilityRefusal::TooMany)
        );
        assert_eq!(answers(TOWER, &sublevels(), &[]).unwrap(), Vec::new());
    }
}
