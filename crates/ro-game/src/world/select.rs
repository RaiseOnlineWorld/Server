//! Login sessions and character selection: drawing credentials, opening sessions, the selection
//! and its character load, and dropping an account's old player (single active session).

use super::channels::ChannelNo;
use super::credential::CredentialKind;
use super::credential::{Ticket, new_session_key};
use super::routing::Selection;
use super::session::SessionAccount;
use super::{DRAW_ATTEMPTS, Loaded, World, WorldError};
use crate::instance::{InstanceId, InstanceInput, LeaveReason};
use crate::moderation::punishment::{Forbidden, Punishments};
use rand::CryptoRng;
use ro_db::moderation::PunishmentRow;
use ro_db::{CharacterRepo, CharacterRow, DbError};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ZoneId};
use std::net::IpAddr;
use std::sync::Arc;
use std::time::Instant;
use tokio::sync::oneshot;

impl<C: CharacterRepo + 'static> World<C> {
    /// Draws a credential value that `taken` does not know.
    pub(super) fn draw<T>(
        &mut self,
        kind: CredentialKind,
        draw: impl Fn(&mut dyn CryptoRng) -> T,
        taken: impl Fn(&Self, &T) -> bool,
    ) -> Result<T, WorldError> {
        for _ in 0..DRAW_ATTEMPTS {
            let value = draw(self.rng.as_mut());
            if !taken(self, &value) {
                return Ok(value);
            }
        }
        tracing::error!(
            kind = kind.as_str(),
            "the RNG repeated live credential values"
        );
        Err(WorldError::CredentialCollision { kind })
    }

    /// `/login`: reads what the account is punished with, outside World's loop, then opens its session, or holds
    /// it when the login `awaits_code` ([`Loaded::Session`]).
    pub(super) fn ask_session(
        &self,
        account: SessionAccount,
        from: Option<IpAddr>,
        awaits_code: bool,
        reply: oneshot::Sender<Result<SessionKey, WorldError>>,
    ) {
        let repo = Arc::clone(&self.characters);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            let punishments = repo.punishments(account.id, None).await;
            // World is gone only at shutdown; the reply is dropped with the message.
            let _ = loads
                .send(Loaded::Session {
                    account,
                    from,
                    awaits_code,
                    punishments,
                    reply,
                })
                .await;
        });
    }

    /// The session of `account` that the login API asked for, held when the login `awaits_code`; none for a
    /// banned account.
    fn finish_session(
        &mut self,
        account: SessionAccount,
        from: Option<IpAddr>,
        awaits_code: bool,
        punishments: Result<Vec<PunishmentRow>, DbError>,
        now: Instant,
    ) -> Result<SessionKey, WorldError> {
        let punishments = Punishments::from_rows(&punishments?);
        if punishments.forbids(Forbidden::Login, self.wall_time()) {
            tracing::info!(
                account_id = account.id.0,
                "session refused: the account is banned"
            );
            return Err(WorldError::Punished);
        }
        self.open_session(account, from, awaits_code, now)
    }

    /// Opens a session for `account`, or holds it when its login `awaits_code` (K414 (4), r2-gm-auth-1): a held
    /// session replaces nothing and names nobody until [`Self::release_session`].
    pub(super) fn open_session(
        &mut self,
        account: SessionAccount,
        from: Option<IpAddr>,
        awaits_code: bool,
        now: Instant,
    ) -> Result<SessionKey, WorldError> {
        let key = self.draw(CredentialKind::SessionKey, new_session_key, |w, k| {
            w.sessions.contains(k) || w.tickets.contains(k, now)
        })?;
        let account_id = account.id;
        if awaits_code {
            self.sessions.hold(account, key.clone(), from, now);
            tracing::info!(account_id = account_id.0, session = %key, "session held until its 2fa code");
            return Ok(key);
        }
        let old = self.sessions.open(account, key.clone(), from, now);
        self.replaced(account_id, old);
        tracing::info!(account_id = account_id.0, session = %key, "session opened");
        Ok(key)
    }

    /// The account's session `old`, if any, was replaced by a newer one: its ticket and its zone transfer die.
    fn replaced(&mut self, account: AccountId, old: Option<SessionKey>) {
        if let Some(old) = old {
            self.tickets.remove(&old);
            // The old session's zone transfer cannot be completed with the new key (review M-3).
            self.teleport_hashes.remove_account(account);
            tracing::info!(account_id = account.0, old = %old, "session replaced by a new login");
        }
    }

    /// `/security` took the 2FA code of the login whose session `key` is held: it opens, asked from `from`, and
    /// replaces the account's session as a login does. `CredentialRejected` when no such session is held (ended,
    /// expired, or a GM's asked from elsewhere, which ends it).
    pub(super) fn release_session(
        &mut self,
        key: &SessionKey,
        from: Option<IpAddr>,
        now: Instant,
    ) -> Result<(), WorldError> {
        let Some((account, old)) = self.sessions.release(key, from, now) else {
            return Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey,
            });
        };
        self.replaced(account, old);
        tracing::info!(account_id = account.0, session = %key, "held session opened: its 2fa code was taken");
        Ok(())
    }

    /// Checks the session, then loads the character outside World's loop.
    pub(super) fn select(
        &mut self,
        account: AccountId,
        key: SessionKey,
        character: CharacterId,
        reply: oneshot::Sender<Result<Selection, WorldError>>,
        now: Instant,
    ) {
        if !self.session_of(&key, account, now) {
            tracing::info!(account_id = account.0, session = %key, "select refused: not a live session of the account");
            let _ = reply.send(Err(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey,
            }));
            return;
        }
        let repo = Arc::clone(&self.characters);
        let loads = self.loads_tx.clone();
        tokio::spawn(async move {
            let row = repo.load(character).await;
            let punishments = repo.punishments(account, Some(character)).await;
            let loaded = Loaded::Select {
                account,
                key,
                character,
                row: Box::new(row),
                punishments,
                reply,
            };
            // World is gone only at shutdown; the reply is dropped with the message.
            let _ = loads.send(loaded).await;
        });
    }

    pub(super) fn session_of(&self, key: &SessionKey, account: AccountId, now: Instant) -> bool {
        self.sessions
            .account(key, now)
            .is_some_and(|a| a.id == account)
    }

    /// Seats taken in an instance for a selection of `account`: reserved by live tickets, held by
    /// admissions in progress and by admitted players. The account's own admission and player do
    /// not count: the selection replaces them, so a replaced player (for example one whose client
    /// crashed) never locks its own account out of a full channel.
    pub(super) fn taken_for(&self, account: AccountId, instance: InstanceId, now: Instant) -> u32 {
        let reserved = self
            .tickets
            .count_for(instance, now)
            .saturating_add(self.teleport_hashes.count_for(instance, now));
        let joining = self
            .joining
            .iter()
            .filter(|(a, j)| **a != account && j.ticket.instance == instance)
            .count();
        let playing = self
            .in_game
            .iter()
            .filter(|(a, p)| **a != account && p.instance == instance)
            .count();
        let total = reserved.saturating_add(joining).saturating_add(playing);
        u32::try_from(total).unwrap_or(u32::MAX)
    }

    pub(super) fn on_loaded(&mut self, loaded: Loaded) {
        let now = self.maintain();
        match loaded {
            Loaded::Session {
                account,
                from,
                awaits_code,
                punishments,
                reply,
            } => {
                let result = self.finish_session(account, from, awaits_code, punishments, now);
                let _ = reply.send(result);
            }
            Loaded::Select {
                account,
                key,
                character,
                row,
                punishments,
                reply,
            } => {
                let result = self.finish_select(account, &key, character, (*row, punishments), now);
                let _ = reply.send(result);
            }
            Loaded::Join {
                account,
                admission,
                entry,
            } => {
                if self.identities.take_stale(account, admission) {
                    // An identity write overlapped the load: the row is read again (review m-A).
                    self.reload_join(account, admission);
                } else {
                    self.finish_join(account, admission, *entry, now);
                }
            }
            Loaded::RoomArrival {
                character,
                run,
                result,
            } => self.arrival_written(character, run, result),
            Loaded::Punishments {
                account,
                reading,
                rows,
                reply,
            } => self.finish_punishments(account, reading, rows, reply),
            Loaded::Identity {
                change,
                result,
                reply,
            } => self.finish_identity(&change, result, reply),
            Loaded::Channel { key, started } => self.on_channel_started(key, *started),
        }
    }

    fn finish_select(
        &mut self,
        account: AccountId,
        key: &SessionKey,
        character: CharacterId,
        (row, punishments): (
            Result<Option<CharacterRow>, DbError>,
            Result<Vec<PunishmentRow>, DbError>,
        ),
        now: Instant,
    ) -> Result<Selection, WorldError> {
        // The session may have ended while the row was loading.
        let session = self
            .sessions
            .account(key, now)
            .filter(|a| a.id == account)
            .cloned()
            .ok_or(WorldError::CredentialRejected {
                kind: CredentialKind::SessionKey,
            })?;
        let row = row?
            .filter(|r| r.account == account)
            .ok_or(WorldError::CharacterNotOwned(character))?;
        self.may_enter(character)?;
        let punishments = Punishments::from_rows(&punishments?);
        if punishments.forbids(Forbidden::Login, self.wall_time()) {
            tracing::info!(
                account_id = account.0,
                character_id = character.0,
                "select refused: punished"
            );
            self.end_banned_session(account, &punishments);
            return Err(WorldError::Punished);
        }
        // From here on this selection replaces the session's previous ticket and its seat, also
        // when it is refused below; a zone transfer's unused TeleportHash goes with it.
        self.tickets.remove(key);
        self.teleport_hashes.remove_account(account);
        // A character with a place in an open room goes back there (Phase 7 Task 4a, D5).
        if let Some(selection) = self.select_room(&session, key, character, now) {
            return Ok(selection);
        }
        let zone = ZoneId(row.zone_id);
        if !self.registry.hosts(zone) {
            return Err(WorldError::ZoneNotServed { zone });
        }
        // K298 (3): beside a party member, then a clan member; then K127 (K121 U-4): the channel the
        // character was last on; each only when it is open and has a seat, then fill-first
        let stored = row.channel.and_then(ChannelNo::new);
        let wanted = self
            .companion_channels(character, zone)
            .into_iter()
            .chain(stored);
        let (instance, zone_endpoint, channel) = self
            .registry
            .pick(zone, wanted, |id| self.taken_for(account, id, now))
            .map(|r| (r.handle.id, r.endpoint, r.key().channel))
            .ok_or(WorldError::ChannelsFull { zone })?;
        self.drop_old_player(account);
        self.tickets.insert(
            key.clone(),
            Ticket {
                account: session,
                character,
                instance,
                admission: None,
                is_fresh_entry: true,
            },
            now,
        );
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            instance_id = instance.0,
            "character selected; seat reserved"
        );
        Ok(Selection {
            instance,
            zone_endpoint,
            zone,
            channel,
        })
    }

    /// If the account has a player in a running instance, tells the instance to drop it. Sent on
    /// every replacing attempt (the instance ignores a leave for a player it no longer has); a
    /// player of an instance that has ended is left to that instance's shutdown, which reports its
    /// final save.
    pub(super) fn drop_old_player(&self, account: AccountId) {
        self.drop_player(account, false);
    }

    /// [`Self::drop_old_player`] after the account's clan moved to the other nation (K423 (6)): the instance hears of
    /// the change first, so the leave saves the player in Dorion when it stands on a map of the nation left.
    pub(super) fn drop_player_after_clan_nation_change(&self, account: AccountId) {
        self.drop_player(account, true);
    }

    /// [`Self::drop_old_player`]; with `clan_nation_changed`, [`InstanceInput::ClanNationChanged`] goes first.
    fn drop_player(&self, account: AccountId, clan_nation_changed: bool) {
        let Some(player) = self.in_game.get(&account) else {
            return;
        };
        let Some(registered) = self.registry.get(player.instance) else {
            tracing::info!(
                account_id = account.0,
                instance_id = player.instance.0,
                "previous player's instance has ended; waiting for its final save"
            );
            return;
        };
        let tx = registered.handle.tx.clone();
        let character = player.character;
        tracing::info!(
            account_id = account.0,
            character_id = character.0,
            instance_id = player.instance.0,
            admission = player.admission.get(),
            "single active session: dropping the previous player"
        );
        let admission = player.admission;
        tokio::spawn(async move {
            if clan_nation_changed {
                let notice = InstanceInput::ClanNationChanged {
                    character,
                    admission,
                };
                // In queue order: the notice reaches the instance before the leave.
                let _ = tx.send(notice).await;
            }
            let leave = InstanceInput::PlayerLeave {
                character,
                admission,
                reason: LeaveReason::Replaced,
            };
            // A closed queue means the instance has ended; its closure report decides the rest.
            let _ = tx.send(leave).await;
        });
    }
}
