//! The binding of a web shop piece ends (K249): a piece delivered bound (`ItemFlag::ItemFlagBound`) carries
//! the end of its binding in `RemainingRentalTime` (Unix seconds, `docs/data/tables/item_instance.md`
//! section 7; the record names it in the server's local time, [`crate::server_zone`]). From that second on it is free: the open flag and no end; a protected piece keeps its
//! protection. It is never deleted for it.
//!
//! **A piece that is never traded** (K252 (1), `is_tradable` false) is delivered closed for a trade and a
//! stall (`ItemFlagNotTrademerchant`) and stays closed for a trade after its end (`ItemFlagNotTrade`): the
//! client's own two flags for what the shop's text says, so the item needs no mark of its own (the choice is
//! `guessed`: no such piece was recorded).
//!
//! **A piece that is never sold either** (K255 (1), `is_sellable` false) has `ItemFlagNotTrademerchant` for
//! good, one that the bank refuses as well (`is_bankable` false) `ItemFlagNotTrademerchantbank`. Neither has
//! an end, so nothing here ever opens it.
//!
//! **In memory, before anybody asks.** Every rule about a flag (trade, sale, upgrade, combine, stacks) and
//! every record reads the item as it lies in the inventory, so the one place that frees it serves them all
//! and no check can forget to ask the clock. The inventory keeps the earliest end it holds
//! (`EarliestEnd`): the once-a-second look compares one number and walks the items only when an end has
//! come. At the entry the ends that passed meanwhile are taken before the first record is written
//! ([`crate::player::Player::recalc_at_entry`]).
//!
//! **Nothing is written and nothing is sent.** The stored row keeps the flag and the end, and every reader
//! judges the end ([`has_ended`]); a protection of a freed piece knows both forms
//! (`ro_db::ItemOpRecord::SetFlag`). The client sees the open flag with the next record of the piece. What
//! the official server does at that moment is not known (RE), so both are `guessed`.

use ro_content::CashShopItem;
use ro_protocol::enums::ItemFlag;

use super::{Inventory, ItemInstance};
use crate::item::protection::unprotected;

/// The end of the binding of `item`, if it has one. The flag of a freed piece with an end is one whose stored
/// row kept it.
pub fn end(item: &ItemInstance) -> Option<i32> {
    let bindable = matches!(
        unprotected(item.flag),
        ItemFlag::ItemFlagBound
            | ItemFlag::ItemFlagNone
            | ItemFlag::ItemFlagNotTrademerchant
            | ItemFlag::ItemFlagNotTrade
    );
    Some(item.remaining_rental_time).filter(|end| bindable && *end > 0)
}

/// Whether the binding of `item` is over at `now_unix_s` (the second its end names counts).
pub fn has_ended(item: &ItemInstance, now_unix_s: i64) -> bool {
    end(item).is_some_and(|end| i64::from(end) <= now_unix_s)
}

/// The flag a piece of the row `given` is delivered with, `bound` or not (module documentation).
pub fn delivered_flag(given: &CashShopItem, bound: bool) -> ItemFlag {
    if !given.is_bankable {
        return ItemFlag::ItemFlagNotTrademerchantbank;
    }
    if !given.is_sellable {
        return ItemFlag::ItemFlagNotTrademerchant;
    }
    let start = if given.is_tradable {
        ItemFlag::ItemFlagBound
    } else {
        ItemFlag::ItemFlagNotTrademerchant
    };
    if bound { start } else { freed(start) }
}

/// The flag of a freed piece.
fn freed(flag: ItemFlag) -> ItemFlag {
    match flag {
        ItemFlag::ItemFlagBound => ItemFlag::ItemFlagNone,
        ItemFlag::ItemFlagSealedBound => ItemFlag::ItemFlagSealedNone,
        ItemFlag::ItemFlagNotTrademerchant => ItemFlag::ItemFlagNotTrade,
        ItemFlag::ItemFlagSealedNotTrademerchant => ItemFlag::ItemFlagSealedNotTrade,
        other => other,
    }
}

/// No binding of the inventory ends before this second; `None`: none ends at all. It may name an item that
/// left since, which costs one look. It follows from the items, so two inventories never differ by it.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct EarliestEnd(Option<i32>);

impl PartialEq for EarliestEnd {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for EarliestEnd {}

impl EarliestEnd {
    /// `item` came into the inventory.
    pub(super) fn note(&mut self, item: &ItemInstance) {
        self.0 = self.0.into_iter().chain(end(item)).min();
    }
}

impl Inventory {
    /// Whether a binding may have ended at `now_unix_s` (compute phase; one comparison).
    pub fn binding_ended(&self, now_unix_s: i64) -> bool {
        self.earliest_bound_end
            .0
            .is_some_and(|end| i64::from(end) <= now_unix_s)
    }

    /// Apply phase: frees every piece whose binding is over at `now_unix_s`; how many. A slot a pending
    /// exchange or an offer holds is left for a later look: the database judges it as it was planned.
    pub fn free_ended_bindings(&mut self, now_unix_s: i64) -> usize {
        if !self.binding_ended(now_unix_s) {
            return 0;
        }
        let due: Vec<_> = self
            .all()
            .filter(|entry| has_ended(entry.item, now_unix_s) && !self.is_locked(entry.at))
            .map(|entry| entry.at)
            .collect();
        for at in &due {
            if let Some(held) = self.slots.get_mut(at) {
                held.instance.flag = freed(held.instance.flag);
                held.instance.remaining_rental_time = 0;
            }
        }
        let mut earliest = EarliestEnd::default();
        for entry in self.all() {
            earliest.note(entry.item);
        }
        self.earliest_bound_end = earliest;
        due.len()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::{Container, SlotRef};
    use ro_util::{ItemId, ItemSerial};

    const NOW: i64 = 1_800_000_000;
    const END: i32 = 1_800_000_000;

    fn piece(serial: i64, flag: ItemFlag, end: i32) -> ItemInstance {
        let mut item = ItemInstance::plain(ItemSerial(serial), ItemId(120_050_000), 1, 100);
        item.flag = flag;
        item.remaining_rental_time = end;
        item
    }

    fn at(index: u16) -> SlotRef {
        SlotRef::new(Container::Inventory, index).unwrap()
    }

    #[test]
    fn a_binding_ends_in_the_second_its_end_names_and_no_other_flag_does() {
        let bound = piece(1, ItemFlag::ItemFlagBound, END);
        assert!(!has_ended(&bound, NOW - 1));
        assert!(has_ended(&bound, NOW));
        assert!(
            !has_ended(&piece(1, ItemFlag::ItemFlagBound, 0), NOW),
            "bound for good"
        );
        assert!(!has_ended(&piece(1, ItemFlag::ItemFlagSoulbound, END), NOW));
        assert!(!has_ended(&piece(1, ItemFlag::ItemFlagRented, END), NOW));
    }

    #[test]
    fn the_flag_of_a_delivery_leads_to_the_flag_after_its_end() {
        use ItemFlag as F;
        // Tradable, sellable, bankable; the flag while bound and the flag without a binding.
        for (limits, bound, open) in [
            ([true, true, true], F::ItemFlagBound, F::ItemFlagNone),
            (
                [false, true, true],
                F::ItemFlagNotTrademerchant,
                F::ItemFlagNotTrade,
            ),
        ] {
            let given = row(limits);
            assert_eq!(delivered_flag(&given, true), bound);
            assert_eq!(delivered_flag(&given, false), open);
            assert!(has_ended(&piece(1, bound, END), NOW));
            assert!(!has_ended(&piece(1, bound, 0), NOW), "no end, no change");
            assert_eq!(freed(open), open);
        }
        for (limits, flag) in [
            ([false, false, true], F::ItemFlagNotTrademerchant),
            ([false, false, false], F::ItemFlagNotTrademerchantbank),
        ] {
            assert_eq!(delivered_flag(&row(limits), false), flag);
        }
    }

    fn row([is_tradable, is_sellable, is_bankable]: [bool; 3]) -> CashShopItem {
        CashShopItem {
            item: ItemId(120_050_000),
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable,
            is_sellable,
            is_bankable,
        }
    }

    #[test]
    fn each_piece_is_freed_at_its_own_end() {
        let mut held = Inventory::default();
        for (index, item) in [
            piece(1, ItemFlag::ItemFlagBound, END + 5),
            piece(2, ItemFlag::ItemFlagSealedBound, END),
            piece(3, ItemFlag::ItemFlagBound, 0),
            // A freed piece whose stored row kept its end.
            piece(4, ItemFlag::ItemFlagNone, END - 9),
        ]
        .into_iter()
        .enumerate()
        {
            held.place(at(u16::try_from(index).unwrap()), item, false)
                .unwrap();
        }
        let state = |held: &Inventory| {
            held.all()
                .map(|e| (e.item.flag, e.item.remaining_rental_time))
                .collect::<Vec<_>>()
        };
        assert_eq!(held.free_ended_bindings(NOW - 10), 0);
        assert_eq!(held.free_ended_bindings(NOW), 2);
        assert_eq!(
            state(&held),
            [
                (ItemFlag::ItemFlagBound, END + 5),
                (ItemFlag::ItemFlagSealedNone, 0),
                (ItemFlag::ItemFlagBound, 0),
                (ItemFlag::ItemFlagNone, 0),
            ]
        );
        assert!(!held.binding_ended(NOW + 4), "nothing to look for");
        assert!(held.binding_ended(NOW + 5));
        assert_eq!(held.free_ended_bindings(NOW + 5), 1);
        assert!(!held.binding_ended(i64::MAX));
    }
}
