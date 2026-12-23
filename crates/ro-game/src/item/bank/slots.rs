//! Where an item goes in a bank operation: ports of the official slot searches
//! (`docs/phase-4/re-bank.md`). A slot a pending exchange holds is never chosen, and a stack joins only
//! a stack it fully matches ([`ItemInstance::stacks_with`]: the official searches compare the item, the
//! flag and the two time limits).

use ro_content::ItemDef;
use ro_protocol::enums::ItemFlag;
use ro_protocol::facts;

use crate::item::{Container, Inventory, ItemInstance, SlotRef, stack};
use crate::zone::channel_info::fact_u16;

/// Slots of one page of the bank (`udp.bank.page_slots`).
const PAGE_SLOTS: u16 = fact_u16(facts::UDP_BANK_PAGE_SLOTS);

/// The slots `range` of `container` (those it has), in order.
fn slots(container: Container, range: std::ops::Range<u16>) -> impl Iterator<Item = SlotRef> {
    range.filter_map(move |index| SlotRef::new(container, index))
}

fn is_free(held: &Inventory, at: SlotRef) -> bool {
    held.get(at).is_none() && !held.is_locked(at)
}

/// Whether `count` pieces of `item` may join the stack at `at`: one of its kind without a time limit,
/// with room for all of them.
fn takes(held: &Inventory, at: SlotRef, item: &ItemInstance, count: u32, max: u32) -> bool {
    held.get(at).is_some_and(|there| {
        there.stacks_with(item)
            && there.remaining_rental_time < 1
            && there.expires_at.is_none()
            && stack::add(there.amount, count, max).is_some()
    }) && !held.is_locked(at)
}

/// The bank slot a deposit of `count` pieces of `item` goes to when the client wished for `wish`;
/// `None` when the bank is full.
///
/// **A single item** takes the wished slot when it is empty, else the first empty one of the 32 from
/// there on, else the first empty one of the bank.
///
/// **A stack** takes the wished slot when it is empty or holds a stack of the kind that stays below
/// the maximum; else the search of `0x145787140`: on the page of the wished slot the first stack
/// with room, else the page's first empty slot; then the same over the whole bank, where an empty
/// slot counts for an unflagged item only (its flag, 0, is compared with the item's).
pub(super) fn deposit(
    held: &Inventory,
    wish: SlotRef,
    item: &ItemInstance,
    count: u32,
    def: &ItemDef,
) -> Option<SlotRef> {
    if is_free(held, wish) {
        return Some(wish);
    }
    let bank = || slots(Container::Bank, 0..Container::Bank.slot_count());
    let Some(max) = def.stack_limit() else {
        let end = wish.index().saturating_add(PAGE_SLOTS);
        return slots(Container::Bank, wish.index()..end)
            .chain(bank())
            .find(|at| is_free(held, *at));
    };
    // `0x270E < sum` sends the pieces to the search: a sum of exactly the maximum is left to it.
    if takes(held, wish, item, count, max.saturating_sub(1)) {
        return Some(wish);
    }
    let first = wish.index() - wish.index() % PAGE_SLOTS;
    let page = || slots(Container::Bank, first..first.saturating_add(PAGE_SLOTS));
    page()
        .find(|at| takes(held, *at, item, count, max))
        .or_else(|| page().find(|at| is_free(held, *at)))
        .or_else(|| bank().find(|at| takes(held, *at, item, count, max)))
        .or_else(|| {
            bank()
                .filter(|_| item.flag == ItemFlag::ItemFlagNone)
                .find(|at| is_free(held, *at))
        })
}

/// The inventory slot a withdrawal of `count` pieces of `item` goes to when the client wished for
/// `wish`; `None` when the inventory is full.
///
/// **A single item** takes the wished slot when it is empty, else the first empty one
/// (`0x1457872D0`). **A stack** never follows the wish (`0x145787380`): it joins the first stack of the
/// kind, or is refused when that one has no room, or takes the first empty slot.
pub(super) fn withdrawal(
    held: &Inventory,
    wish: SlotRef,
    item: &ItemInstance,
    count: u32,
    def: &ItemDef,
) -> Option<SlotRef> {
    let Some(max) = def.stack_limit() else {
        return if is_free(held, wish) {
            Some(wish)
        } else {
            held.first_free(Container::Inventory)
        };
    };
    let kin = held
        .entries(Container::Inventory)
        .find(|entry| entry.item.stacks_with(item) && !held.is_locked(entry.at));
    match kin {
        Some(entry) => takes(held, entry.at, item, count, max).then_some(entry.at),
        None => held.first_free(Container::Inventory),
    }
}
