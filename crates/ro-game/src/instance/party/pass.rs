//! The party pass at the end of apply: what became due for the parties of the players here
//! (`instance::party`).

use ro_util::CharacterId;

use super::super::{Instance, LeaveReason};
use crate::party::wire;
use crate::party::{PartyCommand, PartyMember, PartyVitals};
use crate::unit::PlayerId;
use crate::zone::UdpLinkId;

impl Instance {
    /// Apply phase, end: what became due for the parties of the players here (module documentation).
    pub(in crate::instance) fn party_pass(&mut self) {
        self.ask_for_entered();
        self.show_waiting_invites();
        self.show_rosters();
        self.report_members();
        self.report_durations();
    }

    fn ask_for_entered(&mut self) {
        if self.parties.unasked.is_empty() {
            return;
        }
        for character in std::mem::take(&mut self.parties.unasked) {
            let placed = self
                .player_id(character)
                .and_then(|id| self.players.get(id));
            let by = placed.map(|placed| PartyMember::of(&placed.player));
            let room_team = placed
                .and_then(|placed| room_party_team(&self.session.content, placed.player.room));
            // A character whose id fits no wire is in no party.
            let Some(Ok(by)) = by else {
                continue;
            };
            // RE E3: in a room whose event forms the parties, the member joins its team's first (World does it).
            let joined = room_team.is_none_or(|team| {
                self.send_party_command(by.clone(), PartyCommand::JoinRoomParty { team })
            });
            if !joined || !self.send_party_command(by, PartyCommand::Resync) {
                self.parties.unasked.insert(character);
            }
        }
    }

    fn show_waiting_invites(&mut self) {
        if self.parties.invites.is_empty() {
            return;
        }
        let (now, lifetime) = (self.tick_at, self.parties.rules.invite_lifetime);
        self.parties
            .invites
            .retain(|_, waiting| now.saturating_duration_since(waiting.since) < lifetime);
        let ready: Vec<(CharacterId, PlayerId)> = self
            .parties
            .invites
            .keys()
            .filter_map(|character| Some((*character, self.player_id(*character)?)))
            .filter(|(_, id)| self.joined_link(*id).is_some())
            .collect();
        for (character, id) in ready {
            if let Some(waiting) = self.parties.invites.remove(&character) {
                self.queue_party_calls(id, vec![wire::invite(&waiting.invite)]);
            }
        }
    }

    /// Sends the whole party to each member here whose current client has not seen it.
    fn show_rosters(&mut self) {
        let due: Vec<(CharacterId, PlayerId, UdpLinkId)> = self
            .parties
            .members
            .iter()
            .filter_map(|(character, membership)| {
                let id = self.player_id(*character)?;
                let link = self.joined_link(id)?;
                (membership.roster_on != Some(link)).then_some((*character, id, link))
            })
            .collect();
        for (character, id, link) in due {
            let Some(view) = self.parties.view_of(character) else {
                continue;
            };
            let rep_ids = self.rep_ids_for(id, view);
            let roster = wire::roster(view, |member| {
                rep_ids
                    .get(&member.character)
                    .copied()
                    .unwrap_or(wire::NOT_SEEN)
            });
            let mut calls = vec![roster];
            calls.extend(self.depots_of(view));
            self.queue_party_calls(id, calls);
            if let Some(membership) = self.parties.members.get_mut(&character) {
                membership.roster_on = Some(link);
            }
        }
    }

    /// Tells the members here and World what changed about each member here.
    fn report_members(&mut self) {
        let now = self.tick_at;
        let interval = self.parties.rules.vitals_interval;
        let members: Vec<CharacterId> = self.parties.members.keys().copied().collect();
        for character in members {
            let Some(player) = self
                .player_id(character)
                .and_then(|id| self.players.get(id))
                .map(|placed| &placed.player)
            else {
                continue;
            };
            let Some(membership) = self.parties.members.get_mut(&character) else {
                continue;
            };
            let vitals = PartyVitals::of(player);
            let party = membership.party;
            let records =
                wire::vitals_changes(membership.told.player_id, &membership.shown, &vitals);
            membership.shown = vitals;
            let command = if !membership.told.shows(player) {
                Some(PartyCommand::Refresh)
            } else if membership.told.vitals != vitals
                && membership
                    .vitals_sent_at
                    .is_none_or(|at| now.saturating_duration_since(at) >= interval)
            {
                Some(PartyCommand::Vitals(vitals))
            } else {
                None
            };
            // Built only for a command: the name is copied.
            let command =
                command.and_then(|command| Some((command, PartyMember::of(player).ok()?)));
            if !records.is_empty() {
                if let Some(member) = self
                    .parties
                    .views
                    .get_mut(&party)
                    .and_then(|view| view.member_mut(character))
                {
                    member.vitals = vitals;
                }
                self.tell_party(character, party, &records);
            }
            // What was not taken is due again in the next tick.
            if let Some((command, current)) = command
                && self.send_party_command(current.clone(), command)
                && let Some(membership) = self.parties.members.get_mut(&character)
            {
                membership.told = current;
                membership.vitals_sent_at = Some(now);
            }
        }
    }

    /// The player `character` left the instance (apply phase). Its place in the party is World's to
    /// keep; a logout gives it up (`guessed`).
    pub(in crate::instance) fn party_player_left(
        &mut self,
        player: &crate::player::Player,
        reason: LeaveReason,
    ) {
        let character = player.character;
        self.parties.unasked.remove(&character);
        self.parties.invites.remove(&character);
        self.parties.requests.remove(&character);
        if self.parties.members.remove(&character).is_none() {
            return;
        }
        self.parties.drop_unused();
        if reason == LeaveReason::Logout
            && let Ok(by) = PartyMember::of(player)
            && !self.send_party_command(by, PartyCommand::Leave)
        {
            tracing::debug!(
                character_id = character.0,
                "party leave of a logout not taken: the place is kept for its time"
            );
        }
    }
}

/// The team whose room party a member of `seat` joins (RE E3): its team in a room of a team war whose settings say the
/// server forms the parties (`forms_room_parties`, Crystal Fortress War); `None` elsewhere.
fn room_party_team(
    content: &ro_content::Content,
    seat: Option<crate::world::RoomSeat>,
) -> Option<u8> {
    let seat = seat?;
    let team = seat.team?;
    let definition = content.events.definition(seat.event)?;
    match &definition.config {
        ro_content::event::config::EventConfig::TeamWar(config) if config.forms_room_parties => {
            Some(team.get())
        }
        _ => None,
    }
}
