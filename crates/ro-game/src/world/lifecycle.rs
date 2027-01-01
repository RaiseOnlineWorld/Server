//! Channel lifecycle and leaves: opening and closing channels, the channel list, leave reports,
//! presence announcements, the handover barrier's release and closed instances.

use super::channels::{ChannelKey, ChannelListUpdate, ChannelOpen};
use super::presence::{Presence, PresenceUpdate};
use super::routing::Registered;
use super::{LeaveReport, SaveCommitted, Stage, World, WorldError};
use crate::instance::{InstanceClosed, InstanceInput};
use ro_db::CharacterRepo;
use ro_util::{AccountId, CharacterId, ZoneId};
use std::time::Instant;

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn open_channel(&mut self, open: ChannelOpen) -> Result<(), WorldError> {
        let ChannelOpen {
            entry,
            endpoint,
            address,
            capacity,
            handle,
        } = open;
        let key = entry.key;
        let id = handle.id;
        let tx = handle.tx.clone();
        let capacity = capacity.unwrap_or(self.capacity);
        let before = self.registry.of_zone(key.zone).count();
        self.registry.register(Registered {
            entry,
            endpoint,
            address,
            capacity,
            handle,
        })?;
        tracing::info!(
            instance_id = id.0,
            zone_id = key.zone.0,
            channel = key.channel.get(),
            endpoint_id = endpoint.0,
            capacity,
            "channel opened"
        );
        self.send_test_shop(&tx);
        self.send_drop_limit_counts(tx);
        self.send_channel_list(key.zone, before);
        Ok(())
    }

    /// Sends the drop-cap counts so far to a channel that opened (fix round 1 of the task review,
    /// I-2): it starts from World's counts, not from 0.
    pub(super) fn send_drop_limit_counts(&self, tx: tokio::sync::mpsc::Sender<InstanceInput>) {
        let counts = self.drop_limits.snapshot();
        if counts.is_empty() {
            return;
        }
        tokio::spawn(async move {
            for (item, counts) in counts {
                let input = InstanceInput::DropLimitCounts {
                    item,
                    counts,
                    own: false,
                };
                // A closed queue means the instance has ended.
                if tx.send(input).await.is_err() {
                    return;
                }
            }
        });
    }

    /// Closes channel `key` unless players are in it or seats are reserved there (admissions in
    /// progress and live zone tickets count, K34).
    pub(super) fn close_channel(
        &mut self,
        key: ChannelKey,
        now: Instant,
    ) -> Result<(), WorldError> {
        let not_open = WorldError::ChannelNotOpen {
            zone: key.zone,
            channel: key.channel,
        };
        let id = self.registry.by_key(key).ok_or(not_open)?.handle.id;
        let players = self.in_game.values().filter(|p| p.instance == id).count();
        let joining = self
            .joining
            .values()
            .filter(|j| j.ticket.instance == id)
            .count();
        let reserved = self
            .tickets
            .count_for(id, now)
            .saturating_add(self.teleport_hashes.count_for(id, now));
        if players > 0 || joining > 0 || reserved > 0 {
            return Err(WorldError::ChannelBusy {
                zone: key.zone,
                channel: key.channel,
            });
        }
        let before = self.registry.of_zone(key.zone).count();
        self.registry.remove(id);
        tracing::info!(
            instance_id = id.0,
            zone_id = key.zone.0,
            channel = key.channel.get(),
            "channel closed"
        );
        self.send_channel_list(key.zone, before);
        Ok(())
    }

    /// Sends the zone's channel list to every open channel of the zone (from spawned tasks: World
    /// never awaits an instance queue) after a channel opened or closed; `before` is the number of
    /// the zone's channels before the change. The instance turns it into `zoneChannelInfo` in its
    /// apply phase (`zone::channel_info`). A zone that has had one channel only gets nothing: its
    /// list is the class default, the empty array (guessed: no list of the official server was
    /// recorded; our single-channel sessions never set the field).
    fn send_channel_list(&mut self, zone: ZoneId, before: usize) {
        let list = self.registry.channel_list(zone);
        if list.len() < 2 && before < 2 {
            return;
        }
        self.channel_generation = self.channel_generation.saturating_add(1);
        let update = ChannelListUpdate {
            generation: self.channel_generation,
            list,
        };
        for registered in self.registry.of_zone(zone) {
            let tx = registered.handle.tx.clone();
            let input = InstanceInput::ChannelList(update.clone());
            tokio::spawn(async move {
                // A closed queue means the instance has ended; its closure report follows.
                let _ = tx.send(input).await;
            });
        }
    }

    pub(super) fn on_leave(&mut self, leave: LeaveReport) {
        let now = self.maintain();
        let account = self
            .in_game
            .iter()
            .find(|(_, p)| p.character == leave.character && p.admission == leave.admission)
            .map(|(a, _)| *a);
        let Some(account) = account else {
            tracing::debug!(
                character_id = leave.character.0,
                admission = leave.admission.get(),
                "leave of an admission that already ended"
            );
            return;
        };
        if let Some(player) = self.in_game.remove(&account) {
            self.room_player_left(player.instance, account, leave.character, now);
        }
        // A kick by account (K365) is answered now; the barrier below lets the waiting login go on.
        self.account_kicks
            .left(account, leave.admission, leave.character);
        if let Some(at) = leave.premium_switch {
            self.sessions.record_premium_switch(account, at);
        }
        if let Some(at) = leave.job_change {
            self.sessions.record_job_change(leave.character, at);
        }
        if let Some(count) = leave.upgrades {
            self.sessions.record_upgrades(leave.character, count);
        }
        if let Some(count) = leave.gathered {
            self.sessions.record_gathered(leave.character, count);
        }
        // An open captcha goes with the character to its next entry (G-P8-60).
        self.sessions.record_captcha(leave.character, leave.captcha);
        // Before the barrier opens: the next admission of the account takes it along.
        if let Some(ledger) = leave.ledger {
            let now = self.clock.now();
            self.ledgers.put(account, *ledger, now);
        }
        self.announce(PresenceUpdate {
            character: leave.character,
            presence: Presence::Offline,
        });
        self.party_left(leave.character, now);
        self.guid_hashes.remove_account(account);
        if self
            .player_facts
            .get(&account)
            .is_some_and(|r| r.admission == leave.admission)
        {
            self.player_facts.remove(&account);
        }
        self.zone_peers.retain(|_, admissions| {
            admissions.retain(|(_, admission)| *admission != leave.admission);
            !admissions.is_empty()
        });
        if leave.final_save == SaveCommitted::Failed {
            self.failed_final_saves.increment(1);
            tracing::error!(
                account_id = account.0,
                character_id = leave.character.0,
                admission = leave.admission.get(),
                "player left without a committed final save; the next login loads the last committed state"
            );
        } else {
            tracing::info!(
                account_id = account.0,
                character_id = leave.character.0,
                admission = leave.admission.get(),
                final_save = leave.final_save.as_str(),
                "player left"
            );
        }
        self.release_barrier(account);
    }

    /// Announces `update` to the presence subscribers (none is not an error).
    pub(super) fn announce(&self, update: PresenceUpdate) {
        let receivers = self.presence.send(update).unwrap_or(0);
        tracing::debug!(
            character_id = update.character.0,
            online = matches!(update.presence, Presence::Online { .. }),
            receivers,
            "presence announced"
        );
    }

    /// Announces where `character` plays once more: its name or nation changed, and who keeps them (the
    /// chat bindings) asks for them again. Nothing for a character that is not in the game.
    pub(super) fn announce_again(&self, character: CharacterId) {
        let Some((account, player)) = self
            .in_game
            .iter()
            .find(|(_, player)| player.character == character)
        else {
            return;
        };
        let Some(registered) = self.registry.get(player.instance) else {
            return;
        };
        let peer = self
            .zone_peers
            .iter()
            .find(|(_, admissions)| admissions.contains(&(*account, player.admission)))
            .map(|(peer, _)| *peer);
        self.announce(PresenceUpdate {
            character,
            presence: Presence::Online {
                channel: registered.entry.key,
                zone_number: registered.entry.wire_zone,
                instance: player.instance,
                peer,
            },
        });
    }

    /// Starts the load of an admission that waited for the account's previous player.
    fn release_barrier(&mut self, account: AccountId) {
        if self
            .joining
            .get(&account)
            .is_some_and(|j| j.stage == Stage::Barrier)
        {
            self.start_join_load(account);
        }
    }

    /// An instance task ended. Its credentials and the admissions bound to it end at once. Its
    /// players' records stay until each player's leave report, after a normal stop and after a
    /// panic alike (Task 29):
    /// - after a normal stop the shutdown queued each player's final save, whose outcome is the
    ///   report;
    /// - after a panic tokio drops the instance task's future (the workspace builds with the default
    ///   `panic = "unwind"`; no profile sets `abort`), which drops every player still inside: the
    ///   armed `LeaveReporter` of each reports `Failed` (the state may be half-applied, so no final
    ///   save is written; the last committed save stays, R-ARCH-10). A player that left before the
    ///   panic has its final save in the persistence queue, and its forwarder task reports when the
    ///   writer answers.
    ///
    /// Releasing a barrier here instead would let the next admission load the row before a final
    /// save still in flight commits.
    ///
    /// A channel (not a room) that ended by a panic opens again by itself (K274 (3), G-P8-24;
    /// [`World::reopen_crashed`]), after the culprit is noted, so the held-back rule brakes it.
    pub(super) fn on_instance_closed(&mut self, closed: InstanceClosed) {
        let now = self.maintain();
        let id = closed.id;
        if let Some(character) = closed.culprit {
            self.note_culprit(character, now);
        }
        let crashed_channel = self
            .registry
            .channels()
            .find(|registered| registered.handle.id == id)
            .map(Registered::key)
            .filter(|_| closed.panicked);
        let zone = self.registry.get(id).map(Registered::zone);
        if let Some(zone) = zone {
            let before = self.registry.of_zone(zone).count();
            self.registry.remove(id);
            // the zone's other channels list one channel less
            self.send_channel_list(zone, before);
        }
        self.room_ended(id, closed.panicked);
        self.tickets.remove_instance(id);
        self.guid_hashes.remove_instance(id);
        self.teleport_hashes.remove_instance(id);
        let bound: Vec<AccountId> = self
            .joining
            .iter()
            .filter(|(_, j)| j.ticket.instance == id)
            .map(|(a, _)| *a)
            .collect();
        for account in bound {
            if let Some(joining) = self.joining.remove(&account) {
                let _ = joining.reply.send(Err(WorldError::InstanceGone));
            }
        }
        let players = self.in_game.values().filter(|p| p.instance == id).count();
        tracing::info!(
            instance_id = id.0,
            panicked = closed.panicked,
            players,
            "instance closed; removed from the registry; its players' leave reports follow"
        );
        if let Some(key) = crashed_channel {
            self.reopen_crashed(key, id, closed.culprit.is_some(), now);
        }
    }
}
