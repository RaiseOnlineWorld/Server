//! The Arcstone upgrade (WP-5.4; official staff guide F 30863, 2026-06-18, English twin F 31134, 2026-11-17): at
//! Blacksmith > Jewellery Upgrade, two Arcstones of the same kind and level and the Arcstone Upgrade Scroll make
//! one Arcstone of the next level; it works with 50 %, with a Lucky Charm always.
//!
//! An Arcstone (508150113 to 508150118) carries its bonus and level in its duration, `bonus type × 1000 + level`
//! ([`super::timed_rune_key`]), so the next level is the same item with the duration one higher, as far as its
//! table holds that row ([`super::RuneTable::has_stone`]). The fee is the client's (`getJewelryUpgradeCost`,
//! `docs/data/tables/jewelry_upgrade.md` 2b): `(level % 100 + 1) × 100,000` gold.

use ro_util::{Gold, ItemId};

use super::{RuneStoneUse, RuneTier, rune_stone};

/// The Arcstone Upgrade Scroll (item text; F 30863).
pub const ARCSTONE_UPGRADE_SCROLL: ItemId = ItemId(379_266_000);

/// The chance of an Arcstone upgrade without a Lucky Charm: 50 % (F 30863), in basis points.
pub const ARCSTONE_UPGRADE_RATE_BASIS_POINTS: i32 = 5_000;

/// The part of an Arcstone's duration that is its level: below the bonus type.
const LEVEL_FACTOR: i32 = 1_000;
/// `getJewelryUpgradeCost` reads the level modulo 100.
const FEE_LEVEL_MODULUS: i32 = 100;
/// `getJewelryUpgradeCost`: gold per level step.
const FEE_STEP_GOLD: i64 = 100_000;

/// The quality of the Arcstone `item`; `None` when it is none (a temporary rune stone of the build).
pub fn arcstone_tier(item: ItemId) -> Option<RuneTier> {
    match rune_stone(item)?.usage {
        RuneStoneUse::WriteTemporary(tier) => Some(tier),
        _ => None,
    }
}

/// The level of an Arcstone of the duration `duration`.
pub const fn arcstone_level(duration: i32) -> i32 {
    duration.rem_euclid(LEVEL_FACTOR)
}

/// The fee of one Arcstone upgrade of the duration `duration`, before the discounts: `(level % 100 + 1) ×
/// 100,000` gold (`getJewelryUpgradeCost`; that `level` is the stone's level is our reading, guessed).
pub fn arcstone_upgrade_fee(duration: i32) -> Gold {
    let steps = arcstone_level(duration)
        .rem_euclid(FEE_LEVEL_MODULUS)
        .saturating_add(1);
    Gold(i64::from(steps).saturating_mul(FEE_STEP_GOLD))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_arcstone_is_a_temporary_rune_stone() {
        assert_eq!(arcstone_tier(ItemId(508_150_115)), Some(RuneTier::Epic));
        assert_eq!(arcstone_tier(ItemId(508_150_118)), Some(RuneTier::Mythic));
        // A permanent stone, the Arcstone Removal, the scroll itself.
        for other in [508_150_103, 508_150_111, ARCSTONE_UPGRADE_SCROLL.0] {
            assert_eq!(arcstone_tier(ItemId(other)), None, "{other}");
        }
    }

    /// HP bonus (3) level 1 costs 200,000; level 7 800,000.
    #[test]
    fn the_fee_follows_the_level() {
        assert_eq!(arcstone_level(3_001), 1);
        assert_eq!(arcstone_upgrade_fee(3_001), Gold(200_000));
        assert_eq!(arcstone_upgrade_fee(42_007), Gold(800_000));
        assert_eq!(arcstone_upgrade_fee(3_000), Gold(100_000));
    }
}
