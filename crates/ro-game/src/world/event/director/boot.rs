//! The boot of the [director](super): the runs the last process left open, and the starts it missed.

use std::cmp::Reverse;
use std::collections::BTreeMap;

use ro_util::EventId;

use super::{Director, DirectorAction, LeftRound, Moment, Run, Stage, StoredRun, after, scope_of};
use crate::world::event::restart::{BootStep, RestartRule, boot_step};
use crate::world::event::schedule::{is_random_interval, late_run, next_in_chain, next_occurrence};

impl Director {
    /// Steps 4 and 5 of the boot (D7), after the rooms of the last run are released: closes or resumes the
    /// open rows, then looks at the starts that passed. `last_planned` holds the latest planned start of
    /// each schedule that has a row; only intervals with a random gap read it.
    ///
    /// Of two missed starts of one event the later one comes first; the other finds it running.
    pub fn boot(
        &mut self,
        stored: &[StoredRun],
        last_planned: &BTreeMap<(EventId, i16), i64>,
        now: Moment,
        rng: &mut impl rand::Rng,
    ) -> Vec<DirectorAction> {
        let mut actions = Vec::new();
        for run in stored {
            actions.push(self.take_over(run, now));
            // A start that has its row is dealt with: it must not come back as a missed one.
            if let Some((number, planned)) = run.planned
                && let Some(slot) = self
                    .slots
                    .iter_mut()
                    .find(|slot| slot.schedule.event == run.event && slot.schedule.number == number)
            {
                slot.handled_until = slot.handled_until.max(planned);
            }
        }
        let zone = self.zone;
        for slot in &mut self.slots {
            if is_random_interval(&slot.schedule.kind) {
                let key = (slot.schedule.event, slot.schedule.number);
                slot.chained = match last_planned.get(&key) {
                    Some(previous) => {
                        slot.handled_until = *previous;
                        next_in_chain(&slot.schedule, *previous, rng)
                    }
                    None => next_occurrence(&slot.schedule, i64::MIN, zone),
                };
            }
        }
        let mut order: Vec<(Option<i64>, usize)> = self
            .slots
            .iter()
            .enumerate()
            .map(|(index, slot)| (slot.due(now.wall_seconds, zone).0, index))
            .collect();
        order.sort_by_key(|(passed, index)| (Reverse(*passed), *index));
        for (_, index) in order {
            // After a stop every start that passed is a missed one, however short the stop was. A missed
            // start that is not made up for only settles the past, so the slot is looked at once more: a
            // start ahead whose registration or notices are already due is taken in hand at the boot.
            self.plan(index, now, 0, rng);
            self.plan(index, now, 0, rng);
        }
        self.advance(now, &mut actions);
        actions
    }

    /// One open row: goes on, or is closed.
    fn take_over(&mut self, run: &StoredRun, now: Moment) -> DirectorAction {
        let close = |round| DirectorAction::CloseStored {
            run_id: run.run_id,
            event: run.event,
            round,
        };
        let Some(facts) = self
            .events
            .get(&run.event)
            .filter(|event| event.is_enabled)
            .cloned()
        else {
            // It may be a lucky draw that was switched off: its tickets are paid.
            return close(LeftRound::PayBack);
        };
        let slot = run.planned.and_then(|(number, planned)| {
            self.slots
                .iter()
                .find(|slot| slot.schedule.event == run.event && slot.schedule.number == number)
                .map(|slot| (slot, planned))
        });
        let still_due = slot.is_some_and(|(slot, planned)| {
            late_run(&slot.schedule, planned, None, now.wall_seconds).is_some()
        });
        let scope = slot.map_or(run.scope, |(slot, _)| scope_of(&slot.schedule, &facts));
        match boot_step(
            RestartRule::of(facts.module),
            run.ends_at,
            still_due,
            now.wall_seconds,
        ) {
            BootStep::Close { draw_first: true } => close(LeftRound::Draw),
            BootStep::Close { draw_first: false } => close(LeftRound::Nothing),
            BootStep::Resume { seconds_left } => {
                let ticket = self.ticket();
                self.runs.push(Run {
                    ticket,
                    event: run.event,
                    scope,
                    exclusive_group: facts.exclusive_group,
                    stage: Stage::Running,
                    ends: seconds_left.map(|left| after(now.monotonic, left)),
                });
                DirectorAction::ResumeRun {
                    run_id: run.run_id,
                    ticket,
                    event: run.event,
                    schedule: run.planned.map(|(number, _)| number),
                }
            }
        }
    }
}
