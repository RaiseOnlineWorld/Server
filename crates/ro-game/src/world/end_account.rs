//! The end of everything an account holds in World: its password was changed, so whoever logged in with
//! the old one is out (Phase 8 Task 12); or its GM session key came from another address than its login
//! (K309 (6), `session_home.rs`); or its clan moved to the other nation (K391 (2), K423 (6)).

use ro_db::CharacterRepo;
use ro_util::AccountId;

use super::World;

impl<C: CharacterRepo + 'static> World<C> {
    /// Ends the login session of `account`, its tickets and a zone login in progress, and tells the
    /// instance its player is in to drop it: it leaves with its final save, as when a newer login
    /// replaces it. The end is announced, so the side services close the session's sockets (Phase 8
    /// Task 19, [`super::SessionEnded`]). `cause` names why, for the log.
    pub(super) fn end_account(&mut self, account: AccountId, cause: &'static str) {
        self.end_session_of(account, cause);
        self.drop_old_player(account);
    }

    /// [`Self::end_account`] because the clan of the account's character moved to the other nation (K391 (2)): its
    /// player leaves with its final save in Dorion when it stands on a map of the nation left (K423 (6)).
    pub(super) fn end_account_after_clan_nation_change(&mut self, account: AccountId) {
        self.end_session_of(account, "its clan moved to the other nation");
        self.drop_player_after_clan_nation_change(account);
    }
}
