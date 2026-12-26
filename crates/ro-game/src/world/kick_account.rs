//! One account, one character in the game (K365, `docs/phase-8/one-character.md`): when an account logs in
//! while one of its characters is still in the game, the login screen asks whether to disconnect it, and on
//! yes the old stay is kicked before the login goes on. The yes is the duplicate-kick zone login
//! (`LoginType=3`, K368 (1), `docs/phase-9/re-k368-logintype-kick-url-native.md`): `join.rs` calls
//! [`World::kick_account_character`] for it once its credential passed. The server answer that opens the
//! question, the one that fires the client's `OnKickSuccess` and what the kicked client receives are open
//! (question P8-ONECHAR-1).
//!
//! [`World::kick_account_character`] ends the account's stay through the kick path of Phase 8 Task 19: the
//! instance removes the player with `LeaveReason::Kicked` (its zone TCP and UDP links close), tells World
//! with `LeaveNote::Kicked` (the stay's login session ends and its side-service sockets close, `session_end.rs`)
//! and reports the leave once the final save has ended. The request is answered at that report, so the
//! caller's login that waits behind the handover barrier finds the account free.
//!
//! The question comes after the account's newer `/login`, which replaced the stay's session at once
//! (`select.rs`, `World::open_session`). A kick the account asked for therefore also closes the stay's
//! side-service sockets when the stay's session is no longer the account's: the newer session itself stays.

use ro_db::CharacterRepo;
use ro_util::{AccountId, CharacterId};
use std::collections::HashMap;
use tokio::sync::oneshot;

use super::session_end::SessionEnded;
use super::{AdmissionId, World, WorldError};
use crate::instance::{InstanceInput, LeaveReason};

/// Where the answer of a kick by account goes: the kicked character once its leave is through World,
/// `None` when the account had no character in the game.
pub(super) type KickReply = oneshot::Sender<Result<Option<CharacterId>, WorldError>>;

/// The cause of the session end of a stay its account's newer login kicked.
pub(super) const KICKED_BY_LOGIN: &str = "kicked by a newer login of its account";

/// The kicks by account that wait for their stay's leave report, by account.
#[derive(Debug, Default)]
pub(super) struct AccountKicks {
    waiting: HashMap<AccountId, AccountKick>,
}

/// One stay an account asked to end, with every caller that waits for it.
#[derive(Debug)]
struct AccountKick {
    admission: AdmissionId,
    replies: Vec<KickReply>,
}

impl AccountKicks {
    /// Whether the account asked for the end of its stay `admission`.
    pub(super) fn asked_for(&self, account: AccountId, admission: AdmissionId) -> bool {
        self.waiting
            .get(&account)
            .is_some_and(|kick| kick.admission == admission)
    }

    /// Notes `reply` as waiting for the leave of the stay `admission`. A kick that waited for an older stay
    /// of the account (it cannot be in the game any more: World keeps one per account) is answered with
    /// `character` too, so no caller waits for ever.
    fn wait(
        &mut self,
        account: AccountId,
        admission: AdmissionId,
        character: CharacterId,
        reply: KickReply,
    ) {
        let kick = self.waiting.entry(account).or_insert_with(|| AccountKick {
            admission,
            replies: Vec::new(),
        });
        if kick.admission != admission {
            for older in kick.replies.drain(..) {
                let _ = older.send(Ok(Some(character)));
            }
            kick.admission = admission;
        }
        kick.replies.push(reply);
    }

    /// The stay `admission` of `account` left with `character`: its waiting callers are answered.
    pub(super) fn left(
        &mut self,
        account: AccountId,
        admission: AdmissionId,
        character: CharacterId,
    ) {
        if !self.asked_for(account, admission) {
            return;
        }
        if let Some(kick) = self.waiting.remove(&account) {
            for reply in kick.replies {
                // A caller that stopped waiting is not an error.
                let _ = reply.send(Ok(Some(character)));
            }
        }
    }
}

impl<C: CharacterRepo + 'static> World<C> {
    /// Ends the stay of `account`'s character in the game through the kick path and answers with the
    /// character once its leave (with the final save) is through World; answers `None` at once, touching
    /// nothing, when the account has no character in the game. A zone login of the account that waits at the
    /// handover barrier goes on after the leave, as after any leave.
    pub(super) fn kick_account_character(&mut self, account: AccountId, reply: KickReply) {
        let Some(player) = self.in_game.get(&account) else {
            let _ = reply.send(Ok(None));
            return;
        };
        let (character, admission, instance) =
            (player.character, player.admission, player.instance);
        self.account_kicks
            .wait(account, admission, character, reply);
        let Some(registered) = self.registry.get(instance) else {
            // The instance has ended: its shutdown reports the leave, which answers the kick. Its links are
            // gone with it; the side-service sockets close now.
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                instance_id = instance.0,
                "kick by account: the stay's instance has ended; waiting for its final save"
            );
            self.announce_session_end(SessionEnded {
                account,
                character,
                cause: KICKED_BY_LOGIN,
            });
            return;
        };
        let tx = registered.handle.tx.clone();
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            instance_id = instance.0,
            admission = admission.get(),
            "kick by account: the stay in the game is kicked"
        );
        tokio::spawn(async move {
            let leave = InstanceInput::PlayerLeave {
                character,
                admission,
                reason: LeaveReason::Kicked,
            };
            // A closed queue means the instance has ended; its shutdown reports the leave.
            let _ = tx.send(leave).await;
        });
    }
}
