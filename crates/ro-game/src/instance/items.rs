//! Item transactions in the instance (spec 11.4, R-ARCH-7; plan Phase 3 Task 15): the apply phase
//! carries out what [`crate::item::plan`] checked in compute.
//!
//! **Start** ([`Effect::ItemTxn`]). The transaction gets the instance's id and, for its new
//! items, serials from the injected source (an item inserted again keeps its own, D-2). It is
//! checked again against the inventory and the balance as they are now: effects of the same tick
//! may have changed them since it was planned, and a slot of a pending exchange is locked. Then:
//! - an Exchange locks its slots and reserves its gold and weight, and is handed to persistence;
//!   it waits for its reply ([`PendingTxn`]). A queue that refuses it releases the locks again;
//! - a Consume or a Rearrange is computed on a copy, handed to persistence and, once the queue
//!   took it, applied (written behind). The durations it sets (a repair, a restore) are held back
//!   from the character's saves until its answer is settled (final re-review N-2 follow-up);
//! - every transaction carries the uses kept in memory of the stacks it touches (K173 (1),
//!   [`crate::item::consumed`]): they are written first in its database transaction; its answer
//!   ends them (a commit), gives them back (a refusal, a drop) or leaves them to the database (an
//!   unknown outcome).
//!
//! **Kept in memory** (K173 (1), K176, [`Instance::try_keep_consume`]). Every used item (whatever
//! an item use or a cast landing takes) is carried out in memory only and queues nothing; its pieces
//! wait in the player's ledger until a transaction carries them or a save writes them.
//!
//! Nothing can fail after the queue took a job, so the instance never reports "refused" for a job
//! the database may still apply. A transaction that fails any of these steps changes nothing
//! ([`Effect::ItemTxnRefused`]).
//!
//! **Reply.** The writer answers every transaction on a channel of its own; the input phase polls
//! them without waiting (R-ARCH-1) and turns a ready one into
//! [`InstanceInput::ItemTxnDone`](super::InstanceInput::ItemTxnDone), which is settled here:
//! - a committed Exchange is unlocked and applied ([`Effect::InventoryChanged`]);
//! - a refused Exchange is unlocked and nothing else changes. A taken serial of a new item is
//!   drawn again and the exchange runs once more (K58); a taken serial of an item inserted again
//!   is a dupe attempt, refused and logged at `error` (D-2);
//! - a refused write-behind transaction means memory and database disagree: it is logged at
//!   `error` and the player is disconnected, so its next entry loads the database's state (D-1:
//!   "a conflict reloads the character's items from the database"; the in-place reload is gap
//!   G-P3-27). A taken serial of a split (a Rearrange) ends the same way: the split is applied in
//!   memory already, so it is not drawn again (practically impossible at 2^63 values, K58);
//! - an unknown outcome ([`ItemTxnFailure::is_outcome_unknown`]: the commit failed, or the writer
//!   ended first) disconnects the player in every class: the database may hold the transaction or
//!   not, so memory can follow neither way, and the next entry loads what the database decided
//!   (Task 15 review C1).
//! - the answer to a pick-up whose player already left still settles its box entry (the instance
//!   keeps the receiver, [`super::loot::OrphanPickUp`]): a refusal offers the entry again, a commit
//!   or an unknown outcome takes it (spec 11.4; Task 33 ruling). The answers of the player's other
//!   transactions have nothing left to change in this instance.
//!
//! **No timeout.** A pending exchange waits for its reply however long the writer retries a
//! database that is unreachable: a queued job cannot be recalled, so releasing its locks early
//! would let a second transaction spend what the first may still commit. Spec 11.4's "on error
//! or timeout the lock is released" holds for a refusal; a leaving player waits at most
//! `pending_deadline` (gap G-P3-30).
//!
//! **Handover barrier.** A player with a pending exchange does not leave: the leave is kept and
//! carried out when the last reply arrived, or after `pending_deadline` at the latest
//! ([`Instance::leave_or_wait`]). Its final save is queued after its transactions, and the writer
//! keeps a character's jobs in order, so the next instance loads the committed state.

use super::inventory::changes_of;
use super::{Instance, InstanceInput, LeaveReason, trade};
use crate::effect::Effect;
use crate::item::bank::balance_after;
use crate::item::service::SealDesk;
use crate::item::{
    Consumed, ItemOp, ItemTxn, ItemTxnFailure, PendingTxn, SerialSource, Settled, TxnClass, TxnId,
    TxnLimits, TxnNotice,
};
use crate::persist::{ItemTxnJob, PersistConfig, PersistJob};
use crate::player::points::PriceKind;
use crate::unit::PlayerId;
use jiff::Timestamp;
use ro_protocol::enums::EExpChangeProcessTye;
use ro_util::Gold;
use std::time::{Duration, Instant};
use tokio::sync::oneshot;

mod rune;
pub(super) mod settle;

use settle::{durations_set_by, outcome_of};

/// The pieces of an item that does not stack.
const SINGLE_PIECE: u32 = 1;

/// What the item transactions of an instance need from outside (R-ARCH-8).
pub struct ItemDeps {
    /// The source of new item serials (K58). `None`: a transaction that creates an item is
    /// refused.
    pub serials: Option<Box<dyn SerialSource>>,
    /// The most gold a character carries (`GoldCarryCap` of `content.mechanic_setting`, D-7;
    /// `ro_content::MechanicSettings::gold_carry_cap`).
    pub gold_carry_cap: Gold,
    /// How long a leaving player waits for the replies of its pending exchanges (spec 11.4): the
    /// server gives `persistence.drain_deadline_s`, but less than an instance gets to stop.
    pub pending_deadline: Duration,
    /// Whether the developer test shop (list 1000) is open: `game.server_settings.test_shop_open`
    /// (K55, `npc_shop_item.md` §2d.4), read at boot, changed by [`crate::instance::InstanceInput::TestShop`]; open by
    /// default.
    pub test_shop_open: bool,
    /// `[items] helper_every_channel` (K211, Phase 4 Task 33): the player helper runs on every channel;
    /// off, `content.zone_channel_rule` decides. `false` by default.
    pub helper_every_channel: bool,
    /// `[items] permissive_equip` (K102, D-3; [`crate::equipment::ItemsConfig`]): accept every
    /// equip into a range-checked slot without the equip rules. `false` by default.
    pub permissive_equip: bool,
    /// The desk that checks the item protection passwords off the tick
    /// ([`crate::item::service::desk`], Phase 4 Task 11c); `None`: no item is locked or unlocked.
    pub seal_desk: Option<SealDesk>,
    /// The key of the web shop's order tokens (Phase 4 Task 28, [`crate::cash_shop::token`]);
    /// `None`: no order is sent into the game.
    pub shop_key: Option<crate::cash_shop::token::ShopKey>,
    /// The desk that reads the waiting rewards off the tick ([`crate::reward::desk`], Phase 7 Task 7);
    /// `None`: they stay in the database.
    pub rewards: Option<crate::reward::desk::RewardDesk>,
    /// The desk that reads the New Year pool of broken items off the tick ([`crate::broken_pool::desk`], K412 (3));
    /// `None`: a present box that draws the pool is not opened.
    pub broken_pool: Option<crate::broken_pool::desk::PoolDesk>,
}

impl ItemDeps {
    /// The carry cap `gold_carry_cap` (the content's `GoldCarryCap`), no serial source (a
    /// transaction that creates an item is refused), the default drain deadline and the test shop
    /// open (K55's default).
    pub fn new(gold_carry_cap: Gold) -> Self {
        Self {
            serials: None,
            gold_carry_cap,
            pending_deadline: Duration::from_secs(PersistConfig::default().drain_deadline_s.get()),
            test_shop_open: true,
            helper_every_channel: false,
            permissive_equip: false,
            seal_desk: None,
            shop_key: None,
            rewards: None,
            broken_pool: None,
        }
    }
}

impl std::fmt::Debug for ItemDeps {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ItemDeps")
            .field("serials", &self.serials.is_some())
            .field("gold_carry_cap", &self.gold_carry_cap)
            .field("pending_deadline", &self.pending_deadline)
            .field("test_shop_open", &self.test_shop_open)
            .field("helper_every_channel", &self.helper_every_channel)
            .field("permissive_equip", &self.permissive_equip)
            .field("seal_desk", &self.seal_desk.is_some())
            .field("shop_key", &self.shop_key.is_some())
            .field("rewards", &self.rewards.is_some())
            .field("broken_pool", &self.broken_pool.is_some())
            .finish()
    }
}

/// The awaited answer of the persistence writer to one transaction.
#[derive(Debug)]
pub(super) struct TxnReply {
    pub(super) id: TxnId,
    pub(super) done: oneshot::Receiver<Result<(), ItemTxnFailure>>,
}

/// A leave that waits for the player's pending exchanges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Leaving {
    pub(super) reason: LeaveReason,
    pub(super) since: Instant,
}

/// Whether `record` changes the stored action points itself. What the player owes goes there first: the price must
/// be covered, and a reward that arrives before the save that starts a new month would end with the old one.
/// The price in battle points and experience an item transaction takes (P9-481), if any.
fn point_price(record: &ro_db::ItemTxnRecord) -> Option<ro_db::PricePoints> {
    match record.reward.as_deref() {
        Some(ro_db::RewardWrite::Points { price, .. }) => Some(*price),
        _ => None,
    }
}

/// The reason an experience price is logged with: a spin of the wheel, else none of the client's (guessed).
fn experience_reason(record: &ro_db::ItemTxnRecord) -> EExpChangeProcessTye {
    match record.reward.as_deref() {
        Some(ro_db::RewardWrite::Points { spin: Some(_), .. }) => {
            EExpChangeProcessTye::SpinBoardEvent
        }
        _ => EExpChangeProcessTye::None,
    }
}

fn writes_action_points(record: &ro_db::ItemTxnRecord) -> bool {
    let awakens = record
        .awake
        .as_ref()
        .is_some_and(|awake| awake.action_points != 0);
    let buys = matches!(
        record.shop_order.as_deref(),
        Some(ro_db::ShopOrderWrite::Purchase(purchase)) if purchase.action_points.is_some()
    );
    let delivers = matches!(
        record.reward.as_deref(),
        Some(ro_db::RewardWrite::Deliver { action_points, .. }) if *action_points != 0
    );
    awakens || buys || delivers
}

/// Whether `gold` allows the change `delta` beside what the pending exchanges hold back, inside
/// 0 ..= `cap`.
fn gold_allows(gold: Gold, reserve: crate::item::Reserve, delta: i64, cap: Gold) -> bool {
    if delta < 0 {
        gold.0
            .checked_sub(reserve.gold_out)
            .and_then(|free| free.checked_add(delta))
            .is_some_and(|left| left >= 0)
    } else {
        gold.0
            .checked_add(reserve.gold_in)
            .and_then(|held| held.checked_add(delta))
            .is_some_and(|after| after <= cap.0)
    }
}

/// The weight `inventory` carries once the Rearrange `txn` is carried out on a copy of it; `None` when an
/// op does not fit or the weight cannot be computed (the transaction is refused then).
fn rearranged_weight(
    inventory: &crate::item::Inventory,
    txn: &ItemTxn,
    items: &ro_content::ItemTable,
) -> Option<u32> {
    let mut next = inventory.clone();
    for op in txn.ops() {
        next.step(op, items).ok()?;
    }
    next.total_weight(items).ok()
}

impl Instance {
    /// Whether the equip rules are bypassed ([`ItemDeps::permissive_equip`], K102).
    pub fn permissive_equip(&self) -> bool {
        self.item_deps.permissive_equip
    }

    /// The limits a transaction of `player` is planned and applied against; `None` when the player
    /// is not here.
    pub fn txn_limits(&self, player: PlayerId) -> Option<TxnLimits> {
        let placed = self.players.get(player)?;
        Some(TxnLimits::for_player(
            &placed.player,
            self.item_deps.gold_carry_cap,
        ))
    }

    /// Input phase: turns every answer of the persistence writer that is ready into an input,
    /// oldest first per player, without waiting. An answer whose sender is gone counts as
    /// [`ItemTxnFailure::Lost`].
    pub(super) fn poll_txn_replies(&mut self) {
        for placed in self.players.values_mut() {
            while let Some(reply) = placed.txn_replies.front_mut() {
                let result = match reply.done.try_recv() {
                    Ok(result) => result,
                    Err(oneshot::error::TryRecvError::Empty) => break,
                    Err(oneshot::error::TryRecvError::Closed) => Err(ItemTxnFailure::Lost),
                };
                let txn = reply.id;
                placed.txn_replies.pop_front();
                self.inputs.push(Some(InstanceInput::ItemTxnDone {
                    character: placed.player.character,
                    txn,
                    result,
                }));
            }
        }
        // The trades' Exchanges (Phase 4 Task 10).
        for (key, trade) in &mut self.trades.open {
            let trade::Stage::Committing {
                done: Some(done), ..
            } = &mut trade.stage
            else {
                continue;
            };
            let result = match done.try_recv() {
                Ok(result) => result,
                Err(oneshot::error::TryRecvError::Empty) => continue,
                Err(oneshot::error::TryRecvError::Closed) => Err(ItemTxnFailure::Lost),
            };
            if let trade::Stage::Committing { done, .. } = &mut trade.stage {
                *done = None;
            }
            self.inputs.push(Some(InstanceInput::TradeDone {
                trade: *key,
                result,
            }));
        }
        // The pick-ups whose player left (Task 33 ruling): their answers still settle the entries.
        for orphan in &mut self.loot.orphans {
            let Some(done) = orphan.done.as_mut() else {
                continue;
            };
            let result = match done.try_recv() {
                Ok(result) => result,
                Err(oneshot::error::TryRecvError::Empty) => continue,
                Err(oneshot::error::TryRecvError::Closed) => Err(ItemTxnFailure::Lost),
            };
            orphan.done = None;
            self.inputs.push(Some(InstanceInput::ItemTxnDone {
                character: orphan.character,
                txn: orphan.txn,
                result,
            }));
        }
    }

    /// Apply phase, [`Effect::ItemTxn`]: starts a planned transaction (module documentation); the
    /// client hears the change as [`TxnNotice::Changed`] (Task 19).
    pub(super) fn start_item_txn(&mut self, player: PlayerId, txn: ItemTxn) {
        self.start_noticed_txn(player, txn, TxnNotice::Changed);
    }

    /// Checks, queues and then applies or locks `txn`. `Ok(Some)` is the change to announce.
    pub(super) fn try_start_item_txn(
        &mut self,
        player: PlayerId,
        txn: ItemTxn,
        retried: bool,
        notice: TxnNotice,
    ) -> Result<Option<Effect>, ItemTxnFailure> {
        self.try_start_job(player, txn, retried, notice, |record, done| {
            PersistJob::ItemTxn(ItemTxnJob { record, done })
        })
    }

    /// [`Self::try_start_item_txn`] with the persistence job `job` makes of the record: a payment to a
    /// social service carries that service's change too (`social.rs`, Phase 6 Task 4). `job` is dropped
    /// unmade when nothing is started.
    pub(super) fn try_start_job(
        &mut self,
        player: PlayerId,
        mut txn: ItemTxn,
        retried: bool,
        notice: TxnNotice,
        job: impl FnOnce(
            ro_db::ItemTxnRecord,
            oneshot::Sender<Result<(), ItemTxnFailure>>,
        ) -> PersistJob,
    ) -> Result<Option<Effect>, ItemTxnFailure> {
        let occurred_at = Timestamp::from_millisecond(self.clock.unix_millis())
            .map_err(|_| ItemTxnFailure::Unavailable)?;
        let Some(placed) = self.players.get(player) else {
            return Err(ItemTxnFailure::Stale);
        };
        if placed.player.character != txn.character() {
            tracing::error!(
                character_id = placed.player.character.0,
                txn_character_id = txn.character().0,
                "item transaction planned for another character refused"
            );
            return Err(ItemTxnFailure::Stale);
        }
        if placed.leaving.is_some() {
            return Err(ItemTxnFailure::Unavailable);
        }
        // A Consume's used-up items, read before it is carried out (the Collection Race Plus, K391 (1)).
        let used = self.race_consumed(player, &txn);
        if placed.player.is_detached() {
            let change = self.carry_out_detached(player, txn)?;
            self.race_did_all(player, used);
            return Ok(change);
        }
        let period = self.point_period();
        self.assign_serials(player, &mut txn)?;
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(player) else {
            return Err(ItemTxnFailure::Stale);
        };
        let inventory = &placed.player.inventory;
        if inventory.blocked_by_lock(&txn).is_some() || inventory.check(&txn, items).is_err() {
            return Err(ItemTxnFailure::Stale);
        }
        // One entry per summon skill, judged again against the registrations started this pass.
        if let Some(entry) = txn.animal()
            && crate::animal::skill_of(&self.session.content, entry.item).is_some_and(|skill| {
                crate::animal::skill_taken(
                    &placed.player,
                    &self.session.content,
                    skill,
                    occurred_at.as_second(),
                )
            })
        {
            return Err(ItemTxnFailure::Stale);
        }
        let delta = txn.gold_delta();
        let cap = self.item_deps.gold_carry_cap;
        if delta != 0 && !gold_allows(placed.player.gold, inventory.reserve(), delta, cap) {
            return Err(ItemTxnFailure::Stale);
        }
        let bank_delta = txn.bank_gold_delta();
        if bank_delta != 0 {
            // The bank's balance has no reserve: one change of it waits at a time.
            let waits = placed
                .player
                .pending_txns()
                .iter()
                .any(|pending| pending.txn.bank_gold_delta() != 0);
            if waits || balance_after(placed.player.bank_money, bank_delta, cap).is_none() {
                return Err(ItemTxnFailure::Stale);
            }
        }
        let weight_in = txn.weight_in(inventory, items);
        if weight_in > 0 {
            let limit = TxnLimits::max_weight_of(&placed.player);
            let carried = inventory
                .total_weight(items)
                .map_err(|_| ItemTxnFailure::Stale)?;
            let reserved = inventory.reserve().weight_in;
            let fits = if txn.class() == TxnClass::Exchange {
                carried
                    .checked_add(reserved)
                    .and_then(|held| held.checked_add(weight_in))
                    .is_some_and(|after| after <= limit)
            } else {
                // A Rearrange moves weight between the owner's slots: a split or a merge keeps the
                // carried weight, a move out of a bag adds the moved item's. Only what it adds is judged
                // (Phase 4 closing audit A-6, P9-319): two moves out of bags in one tick pass compute
                // against the same weight, so the second is judged again here beside the first.
                rearranged_weight(inventory, &txn, items).is_some_and(|after| {
                    after <= carried
                        || after
                            .checked_add(reserved)
                            .is_some_and(|after| after <= limit)
                })
            };
            if !fits {
                return Err(ItemTxnFailure::Stale);
            }
        }
        let exchange = txn.class() == TxnClass::Exchange;
        if exchange && self.persist.is_degraded() {
            // Spec 11.4: while the database is unreachable new transactional operations are
            // rejected.
            return Err(ItemTxnFailure::Unavailable);
        }
        let mut record = txn.to_record(inventory, items, Some(cap), occurred_at)?;
        // A price in points (P9-481): only an Exchange takes one, only what the player has, and battle points only
        // inside a month of points.
        let price = point_price(&record);
        if let Some(price) = &price
            && (!exchange || !placed.player.covers_price(price))
        {
            return Err(ItemTxnFailure::Stale);
        }
        if price.is_some_and(|price| price.battle_points > 0) && period.is_none() {
            return Err(ItemTxnFailure::Unavailable);
        }
        // Before a price the stored values are the ones memory checked: the experience (it is taken from the
        // stored number), and the battle points of rewards, whose lines a save marks (Phase 7 Task 7).
        let saves_first = price.is_some_and(|price| {
            price.experience > 0
                || (price.battle_points > 0 && placed.player.rewards.has_battle_points())
        });
        // An awakening writes the experience counter as a number, which holds the experience of rewards
        // given in memory: their lines are settled with it, or a crash before the next save would give them
        // a second time (Phase 7 Task 7).
        let given = placed.player.rewards.experience_rows();
        if record.awake.is_some() && record.reward.is_none() && !given.is_empty() {
            record.reward = Some(Box::new(ro_db::RewardWrite::Settle {
                rows: given.to_vec(),
            }));
        }
        if saves_first || (writes_action_points(&record) && placed.player.owes_action_points()) {
            // Whatever the player owes goes to the stored value first, also without a connection.
            placed.save_due = false;
            let joined_at = placed.conn.as_ref().map(|conn| conn.joined_at);
            let in_game = joined_at.map_or(Duration::ZERO, |at| {
                self.tick_at.saturating_duration_since(at)
            });
            let snapshot = placed.player.snapshot_after(in_game, None);
            // It carries what a save asked for before would.
            placed.save_due = false;
            super::tick::queue_snapshot(&self.persist, placed, snapshot, period);
        } else if exchange {
            // A save asked for before the exchange is written before it (`save_progression`).
            super::tick::queue_due_save(&self.persist, placed, self.tick_at, period);
        }
        let (done, reply) = oneshot::channel();
        let id = txn.id();
        if exchange {
            // Locked before the queue takes it: nothing can fail once it is queued. The slots of
            // the uses it carries are among the locked ones (K173 (1)).
            placed
                .player
                .inventory
                .lock(&txn, weight_in)
                .map_err(|_| ItemTxnFailure::Stale)?;
            let carried = placed.player.consumed_mut().take_touched(&txn.touched());
            record.carried = carried.iter().map(Consumed::record).collect();
            // The price is held now: the battle points leave memory with what was earned since the last write,
            // which travels with them; the experience waits for the commit (P9-481).
            if let Some(mut held) = price {
                if let (true, Some(period)) = (held.battle_points > 0, period) {
                    let paid = ro_db::PointChange {
                        loyalty: held.battle_points.saturating_neg(),
                        ..ro_db::PointChange::default()
                    };
                    held.carried =
                        Some(placed.player.hold_points(id, paid, period, PriceKind::Item));
                }
                let reason = experience_reason(&record);
                placed.player.hold_experience(id, held.experience, reason);
                if let Some(ro_db::RewardWrite::Points { price, .. }) = record.reward.as_deref_mut()
                {
                    *price = held;
                }
            }
            if self.persist.try_enqueue(job(record, done)).is_err() {
                placed.player.inventory.unlock(&txn, weight_in);
                placed.player.consumed_mut().give_back(carried);
                let _ = placed.player.settle_points(id, Settled::NotWritten);
                let _ = placed.player.settle_experience(id, Settled::NotWritten);
                return Err(ItemTxnFailure::Unavailable);
            }
            placed.player.consumed_mut().carry(id, carried);
            placed.txn_replies.push_back(TxnReply { id, done: reply });
            // A deposit writes the duration of its item: a save meanwhile leaves it alone, as beside
            // a repair (after the commit the item is the account's, which no save reaches). So does an
            // upgrade: a save meanwhile must not put the old item's duration on the new item.
            placed.player.hold_durations(id, durations_set_by(&txn));
            tracing::debug!(
                character_id = placed.player.character.0,
                txn = id.0,
                "exchange locked, waiting for its commit"
            );
            placed.player.push_pending(PendingTxn {
                txn,
                weight_in,
                retried,
                notice,
            });
            return Ok(None);
        }
        // Computed before the queue takes it, applied after: nothing can fail once it is queued.
        let outcome = outcome_of(&placed.player, &txn, items)?;
        // K173 (1): the uses kept in memory of the stacks it touches go first.
        let carried = placed.player.consumed_mut().take_touched(&txn.touched());
        record.carried = carried.iter().map(Consumed::record).collect();
        if self.persist.try_enqueue(job(record, done)).is_err() {
            placed.player.consumed_mut().give_back(carried);
            return Err(ItemTxnFailure::Unavailable);
        }
        placed.player.consumed_mut().carry(id, carried);
        placed.txn_replies.push_back(TxnReply { id, done: reply });
        // A save queued before its answer is written after it: the durations it sets are held
        // back until then (final re-review N-2 follow-up).
        placed.player.hold_durations(id, durations_set_by(&txn));
        let effect = outcome.carry_out(&mut placed.player, player);
        self.note_holders(player, &txn);
        self.race_did_all(player, used);
        Ok(Some(effect))
    }

    /// The use of a cast's item kept in memory (K173 (1), [`crate::item::consumed`]): `txn`, a
    /// Consume of item decrements and uses only, is checked like a write-behind change (the player is not
    /// leaving, no slot it names is locked, the items are there) and carried out in memory only,
    /// never queued; its pieces are noted in the player's ledger, which the next item transaction
    /// that touches the stack or the next save writes. The uses of a piece that holds several are left
    /// in its duration, which every save writes ([`crate::player::Player::uses_changed`]); its last use is
    /// noted as its one piece. `Ok(Some)` is the change to announce.
    pub(super) fn try_keep_consume(
        &mut self,
        player: PlayerId,
        txn: &ItemTxn,
    ) -> Result<Option<Effect>, ItemTxnFailure> {
        let used = self.race_consumed(player, txn);
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(player) else {
            return Err(ItemTxnFailure::Stale);
        };
        let character_id = placed.player.character.0;
        let decrements_only = txn.class() == TxnClass::Consume
            && txn.gold_delta() == 0
            && !txn.ops().is_empty()
            && txn
                .ops()
                .iter()
                .all(|op| matches!(op, ItemOp::Decrement { .. } | ItemOp::TakeUses { .. }));
        if placed.player.character != txn.character() || !decrements_only {
            tracing::error!(
                character_id,
                txn_character_id = txn.character().0,
                "a use kept in memory must be the player's own Consume of item decrements: refused"
            );
            return Err(ItemTxnFailure::Stale);
        }
        if placed.leaving.is_some() {
            return Err(ItemTxnFailure::Unavailable);
        }
        let inventory = &placed.player.inventory;
        if inventory.blocked_by_lock(txn).is_some() || inventory.check(txn, items).is_err() {
            return Err(ItemTxnFailure::Stale);
        }
        let outcome = outcome_of(&placed.player, txn, items)?;
        let effect = outcome.carry_out(&mut placed.player, player);
        for op in txn.ops() {
            match *op {
                ItemOp::Decrement { at, serial, by } => {
                    placed.player.consumed_mut().note(serial, at, by);
                }
                // The uses left are a duration, which the saves write; the last use took the piece.
                ItemOp::TakeUses { at, serial, .. }
                    if placed.player.inventory.find_serial(serial).is_none() =>
                {
                    placed.player.consumed_mut().note(serial, at, SINGLE_PIECE);
                }
                _ => {}
            }
        }
        self.note_holders(player, txn);
        self.race_did_all(player, used);
        Ok(Some(effect))
    }

    /// Apply of [`Effect::WearItems`] (K171 (1)): the wear's `SetDurations` is checked like a
    /// write-behind change (locks, the items it names) and carried out in memory only, never
    /// queued; the worn items are noted for the character's saves, which write their durations,
    /// and the change is announced as a carried-out wear (s2c 0x34/0x00, the recalc).
    pub(super) fn wear_items(&mut self, player: PlayerId, txn: &ItemTxn) {
        let items = &self.session.content.items;
        let Some(placed) = self.players.get_mut(player) else {
            return;
        };
        let inventory = &placed.player.inventory;
        if inventory.blocked_by_lock(txn).is_some() || inventory.check(txn, items).is_err() {
            tracing::debug!(
                character_id = placed.player.character.0,
                "wear on a locked or changed slot: nothing worn"
            );
            return;
        }
        let effect = match outcome_of(&placed.player, txn, items) {
            Ok(outcome) => outcome.carry_out(&mut placed.player, player),
            Err(failure) => {
                tracing::debug!(
                    character_id = placed.player.character.0,
                    %failure,
                    "wear not carried out"
                );
                return;
            }
        };
        let changes = changes_of(&effect);
        for change in &changes {
            if let Some(item) = change.item {
                placed.player.duration_changed(item.serial);
            }
        }
        let change = self.apply_change(player, effect);
        self.tell_applied(player, &TxnNotice::Durability, &change, &[]);
    }

    /// The planned repair of what `player` wears; `None` when nothing misses durability, a pending
    /// exchange holds one of the items, or a repair paid with gold waits for its answer on one (memory
    /// holds more than was paid then, and the two repairs could not be told apart).
    pub(super) fn plan_worn_repair(&self, player: PlayerId, percent: i32) -> Option<ItemTxn> {
        let placed = self.players.get(player)?;
        let txn =
            crate::equipment::repair_worn(&placed.player, &self.session.content.items, percent)?;
        let waits = durations_set_by(&txn).any(|s| placed.player.duration_is_held(s));
        (!waits).then_some(txn)
    }

    /// Apply of [`Effect::RepairWorn`] (Phase 4 Task 37): carried out as a wear is, so the s2c 0x34/0x00
    /// per changed slot, the recalc and the save's durations are the same.
    pub(super) fn repair_worn_items(&mut self, player: PlayerId, percent: i32) {
        if let Some(txn) = self.plan_worn_repair(player, percent) {
            let repaired: Vec<_> = durations_set_by(&txn).collect();
            // Before it is carried out: `wear_items` changes nothing when an item is locked, and the plan
            // refused that already.
            if let Some(placed) = self.players.get_mut(player) {
                for serial in repaired {
                    placed.player.repaired_by_use(serial);
                }
            }
            self.wear_items(player, &txn);
        }
    }

    /// Changes the inventory and the balance by the committed exchange `txn` and names the change
    /// to announce.
    fn carry_out(&mut self, player: PlayerId, txn: &ItemTxn) -> Result<Effect, ItemTxnFailure> {
        let content = &self.session.content;
        let placed = self.players.get_mut(player).ok_or(ItemTxnFailure::Stale)?;
        let outcome = outcome_of(&placed.player, txn, &content.items)?;
        let effect = outcome.carry_out(&mut placed.player, player);
        if txn.skill_unlock().is_some() {
            // Phase 5 Task 16: before the notice, which tells the client the list.
            placed.player.refresh_unlocked_skills(content);
        }
        self.note_holders(player, txn);
        Ok(effect)
    }
}
