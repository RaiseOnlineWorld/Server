//! Operation 3, `BagItemInit`: a bag expansion is worn from the inventory.

use jiff::{SignedDuration, Timestamp};
use ro_protocol::enums::EquipmentType;
use ro_protocol::facts;
use ro_util::ItemId;

use super::checks::slot;
use super::{BagNotice, BagRequest, Outcome, Refusal};
use crate::item::{Container, TxnAction};
use crate::player::Player;
use crate::zone::channel_info::fact_i32;

/// The Bag Expansion, the Material Bag and the Crafted Bag (`udp.bag.*expansion_item`).
pub const EXPANSION: ItemId = ItemId(fact_i32(facts::UDP_BAG_EXPANSION_ITEM));
const MATERIAL_EXPANSION: ItemId = ItemId(fact_i32(facts::UDP_BAG_MATERIAL_EXPANSION_ITEM));
const CRAFTED_EXPANSION: ItemId = ItemId(fact_i32(facts::UDP_BAG_CRAFTED_EXPANSION_ITEM));
/// Seconds per hour of a bag expansion's `Duration` (`udp.bag.expansion_seconds_per_duration`).
const SECONDS_PER_DURATION: i64 = facts::UDP_BAG_EXPANSION_SECONDS_PER_DURATION;

/// Operation 3: the bag expansion of an inventory slot is worn in its equipment slot and expires
/// `Duration` hours from `now`. A bag that has an expiry was worn before: it keeps the expiry, and is
/// refused when that has passed (`guessed`, [`super`]).
pub(super) fn wear_bag(
    player: &Player,
    request: &BagRequest,
    now: Timestamp,
) -> Result<Outcome, Refusal> {
    let Some(source_at) = slot(Container::Inventory, request.source) else {
        return Err(Refusal::Malformed(facts::UDP_BAG_TEXT_INVALID_ITEM_SLOT));
    };
    let inventory = &player.inventory;
    let unknown = Refusal::Text(facts::UDP_BAG_TEXT_UNKNOWN_EXPANSION);
    let held = *inventory.get(source_at).ok_or(unknown)?;
    let worn = |bag: EquipmentType| {
        crate::equipment::equipment_slot(bag).is_some_and(|at| inventory.get(at).is_some())
    };
    let bag = match held.item {
        EXPANSION if !worn(EquipmentType::CospBag1) => EquipmentType::CospBag1,
        EXPANSION if !worn(EquipmentType::CospBag2) => EquipmentType::CospBag2,
        EXPANSION => return Err(Refusal::Text(facts::UDP_BAG_TEXT_EXPANSION_FULL)),
        MATERIAL_EXPANSION if !worn(EquipmentType::CospBag3) => EquipmentType::CospBag3,
        MATERIAL_EXPANSION => {
            return Err(Refusal::Text(facts::UDP_BAG_TEXT_MATERIAL_EXPANSION_FULL));
        }
        CRAFTED_EXPANSION if !worn(EquipmentType::CospBag4) => EquipmentType::CospBag4,
        CRAFTED_EXPANSION => {
            return Err(Refusal::Text(facts::UDP_BAG_TEXT_CRAFTED_EXPANSION_FULL));
        }
        _ => return Err(unknown),
    };
    let bad_item = Refusal::Text(facts::UDP_BAG_TEXT_BAD_ITEM);
    let target_at = crate::equipment::equipment_slot(bag).ok_or(bad_item)?;
    let expires_at = match held.expires_at {
        Some(end) if end <= now => return Err(bad_item),
        Some(end) => end,
        None => i64::from(held.duration)
            .checked_mul(SECONDS_PER_DURATION)
            .and_then(|seconds| now.checked_add(SignedDuration::from_secs(seconds)).ok())
            .ok_or(bad_item)?,
    };
    Ok(Outcome::Txn(
        TxnAction::Wear {
            from: source_at,
            to: target_at,
            expires_at: Some(expires_at),
        },
        BagNotice {
            target: i32::from(u8::from(bag)),
            ..request.notice(source_at, target_at)
        },
    ))
}
