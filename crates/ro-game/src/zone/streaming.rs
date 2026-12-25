//! The streaming sublevels of a level (Phase 5 Task 5c): what the client says about them and what it is
//! answered. Shape and order: `docs/phase-5/narun-tower.md` section 2, from the engine's source (UE
//! 5.8.2) and the client's level file.
//!
//! - **What the client loads.** Its level decides. Every sublevel of Narun Tower, the one level with
//!   any, is a `LevelStreamingAlwaysLoaded`: the client loads and shows all of them with the level, before
//!   it sends NMT_Join, and never unloads one. So a floor is there before a player can be put on it, at
//!   the login as at a floor gate.
//! - **What the server sends.** Nothing about a floor. `ClientUpdateLevelStreamingStatus`,
//!   `ClientUpdateMultipleLevelsStreamingStatus` and `ClientFlushLevelStreaming` are never sent: a level
//!   with `bUseClientSideLevelStreamingVolumes` (the tower has it set) leaves streaming to its client
//!   (`AGameModeBase::ReplicateStreamingStatus` returns at once).
//! - **What the client says.** `ServerUpdateMultipleLevelsVisibility` once after the join, with every
//!   sublevel visible; `ServerUpdateLevelVisibility` for a later change. An entry with a request of the
//!   client is answered with `ClientAckUpdateLevelVisibility`, the request id repeated
//!   (`APlayerController::ServerUpdateLevelVisibility_Implementation`); the others get no answer.
//! - **What it changes.** Nothing: no field of the server keeps it. Who sees whom, where a player stands
//!   and which gate it may use follow the server's own positions, so a client that claims a level it does
//!   not have gains nothing by it.
//! - **A package that is no sublevel of the level** is a violation and gets no answer. The engine closes
//!   the connection there; one line in the log is enough, because the claim has no effect.

use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::{LevelVisibilityInfo, Name};

/// The most entries of one `ServerUpdateMultipleLevelsVisibility` (guessed, our bound: the client names
/// each sublevel once, and the tower has 20).
pub(crate) const MAX_VISIBILITY_ENTRIES: usize = 64;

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

/// The answers to one visibility message about the sublevels `sublevels` of the level, in entry order.
/// A message with one entry that is refused is refused whole.
pub(crate) fn answers(
    sublevels: &[String],
    entries: &[LevelVisibilityInfo],
) -> Result<Vec<pc::ClientAckUpdateLevelVisibilityParams>, VisibilityRefusal> {
    if entries.len() > MAX_VISIBILITY_ENTRIES {
        return Err(VisibilityRefusal::TooMany);
    }
    if !entries
        .iter()
        .all(|e| is_one_of(sublevels, &e.package_name))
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

/// Whether `name` is one of the packages. Names compare without case, as the engine's do; the number
/// of a package name is 0.
fn is_one_of(packages: &[String], name: &Name) -> bool {
    let Name::Text { name, number: 0 } = name else {
        return false;
    };
    name.to_text()
        .is_ok_and(|text| packages.iter().any(|p| p.eq_ignore_ascii_case(&text)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_protocol::FString;
    use ro_protocol::ue::{CookPackageName, LevelVisibilityTransactionId};

    const FLOOR: &str = "/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat1_P";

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
        let acks = answers(&sublevels(), &list).unwrap();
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
            answers(&sublevels(), std::slice::from_ref(&known))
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
                answers(&sublevels(), &list),
                Err(VisibilityRefusal::UnknownPackage),
                "{unknown:?}"
            );
        }
        // An ordinary level streams nothing, so it knows no package.
        assert_eq!(
            answers(&[], &[known]),
            Err(VisibilityRefusal::UnknownPackage)
        );
    }

    #[test]
    fn visibility_list_is_bounded() {
        let list = |n: usize| vec![entry(package(FLOOR, 0), Some(1)); n];
        assert_eq!(answers(&sublevels(), &list(64)).unwrap().len(), 64);
        assert_eq!(
            answers(&sublevels(), &list(65)),
            Err(VisibilityRefusal::TooMany)
        );
        assert_eq!(answers(&sublevels(), &[]).unwrap(), Vec::new());
    }
}
