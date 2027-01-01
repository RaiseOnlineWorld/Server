//! A trade in the writer's queues (Phase 4 Task 10, module documentation of `queue.rs`): the job in the
//! first character's queue, its place ([`Work::Follow`]) in the second one's; it runs once both are heads
//! and leaves both at once.

use super::{Queued, Queues, Reply, Work};
use crate::persist::{PersistJob, TradeJob};
use ro_util::CharacterId;

impl Queues {
    /// Queues a trade behind the jobs of both its characters (module documentation).
    pub(super) fn push_trade(&mut self, trade: Box<TradeJob>) {
        self.trades = self.trades.saturating_add(1);
        let seq = self.trades;
        let [leader, follower] = trade.record.characters();
        let mut first = Queued::from(PersistJob::Trade(trade));
        if let Work::Trade { seq: s, .. } = &mut first.work {
            *s = seq;
        }
        let jobs = [
            first,
            Queued {
                work: Work::Follow {
                    seq,
                    character: follower,
                },
                reply: Reply::None,
            },
        ];
        for (id, job) in [leader, follower].into_iter().zip(jobs) {
            let queue = self.by_character.entry(id).or_default();
            if queue.jobs.is_empty() {
                self.turns.push_back(id);
            }
            queue.jobs.push_back(job);
            self.len = self.len.saturating_add(1);
        }
    }

    /// Whether the head job of `id` may run: a trade once its place in the other queue is at that queue's
    /// head, never the place itself, anything else at once.
    pub(super) fn runnable(&self, id: CharacterId) -> bool {
        let Some(head) = self.by_character.get(&id).and_then(|q| q.jobs.front()) else {
            return false;
        };
        match &head.work {
            Work::Follow { .. } => false,
            Work::Trade { seq, record } => {
                let follower = record.sides[1].character;
                self.by_character
                    .get(&follower)
                    .and_then(|q| q.jobs.front())
                    .is_some_and(|h| matches!(h.work, Work::Follow { seq: s, .. } if s == *seq))
            }
            _ => true,
        }
    }

    /// Removes the place of trade `seq` at the head of the queue of `id`.
    pub(super) fn pop_follow(&mut self, id: CharacterId, seq: u64) {
        let Some(queue) = self.by_character.get_mut(&id) else {
            return;
        };
        if !matches!(queue.jobs.front(), Some(Queued { work: Work::Follow { seq: s, .. }, .. }) if *s == seq)
        {
            return;
        }
        queue.jobs.pop_front();
        queue.head_failed = false;
        queue.head_contended = 0;
        self.len = self.len.saturating_sub(1);
        let more = !queue.jobs.is_empty();
        if !more {
            self.by_character.remove(&id);
        }
        self.requeue(id, more);
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::panic, reason = "test code")]
mod tests {
    use super::super::*;
    use ro_db::{ItemTxnRecord, TradeRecord};

    fn side(character: i64) -> ItemTxnRecord {
        ItemTxnRecord {
            character: CharacterId(character),
            carried: Vec::new(),
            ops: Vec::new(),
            gold: None,
            bank_gold: None,
            seal_password: None,
            service: None,
            awake: None,
            animal: None,
            helper: None,
            log: Vec::new(),
            counterpart: None,
            occurred_at: jiff::Timestamp::UNIX_EPOCH,
            shop_order: None,
            skill_unlock: None,
            sign_in: None,
            bingo: None,
            reward: None,
            quest: None,
            recovery: None,
            broken_pool: None,
        }
    }

    fn items(character: i64) -> PersistJob {
        PersistJob::ItemTxn(ItemTxnJob {
            record: side(character),
            done: oneshot::channel().0,
        })
    }

    fn trade(a: i64, b: i64) -> PersistJob {
        PersistJob::Trade(Box::new(TradeJob {
            record: TradeRecord {
                sides: [side(a), side(b)],
            },
            done: oneshot::channel().0,
        }))
    }

    fn next_work(queues: &Queues) -> (CharacterId, bool) {
        let (job, _) = queues.next().unwrap();
        (job.character(), matches!(job.work, Work::Trade { .. }))
    }

    /// A trade runs once it is the oldest job of both characters, leaves both queues at once, and two
    /// trades of opposite order never wait for each other.
    #[test]
    fn a_trade_waits_for_both_characters_and_leaves_both_queues() {
        let mut queues = Queues::default();
        queues.push(items(2));
        queues.push(trade(1, 2));
        queues.push(trade(2, 1));
        queues.push(items(1));
        assert_eq!(queues.len(), 6);
        // Character 1's head is the first trade, which waits for character 2's older job.
        assert_eq!(next_work(&queues), (CharacterId(2), false));
        queues.pop_head(CharacterId(2));
        assert_eq!(next_work(&queues), (CharacterId(1), true));
        queues.pop_head(CharacterId(1));
        assert_eq!(queues.len(), 3, "the first trade left both queues");
        assert_eq!(
            next_work(&queues),
            (CharacterId(2), true),
            "the second trade"
        );
        queues.pop_head(CharacterId(2));
        assert_eq!(next_work(&queues), (CharacterId(1), false));
        queues.pop_head(CharacterId(1));
        assert!(queues.is_empty() && queues.next().is_none());
    }

    /// A trade whose second character's turn comes later still waits for that character's older job,
    /// even when its own character's turn is first.
    #[test]
    fn a_trade_first_in_turn_still_waits_for_the_older_job_of_its_partner() {
        let mut queues = Queues::default();
        queues.push(items(2));
        queues.push(trade(1, 2));
        // Character 2's job fails once: character 1 takes the first turn.
        assert_eq!(next_work(&queues), (CharacterId(2), false));
        queues.fail_head(CharacterId(2), false);
        assert_eq!(
            next_work(&queues),
            (CharacterId(2), false),
            "the trade waits"
        );
        queues.pop_head(CharacterId(2));
        assert_eq!(next_work(&queues), (CharacterId(1), true));
    }
}
