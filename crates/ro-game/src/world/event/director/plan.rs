//! From a schedule to an announced occurrence: which start is due, what it announces and when it begins.

use std::time::{Duration, Instant};

use rand::RngExt;
use ro_content::event::schedule::EventSchedule;
use ro_util::EventId;

use super::{
    Countdown, Director, DirectorAction, EventFacts, Moment, RunOrigin, RunScope, RunTicket,
    SECONDS_PER_MINUTE, Slot, Waiting, after, scope_of,
};
use crate::world::event::schedule::{
    EventZone, LateRun, is_random_interval, last_occurrence, late_run, next_in_chain,
    next_occurrence, run_seconds,
};

impl Slot {
    /// The last start that passed without being dealt with, and the next one ahead.
    pub(super) fn due(&self, now: i64, zone: EventZone) -> (Option<i64>, Option<i64>) {
        let is_new = |start: &i64| *start > self.handled_until;
        if is_random_interval(&self.schedule.kind) {
            let start = self.chained.filter(is_new);
            return (
                start.filter(|start| *start <= now),
                start.filter(|start| *start > now),
            );
        }
        (
            last_occurrence(&self.schedule, now, zone).filter(is_new),
            next_occurrence(&self.schedule, now.max(self.handled_until), zone),
        )
    }

    pub(super) fn handle(&mut self, planned: i64, now: i64, rng: &mut impl rand::Rng) {
        self.handled_until = self.handled_until.max(planned);
        if is_random_interval(&self.schedule.kind) {
            self.chained = next_in_chain(&self.schedule, planned.max(now), rng);
        }
    }
}

impl Director {
    /// Takes the next occurrence of a schedule in hand when its time has come.
    pub(super) fn plan(
        &mut self,
        index: usize,
        now: Moment,
        on_time_seconds: i64,
        rng: &mut impl rand::Rng,
    ) {
        let Some(slot) = self.slots.get(index) else {
            return;
        };
        let schedule = &slot.schedule;
        let Some(facts) = self.events.get(&schedule.event) else {
            return;
        };
        let is_in_hand = self.waiting.iter().any(|waiting| {
            waiting.event == schedule.event
                && matches!(waiting.origin, RunOrigin::Schedule { number, .. } if number == schedule.number)
        });
        if is_in_hand {
            return;
        }
        let (lead_seconds, notices) = self.leads(schedule, facts);
        let longest_notice = notices.iter().copied().max().unwrap_or(0);
        let ahead_seconds = lead_seconds.max(i64::from(longest_notice) * SECONDS_PER_MINUTE);
        let full = run_seconds(schedule, facts.duration_minutes);
        let (passed, ahead) = slot.due(now.wall_seconds, self.zone);

        let (planned, plan) = if let Some(planned) = passed {
            let late = now.wall_seconds.saturating_sub(planned);
            if late <= on_time_seconds && lead_seconds == 0 {
                (planned, Some((0, full)))
            } else {
                // Players must be able to register, so the start moves by the whole lead.
                let begins_at = now.wall_seconds.saturating_add(lead_seconds);
                let run = late_run(schedule, planned, full, begins_at).map(|run| match run {
                    LateRun::Seconds(seconds) => (lead_seconds, Some(seconds)),
                    LateRun::Open => (lead_seconds, None),
                });
                (planned, run)
            }
        } else if let Some(planned) = ahead {
            let wait = planned.saturating_sub(now.wall_seconds);
            if wait > ahead_seconds {
                return;
            }
            (planned, Some((wait, full)))
        } else {
            return;
        };

        if let Some((wait, run_seconds)) = plan {
            let delay = match schedule.random_delay_maximum_minutes {
                0 => 0,
                minutes => rng.random_range(1..=i64::from(minutes) * SECONDS_PER_MINUTE),
            };
            let origin = RunOrigin::Schedule {
                number: schedule.number,
                planned_at: planned,
            };
            let (event, scope) = (schedule.event, scope_of(schedule, facts));
            self.wait(
                event,
                origin,
                scope,
                now.monotonic,
                Countdown {
                    wait,
                    delay,
                    lead: lead_seconds,
                    notices,
                    run_seconds,
                },
            );
        } else {
            tracing::info!(
                event_id = schedule.event.0,
                schedule_number = schedule.number,
                planned_start = planned,
                "a missed event start is not made up for"
            );
        }
        if let Some(slot) = self.slots.get_mut(index) {
            slot.handle(planned, now.wall_seconds, rng);
        }
    }

    /// The registration lead in seconds (0 = no registration) and the notices in minutes.
    fn leads(&self, schedule: &EventSchedule, facts: &EventFacts) -> (i64, Vec<u32>) {
        let lead = schedule
            .registration_lead_minutes
            .or(facts
                .takes_registration
                .then_some(self.rules.registration_lead_minutes))
            .unwrap_or(0);
        let notices = match &schedule.announcement_minutes {
            Some(minutes) => minutes.clone(),
            None if facts.takes_registration => self.rules.announcement_minutes.clone(),
            None => Vec::new(),
        };
        (i64::from(lead) * SECONDS_PER_MINUTE, notices)
    }

    pub(super) fn wait(
        &mut self,
        event: EventId,
        origin: RunOrigin,
        scope: RunScope,
        now: Instant,
        countdown: Countdown,
    ) -> RunTicket {
        let Countdown {
            wait,
            delay,
            lead,
            mut notices,
            run_seconds,
        } = countdown;
        // A notice whose moment has passed is not given late.
        notices.retain(|minutes| (1..=wait).contains(&(i64::from(*minutes) * SECONDS_PER_MINUTE)));
        notices.sort_unstable_by_key(|minutes| std::cmp::Reverse(*minutes));
        notices.dedup();
        let ticket = self.ticket();
        self.waiting.push(Waiting {
            ticket,
            event,
            origin,
            scope,
            announced_for: after(now, wait),
            starts: after(now, wait.saturating_add(delay)),
            run_seconds,
            registration_opens: (lead > 0).then(|| after(now, wait.saturating_sub(lead))),
            notices,
            held_since: None,
        });
        ticket
    }
}

impl Waiting {
    /// Opens the registration and gives the notice that is due. After a pause only the shortest of
    /// several due notices is given.
    pub(super) fn announce(&mut self, now: Instant, actions: &mut Vec<DirectorAction>) {
        let left = self.announced_for.saturating_duration_since(now);
        if self.registration_opens.is_some_and(|opens| opens <= now) {
            self.registration_opens = None;
            actions.push(DirectorAction::RegistrationOpened {
                ticket: self.ticket,
                event: self.event,
                starts_in_seconds: left.as_secs(),
            });
        }
        let due = self
            .notices
            .iter()
            .take_while(|minutes| left <= Duration::from_secs(u64::from(**minutes) * 60))
            .count();
        if let Some(minutes_left) = self.notices.drain(..due).next_back() {
            actions.push(DirectorAction::Notice {
                ticket: self.ticket,
                event: self.event,
                minutes_left,
            });
        }
    }
}
