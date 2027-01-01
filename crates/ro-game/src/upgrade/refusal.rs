//! Why an upgrade request was refused: one [`UpgradeRefusal`] variant per cause, each logged at `debug`
//! with its own text, whatever code the client is told ([`UpgradeRefusal::code`], the client's own
//! `EGameUpgradeErrorCodes`). Which code the official server gives for a cause is not in the client:
//! where the code's name does not decide it, the choice is guessed (registered), and it is one whose
//! text all three windows show.

use ro_content::NoUpgrade;
use ro_protocol::enums::{EGameUpgradeErrorCodes, ItemFlag, SpinBoardPriceType};
use ro_util::ItemId;

use crate::item::{SlotRef, TxnError};
use crate::violation::{Severity, ViolationKind};

/// Why an upgrade request was refused. Nothing changed.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum UpgradeRefusal {
    /// The request's `Type` is neither a preview nor an upgrade.
    #[error("type {0} is neither a preview nor an upgrade")]
    UnknownType(u8),
    /// A slot outside the inventory.
    #[error("slot {0} is no inventory slot")]
    BadSlot(u8),
    /// A slot named twice, or beside itself.
    #[error("slot {0:?} is named twice")]
    SlotTwice(SlotRef),
    /// The player is dead.
    #[error("the player is dead")]
    Dead,
    /// The player is busy, or a pending exchange holds a slot.
    #[error("the player is busy")]
    Busy,
    /// A named slot is empty (a race with another change).
    #[error("slot {0:?} is empty")]
    EmptySlot(SlotRef),
    /// The slot holds another item than the client names.
    #[error("slot {0:?} holds another item than the request names")]
    AnotherItem(SlotRef),
    /// The item is protected (K193).
    #[error("item {} is protected", .0.0)]
    Protected(ItemId),
    /// The item's flag forbids an upgrade.
    #[error("the flag {0:?} forbids an upgrade")]
    ForbiddenFlag(ItemFlag),
    /// The item is rented or expires.
    #[error("item {} is rented or expires", .0.0)]
    Timed(ItemId),
    /// The item and the scroll make no upgrade.
    #[error("no upgrade: {0}")]
    NoUpgrade(NoUpgrade),
    /// No scroll is laid in.
    #[error("no scroll is laid in")]
    NoScroll,
    /// A test-shop item laid beside an item that is none (K59).
    #[error("item {} is from the test shop and the item to upgrade is not", .0.0)]
    TestShopPiece(ItemId),
    /// Two items of one role: two scrolls, two boosters.
    #[error("item {} is one too many", .0.0)]
    TooMany(ItemId),
    /// An item that has no part in the upgrade.
    #[error("item {} has no part in the upgrade", .0.0)]
    Foreign(ItemId),
    /// Too few shards.
    #[error("too few pieces of shard {}", .0.0)]
    MissingShards(ItemId),
    /// The accessory upgrade needs a second piece of the same item, the degrade none.
    #[error("the second accessory is missing, is another item or is not wanted")]
    SecondAccessory,
    /// The booster does not work on this item, or adds nothing to its chance.
    #[error("booster {} does not work here", .0.0)]
    Booster(ItemId),
    /// The paid chance is not offered for this item and currency.
    #[error("no extra chance is sold for {0:?} here")]
    PaidChance(SpinBoardPriceType),
    /// The player does not have the battle points or the experience the paid chance costs (P9-481).
    #[error("not enough {0:?} for the extra chance")]
    NoPoints(SpinBoardPriceType),
    /// The price of the paid chance is negative or above the most that can be paid.
    #[error("{0} is no price of the extra chance")]
    BadPrice(i32),
    /// The price of the paid chance does not raise the chance.
    #[error("the price {0} does not raise the chance")]
    UselessPrice(i32),
    /// The recipe list is missing from a relic request.
    #[error("the request names no recipe list")]
    NoRecipeList,
    /// No anvil of the level is within reach of the player, or the request names something else than
    /// an anvil of the level (K197).
    #[error("no anvil of the level is within reach")]
    NoAnvil,
    /// Not enough gold.
    #[error("not enough gold")]
    NoGold,
    /// Fewer than ten free weight units.
    #[error("not enough free weight")]
    NoWeight,
    /// A degrade gives a second piece and the bag has no free slot for it.
    #[error("no free slot for the second piece")]
    NoEmptySlot,
    /// The last attempt was too recent.
    #[error("the last upgrade was too recent")]
    Cooldown,
    /// The player has to solve a captcha first (Phase 8 Task 20).
    #[error("a captcha is open")]
    Captcha,
    /// The item core refused the planned exchange for a reason the checks above do not name (a server
    /// fault).
    #[error("the exchange was refused: {0}")]
    Planner(TxnError),
}

impl UpgradeRefusal {
    /// The code the client is told.
    pub fn code(&self) -> EGameUpgradeErrorCodes {
        use EGameUpgradeErrorCodes as Code;
        match self {
            Self::Dead | Self::Busy => Code::UpgradeTrading,
            Self::NoGold => Code::UpgradeNeedCoins,
            Self::Timed(_) => Code::UpgradeRental,
            Self::NoScroll | Self::NoUpgrade(NoUpgrade::Scroll) => Code::UpgradeScrollFailed,
            // No code of the client names missing points: the booster's (guessed, P9-481).
            Self::Booster(_)
            | Self::PaidChance(_)
            | Self::NoPoints(_)
            | Self::BadPrice(_)
            | Self::UselessPrice(_) => Code::UpgradeBoosterNotUseable,
            Self::Cooldown => Code::UpgradeCoolDown,
            Self::Captcha => Code::UpgradeMacro,
            Self::NoWeight => Code::UpgradeWeightProblem,
            // The code's name; whether the official server checks it is guessed (registered).
            Self::NoEmptySlot => Code::UpgradeEmptySlotNeeded,
            Self::Planner(_) => Code::UpgradeSteady,
            Self::UnknownType(_)
            | Self::BadSlot(_)
            | Self::SlotTwice(_)
            | Self::EmptySlot(_)
            | Self::AnotherItem(_)
            | Self::Protected(_)
            | Self::ForbiddenFlag(_)
            | Self::NoUpgrade(_)
            | Self::TestShopPiece(_)
            | Self::NoAnvil
            | Self::TooMany(_)
            | Self::Foreign(_)
            | Self::MissingShards(_)
            | Self::SecondAccessory
            | Self::NoRecipeList => Code::UpgradeNoMatch,
        }
    }

    /// The violation a refusal records (R-SEC-3): a request a client that follows its own windows never
    /// sends; `None` for normal play and for a race with another change.
    pub fn violation(&self) -> Option<(ViolationKind, Severity)> {
        match self {
            Self::UnknownType(_) | Self::BadSlot(_) | Self::SlotTwice(_) | Self::BadPrice(_) => {
                Some((ViolationKind::MalformedPacket, Severity::Medium))
            }
            Self::Protected(_)
            | Self::ForbiddenFlag(_)
            | Self::Timed(_)
            | Self::PaidChance(SpinBoardPriceType::PriceRiseCash)
            | Self::NoRecipeList => Some((ViolationKind::UnexpectedMessage, Severity::Low)),
            _ => None,
        }
    }
}
