//! The parties of an instance's players (plan Phase 5 Task 7, [`crate::party`]): a read-only copy of
//! what World owns, the way of a client's request to World, and what the members' clients are told.
//!
//! **The copy** holds the parties with at least one player here. It changes only with World's inputs,
//! in the apply phase, except for the health and mana of the players here, which are read from the
//! players themselves. World sends in order, so an older version can only be a mistake: it is ignored.
//!
//! **A player that enters** brings no party with it. The instance asks World for its state
//! ([`PartyCommand::Resync`]) once the player is in, so a change World made while the player was between
//! two instances is in the answer.
//!
//! **The client's frames.** The calls go to the player's own PlayerState, which exists only after its
//! UDP join. So the instance remembers on which UDP link it showed the whole party; a player whose
//! current link has not seen it gets the roster as soon as the join is written, and only from then on
//! the single changes. An invite waits for the join the same way.
//!
//! Beside this file: World's updates and the states of entered players (`party/updates.rs`), the damage
//! meter (`party/meter.rs`), the skill depot of the party list
//! (`party/depot.rs`), the party target (`party/target.rs`) and the members' worn durations
//! (`party/durations.rs`).
//!
//! The party pass (`party/pass.rs`) runs once at the end of apply and sends what became due: the question of an
//! entered player, a member's new facts, its health and mana (to the members here at once, to World at
//! most once per [`PartyRules::vitals_interval`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ro_protocol::TcpMessage;
use ro_util::CharacterId;

use super::{Instance, InstanceInput};
use crate::moderation::punishment::Forbidden;
use crate::party::durations::WornDurations;
use crate::party::wire::PartyCall;
use crate::party::{
    PartyCommand, PartyEffect, PartyId, PartyInvite, PartyMember, PartyRefusal, PartyRequest,
    PartyRules, PartyView, PartyVitals,
};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::UdpLinkId;

mod depot;
mod durations;
mod meter;
mod pass;
mod target;
mod updates;

/// The party requests of one client that one [`REQUEST_WINDOW`] serves (`guessed`, our bound): World's
/// queue carries the logins too.
const REQUESTS_PER_WINDOW: u32 = 10;
/// See [`REQUESTS_PER_WINDOW`].
const REQUEST_WINDOW: Duration = Duration::from_secs(1);

/// A player here that is in a party.
#[derive(Debug)]
struct Membership {
    party: PartyId,
    /// The player as World was last told; World's copy where it was not told yet.
    told: PartyMember,
    /// When its health and mana last went to World.
    vitals_sent_at: Option<Instant>,
    /// The health and mana the members here were last shown.
    shown: PartyVitals,
    /// The UDP link whose client was sent the whole party.
    roster_on: Option<UdpLinkId>,
    /// The worn durations the members here were last shown (`party/durations.rs`).
    worn: WornDurations,
    /// When they were last shown.
    worn_sent_at: Option<Instant>,
}

/// An invite whose popup waits for the player's UDP join.
#[derive(Debug)]
struct WaitingInvite {
    invite: PartyInvite,
    since: Instant,
}

/// The party side of an instance (see the module documentation).
#[derive(Debug, Default)]
pub(super) struct Parties {
    rules: PartyRules,
    views: BTreeMap<PartyId, PartyView>,
    members: BTreeMap<CharacterId, Membership>,
    invites: BTreeMap<CharacterId, WaitingInvite>,
    /// The entered players World has not been asked about yet.
    unasked: BTreeSet<CharacterId>,
    /// The start of each client's request window and the requests in it.
    requests: BTreeMap<CharacterId, (Instant, u32)>,
    /// The damage meter of the members here (Phase 6 Task 9).
    meter: crate::party::meter::Meter,
}

impl Parties {
    /// `character` entered the instance.
    pub(super) fn entered(&mut self, character: CharacterId) {
        self.unasked.insert(character);
    }

    /// Counts a request of `character` at `now`; how many its window holds with it.
    fn count_request(&mut self, character: CharacterId, now: Instant) -> u32 {
        let window = self.requests.entry(character).or_insert((now, 0));
        if now.saturating_duration_since(window.0) >= REQUEST_WINDOW {
            *window = (now, 0);
        }
        window.1 = window.1.saturating_add(1);
        window.1
    }

    fn view_of(&self, character: CharacterId) -> Option<&PartyView> {
        self.views.get(&self.members.get(&character)?.party)
    }

    /// Forgets the parties no player here is in any more.
    fn drop_unused(&mut self) {
        let members = &self.members;
        self.views
            .retain(|id, _| members.values().any(|member| member.party == *id));
    }
}

impl Instance {
    /// The party of `character` if it plays here, as World last told it.
    pub fn party_of(&self, character: CharacterId) -> Option<&PartyView> {
        self.parties.view_of(character)
    }

    /// The members of the party of `character` that play in this instance, itself among them, the
    /// longest-standing first. Empty for a player without a party.
    pub fn party_members_here(&self, character: CharacterId) -> Vec<PlayerId> {
        self.party_of(character)
            .into_iter()
            .flat_map(|view| &view.members)
            .filter_map(|member| self.player_id(member.character))
            .filter(|id| self.players.get(*id).is_some_and(takes_part_here))
            .collect()
    }

    /// Whether the players of both nations may be in one party here. No zone of this phase allows it;
    /// the Crystal Fortress War does (Phase 7).
    fn mixes_nations_in_parties(&self) -> bool {
        false
    }

    /// Sends World a command of the player `by` without waiting; `false` when it was not taken. An
    /// instance without World has no parties: the command is dropped as taken.
    fn send_party_command(&self, by: PartyMember, command: PartyCommand) -> bool {
        self.session
            .transfers
            .parties()
            .is_none_or(|world| world.send(by, command))
    }

    /// Apply phase: a party input of World or a request of a client.
    pub(super) fn apply_party(&mut self, effect: PartyEffect) {
        match effect {
            PartyEffect::Input(index) => {
                let Some(slot) = self.inputs.get_mut(index.get()) else {
                    return;
                };
                if !matches!(slot, Some(InstanceInput::Party(_))) {
                    return;
                }
                if let Some(InstanceInput::Party(input)) = slot.take() {
                    self.party_input(input);
                }
            }
            PartyEffect::Request { player, request } => self.party_request(player, request),
            PartyEffect::Target { player, target_id } => self.party_target(player, target_id),
        }
    }

    /// `autoParty` of the player `id`: a bare trigger (no parameter on the wire) of the automatic group search,
    /// which picks from the seeking pool (`docs/phase-9/re-p7-t14-autoparty-seeking.md`). Its queue (TCP 0x41) and
    /// answer (`ClientShowMatchMakingWidget`) are not settled (`docs/phase-6/re-party.md` P6-R5 (a)), so nothing is
    /// served (R-PROTO-1). Counted with the party requests, so a flood is one violation; otherwise logged.
    pub(super) fn on_auto_party(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        let asked = self.parties.count_request(character, now);
        if asked > REQUESTS_PER_WINDOW {
            if asked == REQUESTS_PER_WINDOW + 1 {
                self.record_client_violation(
                    id,
                    ViolationKind::FloodRate,
                    Severity::Low,
                    "group search requests too fast",
                );
            }
            return;
        }
        tracing::info!(
            character_id = character.0,
            "group search asked: its answer is not settled, nothing is served"
        );
    }

    /// Counts a party request of `character` at `now`: whether the window still serves it. The first request
    /// beyond it records one `FloodRate` violation with `detail`; the rest of the window is dropped silently
    /// (P9-412, as `party_request` does).
    fn party_request_allowed(
        &mut self,
        character: CharacterId,
        now: Instant,
        detail: &'static str,
    ) -> bool {
        let asked = self.parties.count_request(character, now);
        if asked > REQUESTS_PER_WINDOW {
            if asked == REQUESTS_PER_WINDOW + 1 {
                self.record_violation(&Violation {
                    kind: ViolationKind::FloodRate,
                    severity: Severity::Low,
                    context: ViolationContext {
                        character: Some(character),
                        opcode: None,
                        detail,
                    },
                });
            }
            return false;
        }
        true
    }

    fn party_request(&mut self, id: PlayerId, request: PartyRequest) {
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        let character = placed.player.character;
        let by = PartyMember::of(&placed.player);
        let asked = self.parties.count_request(character, now);
        if asked > REQUESTS_PER_WINDOW {
            // One line per window, however many follow.
            if asked == REQUESTS_PER_WINDOW + 1 {
                self.record_client_violation(
                    id,
                    ViolationKind::FloodRate,
                    Severity::Low,
                    "party requests too fast",
                );
            }
            return;
        }
        let is_new_party = matches!(request, PartyRequest::Invite(_) | PartyRequest::Accept(_));
        if is_new_party && self.is_refused(id, Forbidden::Party) {
            return;
        }
        let command = request.command(self.mixes_nations_in_parties());
        match by {
            Ok(by) => {
                if !self.send_party_command(by, command) {
                    self.party_refused(character, PartyRefusal::Busy);
                }
            }
            Err(refusal) => {
                tracing::error!(
                    character_id = character.0,
                    "character id beyond the wire: no party possible"
                );
                self.party_refused(character, refusal);
            }
        }
    }

    /// Queues `records` about `who` for the members of `party` here but `who` itself.
    fn tell_party(&mut self, who: CharacterId, party: PartyId, records: &[TcpMessage]) {
        if records.is_empty() {
            return;
        }
        let others: Vec<PlayerId> = self
            .parties
            .members
            .iter()
            .filter(|(character, member)| member.party == party && **character != who)
            .filter_map(|(character, _)| self.player_id(*character))
            .collect();
        for other in others {
            for record in records {
                self.queue_tcp(other, record.clone());
            }
        }
    }

    /// Queues `call` about the player `id` for it and for the members of its party here; nothing without a
    /// party.
    pub(super) fn tell_party_call(&mut self, id: PlayerId, call: &PartyCall) {
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        for member in self.party_members_here(character) {
            self.queue_party_calls(member, vec![call.clone()]);
        }
    }

    /// Sends the members here what the player `id` is told about itself (its s2c 0x08/0x03): the other
    /// members show it on its frame.
    pub(super) fn tell_party_members(&mut self, id: PlayerId, record: &TcpMessage) {
        let Some(who) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        if let Some(party) = self.parties.members.get(&who).map(|member| member.party) {
            self.tell_party(who, party, std::slice::from_ref(record));
        }
    }

    /// The players here show their own health and mana, not World's copy.
    fn read_vitals_here(&self, view: &mut PartyView) {
        for member in &mut view.members {
            if let Some(placed) = self
                .player_id(member.character)
                .and_then(|id| self.players.get(id))
            {
                member.vitals = PartyVitals::of(&placed.player);
            }
        }
    }

    /// Puts the player into the party `view`, as World sent it, or into none, and tells everyone who
    /// sees it.
    fn set_membership(&mut self, character: CharacterId, id: PlayerId, view: Option<&PartyView>) {
        let Some((shown, worn)) = self.players.get(id).map(|placed| {
            (
                PartyVitals::of(&placed.player),
                WornDurations::of(&placed.player.inventory),
            )
        }) else {
            return;
        };
        match view.and_then(|view| Some((view.id, view.member(character)?))) {
            Some((party, member)) => {
                let kept = self
                    .parties
                    .members
                    .get(&character)
                    .is_some_and(|membership| membership.party == party);
                if !kept {
                    self.parties.members.insert(
                        character,
                        Membership {
                            party,
                            told: member.clone(),
                            vitals_sent_at: None,
                            shown,
                            roster_on: None,
                            worn,
                            worn_sent_at: None,
                        },
                    );
                }
                // Whoever is in a party can accept no invite.
                self.parties.invites.remove(&character);
            }
            None => {
                self.parties.members.remove(&character);
            }
        }
        self.keep_meter();
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let tag = view.and_then(|view| placed.player.tag_in(view));
        if placed.player.party == tag {
            return;
        }
        placed.player.party = tag;
        let record = TcpMessage::PartyMembershipSet(placed.player.party_membership());
        self.queue_tcp(id, record.clone());
        for viewer in self.observers_of(UnitRef::Player(id)) {
            if viewer != id {
                self.queue_tcp(viewer, record.clone());
            }
        }
    }

    /// The player's UDP link once its join is written.
    pub(super) fn joined_link(&self, id: PlayerId) -> Option<UdpLinkId> {
        self.udp_session(id)
            .filter(|session| session.is_joined())
            .map(|session| session.link())
    }

    /// Whether the client of the player shows the frames of `party`.
    fn frames_shown(&self, character: CharacterId, id: PlayerId, party: PartyId) -> bool {
        let shown = self
            .parties
            .members
            .get(&character)
            .filter(|membership| membership.party == party)
            .and_then(|membership| membership.roster_on);
        shown.is_some() && shown == self.joined_link(id)
    }

    /// The replication ids of the members of `view` for the client of `viewer`: a member it does not see
    /// has none (`MMOPartyFrame.RepID`).
    fn rep_ids_for(&self, viewer: PlayerId, view: &PartyView) -> BTreeMap<CharacterId, i64> {
        let Some(sight) = self.players.get(viewer) else {
            return BTreeMap::new();
        };
        view.members
            .iter()
            .filter_map(|member| {
                let id = self.player_id(member.character)?;
                let seen = id == viewer || sight.visible().contains(UnitRef::Player(id));
                let irep = self.players.get(id)?.player.actor_id.irep();
                seen.then_some((member.character, irep))
            })
            .collect()
    }

    fn queue_party_calls(&mut self, id: PlayerId, calls: Vec<PartyCall>) {
        if let Some(session) = self.udp_session_mut(id) {
            for call in calls {
                session.queue_party_call(call);
            }
        }
    }
}

/// Whether a party member that plays here takes part in what the party does here: not one that is leaving
/// (its exchanges still wait) nor one whose zone transfer or channel change is under way (P9-408, K223 (3),
/// plan T7b). The one rule of the party's heals, buffs, warps, records and shares.
pub(super) fn takes_part_here(placed: &super::InstancePlayer) -> bool {
    !placed.is_leaving() && !placed.transfer_pending()
}
