//! The three item operations of `ServerBankaIslem`: out of the bank (0), inside it (1) and into it (2);
//! the rules are in the table of [`super`].

use ro_content::{ItemDef, ItemTable};
use ro_protocol::enums::ItemFlag;
use ro_protocol::facts;
use ro_util::NpcId;

use super::{BankNotice, BankRequest, Refusal, slots};
use crate::item::bag::{has_room, slot};
use crate::item::protection::unprotected;
use crate::item::weight::weight_of;
use crate::item::{Container, ItemInstance, SlotRef, TxnAction, TxnLimits};
use crate::player::Player;
use crate::zone::channel_info::fact_i32;

/// The item kind that may lie in the bank although its time runs out: the costumes
/// (`udp.bank.timed_item_kind`).
const TIMED_ITEM_KIND: i32 = fact_i32(facts::UDP_BANK_TIMED_ITEM_KIND);

/// Whether the item may not be put into the bank (`Item Bad slot!`): the flags the handler lists (not
/// for the bank, in both forms; duplicate; NFT; a pending process; locked), and an item with a time
/// limit, rented or expiring, that is no costume.
///
/// A protected item is judged by its open form. Every other item may, by the user's decisions: a
/// protected one (flags 100, 112, 113; K193 (1)), and a bound or soulbound one, which another character of the account may take out (K195 (1)). What may
/// leave the bank is not asked: this is the one place.
fn may_not_be_banked(item: &ItemInstance, def: &ItemDef) -> bool {
    let listed = matches!(
        unprotected(item.flag),
        ItemFlag::ItemFlagNotBank
            | ItemFlag::ItemFlagNotTrademerchantbank
            | ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagNft
            | ItemFlag::ItemFlagWaitingprocess
            | ItemFlag::ItemFlagLockall
    );
    let timed = item.flag == ItemFlag::ItemFlagRented || item.expires_at.is_some();
    listed || (timed && def.item.kind != TIMED_ITEM_KIND)
}

/// The content row of a held item; without one the official refusal.
fn def_of<'a>(items: &'a ItemTable, item: &ItemInstance) -> Result<&'a ItemDef, Refusal> {
    items
        .get(item.item)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_ITEM_NOT_FOUND))
}

/// The pieces asked for, out of the stack `held`; more than it holds is the official refusal.
fn pieces(amount: i32, held: &ItemInstance) -> Result<u32, Refusal> {
    u32::try_from(amount)
        .ok()
        .filter(|count| *count <= held.amount)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_COUNT))
}

/// The slot `index` of `container`, or the refusal `text` (a client violation as well, R-PROTO-7).
fn checked(container: Container, index: i32, text: &'static str) -> Result<SlotRef, Refusal> {
    slot(container, index).ok_or(Refusal::Malformed(text))
}

/// What an operation leads to: the transaction and its answer.
type Planned = Result<(TxnAction, BankNotice), Refusal>;

/// Operation 0: `Amount` pieces of a bank slot into the inventory.
pub(super) fn withdraw(
    player: &Player,
    request: &BankRequest,
    npc: NpcId,
    items: &ItemTable,
    limits: &TxnLimits,
) -> Planned {
    if request.amount < 1 {
        return Err(Refusal::Silent("an amount below 1"));
    }
    let from = checked(
        Container::Bank,
        request.bank_slot,
        facts::UDP_BANK_TEXT_BANK_INDEX,
    )?;
    let wish = checked(
        Container::Inventory,
        request.target_slot,
        facts::UDP_BANK_TEXT_BAG_INDEX,
    )?;
    let held = &player.inventory;
    // An empty slot holds 0 pieces: the count is refused before the item is looked up.
    let item = *held
        .get(from)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_COUNT))?;
    let count = pieces(request.amount, &item)?;
    let def = def_of(items, &item)?;
    let too_heavy = Refusal::Text(facts::UDP_BANK_TEXT_TOO_HEAVY);
    let added = weight_of(def, count).ok_or(too_heavy)?;
    let after = held
        .total_weight(items)
        .ok()
        .and_then(|carried| carried.checked_add(held.reserve().weight_in))
        .and_then(|carried| carried.checked_add(added));
    if after.is_none_or(|after| after > limits.max_weight) || !has_room(player, &item, count, def) {
        return Err(too_heavy);
    }
    // The official handler counts the pieces of the wished slot whatever item lies in it.
    if let Some(max) = def.stack_limit() {
        let there = held.get(wish).map_or(0, |there| there.amount);
        if there.checked_add(count).is_none_or(|sum| sum > max) {
            return Err(Refusal::Text(facts::UDP_BANK_TEXT_MAX_LIMIT));
        }
    }
    let to = slots::withdrawal(held, wish, &item, count, def)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_INVENTORY_FULL))?;
    Ok((
        TxnAction::BankMove {
            from,
            to,
            count,
            npc,
        },
        BankNotice {
            operation: request.operation,
            bank: from,
            other: to,
        },
    ))
}

/// Operation 1: two bank slots change places, whatever lies in them; stacks never merge.
pub(super) fn rearrange(player: &Player, request: &BankRequest, npc: NpcId) -> Planned {
    if request.bank_slot == request.target_slot {
        return Err(Refusal::Silent("a bank slot onto itself"));
    }
    let a = checked(
        Container::Bank,
        request.bank_slot,
        facts::UDP_BANK_TEXT_BANK_INDEX,
    )?;
    let b = checked(
        Container::Bank,
        request.target_slot,
        facts::UDP_BANK_TEXT_BANK_INDEX,
    )?;
    if player.inventory.get(a).is_none() && player.inventory.get(b).is_none() {
        return Err(Refusal::Silent("two empty bank slots"));
    }
    Ok((
        TxnAction::BankSwap { a, b, npc },
        BankNotice {
            operation: request.operation,
            bank: a,
            other: b,
        },
    ))
}

/// Operation 2: `Amount` pieces of an inventory slot into the bank.
pub(super) fn deposit(
    player: &Player,
    request: &BankRequest,
    npc: NpcId,
    items: &ItemTable,
) -> Planned {
    if request.amount < 1 {
        return Err(Refusal::Silent("an amount below 1"));
    }
    let wish = checked(
        Container::Bank,
        request.bank_slot,
        facts::UDP_BANK_TEXT_BANK_INDEX,
    )?;
    let from = checked(
        Container::Inventory,
        request.target_slot,
        facts::UDP_BANK_TEXT_BANK_INDEX,
    )?;
    let held = &player.inventory;
    let item = *held
        .get(from)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_ITEM_NOT_FOUND))?;
    let def = def_of(items, &item)?;
    if may_not_be_banked(&item, def) {
        return Err(Refusal::Text(facts::UDP_BANK_TEXT_BAD_SLOT));
    }
    let count = pieces(request.amount, &item)?;
    if player.duration_is_held(item.serial) {
        // A repair of it still waits for its answer: an unpaid duration must not reach the bank.
        return Err(Refusal::Text(facts::UDP_BANK_TEXT_BUSY));
    }
    let to = slots::deposit(held, wish, &item, count, def)
        .ok_or(Refusal::Text(facts::UDP_BANK_TEXT_BANK_FULL))?;
    Ok((
        TxnAction::BankMove {
            from,
            to,
            count,
            npc,
        },
        BankNotice {
            operation: request.operation,
            bank: to,
            other: from,
        },
    ))
}
