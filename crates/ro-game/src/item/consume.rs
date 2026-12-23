//! Consumables (plan Phase 3 Task 19): an item use (a potion, a scroll) and ammunition. Both are
//! Consume transactions (spec 11.4, D-1), no economy row. Taken as a cast's item (the landing's
//! apply), they are kept in memory and queue no write of their own (K173 (1),
//! [`super::consumed`]); planned on the item core's seam (a revive stone, a reset item), they are
//! applied at once and written behind.
//!
//! **What an item use is.** A magic names the item it uses up (`content.magic.required_item`,
//! `MAGIC.UseItem`, verified: the client looks for it with count >= 1); a potion is the magic of
//! its item (official session 2026-12-12: `Great health potion` 30019902 uses item 889014000). The
//! use casts the magic ([`Effect::CastItemMagic`], naming the stack), and the cast's landing
//! consumes one piece of that stack (Task 25, review I-5): **the cast is judged before anything is
//! paid**, and the landing's apply judges the item with the cooldown and the MP and consumes it with
//! the effect, so a refused cast (the cooldown, a stun) keeps the piece and the last piece
//! of a stack can be used ([`cast_item`], `crate::magic::landing`).
//!
//! **Carriers** (blockers.md R3-01, `official-session-mining.md` sections 3 and 4). The official
//! session sent every potion as a c2s 0x19 cast of the potion's magic (33 + 37 accepted, 4 + 3
//! refused by s2c 0x20): the skill-bar path names the magic, and its landing consumes from the
//! lowest free stacks ([`cast_item`] without a slot). The peer's static reading names a bag path
//! `ServerUseItem(Index, IsEquipmentSlot, EquipmentSlotType)` with no magic id; it is neither a net
//! RPC of the class net field tables nor a catalogued TCP layout, so no carrier reaches
//! [`use_item`] yet (gap row G-P3-42).
//!
//! **Refusals.** [`UseError::reply`] is `UseItemError(ItemNot)`, `ItemNot` set when the item is
//! not there (`guessed (client handler)`, R3-01 2026-12-13). Doubtful for the c2s 0x19 path: the
//! official session answered its 4 + 3 refused potion casts with s2c 0x20 and never sent
//! `UseItemError`, so Task 25 decides the answer of a refused cast.

use jiff::Timestamp;
use ro_content::{ItemTable, MagicBase};
use ro_util::{Gold, ItemId};

use super::request::{TxnAction, TxnError, TxnLimits, TxnRequest};
use super::txn::{ItemTxn, TxnId};
use super::wire::{ItemCall, use_item_error};
use super::{Container, SlotRef, plan};
use crate::effect::Effect;
use crate::player::Player;
use crate::unit::{PlayerId, UnitRef};

/// Uses one item use takes: a piece of a stack, or one of the uses a piece of `Kind` 255 holds in its
/// duration (`0x1457AF1B0`, [`ro_content::ItemDef::counts_uses`]). Observed for potions (official session 2026-12-12: the amounts
/// of `UpdateInventoryNativeRobItemClinet` on a potion slot step down by one per accepted cast,
/// `official-session-mining.md` sections 3 and 4).
const USES_PER_USE: u32 = 1;

/// Why an item use or an ammunition draw was refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum UseError {
    /// The magic uses no item.
    #[error("the magic uses no item")]
    NotAnItemMagic,
    /// The slot holds no item, or not the item the magic uses; for [`use_for_magic`], no stack of
    /// it is in the inventory.
    #[error("the item is not in the inventory")]
    Missing,
    /// A pending exchange holds the stack (spec 11.4: a locked item cannot be used).
    #[error("slot {0:?} is locked by a pending exchange")]
    Locked(SlotRef),
    /// The item's time is over.
    #[error("the item has expired")]
    Expired,
    /// The content has no such item.
    #[error("unknown item {}", .0.0)]
    UnknownItem(ItemId),
    /// The planner refused the consume.
    #[error(transparent)]
    Txn(#[from] TxnError),
}

impl UseError {
    /// The client's answer: `UseItemError(ItemNot)`, `ItemNot` set when the item is not there.
    pub fn reply(self) -> ItemCall {
        let item_not = matches!(self, Self::Missing | Self::UnknownItem(_))
            || matches!(
                self,
                Self::Txn(TxnError::NotEnoughOf(_) | TxnError::EmptySlot(_))
            );
        ItemCall::UseItemError(use_item_error(item_not))
    }
}

/// The ammunition a skill draws (Task 25): the magic's required item (the arrow of an archer
/// skill, `MAGIC.UseItem`); the count per cast is the skill's (`MAGIC_TYPE2.NeedArrow`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AmmoKind {
    /// Arrows of this item.
    Arrow(ItemId),
}

/// The limits a Consume of items is planned against: it reads neither the gold cap nor the weight
/// (a decrement never adds weight or gold).
fn consume_limits(player: &Player, now: Timestamp) -> TxnLimits {
    TxnLimits::for_player(player, Gold(0)).at(now)
}

/// Uses the item at `at` of `player` (whose arena id is `id`) for `magic` at `now`: the magic is
/// cast ([`Effect::CastItemMagic`] naming the stack), and its landing consumes one piece of the
/// stack (module documentation). Nothing changes here; the checks are the consume's, so a use that
/// could never be paid is refused at once.
///
/// Deviation from the plan's signature (R-PROC-2): the magic is passed in (the item names no
/// magic the content loads; the magic names its item, module documentation) and the player's
/// arena id, which the effect needs; and the consume moved to the landing (Task 25 review I-5).
///
/// # Errors
/// [`UseError`]; [`UseError::reply`] is the client's answer.
pub fn use_item(
    player: &Player,
    id: PlayerId,
    at: SlotRef,
    magic: &MagicBase,
    items: &ItemTable,
    now: Timestamp,
) -> Result<Vec<Effect>, UseError> {
    let required = magic.required_item.ok_or(UseError::NotAnItemMagic)?;
    cast_item(player, required, USES_PER_USE, Some(at), items, now)?;
    Ok(vec![Effect::CastItemMagic {
        caster: UnitRef::Player(id),
        magic: magic.magic_id,
        at,
    }])
}

/// The Consume of a cast's item (Task 25's landing): `count` uses of `item` from the stack `slot`
/// of a bag use, else from the lowest free stacks (c2s 0x19 names the magic only; [`ammo`]). For
/// [`crate::item::TxnNotice::Rob`].
///
/// # Errors
/// For a slot: [`UseError::Missing`] when it does not hold `item`, [`UseError::UnknownItem`],
/// [`UseError::Locked`], [`UseError::Expired`]; and the planner's refusal.
pub fn cast_item(
    player: &Player,
    item: ItemId,
    count: u32,
    slot: Option<SlotRef>,
    items: &ItemTable,
    now: Timestamp,
) -> Result<ItemTxn, UseError> {
    let Some(at) = slot else {
        return ammo(player, AmmoKind::Arrow(item), count, items, now);
    };
    let held = player.inventory.get(at).ok_or(UseError::Missing)?;
    if held.item != item {
        return Err(UseError::Missing);
    }
    if items.get(held.item).is_none() {
        return Err(UseError::UnknownItem(held.item));
    }
    if player.inventory.is_locked(at) {
        return Err(UseError::Locked(at));
    }
    if held.has_ended(now) {
        return Err(UseError::Expired);
    }
    Ok(plan(
        &player.inventory,
        player.gold,
        items,
        &consume_limits(player, now),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Use { at, count },
        },
    )?)
}

/// [`use_item`] on the lowest inventory stack of the item `magic` uses that no pending exchange
/// holds and whose time is not over: for a carrier that names the magic only (the c2s 0x19 path
/// consumes at its landing instead, [`cast_item`] without a slot).
///
/// # Errors
/// [`UseError::Missing`] when no stack of the item is there, [`UseError::Locked`] or
/// [`UseError::Expired`] when every stack is locked or expired, and [`use_item`]'s.
pub fn use_for_magic(
    player: &Player,
    id: PlayerId,
    magic: &MagicBase,
    items: &ItemTable,
    now: Timestamp,
) -> Result<Vec<Effect>, UseError> {
    let required = magic.required_item.ok_or(UseError::NotAnItemMagic)?;
    let mut first_refusal = UseError::Missing;
    for entry in player
        .inventory
        .entries(Container::Inventory)
        .filter(|entry| entry.item.item == required)
    {
        match use_item(player, id, entry.at, magic, items, now) {
            Ok(effects) => return Ok(effects),
            Err(error) if first_refusal == UseError::Missing => first_refusal = error,
            Err(_) => {}
        }
    }
    Err(first_refusal)
}

/// Draws `count` pieces of the ammunition `kind` from `player`'s stacks of it whose time is not over at
/// `now`, lowest slot first (Task 25's arrow skills): a Consume transaction for [`Effect::ItemTxnNoticed`] with
/// [`crate::item::TxnNotice::Rob`] (the client hears every stack that lost pieces).
///
/// Deviation from the plan's signature (R-PROC-2): `items` is passed in, because the planner
/// checks the item against the content.
///
/// # Errors
/// [`UseError::Txn`] with [`TxnError::NotEnoughOf`] when the free stacks hold fewer pieces,
/// [`TxnError::ZeroCount`] for a count of 0.
pub fn ammo(
    player: &Player,
    kind: AmmoKind,
    count: u32,
    items: &ItemTable,
    now: Timestamp,
) -> Result<ItemTxn, UseError> {
    let AmmoKind::Arrow(item) = kind;
    if items.get(item).is_none() {
        return Err(UseError::UnknownItem(item));
    }
    Ok(plan(
        &player.inventory,
        player.gold,
        items,
        &consume_limits(player, now),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::UseOf { item, count },
        },
    )?)
}
