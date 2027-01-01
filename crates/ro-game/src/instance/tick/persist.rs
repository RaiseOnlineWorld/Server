//! Persist phase of the tick (module `tick`): final and periodic saves go to the persistence
//! queue with `try_enqueue` only (R-ARCH-1). What it changes is persistence bookkeeping, not game
//! state (R-ARCH-2).

use super::UNSENT_FINAL_SAVE_LOG_INTERVAL;
use crate::instance::player_record::SaveWord;
use crate::instance::{Departure, Instance, InstancePlayer, TickPart, UnsentFinalSave};
use crate::persist::{PersistFull, PersistJob};
use crate::world::{LeaveReporter, SaveCommitted};
use jiff::Timestamp;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

impl Instance {
    /// Persist phase: hands the saves to the persistence queue without waiting (module
    /// documentation).
    pub(super) fn persist(&mut self, now: Instant) {
        self.mark(TickPart::Persist);
        self.confirm_saves();
        self.offer_unsent_final_saves(now);
        self.queue_final_saves(now);
        self.queue_periodic_saves(now);
    }

    /// The word of the committed saves. The premiums whose deletion has committed leave the players' lists
    /// of removed ones, so a row inserted since then is not deleted by a later save (Phase 4 Task 14). The
    /// quest rows and owed points that were written are not carried again (Phase 5 Task 8).
    fn confirm_saves(&mut self) {
        for placed in self.players.values_mut() {
            let character = placed.player.character;
            let premiums = &mut placed.player.premiums;
            let quests = &mut placed.player.quests;
            placed
                .save_words
                .retain_mut(|word| match word.committed.try_recv() {
                    Ok(report) => {
                        if let Some(removal) = word.premium_removal {
                            premiums.removals_committed(removal);
                        }
                        quests.confirm(character, &word.quests, &report);
                        false
                    }
                    Err(oneshot::error::TryRecvError::Empty) => true,
                    Err(oneshot::error::TryRecvError::Closed) => false,
                });
        }
    }

    /// Offers the refused final saves again, oldest first, until the queue refuses one.
    fn offer_unsent_final_saves(&mut self, now: Instant) {
        while let Some(unsent) = self.unsent_final_saves.pop_front() {
            let UnsentFinalSave { job, logged_at } = unsent;
            let character = job.character();
            match self.persist.try_enqueue_quiet(job) {
                Ok(()) => {}
                Err(PersistFull::Full(job)) => {
                    let due =
                        now.saturating_duration_since(logged_at) >= UNSENT_FINAL_SAVE_LOG_INTERVAL;
                    if due {
                        tracing::error!(
                            target: "db",
                            character_id = character.0,
                            waiting = self.unsent_final_saves.len().saturating_add(1),
                            "persistence queue is full, final save still waiting in the instance"
                        );
                    }
                    self.unsent_final_saves.push_front(UnsentFinalSave {
                        job: *job,
                        logged_at: if due { now } else { logged_at },
                    });
                    break;
                }
                // The writer has stopped: the job is dropped here, its `done` closes and the
                // forwarder reports `Failed`.
                Err(PersistFull::Stopped(_)) => {
                    tracing::error!(
                        target: "db",
                        character_id = character.0,
                        "persistence writer has stopped, final save dropped"
                    );
                }
            }
        }
    }

    /// Queues the final save of every player removed in this tick's apply phase; its outcome is
    /// the player's leave report.
    fn queue_final_saves(&mut self, now: Instant) {
        if self.departures.is_empty() {
            return;
        }
        let unix_millis = self.clock.unix_millis();
        let period = self.point_period();
        let logged_out_at = match Timestamp::from_millisecond(unix_millis) {
            Ok(at) => Some(at),
            Err(_) => {
                // A wall clock outside the timestamp range: the final saves keep the stored
                // `logged_out_at`.
                tracing::error!(
                    unix_millis,
                    "wall clock out of range; logout time not saved"
                );
                None
            }
        };
        for departure in std::mem::take(&mut self.departures) {
            let Departure {
                mut player,
                admission,
                reason,
                leave,
                joined_at,
                destination,
            } = departure;
            if player.is_detached() {
                // The stored character stands as the save before this stay left it (Phase 7 Task 17), but for the
                // points the stay earned (F 20151, PN 11.0.4): they are its final write. A zone transfer's destination
                // goes with them, or World would refuse the login there: the stored row still names the zone the stay
                // came into (review r2-lifecycle-1; Death Valley's mode puts its players out through one).
                let points = period.and_then(|period| player.take_stay_points(period));
                let exit = destination.map(|destination| ro_db::StayExit {
                    zone_id: destination.zone.0,
                    channel: Some(destination.channel.get()),
                    position: destination.position,
                });
                tracing::info!(
                    character_id = player.character.0,
                    admission = admission.get(),
                    reason = reason.as_str(),
                    battle_points = points.map_or(0, |points| points.battle_points),
                    zone_id = exit.map_or(0, |exit| exit.zone_id),
                    "player left without a save: the stay is detached from the stored character"
                );
                let points = match (points, exit, period) {
                    (Some(points), _, _) => points,
                    (None, Some(_), Some(period)) => ro_db::PointDelta::none(period),
                    (None, _, _) => {
                        if exit.is_some() {
                            tracing::error!(
                                character_id = player.character.0,
                                "no point period: the destination of a detached stay is not written"
                            );
                        }
                        leave.report(SaveCommitted::Saved);
                        continue;
                    }
                };
                let (done, committed) = oneshot::channel();
                if !forward_final_save(committed, leave) {
                    continue;
                }
                self.queue_final_job(
                    PersistJob::DetachedPoints {
                        character: player.character,
                        points,
                        exit,
                        done,
                    },
                    now,
                );
                continue;
            }
            let in_game = now.saturating_duration_since(joined_at);
            let mut snapshot = player.snapshot_after(in_game, logged_out_at);
            // K173 (1): every use kept in memory and not written yet goes with the final save,
            // before the handover barrier opens (its report waits for the save's commit).
            snapshot.item_decrements = player
                .consumed_mut()
                .take_all()
                .iter()
                .map(crate::item::Consumed::record)
                .collect();
            // The points earned since the last write go the same way (Phase 6 Task 12).
            let points = period.map(|period| player.take_points(period));
            player.settle_point_rewards(&mut snapshot, points);
            // The buffs the final save keeps (Task 28, K158, `crate::buff::saved`): the item buffs
            // and the ones still waiting for their replay (review I-2), each ending its time left
            // after the logout instant; a save without a wall clock leaves the stored ones.
            let content = &self.session.content;
            snapshot.saved_skills =
                logged_out_at.map(|wall_now| player.saved_buffs(content, now, wall_now));
            if let Some(destination) = destination {
                // An issued zone transfer (Phase 2 Task 27): the character is saved at its
                // destination, so a client that never arrives logs in there.
                snapshot.zone_id = destination.zone.0;
                snapshot.channel = Some(destination.channel.get());
                if let Some(position) = destination.position {
                    snapshot.position = position;
                }
                tracing::info!(
                    character_id = player.character.0,
                    zone_id = destination.zone.0,
                    channel = destination.channel.get(),
                    "final save at the zone transfer's destination"
                );
            }
            let (done, committed) = oneshot::channel();
            tracing::info!(
                character_id = player.character.0,
                admission = admission.get(),
                reason = reason.as_str(),
                "final save queued"
            );
            if !forward_final_save(committed, leave) {
                // Reported `Failed` already: the save is not written, so nothing can commit after
                // the barrier opened.
                continue;
            }
            self.queue_final_job(PersistJob::FinalSave { snapshot, done }, now);
        }
    }

    /// Queues the final write `job` of a leaving player behind the older refused ones; one the queue refuses waits
    /// in the instance.
    fn queue_final_job(&mut self, job: PersistJob, now: Instant) {
        if !self.unsent_final_saves.is_empty() {
            // Older refused final saves go first.
            self.unsent_final_saves.push_back(UnsentFinalSave {
                job,
                logged_at: now,
            });
            return;
        }
        // The first refusal is logged by the queue itself.
        match self.persist.try_enqueue(job) {
            Ok(()) | Err(PersistFull::Stopped(_)) => {}
            Err(PersistFull::Full(job)) => self.unsent_final_saves.push_back(UnsentFinalSave {
                job: *job,
                logged_at: now,
            }),
        }
    }

    /// Queues a snapshot of every player whose periodic save is due or whose progress asks for one
    /// (`Instance::save_progression`); the latter leaves the periodic deadline as it is.
    fn queue_periodic_saves(&mut self, now: Instant) {
        let interval = self.save_interval;
        let period = self.point_period();
        for player in self.players.values_mut() {
            let Some(conn) = player.conn.as_mut() else {
                continue;
            };
            let is_periodic = now >= conn.next_save_at;
            if !is_periodic && !player.save_due {
                continue;
            }
            if is_periodic {
                conn.next_save_at = next_save_after(conn.next_save_at, now, interval);
            }
            player.save_due = true;
            queue_due_save(&self.persist, player, now, period);
        }
    }
}

/// Queues the save `placed` was asked for, if one is due and the player is connected.
pub(in crate::instance) fn queue_due_save(
    persist: &crate::persist::PersistHandle,
    placed: &mut InstancePlayer,
    now: Instant,
    period: Option<ro_db::PointPeriod>,
) {
    if !std::mem::take(&mut placed.save_due) {
        return;
    }
    let Some(conn) = placed.conn.as_ref() else {
        return;
    };
    let in_game = now.saturating_duration_since(conn.joined_at);
    let snapshot = placed.player.snapshot_after(in_game, None);
    queue_snapshot(persist, placed, snapshot, period);
}

/// Queues `snapshot` of `player` with the uses it kept in memory and has not written yet (K173 (1)) and
/// the points it earned, in the month `period` (Phase 6 Task 12; without one they wait).
/// A snapshot the queue refuses is logged and counted by the queue and gives both back: the
/// next save, or the next transaction that touches them, carries them. One that deletes removed
/// premiums or has a quest part comes back with the writer's word once it committed (`confirm_saves`). A
/// detached player is never saved ([`crate::player::Player::is_detached`]).
pub(in crate::instance) fn queue_snapshot(
    persist: &crate::persist::PersistHandle,
    placed: &mut InstancePlayer,
    mut snapshot: ro_db::CharacterSnapshot,
    period: Option<ro_db::PointPeriod>,
) {
    if placed.player.is_detached() {
        return;
    }
    let taken = placed.player.consumed_mut().take_all();
    snapshot.item_decrements = taken.iter().map(crate::item::Consumed::record).collect();
    let points = period.map(|period| placed.player.take_points(period));
    placed.player.settle_point_rewards(&mut snapshot, points);
    // Only a snapshot that carries the premiums deletes their removed rows: one queued while a web shop
    // delivery of premiums waits carries none (`Player::premium_write_pending`, Phase 4 Task 28).
    let deletes = if snapshot.premiums.is_some() {
        placed.player.premiums.unconfirmed_removal()
    } else {
        None
    };
    let job = if deletes.is_none() && snapshot.quests.is_empty() {
        PersistJob::Snapshot(snapshot)
    } else {
        let (committed, word) = oneshot::channel();
        placed.save_words.push(SaveWord {
            premium_removal: deletes,
            // The snapshot was built from this log in this phase: the versions are its versions.
            quests: placed.player.quests.carry(),
            committed: word,
        });
        PersistJob::NoticedSnapshot {
            snapshot,
            committed,
        }
    };
    // A refused job is dropped here, so its word closes and the lists keep what it carried.
    if persist.try_enqueue(job).is_err() {
        placed.player.consumed_mut().give_back(taken);
        if let Some(points) = &points {
            placed.player.give_points_back(points);
        }
    }
}

/// The next save deadline after `due`: one interval later, or one interval after `now` when the
/// instance fell behind by a whole interval (no burst of catch-up saves).
fn next_save_after(due: Instant, now: Instant, interval: Duration) -> Instant {
    match due.checked_add(interval) {
        Some(next) if next > now => next,
        _ => now.checked_add(interval).unwrap_or(now),
    }
}

/// Reports the outcome of a final save to World once the writer has it, from a task of its own, so
/// the tick never waits (R-ARCH-1). The reporter is always used exactly once: a `done` that closes
/// without a value (the job was dropped, the writer is gone) is `Failed`. Without a tokio runtime
/// nothing could wait for it: `Failed` at once, and `false` tells the caller not to queue the save
/// (a save committing after that report could land behind the next admission's load).
fn forward_final_save(committed: oneshot::Receiver<SaveCommitted>, leave: LeaveReporter) -> bool {
    match tokio::runtime::Handle::try_current() {
        Ok(runtime) => {
            runtime.spawn(async move {
                let outcome = committed.await.unwrap_or(SaveCommitted::Failed);
                leave.report(outcome);
            });
            true
        }
        Err(_) => {
            tracing::error!(
                character_id = leave.character().0,
                "no runtime to forward the final save; not saved, reported as failed"
            );
            leave.report(SaveCommitted::Failed);
            false
        }
    }
}
