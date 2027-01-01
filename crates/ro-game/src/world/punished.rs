//! Punishments in World (Phase 6 Task 19). World reads what an account is punished with at a selection, at
//! every zone entry and after a GM's change, and never in between (K171): it keeps it for the player that is in
//! the game, and a punishment starts and ends by its own times.
//!
//! **After a change** ([`super::WorldHandle::punishments_changed`]) the rows are read once, outside World's loop.
//! A zone login whose load runs at that moment may have read the old rows, so its answer is dropped and it is
//! loaded again, as after an identity change (`identity.rs`). Then the player's instance gets the new
//! punishments ([`InstanceInput::Punished`]), which ends the stay of a banned one, and a presence update goes
//! out again, so the chat takes the mutes over. The session of a banned account ends with everything that
//! hangs on it.
//!
//! **Two changes at once:** each starts a reading, and only the last one started counts, because it saw both.

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_db::moderation::PunishmentRow;
use ro_db::{CharacterRepo, DbError};
use ro_util::AccountId;
use tokio::sync::oneshot;

use super::{Loaded, Stage, World, WorldError};
use crate::instance::InstanceInput;
use crate::moderation::punishment::{Forbidden, Punishments};

/// How often the rows are read before it is given up: a ban must not wait for the next login because the
/// database stumbled once.
const TRIES: u32 = 5;
/// The time between two tries.
const PAUSE: Duration = Duration::from_millis(500);

impl<C: CharacterRepo + 'static> World<C> {
    /// The wall clock.
    pub(super) fn wall_time(&self) -> Timestamp {
        Timestamp::from_millisecond(self.clock.unix_millis()).unwrap_or(Timestamp::UNIX_EPOCH)
    }

    pub(super) fn punishments_changed(
        &mut self,
        account: AccountId,
        reply: oneshot::Sender<Result<(), WorldError>>,
    ) {
        if let Some(joining) = self.joining.get(&account)
            && joining.stage == Stage::Loading
        {
            self.identities.mark_stale(account, joining.admission);
        }
        let last = self.punishment_readings.entry(account).or_default();
        *last = last.wrapping_add(1);
        let reading = *last;
        let character = self.in_game.get(&account).map(|player| player.character);
        let repo = Arc::clone(&self.characters);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            let mut rows = repo.punishments(account, character).await;
            for _ in 1..TRIES {
                let Err(error) = &rows else { break };
                tracing::warn!(account_id = account.0, %error, "punishments not read; again");
                tokio::time::sleep(PAUSE).await;
                rows = repo.punishments(account, character).await;
            }
            // World is gone only at shutdown; the reply is dropped with the message.
            let _ = loads
                .send(Loaded::Punishments {
                    account,
                    reading,
                    rows,
                    reply,
                })
                .await;
        });
    }

    pub(super) fn finish_punishments(
        &mut self,
        account: AccountId,
        reading: u64,
        rows: Result<Vec<PunishmentRow>, DbError>,
        reply: oneshot::Sender<Result<(), WorldError>>,
    ) {
        if self.punishment_readings.get(&account) != Some(&reading) {
            // A later reading carries this change too.
            let _ = reply.send(Ok(()));
            return;
        }
        let result = match rows {
            Ok(rows) => {
                self.punish(account, Punishments::from_rows(&rows), reading);
                Ok(())
            }
            Err(error) => {
                tracing::error!(
                    account_id = account.0,
                    %error,
                    "punishments not read: a change counts from the player's next entry on"
                );
                Err(WorldError::Db(error))
            }
        };
        let _ = reply.send(result);
    }

    /// `account` is punished with `punishments` now.
    fn punish(&mut self, account: AccountId, punishments: Punishments, version: u64) {
        let punishments = Arc::new(punishments);
        let player = self.in_game.get(&account);
        if let Some((character, admission, instance)) =
            player.map(|player| (player.character, player.admission, player.instance))
        {
            if let Some(facts) = self
                .player_facts
                .get_mut(&account)
                .filter(|facts| facts.admission == admission)
            {
                facts.punishments = Arc::clone(&punishments);
            }
            if let Some(registered) = self.registry.get(instance) {
                let tx = registered.handle.tx.clone();
                let input = InstanceInput::Punished {
                    character,
                    admission,
                    version,
                    punishments: Arc::clone(&punishments),
                };
                tokio::spawn(async move {
                    // Never dropped. A closed queue means the instance has ended.
                    let _ = tx.send(input).await;
                });
            }
            self.announce_again(character);
        }
        self.end_banned_session(account, &punishments);
    }

    /// Ends the login session of an account that may not log in; one banned character leaves the account its
    /// other ones.
    pub(super) fn end_banned_session(&mut self, account: AccountId, punishments: &Punishments) {
        let now = self.wall_time();
        let is_banned = punishments
            .rows()
            .iter()
            .any(|row| row.of_account && row.holds(now) && row.kind == Forbidden::Login.kind());
        if !is_banned {
            return;
        }
        let character = self.character_of_account(account);
        if let Some(key) = self.sessions.key_of(account).cloned() {
            self.sessions.close(&key);
            self.tickets.remove(&key);
            tracing::info!(account_id = account.0, session = %key, "session ended: the account is banned");
        }
        // A login of the account that waits for its 2FA code is never opened after the ban (r2-gm-auth-1).
        if self.sessions.drop_held_of(account) > 0 {
            tracing::info!(
                account_id = account.0,
                "held sessions ended: the account is banned"
            );
        }
        self.teleport_hashes.remove_account(account);
        // Its side-service sockets close with it (Phase 8 Task 19).
        if let Some(character) = character {
            self.announce_session_end(super::SessionEnded {
                account,
                character,
                cause: "the account is banned",
            });
        }
    }
}
