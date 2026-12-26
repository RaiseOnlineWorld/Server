//! The stub's commits: the character saves and the item transactions in each character's order,
//! with the injected faults.

use super::bank::{note_bank, same_marks};
use super::*;

/// What a job of the stub's order is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum JobKind {
    Items,
    Save,
    Quest,
}

impl AntiDupeSim {
    /// Writes save `index`: its decrements take exactly their pieces, unless a write-behind change
    /// of the same presence did not commit (memory and the database disagree since; the player was
    /// disconnected): then a decrement may not fit and is skipped, never taking more.
    fn commit_save(&mut self, index: usize) {
        let save = &self.stub.saves[index];
        let character = save.character;
        let presence = save.presence;
        let snapshot = save.snapshot.clone();
        let wanted = self.stub.decrements_of(&snapshot.item_decrements);
        let before = self.db_state(character);
        ready(self.repo.save_snapshot(&snapshot)).unwrap();
        let after = self.db_state(character);
        let taken = sub(&after.totals, &before.totals);
        let diverged = self.stub.jobs.iter().any(|j| {
            j.character == character
                && j.presence == presence
                && !j.exchange
                && j.finished
                && !j.committed
        });
        if diverged {
            for (item, n) in &taken {
                assert!(
                    *n < 0 && wanted.get(item).is_some_and(|w| w <= n),
                    "a save took more than its decrements: {taken:?} of {wanted:?}"
                );
            }
        } else {
            assert_eq!(
                taken, wanted,
                "a save's decrements do not fit what the database holds: {:?}",
                snapshot.item_decrements
            );
        }
        assert_eq!(
            (after.gold, after.bank_gold),
            (before.gold, before.bank_gold),
            "a save never writes gold"
        );
        let banked = |items: &[CharacterItem]| -> Vec<CharacterItem> {
            let in_bank = |i: &&CharacterItem| i.container == ro_db::BANK_CONTAINER.0;
            items.iter().filter(in_bank).cloned().collect()
        };
        assert_eq!(
            banked(&after.items),
            banked(&before.items),
            "a save never writes the bank"
        );
        self.stub.stats.saves += 1;
        self.stub.stats.save_decrements += snapshot.item_decrements.len();
        for (item, n) in taken {
            *self.stub.unlogged_destroyed.entry(item).or_default() -= n;
        }
        let save = &mut self.stub.saves[index];
        save.finished = true;
        if let Some(done) = save.done.take() {
            let _ = done.send(SaveCommitted::Saved);
        }
    }

    /// The stub's part of a step: new jobs, then the commits in each character's order, then the
    /// answers.
    pub(super) fn persist(&mut self) {
        self.take_jobs();
        let step = self.step_no;
        if !self.stub.paused {
            let characters: BTreeSet<CharacterId> = self
                .stub
                .jobs
                .iter()
                .filter(|j| !j.finished)
                .map(|j| j.character)
                .chain(
                    self.stub
                        .saves
                        .iter()
                        .filter(|j| !j.finished)
                        .map(|j| j.character),
                )
                .chain(
                    self.stub
                        .quest_jobs
                        .iter()
                        .filter(|j| !j.finished)
                        .map(|j| j.character),
                )
                .collect();
            for character in characters {
                // (place in the writer's order, kind of job, index)
                let mut order: Vec<(u64, JobKind, usize)> = (0..self.stub.jobs.len())
                    .filter(|i| {
                        self.stub.jobs[*i].character == character && !self.stub.jobs[*i].finished
                    })
                    .map(|i| (self.stub.jobs[i].order, JobKind::Items, i))
                    .chain(
                        (0..self.stub.saves.len())
                            .filter(|i| {
                                self.stub.saves[*i].character == character
                                    && !self.stub.saves[*i].finished
                            })
                            .map(|i| (self.stub.saves[i].order, JobKind::Save, i)),
                    )
                    .chain(
                        (0..self.stub.quest_jobs.len())
                            .filter(|i| {
                                self.stub.quest_jobs[*i].character == character
                                    && !self.stub.quest_jobs[*i].finished
                            })
                            .map(|i| (self.stub.quest_jobs[i].order, JobKind::Quest, i)),
                    )
                    .collect();
                order.sort_unstable();
                if self.stub.reversed == Some(character) {
                    order.reverse();
                }
                for (_, kind, index) in order {
                    match kind {
                        JobKind::Items => {
                            if !self.commit(index, step) {
                                break;
                            }
                        }
                        JobKind::Quest => {
                            if !self.commit_quest(index, step) {
                                break;
                            }
                        }
                        JobKind::Save => self.commit_save(index),
                    }
                }
            }
            self.stub.reversed = None;
        }
        // The answers whose time came.
        for job in &mut self.stub.jobs {
            if let Reply::HeldUntil(at) = job.reply
                && at <= step
                && let Some(result) = job.result
            {
                // A trade's second side has no sender: its first side answers both.
                if let Some(done) = job.done.take() {
                    let _ = done.send(result);
                }
                job.reply = Reply::Delivered(step);
            }
        }
        for job in &mut self.stub.quest_jobs {
            if let Reply::HeldUntil(at) = job.reply
                && at <= step
                && let Some(result) = job.result
            {
                if let Some(done) = job.done.take() {
                    let _ = done.send(result);
                }
                job.reply = Reply::Delivered(step);
            }
        }
    }

    /// Commits job `index` unless a delay holds it; whether the character's next job may follow.
    fn commit(&mut self, index: usize, step: u64) -> bool {
        if self.stub.jobs[index].partner.is_some() {
            return self.commit_trade(index, step);
        }
        let job = &mut self.stub.jobs[index];
        if let Some(Fault::Delay { ticks }) = job.fault {
            let at = *job.commit_at.get_or_insert(step + u64::from(ticks));
            if at > step {
                return false;
            }
        }
        let character = job.character;
        match job.fault {
            Some(Fault::Refuse) => self.repo.inject_txn_fault(TxnFault::Refuse),
            Some(Fault::CrashBeforeReply) => self.repo.inject_txn_fault(TxnFault::LoseAnswer),
            _ => {}
        }
        if self.stub.jobs[index].social.is_some() {
            self.commit_social(index, step);
            return true;
        }
        let before = self.db_state(character);
        let rows = self.repo.economy_log(character).len();
        let answer = ready(self.repo.apply_txn(&self.stub.jobs[index].record));
        self.account(index, &before, rows, answer.is_ok());
        self.answer(index, answer, step);
        true
    }

    /// The ledger of job `index` (its character's database `before` and its `rows` of the economy log
    /// then), checked when it committed; whether it did. A commit may leave the items and the gold as they
    /// were (a piece used in memory and one received into the same stack): its answer or its log rows
    /// show it then.
    pub(super) fn account(
        &mut self,
        index: usize,
        before: &DbState,
        rows: usize,
        ok: bool,
    ) -> bool {
        let character = self.stub.jobs[index].character;
        let after = self.db_state(character);
        let committed = *before != after || ok || self.repo.economy_log(character).len() != rows;
        let before = before.clone();
        let job = &mut self.stub.jobs[index];
        // The ledger of the commit: items and gold change only by the record's log rows, or, without
        // a log row, only downwards for items and not at all for gold.
        if committed {
            let items = sub(&after.totals, &before.totals);
            let gold = after.gold - before.gold;
            let logged_items = logged(&job.record, false);
            // The pieces that crossed between the character and the bank, from the character's side:
            // what its own slots gained or lost beside the pieces its rows and the carried uses name.
            let crossed = logged(&job.record, true);
            let own = sub(&after.own, &before.own);
            let in_bank = sub(&items, &own);
            let uses = |item: &ItemId| job.carried.get(item).copied().unwrap_or(0);
            // An item whose time passed in the bank crosses nothing (K191): its row is an ordinary
            // one, checked with the totals below.
            let ended = !expired_items(&job.record).is_empty();
            assert!(!ended || crossed.is_empty(), "{:?}", job.record);
            for item in crossed.keys().chain(in_bank.keys().filter(|_| !ended)) {
                let n = crossed.get(item).copied().unwrap_or(0);
                assert_eq!(
                    (
                        own.get(item).copied().unwrap_or(0),
                        in_bank.get(item).copied()
                    ),
                    (n + uses(item), (n != 0).then_some(-n)),
                    "the rows of a bank transfer do not name what crossed: {:?}",
                    job.record
                );
            }
            assert_eq!(
                after.bank_gold - before.bank_gold,
                job.bank_gold,
                "the bank's gold changed by other than the record says: {:?}",
                job.record
            );
            if job.bank_gold != 0 {
                assert_eq!(
                    job.bank_gold, -gold,
                    "bank gold made or lost: {:?}",
                    job.record
                );
            }
            if !crossed.is_empty() {
                same_marks(&before.items, &after.items, &job.record);
            }
            note_bank(&mut self.stub.stats.bank, &job.record, &before.items);
            let logged_gold: i64 = job
                .record
                .log
                .iter()
                .filter_map(|e| match e {
                    ro_db::EconomyLogEntry::Gold { delta, .. } => Some(delta.get()),
                    ro_db::EconomyLogEntry::Item { .. }
                    | ro_db::EconomyLogEntry::Currency { .. } => None,
                })
                .sum();
            assert_eq!(
                gold, logged_gold,
                "gold changed by other than its log rows: {:?}",
                job.record
            );
            if job
                .record
                .log
                .iter()
                .any(|e| matches!(e, ro_db::EconomyLogEntry::Item { .. }))
            {
                // The pieces used in memory it carried leave without a row (K173 (1)).
                let expected = totals_of(
                    logged_items
                        .iter()
                        .chain(job.carried.iter())
                        .map(|(item, n)| (*item, *n)),
                );
                assert_eq!(
                    items, expected,
                    "items changed by other than their log rows and carried pieces: {:?}",
                    job.record
                );
                for (item, n) in &job.carried {
                    *self.stub.unlogged_destroyed.entry(*item).or_default() -= n;
                }
            } else {
                assert!(
                    items.values().all(|n| *n < 0),
                    "pieces made without a log row: {items:?} by {:?}",
                    job.record
                );
                for (item, n) in items {
                    *self.stub.unlogged_destroyed.entry(item).or_default() -= n;
                }
            }
            if !job.record.carried.is_empty() {
                if job.exchange {
                    self.stub.stats.carried_by_exchange += 1;
                } else {
                    self.stub.stats.carried_by_write_behind += 1;
                }
            }
            if job.exchange {
                self.stub.stats.exchanges_committed += 1;
                note_service(&mut self.stub.stats, &job.record);
                super::quests::note(&mut self.stub.stats.quests, &job.record);
                if let Some(left) = upgrade_of(&job.record) {
                    self.stub.stats.upgrades += 1;
                    if left {
                        self.stub.stats.upgraded += 1;
                    } else {
                        self.stub.stats.upgrades_destroyed += 1;
                    }
                }
                let expired = expired_items(&job.record);
                let bags = expired.iter().filter(|item| **item == BAG).count();
                self.stub.stats.bags_expired += bags;
                self.stub.stats.items_expired += expired.len() - bags;
                if job
                    .record
                    .counterpart
                    .is_some_and(|c| c.kind == u8::from(EconomyCounterpartKind::Ground))
                {
                    self.stub.stats.loot_commits += 1;
                }
            } else {
                self.stub.stats.write_behind_committed += 1;
                if is_take_off(&job.record) {
                    self.stub.stats.take_offs += 1;
                }
                if touches_a_bag(&job.record) {
                    self.stub.stats.bag_commits += 1;
                    if !job.record.carried.is_empty() {
                        self.stub.stats.bag_carried += 1;
                    }
                    if is_bag_merge(&job.record) {
                        self.stub.stats.bag_merges += 1;
                        if job.record.carried.len() == 2 {
                            self.stub.stats.bag_merges_carrying_both += 1;
                        }
                    }
                }
            }
        }
        if committed {
            packs::note(&mut self.stub.stats, &job.record, &before.items);
        }
        job.committed = committed;
        committed
    }

    /// Records the database's `answer` to job `index` and sends it, with the injected fault.
    pub(super) fn answer(&mut self, index: usize, answer: Result<(), ItemRepoError>, step: u64) {
        let committed = self.stub.jobs[index].committed;
        let job = &mut self.stub.jobs[index];
        let result = match answer {
            Ok(()) => Ok(()),
            Err(ItemRepoError::Conflict(_)) => Err(ItemTxnFailure::Conflict),
            Err(ItemRepoError::SerialTaken(serial)) => {
                self.stub.stats.taken += 1;
                if let Some(claim) = job.claim {
                    self.stub.retry_claims.push((job.character, claim));
                }
                Err(ItemTxnFailure::SerialTaken(ro_util::ItemSerial(serial)))
            }
            Err(ItemRepoError::OutcomeUnknown(_)) => Err(ItemTxnFailure::OutcomeUnknown),
            Err(ItemRepoError::NameTaken) => Err(ItemTxnFailure::NameTaken),
            Err(ItemRepoError::SoldOut) => Err(ItemTxnFailure::SoldOut),
            Err(ItemRepoError::AccountQuests) => Err(ItemTxnFailure::AccountQuests),
            Err(ItemRepoError::Db(_)) => Err(ItemTxnFailure::Database),
        };
        job.finished = true;
        job.committed = committed;
        job.result = Some(result);
        let partner = job.partner;
        match job.fault {
            Some(Fault::CrashBeforeReply) => {
                self.stub.stats.crashed += 1;
                if job.seq.is_multiple_of(2) {
                    // The writer reports what the database told it: the outcome is unknown.
                    if let Some(done) = job.done.take() {
                        let _ = done.send(result);
                    }
                } else {
                    // The writer ended without an answer.
                    job.done = None;
                }
                job.reply = Reply::Delivered(step);
            }
            Some(Fault::Reorder) => {
                self.stub.stats.reordered += 1;
                job.reply = Reply::HeldUntil(step + 1);
            }
            fault => {
                match fault {
                    Some(Fault::Refuse) => self.stub.stats.refused += 1,
                    Some(Fault::Delay { .. }) => self.stub.stats.delayed += 1,
                    _ => {}
                }
                if let Some(done) = job.done.take() {
                    let _ = done.send(result);
                }
                job.reply = Reply::Delivered(step);
            }
        }
        // The other side of a trade shares its answer.
        if let Some(partner) = partner {
            let (reply, result) = (self.stub.jobs[index].reply, self.stub.jobs[index].result);
            let other = &mut self.stub.jobs[partner];
            other.finished = true;
            other.result = result;
            other.reply = reply;
        }
    }
}
