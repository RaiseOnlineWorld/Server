//! `Server_CrossExchange(ChangerAsset, MainItemID, itemslot, ExchangeItemID)` and its answer: a costume of
//! the inventory becomes another one of its group, chosen by the player, for the group's gold
//! (`content.item_cross_exchange`).
//!
//! The new costume keeps what the old one carried (K193 (3)), as the client's window shows it: duration,
//! runes, rental time, expiry and flag. So a timed costume stays timed and a bound one stays bound.
//!
//! | Check, in our order | Code |
//! |---|---|
//! | the player may not act now | 4 busy |
//! | too soon after the last service | 1, with the seconds left |
//! | the slot holds the named item, a single costume (kind 252), the reference names its group, and the chosen item is another one of the group | 2 |
//! | the item is protected | 2 |
//! | the chosen costume is for another race | 5 |
//! | the gold | 10 |

use std::time::{Duration, Instant};

use ro_content::Content;
use ro_protocol::enums::{EGiveItemType, EGoldLossType, EItemDeleteOperationType};
use ro_protocol::facts;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId};

use super::{NotNow, Replacement, admitted, named, names_asset, planned};
use crate::instance::InstancePlayer;
use crate::item::protection::is_protected;
use crate::item::request::{TxnAction, TxnError};
use crate::item::txn::{EconomyReason, ItemTxn};
use crate::player::stats::race_fits;
use crate::zone::channel_info::{fact_i32, fact_u8};

/// The item kind of a costume, which the window's slot takes alone (`WBP_ItemChangeModule`); the bank's
/// fact names the same kind (`udp.bank.timed_item_kind`).
const COSTUME_KIND: i32 = fact_i32(facts::UDP_BANK_TIMED_ITEM_KIND);

/// Why a costume moves and gold is paid (`EGiveItemType::CrossExchange`, `EGoldLossType::CrossExchange`;
/// no deletion kind names the cross exchange, so the general item exchange is taken).
pub const REASON: EconomyReason = EconomyReason::ItemService {
    gain: EGiveItemType::CrossExchange,
    removal: EItemDeleteOperationType::DeleteOperationItemExchange,
    fee: Some(EGoldLossType::CrossExchange),
};

/// `Client_CrossExchangeResult.ResultCode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CrossExchangeCode {
    /// Done.
    Done,
    /// Too soon: the time left.
    TooSoon(Duration),
    /// The player is busy.
    Busy,
    /// The chosen costume is not for this character.
    NotEquipable,
    /// Not enough gold.
    NotEnoughGold,
    /// Anything else; the reason is logged.
    Unsuccessful(&'static str),
}

impl CrossExchangeCode {
    fn code(self) -> u8 {
        fact_u8(match self {
            Self::Done => facts::UDP_CROSS_EXCHANGE_RESULT_DONE,
            Self::TooSoon(_) => facts::UDP_CROSS_EXCHANGE_RESULT_TOO_SOON,
            Self::Busy => facts::UDP_CROSS_EXCHANGE_RESULT_BUSY,
            Self::NotEquipable => facts::UDP_CROSS_EXCHANGE_RESULT_NOT_EQUIPABLE,
            Self::NotEnoughGold => facts::UDP_CROSS_EXCHANGE_RESULT_NOT_ENOUGH_GOLD,
            Self::Unsuccessful(_) => facts::UDP_CROSS_EXCHANGE_RESULT_UNSUCCESSFUL,
        })
    }
}

/// A cross exchange, for its records ([`crate::item::TxnNotice::CrossExchanged`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CrossExchangeNotice {
    /// `itemslot` as sent.
    pub slot: u8,
    /// The costume given.
    pub given: ItemId,
    /// The costume received.
    pub received: ItemId,
    /// The gold paid.
    pub cost: Gold,
}

impl CrossExchangeNotice {
    /// What `params` name; an absent parameter is 0.
    pub fn of(params: &social::ServerCrossExchangeParams) -> Self {
        Self {
            slot: params.itemslot.unwrap_or(0),
            given: ItemId(params.main_item_id.unwrap_or(0)),
            received: ItemId(params.exchange_item_id.unwrap_or(0)),
            cost: Gold(0),
        }
    }

    /// `Client_CrossExchangeResult` with `code`. The window reads the seconds of a wait from the item.
    pub fn answer(&self, code: CrossExchangeCode) -> social::ClientCrossExchangeResultParams {
        let item = match code {
            CrossExchangeCode::TooSoon(left) => {
                let seconds = left.as_millis().div_ceil(1000);
                i32::try_from(seconds).unwrap_or(i32::MAX)
            }
            _ => self.given.0,
        };
        social::ClientCrossExchangeResultParams {
            result_code: Some(code.code()),
            main_item_id: Some(item),
            itemslot: Some(self.slot),
            exchange_item_id: Some(self.received.0),
        }
    }
}

/// The swap `params` ask for (read-only; module documentation).
///
/// # Errors
/// The [`CrossExchangeCode`] of the refusal.
pub fn plan(
    who: &InstancePlayer,
    params: &social::ServerCrossExchangeParams,
    content: &Content,
    now: Instant,
) -> Result<(ItemTxn, CrossExchangeNotice), CrossExchangeCode> {
    use CrossExchangeCode as Code;
    admitted(who, now).map_err(|not_now| match not_now {
        NotNow::Busy => Code::Busy,
        NotNow::TooSoon(left) => Code::TooSoon(left),
    })?;
    let player = &who.player;
    let asked = CrossExchangeNotice::of(params);
    let (at, item) = named(player, i32::from(asked.slot), asked.given)
        .ok_or(Code::Unsuccessful("the slot does not hold the named item"))?;
    let group = content
        .item_services
        .cross_exchange_of(item.item)
        .ok_or(Code::Unsuccessful("the item is in no group"))?;
    if !names_asset(params.changer_asset.as_ref(), &group.asset) {
        return Err(Code::Unsuccessful("the request names another group"));
    }
    let costume = content
        .items
        .get(item.item)
        .is_some_and(|def| def.item.kind == COSTUME_KIND && !def.is_stack());
    if !costume {
        return Err(Code::Unsuccessful("the item is no single costume"));
    }
    if asked.received == item.item || !group.items.contains(&asked.received) {
        return Err(Code::Unsuccessful(
            "the chosen item is no other one of the group",
        ));
    }
    if is_protected(item.flag) {
        return Err(Code::Unsuccessful("the item is protected"));
    }
    let chosen = content
        .items
        .get(asked.received)
        .ok_or(Code::Unsuccessful("the chosen item is not known"))?;
    if !race_fits(player.race, chosen) {
        return Err(Code::NotEquipable);
    }
    let replacement = Replacement {
        at,
        item: asked.received,
        flag: item.flag,
        price: group.price,
        reason: REASON,
        runes: None,
        used_up: None,
    };
    let notice = CrossExchangeNotice {
        cost: group.price,
        ..asked
    };
    planned(player, content, TxnAction::Replace(replacement))
        .map(|txn| (txn, notice))
        .map_err(|error| match error {
            TxnError::NotEnoughGold => Code::NotEnoughGold,
            TxnError::SlotLocked(_) => Code::Busy,
            error => {
                tracing::error!(
                    character_id = player.character.0,
                    %error,
                    "cross exchange refused by the item core"
                );
                Code::Unsuccessful("the planner refused the exchange")
            }
        })
}
