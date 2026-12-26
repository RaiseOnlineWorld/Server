//! Who holds the castle, as the game state of every zone shows it (Phase 7 Task 26: the holders in
//! `SocialGameState_C`). `CDWOptions.OwnerClanId` and `CDWOptions.OwnerClanAllianceID` are the castle's owner
//! and its alliance (verified, RE 7-05 and 7-18, `docs/phase-7/re-events.md`); 0 = nobody, the class default.
//! `m_iHearthOfCrystalOwnerClan` and its alliance show the same holder, of the castle's `Hearth of the Castle`
//! monument (inferred: RE P7-R2, `docs/phase-4/re-p7r2-hearth-of-crystal.md`).
//!
//! The owner is the row of the castle war in `game.event_state`, read at the boot of the event service. The
//! war itself is not wired yet (Task 23a), so nothing changes the owner while the server runs.
//!
//! `guessed`: the owner is shown also while its castle war is switched off (the castle keeps its owner between
//! two wars), and with two castle wars in the content the first one by its number that has an owner counts: the
//! client's game state has one castle.

use ro_db::CastleState;
use ro_util::ClanId;

/// The owner of the castle; the default is nobody.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct CastleOwner {
    /// The clan; `None` = nobody owns the castle.
    pub clan: Option<ClanId>,
    /// The owner's alliance; `None` = none.
    pub alliance: Option<i32>,
}

impl CastleOwner {
    /// The owner a stored row names; no row is nobody.
    pub fn of(state: Option<CastleState>) -> Self {
        state.map_or_else(Self::default, |state| Self {
            clan: state.owner,
            alliance: state.owner.and(state.alliance),
        })
    }

    /// Whether somebody owns the castle.
    pub fn is_owned(self) -> bool {
        self.clan.is_some()
    }

    /// `(OwnerClanId, OwnerClanAllianceID)` as the game state carries them: 0 = nobody.
    pub fn wire(self) -> (i32, i32) {
        (
            self.clan.map_or(0, |clan| clan.0),
            self.alliance.unwrap_or(0),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ro_util::Gold;

    fn state(owner: Option<i32>, alliance: Option<i32>) -> CastleState {
        CastleState {
            owner: owner.map(ClanId),
            alliance,
            balance: Gold(0),
        }
    }

    #[test]
    fn no_row_and_no_owner_are_nobody() {
        assert_eq!(CastleOwner::of(None), CastleOwner::default());
        assert_eq!(CastleOwner::of(None).wire(), (0, 0));
        let nobody = CastleOwner::of(Some(state(None, None)));
        assert!(!nobody.is_owned());
        assert_eq!(nobody.wire(), (0, 0));
    }

    #[test]
    fn the_owner_and_its_alliance_go_on_the_wire() {
        let owner = CastleOwner::of(Some(state(Some(41), Some(7))));
        assert!(owner.is_owned());
        assert_eq!(owner.wire(), (41, 7));
        assert_eq!(CastleOwner::of(Some(state(Some(41), None))).wire(), (41, 0));
    }

    /// An alliance left behind in a row without an owner belongs to nobody.
    #[test]
    fn an_alliance_without_an_owner_is_not_shown() {
        assert_eq!(CastleOwner::of(Some(state(None, Some(7)))).wire(), (0, 0));
    }
}
