//! The records of a stall (R-PROTO-6): each one a method of the [`Player`] it is sent to or that it is
//! about. Their order is the instance's (`instance::stall`).

use ro_db::market::ListingId;
use ro_protocol::enums::{
    EAuctionHouseErrorCode, ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType,
};
use ro_protocol::rpcs::merchant_proxy_c as hired;
use ro_protocol::rpcs::merchant_proxy_lite_c as lite;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::{PazarPreview, PazarSlotInfo};
use ro_protocol::{FString, tcp};
use ro_util::CharacterId;

use super::Line;
use crate::item::wire::{runes_of, slot_info};
use crate::item::{Container, Entry, SlotChange};
use crate::player::{ItemSlot, Player, PlayerError, wire_slot};
use crate::progression::PawnTarget;
use crate::server_zone::ServerZone;

/// The official line after a deal in the marketplace (server half of `NotifyAuctionHouseUser`; recorded
/// 2026-12-10 and 2026-12-25).
pub const DEAL_DONE_TEXT: &str = "Buying item operation completed successfully.";

/// The official line when the buyer's gold does not cover a purchase in the marketplace (recorded 2026-12-25).
pub const BALANCE_SHORT_TEXT: &str = "Insufficient Balance.";

/// A stall record on a pawn.
#[derive(Debug, Clone, PartialEq)]
pub enum StallCall {
    /// `ClientPazarCreationNotAllowed()`.
    NotAllowed,
    /// `PazarKurmaFailed()`: the stall was not opened.
    OpenFailed,
    /// `ClinetPazarItemRecv(PazarItemler)`: the own goods.
    Own(pawn::ClinetPazarItemRecvParams),
    /// `SetPazarPlayerClinet(TargetPazarItemler, IsOfflinePazar)`: the goods of the stall looked at.
    Shown(pawn::SetPazarPlayerClinetParams),
    /// `PazaraBakiyor(BakanKisi, IsBakiyor)`: somebody looks at the own stall, or no longer.
    Watched(pawn::PazaraBakiyorParams),
    /// `PazarItemlerBittiSatinAlan()`: the stall looked at is closed.
    ViewEnded,
    /// `PazarItemlerBitti()`: the own stall is closed.
    Ended,
    /// `PazatKurmaInvYenileme(NewInv)`: the bag after the stall closed.
    Bag(pawn::PazatKurmaInvYenilemeParams),
    /// `ClinetPazarSatinAlNativeSuccesItem(SatinaAlinanItem, slot, Adet)`.
    Bought(Box<pawn::ClinetPazarSatinAlNativeSuccesItemParams>),
    /// `ClinetPazarSatinAlNativeFailed(ErrorNe)`.
    BuyFailed(pawn::ClinetPazarSatinAlNativeFailedParams),
    /// `PazarItemCekilldi(ItemId, Count, CekenKisi)`: somebody took pieces off the own stall.
    Taken(pawn::PazarItemCekilldiParams),
    /// `MultiCastPazarPreview(NewPazarPreview)` on the own or an observed pawn.
    Preview(PawnTarget, pawn::MultiCastPazarPreviewParams),
    /// `UpdatePazarPreview(NewPazarPreview)` on the figure of the orders of this character.
    OrdersPreview(CharacterId, lite::UpdatePazarPreviewParams),
    /// `MultiCastPazarPreview(PazarPreviewItem)` on the hired merchant of this character.
    HiredPreview(CharacterId, hired::MultiCastPazarPreviewParams),
    /// `ClientNativeOfflineShopInventorty(InventoryList, OfflineZoneId)`: the My Orders box.
    Box(pawn::ClientNativeOfflineShopInventortyParams),
    /// `ClientNativeNewOfflineShopItem(NewItem, SlotNumber)`: an entry of the box was taken.
    BoxTaken(pawn::ClientNativeNewOfflineShopItemParams),
    /// `ClientReceiveAuctionMyOrders(MyOrders, AuctionHouseType)`: the own orders of the marketplace.
    Orders(Box<pawn::ClientReceiveAuctionMyOrdersParams>),
    /// `ClientRefreshAuctionHouse()`: the window of the marketplace asks for its list again.
    Refresh,
}

impl StallCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::NotAllowed => pawn::ClientPazarCreationNotAllowedParams::NAME,
            Self::OpenFailed => pawn::PazarKurmaFailedParams::NAME,
            Self::Own(_) => pawn::ClinetPazarItemRecvParams::NAME,
            Self::Shown(_) => pawn::SetPazarPlayerClinetParams::NAME,
            Self::Watched(_) => pawn::PazaraBakiyorParams::NAME,
            Self::ViewEnded => pawn::PazarItemlerBittiSatinAlanParams::NAME,
            Self::Ended => pawn::PazarItemlerBittiParams::NAME,
            Self::Bag(_) => pawn::PazatKurmaInvYenilemeParams::NAME,
            Self::Bought(_) => pawn::ClinetPazarSatinAlNativeSuccesItemParams::NAME,
            Self::BuyFailed(_) => pawn::ClinetPazarSatinAlNativeFailedParams::NAME,
            Self::Taken(_) => pawn::PazarItemCekilldiParams::NAME,
            Self::Preview(..) => pawn::MultiCastPazarPreviewParams::NAME,
            Self::OrdersPreview(..) => lite::UpdatePazarPreviewParams::NAME,
            Self::HiredPreview(..) => hired::MultiCastPazarPreviewParams::NAME,
            Self::Box(_) => pawn::ClientNativeOfflineShopInventortyParams::NAME,
            Self::BoxTaken(_) => pawn::ClientNativeNewOfflineShopItemParams::NAME,
            Self::Orders(_) => pawn::ClientReceiveAuctionMyOrdersParams::NAME,
            Self::Refresh => pawn::ClientRefreshAuctionHouseParams::NAME,
        }
    }
}

/// A refused purchase. That a stall uses the marketplace's codes is `guessed`.
pub fn buy_failed(code: EAuctionHouseErrorCode) -> StallCall {
    StallCall::BuyFailed(pawn::ClinetPazarSatinAlNativeFailedParams {
        error_ne: Some(u8::from(code)),
    })
}

fn pieces(count: u32) -> Result<i32, PlayerError> {
    i32::try_from(count).map_err(|_| PlayerError::OutOfRange("Amount"))
}

/// The line `line` at the place `index` of its list; an empty record where the goods are sold out.
fn info(index: usize, line: Option<&Line>, zone: ServerZone) -> Result<PazarSlotInfo, PlayerError> {
    let slot_number = i32::try_from(index).map_err(|_| PlayerError::OutOfRange("SlotNumber"))?;
    let (price, record) = match line {
        Some(line) => {
            let entry = Entry {
                at: line.at,
                item: &line.item,
                is_stack: line.is_stack,
            };
            let record = ItemSlot {
                amount: pieces(line.left)?,
                ..wire_slot(entry, zone)?
            };
            (line.price, record)
        }
        None => (0, ItemSlot::default()),
    };
    Ok(PazarSlotInfo {
        price: FString::new(&price.to_string()),
        items: slot_info(&ItemSlot {
            slot_number,
            ..record
        }),
    })
}

/// The order `listing` of the marketplace, `line`, at the place `index` of its list. Its serial number is the
/// listing: the client sends the entry back as it got it, and an item's own number is nobody else's business.
///
/// # Errors
/// [`PlayerError::OutOfRange`] when a value does not fit its field.
pub fn listed_info(
    index: usize,
    line: &Line,
    listing: ListingId,
    zone: ServerZone,
) -> Result<PazarSlotInfo, PlayerError> {
    let mut entry = info(index, Some(line), zone)?;
    entry.items.serial_num = listing.0;
    Ok(entry)
}

/// `SetPazarPlayerClinet`: the goods of a stall as a viewer sees them; `is_hired`: of a hired merchant.
///
/// # Errors
/// [`PlayerError::OutOfRange`] when a value does not fit its field.
pub fn shown(
    lines: &[Option<Line>],
    is_hired: bool,
    zone: ServerZone,
) -> Result<StallCall, PlayerError> {
    Ok(StallCall::Shown(pawn::SetPazarPlayerClinetParams {
        target_pazar_itemler: Some(list(lines, zone)?),
        is_offline_pazar: is_hired,
    }))
}

fn list(lines: &[Option<Line>], zone: ServerZone) -> Result<Vec<PazarSlotInfo>, PlayerError> {
    lines
        .iter()
        .enumerate()
        .map(|(index, line)| info(index, line.as_ref(), zone))
        .collect()
}

/// What stands above the stall: the goods still for sale.
///
/// # Errors
/// [`PlayerError::OutOfRange`] when a price does not fit its field.
pub fn preview(lines: &[Option<Line>]) -> Result<Vec<PazarPreview>, PlayerError> {
    lines
        .iter()
        .flatten()
        .map(|line| {
            Ok(PazarPreview {
                item_id: line.item.item.0,
                duration: line.item.duration,
                ruin: runes_of(&line.item.runes),
                gold: i32::try_from(line.price).map_err(|_| PlayerError::OutOfRange("Gold"))?,
            })
        })
        .collect()
}

impl Player {
    /// `ClinetPazarItemRecv`: the own goods.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn stall_own(&self, lines: &[Option<Line>]) -> Result<StallCall, PlayerError> {
        Ok(StallCall::Own(pawn::ClinetPazarItemRecvParams {
            pazar_itemler: Some(list(lines, self.server_zone)?),
        }))
    }

    /// `SetPazarPlayerClinet`: this player's stall as a viewer sees it.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn stall_shown(&self, lines: &[Option<Line>]) -> Result<StallCall, PlayerError> {
        shown(lines, false, self.server_zone)
    }

    /// `PazaraBakiyor`: this player looks at the receiver's stall, or no longer.
    pub fn stall_watched(&self, looks: bool) -> StallCall {
        StallCall::Watched(pawn::PazaraBakiyorParams {
            bakan_kisi: Some(FString::new(&self.name)),
            is_bakiyor: looks,
        })
    }

    /// `PazarItemCekilldi`: this player took `count` pieces of `line` off the receiver's stall.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn stall_taken(&self, line: &Line, count: u32) -> Result<StallCall, PlayerError> {
        Ok(StallCall::Taken(pawn::PazarItemCekilldiParams {
            item_id: Some(line.item.item.0),
            count: Some(pieces(count)?),
            ceken_kisi: Some(FString::new(&self.name)),
        }))
    }

    /// `PazatKurmaInvYenileme`: the bag as it is now, without the goods of `lines`: the official server
    /// takes them out of the bag it shows when a stall opens (`ServerPazarKurNative`'s Blueprint body) and
    /// gives them back when it closes.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn stall_bag(&self, lines: &[Option<Line>]) -> Result<StallCall, PlayerError> {
        let mut shown = Vec::new();
        for item in self.wire_items(Container::Inventory)? {
            let line = lines
                .iter()
                .flatten()
                .find(|line| i32::from(line.at.index()) == item.slot_number);
            let amount = match line {
                Some(line) => item.amount.saturating_sub(pieces(line.left)?),
                None => item.amount,
            };
            if amount > 0 {
                shown.push(slot_info(&ItemSlot { amount, ..item }));
            }
        }
        Ok(StallCall::Bag(pawn::PazatKurmaInvYenilemeParams {
            new_inv: Some(shown),
        }))
    }

    /// `ClinetPazarSatinAlNativeSuccesItem` for a purchase of `count` pieces of the line `line` that
    /// changed `changes`: the first bag slot that took some of them, as it is now. The client's handler
    /// takes `Adet` pieces off the line `slot` of the list it shows (`TargetPazarItemler`, client bytecode
    /// of `ModularPlayerCharacter_C`), so `slot` is the line. `None` when no bag slot changed.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of the item does not fit its field.
    pub fn stall_bought(
        &self,
        changes: &[SlotChange],
        line: usize,
        count: u32,
    ) -> Result<Option<StallCall>, PlayerError> {
        let Some(change) = changes
            .iter()
            .find(|change| change.item.is_some() && change.at.container() == Container::Inventory)
        else {
            return Ok(None);
        };
        let record = self.slot_record(change.at)?;
        Ok(Some(StallCall::Bought(Box::new(
            pawn::ClinetPazarSatinAlNativeSuccesItemParams {
                satina_alinan_item: Some(slot_info(&record)),
                slot: Some(i32::try_from(line).map_err(|_| PlayerError::OutOfRange("slot"))?),
                adet: Some(pieces(count)?),
            },
        ))))
    }

    /// The line after a purchase or a gift in the marketplace. The text and the first three values are those of
    /// the official server half of `NotifyAuctionHouseUser`; the window group is the recorded one: every
    /// official purchase of 2026-12-10 and 2026-12-25 carried group `Item` (2), not the body's 0
    /// (`docs/phase-11/sweep-a-recorded-flows.md`).
    pub fn deal_done_line(&self) -> tcp::WriteLogFromServer {
        tcp::WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: DEAL_DONE_TEXT.into(),
            system_message_type: u8::from(ENativeSystemMessageType::Status),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Item),
        }
    }

    /// The official answer to a purchase in the marketplace that the buyer's gold does not cover: this line
    /// alone, no `ClinetPazarSatinAlNativeFailed` and no refresh (recorded 2026-12-25).
    pub fn balance_short_line(&self) -> tcp::WriteLogFromServer {
        tcp::WriteLogFromServer {
            message_type: EPlayerStateMessageType::ErrorMsg,
            log_text: BALANCE_SHORT_TEXT.into(),
            system_message_type: u8::from(ENativeSystemMessageType::Error),
            reset_pvp: false,
            log_window_type_group: u8::from(ELogWindowTypeGroup::Item),
        }
    }
}
