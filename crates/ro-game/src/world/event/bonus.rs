//! The running bonus events on the World side (Phase 7 Task 24): which run, where and until when, and the
//! list every instance gets ([`BonusUpdate`]). The director owns their life; the task around it calls this
//! book.
//!
//! | The director says | The task does |
//! |---|---|
//! | a start was accepted | keeps the game master's rate under the ticket |
//! | `OpenRun` | **first** stores the rate (`ro_db::BonusRateRepo::store`), **then** opens the row of the run: a stop in between leaves a rate nobody reads, never a run without its rate |
//! | `RunStarted` | [`BonusRuns::begin`], sends the list to every instance |
//! | `EndRun` | [`BonusRuns::end`], sends the list, then closes the row |
//! | `ResumeRun` (boot) | reads the rate, [`BonusRuns::begin`] with the time that is left |
//! | an operator changes the time left | [`BonusRuns::set_end`], sends the list |
//!
//! A channel or a room that opens gets the list before its first player. The list goes with `send`, never
//! `try_send`: a lost one would keep a stopped bonus running until its planned end.

use std::collections::BTreeMap;
use std::time::Instant;

use ro_content::event::config::EventConfig;
use ro_content::event::definition::EventDefinition;
use ro_content::{BonusConfig, BonusKind, EventTable};

use super::director::{RunScope, RunTicket};
use crate::event::bonus::{BonusUpdate, RunningBonus};

/// The event a game master starts for `kind`, with its settings; `None` when the catalog has none of its
/// code or the operator gave the code to another kind.
pub fn event_of(kind: BonusKind, events: &EventTable) -> Option<(&EventDefinition, BonusConfig)> {
    let event = events.by_code(kind.event_code())?;
    match event.config {
        EventConfig::Bonus(config) if config.kind == kind => Some((event, config)),
        _ => None,
    }
}

/// The running bonus events.
#[derive(Debug, Default)]
pub struct BonusRuns {
    generation: u64,
    running: BTreeMap<RunTicket, RunningBonus>,
}

impl BonusRuns {
    /// The run `ticket` begins or goes on after a restart. `percent` is the rate of its start; `None` =
    /// that of the event.
    pub fn begin(
        &mut self,
        ticket: RunTicket,
        config: BonusConfig,
        percent: Option<u16>,
        scope: RunScope,
        ends: Instant,
    ) {
        self.running.insert(
            ticket,
            RunningBonus {
                kind: config.kind,
                percent: percent.unwrap_or(config.percent),
                scope,
                ends,
            },
        );
        self.changed();
    }

    /// The run is over; `false` = it was not known, and the list did not change.
    pub fn end(&mut self, ticket: RunTicket) -> bool {
        let was_running = self.running.remove(&ticket).is_some();
        if was_running {
            self.changed();
        }
        was_running
    }

    /// The run ends at another moment; `false` = it is not known.
    pub fn set_end(&mut self, ticket: RunTicket, ends: Instant) -> bool {
        let Some(bonus) = self.running.get_mut(&ticket) else {
            return false;
        };
        bonus.ends = ends;
        self.changed();
        true
    }

    /// The runs "Close All Bonus Events" closes ([`crate::event::bonus::BonusCommand::CloseAll`]): those
    /// of exactly `scope`, and every one for [`RunScope::SERVER`].
    pub fn to_close(&self, scope: RunScope) -> Vec<RunTicket> {
        self.running
            .iter()
            .filter(|(_, bonus)| scope == RunScope::SERVER || bonus.scope == scope)
            .map(|(ticket, _)| *ticket)
            .collect()
    }

    /// The list for the instances.
    pub fn update(&self) -> BonusUpdate {
        BonusUpdate {
            generation: self.generation,
            running: self.running.values().copied().collect(),
        }
    }

    fn changed(&mut self) {
        self.generation = self.generation.saturating_add(1);
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use ro_util::ZoneId;

    use super::*;

    const DORION: ZoneId = ZoneId(7000);
    const EXPERIENCE: BonusConfig = BonusConfig {
        kind: BonusKind::Experience,
        percent: 100,
    };

    #[test]
    fn global_bonus_reaches_every_channel() {
        let now = Instant::now();
        let ends = now + Duration::from_secs(60);
        let mut runs = BonusRuns::default();
        runs.begin(RunTicket(1), EXPERIENCE, Some(150), RunScope::SERVER, ends);
        let list = runs.update();
        for place in [(DORION, 1), (DORION, 9), (ZoneId(8000), 1)] {
            assert_eq!(list.rates(place, now).experience, 150, "{place:?}");
        }
    }

    #[test]
    fn every_change_makes_a_newer_list() {
        let now = Instant::now();
        let at = |seconds| now + Duration::from_secs(seconds);
        let place = (DORION, 1);
        let mut runs = BonusRuns::default();
        assert_eq!(runs.update(), BonusUpdate::default());
        runs.begin(RunTicket(1), EXPERIENCE, None, RunScope::SERVER, at(60));
        let first = runs.update();
        assert_eq!(first.rates(place, now).experience, 100, "the event's rate");
        assert!(runs.set_end(RunTicket(1), at(600)));
        let longer = runs.update();
        assert_eq!(longer.rates(place, at(60)).experience, 100);
        assert!(runs.end(RunTicket(1)));
        let last = runs.update();
        assert_eq!(last.rates(place, now).experience, 0);
        assert_eq!(
            [&first, &longer, &last].map(|list| list.generation),
            [1, 2, 3]
        );
        // What is not known changes nothing.
        assert!(!runs.end(RunTicket(1)));
        assert!(!runs.set_end(RunTicket(1), at(5)));
        assert_eq!(runs.update(), last);
    }

    #[test]
    fn closing_all_in_a_channel_leaves_the_global_ones() {
        let ends = Instant::now() + Duration::from_secs(60);
        let here = RunScope::channel(DORION, 2);
        let mut runs = BonusRuns::default();
        for (ticket, scope) in [
            (1, RunScope::SERVER),
            (2, here),
            (3, RunScope::channel(DORION, 1)),
        ] {
            runs.begin(RunTicket(ticket), EXPERIENCE, None, scope, ends);
        }
        assert_eq!(runs.to_close(here), [RunTicket(2)]);
        assert_eq!(runs.to_close(RunScope::SERVER), [1, 2, 3].map(RunTicket));
    }
}
