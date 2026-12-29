//! What World tells the instance about its parties (P9-411: moved from `instance/party.rs`): its updates, the
//! state of an entered player, the health and mana of members elsewhere, and its refusals.

use std::collections::BTreeSet;

use ro_protocol::TcpMessage;
use ro_protocol::enums::EPlayerStateMessageType;
use ro_util::CharacterId;

use super::super::Instance;
use super::WaitingInvite;
use crate::party::wire;
use crate::party::{
    PartyCause, PartyEnd, PartyId, PartyInput, PartyInvite, PartyRefusal, PartyState, PartyUpdate,
    PartyView, PartyVitals,
};
use crate::unit::PlayerId;

impl Instance {
    pub(super) fn party_input(&mut self, input: PartyInput) {
        match input {
            PartyInput::Update(PartyUpdate::Invited { invite, to }) => {
                self.party_invited(to, invite);
            }
            PartyInput::Update(PartyUpdate::Declined { name, to, .. }) => {
                if let Some(id) = self.player_id(to) {
                    self.queue_tcp(id, wire::line(EPlayerStateMessageType::PartyDecline, &name));
                }
            }
            PartyInput::Update(PartyUpdate::Changed { view, cause, who }) => {
                self.party_changed(view, cause, who);
            }
            PartyInput::Update(PartyUpdate::Ended { id, end, .. }) => self.party_ended(id, end),
            PartyInput::State(states) => {
                // What each player knew, before the first state replaces a party they share.
                let known: Vec<Option<PartyView>> = states
                    .iter()
                    .map(|state| self.party_of(state.character).cloned())
                    .collect();
                for (state, old) in states.into_iter().zip(known) {
                    self.party_state(state, old);
                }
            }
            PartyInput::Vitals { party, who, vitals } => self.member_vitals(party, who, vitals),
            PartyInput::Refused { by, reason } => self.party_refused(by, reason),
        }
    }

    pub(super) fn party_refused(&mut self, character: CharacterId, reason: PartyRefusal) {
        if let Some(id) = self.player_id(character) {
            self.queue_tcp(id, wire::refusal_line(reason.text()));
        }
    }

    fn party_invited(&mut self, to: CharacterId, invite: PartyInvite) {
        let since = self.tick_at;
        if self.player_id(to).is_some() {
            self.parties
                .invites
                .insert(to, WaitingInvite { invite, since });
        }
    }

    /// The players here that are in `view` or were in it.
    fn concerned_here(&self, view: &PartyView) -> Vec<(CharacterId, PlayerId)> {
        self.parties
            .members
            .iter()
            .filter(|(_, member)| member.party == view.id)
            .map(|(character, _)| *character)
            .chain(view.members.iter().map(|member| member.character))
            .collect::<BTreeSet<CharacterId>>()
            .into_iter()
            .filter_map(|character| Some((character, self.player_id(character)?)))
            .collect()
    }

    /// World changed a party.
    fn party_changed(&mut self, told: PartyView, cause: PartyCause, who: CharacterId) {
        let mut view = told.clone();
        let old = self.parties.views.get(&view.id).cloned();
        if old.as_ref().is_some_and(|old| old.version >= view.version) {
            tracing::debug!(party_id = view.id.0, "older party change ignored");
            return;
        }
        let concerned = self.concerned_here(&view);
        if concerned.is_empty() {
            return;
        }
        self.read_vitals_here(&mut view);
        self.parties.views.insert(view.id, view.clone());
        let line = wire::cause_line(cause).and_then(|kind| {
            let member = view
                .member(who)
                .or_else(|| old.as_ref().and_then(|old| old.member(who)))?;
            Some(wire::line(kind, &member.name))
        });
        // The change may carry newer health of the members in other instances (a level-up does).
        let elsewhere: Vec<TcpMessage> = old
            .iter()
            .flat_map(|old| &old.members)
            .filter(|before| self.player_id(before.character).is_none())
            .filter_map(|before| Some((before, view.member(before.character)?)))
            .flat_map(|(before, after)| {
                wire::vitals_changes(after.player_id, &before.vitals, &after.vitals)
            })
            .collect();
        for (character, id) in concerned {
            let had_frames = self.frames_shown(character, id, view.id);
            let is_member = view.holds(character);
            match &old {
                Some(old) if had_frames && is_member => {
                    let rep_ids = self.rep_ids_for(id, &view);
                    let calls = wire::changes(old, &view, cause, who, |member| {
                        rep_ids
                            .get(&member.character)
                            .copied()
                            .unwrap_or(wire::NOT_SEEN)
                    });
                    self.queue_party_calls(id, calls);
                    for record in &elsewhere {
                        self.queue_tcp(id, record.clone());
                    }
                }
                Some(old) if had_frames => {
                    self.queue_party_calls(id, old.members.iter().map(wire::remove).collect());
                }
                // The pass sends the whole party, or there is nothing to take away.
                _ => {}
            }
            self.set_membership(character, id, is_member.then_some(&told));
            if let Some(line) = &line {
                self.queue_tcp(id, line.clone());
            }
        }
        self.parties.drop_unused();
    }

    fn party_ended(&mut self, party: PartyId, end: PartyEnd) {
        let Some(view) = self.parties.views.remove(&party) else {
            return;
        };
        let line = match end {
            PartyEnd::Disbanded => view
                .member(view.leader)
                .map(|leader| wire::line(EPlayerStateMessageType::PartyDisband, &leader.name)),
            // The line of the last departure said it.
            PartyEnd::TooFew => None,
        };
        for (character, id) in self.concerned_here(&view) {
            if self.frames_shown(character, id, party) {
                self.queue_party_calls(id, view.members.iter().map(wire::remove).collect());
            }
            self.set_membership(character, id, None);
            if let Some(line) = &line {
                self.queue_tcp(id, line.clone());
            }
        }
    }

    /// World's state of one player replaces what the instance knew. A party the player's client has not
    /// seen this way is shown as a whole.
    fn party_state(&mut self, state: PartyState, old: Option<PartyView>) {
        let PartyState {
            character,
            party,
            invite,
        } = state;
        let Some(id) = self.player_id(character) else {
            return;
        };
        match invite {
            Some(invite) => self.party_invited(character, invite),
            None => {
                self.parties.invites.remove(&character);
            }
        }
        let same = match (&old, &party) {
            (None, None) => true,
            (Some(old), Some(new)) => (old.id, old.version) == (new.id, new.version),
            _ => false,
        };
        if !same
            && let Some(old) = &old
            && self.frames_shown(character, id, old.id)
        {
            self.queue_party_calls(id, old.members.iter().map(wire::remove).collect());
        }
        if let Some(mut view) = party {
            if !same {
                // Its frames are gone: the pass shows the whole party.
                self.parties.members.remove(&character);
            }
            self.set_membership(character, id, Some(&view));
            self.read_vitals_here(&mut view);
            self.parties.views.insert(view.id, view);
        } else {
            self.set_membership(character, id, None);
        }
        self.parties.drop_unused();
    }

    /// The health and mana of a member in another instance.
    fn member_vitals(&mut self, party: PartyId, who: CharacterId, vitals: PartyVitals) {
        if self.player_id(who).is_some() {
            return;
        }
        let Some(member) = self
            .parties
            .views
            .get_mut(&party)
            .and_then(|view| view.member_mut(who))
        else {
            return;
        };
        let records = wire::vitals_changes(member.player_id, &member.vitals, &vitals);
        member.vitals = vitals;
        self.tell_party(who, party, &records);
    }
}
