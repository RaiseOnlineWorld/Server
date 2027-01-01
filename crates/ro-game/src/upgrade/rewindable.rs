//! Relics and Nyra (`Server_RewindableUpgradeRequest`): the port of the client's executor `0x1457BA9D0`
//! (pawn vtable +0xAE0; K141, `docs/data/tables/rewindable_upgrade.md` §2c).
//!
//! - The recipe is the item's own; the request names the recipe list, and a request without one is
//!   refused, as the body returns without it. The server finds the recipe in its own data.
//! - `RequiredItems` names one scroll of the recipe and at most one of the booster (Lucky Charm) and
//!   the pass coupon. The coupon makes the success certain, needs the setting `RewindablePassCouponOn`
//!   and counts only for the level in its duration (`ItemNum` `0x304E0B08` with `Duration` equal to the
//!   recipe's `nNextGrade`).
//! - The equipment bonus `m_IncreaseRewindableUpgradeRate` raises the chance while
//!   `RewindableUpgradeRateBonusOn` is set.
//! - **The item is never destroyed**: a failure makes it the recipe's fail item. Only its number
//!   changes; the body leaves its duration, its runes and its flag (the binding flag of a success is the
//!   window's warning, as at the anvil).
//!
//! Where the port departs: the body consumes also an item that has no part in the recipe; here it is
//! refused. A booster beside a chance that is certain already is used up, as the body does.

use ro_content::{Content, CountKey, NoUpgrade};
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use super::chance::PaidPercent;
use super::{
    Ask, Attempt, Bonuses, Chance, Planned, Preview, UpgradeRefusal, check_means, check_ready,
    fact, fee_of, flag_after_success, inventory_slot, laid_item, laid_slots, upgradeable,
};
use crate::instance::InstancePlayer;
use crate::item::{Give, UpgradeOutcome};

fact!(PASS_COUPON: i32 = facts::UDP_UPGRADE_ITEM_RELIC_PASS_COUPON);

/// What the request of the player `who` leads to (read-only).
///
/// # Errors
/// [`UpgradeRefusal`], the first check that failed.
pub fn plan(
    who: &InstancePlayer,
    params: &pawn::ServerRewindableUpgradeRequestParams,
    content: &Content,
) -> Result<Planned, UpgradeRefusal> {
    let ask = Ask::of_request_type(params.upgrade_request_type)?;
    let at = inventory_slot(params.main_item_slot.unwrap_or(0))?;
    let slots = laid_slots(at, params.required_items.iter().flatten())?;
    if params
        .rewindable_upgrade_asset
        .as_ref()
        .is_none_or(|asset| asset.net_guid == 0)
    {
        return Err(UpgradeRefusal::NoRecipeList);
    }
    check_ready(who)?;
    let player = &who.player;
    let (item, _) = upgradeable(player, at, content)?;
    if item.item != ItemId(params.main_item_id.unwrap_or(0)) {
        return Err(UpgradeRefusal::AnotherItem(at));
    }
    let recipe = content
        .upgrades
        .recipe(item.item)
        .ok_or(UpgradeRefusal::NoUpgrade(NoUpgrade::Kind))?;

    let on = |key| content.mechanics.count(key) != 0;
    let mut scroll = None;
    let mut booster = None;
    for slot in &slots {
        let laid = laid_item(player, *slot, &item)?;
        let coupon = laid.item == ItemId(PASS_COUPON);
        if coupon || laid.item == recipe.booster {
            if coupon
                && !(on(CountKey::RewindablePassCouponOn) && laid.duration == recipe.next_grade)
            {
                return Err(UpgradeRefusal::Booster(laid.item));
            }
            if booster.replace(coupon).is_some() {
                return Err(UpgradeRefusal::TooMany(laid.item));
            }
        } else if let Some(row) = recipe.scrolls.iter().find(|row| row.scroll == laid.item) {
            if scroll.replace(*row).is_some() {
                return Err(UpgradeRefusal::TooMany(laid.item));
            }
        } else {
            return Err(UpgradeRefusal::Foreign(laid.item));
        }
    }
    let scroll = scroll.ok_or(UpgradeRefusal::NoScroll)?;
    for result in [recipe.success, recipe.fail] {
        if content.items.get(result).is_none() || !content.items.is_reachable(result) {
            return Err(UpgradeRefusal::NoUpgrade(NoUpgrade::Result));
        }
    }
    if ask == Ask::Preview {
        return Ok(Planned::Preview(Preview {
            success: recipe.success,
            failure: Some(recipe.fail),
            runes: item.runes,
            duration: item.duration,
        }));
    }
    let gold = fee_of(player, content, scroll.gold);
    check_means(player, content, gold)?;
    let equipment_percent = if on(CountKey::RewindableUpgradeRateBonusOn) {
        player.derived.gear.set.rewindable_upgrade_rate
    } else {
        0
    };
    Ok(Planned::Attempt(Attempt {
        at,
        chance: Chance::of(
            scroll.rate,
            &Bonuses {
                equipment_percent,
                booster: booster == Some(false),
                guaranteed: booster == Some(true),
                paid_percent: PaidPercent::NONE,
            },
        ),
        success: UpgradeOutcome::Becomes {
            item: recipe.success,
            duration: item.duration,
            flag: flag_after_success(item.flag),
        },
        failure: UpgradeOutcome::Becomes {
            item: recipe.fail,
            duration: item.duration,
            flag: item.flag,
        },
        take: slots.into_iter().map(|at| Give { at, count: 1 }).collect(),
        shards: Vec::new(),
        gold,
        points: None,
        splits: false,
    }))
}
