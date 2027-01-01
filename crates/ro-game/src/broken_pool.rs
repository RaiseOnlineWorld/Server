//! The New Year pool of broken items (K411 (23), K412 (3); `docs/data/new-year-event.md` section 3,
//! `docs/data/tables/event_broken_item.md`).
//!
//! **Official** (patch 17.0.0, 17 December 2026; F 31188, the 2027 text): during the New Year event a Common, Rare,
//! Epic or Unique item that breaks in an upgrade attempt to +7 or higher goes into a server-wide pool as its +1 form;
//! the Christmas present box gives one of the pool's items with 10 %, else a Christmas stocking.
//!
//! **Into the pool** ([`pooled`]): the anvil's Exchange that destroys the item ([`crate::upgrade::Attempt`]) carries
//! [`ro_db::BrokenPoolWrite::Pool`] when the New Year event runs on the server ([`running_new_year`]: the status
//! line of the event [`NEW_YEAR_EVENT`] that reaches every instance), the attempt's result is +7 or higher
//! ([`POOL_FROM_GRADE`]), the item is of one of [`POOLED_QUALITIES`] and its owner could trade it: not from the
//! test shop (K59), not time-limited and not bound (K424 (4)); a pooled item comes out of a box as a fresh,
//! tradeable one. The row is written in the database transaction of the
//! failure (K171), beside the Gift of Reclamation's kept item.
//!
//! **Out of the pool** ([`roll`], [`draws_the_pool`], [`present_opening`]): opening a [`PRESENT_BOX`] rolls once; on
//! the 10 % the instance asks the [`desk`] for the oldest undrawn item of the running occurrence's pool off the tick
//! and gives it, marked drawn in the box's own database transaction ([`ro_db::BrokenPoolWrite::Draw`], refused
//! whole when another box drew it: `ro_db::POOL_ITEM_TAKEN`). Else, and when the pool is empty or no New Year event
//! runs, the box gives one [`STOCKING`].
//!
//! **Guessed** (not published; registered in `docs/phase-8/guessed-values.md`, section "The New Year pool of broken
//! items"): a drawn item leaves the pool; it is a fresh item (one piece, no runes, its own duration, no flag); the
//! oldest item is drawn first; an empty pool and a box opened outside the event give the Stocking; the refined Epic
//! and Unique classes are pooled as their plain +1; the pool belongs to one occurrence of the event.

pub mod desk;

use ro_content::{ChestLot, Content, DropReward, Nation, UpgradeTable};
use ro_db::{BrokenItem, BrokenPoolWrite, EventRunId, PooledItem};
use ro_protocol::enums::{EGiveItemType, EItemClassQuality, EItemDeleteOperationType, ItemFlag};
use ro_util::ItemId;

use crate::event::message::StatusLine;
use crate::item::protection::is_protected;
use crate::item::{
    Counterpart, EconomyReason, Exchange, Give, ItemInstance, NewItem, Receive, SlotRef, TxnAction,
    TxnError, TxnId, TxnLimits, TxnRequest, plan,
};
use crate::loot::chest::{ChestOpening, WonLot};
use crate::player::Player;
use crate::random_stream::FRandomStream;
use crate::trade::offer::may_not_be_traded;

/// The code of the New Year event (`content.event_definition.code`, content 0542: `event_start christmas`).
pub const NEW_YEAR_EVENT: &str = "christmas";

/// The lowest grade of an attempt whose failure pools the item (official: "+7 or higher", patch 17.0.0).
pub const POOL_FROM_GRADE: i32 = 7;

/// The qualities whose broken items are pooled: Common, Rare, Epic and Unique armour and weapons (official, F 31188
/// adds Common, K411 (23)) and the refined Epic and Unique ones (`EpicRegeneratedArmorWeapon`,
/// `UniqueRegeneratedArmorWeapon`: guessed, a refined Epic is still Epic). Jewellery never reaches +7.
pub const POOLED_QUALITIES: [EItemClassQuality; 6] = [
    EItemClassQuality::CommonArmorWeapon,
    EItemClassQuality::RareArmorWeapon,
    EItemClassQuality::EpicArmorWeapon,
    EItemClassQuality::EpicRegeneratedArmorWeapon,
    EItemClassQuality::UniqueArmorWeapon,
    EItemClassQuality::UniqueRegeneratedArmorWeapon,
];

/// The Christmas present box (client build 2026-12-23: "Christmas present box", kind 95; crafted from Baubles,
/// Snowflakes and Mistletoe or from 100 Christmas stockings; no `RATE_INFO_EXCHANGE` row, its content is the
/// server's).
pub const PRESENT_BOX: ItemId = ItemId(385_163_000);

/// The Christmas stocking a box gives when it gives no pooled item (official: 90 %, patch 17.0.0).
pub const STOCKING: ItemId = ItemId(650_005_260);

/// The chance of a box to give a pooled item, in percent (official: 10 %, patch 17.0.0).
pub const POOL_CHANCE_PERCENT: i32 = 10;

/// The percent scale of [`roll`].
const PERCENT: i32 = 100;
/// `EXCHANGE_ITEM_GROUP.Droprate` counts ten-thousandths (guessed scale, `loot::chest`): so many per percent.
const DROPRATE_PER_PERCENT: i32 = 100;
/// The pieces of a box an opening takes, and of the item it gives.
const ONE_PIECE: u32 = 1;
/// The lot numbers the wheel's answer names: the Stocking first, the pooled item second (our own numbering).
const STOCKING_LOT: u16 = 1;
const POOL_LOT: u16 = 2;

/// The occurrence of the New Year event that runs on the server now, from the status lines that reach the instance
/// (`zone.event_status`); `None` when it does not run.
pub fn running_new_year(lines: &[StatusLine], content: &Content) -> Option<EventRunId> {
    lines.iter().find_map(|line| {
        let definition = content.events.definition(line.event)?;
        (definition.code == NEW_YEAR_EVENT).then_some(line.run)
    })
}

/// What a failed attempt of the item `held` towards `target` writes into the pool of `run` (module
/// documentation): `None` when the attempt was below +7, the item is of another quality, its ladder reaches no plain
/// +1, or its owner could not trade it: the test shop gave it (K59), it is time-limited or bound (K424 (4)). A pooled
/// item comes out of a box as a fresh, tradeable one for any player, so the trade's own rule decides
/// ([`may_not_be_traded`]; that every flag the trade refuses counts as bound is `guessed`).
pub fn pooled(
    content: &Content,
    held: &ItemInstance,
    target: ItemId,
    run: EventRunId,
) -> Option<BrokenItem> {
    if may_not_be_traded(held).is_some() {
        return None;
    }
    let broken = held.item;
    let def = content.items.get(broken)?;
    let quality = def.gear.quality;
    if !POOLED_QUALITIES
        .iter()
        .any(|pooled| i32::from(u8::from(*pooled)) == quality)
    {
        return None;
    }
    if UpgradeTable::grade(content.items.get(target)?) < POOL_FROM_GRADE {
        return None;
    }
    let first = content.upgrades.first_grade(broken)?;
    (first != broken).then_some(BrokenItem {
        run,
        broken_item_id: broken.0,
        pool_item_id: first.0,
    })
}

/// The roll of one box: 1 to 100 from the instance's stream.
pub fn roll(stream: &mut FRandomStream) -> i32 {
    stream.rand_range(1, PERCENT)
}

/// Whether the roll `roll` of [`roll`] gives a pooled item: the lowest [`POOL_CHANCE_PERCENT`] of the hundred.
pub fn draws_the_pool(roll: i32) -> bool {
    (1..=POOL_CHANCE_PERCENT).contains(&roll)
}

/// What a box gives.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Gift {
    /// One Christmas stocking.
    Stocking,
    /// The pooled item the desk read, marked drawn with the opening.
    Pooled(PooledItem),
}

/// The lot the wheel's answer names for `gift` (our own: the box has no client row).
fn lot_of(item: ItemId, slot_number: u16) -> ChestLot {
    ChestLot {
        slot_number,
        reward: DropReward::Item(item),
        count: Some(ONE_PIECE),
        duration: None,
        expiration: None,
        item_flag: ItemFlag::ItemFlagNone,
        nation: Nation::All,
        level_minimum: 0,
        level_maximum: 0,
        chance: None,
        is_active: true,
    }
}

/// The Exchange of opening the box in `slot` with `gift`: one box taken, one item received (a fresh item: one piece,
/// its own duration, no runes, no flag), logged as an exchange (`EGiveItemType::ExchangeSystem`,
/// `DeleteOperationItemExchange`), and for a pooled item the mark of its row in the same database transaction.
///
/// # Errors
/// [`TxnError`]: the slot does not hold a box ([`TxnError::UnknownItem`]), it is protected, or the planner refused
/// (no room, the weight).
pub fn present_opening(
    player: &Player,
    slot: SlotRef,
    content: &Content,
    gift: Gift,
) -> Result<ChestOpening, TxnError> {
    let held = player
        .inventory
        .get(slot)
        .ok_or(TxnError::EmptySlot(slot))?;
    if held.item != PRESENT_BOX {
        return Err(TxnError::UnknownItem(PRESENT_BOX));
    }
    if is_protected(held.flag) {
        return Err(TxnError::Protected);
    }
    let (item, lot, percent) = match gift {
        Gift::Stocking => (
            STOCKING,
            STOCKING_LOT,
            PERCENT.saturating_sub(POOL_CHANCE_PERCENT),
        ),
        Gift::Pooled(pooled) => (ItemId(pooled.pool_item_id), POOL_LOT, POOL_CHANCE_PERCENT),
    };
    let duration = crate::loot::pickup::received_duration(content, item, 0);
    let txn = plan(
        &player.inventory,
        player.gold,
        &content.items,
        &TxnLimits::for_player(player, content.mechanics.gold_carry_cap()),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: vec![Receive::New(NewItem::plain(item, ONE_PIECE, duration))],
                give: vec![Give {
                    at: slot,
                    count: ONE_PIECE,
                }],
                gold_delta: 0,
                reason: EconomyReason::ItemExchange {
                    gain: EGiveItemType::ExchangeSystem,
                    removal: EItemDeleteOperationType::DeleteOperationItemExchange,
                },
                counterpart: Counterpart::None,
            }),
        },
    )?;
    let txn = match gift {
        Gift::Pooled(pooled) => txn.with_broken_pool(BrokenPoolWrite::Draw { id: pooled.id }),
        Gift::Stocking => txn,
    };
    Ok(ChestOpening {
        txn,
        won: Some(WonLot {
            lot: lot_of(item, lot),
            droprate: percent.saturating_mul(DROPRATE_PER_PERCENT),
        }),
    })
}

#[cfg(test)]
mod tests;
