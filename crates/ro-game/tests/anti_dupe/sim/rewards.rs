//! The waiting rewards in the simulation (G-P8-73, P9-526): the server's own write parks the lines of a
//! reward in `game.pending_reward` (`MemCharacterRepo::pay_reward`), the player's instance hears of them
//! (`InstanceInput::RewardParked`, as `ro_game::reward::tell_parked` sends it) and asks the desk, which every
//! step answers from the database, and the delivery is an item transaction that the stub writes like every
//! other one, with the same faults. The desk can be closed: its questions are dropped unanswered, as when its
//! database read failed, and the instances ask again later.

use ro_db::{EventKey, EventRunId, RewardContent, RewardLineRow, RewardWrite};
use ro_game::reward::desk::MAX_ROWS;

use super::*;

impl AntiDupeSim {
    /// Answers the questions of every channel for waiting rewards from the database, at most
    /// [`MAX_ROWS`] lines after the one each names, as `PendingRewardRepo::waiting` does; drops them while
    /// the desk is closed.
    pub(super) fn answer_reward_queries(&mut self) {
        let open = self.reward_desk_open;
        for c in &mut self.channels {
            while let Ok(query) = c.reward_queries.try_recv() {
                if !open {
                    continue;
                }
                let mut rows = self.repo.waiting_rewards(query.character);
                rows.retain(|row| row.id > query.after);
                rows.sort_by_key(|row| row.id);
                rows.truncate(usize::from(MAX_ROWS));
                // The player may have left meanwhile.
                let _ = query.reply.send(rows);
            }
        }
    }

    /// The server's own write of the reward of event run `run` for `who`: `lines` wait in
    /// `game.pending_reward`, and its instance hears of them when it is in a channel.
    pub fn park_reward(&mut self, who: usize, run: i64, lines: &[RewardLineRow]) {
        let character = self.chars[who].id;
        let key = EventKey::Occurrence(EventRunId(run));
        assert!(
            self.repo.pay_reward(character, key, lines),
            "the reward of run {run} is new"
        );
        self.tell_reward_parked(who);
    }

    /// The instance of `who`, when it is in a channel, hears that rewards wait for it.
    pub fn tell_reward_parked(&mut self, who: usize) {
        let character = self.chars[who].id;
        let At::In { channel, .. } = self.chars[who].at else {
            return;
        };
        self.channels[channel]
            .inbound
            .try_send(InstanceInput::RewardParked { character })
            .unwrap();
    }

    /// The jobs the stub took that deliver waiting rewards.
    pub fn deliveries_queued(&self) -> usize {
        self.stub
            .jobs
            .iter()
            .filter(|job| {
                matches!(
                    job.record.reward.as_deref(),
                    Some(RewardWrite::Deliver { .. })
                )
            })
            .count()
    }

    /// The jobs the stub took that pay a clan (P9-416).
    pub fn clan_payments_queued(&self) -> usize {
        let clan = u8::from(EconomyCounterpartKind::Clan);
        self.stub
            .jobs
            .iter()
            .filter(|job| job.record.counterpart.is_some_and(|c| c.kind == clan))
            .count()
    }

    /// The items and the gold of the lines that wait for `who` and are not delivered.
    pub fn waiting_goods(&self, who: usize) -> (BTreeMap<ItemId, i64>, i64) {
        let mut items = BTreeMap::new();
        let mut gold = 0;
        for line in self.repo.waiting_rewards(self.chars[who].id) {
            match line.content {
                RewardContent::Item(item) => {
                    *items.entry(item.item).or_default() += i64::from(item.count);
                }
                RewardContent::Gold(amount) => gold += amount,
                RewardContent::Experience(_)
                | RewardContent::Loyalty(_)
                | RewardContent::ActionPoints(_) => {}
            }
        }
        (items, gold)
    }
}
