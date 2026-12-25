//! Trades in the simulation (Phase 4 Task 10): the stub writes a trade once it is the oldest job of both
//! its characters, as the writer does, and checks the ledger of each side; the requests of the clients.

use ro_game::trade::TradeRpc;
use ro_protocol::enums::ETradeType;

use super::*;

impl AntiDupeSim {
    /// Takes a trade job: one job per side, the first one holding the record and the answer.
    pub(super) fn take_trade(&mut self, job: ro_game::persist::TradeJob) {
        let order = self.stub.order();
        let fault = self.stub.faults.pop_front().flatten();
        let first = self.stub.jobs.len();
        for (side, record) in job.record.sides.iter().enumerate() {
            let character = record.character;
            let presence = self
                .chars
                .iter()
                .find(|ch| ch.id == character)
                .map_or(0, |ch| ch.presence);
            let items = self.stub.delta_of(record);
            let carried = self.stub.decrements_of(&record.carried);
            self.stub.stats.jobs += 1;
            self.stub.jobs.push(Job {
                character,
                claim: None,
                presence,
                exchange: true,
                items,
                carried,
                gold: record.gold.map_or(0, |g| g.delta.get()),
                bank_gold: 0,
                record: record.clone(),
                done: None,
                fault: if side == 0 { fault } else { None },
                commit_at: None,
                finished: false,
                committed: false,
                result: None,
                reply: Reply::Waiting,
                seq: first + side,
                order,
                partner: Some(if side == 0 { first + 1 } else { first }),
                trade: None,
                social: None,
            });
        }
        self.stub.jobs[first].done = Some(job.done);
        self.stub.jobs[first].trade = Some(job.record);
    }

    /// Commits the trade of job `index` once it is the oldest unanswered job of both characters; whether
    /// the character of `index` may go on.
    pub(super) fn commit_trade(&mut self, index: usize, step: u64) -> bool {
        let Some(partner) = self.stub.jobs[index].partner else {
            return false;
        };
        if self.stub.jobs[index].trade.is_none() {
            // The second side: written with the first one.
            return self.stub.jobs[partner].finished;
        }
        let order = self.stub.jobs[index].order;
        let other = self.stub.jobs[partner].character;
        let waits = self
            .stub
            .jobs
            .iter()
            .any(|j| j.character == other && !j.finished && j.order < order)
            || self
                .stub
                .saves
                .iter()
                .any(|s| s.character == other && !s.finished && s.order < order);
        if waits {
            return false;
        }
        let job = &mut self.stub.jobs[index];
        if let Some(Fault::Delay { ticks }) = job.fault {
            let at = *job.commit_at.get_or_insert(step + u64::from(ticks));
            if at > step {
                return false;
            }
        }
        match job.fault {
            Some(Fault::Refuse) => self.repo.inject_txn_fault(TxnFault::Refuse),
            Some(Fault::CrashBeforeReply) => self.repo.inject_txn_fault(TxnFault::LoseAnswer),
            _ => {}
        }
        let sides = [index, partner];
        let before = sides.map(|i| self.db_state(self.stub.jobs[i].character));
        let rows = sides.map(|i| self.repo.economy_log(self.stub.jobs[i].character).len());
        let trade = self.stub.jobs[index].trade.clone().unwrap();
        let answer = ready(self.repo.apply_trade(&trade));
        let ok = answer.is_ok();
        let committed = [
            self.account(index, &before[0], rows[0], ok),
            self.account(partner, &before[1], rows[1], ok),
        ];
        assert_eq!(
            committed[0], committed[1],
            "a trade wrote one side only: {trade:?}"
        );
        let gold: i64 = sides.iter().map(|i| self.stub.jobs[*i].gold).sum();
        assert_eq!(gold, 0, "a trade made or lost gold");
        if committed[0] {
            self.stub.stats.trades += 1;
            if trade.sides.iter().any(|s| !s.carried.is_empty()) {
                self.stub.stats.trades_carrying += 1;
            }
            if trade.sides.iter().any(|s| s.gold.is_some()) {
                self.stub.stats.trades_with_gold += 1;
            }
            let kept = trade.sides[1].ops.iter().chain(&trade.sides[0].ops).any(|op| {
                matches!(op, ItemOpRecord::Create { item, .. }
                    if trade.sides.iter().flat_map(|s| &s.ops).any(|o| matches!(o, ItemOpRecord::Delete { serial, .. } if *serial == item.serial)))
            });
            if kept {
                self.stub.stats.trades_keeping_serials += 1;
            }
            let known: BTreeMap<i64, i32> = before
                .iter()
                .flat_map(|state| packs::of_rows(&state.items))
                .collect();
            let used = trade.sides.iter().flat_map(|s| &s.ops).filter(|op| {
                matches!(op, ItemOpRecord::Create { item, .. }
                    if known.get(&item.serial).is_some_and(|uses| item.duration < *uses))
            });
            self.stub.stats.packs.traded_used += used.count();
        }
        self.answer(index, answer, step);
        true
    }

    /// The trade request `rpc` of `who` (its client's RPC, served by the instance's inbound seam).
    pub fn trade(&mut self, who: usize, rpc: TradeRpc) {
        if let Some((channel, player)) = self.placed(who) {
            self.channels[channel].instance.trade_rpc(player, rpc);
        }
        // An Exchange that started is queued: the stub takes it before the ledger is checked.
        self.take_jobs();
        self.check();
    }

    /// `who` asks `other`, who accepts: both windows are open when both are in one channel.
    pub fn open_trade(&mut self, who: usize, other: usize) {
        let Some((channel, them)) = self.placed(other) else {
            return;
        };
        let target = self.channels[channel].instance.pawn_ref(them);
        self.trade(
            who,
            TradeRpc::Request {
                target,
                kind: ETradeType::Normal,
            },
        );
        self.trade(
            other,
            TradeRpc::Agree {
                kind: ETradeType::Normal,
            },
        );
        if self.player(who).is_some_and(Player::trading) {
            self.stub.stats.trade_windows += 1;
        }
    }

    /// `who` walks `cm` east (test support: the sim's players have no movement of their own).
    pub fn walk(&mut self, who: usize, cm: f32) {
        if let Some((channel, player)) = self.placed(who)
            && let Some(p) = self.channels[channel].instance.player_mut(player)
        {
            p.unit.position.x += cm;
        }
    }
}
