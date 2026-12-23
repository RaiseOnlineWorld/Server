//! The loot requests of a player's UDP session (Phase 3 Task 30): the parameters of the box
//! requests on the pawn, of `ItemBoxRec` on the controller and of the chest request on the
//! controller's `SocialSystemComponent`, decoded once here and served by the instance
//! ([`crate::instance::LootRpc`]). An absent integer parameter is 0, an absent reference NetGUID 0
//! (the engine does not send a zero parameter).

use super::{params, pawn, pc, social};
use crate::instance::LootRpc;
use ro_net_ue::Bits;
use ro_protocol::DecodeError;
use ro_protocol::ue::ObjectRef;

/// The reference of an absent object parameter.
fn none() -> ObjectRef {
    ObjectRef::new(0)
}

/// The loot request of the client RPC `class.name`, if it is one.
///
/// # Errors
/// [`DecodeError`] for parameters that do not read.
pub(super) fn decode_loot_rpc(
    class: &str,
    name: &str,
    payload: &Bits,
) -> Result<Option<LootRpc>, DecodeError> {
    Ok(Some(match (class, name) {
        (pawn::TryToLootBoxParams::CLASS, pawn::TryToLootBoxParams::NAME) => {
            let p = params::<pawn::TryToLootBoxParams>(payload)?;
            LootRpc::TryToLootBox(p.target_box.unwrap_or_else(none))
        }
        (pawn::LootItemParams::CLASS, pawn::LootItemParams::NAME) => {
            let p = params::<pawn::LootItemParams>(payload)?;
            LootRpc::LootItem(p.slot.unwrap_or(0))
        }
        (pawn::TryToLootBoxSpecialboxParams::CLASS, pawn::TryToLootBoxSpecialboxParams::NAME) => {
            params::<pawn::TryToLootBoxSpecialboxParams>(payload)?;
            LootRpc::Unserved(pawn::TryToLootBoxSpecialboxParams::NAME)
        }
        (pawn::LootItemSpecialParams::CLASS, pawn::LootItemSpecialParams::NAME) => {
            params::<pawn::LootItemSpecialParams>(payload)?;
            LootRpc::Unserved(pawn::LootItemSpecialParams::NAME)
        }
        (pawn::TyLooatMagicParams::CLASS, pawn::TyLooatMagicParams::NAME) => {
            let p = params::<pawn::TyLooatMagicParams>(payload)?;
            LootRpc::MagicLoot(p.target_box.unwrap_or_else(none))
        }
        (pc::ItemBoxRecParams::CLASS, pc::ItemBoxRecParams::NAME) => {
            params::<pc::ItemBoxRecParams>(payload)?;
            LootRpc::Unserved(pc::ItemBoxRecParams::NAME)
        }
        (social::ServerExchangeItemRunParams::CLASS, social::ServerExchangeItemRunParams::NAME) => {
            let p = params::<social::ServerExchangeItemRunParams>(payload)?;
            LootRpc::OpenChest {
                npc: p.p_target_npc.unwrap_or_else(none),
                item: p.required_item_id.unwrap_or(0),
                slot: p.required_slot.unwrap_or(0),
            }
        }
        _ => return Ok(None),
    }))
}
