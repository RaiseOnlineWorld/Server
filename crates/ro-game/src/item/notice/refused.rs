//! The records of a refused transaction ([`TxnNotice::refused`]).

use ro_protocol::TcpMessage;
use ro_protocol::enums::{BuyingErrorCode, SellingErrorCode};

use super::records::line;
use super::service;
use super::{
    CombineRefusal, CrossExchangeCode, ItemCall, Outgoing, ProtectRefusal, RecoverRefusal,
    TxnNotice,
};
use crate::cash_shop::PurchaseRefusal;
use crate::character_service::CharacterService;
use crate::player::{Player, PlayerError};

impl TxnNotice {
    /// The records once the transaction was refused; nothing changed.
    ///
    /// # Errors
    /// [`PlayerError::OutOfRange`] when a value does not fit its field.
    pub fn refused(&self, player: &Player) -> Result<Outgoing, PlayerError> {
        let mut out = Outgoing::default();
        match self {
            Self::Move { .. } => out
                .tcp
                .push(TcpMessage::InventoryRefresh(player.inventory_refresh())),
            Self::Destroy { at, .. } => out
                .calls
                .push(ItemCall::DestroyResult(player.destroy_result(*at, false))),
            Self::Sort => out.calls.push(ItemCall::SortResult(player.sort_result()?)),
            Self::Bought { .. } => out.calls.push(ItemCall::BuyingError(
                player.buying_error(BuyingErrorCode::BuyerBusy),
            )),
            Self::Sold { .. } => out.calls.push(ItemCall::SellingError(
                player.selling_error(SellingErrorCode::SellerBusy),
            )),
            Self::GateCost { cost, .. } => out
                .calls
                .push(ItemCall::GateCostError(player.gate_cost_error(*cost)?)),
            Self::Upgraded(upgrade) => out.calls = player.upgrade_not_ready(upgrade)?,
            Self::BankGold(_) => out
                .calls
                .push(ItemCall::BankGold(player.bank_gold_result(None)?)),
            Self::Traded { .. } => out
                .calls
                .push(ItemCall::Trade(Box::new(player.trade_ended(true)?))),
            Self::Protected(notice) => {
                out.calls.push(ItemCall::Protection(
                    player.protection_refused(i32::from(notice.at.index()), notice.item),
                ));
                let text = service::protect::refusal_text(ProtectRefusal::Unavailable);
                out.tcp.push(line(player, &text, false));
            }
            Self::ChestOpened { chest, .. } => out.calls.push(ItemCall::ChestResult(Box::new(
                crate::loot::chest::exchange_result(
                    crate::loot::chest::ChestResult::BusyOrDead,
                    *chest,
                    None,
                ),
            ))),
            Self::CrossExchanged { swap, .. } => out.calls.push(ItemCall::CrossExchange(
                swap.answer(CrossExchangeCode::Busy),
            )),
            Self::Combined { .. } => {
                let text = service::combine::refusal_text(CombineRefusal::Failed);
                out.tcp.push(line(player, text, false));
            }
            Self::CostumeRune { .. } => {
                out.calls.push(ItemCall::CostumeRuneEnd);
                let text = service::costume_rune::refusal_text(
                    service::costume_rune::CostumeRuneRefusal::Failed,
                );
                out.tcp.push(line(player, text, false));
            }
            Self::Rune(_) => out.tcp.push(TcpMessage::RuneSocketResultFailure(
                player.rune_refused(crate::item::rune::RuneRefusal::NotNow),
            )),
            Self::Awakened { .. } => {
                let text = crate::awake::refusal_text(crate::awake::AwakeRefusal::Busy);
                out.tcp.push(line(player, text, false));
            }
            Self::SkillOpened { .. } => {
                let text =
                    crate::quest::skill::refusal_text(crate::quest::skill::OpenRefusal::Failed);
                out.tcp.push(line(player, text, false));
            }
            Self::SlotTeleport(_) => {
                let text = crate::quest::slot_teleport::SlotRefusal::Failed.text();
                out.tcp.push(line(player, &text, false));
            }
            // Refused at its start or by the database: the line of a refused send (the page has no code for
            // it).
            Self::ShopDelivered(_) => {
                let text = crate::instance::web_shop::refusal_text(PurchaseRefusal::NotCommitted);
                out.tcp.push(line(player, text, false));
            }
            Self::HelperCharged => {
                let text =
                    crate::helper::item::refusal_text(crate::helper::item::UseRefusal::Failed);
                out.tcp.push(line(player, text, false));
            }
            Self::CharacterService(service) => match player.service_refused(service) {
                Some(call) => {
                    out.calls.push(ItemCall::CharacterService(Box::new(call)));
                    if let CharacterService::Nation {
                        account_quests: true,
                        ..
                    } = **service
                    {
                        let text = crate::character_service::records::ACCOUNT_QUESTS;
                        out.tcp.push(line(player, text, false));
                    }
                }
                None => {
                    let text = crate::character_service::records::COUPON_REFUSED;
                    out.tcp.push(line(player, text, false));
                }
            },
            Self::Dismantled(_) => out.calls.push(ItemCall::Craft(Box::new(
                crate::craft::wire::dismantle_result(
                    crate::craft::dismantle::DismantleRefusal::NotRemoved.code(),
                    None,
                ),
            ))),
            Self::Recovered { .. } => {
                let text = service::recovery::refusal_text(RecoverRefusal::Failed);
                out.tcp.push(line(player, text, false));
            }
            // A refused equip, unequip or repair is answered with nothing (R3-02, Task 22).
            // The instance answers a craft ([`crate::craft`]), a sign-in claim ([`crate::daily`]) and a quest
            // ([`crate::quest`]).
            Self::Crafted(_)
            | Self::SignIn
            | Self::Bingo { .. }
            | Self::Quest(_)
            | Self::Gathered(_)
            | Self::Changed
            | Self::Payment { .. }
            | Self::ClanRenamed { .. }
            | Self::StallBought { .. }
            | Self::StallSold { .. }
            | Self::Give { .. }
            | Self::Rob
            | Self::Clear
            | Self::Equip { .. }
            | Self::Unequip { .. }
            | Self::Durability
            | Self::Repaired { .. }
            | Self::PointReset { .. }
            | Self::GmGold { .. }
            | Self::Bag(_)
            | Self::Bank(_)
            | Self::Expired { .. }
            | Self::Registered(_)
            | Self::Looted { .. }
            | Self::PartyGold { .. } => {}
        }
        Ok(out)
    }
}
