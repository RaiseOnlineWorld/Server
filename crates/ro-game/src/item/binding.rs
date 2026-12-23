//! What an item made of others, or raised with them, inherits of their bindings (K197 (2); Phase 4 Task
//! 11c fix round 1): the strictest binding of everything that is used up, so the value of a bound item
//! never reaches one that can be traded.
//!
//! The item combine ([`super::service::combine`]), the anvil and the accessories ([`crate::upgrade`]) ask
//! [`strictest`]. Relics and Nyra do not: their executor is in the client (`0x1457BA9D0`), takes a bound
//! scroll and changes the item number alone. Stacked pieces count like single ones, and the order of the
//! slots in a request means nothing.

use ro_protocol::enums::ItemFlag;

/// Whether an item with this flag may be used up for another one: not a sealed, duplicate or locked one,
/// nor one in another process or never stored. A protected item is judged by
/// [`super::protection::is_protected`].
pub fn may_be_used_up(flag: ItemFlag) -> bool {
    !matches!(
        flag,
        ItemFlag::ItemFlagSealed
            | ItemFlag::ItemFlagDuplicate
            | ItemFlag::ItemFlagLockall
            | ItemFlag::ItemFlagWaitingprocess
            | ItemFlag::ItemFlagNosaveitem
    )
}

/// The flags an item may hand on, the strictest first (`guessed`): bound to the character, then what
/// keeps it from trade and stall together, then what binds it later, then the single limits. Two limits
/// of which neither contains the other leave the stricter one by this order.
const STRICTEST_FIRST: [ItemFlag; 18] = [
    // Not for an upgrade or a sale either, unlike `SOULBOUND`.
    ItemFlag::ItemFlagBound,
    ItemFlag::ItemFlagSoulbound,
    ItemFlag::ItemFlagNotUpgradetrademerchant,
    ItemFlag::ItemFlagNotTrademerchantbank,
    ItemFlag::ItemFlagNotTrademerchant,
    ItemFlag::ItemFlagNotTrademerchantButUpgradeable,
    ItemFlag::ItemFlagNft,
    ItemFlag::ItemFlagSoulboundlock,
    ItemFlag::ItemFlagNotTrade,
    ItemFlag::ItemFlagNotMerchant,
    ItemFlag::ItemFlagNotBank,
    ItemFlag::ItemFlagNotSelling,
    ItemFlag::ItemFlagNotUpgrade,
    ItemFlag::ItemFlagNotGarbage,
    ItemFlag::ItemFlagNotRuneable,
    ItemFlag::ItemFlagRented,
    ItemFlag::ItemFlagNotBound,
    ItemFlag::ItemFlagNone,
];

/// The strictest of `flags`; `ITEM_FLAG_NONE` for none at all. A flag no item may hand on (the callers
/// refuse those) wins over every other one, so that it is never lost unseen.
pub fn strictest(flags: impl IntoIterator<Item = ItemFlag>) -> ItemFlag {
    let place = |flag: &ItemFlag| STRICTEST_FIRST.iter().position(|f| f == flag);
    flags
        .into_iter()
        .min_by_key(place)
        .unwrap_or(ItemFlag::ItemFlagNone)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::item::protection::is_protected;

    /// Every flag of the client's enum has one place: in the order, or among those never handed on.
    #[test]
    fn every_flag_is_handed_on_or_refused() {
        let mut seen = 0;
        for flag in (0..=u8::MAX).filter_map(|value| ItemFlag::try_from(value).ok()) {
            let places = STRICTEST_FIRST.iter().filter(|f| **f == flag).count();
            let handed_on = may_be_used_up(flag) && !is_protected(flag);
            assert_eq!(places, usize::from(handed_on), "{flag:?}");
            seen += 1;
        }
        assert_eq!(seen, 41, "vacuum guard: the flags of build 2026-12-04");
    }

    /// The choice is the same in every order, a bound flag wins over every other one that may be handed
    /// on, and no flag but `NONE` is ever lost to a looser one.
    #[test]
    fn the_strictest_flag_wins_in_every_order() {
        for (place, strict) in STRICTEST_FIRST.iter().enumerate() {
            for loose in &STRICTEST_FIRST[place..] {
                assert_eq!(strictest([*strict, *loose]), *strict);
                assert_eq!(strictest([*loose, *strict]), *strict);
            }
        }
        assert_eq!(
            STRICTEST_FIRST[..2],
            [ItemFlag::ItemFlagBound, ItemFlag::ItemFlagSoulbound]
        );
        assert_eq!(STRICTEST_FIRST.last(), Some(&ItemFlag::ItemFlagNone));
        assert_eq!(strictest([]), ItemFlag::ItemFlagNone);
        // A flag that may not be handed on is not hidden by a bound one.
        let sealed = ItemFlag::ItemFlagSealed;
        assert_eq!(strictest([ItemFlag::ItemFlagBound, sealed]), sealed);
    }
}
