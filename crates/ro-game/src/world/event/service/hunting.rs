//! The weekly hunting race in the event service (Phase 7 Task 31, [`crate::event::collection_race::hunt`]).
//!
//! - The instances learn the rules while a race runs and report what every kill is worth. One race runs at a time; a
//!   second one that starts beside it is called off.
//! - The board is here. Its changes are written once a minute and at every end, so a crash costs the last minute.
//! - The end writes the last scores, then pays the places, then closes the row. A step that fails leaves the row open,
//!   and the next boot pays from the stored scores. A race an operator stops pays nobody (`guessed`): its week is not
//!   over.

use std::time::{Duration, Instant};

use jiff::Timestamp;
use ro_content::event::config::EventConfig;
use ro_content::event::reward::ResultKey;
use ro_db::{EventRunId, HuntScoreRow};
use ro_util::{CharacterId, EventId};

use super::super::director::{DirectorAction, EndCause, RunTicket};
use super::super::keeper::retried;
use super::EventService;
use crate::event::collection_race::hunt::{HuntBoard, HuntRules, HuntScore};
use crate::reward::choice::{Participant, payments};
use crate::reward::tell_parked;

/// How often changed scores are written.
const WRITE_CLOCK: Duration = Duration::from_secs(60);

/// A race that runs.
struct Race {
    ticket: RunTicket,
    run: EventRunId,
    board: HuntBoard,
    write_at: Instant,
}

/// The race that runs, if one does.
#[derive(Default)]
pub(super) struct Hunting {
    race: Option<Race>,
}

impl Hunting {
    /// The rules the instances count by; `None` = no race runs.
    pub(super) fn rules(&self) -> Option<HuntRules> {
        self.race.as_ref().map(|race| *race.board.rules())
    }
}

fn stored(rows: Vec<HuntScoreRow>) -> impl Iterator<Item = (CharacterId, HuntScore)> {
    rows.into_iter().map(|row| {
        let score = HuntScore {
            points: u64::try_from(row.points).unwrap_or(0),
            reached_at: row.reached_at,
        };
        (row.character, score)
    })
}

impl EventService {
    pub(super) fn is_hunt(&self, event: EventId) -> bool {
        self.deps
            .content
            .events
            .definition(event)
            .is_some_and(|definition| matches!(definition.config, EventConfig::HuntingRace(_)))
    }

    /// The race of an occurrence begins, or goes on with its stored scores after a restart.
    pub(super) async fn begin_hunt(
        &mut self,
        ticket: RunTicket,
        event: EventId,
    ) -> Vec<DirectorAction> {
        let Some(run) = self.live.get(&ticket).map(|live| live.run) else {
            return Vec::new();
        };
        let rules = HuntRules::of(event, &self.deps.content.events);
        let Some(rules) = rules.filter(|_| self.hunting.race.is_none()) else {
            tracing::error!(event_id = event.0, "a second hunting race is cancelled");
            return self.director.stop(ticket, EndCause::Cancelled);
        };
        if rules.places == 0 {
            tracing::warn!(event_id = event.0, "the hunting race has no prizes");
        }
        let ends_at = self.end_of(ticket).unwrap_or(Timestamp::MAX);
        let rows = retried("scores of a hunting race", || self.deps.hunts.scores(run)).await;
        let Some(rows) = rows else {
            // Its row stays open. Whoever counted anew would overwrite nothing: a stored score only rises.
            tracing::error!(
                run_id = run.0,
                "a hunting race whose scores cannot be read counts nothing"
            );
            return Vec::new();
        };
        self.hunting.race = Some(Race {
            ticket,
            run,
            // Nobody reports a kill from before the race: the instances did not know it.
            board: HuntBoard::new(rules, Timestamp::MIN, ends_at, stored(rows)),
            write_at: crate::deadline::lock_until(self.deps.clock.now(), WRITE_CLOCK),
        });
        self.tell_instances().await;
        Vec::new()
    }

    /// An operator gave the run another end.
    pub(super) fn set_hunt_end(&mut self, ticket: RunTicket, ends_at: Timestamp) {
        if let Some(race) = self.hunting.race.as_mut().filter(|r| r.ticket == ticket) {
            race.board.set_end(ends_at);
        }
    }

    /// An instance reports the kills of one tick.
    pub(super) fn hunted(&mut self, points: &[(CharacterId, u32)], at: Timestamp) {
        if let Some(race) = &mut self.hunting.race {
            for (character, points) in points {
                race.board.add(*character, *points, at);
            }
        }
    }

    /// Once a second: the scores that changed, when their minute is over.
    pub(super) async fn write_hunt_when_due(&mut self) {
        let now = self.deps.clock.now();
        if let Some(race) = self.hunting.race.as_mut().filter(|r| now >= r.write_at) {
            race.write_at = crate::deadline::lock_until(now, WRITE_CLOCK);
            // What fails goes out with the next minute.
            self.write_hunt().await;
        }
    }

    /// Writes the scores that changed; `false` = not written, they wait for the next time.
    pub(super) async fn write_hunt(&mut self) -> bool {
        let Some(race) = &mut self.hunting.race else {
            return true;
        };
        let changed = race.board.take_changed();
        if changed.is_empty() {
            return true;
        }
        let rows: Vec<HuntScoreRow> = changed
            .iter()
            .map(|(character, score)| HuntScoreRow {
                character: *character,
                points: i64::try_from(score.points).unwrap_or(i64::MAX),
                reached_at: score.reached_at,
            })
            .collect();
        match self.deps.hunts.write(race.run, &rows).await {
            Ok(()) => true,
            Err(error) => {
                tracing::warn!(run_id = race.run.0, %error, "scores of the hunting race not written");
                race.board
                    .put_back(changed.into_iter().map(|(character, _)| character));
                false
            }
        }
    }

    /// The occurrence ends: its places are paid. `false` = that failed, and its row stays open for the next boot.
    pub(super) async fn end_hunt(
        &mut self,
        ticket: RunTicket,
        run: EventRunId,
        event: EventId,
        cause: EndCause,
    ) -> bool {
        // A race whose scores the boot could not read, or one that was called off, is not the one on the board.
        let is_own = |race: &Race| race.ticket == ticket;
        let is_written = if self.hunting.race.as_ref().is_some_and(is_own) {
            let is_written = self.write_hunt().await;
            self.hunting.race = None;
            is_written
        } else {
            true
        };
        if cause != EndCause::Completed {
            tracing::info!(run_id = run.0, "hunting race stopped: nobody is paid");
            return true;
        }
        is_written && self.pay_hunt(run, event).await
    }

    /// Pays the places by the stored scores; also the boot, for a race whose week was over.
    pub(super) async fn pay_hunt(&mut self, run: EventRunId, event: EventId) -> bool {
        let Some(rules) = HuntRules::of(event, &self.deps.content.events) else {
            return true;
        };
        let rows = retried("scores of a hunting race", || self.deps.hunts.scores(run)).await;
        let Some(rows) = rows else {
            return false;
        };
        let board = HuntBoard::new(rules, Timestamp::MIN, Timestamp::MAX, stored(rows));
        let places = board.places();
        let winners: Vec<Participant> = places
            .iter()
            .map(|place| Participant {
                character: place.character,
                reached: ResultKey::Placement(place.place),
                place: Some(place.place),
                team: None,
                is_inside: true,
                draws_from_pool: true,
            })
            .collect();
        let content = &self.deps.content;
        let paid = payments(
            &content.events,
            &content.items,
            event,
            &winners,
            &mut *self.deps.rng,
        )
        .now;
        let at = self.wall();
        let is_paid = retried("prizes of a hunting race", || {
            self.deps.hunts.pay(run, &paid, at)
        })
        .await
        .is_some();
        if is_paid {
            tracing::info!(run_id = run.0, ?places, "hunting race ended and paid");
            // After a lost answer the second call names nobody: everybody with a prize is told.
            let everybody: Vec<CharacterId> = paid.iter().map(|p| p.character).collect();
            tell_parked(&self.deps.world, &everybody).await;
        }
        is_paid
    }
}
