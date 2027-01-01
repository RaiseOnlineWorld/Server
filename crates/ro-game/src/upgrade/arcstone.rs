//! Arcstones in the accessory window (WP-5.4; official staff guide F 30863, 2026-06-18, English twin F 31134;
//! [`ro_content::rune::arcstone`]): the Arcstone in the main slot, a second one of the same item, bonus and level
//! as the required item, the Arcstone Upgrade Scroll and at most one Lucky Charm as the materials. A success turns
//! the Arcstone into the next level (the same item, its duration one higher; `Client_JewelryUpgradeResult`
//! carries the duration); 50 %, with a Lucky Charm always.
//!
//! **Guessed** (registered): that the window lays the pieces in like an accessory's, that a failure destroys the
//! Arcstone as it destroys an accessory (the official text says the upgrade "works like the accessory upgrade"),
//! and that the worn upgrade bonus does not raise the chance (the text names 50 % and 100 % only).

use ro_content::rune::arcstone::{
    ARCSTONE_UPGRADE_RATE_BASIS_POINTS, ARCSTONE_UPGRADE_SCROLL, arcstone_tier,
    arcstone_upgrade_fee,
};
use ro_content::rune::timed_rune_key;
use ro_content::{Content, NoUpgrade, UpgradeRate};
use ro_protocol::facts;
use ro_util::ItemId;

use super::{
    Ask, Attempt, Bonuses, Chance, Planned, Preview, UpgradeRefusal, bound_by, check_means, fact,
    fee_of, flag_after_success, laid_item, upgradeable,
};
use crate::item::{Give, ItemInstance, SlotRef, UpgradeOutcome};
use crate::player::Player;

fact!(LUCKY_CHARM: i32 = facts::UDP_UPGRADE_ITEM_LUCKY_CHARM);

/// Whether `item` is an Arcstone, which this window upgrades by its own rule.
pub fn is_arcstone(item: ItemId) -> bool {
    arcstone_tier(item).is_some()
}

/// The upgrade of the Arcstone `item` in `at` (read-only); `second` and `materials` are the other slots the
/// request names.
///
/// # Errors
/// [`UpgradeRefusal`], the first check that failed.
pub(super) fn plan(
    player: &Player,
    ask: Ask,
    at: SlotRef,
    item: ItemInstance,
    second: &[SlotRef],
    materials: &[SlotRef],
    content: &Content,
) -> Result<Planned, UpgradeRefusal> {
    let tier = arcstone_tier(item.item).ok_or(UpgradeRefusal::NoUpgrade(NoUpgrade::Kind))?;
    let [second] = second else {
        return Err(UpgradeRefusal::SecondAccessory);
    };
    laid_item(player, *second, &item)?;
    let (other, _) = upgradeable(player, *second, content)?;
    if other.item != item.item || other.duration != item.duration {
        return Err(UpgradeRefusal::SecondAccessory);
    }
    let mut scroll = None;
    let mut charm = None;
    for slot in materials {
        let laid = laid_item(player, *slot, &item)?;
        let role = if laid.item == ARCSTONE_UPGRADE_SCROLL {
            &mut scroll
        } else if laid.item == ItemId(LUCKY_CHARM) {
            &mut charm
        } else {
            return Err(UpgradeRefusal::Foreign(laid.item));
        };
        if role.replace(*slot).is_some() {
            return Err(UpgradeRefusal::TooMany(laid.item));
        }
    }
    let scroll = scroll.ok_or(UpgradeRefusal::NoScroll)?;
    let next = item
        .duration
        .checked_add(1)
        .filter(|next| timed_rune_key(tier, *next).is_some_and(|key| content.runes.has_stone(key)))
        .ok_or(UpgradeRefusal::NoUpgrade(NoUpgrade::Result))?;
    if ask == Ask::Preview {
        return Ok(Planned::Preview(Preview {
            success: item.item,
            failure: None,
            runes: item.runes,
            duration: next,
        }));
    }
    let gold = fee_of(player, content, arcstone_upgrade_fee(item.duration));
    check_means(player, content, gold)?;
    let mut take = vec![
        Give {
            at: scroll,
            count: 1,
        },
        Give {
            at: *second,
            count: 1,
        },
    ];
    take.extend(charm.map(|at| Give { at, count: 1 }));
    let success = UpgradeOutcome::Becomes {
        item: item.item,
        duration: next,
        flag: flag_after_success(item.flag),
    };
    Ok(Planned::Attempt(Attempt {
        at,
        chance: Chance::of(
            UpgradeRate {
                base: ARCSTONE_UPGRADE_RATE_BASIS_POINTS,
                booster: 0,
            },
            &Bonuses {
                guaranteed: charm.is_some(),
                ..Bonuses::default()
            },
        ),
        success: bound_by(player, success, &take),
        failure: UpgradeOutcome::Destroyed,
        take,
        shards: Vec::new(),
        gold,
        points: None,
        // An Arcstone upgrade is no degrade: it never gives a second piece (WP-1.1).
        splits: false,
    }))
}
