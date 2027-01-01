//! The login sessions World ends against the player's will (Phase 8 Task 19): a kick, a changed password
//! (Task 12), a GM's key from another address (K309 (6)), a ban found at the zone login. World announces each
//! one on a broadcast channel without waiting ([`super::WorldHandle::subscribe_session_ends`]); the server
//! wiring hands it to the side services, which close every Socket.IO connection bound to the session's
//! character (`ro-social`, R-ARCH-5: ro-social knows no game crate).
//!
//! A kick (`LeaveReason::Kicked`) reaches World as `LeaveNote::Kicked`, sent by the instance in the
//! apply phase that removes the player: before its leave report, which waits for the final save, and before
//! the replicate phase of the same tick closes the zone TCP connection and the endpoint forgets the UDP link.
//! So the order of the requests is: the instance ends the player as a normal leave, World ends the session
//! and announces it, the zone links close. The side services close the sockets when the announcement
//! reaches them, on their own tasks.

use ro_db::CharacterRepo;
use ro_util::{AccountId, CharacterId};

use super::{AdmissionId, World};

/// A login session World ended against the player's will.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SessionEnded {
    /// The account whose session ended.
    pub account: AccountId,
    /// The character the session played or had selected: its side-service sockets are bound to it.
    pub character: CharacterId,
    /// Why, for the log (`kicked`, `its password was changed`, ...).
    pub cause: &'static str,
}

/// The cause of a kick's session end.
pub(super) const KICKED: &str = "kicked";

impl<C: CharacterRepo + 'static> World<C> {
    /// The instance kicked the player of `admission` ([`super::LeaveNote::Kicked`]): the login session the
    /// stay was admitted with ends, with its tickets and a zone login of it in progress, and is announced.
    /// A newer login of the account (it replaced the stay's session) keeps its own; a note of an admission
    /// that already ended changes nothing. The player itself left its instance already: no leave is sent.
    pub(super) fn on_kicked(&mut self, character: CharacterId, admission: AdmissionId) {
        let _ = self.maintain();
        let stay = self
            .in_game
            .iter()
            .find(|(_, p)| p.character == character && p.admission == admission)
            .map(|(account, p)| (*account, p.session.clone()));
        let Some((account, session)) = stay else {
            tracing::debug!(
                character_id = character.0,
                admission = admission.get(),
                "kick of an admission that already ended"
            );
            return;
        };
        // K368 (1): a duplicate-kick login (`LoginType=3`) of the stay's own session asked for this end; that
        // login goes on with the session, so it is kept as a newer login's would be.
        let asked_by_its_own_login = self.account_kicks.asked_for(account, admission)
            && self
                .joining
                .get(&account)
                .is_some_and(|joining| joining.session == session);
        if self.sessions.key_of(account) != Some(&session) || asked_by_its_own_login {
            if self.account_kicks.asked_for(account, admission) {
                // K365: the newer login asked for this end (`kick_account.rs`). Its session stays; the stay's
                // side-service sockets close.
                self.announce_session_end(SessionEnded {
                    account,
                    character,
                    cause: super::kick_account::KICKED_BY_LOGIN,
                });
                return;
            }
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                admission = admission.get(),
                "kicked; the account logged in again since, its newer session stays"
            );
            return;
        }
        self.end_session_of(account, KICKED);
    }

    /// Ends the login session of `account`, its tickets, its credentials and a zone login in progress, and
    /// announces the end for the session's character, if it has one ([`SessionEnded`]). The player in the game
    /// is not touched: [`Self::end_account`] also drops it.
    pub(super) fn end_session_of(&mut self, account: AccountId, cause: &'static str) {
        let character = self.character_of_account(account);
        if let Some(key) = self.sessions.key_of(account).cloned() {
            self.sessions.close(&key);
            self.tickets.remove(&key);
            tracing::info!(session = %key, account_id = account.0, cause, "session ended");
        }
        // A login of the account that waits for its 2FA code is never opened after this end (r2-gm-auth-1).
        let held = self.sessions.drop_held_of(account);
        if held > 0 {
            tracing::info!(account_id = account.0, held, cause, "held sessions ended");
        }
        self.teleport_hashes.remove_account(account);
        self.guid_hashes.remove_account(account);
        if let Some(joining) = self.joining.remove(&account) {
            let _ = joining.reply.send(Err(super::WorldError::Replaced));
        }
        if let Some(character) = character {
            self.announce_session_end(SessionEnded {
                account,
                character,
                cause,
            });
        }
    }

    /// The character of `account` as its session knows it: in the game, being admitted, or named by the
    /// ticket of its session.
    pub(super) fn character_of_account(&self, account: AccountId) -> Option<CharacterId> {
        let now = self.clock.now();
        self.in_game
            .get(&account)
            .map(|p| p.character)
            .or_else(|| self.joining.get(&account).map(|j| j.ticket.character))
            .or_else(|| {
                let key = self.sessions.key_of(account)?;
                self.tickets.peek(key, now).map(|t| t.character)
            })
    }

    /// Announces `end` to the subscribers (none is not an error).
    pub(super) fn announce_session_end(&self, end: SessionEnded) {
        let receivers = self.session_ends.send(end).unwrap_or(0);
        tracing::info!(
            account_id = end.account.0,
            character_id = end.character.0,
            cause = end.cause,
            receivers,
            "session end announced: the side services close its sockets"
        );
    }
}
