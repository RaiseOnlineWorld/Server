//! What the item repository writes for a transaction (`ro_db::ItemTxnRecord`): the conditional
//! changes, the gold change and the economy log rows (`docs/data/tables/economy_log.md`, D-8).
//!
//! The record is read against the inventory before the transaction: a swap names the serials it
//! expects in its two slots, and a log row needs the item id and the pieces a removal takes. The
//! log rows are typed (`ro_db::EconomyLogEntry`), so a row can only be an item row or a gold row,
//! never a mix (Task 9 review M9).

use std::num::{NonZeroI32, NonZeroI64};

use jiff::Timestamp;
use ro_content::ItemTable;
use ro_db::{EconomyLogEntry, GoldChange, ItemOpRecord, ItemTxnRecord, Place, ReasonCode};
use ro_util::{Gold, ItemId, ItemSerial};

use super::request::ItemTxnFailure;
use super::txn::{EconomyReason, ItemOp, ItemTxn, TxnClass};
use super::{Inventory, ItemError, SlotRef};

impl ItemTxn {
    /// What the item repository writes for the transaction, read against the inventory `before`
    /// it: the conditional changes, the gold change inside 0 ..= `cap`, and the economy log rows
    /// (module documentation).
    ///
    /// # Errors
    /// [`ItemTxnFailure::Stale`] when the transaction does not fit `before`,
    /// [`ItemTxnFailure::Unavailable`] when it moves gold and no carry cap is known.
    pub fn to_record(
        &self,
        before: &Inventory,
        items: &ItemTable,
        cap: Option<Gold>,
        occurred_at: Timestamp,
    ) -> Result<ItemTxnRecord, ItemTxnFailure> {
        let stale = |_: ItemError| ItemTxnFailure::Stale;
        let logged = self.class() == TxnClass::Exchange;
        let transfer = self.reason().is_some_and(EconomyReason::is_bank_transfer);
        let mut work = before.clone();
        let mut ops = Vec::with_capacity(self.ops().len());
        let mut log = Vec::new();
        for op in self.ops() {
            let (record, change) = record_of(op, &work)?;
            let change = if transfer {
                crossed(op, &work, change)?
            } else {
                change
            };
            for (serial, item, amount) in change.into_iter().chain(received_by(op)?) {
                if !logged {
                    break;
                }
                log.push(EconomyLogEntry::Item {
                    serial: serial.0,
                    item_id: item.0,
                    amount,
                    reason: self
                        .reason()
                        .and_then(|r| r.item_code(amount.get()))
                        .and_then(ReasonCode::new)
                        .ok_or(ItemTxnFailure::Stale)?,
                });
            }
            ops.push(record);
            work.step(op, items).map_err(stale)?;
        }
        let gold = match NonZeroI64::new(self.gold_delta()) {
            None => None,
            Some(delta) => {
                let reason = self
                    .reason()
                    .and_then(EconomyReason::gold_code)
                    .and_then(ReasonCode::new)
                    .ok_or(ItemTxnFailure::Stale)?;
                let withheld = self.reason().and_then(EconomyReason::withheld);
                // A gain that lost its tax: the row names the whole price.
                let before_tax = match withheld {
                    Some((tax, _)) => delta.get().checked_add(tax.get()).and_then(NonZeroI64::new),
                    None => Some(delta),
                };
                log.push(EconomyLogEntry::Gold {
                    delta: before_tax.ok_or(ItemTxnFailure::Stale)?,
                    reason,
                });
                if let Some((tax, code)) = withheld {
                    log.push(EconomyLogEntry::Gold {
                        delta: tax.checked_neg().ok_or(ItemTxnFailure::Stale)?,
                        reason: ReasonCode::new(code).ok_or(ItemTxnFailure::Stale)?,
                    });
                }
                Some(GoldChange {
                    delta,
                    cap: cap.ok_or(ItemTxnFailure::Unavailable)?.0,
                })
            }
        };
        // The Action Points a web shop purchase pays (economy_log kind 4, Phase 4 Task 28).
        if let Some(crate::cash_shop::ShopWrite::Purchase(purchase)) = self.shop_order()
            && let Some(delta) = purchase.action_point_delta().and_then(NonZeroI64::new)
        {
            let reason = self
                .reason()
                .and_then(EconomyReason::gold_code)
                .and_then(ReasonCode::new)
                .ok_or(ItemTxnFailure::Stale)?;
            log.push(EconomyLogEntry::Currency {
                currency: ro_db::LoggedCurrency::ActionPoints,
                delta,
                reason,
            });
        }
        // The Action Points of delivered rewards (Phase 7 Task 7).
        if let Some(ro_db::RewardWrite::Deliver { action_points, .. }) = self.reward()
            && let Some(delta) = NonZeroI64::new(i64::from(*action_points))
        {
            let reason = self
                .reason()
                .and_then(EconomyReason::gold_code)
                .and_then(ReasonCode::new)
                .ok_or(ItemTxnFailure::Stale)?;
            log.push(EconomyLogEntry::Currency {
                currency: ro_db::LoggedCurrency::ActionPoints,
                delta,
                reason,
            });
        }
        // The Action Points an awakening takes (economy_log kind 4 with the fee's reason,
        // `EGoldLossType::AwakeningLevelChange`; Phase 6 Task 18, audit A-1).
        if let Some(awakening) = self.awake()
            && let Some(delta) = i64::from(awakening.change.action_points)
                .checked_neg()
                .and_then(NonZeroI64::new)
        {
            let reason = self
                .reason()
                .and_then(EconomyReason::gold_code)
                .and_then(ReasonCode::new)
                .ok_or(ItemTxnFailure::Stale)?;
            log.push(EconomyLogEntry::Currency {
                currency: ro_db::LoggedCurrency::ActionPoints,
                delta,
                reason,
            });
        }
        let bank_gold = match NonZeroI64::new(self.bank_gold_delta()) {
            None => None,
            Some(delta) => Some(GoldChange {
                delta,
                cap: cap.ok_or(ItemTxnFailure::Unavailable)?.0,
            }),
        };
        Ok(ItemTxnRecord {
            bank_gold,
            seal_password: self.seal_password().cloned(),
            awake: self.awake().map(|awakening| awakening.change),
            service: self.service().cloned().map(Box::new),
            animal: self.animal().map(|entry| ro_db::CharacterAnimal {
                serial: entry.serial.0,
                item_id: entry.item.0,
                expires_at: entry.expires_at,
                item_flag: i16::from(u8::from(entry.flag)),
            }),
            helper: self.helper(),
            skill_unlock: self.skill_unlock().cloned(),
            quest: self.quest().cloned(),
            carried: Vec::new(),
            character: self.character(),
            ops,
            gold,
            log,
            counterpart: self.counterpart().log(),
            occurred_at,
            shop_order: self.shop_order().map(|write| Box::new(shop_record(write))),
            recovery: self.recovery().cloned(),
            broken_pool: self.broken_pool(),
            sign_in: self.sign_in().map(|gift| gift.claim),
            bingo: self.bingo().cloned(),
            reward: self.reward().cloned().map(Box::new),
        })
    }
}

/// The database form of a web shop write (Phase 4 Task 28).
fn shop_record(write: &crate::cash_shop::ShopWrite) -> ro_db::ShopOrderWrite {
    match write {
        crate::cash_shop::ShopWrite::Deliver(delivery) => {
            ro_db::ShopOrderWrite::Deliver(ro_db::ShopOrderDelivery {
                order: delivery.order,
                account: delivery.account.0,
                product: delivery.product.0,
                reward: delivery.reward.map(|item| item.0),
                premiums: delivery.premiums.clone(),
            })
        }
        crate::cash_shop::ShopWrite::Purchase(purchase) => {
            ro_db::ShopOrderWrite::Purchase(ro_db::ShopOrderPurchase {
                account: purchase.account.0,
                product: purchase.product.0,
                price: purchase.price,
                currency: i16::from(u8::from(purchase.currency)),
                limited_stock: purchase.limited_stock,
                rewards: purchase.rewards.iter().map(|item| item.0).collect(),
                action_points: purchase.action_point_delta().and_then(NonZeroI64::new),
            })
        }
    }
}

/// The database place of a slot.
pub(super) fn place(at: SlotRef) -> Place {
    Place {
        container: i16::from(u8::from(at.container().source_type())),
        slot_number: i32::from(at.index()),
    }
}

/// The signed piece count of an item change, never 0.
fn signed(amount: i64) -> Result<NonZeroI32, ItemTxnFailure> {
    i32::try_from(amount)
        .ok()
        .and_then(NonZeroI32::new)
        .ok_or(ItemTxnFailure::Stale)
}

/// The item change an op makes when it changes a count: serial, item and signed pieces.
type Change = Option<(ItemSerial, ItemId, NonZeroI32)>;

/// The second change of an op that replaces an item (an upgrade): the new item, received. Its first
/// change is the old item, removed ([`record_of`]).
fn received_by(op: &ItemOp) -> Result<Change, ItemTxnFailure> {
    Ok(match *op {
        ItemOp::Become {
            serial, from, to, ..
        } if from != to => Some((serial, to, signed(1)?)),
        _ => None,
    })
}

/// The pieces `op` of a bank transfer takes from the character or gives to it: its log row. A move
/// between the bank and the character counts the whole item; a change of a bank slot is the other
/// side of the same pieces and gets no row, so a transfer writes each piece once
/// (`economy_log.md` section 2).
fn crossed(op: &ItemOp, work: &Inventory, change: Change) -> Result<Change, ItemTxnFailure> {
    let in_bank = |at: SlotRef| at.container().is_account();
    Ok(match *op {
        ItemOp::Move { serial, from, to } if in_bank(from) != in_bank(to) => {
            let item = work.get(from).ok_or(ItemTxnFailure::Stale)?;
            let amount = i64::from(item.amount);
            Some((
                serial,
                item.item,
                signed(if in_bank(to) { -amount } else { amount })?,
            ))
        }
        ItemOp::Create { at, .. } | ItemOp::SetAmount { at, .. } | ItemOp::Delete { at, .. }
            if in_bank(at) =>
        {
            None
        }
        _ => change,
    })
}

/// The repository form of `op` against the inventory `work` it applies to, and the change it makes.
fn record_of(op: &ItemOp, work: &Inventory) -> Result<(ItemOpRecord, Change), ItemTxnFailure> {
    let stale = ItemTxnFailure::Stale;
    let count = |n: u32| i32::try_from(n).map_err(|_| ItemTxnFailure::Stale);
    let held = |at: SlotRef| work.get(at).copied().ok_or(ItemTxnFailure::Stale);
    Ok(match *op {
        ItemOp::Create { at, instance } | ItemOp::Reinsert { at, instance } => (
            ItemOpRecord::Create {
                at: place(at),
                item: instance.to_row().map_err(|_| stale)?,
            },
            Some((
                instance.serial,
                instance.item,
                signed(i64::from(instance.amount))?,
            )),
        ),
        ItemOp::Delete { at, serial, amount } => (
            ItemOpRecord::Delete {
                at: place(at),
                serial: serial.0,
                amount: count(amount)?,
            },
            Some((serial, held(at)?.item, signed(-i64::from(amount))?)),
        ),
        ItemOp::Move { serial, from, to } => (
            ItemOpRecord::Move {
                serial: serial.0,
                from: place(from),
                to: place(to),
            },
            None,
        ),
        ItemOp::Swap { a, b } => (
            ItemOpRecord::Swap {
                a: (place(a), held(a)?.serial.0),
                b: (place(b), held(b)?.serial.0),
            },
            None,
        ),
        ItemOp::SetAmount {
            at,
            serial,
            from,
            to,
        } => (
            ItemOpRecord::SetAmount {
                at: place(at),
                serial: serial.0,
                from: count(from)?,
                to: count(to)?,
            },
            Some((
                serial,
                held(at)?.item,
                signed(i64::from(to) - i64::from(from))?,
            )),
        ),
        ItemOp::Decrement { at, serial, by } => (
            ItemOpRecord::Decrement {
                at: place(at),
                serial: serial.0,
                by: count(by)?,
            },
            Some((serial, held(at)?.item, signed(-i64::from(by))?)),
        ),
        // The uses left are written as the duration, relative to memory's: a save may not have written it
        // yet. The last use deletes the piece.
        ItemOp::TakeUses { at, serial, by } => {
            let item = held(at)?;
            let uses = u32::try_from(item.duration).map_err(|_| stale)?;
            match super::stack::take(uses, by).ok_or(stale)? {
                0 => (
                    ItemOpRecord::Delete {
                        at: place(at),
                        serial: serial.0,
                        amount: count(item.amount)?,
                    },
                    Some((serial, item.item, signed(-i64::from(item.amount))?)),
                ),
                left => (
                    ItemOpRecord::SetDuration {
                        at: place(at),
                        serial: serial.0,
                        to: count(left)?,
                    },
                    None,
                ),
            }
        }
        ItemOp::SetDuration { at, serial, to } => (
            ItemOpRecord::SetDuration {
                at: place(at),
                serial: serial.0,
                to,
            },
            None,
        ),
        ItemOp::SetExpiry { at, serial, to } => (
            ItemOpRecord::SetExpiry {
                at: place(at),
                serial: serial.0,
                to,
            },
            None,
        ),
        ItemOp::SetFlag {
            at,
            serial,
            from,
            to,
        } => (
            ItemOpRecord::SetFlag {
                at: place(at),
                serial: serial.0,
                from: i16::from(u8::from(from)),
                to: i16::from(u8::from(to)),
            },
            None,
        ),
        ItemOp::Become {
            at,
            serial,
            from,
            to,
            duration,
            flag,
        } => (
            ItemOpRecord::Become {
                at: place(at),
                serial: serial.0,
                from: from.0,
                to: to.0,
                duration,
                flag: i16::from(u8::from(flag)),
            },
            if from == to {
                None
            } else {
                Some((serial, from, signed(-1)?))
            },
        ),
    })
}
