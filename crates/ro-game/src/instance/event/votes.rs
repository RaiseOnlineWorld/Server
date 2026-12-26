//! The votes of a team war in the instance (Phase 7 Task 16, [`crate::event::vote`]): giving up, and removing a player
//! who does nothing. They exist from the start of the fight on and stand still while it is paused.
//!
//! **What counts as doing something** ([`Seen`]): moving, a hit, another target, a skill, an exchange of items. Whoever
//! is dead or stunned cannot act and counts as active.
//!
//! **A removed player** goes home as one that presses the way out, without the leave that brings the ban (`guessed`):
//! its team sent it away.

use std::collections::BTreeMap;
use std::time::Instant;

use glam::Vec3;
use ro_content::EventSettings;
use ro_content::event::config::EventConfig;
use ro_util::CharacterId;

use super::super::{Instance, InstancePlayer};
use super::Running;
use crate::event::message::EventReport;
use crate::event::notice::EventCall;
use crate::event::run::{EventRun, RunKey};
use crate::event::script::Winner;
use crate::event::vote::inactivity::{InactivityRules, InactivityStep, InactivityWatch};
use crate::event::vote::surrender::{SurrenderRules, SurrenderVotes};
use crate::party::PartyMember;
use crate::unit::{PlayerId, UnitRef};

/// What a client asks of the votes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VoteRpc {
    /// `Server_StartSurrenderVote()`.
    StartSurrender,
    /// `Server_ApplySurrenderVote(Choice)`.
    Surrender {
        /// The choice 1; 0 is a no.
        is_yes: bool,
    },
    /// `Receive_Team_AFK_Vote(targetPlayerID, RequiredVoters, IsYes)`. The voices needed are the server's own.
    Inactive {
        /// The number of the question ([`PartyMember::wire_id`]); the client only sends it back.
        target: i32,
        /// Its voice. The client says yes with both buttons (RE 7-33).
        is_yes: bool,
    },
}

/// What the last look saw of a player.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Seen {
    position: Vec3,
    dealt_at: Option<Instant>,
    target: Option<UnitRef>,
    casts: u32,
}

impl Seen {
    fn of(placed: &InstancePlayer) -> Self {
        let unit = &placed.player.unit;
        Self {
            position: unit.position,
            dealt_at: unit.combat.last_damage_dealt_at,
            target: unit.combat.target,
            casts: unit.combat.cooldowns.stamps(),
        }
    }
}

/// The votes of one room.
#[derive(Debug)]
pub(super) struct Votes {
    surrender: SurrenderVotes,
    watch: InactivityWatch,
    seen: BTreeMap<CharacterId, Seen>,
}

impl Votes {
    /// The votes of the fight `run` that begins at `now`; `None` for an event without teams.
    pub(super) fn of(run: &EventRun, settings: &EventSettings, now: Instant) -> Option<Self> {
        let EventConfig::TeamWar(config) = &run.setup().config else {
            return None;
        };
        let mut watch = InactivityWatch::new(InactivityRules::of(settings));
        for member in run.members().filter(|member| member.away_since.is_none()) {
            if let Some(team) = member.player.team {
                watch.enter(member.player.character, team, now);
            }
        }
        let rules = SurrenderRules::of(settings);
        Some(Self {
            surrender: SurrenderVotes::new(rules, config.is_surrender_allowed, now),
            watch,
            seen: BTreeMap::new(),
        })
    }

    /// A member is inside (again).
    pub(super) fn enter(&mut self, character: CharacterId, team: Option<u8>, now: Instant) {
        self.seen.remove(&character);
        if let Some(team) = team {
            self.watch.enter(character, team, now);
        }
    }

    /// A member left; `keeps_place` = its connection broke and it may come back.
    pub(super) fn leave(&mut self, character: CharacterId, keeps_place: bool) {
        self.seen.remove(&character);
        if keeps_place {
            self.watch.disconnect(character);
        } else {
            self.watch.leave(character);
            self.surrender.leave(character);
        }
    }

    /// The fight goes on after a pause, in which nobody could do anything.
    pub(super) fn resumed(&mut self, now: Instant) {
        for character in self.seen.keys() {
            self.watch.input(*character, now);
        }
    }
}

fn team_of(run: &EventRun, character: CharacterId) -> Option<u8> {
    run.member(character)?.player.team
}

fn members_of(run: &EventRun, team: u8) -> Vec<CharacterId> {
    run.members()
        .filter(|member| member.player.team == Some(team))
        .map(|member| member.player.character)
        .collect()
}

impl Instance {
    /// Apply phase: a request of the player `id`. A refusal is only logged: the client has no answer for it.
    pub(super) fn vote_request(&mut self, id: PlayerId, request: VoteRpc) {
        let now = self.tick_at;
        let Some(character) = self.players.get(id).map(InstancePlayer::character) else {
            return;
        };
        let mut events = std::mem::take(&mut self.events);
        let running = events.runs.iter_mut().find(|running| {
            matches!(running.run.setup().key, RunKey::Room(_))
                && running.run.state().is_running()
                && running.run.member(character).is_some()
        });
        if let Some(running) = running
            && let Some(team) = team_of(&running.run, character)
        {
            self.take_vote(running, team, character, request, now);
        }
        self.put_events_back(events);
    }

    fn take_vote(
        &mut self,
        running: &mut Running,
        team: u8,
        by: CharacterId,
        request: VoteRpc,
        now: Instant,
    ) {
        let Running { run, votes, .. } = running;
        let Some(votes) = votes else {
            return;
        };
        let refused = match request {
            VoteRpc::StartSurrender => {
                let members = members_of(run, team);
                match votes.surrender.start(team, by, &members, now) {
                    Ok(tally) => {
                        tracing::info!(character_id = by.0, team, "vote to give up began");
                        let left = votes.surrender.seconds_left(team, now);
                        for member in members {
                            self.tell(member, EventCall::surrender_vote(true, tally, left));
                            // The starter has chosen Yes with its request.
                            let choice = (member == by).then_some(true);
                            self.tell(member, EventCall::surrender_choice(choice));
                        }
                        return;
                    }
                    Err(refusal) => refusal.to_string(),
                }
            }
            VoteRpc::Surrender { is_yes } => match votes.surrender.cast(team, by, is_yes, now) {
                Ok(tally) => {
                    self.tell(by, EventCall::surrender_choice(Some(is_yes)));
                    let left = votes.surrender.seconds_left(team, now);
                    for member in members_of(run, team) {
                        self.tell(member, EventCall::surrender_vote(false, tally, left));
                    }
                    return;
                }
                Err(refusal) => refusal.to_string(),
            },
            VoteRpc::Inactive { target, is_yes } => {
                let target = CharacterId(i64::from(target));
                match votes.watch.cast(by, target, is_yes, now) {
                    Ok(_) => return,
                    Err(refusal) => refusal.to_string(),
                }
            }
        };
        tracing::debug!(character_id = by.0, ?request, %refused, "vote refused");
    }

    /// Apply phase, once a tick for every room whose fight runs.
    pub(super) fn vote_pass(&mut self, running: &mut Running, now: Instant) {
        if !running.run.state().is_running() {
            return;
        }
        let Some(votes) = &mut running.votes else {
            return;
        };
        for member in running.run.members() {
            let character = member.player.character;
            let Some(placed) = self
                .by_character
                .get(&character)
                .and_then(|id| self.players.get(*id))
            else {
                continue;
            };
            let seen = Seen::of(placed);
            let has_acted = votes.seen.insert(character, seen) != Some(seen)
                || placed.player.has_pending_txn()
                || placed.player.is_dead()
                || placed.player.unit.is_frozen(now);
            if has_acted {
                votes.watch.input(character, now);
            }
        }
        let asked = votes.watch.tick(now);
        let ended = votes.surrender.tick(now);
        for step in asked {
            self.take_inactivity(running, step);
        }
        for end in ended {
            let call = EventCall::surrender_ended(end.is_surrendered, end.team, end.tally);
            if !end.is_surrendered {
                for member in members_of(&running.run, end.team) {
                    self.tell(member, call.clone());
                }
                continue;
            }
            tracing::info!(team = end.team, "a team gives up");
            self.tell_run(&running.run, &call);
            // Two teams: the other one.
            let winner = if end.team == 1 { 2 } else { 1 };
            self.finish(running, Winner::Team(winner));
        }
    }

    fn take_inactivity(&mut self, running: &Running, step: InactivityStep) {
        match step {
            InactivityStep::Ask {
                target,
                voters,
                needed,
            } => {
                let name = self
                    .by_character
                    .get(&target)
                    .and_then(|id| self.players.get(*id))
                    .map(|placed| placed.player.name.clone());
                let (Some(name), Ok(number)) = (name, PartyMember::wire_id(target)) else {
                    return;
                };
                tracing::info!(character_id = target.0, "vote about a silent player began");
                let call = EventCall::inactive_vote(number, needed, &name);
                for voter in voters {
                    self.tell(voter, call.clone());
                }
            }
            InactivityStep::Remove { target } => {
                tracing::info!(character_id = target.0, "a silent player is removed");
                if let RunKey::Room(room) = running.run.setup().key {
                    running.reports.send(EventReport::Left {
                        room,
                        character: target,
                        is_inside: true,
                        counts: false,
                    });
                }
            }
            InactivityStep::Stays { target } => {
                tracing::debug!(character_id = target.0, "a silent player stays");
            }
        }
    }
}
