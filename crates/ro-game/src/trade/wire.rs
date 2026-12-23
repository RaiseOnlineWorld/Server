//! The trade records the server writes (R-PROTO-6): each one a method of the [`Player`] it is sent to, the
//! partner's parts passed in. The order of the records is the instance's (`instance::trade`).

use ro_protocol::enums::ETradeType;
use ro_protocol::facts;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::InventorySlotInfo;
use ro_protocol::ue::ObjectRef;

use super::offer::{Offer, OfferSlot};
use crate::item::wire::slot_info;
use crate::item::{Container, SlotRef};
use crate::player::{ItemSlot, Player, PlayerError};
use crate::server_zone::ServerZone;
use crate::zone::channel_info::fact_u8;

/// `Type` of a refused gold offer, of the receiver's own offer and of the partner's (`udp.trade.side.*`).
pub const SIDE_REFUSED: u8 = fact_u8(facts::UDP_TRADE_SIDE_REFUSED);
/// `Type`: the receiver's own offer or confirmation.
pub const SIDE_OWN: u8 = fact_u8(facts::UDP_TRADE_SIDE_OWN);
/// `Type`: the partner's offer or confirmation (`guessed` for a confirmation).
pub const SIDE_PARTNER: u8 = fact_u8(facts::UDP_TRADE_SIDE_PARTNER);
/// `ExchangeCancelClinetSend.Type` of a request that ended before the window opened.
pub const CANCEL_REQUEST: u8 = fact_u8(facts::UDP_TRADE_CANCEL_REQUEST);

/// A trade record on the player's own pawn.
#[derive(Debug, Clone, PartialEq)]
pub enum TradeCall {
    /// `TradeKabulPencere(TradeAtanPlayer, TradeType)`: the question.
    Asked(pawn::TradeKabulPencereParams),
    /// `ExchangeAgreeTradeClinetSend(…)`: the window opens, or opens again with nothing confirmed.
    Opened(pawn::ExchangeAgreeTradeClinetSendParams),
    /// `ClinetTradeItemSuccesOwner(invItem, TradeItem)`: an own offer slot.
    OwnItem(Box<pawn::ClinetTradeItemSuccesOwnerParams>),
    /// `ClinetTradeItemSuccesTarget(TradeItem)`: an offer slot of the partner.
    PartnerItem(Box<pawn::ClinetTradeItemSuccesTargetParams>),
    /// `ServerTradeItemFailedClinet()`: an item offer refused.
    ItemRefused,
    /// `TradeRecvGoldChangeSuccesClinet(Type, newExchangeGold)`: a gold offer.
    Gold(pawn::TradeRecvGoldChangeSuccesClinetParams),
    /// `ExchangeDecideClinetSend(Type, TradeType)`: a confirmation.
    Decided(pawn::ExchangeDecideClinetSendParams),
    /// `ExchangeCancelClinetSend(Type)`: a request ended.
    Cancelled(pawn::ExchangeCancelClinetSendParams),
    /// `ClinetTradeItemlerVerildi(IsBack, NewInv)`: the open trade ended.
    Ended(Box<pawn::ClinetTradeItemlerVerildiParams>),
    /// `ClinetTradeBaslatilmadi()`: a request was not started.
    NotStarted,
}

impl TradeCall {
    /// The RPC's name, for logs.
    pub fn name(&self) -> &'static str {
        match self {
            Self::Asked(_) => pawn::TradeKabulPencereParams::NAME,
            Self::Opened(_) => pawn::ExchangeAgreeTradeClinetSendParams::NAME,
            Self::OwnItem(_) => pawn::ClinetTradeItemSuccesOwnerParams::NAME,
            Self::PartnerItem(_) => pawn::ClinetTradeItemSuccesTargetParams::NAME,
            Self::ItemRefused => pawn::ServerTradeItemFailedClinetParams::NAME,
            Self::Gold(_) => pawn::TradeRecvGoldChangeSuccesClinetParams::NAME,
            Self::Decided(_) => pawn::ExchangeDecideClinetSendParams::NAME,
            Self::Cancelled(_) => pawn::ExchangeCancelClinetSendParams::NAME,
            Self::Ended(_) => pawn::ClinetTradeItemlerVerildiParams::NAME,
            Self::NotStarted => pawn::ClinetTradeBaslatilmadiParams::NAME,
        }
    }
}

/// An offer slot as the window shows it: the item, its pieces, `SlotNumber` the slot's index.
fn offer_info(
    index: usize,
    slot: &OfferSlot,
    zone: ServerZone,
) -> Result<InventorySlotInfo, PlayerError> {
    let amount = i32::try_from(slot.item.amount).map_err(|_| PlayerError::OutOfRange("Amount"))?;
    let at = SlotRef::new(Container::Inventory, 0).ok_or(PlayerError::OutOfRange("slot"))?;
    let entry = crate::item::Entry {
        at,
        item: &slot.item,
        is_stack: false,
    };
    let record = crate::player::wire_slot(entry, zone)?;
    Ok(slot_info(&ItemSlot {
        amount,
        slot_number: i32::try_from(index).map_err(|_| PlayerError::OutOfRange("SlotNumber"))?,
        ..record
    }))
}

fn gold(amount: i64) -> Result<u64, PlayerError> {
    u64::try_from(amount).map_err(|_| PlayerError::OutOfRange("newExchangeGold"))
}

impl Player {
    /// `TradeKabulPencere`: `asker` (its pawn) asks this player.
    pub fn trade_asked(&self, asker: ObjectRef) -> TradeCall {
        TradeCall::Asked(pawn::TradeKabulPencereParams {
            trade_atan_player: Some(asker),
            trade_type: Some(ETradeType::Normal),
        })
    }

    /// `ExchangeAgreeTradeClinetSend` for this player, whose partner is `partner` (its pawn `pawn`).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn trade_opened(
        &self,
        partner: &Player,
        pawn: ObjectRef,
    ) -> Result<TradeCall, PlayerError> {
        let free = partner.inventory.free_slots(Container::Inventory);
        Ok(TradeCall::Opened(
            pawn::ExchangeAgreeTradeClinetSendParams {
                target_trader: Some(pawn),
                trade_type: Some(ETradeType::Normal),
                target_empty_inventory_slot: Some(
                    i32::try_from(free)
                        .map_err(|_| PlayerError::OutOfRange("TargetEmptyInventorySlot"))?,
                ),
                target_weight: Some(partner.weight.carried),
                target_max_weight: Some(partner.weight.maximum),
                self_verify_rank: Some(
                    u8::try_from(self.verify_rank)
                        .map_err(|_| PlayerError::OutOfRange("SelfVerifyRank"))?,
                ),
                target_verify_rank: Some(
                    u8::try_from(partner.verify_rank)
                        .map_err(|_| PlayerError::OutOfRange("TargetVerifyRank"))?,
                ),
            },
        ))
    }

    /// `ClinetTradeItemSuccesOwner` for the own offer slot `index`, whose pieces came from `from`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn trade_own_item(
        &self,
        from: SlotRef,
        offer: &Offer,
        index: usize,
    ) -> Result<Option<TradeCall>, PlayerError> {
        let Some(slot) = offer.slots().get(index) else {
            return Ok(None);
        };
        // The inventory slot as the client is to show it: what the offer leaves of it.
        let mut record = self.slot_record(from)?;
        let left = record.amount.saturating_sub(
            i32::try_from(offer.pieces_from(from))
                .map_err(|_| PlayerError::OutOfRange("Amount"))?,
        );
        if left <= 0 {
            record = ItemSlot {
                slot_number: i32::from(from.index()),
                ..ItemSlot::default()
            };
        } else {
            record.amount = left;
        }
        Ok(Some(TradeCall::OwnItem(Box::new(
            pawn::ClinetTradeItemSuccesOwnerParams {
                inv_item: Some(slot_info(&record)),
                trade_item: Some(offer_info(index, slot, self.server_zone)?),
            },
        ))))
    }

    /// `ClinetTradeItemSuccesTarget` for the partner's offer slot `index`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn trade_partner_item(
        &self,
        offer: &Offer,
        index: usize,
    ) -> Result<Option<TradeCall>, PlayerError> {
        let Some(slot) = offer.slots().get(index) else {
            return Ok(None);
        };
        Ok(Some(TradeCall::PartnerItem(Box::new(
            pawn::ClinetTradeItemSuccesTargetParams {
                trade_item: Some(offer_info(index, slot, self.server_zone)?),
            },
        ))))
    }

    /// `TradeRecvGoldChangeSuccesClinet` of the side `side` ([`SIDE_OWN`], [`SIDE_PARTNER`]) offering
    /// `amount`, or of a refusal ([`SIDE_REFUSED`] and 0).
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] for a negative amount.
    pub fn trade_gold(&self, side: u8, amount: i64) -> Result<TradeCall, PlayerError> {
        Ok(TradeCall::Gold(
            pawn::TradeRecvGoldChangeSuccesClinetParams {
                type_value: Some(side),
                new_exchange_gold: Some(gold(amount)?),
            },
        ))
    }

    /// `ExchangeDecideClinetSend` of the side `side` ([`SIDE_OWN`], [`SIDE_PARTNER`]).
    pub fn trade_decided(&self, side: u8) -> TradeCall {
        TradeCall::Decided(pawn::ExchangeDecideClinetSendParams {
            type_value: Some(side),
            trade_type: Some(ETradeType::Normal),
        })
    }

    /// `ExchangeCancelClinetSend(why)`.
    pub fn trade_cancelled(&self, why: u8) -> TradeCall {
        TradeCall::Cancelled(pawn::ExchangeCancelClinetSendParams {
            type_value: Some(why),
        })
    }

    /// `ClinetTradeItemlerVerildi(back, the inventory as it is now)`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value of an item does not fit its field.
    pub fn trade_ended(&self, back: bool) -> Result<TradeCall, PlayerError> {
        let items = self
            .wire_items(Container::Inventory)?
            .iter()
            .map(slot_info)
            .collect();
        Ok(TradeCall::Ended(Box::new(
            pawn::ClinetTradeItemlerVerildiParams {
                is_back: back,
                new_inv: Some(items),
            },
        )))
    }
}
