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
//! The party pass (`party/pass.rs`) runs once at the end of apply and sends what became due: the question of an
//! entered player, a member's new facts, its health and mana (to the members here at once, to World at
//! most once per [`PartyRules::vitals_interval`]).

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use ro_protocol::TcpMessage;
use ro_protocol::enums::EPlayerStateMessageType;
use ro_util::CharacterId;

use super::{Instance, InstanceInput};
use crate::moderation::punishment::Forbidden;
use crate::party::wire::{self, PartyCall};
use crate::party::{
    PartyCause, PartyCommand, PartyEffect, PartyEnd, PartyId, PartyInput, PartyInvite, PartyMember,
    PartyRefusal, PartyRequest, PartyRules, PartyState, PartyUpdate, PartyView, PartyVitals,
};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::UdpLinkId;

mod pass;

/// The party requests of one client that one [`REQUEST_WINDOW`] serves (`guessed`, our bound): World's
/// queue carries the logins too.
const REQUESTS_PER_WINDOW: u32 = 10;
/// The low half of an IRep, the part c2s 0x27/0x31 carries.
const LOW_32_BITS: i64 = 0xFFFF_FFFF;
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

    /// `autoParty` of the player `id`: the group search, whose queue (TCP 0x41) and answer
    /// (`ClientShowMatchMakingWidget`) are Phase 7's (`docs/phase-6/re-party.md` P6-R5 (a)). Counted with the
    /// party requests, so a flood is one violation; otherwise logged and left to Phase 7.
    pub(super) fn on_auto_party(&mut self, id: PlayerId) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        let asked = self.parties.count_request(character, now);
        if asked > REQUESTS_PER_WINDOW {
            if asked == REQUESTS_PER_WINDOW + 1 {
                self.record_violation(&Violation {
                    kind: ViolationKind::FloodRate,
                    severity: Severity::Low,
                    context: ViolationContext {
                        character: Some(character),
                        opcode: None,
                        detail: "group search requests too fast",
                    },
                });
            }
            return;
        }
        tracing::info!(
            character_id = character.0,
            "group search asked: its queue is not built before Phase 7"
        );
    }

    /// c2s 0x27/0x31 of the player `id`: when a monster it sees has an IRep whose low 32 bits are `target_id`,
    /// the party's members here, the player among them, hear it verbatim as s2c 0x27/0x31 (RE batch 17). The
    /// frame's registry is taken as AIRep, the monsters (`guessed`): a player's pawn, an id no monster in view
    /// has, or a player in no party is refused with a log line. Counted with the party requests.
    fn party_target(&mut self, id: PlayerId, target_id: i32) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(|placed| placed.player.character) else {
            return;
        };
        if self.parties.count_request(character, now) > REQUESTS_PER_WINDOW {
            return;
        }
        if self.parties.view_of(character).is_none() {
            tracing::debug!(character_id = character.0, "party target without a party");
            return;
        }
        let wanted = u32::from_ne_bytes(target_id.to_ne_bytes());
        let low = |irep: i64| u32::try_from(irep & LOW_32_BITS).ok();
        let seen = self
            .npcs
            .iter()
            .filter(|(_, npc)| low(npc.actor_id.irep()) == Some(wanted))
            .any(|(key, _)| self.observers_of(UnitRef::Npc(key)).contains(&id));
        if !seen {
            tracing::debug!(
                character_id = character.0,
                target_id,
                "party target that names no monster in view"
            );
            return;
        }
        let record = TcpMessage::PartyTargetSet(ro_protocol::tcp::PartyTargetSet { target_id });
        for member in self.party_members_here(character) {
            self.queue_tcp(member, record.clone());
        }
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
                self.record_violation(&Violation {
                    kind: ViolationKind::FloodRate,
                    severity: Severity::Low,
                    context: ViolationContext {
                        character: Some(character),
                        opcode: None,
                        detail: "party requests too fast",
                    },
                });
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

    fn party_input(&mut self, input: PartyInput) {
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

    fn party_refused(&mut self, character: CharacterId, reason: PartyRefusal) {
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

    /// The buff of `magic` landed on the player `id`: in a party, its icon comes to the party list of the
    /// player and of the members here (`Client_SyncPartySkillDepot`, Phase 6 Task 7; the members elsewhere
    /// are not told, `guessed`).
    pub(super) fn party_icon_on(&mut self, id: PlayerId, magic: ro_content::MagicId) {
        let Some(player_id) = self
            .players
            .get(id)
            .and_then(|placed| i32::try_from(placed.player.character.0).ok())
        else {
            return;
        };
        self.tell_party_call(id, &wire::depot(player_id, magic.0, false));
    }

    /// The running buffs of each member of `view` here, for the party list of a client that is shown the
    /// whole party (`Client_SyncAllPartySkillDepot`, one call per member that has one).
    pub(super) fn depots_of(&self, view: &PartyView) -> Vec<PartyCall> {
        view.members
            .iter()
            .filter_map(|member| {
                let placed = self
                    .player_id(member.character)
                    .and_then(|id| self.players.get(id))?;
                let skills: Vec<i32> = placed.player.unit.buffs.iter().map(|b| b.magic.0).collect();
                (!skills.is_empty()).then(|| wire::depot_all(member.player_id, skills))
            })
            .collect()
    }

    /// The wall clock.
    fn meter_time(&self) -> jiff::Timestamp {
        jiff::Timestamp::from_millisecond(self.clock.unix_millis())
            .unwrap_or(jiff::Timestamp::UNIX_EPOCH)
    }

    /// The meter counts exactly the party members here from now on.
    fn keep_meter(&mut self) {
        let at = self.meter_time();
        let members: BTreeSet<CharacterId> = self
            .parties
            .members
            .keys()
            .copied()
            .filter(|character| self.player_id(*character).is_some())
            .collect();
        self.parties.meter.keep(&members, at);
    }

    /// Apply phase: `from` did `applied` damage to `to` (HP before less HP after), and killed it when `kills`
    /// (Phase 6 Task 9): the meter counts a player in a party; a damage to itself is not counted.
    pub(super) fn meter_hit(
        &mut self,
        from: Option<UnitRef>,
        to: UnitRef,
        applied: i32,
        kills: bool,
    ) {
        use crate::party::meter::Side;
        let at = self.meter_time();
        let side = |unit: UnitRef| match unit {
            UnitRef::Player(_) => Side::Player,
            _ => Side::Monster,
        };
        let character = |unit: Option<UnitRef>| match unit {
            Some(UnitRef::Player(id)) => self.players.get(id).map(|p| p.player.character),
            _ => None,
        };
        let (attacker, victim) = (character(from.filter(|f| *f != to)), character(Some(to)));
        if let Some(attacker) = attacker {
            self.parties.meter.record(attacker, None, applied, at);
            if kills {
                self.parties.meter.killed(attacker, side(to));
            }
        }
        if kills
            && let Some(victim) = victim
            && let Some(killer) = from.filter(|f| *f != to)
        {
            self.parties.meter.died(victim, side(killer));
        }
    }

    /// A request of the meter window of the player `id` (Phase 6 Task 9): the answer, at most one a second,
    /// goes to the player alone; a reset by the leader starts the whole party's counts again, by another
    /// member only its own (`guessed`). A player in no party gets nothing.
    pub(super) fn on_meter_request(
        &mut self,
        id: PlayerId,
        request: crate::party::meter::MeterRequest,
    ) {
        use crate::party::meter::{MeterRequest, sync};
        let now = self.tick_at;
        let at = self.meter_time();
        let Some((character, zone)) = self
            .players
            .get(id)
            .map(|placed| (placed.player.character, placed.player.server_zone))
        else {
            return;
        };
        let Some(view) = self.parties.view_of(character).cloned() else {
            return;
        };
        self.keep_meter();
        match request {
            MeterRequest::Reset => self.parties.meter.reset_by(character, &view, at),
            MeterRequest::Get => {
                if !self.parties.meter.answers(character, now) {
                    return;
                }
                let shown = self.parties.meter.snapshot(&view, at);
                let call = PartyCall::Meter(Box::new(sync(&shown, at, zone)));
                self.queue_party_calls(id, vec![call]);
            }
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
        let Some(shown) = self
            .players
            .get(id)
            .map(|placed| PartyVitals::of(&placed.player))
        else {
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
