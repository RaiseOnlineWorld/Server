//! Why a shop request was refused (plan Phase 3 Task 23, study S15): one [`ShopRefusal`] variant
//! per cause, each logged at `debug` with its own text, whatever code the client is told (HDKO hid
//! four causes behind one "busy" code). [`ShopRefusal::buying_code`] and
//! [`ShopRefusal::selling_code`] give the client's own codes (`BuyingErrorCode` of `0x145798D70`,
//! `SellingErrorCode` of `0x14579ADA0`), [`ShopRefusal::violation`] what is recorded (R-SEC-3), and
//! [`refused`] the effects of a refusal.

use ro_content::SellingGroupId;
use ro_protocol::enums::{BuyingErrorCode, SellingErrorCode};
use ro_util::ItemId;

use crate::effect::Effect;
use crate::item::{ItemCall, SlotRef, TxnError};
use crate::npc_interaction::InteractionRefusal;
use crate::player::Player;
use crate::unit::PlayerId;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// Why a shop or test-shop request was refused, one variant per cause (study S15). Nothing changed.
/// [`Self::buying_code`] and [`Self::selling_code`] give what the client is told.
#[derive(Debug, Clone, Copy, PartialEq, thiserror::Error)]
pub enum ShopRefusal {
    /// The request holds no line.
    #[error("the request holds no line")]
    EmptyRequest,
    /// More lines than the inventory has slots.
    #[error("{0} lines, more than the inventory has slots")]
    TooManyLines(usize),
    /// A sale names a slot outside the inventory.
    #[error("slot {0} is not an inventory slot")]
    BadSlot(i32),
    /// A sale names a slot twice.
    #[error("slot {0:?} is named twice")]
    DuplicateSlot(SlotRef),
    /// The request's NPC reference names no seeded NPC of the level.
    #[error("the request names no NPC of the level")]
    UnknownNpc,
    /// The NPC is no merchant.
    #[error("an NPC of type {0} sells nothing")]
    NotAMerchant(u8),
    /// The player stands beyond `NpcInteractionRangeCm`.
    #[error("the player is {distance_cm} cm from the NPC, beyond {range_cm} cm")]
    OutOfRange {
        /// The distance in cm.
        distance_cm: f32,
        /// `NpcInteractionRangeCm`.
        range_cm: u32,
    },
    /// The player is busy (a merchant stall, gathering, a pending exchange).
    #[error("the player is busy")]
    Busy,
    /// The player is dead.
    #[error("the player is dead")]
    Dead,
    /// The owner controller's flag (code 111; an input of value 0).
    #[error("the owner controller's flag is set")]
    OwnerControllerBlocked,
    /// The NPC's selling group has no list (or names the test shop).
    #[error("selling group {} has no NPC list", .0.0)]
    WrongList(SellingGroupId),
    /// The item has no row the client can reach, or is no item a slot holds.
    #[error("item {} is unknown", .0.0)]
    UnknownItem(ItemId),
    /// The NPC's list does not offer the item.
    #[error("item {} is not in the NPC's list", .0.0)]
    NotInList(ItemId),
    /// The item's `BuyPrice` is 0 (or below): it has no price.
    #[error("item {} has no price", .0.0)]
    NoPrice(ItemId),
    /// A count outside 1..=9999.
    #[error("count {0} is outside 1..=9999")]
    BadCount(i32),
    /// Several pieces of an item that does not stack.
    #[error("several pieces of item {}, which does not stack", .0.0)]
    NotCountable(ItemId),
    /// A price that the client would form with a 32-bit wrap (R-RUST-3): refused, never copied.
    #[error("a price does not fit 32 bits")]
    Overflow,
    /// The maximum weight would be passed.
    #[error("the maximum weight would be passed")]
    NoWeight,
    /// A purchase whose total is above the carry cap (2,100,000,000).
    #[error("the total price is above the carry cap")]
    OverCap,
    /// The spendable balance does not cover the purchase.
    #[error("not enough gold")]
    NoGold,
    /// No free inventory slot for a line.
    #[error("no free inventory slot")]
    NoFreeSlot,
    /// The slot of a sale holds another item (or none): anti-spoof.
    #[error("slot {0:?} holds another item")]
    SlotHoldsAnotherItem(SlotRef),
    /// The item cannot be sold (its flag, an expiry, kind 255, no price).
    #[error("item {} cannot be sold", .0.0)]
    NotSellable(ItemId),
    /// A test-shop item is never sold (K59).
    #[error("a test-shop item cannot be sold")]
    TestShopItem,
    /// A pending exchange holds the slot.
    #[error("slot {0:?} is locked by a pending exchange")]
    Locked(SlotRef),
    /// The slot holds fewer pieces than the sale names.
    #[error("slot {0:?} holds fewer pieces")]
    NotEnoughPieces(SlotRef),
    /// The gold after a sale would pass the carry cap.
    #[error("the gold after the sale would pass the carry cap")]
    GoldCap,
    /// The test shop is closed (`test_shop_open` = false).
    #[error("the test shop is closed")]
    TestShopClosed,
    /// The test shop's list (1000) does not offer the item.
    #[error("item {} is not in the test shop", .0.0)]
    NotInTestShop(ItemId),
    /// The item core refused the planned exchange for a reason the checks above do not name (a
    /// server fault): code 112, which the shop window has no text for (P9-148).
    #[error("the exchange was refused: {0}")]
    Planner(TxnError),
}

impl From<InteractionRefusal> for ShopRefusal {
    fn from(refusal: InteractionRefusal) -> Self {
        match refusal {
            InteractionRefusal::UnknownNpc => Self::UnknownNpc,
            InteractionRefusal::Dead => Self::Dead,
            InteractionRefusal::Busy => Self::Busy,
            InteractionRefusal::OutOfRange {
                distance_cm,
                range_cm,
            } => Self::OutOfRange {
                distance_cm,
                range_cm,
            },
            InteractionRefusal::WrongFunction { npc_type } => Self::NotAMerchant(npc_type),
        }
    }
}

impl ShopRefusal {
    /// The refusal of the item core's planner: the same causes the checks name, else
    /// [`Self::Planner`].
    pub fn of_planner(error: TxnError) -> Self {
        match error {
            TxnError::NoRoom => Self::NoFreeSlot,
            TxnError::Overweight => Self::NoWeight,
            TxnError::NotEnoughGold => Self::NoGold,
            TxnError::GoldCap => Self::GoldCap,
            TxnError::SlotLocked(at) => Self::Locked(at),
            TxnError::TestShopItem => Self::TestShopItem,
            TxnError::NotEnough(at) => Self::NotEnoughPieces(at),
            TxnError::EmptySlot(at) => Self::SlotHoldsAnotherItem(at),
            TxnError::UnknownItem(item)
            | TxnError::PseudoItem(item)
            | TxnError::UnreachableItem(item) => Self::UnknownItem(item),
            other => Self::Planner(other),
        }
    }

    /// The code `BuyingError` carries for this refusal of a purchase, the client's own
    /// (`BuyingErrorCode`, `0x145798D70`); `None` when the purchase is answered otherwise:
    /// `NpcMesafeError` for [`Self::OutOfRange`], nothing for a request that names no merchant (a
    /// client that follows its view never sends it).
    ///
    /// The shop window shows the text its `ShopError` Select holds at the raw code (P9-148,
    /// `docs/phase-9/re-r3-p9-148-shop-error-text.md`): 1 "can't carry more than 9999", 3 "can't
    /// buy multiple amount", 4 "max weight", 5 "max gold", 6 "not enough gold", 7 "inventory full";
    /// 111 and 112 have no text (the window's default `UnkNow`). A cause of the client's own check
    /// keeps the client's code whatever its text (its check sends 1 for an unknown or unlisted item
    /// too); a cause the check does not know takes the code of the text that names it, else 112
    /// (a server fault: no text names it, and a refused commit of the same Exchange answers 112).
    pub fn buying_code(&self) -> Option<BuyingErrorCode> {
        Some(match self {
            Self::UnknownNpc
            | Self::NotAMerchant(_)
            | Self::OutOfRange { .. }
            | Self::TestShopClosed
            | Self::NotInTestShop(_) => return None,
            Self::Busy | Self::Dead | Self::Locked(_) | Self::Planner(_) => {
                BuyingErrorCode::BuyerBusy
            }
            Self::OwnerControllerBlocked => BuyingErrorCode::OwnerControllerBlocked,
            Self::TooManyLines(_) | Self::NoFreeSlot => BuyingErrorCode::NoFreeSlot,
            Self::NotCountable(_) => BuyingErrorCode::NotCountable,
            Self::NoWeight => BuyingErrorCode::Overweight,
            Self::OverCap | Self::Overflow | Self::GoldCap => BuyingErrorCode::TotalAboveCap,
            Self::NoGold => BuyingErrorCode::NotEnoughGold,
            Self::EmptyRequest
            | Self::BadSlot(_)
            | Self::DuplicateSlot(_)
            | Self::WrongList(_)
            | Self::UnknownItem(_)
            | Self::NotInList(_)
            | Self::NoPrice(_)
            | Self::BadCount(_)
            | Self::SlotHoldsAnotherItem(_)
            | Self::NotSellable(_)
            | Self::TestShopItem
            | Self::NotEnoughPieces(_) => BuyingErrorCode::ItemNotOffered,
        })
    }

    /// The code `SellingError` carries for this refusal of a sale, the client's own
    /// (`SellingErrorCode`, `0x14579ADA0`); `None` when the sale is answered otherwise (as
    /// [`Self::buying_code`]).
    ///
    /// The window's texts (P9-148): 1 "can't carry more than 9999", 2 "not enough amount", 3
    /// "can't buy multiple amount", 4 "Max Gold", 5 "can't sell this item"; 11, 111 and 112 have
    /// none. The rule of [`Self::buying_code`] holds: a server fault answers 112.
    pub fn selling_code(&self) -> Option<SellingErrorCode> {
        Some(match self {
            Self::UnknownNpc
            | Self::NotAMerchant(_)
            | Self::OutOfRange { .. }
            | Self::TestShopClosed
            | Self::NotInTestShop(_) => return None,
            Self::Busy | Self::Dead | Self::Locked(_) | Self::Planner(_) => {
                SellingErrorCode::SellerBusy
            }
            Self::OwnerControllerBlocked => SellingErrorCode::OwnerControllerBlocked,
            Self::SlotHoldsAnotherItem(_) | Self::BadSlot(_) => {
                SellingErrorCode::SlotHoldsAnotherItem
            }
            Self::EmptyRequest | Self::BadCount(_) => SellingErrorCode::BadCount,
            Self::NotEnoughPieces(_) | Self::DuplicateSlot(_) | Self::TooManyLines(_) => {
                SellingErrorCode::NotEnoughPieces
            }
            Self::NotCountable(_) => SellingErrorCode::NotCountable,
            Self::GoldCap | Self::Overflow | Self::OverCap => SellingErrorCode::GoldAboveCap,
            Self::NotSellable(_)
            | Self::TestShopItem
            | Self::UnknownItem(_)
            | Self::NoPrice(_)
            | Self::WrongList(_)
            | Self::NotInList(_)
            | Self::NoWeight
            | Self::NoGold
            | Self::NoFreeSlot => SellingErrorCode::NotSellable,
        })
    }

    /// The violation a refusal records (R-SEC-3): a request a client that follows its own view and
    /// its own checks never sends; `None` for normal play (no gold, no room, busy, out of range, a
    /// race with a pending exchange) and for a server fault (logged at `error` instead).
    pub fn violation(&self) -> Option<(ViolationKind, Severity)> {
        match self {
            Self::EmptyRequest
            | Self::TooManyLines(_)
            | Self::BadSlot(_)
            | Self::DuplicateSlot(_)
            | Self::BadCount(_) => Some((ViolationKind::MalformedPacket, Severity::Medium)),
            Self::UnknownNpc
            | Self::NotAMerchant(_)
            | Self::WrongList(_)
            | Self::UnknownItem(_)
            | Self::NotInList(_)
            | Self::NoPrice(_)
            | Self::NotCountable(_)
            | Self::Overflow
            | Self::SlotHoldsAnotherItem(_)
            | Self::NotSellable(_)
            | Self::TestShopItem
            | Self::TestShopClosed
            | Self::NotInTestShop(_) => Some((ViolationKind::UnexpectedMessage, Severity::Low)),
            Self::OutOfRange { .. }
            | Self::Busy
            | Self::Dead
            | Self::OwnerControllerBlocked
            | Self::NoWeight
            | Self::OverCap
            | Self::NoGold
            | Self::NoFreeSlot
            | Self::Locked(_)
            | Self::NotEnoughPieces(_)
            | Self::GoldCap
            | Self::Planner(_) => None,
        }
    }
}

/// Which request a refusal answers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ShopSide {
    /// `SendServerShopBuying`.
    Buy,
    /// `SendServerShopSelling`.
    Sell,
}

/// The effects of a refused purchase or sale: the `debug` line of its cause, its violation, and
/// the client's answer (module documentation).
pub fn refused(player: &Player, id: PlayerId, side: ShopSide, refusal: ShopRefusal) -> Vec<Effect> {
    let mut out = Vec::new();
    if let ShopRefusal::Planner(error) = refusal {
        tracing::error!(
            character_id = player.character.0,
            side = ?side,
            %error,
            "shop exchange refused by the item core"
        );
    } else {
        tracing::debug!(
            character_id = player.character.0,
            side = ?side,
            %refusal,
            "shop request refused"
        );
    }
    if let Some((kind, severity)) = refusal.violation() {
        out.push(Effect::Violation(Violation {
            kind,
            severity,
            context: ViolationContext {
                character: Some(player.character),
                opcode: None,
                detail: match side {
                    ShopSide::Buy => "shop purchase refused",
                    ShopSide::Sell => "shop sale refused",
                },
            },
        }));
    }
    let call = match (side, &refusal) {
        (_, ShopRefusal::OutOfRange { .. }) => Some(ItemCall::NpcDistanceError),
        (ShopSide::Buy, refusal) => refusal
            .buying_code()
            .map(|code| ItemCall::BuyingError(player.buying_error(code))),
        (ShopSide::Sell, refusal) => refusal
            .selling_code()
            .map(|code| ItemCall::SellingError(player.selling_error(code))),
    };
    if let Some(call) = call {
        out.push(Effect::SendItemRpc { player: id, call });
    }
    out
}
