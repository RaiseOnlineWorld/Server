//! The items of an accept (Phase 5 Task 9b): what a delivery hands over, and what the quest's script gives
//! or takes. Read-only; the instance starts the transaction.
//!
//! **A delivery** (`is_other_npc`, body `QuestAcceptSucces`, `docs/phase-5/re-quests.md` Q2): the bag needs
//! a free slot for every bring task, whether its item is there already or not; then each item the player
//! holds none of is given, in the amount to bring.
//!
//! **Accepting again earns nothing.** An abandon does not take the item back. So an item is given only when
//! the character holds none of it anywhere, and it carries the flag that keeps it from trade, stall, bank
//! and shop (`guessed`, our own rule), an item of a script too.

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_content::{ItemTable, Quest};
use ro_db::{OpenQuestRow, QuestWrite};
use ro_protocol::enums::ItemFlag;
use ro_util::ItemId;

use super::items::{Gift, all_pieces, exchange, holds};
use super::script::QuestAction;
use crate::item::Container;
use crate::item::request::{TxnError, TxnLimits};
use crate::item::txn::{Counterpart, ItemTxn};
use crate::player::Player;

/// The flag of every item an accept gives.
const GIVEN_FLAG: ItemFlag = ItemFlag::ItemFlagNotTrademerchantbank;
/// The official text of a bag without a free slot, its two spaces included.
const BAG_FULL: &str = "Inventory  Full";
/// The official text of too few free slots, before the number needed.
const SLOTS_NEEDED: &str = "Inventory Emty Slot Min ";

/// Why the items of an accept cannot move. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum DeliveryRefusal {
    /// A delivery without the free slots it asks for.
    #[error("{free} free slots, {needed} needed")]
    Slots {
        /// The free slots.
        free: usize,
        /// One for each bring task.
        needed: usize,
    },
    /// The script takes an item the player has too few of.
    #[error("too few pieces of item {}", .0.0)]
    Missing(ItemId),
    /// The planner refused it.
    #[error(transparent)]
    Item(#[from] TxnError),
}

impl DeliveryRefusal {
    /// The text of `InventoryFullError` for a delivery without room; `None` for any other refusal.
    pub fn slots_text(&self) -> Option<String> {
        match self {
            Self::Slots { free: 0, .. } => Some(BAG_FULL.to_owned()),
            Self::Slots { needed, .. } => Some(format!("{SLOTS_NEEDED}{needed}")),
            Self::Missing(_) | Self::Item(_) => None,
        }
    }
}

/// What the items of an accept are planned against.
#[derive(Debug, Clone, Copy)]
pub struct AcceptTerms<'a> {
    /// The NPC.
    pub counterpart: Counterpart,
    /// The limits the instance applies a transaction against.
    pub limits: &'a TxnLimits,
    /// The time of the accept.
    pub now: Timestamp,
}

/// The transaction that accepts `quest` as `row` with the items it and its script's `actions` move; `None`
/// when no item moves, and the accept needs no transaction.
///
/// # Errors
/// [`DeliveryRefusal`]: the quest is not accepted.
pub fn plan_accept(
    player: &Player,
    quest: &Quest,
    actions: &[QuestAction],
    row: OpenQuestRow,
    items: &ItemTable,
    terms: &AcceptTerms<'_>,
) -> Result<Option<ItemTxn>, DeliveryRefusal> {
    let now = terms.now;
    // By item, so that two gifts of one item are one: the second would find none held as well.
    let mut given: BTreeMap<ItemId, u32> = BTreeMap::new();
    if quest.ends_at_other_npc {
        let needed = quest.tasks.bring_tasks().len();
        let free = player.inventory.free_slots(Container::Inventory);
        if free < needed {
            return Err(DeliveryRefusal::Slots { free, needed });
        }
        for task in quest.tasks.bring_tasks() {
            given.insert(task.item, task.amount);
        }
    }
    let mut taken: BTreeMap<ItemId, u32> = BTreeMap::new();
    for action in actions {
        match action {
            QuestAction::GiveItem { item, count } => {
                given.entry(*item).or_insert(*count);
            }
            QuestAction::TakeItem { item, count } => {
                let sum = taken.entry(*item).or_default();
                *sum = sum.saturating_add(*count);
            }
            QuestAction::WaiveTask { .. }
            | QuestAction::AddProgress { .. }
            | QuestAction::Say(_) => {}
        }
    }
    let give = all_pieces(player, &taken, now).map_err(DeliveryRefusal::Missing)?;
    let mut receive = Vec::new();
    for (item, amount) in given {
        if !holds(player, item) {
            receive.extend(Gift::plain(item, amount, GIVEN_FLAG).lots(items, now)?);
        }
    }
    let txn = exchange(
        player,
        give,
        receive,
        0,
        terms.counterpart,
        items,
        terms.limits,
    )?;
    Ok(txn.map(|txn| txn.with_quest(QuestWrite::Accept(row))))
}
