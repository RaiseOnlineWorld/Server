//! The window of the My Orders box (Phase 6 Task 16b): what `ServerGetofflineinventory` answers.
//!
//! One [`OfflineInventorySlot`] per entry of the box ([`Shelf::claims`]), as the client's widgets
//! `OfflineStore` and `OflineStoreItemDetails` read it (their bytecode):
//!
//! | `ShopType` | The widget shows | Entries |
//! |---|---|---|
//! | 1 | something sold: `Info` holds the options `PRC` price, `CNT` pieces, `ITN` item name, `BUY` name of the buyer; the icon is `IvnItem.ItemNum` | gold of a sale |
//! | 3 | `Info` as a plain name | never sent: when the official server does is not known |
//! | other | the item with its pieces | goods; gold that comes back, as the gold item (`guessed`) |
//!
//! `UnixTime` 0 shows no date. That it is the time the entry arrived is `guessed`, and so is that `PRC` is
//! what the player gets, after the tax.
//!
//! **Which entry a client takes.** `IvnItem.SlotNumber` is what `ServerGetOfflineInventorySlotItem` sends
//! back, and what the answer removes from the window. It is the place in the list last sent, so the request
//! means that entry and, once it is gone, nothing.

use ro_content::{ItemDef, ItemTable};
use ro_db::market::{ClaimContent, ClaimId, ClaimRow};
use ro_protocol::FString;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{InventorySlotInfo, OfflineInventorySlot};
use ro_util::{ItemId, ZoneId};

use super::wire::StallCall;
use crate::item::wire::slot_info;
use crate::item::{Container, Entry, ItemInstance, SlotRef};
use crate::loot::GOLD_ITEM;
use crate::player::{ItemSlot, PlayerError, wire_slot};
use crate::server_zone::ServerZone;
use crate::social::market::Shelf;

/// `ShopType` of something sold.
const SOLD: u8 = 1;
/// The most entries of one list, the oldest first (ours). Goods fill at most 256 slots, but every sale of a
/// single piece adds an entry of gold: buyers could make a box too long to be sent at all, and its owner
/// could not empty it.
pub const BOX_LINES_MAX: usize = 128;
/// `ShopType` of an item that waits.
const WAITS: u8 = 0;

/// An entry as the client was told of it.
#[derive(Debug, Clone, PartialEq)]
pub struct Told {
    /// The entry of the box.
    pub claim: ClaimId,
    /// Its record.
    pub item: InventorySlotInfo,
}

fn gold_as_pieces(gold: i64) -> i32 {
    i32::try_from(gold).unwrap_or(i32::MAX)
}

/// The record of `claim` at the place `slot_number`.
fn record_of(
    claim: &ClaimRow,
    slot_number: i32,
    items: &ItemTable,
    zone: ServerZone,
) -> Result<OfflineInventorySlot, PlayerError> {
    let mut info = String::new();
    let mut shop_type = WAITS;
    let slot = match (&claim.content, &claim.sold) {
        (ClaimContent::Item(row), _) => {
            let item =
                ItemInstance::from_stored(row).map_err(|_| PlayerError::OutOfRange("IvnItem"))?;
            let def = items.get(item.item);
            wire_slot(
                Entry {
                    at: SlotRef::new(Container::Inventory, 0)
                        .ok_or(PlayerError::OutOfRange("SlotNumber"))?,
                    item: &item,
                    is_stack: def.and_then(ItemDef::stack_limit).is_some(),
                },
                zone,
            )?
        }
        (ClaimContent::Gold { gold, .. }, Some(sold)) => {
            shop_type = SOLD;
            let name = items
                .get(ItemId(sold.item_id))
                .map_or("", |def| def.item.name.as_str());
            info = format!(
                "?PRC={gold}?CNT={}?ITN={name}?BUY={}",
                sold.amount, sold.partner
            );
            ItemSlot {
                item_num: sold.item_id,
                amount: sold.amount,
                ..ItemSlot::default()
            }
        }
        (ClaimContent::Gold { gold, .. }, None) => ItemSlot {
            item_num: GOLD_ITEM.0,
            // More than the field holds is shown as its most; the whole of it is paid.
            amount: gold_as_pieces(*gold),
            ..ItemSlot::default()
        },
    };
    Ok(OfflineInventorySlot {
        ivn_item: slot_info(&ItemSlot {
            slot_number,
            ..slot
        }),
        shop_type,
        unix_time: i32::try_from(claim.created_at.as_second()).unwrap_or_default(),
        info: FString::new(&info),
    })
}

/// `ClientNativeOfflineShopInventorty`: the box of `own`, and what each place in it means. An entry whose
/// record cannot be written is left out and logged; it stays in the box.
pub fn box_list(own: &Shelf, items: &ItemTable, zone: ServerZone) -> (StallCall, Vec<Told>) {
    let mut told: Vec<Told> = Vec::new();
    let mut list = Vec::new();
    for claim in own.claims.values().take(BOX_LINES_MAX) {
        let record = i32::try_from(told.len())
            .map_err(|_| PlayerError::OutOfRange("SlotNumber"))
            .and_then(|place| record_of(claim, place, items, zone));
        match record {
            Ok(record) => {
                told.push(Told {
                    claim: claim.id,
                    item: record.ivn_item.clone(),
                });
                list.push(record);
            }
            Err(error) => tracing::error!(claim = claim.id.0, %error, "box entry not shown"),
        }
    }
    let zone = own.merchant_zone().map_or(0, |ZoneId(zone)| zone);
    let call = StallCall::Box(pawn::ClientNativeOfflineShopInventortyParams {
        inventory_list: Some(list),
        offline_zone_id: Some(zone),
    });
    (call, told)
}

/// `ClientNativeNewOfflineShopItem`: the entry `told` was taken; the window drops it.
pub fn box_taken(told: &Told) -> StallCall {
    StallCall::BoxTaken(pawn::ClientNativeNewOfflineShopItemParams {
        slot_number: Some(told.item.slot_number),
        new_item: Some(told.item.clone()),
    })
}

#[cfg(test)]
#[allow(
    clippy::unwrap_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]
mod tests {
    use super::*;
    use jiff::Timestamp;
    use ro_db::market::{ClaimReason, Sold};
    use ro_util::CharacterId;

    fn gold(id: i64, gold: i64, sold: Option<Sold>) -> ClaimRow {
        ClaimRow {
            id: ClaimId(id),
            owner: CharacterId(1),
            reason: ClaimReason::Sold,
            content: ClaimContent::Gold { gold, tax: 3 },
            listing: None,
            sold,
            created_at: Timestamp::from_second(1_000).unwrap(),
        }
    }

    #[test]
    fn gold_is_told_as_the_sale_it_is_of_or_as_gold() {
        let sold = Sold {
            item_id: 41,
            amount: 6,
            partner: "Buyer".to_owned(),
        };
        let mut own = Shelf::default();
        for claim in [
            gold(7, 97, Some(sold)),
            gold(9, 5_000_000_000, None),
            gold(12, 40, None),
        ] {
            own.claims.insert(claim.id, claim);
        }
        let (call, told) = box_list(&own, &ItemTable::default(), ServerZone::default());
        let StallCall::Box(list) = call else {
            panic!("another call: {call:?}");
        };
        assert_eq!(list.offline_zone_id, Some(0), "no merchant stands");
        let list = list.inventory_list.unwrap();
        let read: Vec<_> = list
            .iter()
            .map(|entry| {
                let item = &entry.ivn_item;
                (
                    entry.shop_type,
                    item.item_num,
                    item.amount,
                    item.slot_number,
                )
            })
            .collect();
        assert_eq!(
            read,
            [
                (1, 41, 6, 0),
                (0, GOLD_ITEM.0, i32::MAX, 1),
                (0, GOLD_ITEM.0, 40, 2)
            ]
        );
        let info = list[0].info.to_text().unwrap();
        assert_eq!(info, "?PRC=97?CNT=6?ITN=?BUY=Buyer");
        assert_eq!(list[0].unix_time, 1_000);
        let claims: Vec<_> = told.iter().map(|told| told.claim).collect();
        assert_eq!(claims, [ClaimId(7), ClaimId(9), ClaimId(12)]);
    }

    #[test]
    fn a_very_full_box_is_shown_in_parts() {
        let mut own = Shelf::default();
        for id in 0..1_000 {
            own.claims.insert(ClaimId(id), gold(id, 1, None));
        }
        let (_, told) = box_list(&own, &ItemTable::default(), ServerZone::default());
        assert_eq!(told.len(), BOX_LINES_MAX);
        assert_eq!(told[0].claim, ClaimId(0), "the oldest first");
    }
}
