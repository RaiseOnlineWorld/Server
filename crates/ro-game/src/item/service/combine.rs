//! `ServerChangeItem_v2(ItemSlotList, ChangerIndex, BonusItemSlot, isBonus)`, the Item Combine window: the
//! items of a recipe (`content.item_change`) are used up and become another item, by chance. It costs no
//! gold. No record answers it: the player sees the inventory and a chat line.
//!
//! **What the client checks, the server checks again** (`ChangeItemFinder`, `ChangeItemSuccess`,
//! `isInventoryChangeItem`): the laid items are exactly the recipe's, piece for piece. A slot may be named
//! several times when its stack holds the pieces. `BonusItemSlot` is not read: it is the place of a Lucky
//! Charm, which no recipe takes, so a request that says it has one (`isBonus`) fits none.
//!
//! **What is ours** (`guessed`, rows "P4 T11c"): the chance is `rate` in ten-thousandths; a failure uses up
//! everything but the item the recipe names to be kept, which is never touched; the new item has the full
//! duration of its kind and the runes of the recipe's first item, the one that is changed. Nothing is
//! laundered: a protected, sealed, locked, timed, rented or test-shop item is refused, and the strictest
//! binding of everything that is used up passes to the new one, stacks included
//! ([`crate::item::binding`], K197 (2)).
//!
//! **The roll** is the instance's, after both outcomes were planned: a refusal never tells how it fell. Nor
//! do the locks of the exchange that waits: a failure holds the slots and the weight of a success
//! ([`ItemTxn::holding`]).

use std::collections::BTreeMap;
use std::time::Instant;

use ro_content::{Content, ITEM_CHANGE_RATE_SCALE, ItemChange};
use ro_protocol::enums::{EGiveItemType, EItemDeleteOperationType, ItemFlag};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use super::{admitted, inventory_slot, planned};
use crate::instance::InstancePlayer;
use crate::item::binding::{may_be_used_up, strictest};
use crate::item::protection::is_protected;
use crate::item::request::{Exchange, Give, Receive, TxnAction, TxnError};
use crate::item::txn::{Counterpart, EconomyReason, ItemTxn};
use crate::item::{ItemInstance, NewItem, SlotRef};
use crate::player::Player;
use crate::random_stream::FRandomStream;

/// Why the items change (`EGiveItemType::ChangeItemModule`; no deletion kind names the window).
pub const REASON: EconomyReason = EconomyReason::ItemService {
    gain: EGiveItemType::ChangeItemModule,
    removal: EItemDeleteOperationType::DeleteOperationItemExchange,
    fee: None,
};

/// A combination with both its outcomes planned.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Combination {
    /// The recipe.
    pub recipe: i32,
    /// The chance of success in ten-thousandths.
    pub rate: u32,
    /// The items become the new one.
    pub success: ItemTxn,
    /// The items are used up.
    pub failure: ItemTxn,
}

impl Combination {
    /// Whether the combination succeeds on the next draw of `stream`: 1 ..= 10,000 up to the chance.
    pub fn succeeds(&self, stream: &mut FRandomStream) -> bool {
        let scale = i32::try_from(ITEM_CHANGE_RATE_SCALE).unwrap_or(i32::MAX);
        let drawn = stream.rand_range(1, scale);
        u32::try_from(drawn).is_ok_and(|drawn| drawn <= self.rate)
    }
}

/// Why items are not combined. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombineRefusal {
    /// The player may not act now, asks too soon, or an exchange holds a slot.
    NotNow,
    /// The named items are not the recipe's.
    WrongItems,
    /// One of the items is protected.
    Protected,
    /// One of the items is timed, rented, sealed, locked or from the test shop.
    NotCombinable,
    /// No free slot, or the new item is too heavy.
    NoRoom,
    /// The planner refused it.
    Failed,
}

/// The chat line of a refusal (our own text, `guessed`, as [`outcome_text`]; the second one is the
/// window's).
pub fn refusal_text(refusal: CombineRefusal) -> &'static str {
    match refusal {
        CombineRefusal::NotNow => "You are busy right now!",
        CombineRefusal::WrongItems => "You put a mismatched item.",
        CombineRefusal::Protected => "A protected item cannot be combined.",
        CombineRefusal::NotCombinable => "One of the items cannot be combined.",
        CombineRefusal::NoRoom => "You have no room for the new item.",
        CombineRefusal::Failed => "The items could not be combined.",
    }
}

/// The chat line of a carried-out combination.
pub fn outcome_text(succeeded: bool) -> &'static str {
    if succeeded {
        "The items were combined."
    } else {
        "The combination failed."
    }
}

/// The items laid into the window: what each slot holds and how many pieces of it are used, by the
/// order of the request.
struct Laid {
    slots: Vec<(SlotRef, ItemInstance)>,
    pieces: BTreeMap<SlotRef, u32>,
}

/// The laid items of `list`, when they are exactly those of `recipe`.
fn laid(player: &Player, list: &[i32], recipe: &ItemChange) -> Option<Laid> {
    if list.len() != recipe.required.len() {
        return None;
    }
    let mut slots = Vec::with_capacity(list.len());
    let mut pieces: BTreeMap<SlotRef, u32> = BTreeMap::new();
    for index in list {
        let at = inventory_slot(*index)?;
        let item = *player.inventory.get(at)?;
        let used = pieces.entry(at).or_default();
        *used = used.checked_add(1).filter(|used| *used <= item.amount)?;
        slots.push((at, item));
    }
    let mut found: Vec<ItemId> = slots.iter().map(|(_, item)| item.item).collect();
    let mut asked = recipe.required.clone();
    found.sort_unstable();
    asked.sort_unstable();
    (found == asked).then_some(Laid { slots, pieces })
}

impl Laid {
    /// The first laid piece of `item`.
    fn of(&self, item: ItemId) -> Option<&(SlotRef, ItemInstance)> {
        self.slots.iter().find(|(_, held)| held.item == item)
    }

    /// The pieces given, without one of `kept`.
    fn give(&self, kept: Option<SlotRef>) -> Vec<Give> {
        self.pieces
            .iter()
            .map(|(at, count)| Give {
                at: *at,
                count: count.saturating_sub(u32::from(kept == Some(*at))),
            })
            .filter(|give| give.count > 0)
            .collect()
    }
}

/// The combination `params` ask for (read-only; module documentation).
///
/// # Errors
/// [`CombineRefusal`], the first check that fails.
pub fn plan(
    who: &InstancePlayer,
    params: &pawn::ServerChangeItemV2Params,
    content: &Content,
    now: Instant,
) -> Result<Combination, CombineRefusal> {
    admitted(who, now).map_err(|_| CombineRefusal::NotNow)?;
    let player = &who.player;
    let recipe = content
        .item_services
        .change(params.changer_index.unwrap_or(0))
        .filter(|_| !params.is_bonus)
        .ok_or(CombineRefusal::WrongItems)?;
    let list = params.item_slot_list.as_deref().unwrap_or_default();
    let laid = laid(player, list, recipe).ok_or(CombineRefusal::WrongItems)?;
    let items = || laid.slots.iter().map(|(_, item)| item);
    if items().any(|item| is_protected(item.flag)) {
        return Err(CombineRefusal::Protected);
    }
    if items().any(|item| {
        item.is_test_shop_item
            || item.expires_at.is_some()
            || item.remaining_rental_time > 0
            || item.flag == ItemFlag::ItemFlagRented
            || !may_be_used_up(item.flag)
    }) {
        return Err(CombineRefusal::NotCombinable);
    }
    let given = content
        .items
        .get(recipe.given)
        .ok_or(CombineRefusal::Failed)?;
    let in_order = || recipe.required.iter().filter_map(|item| laid.of(*item));
    let changed = in_order().next().ok_or(CombineRefusal::WrongItems)?.1;
    let new = NewItem {
        flag: strictest(items().map(|held| held.flag)),
        runes: changed.runes,
        ..NewItem::plain(recipe.given, 1, given.item.duration)
    };
    let kept = recipe
        .kept_on_failure
        .and_then(|item| laid.of(item))
        .map(|(at, _)| *at);
    let exchange = |receive, give| {
        let exchange = Exchange {
            receive,
            give,
            gold_delta: 0,
            reason: REASON,
            counterpart: Counterpart::None,
        };
        planned(player, content, TxnAction::Exchange(exchange)).map_err(|error| match error {
            TxnError::SlotLocked(_) => CombineRefusal::NotNow,
            TxnError::NoRoom | TxnError::Overweight => CombineRefusal::NoRoom,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "item combine refused by the item core"
                );
                CombineRefusal::Failed
            }
        })
    };
    let success = exchange(vec![Receive::New(new)], laid.give(None))?;
    let failure = exchange(Vec::new(), laid.give(kept))?.holding(
        success.touched(),
        success.weight_in(&player.inventory, &content.items),
    );
    Ok(Combination {
        recipe: recipe.id,
        rate: recipe.rate,
        success,
        failure,
    })
}
