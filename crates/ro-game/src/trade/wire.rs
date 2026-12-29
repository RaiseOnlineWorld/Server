//! The trade records the server writes (R-PROTO-6): each one a method of the [`Player`] it is sent to, the
//! partner's parts passed in. The order of the records is the instance's (`instance::trade`).

use ro_protocol::enums::{EPlayerClass, ETradeType};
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
/// `ReadyDecideClinetSend.Type` (`udp.trade.ready.*`, [`super::event`]): the receiver's own OK.
pub const READY_OWN_OK: u8 = fact_u8(facts::UDP_TRADE_READY_OWN_OK);
/// `ReadyDecideClinetSend.Type`: the partner's OK.
pub const READY_PARTNER_OK: u8 = fact_u8(facts::UDP_TRADE_READY_PARTNER_OK);
/// `ReadyDecideClinetSend.Type`: the receiver's own Ready.
pub const READY_OWN_READY: u8 = fact_u8(facts::UDP_TRADE_READY_OWN_READY);
/// `ReadyDecideClinetSend.Type`: the partner's Ready.
pub const READY_PARTNER_READY: u8 = fact_u8(facts::UDP_TRADE_READY_PARTNER_READY);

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
    /// `ReadyActivateClinetSend(TradeType)`: both sides of an event window decided, the ready step opens
    /// ([`super::event`]).
    ReadyActivated(pawn::ReadyActivateClinetSendParams),
    /// `ReadyDecideClinetSend(Type, TradeType)`: an OK or a Ready of an event window ([`super::event`]).
    ReadyDecided(pawn::ReadyDecideClinetSendParams),
    /// `ClinetTradeItemlerVerildi(IsBack, NewInv)`: the open trade ended.
    Ended(Box<pawn::ClinetTradeItemlerVerildiParams>),
    /// `ClinetTradeBaslatilmadi()`: a request was not started.
    NotStarted,
    /// `Client_UpdateAcceptedListTarget(…)`: a row of the partner's clan PvP list changed
    /// ([`member_removed`], K403 (1)).
    AcceptedList(Box<pawn::ClientUpdateAcceptedListTargetParams>),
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
            Self::ReadyActivated(_) => pawn::ReadyActivateClinetSendParams::NAME,
            Self::ReadyDecided(_) => pawn::ReadyDecideClinetSendParams::NAME,
            Self::Ended(_) => pawn::ClinetTradeItemlerVerildiParams::NAME,
            Self::NotStarted => pawn::ClinetTradeBaslatilmadiParams::NAME,
            Self::AcceptedList(_) => pawn::ClientUpdateAcceptedListTargetParams::NAME,
        }
    }
}

/// The class the official server names in the removal row of the clan PvP list: the constant 101 of
/// `Server_ClanMemberRemoved`'s body (`docs/phase-9/re-m1-r8-r12-r15.md` R15), which the client only reads
/// as the row's class icon.
pub const REMOVED_ROW_CLASS: EPlayerClass = EPlayerClass::LunaskarWarrior;

/// `Client_UpdateAcceptedListTarget('', 101, 0, RemovedPlayerId, true)`: the member `player_id` leaves the
/// clan PvP list of the partner of a trade window (R15: the official `Server_ClanMemberRemoved` body sends it
/// to the caller's trade target when it has one; the client's `ClanPVP_C` drops the row). Name and level are
/// empty, as officially.
pub fn member_removed(player_id: i32) -> pawn::ClientUpdateAcceptedListTargetParams {
    pawn::ClientUpdateAcceptedListTargetParams {
        player_name: Some(ro_protocol::FString::new("")),
        player_job: Some(REMOVED_ROW_CLASS),
        player_lvl: Some(0),
        player_id: Some(player_id),
        is_removed: true,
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
    /// `TradeKabulPencere`: `asker` (its pawn) asks this player for a trade of `kind`.
    pub fn trade_asked(&self, asker: ObjectRef, kind: ETradeType) -> TradeCall {
        TradeCall::Asked(pawn::TradeKabulPencereParams {
            trade_atan_player: Some(asker),
            trade_type: Some(kind),
        })
    }

    /// `ExchangeAgreeTradeClinetSend` for this player, whose partner is `partner` (its pawn `pawn`), in the
    /// window of `kind`.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn trade_opened(
        &self,
        partner: &Player,
        pawn: ObjectRef,
        kind: ETradeType,
    ) -> Result<TradeCall, PlayerError> {
        let free = partner.inventory.free_slots(Container::Inventory);
        Ok(TradeCall::Opened(
            pawn::ExchangeAgreeTradeClinetSendParams {
                target_trader: Some(pawn),
                trade_type: Some(kind),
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

    /// `ExchangeDecideClinetSend` of the side `side` ([`SIDE_OWN`], [`SIDE_PARTNER`]) in the window of
    /// `kind`.
    pub fn trade_decided(&self, side: u8, kind: ETradeType) -> TradeCall {
        TradeCall::Decided(pawn::ExchangeDecideClinetSendParams {
            type_value: Some(side),
            trade_type: Some(kind),
        })
    }

    /// `ReadyActivateClinetSend(kind)`: both sides of this player's event window gave their OK; the window
    /// hides the OK buttons and shows the Ready boxes ([`super::event`]).
    pub fn trade_ready_activated(&self, kind: ETradeType) -> TradeCall {
        TradeCall::ReadyActivated(pawn::ReadyActivateClinetSendParams {
            trade_type: Some(kind),
        })
    }

    /// `ReadyDecideClinetSend(state, kind)`: the state ([`READY_OWN_OK`], [`READY_PARTNER_OK`],
    /// [`READY_OWN_READY`], [`READY_PARTNER_READY`]) the event window of `kind` is to show.
    pub fn trade_ready_decided(&self, state: u8, kind: ETradeType) -> TradeCall {
        TradeCall::ReadyDecided(pawn::ReadyDecideClinetSendParams {
            type_value: Some(state),
            trade_type: Some(kind),
        })
    }

    /// The confirmation (OK) of the receiver's own side (`own`) or of the partner's in the window of `kind`:
    /// `ExchangeDecideClinetSend` in the player trade, `ReadyDecideClinetSend` in an event window.
    pub fn trade_confirmed(&self, own: bool, kind: ETradeType) -> TradeCall {
        match (super::event::is_event(kind), own) {
            (true, true) => self.trade_ready_decided(READY_OWN_OK, kind),
            (true, false) => self.trade_ready_decided(READY_PARTNER_OK, kind),
            (false, true) => self.trade_decided(SIDE_OWN, kind),
            (false, false) => self.trade_decided(SIDE_PARTNER, kind),
        }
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
