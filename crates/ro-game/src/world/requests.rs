//! World's request dispatch and its read-only views (chat binding, session characters, the
//! overview).

use super::credential::CredentialKind;
use super::handle::Request;
use super::overview::{
    InstancePlace, InstanceView, PeerCharacter, SessionCharacter, SessionView, WorldOverview,
};
use super::{AdmissionId, World, WorldError};
use crate::instance::InstanceInput;
use ro_db::CharacterRepo;
use ro_util::AccountId;
use ro_util::credential::SessionKey;
use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Instant;

impl<C: CharacterRepo + 'static> World<C> {
    pub(super) fn on_request(&mut self, request: Request) {
        let now = self.maintain();
        match request {
            Request::OpenChannel { open, reply } => {
                let result = self.open_channel(open);
                let _ = reply.send(result);
            }
            Request::CloseChannel { key, reply } => {
                let result = self.close_channel(key, now);
                let _ = reply.send(result);
            }
            Request::ManageChannels { pools, reply } => {
                self.manage_channels(pools, now);
                let _ = reply.send(Ok(()));
            }
            Request::ReviewChannels { reply } => {
                self.review_channels(now);
                let _ = reply.send(Ok(()));
            }
            Request::OpenRoom { open, reply } => {
                let _ = reply.send(Ok(self.open_room(*open, now)));
            }
            Request::EnterRoom {
                run,
                entrants,
                reply,
            } => {
                let _ = reply.send(Ok(self.enter_room(run, &entrants, now)));
            }
            Request::LeaveRoom {
                character,
                run,
                reply,
            } => {
                let _ = reply.send(Ok(self.leave_room(character, run, now)));
            }
            Request::CloseRoom { run, reply } => {
                let _ = reply.send(Ok(self.close_room(run, now)));
            }
            Request::SettleRoom { run, grace, reply } => {
                let _ = reply.send(Ok(self.settle_room(run, grace, now)));
            }
            Request::SweepRooms { reply } => {
                self.sweep_rooms(now);
                let _ = reply.send(Ok(()));
            }
            Request::StopRooms { reply } => {
                let mut started = self.stop_rooms();
                // And the channels opened by load (Phase 8 Task 25): World started them, not the boot.
                started.extend(self.stop_managing());
                let _ = reply.send(Ok(started));
            }
            Request::Rooms { reply } => {
                let _ = reply.send(Ok(self.room_views()));
            }
            Request::OpenSession {
                account,
                from,
                awaits_code,
                reply,
            } => self.ask_session(account, from, awaits_code, reply),
            Request::ReleaseSession { key, from, reply } => {
                let _ = reply.send(self.release_session(&key, from, now));
            }
            Request::Session {
                key,
                from,
                door,
                reply,
            } => {
                // A GM's key from elsewhere ends the session first (K309 (6)): then it is not live.
                let refused = self.refuses_elsewhere(&key, from, door);
                let account = self
                    .sessions
                    .account(&key, now)
                    .filter(|_| !refused)
                    .cloned()
                    .ok_or(WorldError::CredentialRejected {
                        kind: CredentialKind::SessionKey,
                    });
                let _ = reply.send(account);
            }
            Request::Select {
                account,
                key,
                character,
                reply,
            } => self.select(account, key, character, reply, now),
            Request::ResolveTcp {
                endpoint,
                key,
                character,
                claimed,
                peer,
                duplicate,
                reply,
            } => {
                let claimed = claimed.as_ref();
                self.resolve_tcp(
                    endpoint, &key, character, claimed, peer, duplicate, reply, now,
                );
            }
            Request::ResolveUdp {
                endpoint,
                guid_hash,
                claimed,
                from,
                reply,
            } => {
                let claimed = claimed.as_ref();
                let result = self.resolve_udp(endpoint, &guid_hash, claimed, from, now);
                let _ = reply.send(result);
            }
            Request::ResolveTeleport {
                endpoint,
                key,
                hash,
                character,
                claimed,
                peer,
                reply,
            } => {
                let claimed = claimed.as_ref();
                self.resolve_teleport(endpoint, &key, &hash, character, claimed, peer, reply, now);
            }
            Request::Transfer { request } => self.transfer(request, now),
            Request::Logout { key } => {
                let account = self.sessions.account(&key, now).map(|a| a.id);
                if self.sessions.close(&key) {
                    self.tickets.remove(&key);
                    // A zone transfer's unused TeleportHash needs the session: it goes too
                    // (review M-3).
                    if let Some(account) = account {
                        self.teleport_hashes.remove_account(account);
                    }
                    tracing::info!(session = %key, "session closed");
                }
            }
            Request::GmSessions { reply } => {
                let _ = reply.send(Ok(self.sessions.gm_accounts()));
            }
            Request::EndAccount {
                account,
                cause,
                reply,
            } => {
                self.end_account(account, cause);
                let _ = reply.send(Ok(()));
            }
            Request::EndAccountAfterClanNationChange { account, reply } => {
                self.end_account_after_clan_nation_change(account);
                let _ = reply.send(Ok(()));
            }
            Request::KickAccountCharacter { account, reply } => {
                self.kick_account_character(account, reply);
            }
            Request::SessionCharacter {
                key,
                from,
                door,
                reply,
            } => {
                let found = if self.refuses_elsewhere(&key, from, door) {
                    None
                } else {
                    self.session_character(&key, now)
                };
                let _ = reply.send(Ok(found));
            }
            Request::Overview { reply } => {
                let _ = reply.send(Ok(self.overview(now)));
            }
            Request::PeerCharacters { peer, reply } => {
                let found = self
                    .zone_peers
                    .get(&peer)
                    .into_iter()
                    .flatten()
                    .filter_map(|&(account, admission)| self.chat_view(account, admission))
                    .collect();
                let _ = reply.send(Ok(found));
            }
            Request::ChangeIdentity { change, reply } => self.change_identity(change, reply),
            Request::PlayerChanged(changed) => {
                let mut other_nation = false;
                if let Some(facts) = self
                    .player_facts
                    .values_mut()
                    .find(|facts| facts.character == changed.character)
                {
                    other_nation = facts.nation != changed.nation;
                    facts.name = changed.name;
                    facts.nation = changed.nation;
                }
                if other_nation {
                    self.party_nation_changed(changed.character, now);
                }
                self.announce_again(changed.character);
            }
            Request::Party { by, command, reply } => {
                self.party_command(by, command, reply, now);
            }
            Request::PartyOf { character, reply } => {
                let _ = reply.send(Ok(self.party_view(character)));
            }
            Request::PartyById { id, reply } => {
                let _ = reply.send(Ok(self.parties.party(id).cloned()));
            }
            Request::PlayingCharacter { character, reply } => {
                let found = self
                    .in_game
                    .iter()
                    .find(|(_, p)| p.character == character)
                    .and_then(|(&account, p)| self.chat_view(account, p.admission));
                let _ = reply.send(Ok(found));
            }
            Request::PunishmentsChanged { account, reply } => {
                self.punishments_changed(account, reply);
            }
            Request::PunishmentsOf { character, reply } => {
                let facts = self.player_facts.values();
                let mut found = facts.filter(|facts| facts.character == character);
                let _ = reply.send(Ok(found.next().map(|facts| Arc::clone(&facts.punishments))));
            }
            Request::PlayingByName { name, reply } => {
                let found = self
                    .in_game
                    .iter()
                    .filter_map(|(&account, p)| self.chat_view(account, p.admission))
                    .find(|view| view.name == name);
                let _ = reply.send(Ok(found));
            }
            Request::Players { reply } => {
                let mut players: Vec<(AccountId, PeerCharacter)> = self
                    .in_game
                    .iter()
                    .filter_map(|(&account, p)| {
                        Some((account, self.chat_view(account, p.admission)?))
                    })
                    .collect();
                players.sort_by_key(|(account, _)| *account);
                let _ = reply.send(Ok(players.into_iter().map(|(_, p)| p).collect()));
            }
            Request::Instances { reply } => {
                let _ = reply.send(Ok(self.registry.iter().map(|r| r.handle.clone()).collect()));
            }
            Request::ChannelLoads { reply } => {
                let load = |r: &super::routing::Registered| {
                    let here = self.in_game.values().filter(|p| p.instance == r.handle.id);
                    super::ChannelLoad {
                        entry: r.entry.clone(),
                        players: u32::try_from(here.count()).unwrap_or(u32::MAX),
                        capacity: r.capacity,
                        port: r.address.map(|address| address.port()),
                    }
                };
                let _ = reply.send(Ok(self.registry.iter().map(load).collect()));
            }
            Request::Places { reply } => {
                let _ = reply.send(Ok(self.places()));
            }
            Request::DropLimit { from, increment } => {
                let added = self.drop_limits.add(increment);
                if added.past_cap {
                    // The cap is soft across instances (G-P3-125): two admitted the item before
                    // World answered the first; the count stays at the cap.
                    tracing::warn!(
                        instance_id = from.0,
                        item_id = increment.item.0,
                        "capped drop past its cap: not counted"
                    );
                }
                for registered in self.registry.iter() {
                    let tx = registered.handle.tx.clone();
                    let input = InstanceInput::DropLimitCounts {
                        item: increment.item,
                        counts: added.counts,
                        own: registered.handle.id == from,
                    };
                    tokio::spawn(async move {
                        // A closed queue means the instance has ended.
                        let _ = tx.send(input).await;
                    });
                }
            }
            Request::Cause {
                from,
                cause,
                account,
            } => self.on_cause(from, cause, account, now),
            Request::SideViolation {
                character,
                violation,
            } => self.on_side_violation(character, violation, now),
            Request::RestoreLedgers { ledgers, reply } => {
                for (account, ledger) in ledgers {
                    self.ledgers.put(account, ledger, now);
                }
                let _ = reply.send(Ok(()));
            }
            Request::BanNotice { notice, reply } => {
                let _ = reply.send(Ok(self.announce_ban(&notice)));
            }
            Request::TestShop { is_open, reply } => {
                let _ = reply.send(Ok(self.set_test_shop(is_open)));
            }
            Request::CloseTravel { closed, reply } => {
                self.set_travel_closed(closed);
                let _ = reply.send(Ok(()));
            }
            Request::HeldCharacters { reply } => {
                let _ = reply.send(Ok(self.held_back.list()));
            }
            Request::ReleaseCharacter { character, reply } => {
                let _ = reply.send(Ok(self.held_back.release(character)));
            }
            Request::Social {
                to,
                admission,
                input,
            } => self.pass_social(to, admission, input),
            Request::ClanRoster { members } => self.set_clan_roster(members),
            Request::InstanceOf { character, reply } => {
                let handle = self
                    .in_game
                    .values()
                    .find(|p| p.character == character)
                    .and_then(|p| self.registry.get(p.instance))
                    .map(|r| r.handle.clone());
                let _ = reply.send(Ok(handle));
            }
        }
    }

    /// The chat view of the account's admission `admission`, while that admission is in the game.
    fn chat_view(&self, account: AccountId, admission: AdmissionId) -> Option<PeerCharacter> {
        let record = self
            .player_facts
            .get(&account)
            .filter(|r| r.admission == admission)?;
        let in_game = self
            .in_game
            .get(&account)
            .filter(|p| p.admission == admission)?;
        let registered = self.registry.get(in_game.instance)?;
        Some(PeerCharacter {
            account: record.account,
            authority: record.authority,
            character: record.character,
            name: record.name.clone(),
            nation: record.nation,
            instance: in_game.instance,
            zone: registered.zone(),
            zone_number: registered.entry.wire_zone.0,
        })
    }

    /// The character of a live session: in the game, being admitted, or named by its ticket.
    pub(super) fn session_character(
        &self,
        key: &SessionKey,
        now: Instant,
    ) -> Option<SessionCharacter> {
        let account = self.sessions.account(key, now)?.id;
        let character = self
            .in_game
            .get(&account)
            .map(|p| p.character)
            .or_else(|| self.joining.get(&account).map(|j| j.ticket.character))
            .or_else(|| self.tickets.peek(key, now).map(|t| t.character))?;
        Some(SessionCharacter { account, character })
    }

    /// The admin view of World's records.
    /// The open channels, then the open rooms.
    fn places(&self) -> Vec<InstancePlace> {
        let rooms = self.room_views();
        self.registry
            .iter()
            .map(|registered| InstancePlace {
                handle: registered.handle.clone(),
                zone: registered.zone(),
                channel: registered.key().channel.get(),
                room: rooms
                    .iter()
                    .find(|room| room.instance == registered.handle.id)
                    .map(|room| room.run),
            })
            .collect()
    }

    pub(super) fn overview(&self, now: Instant) -> WorldOverview {
        let blank = |account: AccountId| SessionView {
            account_id: account.0,
            login_name: None,
            session_live: false,
            character_id: None,
            instance_id: None,
            admission: None,
        };
        let mut by_account: BTreeMap<AccountId, SessionView> = BTreeMap::new();
        for account in self.sessions.live_accounts(now) {
            let view = by_account
                .entry(account.id)
                .or_insert_with(|| blank(account.id));
            view.login_name = Some(account.login_name.clone());
            view.session_live = true;
        }
        for (account, player) in &self.in_game {
            let view = by_account
                .entry(*account)
                .or_insert_with(|| blank(*account));
            view.character_id = Some(player.character.0);
            view.instance_id = Some(player.instance.0);
            view.admission = Some(player.admission.get());
        }
        let sessions = by_account.into_values().collect();
        // The channels only: the login server's channel list is made of them (rooms: `room_views`).
        let instances = self
            .registry
            .channels()
            .map(|r| {
                let id = r.handle.id;
                let joining = self
                    .joining
                    .values()
                    .filter(|j| j.ticket.instance == id)
                    .count();
                InstanceView {
                    instance_id: id.0,
                    zone_id: r.zone().0,
                    endpoint_id: r.endpoint.0,
                    channel: u32::from(r.key().channel.get()),
                    players: self.in_game.values().filter(|p| p.instance == id).count(),
                    reserved: self
                        .tickets
                        .count_for(id, now)
                        .saturating_add(self.teleport_hashes.count_for(id, now))
                        .saturating_add(joining),
                }
            })
            .collect();
        WorldOverview {
            sessions,
            instances,
        }
    }
}
