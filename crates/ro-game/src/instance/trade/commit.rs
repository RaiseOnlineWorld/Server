//! The Exchange of a trade (Phase 4 Task 10; spec 11.4): both sides planned against the inventories as
//! they are, locked, written in one database transaction (`ro_db::TradeRecord`) and carried out in memory
//! when its commit is answered, both in the same apply pass.
//!
//! **Before anything is locked** both sides are planned with what each gives away taken into account
//! (room, stacks, weight, gold and its cap); a side that does not fit ends the trade, nothing changed. The
//! offers stop holding their slots, then both transactions take their locks, their serials (an item that
//! changes hands keeps its own, which the partner gives away in the same transaction) and the uses kept in
//! memory of the slots they touch.
//!
//! **The answer affects both players the same way**: a commit is carried out for both, a refusal releases
//! both and gives everything back, an unknown outcome disconnects both (K145), so each one's next entry
//! loads what the database holds. A player that left at the deadline meanwhile is loaded from the database
//! by its next entry; the other one is settled here.

use jiff::Timestamp;
use tokio::sync::oneshot;

use super::{Stage, TradeEnd};
use crate::instance::items::settle::outcome_of;
use crate::instance::{Instance, LeaveReason};
use crate::item::trade_side::{Handed, TradeSide};
use crate::item::{
    Consumed, Counterpart, Give, ItemOp, ItemTxn, ItemTxnFailure, PendingTxn, Settled, TxnAction,
    TxnId, TxnLimits, TxnNotice, TxnRequest, plan,
};
use crate::persist::{PersistJob, TradeJob};
use crate::trade::Offer;
use crate::unit::PlayerId;
use ro_db::TradeRecord;
use ro_util::{CharacterId, Gold};

/// The side of `offers[own]` against `offers[other]`; `giver` is the partner's inventory, to tell whether it
/// gives a whole item.
fn side_of(
    offers: &[Offer; 2],
    own: usize,
    partner: CharacterId,
    giver: &crate::item::Inventory,
) -> TradeSide {
    let (mine, theirs) = (&offers[own], &offers[own ^ 1]);
    TradeSide {
        give: mine
            .sources()
            .map(|(at, count)| Give { at, count })
            .collect(),
        receive: theirs
            .slots()
            .iter()
            .flat_map(|slot| slot.sources.iter().map(move |source| (slot, *source)))
            .map(|(slot, (at, count))| {
                let held = giver.get(at);
                Handed {
                    // The item as it lies in the partner's slot: its own serial.
                    item: ro_game_item(held.copied().unwrap_or(slot.item), count),
                    whole: held.is_some_and(|held| held.amount == count),
                }
            })
            .collect(),
        gold_delta: theirs.gold().saturating_sub(mine.gold()),
        partner,
    }
}

/// `item` with `count` pieces.
fn ro_game_item(item: crate::item::ItemInstance, count: u32) -> crate::item::ItemInstance {
    crate::item::ItemInstance {
        amount: count,
        ..item
    }
}

impl Instance {
    /// Both confirmed the offers: their Exchange starts (module documentation). `retried`: the first attempt
    /// was refused because a new serial was taken (K58).
    pub(in crate::instance) fn commit_trade(&mut self, key: u64, retried: bool) {
        let Some(trade) = self.trades.open.get(&key) else {
            return;
        };
        // Nothing changes hands (nothing offered, or only the same gold both ways): no Exchange.
        let [a, b] = &trade.offers;
        if a.slots().is_empty() && b.slots().is_empty() && a.gold() == b.gold() {
            self.end_trade(key, TradeEnd::Cancelled);
            return;
        }
        let sides = trade.sides;
        let offers = trade.offers.clone();
        let is_sale = trade.sale.is_some();
        match self.plan_trade(sides, &offers) {
            Ok(txns) => {
                let txns = if is_sale {
                    // The log names the stall, not a trade window (`EconomyCounterpartKind::Merchant`).
                    txns.map(|txn| match txn.counterpart() {
                        Counterpart::Player(partner) => {
                            txn.with_counterpart(Counterpart::Merchant(partner))
                        }
                        _ => txn,
                    })
                } else {
                    txns
                };
                if let Err(failure) = self.start_trade(key, sides, &offers, txns, retried) {
                    tracing::debug!(trade = key, %failure, "trade not started");
                    self.end_trade(key, TradeEnd::Cancelled);
                }
            }
            Err(error) => {
                tracing::debug!(trade = key, %error, "a side of the trade does not fit");
                // A side gone or one that gets nothing and gives nothing is no lack of room.
                let why = if matches!(error, crate::item::TxnError::ReasonMismatch) {
                    TradeEnd::Cancelled
                } else {
                    TradeEnd::NoRoom
                };
                self.end_trade(key, why);
            }
        }
    }

    /// Plans both sides against the inventories without the offers' holds.
    pub(in crate::instance) fn plan_trade(
        &self,
        sides: [PlayerId; 2],
        offers: &[Offer; 2],
    ) -> Result<[ItemTxn; 2], crate::item::TxnError> {
        let unavailable = crate::item::TxnError::ReasonMismatch;
        let characters = sides.map(|id| self.players.get(id).map(|p| p.player.character));
        let [Some(a), Some(b)] = characters else {
            return Err(unavailable);
        };
        let mut planned = Vec::with_capacity(2);
        for (own, (id, partner)) in [(sides[0], b), (sides[1], a)].into_iter().enumerate() {
            let placed = self.players.get(id).ok_or(unavailable)?;
            let giver = &self
                .players
                .get(sides[own ^ 1])
                .ok_or(unavailable)?
                .player
                .inventory;
            let player = &placed.player;
            let mut inventory = player.inventory.clone();
            let offer = &offers[own];
            inventory.release_offered(offer.sources().map(|(at, _)| at), offer.gold());
            let limits = TxnLimits::for_player(player, self.item_deps.gold_carry_cap);
            let request = TxnRequest {
                id: TxnId::DRAFT,
                character: player.character,
                action: TxnAction::Trade(side_of(offers, own, partner, giver)),
            };
            planned.push(plan(
                &inventory,
                player.gold,
                &self.session.content.items,
                &limits,
                request,
            )?);
        }
        let [first, second]: [ItemTxn; 2] = planned.try_into().map_err(|_| unavailable)?;
        Ok([first, second])
    }

    /// Locks both transactions and queues them as one job.
    fn start_trade(
        &mut self,
        key: u64,
        sides: [PlayerId; 2],
        offers: &[Offer; 2],
        mut txns: [ItemTxn; 2],
        retried: bool,
    ) -> Result<(), ItemTxnFailure> {
        let occurred_at = Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|_| ItemTxnFailure::Unavailable)?;
        if self.persist.is_degraded() {
            return Err(ItemTxnFailure::Unavailable);
        }
        self.next_txn_id = self.next_txn_id.saturating_add(1);
        let id = TxnId(self.next_txn_id);
        for txn in &mut txns {
            txn.stamp(id);
        }
        self.draw_trade_serials(sides, &mut txns)?;
        let cap = self.item_deps.gold_carry_cap;
        let items = &self.session.content.items;
        let mut records = Vec::with_capacity(2);
        let mut weights = [0u32; 2];
        for (own, txn) in txns.iter().enumerate() {
            let placed = self.players.get(sides[own]).ok_or(ItemTxnFailure::Stale)?;
            if placed.is_leaving() || placed.player.is_detached() {
                return Err(ItemTxnFailure::Unavailable);
            }
            let given_singles = txn.ops().iter().any(|op| {
                matches!(op, ItemOp::Delete { serial, .. } if placed.player.duration_is_held(*serial))
            });
            if given_singles {
                return Err(ItemTxnFailure::Stale);
            }
            let mut inventory = placed.player.inventory.clone();
            let offer = &offers[own];
            inventory.release_offered(offer.sources().map(|(at, _)| at), offer.gold());
            weights[own] = txn.weight_in(&inventory, items);
            records.push(txn.to_record(&inventory, items, Some(cap), occurred_at)?);
        }
        let [mut first, mut second]: [ro_db::ItemTxnRecord; 2] =
            records.try_into().map_err(|_| ItemTxnFailure::Stale)?;
        // From here on the offers no longer hold their slots: the transactions lock them.
        let mut carried: [Vec<Consumed>; 2] = [Vec::new(), Vec::new()];
        for own in [0, 1] {
            let Some(placed) = self.players.get_mut(sides[own]) else {
                self.undo_trade_start(sides, offers, &txns, &weights, &mut carried, own);
                return Err(ItemTxnFailure::Stale);
            };
            let offer = &offers[own];
            placed
                .player
                .inventory
                .release_offered(offer.sources().map(|(at, _)| at), offer.gold());
            if placed
                .player
                .inventory
                .lock(&txns[own], weights[own])
                .is_err()
            {
                self.undo_trade_start(sides, offers, &txns, &weights, &mut carried, own);
                return Err(ItemTxnFailure::Stale);
            }
            carried[own] = placed
                .player
                .consumed_mut()
                .take_touched(&txns[own].touched());
        }
        first.carried = carried[0].iter().map(Consumed::record).collect();
        second.carried = carried[1].iter().map(Consumed::record).collect();
        let (done, reply) = oneshot::channel();
        let job = PersistJob::Trade(Box::new(TradeJob {
            record: TradeRecord {
                sides: [first, second],
            },
            done,
        }));
        if self.persist.try_enqueue(job).is_err() {
            self.undo_trade_start(sides, offers, &txns, &weights, &mut carried, 2);
            return Err(ItemTxnFailure::Unavailable);
        }
        let [txn_a, txn_b] = txns;
        let sale = self.trades.open.get(&key).and_then(|trade| trade.sale);
        for (own, txn) in [(0, txn_a), (1, txn_b)] {
            let Some(placed) = self.players.get_mut(sides[own]) else {
                continue;
            };
            placed
                .player
                .consumed_mut()
                .carry(id, std::mem::take(&mut carried[own]));
            let given: Vec<ro_util::ItemSerial> = txn
                .ops()
                .iter()
                .filter_map(|op| match op {
                    ItemOp::Delete { serial, .. } => Some(*serial),
                    _ => None,
                })
                .collect();
            // A save meanwhile leaves the durations of the given items alone: the trade writes them.
            placed.player.hold_durations(id, given);
            let delta = Gold(txn.gold_delta());
            placed.player.push_pending(PendingTxn {
                txn,
                weight_in: weights[own],
                retried,
                notice: match sale {
                    None => TxnNotice::Traded { delta, cap },
                    Some(_) if own == 0 => TxnNotice::StallSold { delta, cap },
                    Some(sale) => TxnNotice::StallBought {
                        delta,
                        cap,
                        line: sale.line,
                        count: sale.count,
                    },
                },
            });
        }
        if let Some(trade) = self.trades.open.get_mut(&key) {
            trade.stage = Stage::Committing {
                txn: id,
                done: Some(reply),
                retried,
            };
        }
        Ok(())
    }

    /// Takes back what [`Self::start_trade`] did for the sides before `upto` (2: both), so the offers hold
    /// their slots again and nothing is carried.
    fn undo_trade_start(
        &mut self,
        sides: [PlayerId; 2],
        offers: &[Offer; 2],
        txns: &[ItemTxn; 2],
        weights: &[u32; 2],
        carried: &mut [Vec<Consumed>; 2],
        upto: usize,
    ) {
        for own in [0, 1] {
            let Some(placed) = self.players.get_mut(sides[own]) else {
                continue;
            };
            if own < upto {
                placed.player.inventory.unlock(&txns[own], weights[own]);
                placed
                    .player
                    .consumed_mut()
                    .give_back(std::mem::take(&mut carried[own]));
            }
            let offer = &offers[own];
            placed
                .player
                .inventory
                .hold_offered_again(offer.sources().map(|(at, _)| at), offer.gold());
        }
    }

    /// Apply phase: the writer answered the trade `key` (module documentation).
    pub(in crate::instance) fn settle_trade(
        &mut self,
        key: u64,
        result: Result<(), ItemTxnFailure>,
    ) {
        let Some(trade) = self.trades.remove(key) else {
            return;
        };
        let Stage::Committing { txn, retried, .. } = trade.stage else {
            return;
        };
        let mut pendings: [Option<PendingTxn>; 2] = [None, None];
        for (own, player) in trade.sides.into_iter().enumerate() {
            if let Some(placed) = self.players.get_mut(player) {
                let undecided = result.is_err_and(|failure| failure.is_outcome_unknown());
                placed.player.release_durations(txn, undecided);
                placed
                    .player
                    .consumed_mut()
                    .settle(txn, Settled::of(&result));
                pendings[own] = placed.player.take_pending(txn);
                placed.player.set_trading(false);
            }
        }
        if let Err(failure) = result
            && failure.is_outcome_unknown()
        {
            tracing::error!(
                trade = key,
                %failure,
                "the database may hold the trade or not; both players are disconnected and load the stored state next"
            );
            for player in trade.sides {
                if let Some(placed) = self.players.get_mut(player) {
                    placed.player.forget_changed_durations();
                }
                if self.players.contains_key(player) {
                    self.remove_player(player, LeaveReason::Kicked);
                }
            }
            return;
        }
        for (own, player) in trade.sides.into_iter().enumerate() {
            if let (Some(placed), Some(pending)) = (self.players.get_mut(player), &pendings[own]) {
                placed
                    .player
                    .inventory
                    .unlock(&pending.txn, pending.weight_in);
            }
        }
        match result {
            Ok(()) => {
                self.carry_out_trade(trade.sides, &pendings);
                if let Some(sale) = trade.sale {
                    self.sale_done(trade.sides, sale);
                }
            }
            Err(ItemTxnFailure::SerialTaken(serial))
                if !retried
                    && !pendings
                        .iter()
                        .flatten()
                        .any(|pending| pending.txn.reinserts(serial)) =>
            {
                tracing::warn!(
                    trade = key,
                    "a new item serial of the trade was taken; drawing again"
                );
                self.retry_trade(trade, &pendings);
            }
            Err(failure) => {
                tracing::debug!(trade = key, %failure, "trade refused by the database; nothing changed");
                if let Some(sale) = trade.sale {
                    self.sale_failed(trade.sides, sale);
                    return;
                }
                for player in trade.sides {
                    if let Some(placed) = self.players.get(player)
                        && let Ok(call) = placed.player.trade_ended(true)
                    {
                        self.trade_call(player, call);
                    }
                }
            }
        }
    }

    /// The trade again with new serials, the offers holding their slots until it starts.
    fn retry_trade(&mut self, mut trade: super::Trade, pendings: &[Option<PendingTxn>; 2]) {
        for (own, player) in trade.sides.into_iter().enumerate() {
            if let Some(placed) = self.players.get_mut(player) {
                if trade.sale.is_none() {
                    placed.player.set_trading(true);
                }
                let offer = &trade.offers[own];
                placed
                    .player
                    .inventory
                    .hold_offered_again(offer.sources().map(|(at, _)| at), offer.gold());
            }
        }
        trade.stage = Stage::Open;
        if pendings.iter().any(Option::is_none) {
            // A side left meanwhile: the window of the other one ends, as an open one does.
            self.end_removed_trade(&trade, TradeEnd::Cancelled);
            return;
        }
        if trade.sale.is_some() {
            let key = self.trades.insert_sale(trade);
            self.commit_trade(key, true);
            return;
        }
        // Back under a new key; one of its players cannot have another trade meanwhile (both stayed busy),
        // but if one had, the trade ends.
        match self.trades.insert(trade) {
            Ok(key) => self.commit_trade(key, true),
            Err(trade) => self.end_removed_trade(&trade, TradeEnd::Cancelled),
        }
    }

    /// The commit arrived: both sides are carried out in this pass. A side whose committed outcome does
    /// not fit its inventory (a bug) is disconnected first and leaves the registry, so the other side's check
    /// does not take its given items for a second holder; then the given items of both leave the registry
    /// before either side's received ones enter it, and another player that holds an item one side receives
    /// is disconnected (its memory is wrong; its next entry loads what is stored, P9-320).
    fn carry_out_trade(&mut self, sides: [PlayerId; 2], pendings: &[Option<PendingTxn>; 2]) {
        let items = &self.session.content.items;
        let mut outcomes = Vec::with_capacity(2);
        for (own, player) in sides.into_iter().enumerate() {
            let (Some(placed), Some(pending)) = (self.players.get(player), &pendings[own]) else {
                outcomes.push(None);
                continue;
            };
            outcomes.push(Some(outcome_of(&placed.player, &pending.txn, items)));
        }
        let mut fitting = Vec::with_capacity(2);
        for ((player, outcome), pending) in sides.into_iter().zip(outcomes).zip(pendings) {
            let (Some(outcome), Some(pending)) = (outcome, pending) else {
                continue;
            };
            match outcome {
                Ok(outcome) => fitting.push((player, outcome, pending)),
                Err(failure) => {
                    let character = pending.txn.character();
                    tracing::error!(character_id = character.0, %failure, "a committed trade does not fit the inventory; the player is disconnected and loads the stored state next");
                    self.remove_player(player, LeaveReason::Kicked);
                }
            }
        }
        for (player, outcome, pending) in &fitting {
            self.serials
                .release(*player, &pending.txn, &outcome.inventory);
        }
        for (player, outcome, pending) in fitting {
            let character = pending.txn.character();
            // The database holds the trade: a player whose memory holds a received item is the wrong
            // one and is disconnected (closing audit A-7, P9-320); only a registry out of step
            // disconnects this side instead.
            if !self.send_stale_holders_away(player, character, &pending.txn) {
                self.remove_player(player, LeaveReason::Kicked);
                continue;
            }
            let effect = match self.players.get_mut(player) {
                Some(placed) => outcome.carry_out(&mut placed.player, player),
                None => continue,
            };
            self.serials.insert(player, &pending.txn);
            let changes = self.apply_change(player, effect);
            self.tell_applied(player, &pending.notice, &changes, &[]);
        }
    }
}
