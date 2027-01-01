//! The event director as a pure state machine (Phase 7 Task 5): which occurrence is announced, which one
//! starts, which one ends. It decides and says so in [`DirectorAction`]s; the task around it writes the
//! rows, opens the rooms and tells the instances, one action after the other in the given order, and
//! reports back ([`Director::opened`], [`Director::closed`]).
//!
//! **Life of an occurrence**, under one [`RunTicket`] from the first notice to the end:
//!
//! ```text
//! waiting (registration, notices) → opening (its row is written) → running → ending (its row is closed) → gone
//! ```
//!
//! **Two clocks.** The wall clock says only *when a schedule is due*. From the moment an occurrence is
//! announced or runs, its times are kept on the monotonic clock: a wall clock that is set right moves no
//! start that players were told and shortens no fight.
//! - The wall clock steps back: every schedule remembers the last start it dealt with and never looks
//!   behind it, so nothing starts twice.
//! - It jumps ahead, or the server was down: only the last start that passed is looked at, by the
//!   schedule's own rule for a missed start.
//!
//! The row of the database stays the last guard: a start it already knows is answered with
//! [`OpenAnswer::AlreadyRan`] and ends here without a word.

use std::collections::BTreeMap;
use std::time::{Duration, Instant};

use ro_content::EventTable;
use ro_content::event::definition::{EventDefinition, EventModuleKind, RunMode};
use ro_content::event::schedule::{ChannelScope, EventSchedule};
use ro_util::{EventId, ZoneId};

use super::restart::RestartRule;
use super::schedule::EventZone;
use super::status::EventStatus;
use crate::deadline::lock_until;

mod boot;
mod plan;
mod types;

pub use types::{
    AnnouncedRun, DirectorAction, DirectorRules, EndCause, LeftRound, Moment, OpenAnswer,
    RunOrigin, RunScope, RunTicket, StartRefusal, StoredRun,
};

const SECONDS_PER_MINUTE: i64 = 60;

/// What the director needs of an event.
#[derive(Debug, Clone)]
struct EventFacts {
    module: EventModuleKind,
    takes_registration: bool,
    zone: Option<ZoneId>,
    duration_minutes: Option<u32>,
    exclusive_group: Option<String>,
    is_enabled: bool,
}

/// One schedule.
#[derive(Debug)]
struct Slot {
    schedule: EventSchedule,
    /// The last planned start that was announced, started or skipped. Only grows.
    handled_until: i64,
    /// The next start of an interval with a random gap.
    chained: Option<i64>,
}

/// An occurrence that is announced and has not started.
#[derive(Debug)]
struct Waiting {
    ticket: RunTicket,
    event: EventId,
    origin: RunOrigin,
    scope: RunScope,
    /// The start the notices count down to.
    announced_for: Instant,
    /// The real start: a random delay later.
    starts: Instant,
    run_seconds: Option<i64>,
    /// `None` = no registration, or it is open.
    registration_opens: Option<Instant>,
    /// The notices still to give, minutes, the longest first.
    notices: Vec<u32>,
    /// When it began to wait for the run before it to be closed.
    held_since: Option<Instant>,
}

/// Where an occurrence that has started stands.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Stage {
    /// Its row is being written; it ends at once if it was called off in between.
    Opening {
        called_off: Option<EndCause>,
    },
    Running,
    Ending,
}

#[derive(Debug)]
struct Run {
    ticket: RunTicket,
    event: EventId,
    scope: RunScope,
    exclusive_group: Option<String>,
    stage: Stage,
    ends: Option<Instant>,
}

/// The state of every schedule and every occurrence.
#[derive(Debug)]
pub struct Director {
    zone: EventZone,
    rules: DirectorRules,
    events: BTreeMap<EventId, EventFacts>,
    slots: Vec<Slot>,
    waiting: Vec<Waiting>,
    runs: Vec<Run>,
    next_ticket: u64,
    is_stopping: bool,
}

/// `seconds` from `now`; a negative number is none, a number no clock holds is the longest wait.
fn after(now: Instant, seconds: i64) -> Instant {
    lock_until(
        now,
        Duration::from_secs(u64::try_from(seconds).unwrap_or(0)),
    )
}

/// Whether an event takes a registration: it runs in rooms opened for players. Only these events can bar a
/// character, so only their occurrences count a GM's event ban down (K423 (3); the database's
/// [`ro_db::REGISTRATION_MODULES`] and [`ro_db::REGISTRATION_RUN_MODE`] say the same, a test keeps them equal).
pub(crate) fn takes_registration(module: EventModuleKind, run_mode: RunMode) -> bool {
    run_mode == RunMode::Instance
        && matches!(
            module,
            EventModuleKind::TeamWar
                | EventModuleKind::MountRace
                | EventModuleKind::Deathmatch
                | EventModuleKind::CastleWar
        )
}

impl Director {
    /// The director of the catalog's events.
    pub fn from_table(events: &EventTable, zone: EventZone, rules: DirectorRules) -> Self {
        Self::new(events.definitions(), events.schedules(), zone, rules)
    }

    /// The director of these events and schedules. Nothing runs before [`Self::boot`].
    pub fn new<'content>(
        events: impl IntoIterator<Item = &'content EventDefinition>,
        schedules: &[EventSchedule],
        zone: EventZone,
        rules: DirectorRules,
    ) -> Self {
        let events: BTreeMap<EventId, EventFacts> = events
            .into_iter()
            .map(|event| {
                (
                    event.id,
                    EventFacts {
                        module: event.module,
                        takes_registration: takes_registration(event.module, event.run_mode),
                        zone: event.zone,
                        duration_minutes: event.duration_minutes,
                        exclusive_group: event.exclusive_group.clone(),
                        is_enabled: event.is_enabled,
                    },
                )
            })
            .collect();
        let slots = schedules
            .iter()
            .filter(|schedule| {
                schedule.is_enabled
                    && events
                        .get(&schedule.event)
                        .is_some_and(|event| event.is_enabled)
            })
            .map(|schedule| Slot {
                schedule: schedule.clone(),
                handled_until: i64::MIN,
                chained: None,
            })
            .collect();
        Self {
            zone,
            rules,
            events,
            slots,
            waiting: Vec::new(),
            runs: Vec::new(),
            next_ticket: 1,
            is_stopping: false,
        }
    }

    fn ticket(&mut self) -> RunTicket {
        let ticket = RunTicket(self.next_ticket);
        self.next_ticket = self.next_ticket.saturating_add(1);
        ticket
    }

    /// Looks at the clock: announces, starts and ends what is due. Called about once a second.
    pub fn tick(&mut self, now: Moment, rng: &mut impl rand::Rng) -> Vec<DirectorAction> {
        let mut actions = Vec::new();
        if self.is_stopping {
            return actions;
        }
        for index in 0..self.slots.len() {
            self.plan(index, now, self.rules.on_time_seconds, rng);
        }
        self.advance(now, &mut actions);
        actions
    }

    /// Ends, then announces, then starts: an occurrence that begins as another ends finds its place free.
    fn advance(&mut self, now: Moment, actions: &mut Vec<DirectorAction>) {
        let now = now.monotonic;
        for run in &mut self.runs {
            if run.stage == Stage::Running && run.ends.is_some_and(|ends| ends <= now) {
                run.stage = Stage::Ending;
                actions.push(DirectorAction::EndRun {
                    ticket: run.ticket,
                    event: run.event,
                    cause: EndCause::Completed,
                });
            }
        }
        for waiting in &mut self.waiting {
            waiting.announce(now, actions);
        }
        for waiting in std::mem::take(&mut self.waiting) {
            if waiting.starts > now {
                self.waiting.push(waiting);
            } else {
                self.start(waiting, now, actions);
            }
        }
    }

    fn start(&mut self, mut waiting: Waiting, now: Instant, actions: &mut Vec<DirectorAction>) {
        let group = self
            .events
            .get(&waiting.event)
            .and_then(|event| event.exclusive_group.clone());
        let mut refusal = None;
        let mut must_wait = false;
        let mut in_the_way = Vec::new();
        for (index, run) in self.runs.iter().enumerate() {
            let is_same = run.event == waiting.event && run.scope.overlaps(&waiting.scope);
            let is_group = group.is_some() && run.exclusive_group == group;
            if !is_same && !is_group {
                continue;
            }
            if run.stage == Stage::Ending {
                must_wait = true;
            } else if is_same && run.stage == Stage::Running && run.ends.is_none() {
                // A run without a length (a boss nobody killed) gives way to the next one.
                must_wait = true;
                in_the_way.push(index);
            } else {
                refusal = Some(if is_same {
                    StartRefusal::StillRunning
                } else {
                    StartRefusal::GroupBusy
                });
            }
        }
        if refusal.is_none() {
            for index in in_the_way {
                if let Some(run) = self.runs.get_mut(index) {
                    run.stage = Stage::Ending;
                    actions.push(DirectorAction::EndRun {
                        ticket: run.ticket,
                        event: run.event,
                        cause: EndCause::Completed,
                    });
                }
            }
        }
        if refusal.is_none() && must_wait {
            let since = *waiting.held_since.get_or_insert(now);
            if now.saturating_duration_since(since) < self.rules.close_wait {
                self.waiting.push(waiting);
                return;
            }
            refusal = Some(StartRefusal::StillRunning);
        }
        if refusal.is_some() {
            actions.push(DirectorAction::NotStarted {
                ticket: waiting.ticket,
                event: waiting.event,
                why: refusal,
            });
            return;
        }
        self.runs.push(Run {
            ticket: waiting.ticket,
            event: waiting.event,
            scope: waiting.scope,
            exclusive_group: group.clone(),
            stage: Stage::Opening { called_off: None },
            ends: waiting.run_seconds.map(|seconds| after(now, seconds)),
        });
        actions.push(DirectorAction::OpenRun {
            ticket: waiting.ticket,
            event: waiting.event,
            origin: waiting.origin,
            scope: waiting.scope,
            exclusive_group: group,
            seconds: waiting.run_seconds,
        });
    }

    /// The answer to [`DirectorAction::OpenRun`].
    pub fn opened(&mut self, ticket: RunTicket, answer: OpenAnswer) -> Vec<DirectorAction> {
        let Some(index) = self.runs.iter().position(|run| run.ticket == ticket) else {
            return Vec::new();
        };
        let Some(run) = self.runs.get_mut(index) else {
            return Vec::new();
        };
        let Stage::Opening { called_off } = run.stage else {
            return Vec::new();
        };
        let event = run.event;
        let why = match answer {
            OpenAnswer::Opened => {
                return vec![if let Some(cause) = called_off {
                    run.stage = Stage::Ending;
                    DirectorAction::EndRun {
                        ticket,
                        event,
                        cause,
                    }
                } else {
                    run.stage = Stage::Running;
                    DirectorAction::RunStarted { ticket, event }
                }];
            }
            // It took place, before a restart.
            OpenAnswer::AlreadyRan => None,
            OpenAnswer::GroupBusy => Some(StartRefusal::GroupBusy),
            OpenAnswer::Failed => Some(StartRefusal::NotRecorded),
        };
        self.runs.remove(index);
        vec![DirectorAction::NotStarted { ticket, event, why }]
    }

    /// The row of an ending occurrence is closed: its place is free. `false` = it was not ending.
    pub fn closed(&mut self, ticket: RunTicket) -> bool {
        let before = self.runs.len();
        self.runs
            .retain(|run| run.ticket != ticket || run.stage != Stage::Ending);
        self.runs.len() < before
    }

    /// Ends an occurrence: its module is done, an operator stops it, or too few players came. One that is
    /// only announced is called off. An unknown or ending one changes nothing.
    pub fn stop(&mut self, ticket: RunTicket, cause: EndCause) -> Vec<DirectorAction> {
        if let Some(index) = self.waiting.iter().position(|w| w.ticket == ticket) {
            let waiting = self.waiting.remove(index);
            return vec![DirectorAction::NotStarted {
                ticket,
                event: waiting.event,
                why: None,
            }];
        }
        let Some(run) = self.runs.iter_mut().find(|run| run.ticket == ticket) else {
            return Vec::new();
        };
        match run.stage {
            Stage::Opening { called_off } => {
                run.stage = Stage::Opening {
                    called_off: called_off.or(Some(cause)),
                };
                Vec::new()
            }
            Stage::Running => {
                run.stage = Stage::Ending;
                vec![DirectorAction::EndRun {
                    ticket,
                    event: run.event,
                    cause,
                }]
            }
            Stage::Ending => Vec::new(),
        }
    }

    /// An operator or a script starts an event now; one with a registration after its usual lead. The
    /// actions come with the next [`Self::tick`].
    ///
    /// # Errors
    /// [`StartRefusal`]; nothing changes then.
    pub fn start_now(
        &mut self,
        event: EventId,
        origin: RunOrigin,
        now: Instant,
    ) -> Result<RunTicket, StartRefusal> {
        let facts = self.startable(event)?;
        let run_seconds = facts
            .duration_minutes
            .map(|minutes| i64::from(minutes) * SECONDS_PER_MINUTE);
        let scope = RunScope {
            zone: facts.zone,
            channels: ChannelScope::All,
        };
        self.start_facts(event, &facts, origin, scope, run_seconds, now)
    }

    /// [`Self::start_now`] in a place and for a time of the operator's own: a bonus event.
    ///
    /// # Errors
    /// [`StartRefusal`]; nothing changes then. An event that runs on the whole server overlaps every zone.
    pub fn start_for(
        &mut self,
        event: EventId,
        origin: RunOrigin,
        scope: RunScope,
        seconds: u32,
        now: Instant,
    ) -> Result<RunTicket, StartRefusal> {
        let facts = self.startable(event)?;
        self.start_facts(event, &facts, origin, scope, Some(i64::from(seconds)), now)
    }

    /// The event, when it may be started by hand.
    fn startable(&self, event: EventId) -> Result<EventFacts, StartRefusal> {
        if self.is_stopping {
            return Err(StartRefusal::Stopping);
        }
        let facts = self
            .events
            .get(&event)
            .cloned()
            .ok_or(StartRefusal::UnknownEvent)?;
        if facts.is_enabled {
            Ok(facts)
        } else {
            Err(StartRefusal::Disabled)
        }
    }

    fn start_facts(
        &mut self,
        event: EventId,
        facts: &EventFacts,
        origin: RunOrigin,
        scope: RunScope,
        run_seconds: Option<i64>,
        now: Instant,
    ) -> Result<RunTicket, StartRefusal> {
        if self
            .waiting
            .iter()
            .any(|w| w.event == event && w.scope.overlaps(&scope))
        {
            return Err(StartRefusal::Announced);
        }
        for run in &self.runs {
            if run.event == event && run.scope.overlaps(&scope) {
                return Err(StartRefusal::StillRunning);
            }
            if facts.exclusive_group.is_some() && run.exclusive_group == facts.exclusive_group {
                return Err(StartRefusal::GroupBusy);
            }
        }
        let (lead, notices) = if facts.takes_registration {
            (
                i64::from(self.rules.registration_lead_minutes) * SECONDS_PER_MINUTE,
                self.rules.announcement_minutes.clone(),
            )
        } else {
            (0, Vec::new())
        };
        Ok(self.wait(
            event,
            origin,
            scope,
            now,
            Countdown {
                wait: lead,
                delay: 0,
                lead,
                notices,
                run_seconds,
            },
        ))
    }

    /// An operator sets the time a running occurrence has left. `false` = it does not run.
    pub fn set_seconds_left(&mut self, ticket: RunTicket, seconds: u32, now: Instant) -> bool {
        let Some(run) = self
            .runs
            .iter_mut()
            .find(|run| run.ticket == ticket && run.stage == Stage::Running)
        else {
            return false;
        };
        run.ends = Some(after(now, i64::from(seconds)));
        true
    }

    /// The running occurrences, by event.
    pub fn status(&self, now: Instant) -> Vec<EventStatus> {
        let mut list: Vec<EventStatus> = self
            .runs
            .iter()
            .filter(|run| run.stage == Stage::Running)
            .map(|run| EventStatus {
                event: run.event,
                seconds_left: run
                    .ends
                    .map(|ends| ends.saturating_duration_since(now).as_secs()),
            })
            .collect();
        list.sort_by_key(|status| status.event);
        list
    }

    /// Where the running occurrence `ticket` runs and when it ends; `None` = it does not run.
    pub fn place_of(&self, ticket: RunTicket) -> Option<(RunScope, Option<Instant>)> {
        self.runs
            .iter()
            .find(|run| run.ticket == ticket && run.stage == Stage::Running)
            .map(|run| (run.scope, run.ends))
    }

    /// The occurrences that are announced and have not started.
    pub fn announced(&self, now: Instant) -> Vec<AnnouncedRun> {
        self.waiting
            .iter()
            .map(|waiting| AnnouncedRun {
                ticket: waiting.ticket,
                event: waiting.event,
                scope: waiting.scope,
                starts_in_seconds: waiting
                    .announced_for
                    .saturating_duration_since(now)
                    .as_secs(),
            })
            .collect()
    }

    /// The orderly stop: nothing starts any more, what is only announced is called off, and the runs the
    /// next boot would close are closed now, so that their players go home first. The others keep their
    /// open row and go on after the boot.
    pub fn shut_down(&mut self) -> Vec<DirectorAction> {
        self.is_stopping = true;
        let mut actions: Vec<DirectorAction> = std::mem::take(&mut self.waiting)
            .into_iter()
            .map(|waiting| DirectorAction::NotStarted {
                ticket: waiting.ticket,
                event: waiting.event,
                why: Some(StartRefusal::Stopping),
            })
            .collect();
        let closing: Vec<RunTicket> = self
            .runs
            .iter()
            .filter(|run| {
                self.events
                    .get(&run.event)
                    .is_none_or(|event| RestartRule::of(event.module) == RestartRule::Close)
            })
            .map(|run| run.ticket)
            .collect();
        for ticket in closing {
            actions.extend(self.stop(ticket, EndCause::ServerStop));
        }
        actions
    }
}

/// The times of an occurrence that is taken in hand, seconds from now.
struct Countdown {
    wait: i64,
    delay: i64,
    lead: i64,
    notices: Vec<u32>,
    run_seconds: Option<i64>,
}

fn scope_of(schedule: &EventSchedule, facts: &EventFacts) -> RunScope {
    RunScope {
        zone: schedule.zone.or(facts.zone),
        channels: schedule.channel_scope,
    }
}

#[cfg(test)]
mod tests;
