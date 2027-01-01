//! The parties in World (plan Phase 5 Task 7, [`crate::party`]): the commands of the instances and
//! services, what World knows of the players the [`PartyBook`](crate::party::PartyBook) does not, and
//! the way of every change to the instances that hold a member.
//!
//! **Order.** World puts a party input into an instance's queue from its own task with `try_send`, not
//! from a spawned one, so the inputs of one instance arrive in the order of the changes. It never waits
//! for a queue.
//!
//! **An instance whose queue is full** misses the input. World notes the characters it was about
//! (`party_behind`), sends that instance no further change, and gives it the state of those characters
//! ([`PartyInput::State`], one input) as soon as its queue has room: at the next party change, or on
//! World's party clock ([`PARTY_CLOCK`]). The state holds everything that happened meanwhile. Lost with
//! the input are only chat lines and refusal texts.
//!
//! **Time.** The clock runs only while an invite is open, a member is away or an instance is behind. A
//! member whose next admission is under way keeps its place however long the character's load takes.

use super::{World, WorldError};
use crate::instance::{InstanceId, InstanceInput};
use crate::party::{
    PartyCommand, PartyInput, PartyMember, PartyRefusal, PartyUpdate, PartyView, PartyVitals,
    RoomTeam,
};
use crate::world::ChannelKey;
use ro_db::CharacterRepo;
use ro_util::CharacterId;
use std::collections::BTreeSet;
use std::time::{Duration, Instant};
use tokio::sync::mpsc::error::TrySendError;
use tokio::sync::oneshot;

/// How often World looks for party members and invites whose time is over and for instances to catch
/// up, while there is any.
pub(super) const PARTY_CLOCK: Duration = Duration::from_secs(1);

/// Answers a party command: World's side of it, then the party's.
pub(super) type PartyReply = oneshot::Sender<Result<Result<(), PartyRefusal>, WorldError>>;

impl<C: CharacterRepo + 'static> World<C> {
    /// Whether the party clock has something to do.
    pub(super) fn party_clock_runs(&self) -> bool {
        self.parties.is_waiting() || !self.party_behind.is_empty()
    }

    /// One tick of the party clock.
    pub(super) fn on_party_clock(&mut self) {
        let now = self.clock.now();
        self.sweep_parties(now);
        let behind: Vec<InstanceId> = self.party_behind.keys().copied().collect();
        for instance in behind {
            self.catch_up(instance, now);
        }
    }

    /// Carries out `command` of `by`. The answer goes to `reply`; without one (an instance's command) a
    /// refused request of the player goes back to its instance.
    pub(super) fn party_command(
        &mut self,
        by: PartyMember,
        command: PartyCommand,
        reply: Option<PartyReply>,
        now: Instant,
    ) {
        let sender = by.character;
        let is_request = command.is_request();
        let result = self.run_party_command(by, command, now);
        if let Err(reason) = result {
            tracing::debug!(
                character_id = sender.0,
                %reason,
                "party command refused"
            );
        }
        match (reply, result) {
            (Some(reply), result) => {
                let _ = reply.send(Ok(result));
            }
            (None, Err(reason)) if is_request => {
                if let Some((instance, _)) = self.party_place(sender) {
                    self.send_party(
                        instance,
                        PartyInput::Refused { by: sender, reason },
                        [],
                        now,
                    );
                }
            }
            (None, _) => {}
        }
    }

    fn run_party_command(
        &mut self,
        mut by: PartyMember,
        command: PartyCommand,
        now: Instant,
    ) -> Result<(), PartyRefusal> {
        self.sweep_parties(now);
        // The instance a late command came from may not be the sender's any more: World's own record says
        // where it plays.
        let (instance, channel) = self
            .party_place(by.character)
            .ok_or(PartyRefusal::NotPlaying)?;
        by.channel = Some(channel);
        by.player_id = PartyMember::wire_id(by.character)?;
        match &command {
            PartyCommand::Invite { to, mixed_nations } if *to != by.character => {
                self.may_be_invited(by.character, *to, *mixed_nations)?;
            }
            PartyCommand::Vitals(vitals) => {
                self.party_vitals(by.character, *vitals, now);
                return Ok(());
            }
            // RE E3: the room's team party, only in a room World opened (a stray one changes nothing).
            PartyCommand::JoinRoomParty { team } => {
                if self.is_room(instance) {
                    let room = RoomTeam {
                        instance,
                        team: *team,
                    };
                    let updates = self.parties.join_room_party(room, &by);
                    self.publish_parties(updates, now);
                }
                return Ok(());
            }
            PartyCommand::Resync => {
                let state = self.parties.state_of(by.character, now);
                self.send_party(
                    instance,
                    PartyInput::State(vec![state]),
                    [by.character],
                    now,
                );
                return Ok(());
            }
            _ => {}
        }
        let updates = self.parties.apply(&by, command, now)?;
        self.publish_parties(updates, now);
        Ok(())
    }

    /// What only World can say about an invited player: it is in the game, in the inviter's zone and channel
    /// (K357 (4): a party plays in one), of the inviter's nation unless the zone mixes them, and has an id the
    /// wire holds.
    fn may_be_invited(
        &self,
        by: CharacterId,
        to: CharacterId,
        mixed_nations: bool,
    ) -> Result<(), PartyRefusal> {
        PartyMember::wire_id(to)?;
        let Some((_, channel)) = self.party_place(to) else {
            return Err(PartyRefusal::TargetNotPlaying);
        };
        if self.party_place(by).is_some_and(|(_, own)| own != channel) {
            return Err(PartyRefusal::OtherChannel);
        }
        let nation = |character| {
            self.player_facts
                .values()
                .find(|facts| facts.character == character)
                .map(|facts| facts.nation)
        };
        if !mixed_nations && nation(by) != nation(to) {
            return Err(PartyRefusal::OtherNation);
        }
        Ok(())
    }

    /// Where `character` plays.
    fn party_place(&self, character: CharacterId) -> Option<(InstanceId, ChannelKey)> {
        let instance = self
            .in_game
            .values()
            .find(|player| player.character == character)?
            .instance;
        Some((instance, self.registry.get(instance)?.key()))
    }

    /// `character` was admitted to `channel`; `is_room`: a room of an event or a dungeon, which keeps the party
    /// (K357: another channel or zone does not).
    pub(super) fn party_entered(
        &mut self,
        character: CharacterId,
        channel: ChannelKey,
        is_room: bool,
        now: Instant,
    ) {
        // First the entry, then the sweep: whoever is admitted in time is not swept.
        let updates = if is_room {
            self.parties.entered_room(character, channel)
        } else {
            self.parties.entered(character, channel)
        };
        self.publish_parties(updates, now);
        self.sweep_parties(now);
    }

    /// The admission of `character` ended.
    pub(super) fn party_left(&mut self, character: CharacterId, now: Instant) {
        let updates = self.parties.left(character, now);
        self.publish_parties(updates, now);
    }

    /// `character` belongs to another nation now.
    pub(super) fn party_nation_changed(&mut self, character: CharacterId, now: Instant) {
        let updates = self.parties.changed_nation(character);
        self.publish_parties(updates, now);
    }

    fn sweep_parties(&mut self, now: Instant) {
        for joining in self.joining.values() {
            self.parties.keep_place(joining.ticket.character, now);
        }
        let updates = self.parties.sweep(now);
        self.publish_parties(updates, now);
    }

    /// Keeps a member's health and mana and passes them to the other members' instances. They are not
    /// caught up when a queue is full: the next ones follow within seconds.
    fn party_vitals(&mut self, who: CharacterId, vitals: PartyVitals, now: Instant) {
        let Some(view) = self.parties.set_vitals(who, vitals) else {
            return;
        };
        let party = view.id;
        let others: Vec<CharacterId> = view
            .members
            .iter()
            .map(|member| member.character)
            .filter(|character| *character != who)
            .collect();
        let own = self.party_place(who).map(|(instance, _)| instance);
        for instance in self.instances_of(&others) {
            // The member's own instance reads the values from its player.
            if Some(instance) != own {
                let input = PartyInput::Vitals { party, who, vitals };
                self.send_party(instance, input, [], now);
            }
        }
    }

    /// Tells the services and every instance concerned what changed, in order.
    fn publish_parties(&mut self, updates: Vec<PartyUpdate>, now: Instant) {
        for update in updates {
            let concerned: Vec<CharacterId> = match &update {
                PartyUpdate::Invited { to, .. } | PartyUpdate::Declined { to, .. } => vec![*to],
                PartyUpdate::Changed { view, who, .. } => view
                    .members
                    .iter()
                    .map(|member| member.character)
                    .chain([*who])
                    .collect(),
                PartyUpdate::Ended { members, .. } => members.clone(),
            };
            tracing::debug!(?update, "party update");
            for instance in self.instances_of(&concerned) {
                self.send_party(
                    instance,
                    PartyInput::Update(update.clone()),
                    concerned.iter().copied(),
                    now,
                );
            }
            // No subscriber is not an error.
            let _ = self.party_updates.send(update);
        }
    }

    /// The instances `characters` play in, each once.
    fn instances_of(&self, characters: &[CharacterId]) -> BTreeSet<InstanceId> {
        self.in_game
            .values()
            .filter(|player| characters.contains(&player.character))
            .map(|player| player.instance)
            .collect()
    }

    /// Puts `input`, which is about `concerned`, into the queue of `instance` without waiting. An
    /// instance that is behind gets the state of its characters instead.
    fn send_party(
        &mut self,
        instance: InstanceId,
        input: PartyInput,
        concerned: impl IntoIterator<Item = CharacterId>,
        now: Instant,
    ) {
        if let Some(behind) = self.party_behind.get_mut(&instance) {
            behind.extend(concerned);
            self.catch_up(instance, now);
            return;
        }
        let Some(registered) = self.registry.get(instance) else {
            return;
        };
        match registered.handle.tx.try_send(InstanceInput::Party(input)) {
            // A closed queue: the instance has ended, and its players' leaves follow.
            Ok(()) | Err(TrySendError::Closed(_)) => {}
            Err(TrySendError::Full(_)) => {
                let concerned: BTreeSet<CharacterId> = concerned.into_iter().collect();
                if !concerned.is_empty() {
                    tracing::warn!(
                        instance_id = instance.0,
                        characters = concerned.len(),
                        "inbound queue full: party change held back"
                    );
                    self.party_behind.insert(instance, concerned);
                }
            }
        }
    }

    /// Sends `instance` the state of the characters it missed a change of, if its queue has room.
    fn catch_up(&mut self, instance: InstanceId, now: Instant) {
        let Some(characters) = self.party_behind.get(&instance) else {
            return;
        };
        let Some(registered) = self.registry.get(instance) else {
            self.party_behind.remove(&instance);
            return;
        };
        let states = characters
            .iter()
            .map(|character| self.parties.state_of(*character, now))
            .collect();
        let input = InstanceInput::Party(PartyInput::State(states));
        if let Err(TrySendError::Full(_)) = registered.handle.tx.try_send(input) {
            return;
        }
        tracing::info!(instance_id = instance.0, "party changes caught up");
        self.party_behind.remove(&instance);
    }

    /// The party of `character`.
    pub(super) fn party_view(&self, character: CharacterId) -> Option<PartyView> {
        self.parties.party_of(character).cloned()
    }
}
