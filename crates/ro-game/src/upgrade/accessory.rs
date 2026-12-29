//! Accessories (`Server_JewelryUpgradeRequest`): one grade up with an upgrade scroll, shards and a
//! second piece of the same accessory, one grade down with a degrade scroll.
//!
//! **What the window lays in** (`AccessoryUprageUI_C.prepareVariables`): for a higher grade
//! `RequiredItems` is the slot of a second accessory with the same item number, and `Materials` the
//! scroll and the shards; for a lower grade `RequiredItems` is empty ("Put only 1 item for a lower
//! level").
//!
//! **A bound second piece** is used up like any other and binds the result (K197 (2)). One with the flag
//! `BOUND` (5) is refused, as the client's slot test `0x14579BC80` does.
//!
//! **A failure destroys the accessory** (guessed, registered: the window warns "The item might be
//! destroyed while performing the upgrade", and the second piece is a material). The official server's
//! handler is not in the client.

use ro_content::{Content, NoUpgrade};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_util::ItemId;

use super::{
    Ask, Attempt, Bonuses, Chance, Planned, Preview, UpgradeRefusal, bound_by, check_means,
    check_ready, fee_of, inventory_slot, laid_item, laid_slots, renewed, take_shards, upgradeable,
};
use crate::instance::InstancePlayer;
use crate::item::{Give, UpgradeOutcome};

/// What the request of the player `who` leads to (read-only).
///
/// # Errors
/// [`UpgradeRefusal`], the first check that failed.
pub fn plan(
    who: &InstancePlayer,
    params: &pawn::ServerJewelryUpgradeRequestParams,
    content: &Content,
) -> Result<Planned, UpgradeRefusal> {
    let ask = Ask::of_request_type(params.upgrade_request_type)?;
    let at = inventory_slot(params.main_item_slot.unwrap_or(0))?;
    // One list, so that no slot is named in both.
    let second = params.required_items.as_deref().unwrap_or_default();
    let materials = params.materials.as_deref().unwrap_or_default();
    let slots = laid_slots(at, second.iter().chain(materials))?;
    let (second, materials) = slots
        .split_at_checked(second.len())
        .ok_or(UpgradeRefusal::SecondAccessory)?;
    check_ready(who)?;
    let player = &who.player;
    let (item, def) = upgradeable(player, at, content)?;
    if item.item != ItemId(params.main_item_id.unwrap_or(0)) {
        return Err(UpgradeRefusal::AnotherItem(at));
    }

    let mut scroll = None;
    let mut others = Vec::new();
    for slot in materials {
        let laid = laid_item(player, *slot, &item)?;
        match content.upgrades.accessory(def, laid.item) {
            Ok(upgrade) => {
                if scroll.replace((*slot, upgrade)).is_some() {
                    return Err(UpgradeRefusal::TooMany(laid.item));
                }
            }
            Err(NoUpgrade::Scroll) => others.push((*slot, laid)),
            Err(why) => return Err(UpgradeRefusal::NoUpgrade(why)),
        }
    }
    let Some((scroll, upgrade)) = scroll else {
        return Err(UpgradeRefusal::NoScroll);
    };
    if let Some((_, foreign)) = others
        .iter()
        .find(|(_, laid)| !content.upgrades.is_shard(laid.item))
    {
        return Err(UpgradeRefusal::Foreign(foreign.item));
    }
    match (upgrade.is_degrade, second) {
        (true, []) => {}
        (false, [second]) => {
            // It is used up like the materials, and has to be an accessory like the item.
            laid_item(player, *second, &item)?;
            let (other, _) = upgradeable(player, *second, content)?;
            if other.item != item.item {
                return Err(UpgradeRefusal::SecondAccessory);
            }
        }
        _ => return Err(UpgradeRefusal::SecondAccessory),
    }
    let success = renewed(content, upgrade.result, item.flag)?;
    if ask == Ask::Preview {
        let UpgradeOutcome::Becomes { duration, .. } = success else {
            return Err(UpgradeRefusal::NoUpgrade(NoUpgrade::Result));
        };
        return Ok(Planned::Preview(Preview {
            success: upgrade.result,
            failure: None,
            runes: item.runes,
            duration,
        }));
    }
    let shards = take_shards(&others, upgrade.material)?;
    let gold = fee_of(player, content, upgrade.gold);
    check_means(player, content, gold)?;
    let mut take = vec![Give {
        at: scroll,
        count: 1,
    }];
    take.extend(second.iter().map(|at| Give { at: *at, count: 1 }));
    let shard_slots = shards.iter().map(|give| give.at).collect();
    take.extend(shards);
    Ok(Planned::Attempt(Attempt {
        at,
        chance: Chance::of(
            upgrade.rate,
            &Bonuses {
                equipment_percent: player.derived.gear.set.upgrade_rate,
                ..Bonuses::default()
            },
        ),
        success: bound_by(player, success, &take),
        failure: UpgradeOutcome::Destroyed,
        take,
        shards: shard_slots,
        gold,
        points: None,
    }))
}
