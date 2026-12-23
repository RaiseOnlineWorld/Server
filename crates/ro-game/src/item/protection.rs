//! The protection of an item (Phase 4 Task 11c; K193 (1)): its flag is the protected form of an open one.
//!
//! **The flags.** The client knows a protected ("sealed") form of most flags, its value 100 above the open
//! one (`ItemFlag::ITEM_FLAG_SEALED_*`; its tooltip reads "Protected Item" from 100 on,
//! `docs/phase-4/RE-queue.md` Q-UP-5). Locking an item moves its flag to that form and unlocking moves it
//! back, so binding and trade limits stay what they were ([`toggled`]). A flag without a protected form
//! (rented, duplicate, sealed, waiting process, no save) cannot be locked.
//!
//! **What a protected item refuses.** It does not leave its owner and is not destroyed: selling, dropping
//! or deleting, trading, the stall, dismantling, upgrading and exchanging. Wearing, moving it in the
//! inventory, the bags and the bank, and using it stay allowed: what a use consumes by itself, as potions
//! and arrows. A chest is not opened (K198 (2)). [`is_protected`] is the one test of it; the planner asks
//! it for every [`Exchange`](super::Exchange) and destroy, so a request that forgets to ask changes
//! nothing. One reason takes a protected item all the same: its time is over ([`super::expiry`], K191).
//!
//! **Every other rule about a flag** judges a protected item by its open form ([`unprotected`]): the bank,
//! the stats.

use ro_protocol::enums::ItemFlag;

/// The distance between an open flag and its protected form.
const PROTECTED_OFFSET: u8 = ItemFlag::ItemFlagSealedNone as u8 - ItemFlag::ItemFlagNone as u8;

/// The flag `value`, if the client has one.
fn flag(value: u8) -> Option<ItemFlag> {
    ItemFlag::try_from(value).ok()
}

/// The protected form of an open flag; `None` for a flag that has none or is protected itself.
pub fn protected_form(open: ItemFlag) -> Option<ItemFlag> {
    flag(u8::from(open).checked_add(PROTECTED_OFFSET)?)
}

/// The open form of a protected flag; `None` for a flag that is not protected.
pub fn open_form(protected: ItemFlag) -> Option<ItemFlag> {
    flag(u8::from(protected).checked_sub(PROTECTED_OFFSET)?)
}

/// Whether an item with this flag is protected (module documentation).
pub fn is_protected(flag: ItemFlag) -> bool {
    open_form(flag).is_some()
}

/// The flag a protection request leads to: the open form of a protected flag, the protected form of an
/// open one. `None` when the flag has no counterpart.
pub fn toggled(flag: ItemFlag) -> Option<ItemFlag> {
    open_form(flag).or_else(|| protected_form(flag))
}

/// The flag without its protection: the open form of a protected flag, any other flag itself.
pub fn unprotected(flag: ItemFlag) -> ItemFlag {
    open_form(flag).unwrap_or(flag)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every flag of the client's enum.
    fn flags() -> Vec<ItemFlag> {
        (0..=u8::MAX).filter_map(flag).collect()
    }

    /// The catalog names the protected form of a flag `ITEM_FLAG_SEALED_<flag>`: the pairs found by value
    /// are the pairs named, and nothing else is protected.
    #[test]
    fn the_protected_forms_are_the_pairs_the_client_names() {
        let flags = flags();
        assert_eq!(
            flags.len(),
            41,
            "vacuum guard: the flags of build 2026-12-04"
        );
        let mut pairs = 0;
        for open in &flags {
            let name = format!("{open:?}").replace("ItemFlag", "ItemFlagSealed");
            assert!(is_protected(*open) || unprotected(*open) == *open);
            let named = flags.iter().copied().find(|f| format!("{f:?}") == name);
            assert_eq!(protected_form(*open), named, "{open:?}");
            if let Some(protected) = named {
                pairs += 1;
                assert_eq!(open_form(protected), Some(*open));
                assert!(is_protected(protected) && !is_protected(*open));
                assert_eq!(toggled(*open), Some(protected));
                assert_eq!(toggled(protected), Some(*open));
                assert_eq!(unprotected(protected), *open);
            }
        }
        assert_eq!(pairs, 18);
        assert_eq!(flags.iter().filter(|f| is_protected(**f)).count(), pairs);
        let without: Vec<ItemFlag> = flags
            .into_iter()
            .filter(|f| toggled(*f).is_none())
            .collect();
        assert_eq!(
            without,
            [
                ItemFlag::ItemFlagRented,
                ItemFlag::ItemFlagDuplicate,
                ItemFlag::ItemFlagSealed,
                ItemFlag::ItemFlagWaitingprocess,
                ItemFlag::ItemFlagNosaveitem,
            ]
        );
    }
}
