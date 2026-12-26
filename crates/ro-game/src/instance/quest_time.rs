//! What time does to the quests of the players here (Phase 5 Task 13, [`crate::quest::schedule`]; apply
//! phase): once a second for every player, and once at its entry.
//!
//! - An accepted quest that ran out is given up as by the player itself: the same job, the same records.
//! - A finished quest whose repeat time has passed leaves the client's list (`UpdateCompletedQuestInfo`).
//! - The daily reset is one job with its day. It is done **whole or not at all**: while one of its quests
//!   waits for an accept, a turn-in or the save of its points, the whole reset waits and is tried again a
//!   second later, so its day is never written before its last quest is cleared. That is normal around the
//!   reset and disconnects nobody.
//! - A GM's reset that had to wait for the points of a turn-in ([`super::quest_gm`]) is tried again the same
//!   way.
//!
//! At the entry the points a quest still owes are saved first, then come the jobs from here
//! (`settle_loaded_quests`).

use std::sync::Arc;
use std::time::Duration;

use jiff::Timestamp;
use ro_db::{AccountQuestReset, DailyQuestReset, QuestChange};

use super::Instance;
use crate::game_day::game_day;
use crate::quest::schedule;
use crate::quest::wire::QuestCall;
use crate::unit::PlayerId;

/// How often the times are looked at.
const INTERVAL: Duration = Duration::from_secs(1);

impl Instance {
    /// Start of the apply phase: the times of every player's quests, once per [`INTERVAL`].
    pub(super) fn quest_time_pass(&mut self) {
        let is_due = self
            .quest_times_at
            .is_none_or(|last| self.tick_at.saturating_duration_since(last) >= INTERVAL);
        if !is_due {
            return;
        }
        self.quest_times_at = Some(self.tick_at);
        let players: Vec<PlayerId> = self.players.keys().collect();
        for id in players {
            self.quest_times(id);
            self.action_point_month(id);
        }
    }

    /// The times of the quests of player `id`. A player on its way out is left alone: its next entry looks
    /// again.
    pub(super) fn quest_times(&mut self, id: PlayerId) {
        let Some(now) = self.quest_time() else {
            return;
        };
        let Some(placed) = self.players.get(id).filter(|placed| !placed.is_leaving()) else {
            return;
        };
        // Its leave is among this tick's effects.
        if self.leaves_in_tick.has(id) {
            return;
        }
        for quest in schedule::expired(&placed.player.quests, now) {
            tracing::debug!(quest_id = quest.0, "an accepted quest ran out");
            self.give_up_quest(id, quest);
        }
        self.ordered_quest_reset(id);
        self.daily_quest_reset(id, now);
        self.open_repeated_quests(id, now);
    }

    /// Starts the daily reset of player `id` when it is due and nothing holds one of its quests.
    fn daily_quest_reset(&mut self, id: PlayerId, now: Timestamp) {
        let content = Arc::clone(&self.session.content);
        let reset_minute = self.quest_settings.daily_reset_minute_utc;
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let due = schedule::daily_reset(
            &placed.player.quests,
            &content.quests,
            &placed.quest_resets,
            now,
            reset_minute,
        );
        if due.is_empty() || placed.quest_jobs.iter().any(|job| job.is_daily()) {
            return;
        }
        let log = &mut placed.player.quests;
        let plan = log.begin_reset(|quest, _| due.quests.contains(&quest));
        if plan.waiting > 0 {
            log.reset_released(&plan.quests);
            tracing::debug!(
                character_id = placed.player.character.0,
                waiting = plan.waiting,
                "the daily quest reset waits"
            );
            return;
        }
        let account = placed.player.account;
        let today = game_day(now, reset_minute).starts_at(reset_minute);
        let reset = DailyQuestReset {
            quests: plan.quests.clone(),
            at: now,
            character: due.character,
            account: due.account.map(|quests| AccountQuestReset {
                account,
                quests,
                before: today,
            }),
        };
        tracing::info!(
            character_id = placed.player.character.0,
            quests = plan.quests.len(),
            "daily quest reset"
        );
        if !self.queue_quest_job(id, QuestChange::Daily(reset), false)
            && let Some(placed) = self.players.get_mut(id)
        {
            placed.player.quests.reset_released(&plan.quests);
        }
    }

    /// Notes which finished quests may come again, and tells the client when that changed.
    fn open_repeated_quests(&mut self, id: PlayerId, now: Timestamp) {
        let content = Arc::clone(&self.session.content);
        let Some(placed) = self.players.get_mut(id) else {
            return;
        };
        let log = &mut placed.player.quests;
        let open = schedule::open_again(log, &content.quests, now);
        if !log.set_open_again(open) {
            return;
        }
        self.learn_quests(id);
        let record = self.zone.as_deref().and_then(|zone| {
            let player = &self.players.get(id)?.player;
            Some(player.quest_completed_list(&zone.quest_assets))
        });
        if let Some(record) = record {
            self.quest_call(id, QuestCall::Completed(Box::new(record)));
        }
    }
}
