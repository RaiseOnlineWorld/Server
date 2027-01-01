//! Why a social request was not carried out.

use ro_db::SocialRepoError;

use crate::item::TxnError;

/// Why a request to a social service was refused. Nothing changed, except after
/// [`Self::OutcomeUnknown`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum SocialRefusal {
    /// The character is in no instance now.
    #[error("the character does not play now")]
    NotPlaying,
    /// The character is on its way to another zone or channel.
    #[error("the character is changing the zone")]
    ChangingZone,
    /// A queue is full, or an earlier request of the character still runs.
    #[error("busy")]
    Busy,
    /// The clan, listing or friendship is being read again after an unknown outcome.
    #[error("the state is being checked")]
    BeingChecked,
    /// The server shuts down.
    #[error("the service is closing")]
    Closing,
    /// The gold does not cover it.
    #[error("not enough gold")]
    NotEnoughGold,
    /// The gold would pass the carry cap.
    #[error("the gold carry cap would be passed")]
    GoldCap,
    /// The bag does not hold the pieces.
    #[error("not enough pieces")]
    NotEnoughItems,
    /// The bag has no room, or the weight would be too high.
    #[error("no room in the bag")]
    NoRoom,
    /// The item may not leave its owner (bound, protected, timed, test shop).
    #[error("the item may not change hands")]
    Untradeable,
    /// The battle points or action points do not cover it.
    #[error("not enough points")]
    NotEnoughPoints,
    /// The account's Rise Cash does not cover it.
    #[error("not enough Rise Cash")]
    NotEnoughCash,
    /// The clan has no free place.
    #[error("the clan is full")]
    ClanFull,
    /// The clan is of the other nation.
    #[error("another nation")]
    OtherNation,
    /// The character does not reach the level or the battle points the clan asks for.
    #[error("the clan asks for more")]
    BelowRequirements,
    /// The clan has as many assistants as it may.
    #[error("the clan has all its assistants")]
    AssistantsFull,
    /// The other character is in a clan already.
    #[error("the other character is in a clan already")]
    TargetHasClan,
    /// The other player is not here.
    #[error("the other player is not here")]
    NotHere,
    /// No living clan has this number.
    #[error("no such clan")]
    NoSuchClan,
    /// The new notice of the day is the one in force.
    #[error("the notice is the same")]
    SameNotice,
    /// The character has asked this clan already.
    #[error("applied already")]
    AppliedAlready,
    /// The leader can neither leave nor be removed.
    #[error("the leader stays")]
    LeaderStays,
    /// The server does not know yet how this is paid.
    #[error("not possible yet")]
    NotYet,
    /// The other character is no member of the clan.
    #[error("no such member")]
    NoMember,
    /// The invitation or application is over, or was never there.
    #[error("no such invitation or application")]
    NoRequest,
    /// The character is invited or has asked already.
    #[error("asked already")]
    AskedAlready,
    /// The clan has an ally.
    #[error("the clan has an ally")]
    HasAlly,
    /// The character is in no clan.
    #[error("not in a clan")]
    NoClan,
    /// The character is in a clan already.
    #[error("in a clan already")]
    HasClan,
    /// The rank does not allow it.
    #[error("the rank does not allow it")]
    NotAllowed,
    /// A name of the wrong length or with letters it may not have.
    #[error("the name is not usable")]
    BadName,
    /// Another one has the name.
    #[error("the name is taken")]
    NameTaken,
    /// The request makes no sense (an amount of 0, a malformed value).
    #[error("the request is not valid")]
    Invalid,
    /// The database does not hold what the service expected; names the check.
    #[error("the database refused it: {0}")]
    Conflict(&'static str),
    /// The database failed before the commit.
    #[error("the database failed")]
    Database,
    /// The change may stand or not. The player is disconnected if its bag was part of it, and loads the
    /// truth next (K145).
    #[error("the outcome is unknown")]
    OutcomeUnknown,
    /// The listing is sold, taken back or over.
    #[error("no such listing")]
    NoListing,
    /// The listing has another price than the one that was seen.
    #[error("the listing has another price")]
    PriceChanged,
    /// The listing holds fewer pieces than asked for.
    #[error("the listing holds fewer pieces")]
    TooFewLeft,
    /// The character's own listing.
    #[error("the character's own listing")]
    OwnListing,
    /// The character has as many open orders as it may have.
    #[error("too many open orders")]
    TooManyOrders,
    /// The same item is on sale for another price already (client text C10).
    #[error("the item has another price already")]
    OtherPrice,
    /// A price of 0 or below, or more gold than all orders may ask for (C9).
    #[error("the price is out of range")]
    PriceLimit,
    /// The My Orders box could not hold the goods.
    #[error("the box has no room")]
    BoxFull,
    /// The entry of the box is gone.
    #[error("no such entry in the box")]
    NoClaim,
    /// The character has a hired merchant already.
    #[error("the character has a merchant already")]
    HasMerchant,
    /// The item is one of those nobody may order.
    #[error("nobody may order this item")]
    NotOrdered,
    /// Orders of the character are still open; the window makes new ones only without.
    #[error("orders of the character are still open")]
    HasOrders,
    /// The marketplace trades only in Dorion, and not on every channel of it.
    #[error("the marketplace does not trade here")]
    NotInDorion,
    /// The level is too low to sell in the marketplace.
    #[error("the level is too low")]
    LevelTooLow,
    /// The character has no merchant.
    #[error("the character has no merchant")]
    NoMerchant,
    /// The balances of the clan do not cover it.
    #[error("the clan's balances do not cover it")]
    ClanTooPoor,
    /// The Warehouse lacks materials.
    #[error("the Warehouse lacks materials")]
    ClanLacksMaterials,
    /// No building needs the item.
    #[error("no building needs the item")]
    NotAMaterial,
    /// The Warehouse has no place for another kind.
    #[error("the Warehouse has no place for another kind")]
    WarehouseFull,
    /// The building is being built already.
    #[error("the building is being built already")]
    BuildingBusy,
    /// The building has its highest level.
    #[error("the building has its highest level")]
    BuildingComplete,
    /// Other buildings must stand first.
    #[error("other buildings must stand first")]
    NeedsBuilding,
    /// The building needs no repair.
    #[error("the building needs no repair")]
    NotDamaged,
    /// The building must be repaired before its bonus is used again.
    #[error("the building must be repaired first")]
    NeedsRepair,
    /// The bonus was used less than a day ago.
    #[error("the bonus cannot be used again yet")]
    BonusWaits,
    /// The clan runs as many activated bonuses as may run at once (RE-2.5, K412; the number `guessed`).
    #[error("the clan runs as many bonuses as it may at once")]
    ActiveBonusLimit,
    /// The Clan Bank takes items only from a clan of grade 3 with Clan Premium.
    #[error("the Clan Bank is closed")]
    BankClosed,
    /// The Clan Bank has no free slot.
    #[error("the Clan Bank is full")]
    BankFull,
    /// Items lie in the Clan Bank.
    #[error("items lie in the Clan Bank")]
    BankNotEmpty,
    /// The treasury of the clan holds gold, which would be lost with it (K273 (4)).
    #[error("the clan's treasury holds gold")]
    TreasuryNotEmpty,
    /// Nobody sells the cape to the clan.
    #[error("no such cape")]
    NoSuchCape,
    /// The clan wears the cape already.
    #[error("the clan wears it already")]
    HasCape,
    /// The grade of the clan is too low.
    #[error("the clan's grade is too low")]
    GradeTooLow,
    /// The other player leads no clan.
    #[error("the other player leads no clan")]
    NotALeader,
    /// The last alliance of one of the clans ended less than 7 days ago.
    #[error("an alliance ended less than 7 days ago")]
    AllyWaits,
    /// The clan has no such ally.
    #[error("no such ally")]
    NoAlly,
    /// A castle war runs: no alliance changes until it ends (Phase 6 T13, B-2).
    #[error("a castle war runs")]
    CastleWarRuns,
    /// Nothing is being built there.
    #[error("nothing is being built there")]
    NothingBuilt,
    /// The speed-up would shorten the construction by more than it may be.
    #[error("the construction cannot be shortened that much")]
    SpeedUpLimit,
    /// The character does not have the Clan Bank open, or no longer.
    #[error("the Clan Bank is not open")]
    BankNotOpen,
    /// Something else lies in that slot of the Clan Bank.
    #[error("the slot of the Clan Bank is taken")]
    BankSlotTaken,
    /// The Clan Bank has not that many coins.
    #[error("the Clan Bank has too few coins")]
    BankTooPoor,
    /// The item is not in the Clan Bank.
    #[error("no such item in the Clan Bank")]
    NoBankItem,
    /// A bought name of the clan does not show yet (K392).
    #[error("a new name of the clan waits")]
    NameWaits,
    /// A character of a member account wears an item (clan nation change, official forum guide).
    #[error("a character of a member account wears an item")]
    NationWorn,
    /// A character of a member account is in another clan (clan nation change, official forum guide).
    #[error("a character of a member account is in another clan")]
    NationOtherClan,
    /// A character of a member account has an accepted quest (clan nation change, guessed).
    #[error("a character of a member account has an accepted quest")]
    NationQuests,
    /// A character of a member account has no counterpart in the other nation.
    #[error("a character of a member account has no counterpart in the other nation")]
    NationNoCounterpart,
    /// The clan holds less of a currency than the member to be removed donated of it (official, F 17977 / F 17971;
    /// K411 (9)).
    #[error("the clan holds less than the member donated")]
    KickUncovered,
    /// The clan takes no applications (its join rule is Decline; RE-2.2, WP-2.4).
    #[error("the clan takes no applications")]
    ClanClosed,
}

impl SocialRefusal {
    /// The line the player reads (our own text, `guessed`).
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotPlaying | Self::ChangingZone => "Not possible while you change the zone.",
            Self::Busy | Self::BeingChecked | Self::Database | Self::Conflict(_) => {
                "Not possible now. Try again in a moment."
            }
            Self::Closing => "The server is shutting down.",
            Self::NotEnoughGold => "You do not have enough gold.",
            Self::GoldCap => "You cannot carry that much gold.",
            Self::NotEnoughItems => "You do not have enough of this item.",
            Self::NoRoom => "Your inventory has no room for it.",
            Self::Untradeable => "This item cannot be given away.",
            Self::NotEnoughPoints => "You do not have enough points.",
            Self::NotEnoughCash => "You do not have enough Rise Cash.",
            Self::ClanFull => "The clan is full.",
            Self::OtherNation => "The clan belongs to the other nation.",
            Self::BelowRequirements => "The clan asks for a higher level or more battle points.",
            Self::AssistantsFull => "The clan has all its assistants.",
            Self::TargetHasClan => "This player is in a clan already.",
            Self::NotHere => "This player is not here.",
            Self::NoSuchClan => "This clan does not exist.",
            Self::SameNotice => {
                "You have entered an announcement that is the same as the active announcement."
            }
            Self::AppliedAlready => "You have asked this clan already.",
            Self::LeaderStays => "Name another leader first, or end the clan.",
            Self::NotYet => "Not possible yet.",
            Self::NoMember => "This player is not in your clan.",
            Self::NoRequest => "This invitation or application is no longer open.",
            Self::AskedAlready => "This player was asked already.",
            Self::HasAlly => "End the alliance of your clan first.",
            Self::NoClan => "You are not in a clan.",
            Self::HasClan => "You are in a clan already.",
            Self::NotAllowed => "Your clan rank does not allow this.",
            Self::BadName => "This name cannot be used.",
            Self::NameTaken => "This name is taken.",
            Self::Invalid => "The request is not valid.",
            Self::OutcomeUnknown => "The result is being checked. Log in again to see it.",
            Self::NoListing => "This item is already sold.",
            Self::PriceChanged => "The price has changed.",
            Self::TooFewLeft => "There are not that many left.",
            Self::OwnListing => "This is your own order.",
            Self::TooManyOrders => "You cannot have more orders.",
            Self::OtherPrice => {
                "You can't have the same items with different prices on your merchant."
            }
            Self::PriceLimit => "You cannot put items for more than 2.100.000.000",
            Self::BoxFull => "First, you need to get the products from the My Orders section.",
            Self::NoClaim => "This is no longer in My Orders.",
            Self::HasMerchant => "You already have a merchant.",
            Self::NoMerchant => "You have no merchant.",
            Self::NotOrdered => "This item cannot be ordered.",
            Self::HasOrders => "First, you need to get the products from the My Orders section.",
            Self::NotInDorion => "You can only trade in the marketplace in Dorion.",
            Self::LevelTooLow => "Your level is too low to sell in the marketplace.",
            Self::ClanTooPoor => "Your clan does not have enough.",
            Self::ClanLacksMaterials => "Your clan lacks materials.",
            Self::NotAMaterial => "No building needs this item.",
            Self::WarehouseFull => "The Warehouse has no place for another material.",
            Self::BuildingBusy => "This building is being built already.",
            Self::BuildingComplete => "This building has its highest level.",
            Self::NeedsBuilding => "Other buildings of your clan must be built first.",
            Self::NotDamaged => "This building needs no repair.",
            Self::NeedsRepair => "Repair the building first.",
            Self::BonusWaits => "This bonus cannot be used again yet.",
            // Our words (guessed): no official text of this refusal is known.
            Self::ActiveBonusLimit => {
                "Your clan cannot have more bonuses active at the same time. Wait until one ends."
            }
            Self::BankClosed => "The Clan Bank needs clan grade 3 and Clan Premium.",
            Self::BankFull => "The Clan Bank is full.",
            Self::BankNotEmpty => "Empty the Clan Bank first.",
            Self::TreasuryNotEmpty => "Spend the gold of your clan first.",
            Self::NoSuchCape => "This cape is not for sale.",
            Self::HasCape => "Your clan wears this cape already.",
            Self::GradeTooLow => "The grade of your clan is too low.",
            Self::NotALeader => "This player does not lead a clan.",
            Self::AllyWaits => "A clan must wait 7 days after an alliance.",
            Self::NoAlly => "Your clan has no such ally.",
            // Our own words: no official text is known (guessed).
            Self::CastleWarRuns => "Alliances cannot change while the castle war runs.",
            Self::NothingBuilt => "Nothing is being built there.",
            Self::SpeedUpLimit => "This construction cannot be shortened that much.",
            Self::BankNotOpen => "Open the Clan Bank first.",
            Self::BankSlotTaken => "This slot of the Clan Bank is taken.",
            Self::BankTooPoor => "The Clan Bank does not have that many coins.",
            Self::NoBankItem => "This item is no longer in the Clan Bank.",
            // The clan's name and nation changes (K391, K392): our words, no official text is known (guessed).
            Self::NameWaits => "The new name of your clan will show soon.",
            Self::NationWorn => {
                "Every character of every member must take off all items, costumes and tools included."
            }
            Self::NationOtherClan => {
                "A character of a member is in another clan. It must leave that clan first."
            }
            Self::NationQuests => "A character of a member has an accepted quest.",
            Self::NationNoCounterpart => {
                "A character of a member cannot be moved to the other nation."
            }
            // Our words (guessed): no official text of these refusals is known.
            Self::KickUncovered => {
                "Your clan must hold at least as much as this member donated before it can be removed."
            }
            Self::ClanClosed => "This clan does not accept applications.",
        }
    }

    /// Whether the owner's memory did not foresee it: its rows are read again.
    pub(super) const fn is_surprise(self) -> bool {
        matches!(self, Self::Conflict(_) | Self::OutcomeUnknown)
    }
}

impl From<&SocialRepoError> for SocialRefusal {
    fn from(error: &SocialRepoError) -> Self {
        match error {
            // What the owner cannot know beforehand is an answer, not a surprise.
            SocialRepoError::Conflict(what) if *what == ro_db::CASH_REFUSED => Self::NotEnoughCash,
            SocialRepoError::Conflict(what) if *what == ro_db::POINTS_REFUSED => {
                Self::NotEnoughPoints
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::CANNOT_JOIN => {
                Self::OtherNation
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::NATION_WORN => {
                Self::NationWorn
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::NATION_OTHER_CLAN => {
                Self::NationOtherClan
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::NATION_QUESTS => {
                Self::NationQuests
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::NATION_NO_COUNTERPART => {
                Self::NationNoCounterpart
            }
            SocialRepoError::Conflict(what) if *what == ro_db::clan::KICK_UNCOVERED => {
                Self::KickUncovered
            }
            SocialRepoError::Conflict(what) => Self::Conflict(what),
            SocialRepoError::NameTaken => Self::NameTaken,
            SocialRepoError::SerialTaken(_) => Self::Busy,
            SocialRepoError::OutcomeUnknown(_) => Self::OutcomeUnknown,
            SocialRepoError::Db(_) => Self::Database,
        }
    }
}

impl From<TxnError> for SocialRefusal {
    fn from(error: TxnError) -> Self {
        match error {
            TxnError::NotEnoughGold => Self::NotEnoughGold,
            TxnError::GoldCap => Self::GoldCap,
            TxnError::NoRoom | TxnError::Overweight => Self::NoRoom,
            TxnError::EmptySlot(_) | TxnError::NotEnough(_) | TxnError::NotEnoughOf(_) => {
                Self::NotEnoughItems
            }
            TxnError::Protected | TxnError::Untradeable | TxnError::TestShopItem => {
                Self::Untradeable
            }
            TxnError::SlotLocked(_) => Self::Busy,
            _ => Self::Invalid,
        }
    }
}
