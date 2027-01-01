//! The stored codes of a clan and an amount of each of its currencies.

/// `clan_member.authority`: the client's `ECLANYETKI`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClanAuthority {
    /// `ECLANYETKI::Leader`.
    Leader,
    /// `ECLANYETKI::Assistant`.
    Assistant,
    /// `ECLANYETKI::Member`.
    Member,
}

impl ClanAuthority {
    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Leader => 0,
            Self::Assistant => 1,
            Self::Member => 2,
        }
    }

    /// The rank with this code.
    pub fn from_code(code: i16) -> Option<Self> {
        [Self::Leader, Self::Assistant, Self::Member]
            .into_iter()
            .find(|rank| rank.code() == code)
    }
}

/// `clan_log.currency_kind` (catalog server enum `ClanCurrency`): what a clan holds.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClanCurrency {
    /// Gold.
    Gold,
    /// Battle points (loyalty, national points).
    BattlePoints,
    /// Rise Cash.
    Cash,
    /// Action points.
    ActionPoints,
    /// The coins of the Clan Bank.
    BankGold,
}

impl ClanCurrency {
    /// Every currency.
    pub const ALL: [Self; 5] = [
        Self::Gold,
        Self::BattlePoints,
        Self::Cash,
        Self::ActionPoints,
        Self::BankGold,
    ];

    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Gold => 1,
            Self::BattlePoints => 2,
            Self::Cash => 3,
            Self::ActionPoints => 4,
            Self::BankGold => 5,
        }
    }

    /// The currency with this code.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|c| c.code() == code)
    }
}

/// An amount of every currency: a clan's balances, a member's donations, a price.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Balances {
    /// Gold.
    pub gold: i64,
    /// Battle points.
    pub battle_points: i64,
    /// Rise Cash.
    pub cash: i64,
    /// Action points.
    pub action_points: i64,
    /// The coins of the Clan Bank: nobody donates them, nothing is paid with them, and they can be taken out.
    pub bank_gold: i64,
}

impl Balances {
    /// `amount` of `currency` alone.
    pub fn of(currency: ClanCurrency, amount: i64) -> Self {
        Self::default().with(currency, amount)
    }

    /// The same with `amount` of `currency`.
    pub fn with(mut self, currency: ClanCurrency, amount: i64) -> Self {
        match currency {
            ClanCurrency::Gold => self.gold = amount,
            ClanCurrency::BattlePoints => self.battle_points = amount,
            ClanCurrency::Cash => self.cash = amount,
            ClanCurrency::ActionPoints => self.action_points = amount,
            ClanCurrency::BankGold => self.bank_gold = amount,
        }
        self
    }

    /// The amount of `currency`.
    pub fn get(&self, currency: ClanCurrency) -> i64 {
        match currency {
            ClanCurrency::Gold => self.gold,
            ClanCurrency::BattlePoints => self.battle_points,
            ClanCurrency::Cash => self.cash,
            ClanCurrency::ActionPoints => self.action_points,
            ClanCurrency::BankGold => self.bank_gold,
        }
    }

    /// Each currency by `change`; `None` on overflow.
    pub(crate) fn map(self, change: impl Fn(ClanCurrency, i64) -> Option<i64>) -> Option<Self> {
        ClanCurrency::ALL
            .into_iter()
            .try_fold(self, |sum, c| Some(sum.with(c, change(c, self.get(c))?)))
    }

    /// Whether it is a price: no amount below 0, and nothing of the Clan Bank.
    pub(crate) fn is_price(&self) -> bool {
        self.bank_gold == 0 && ClanCurrency::ALL.into_iter().all(|c| self.get(c) >= 0)
    }
}

/// `clan_log.event_kind` (catalog server enum `ClanLogEvent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClanLogEvent {
    /// The clan was founded.
    Founded,
    /// A character joined.
    Joined,
    /// A member left.
    Left,
    /// A member was removed.
    Kicked,
    /// A member became an assistant.
    AssistantAppointed,
    /// An assistant became a member.
    AssistantDismissed,
    /// Another member leads.
    LeaderChanged,
    /// The clan has another name.
    Renamed,
    /// A member donated to a balance.
    Donated,
    /// A member donated material.
    MaterialDonated,
    /// A removed member got a part of its donations back.
    Refunded,
    /// The clan bought a cape.
    CapeBought,
    /// A building level was started.
    UpgradeStarted,
    /// A building level was finished.
    UpgradeFinished,
    /// The clan bought Clan Premium.
    PremiumBought,
    /// An alliance began.
    AllianceFormed,
    /// An alliance ended.
    AllianceEnded,
    /// The clan was disbanded.
    Disbanded,
    /// The bonus of a building was activated.
    BonusActivated,
    /// A building was repaired.
    Repaired,
    /// A member put an item into the Clan Bank.
    ItemDeposited,
    /// The leader or an assistant took an item out of the Clan Bank.
    ItemWithdrawn,
    /// The clan bought material in the clan shop.
    MaterialBought,
    /// A member put coins into the Clan Bank.
    CoinsDeposited,
    /// The leader or an assistant took coins out of the Clan Bank.
    CoinsWithdrawn,
    /// A speed-up shortened a construction.
    SpedUp,
    /// The clan moved to the other nation with its members' accounts (K391 (2)).
    NationChanged,
    /// The name bought earlier shows now (K392).
    NameShown,
    /// The leader or an assistant destroyed a material of the Warehouse; nothing comes back (F 17974, WP-2.9).
    MaterialDestroyed,
}

impl ClanLogEvent {
    /// Every event, in the order of its codes from 1.
    pub const ALL: [Self; 29] = [
        Self::Founded,
        Self::Joined,
        Self::Left,
        Self::Kicked,
        Self::AssistantAppointed,
        Self::AssistantDismissed,
        Self::LeaderChanged,
        Self::Renamed,
        Self::Donated,
        Self::MaterialDonated,
        Self::Refunded,
        Self::CapeBought,
        Self::UpgradeStarted,
        Self::UpgradeFinished,
        Self::PremiumBought,
        Self::AllianceFormed,
        Self::AllianceEnded,
        Self::Disbanded,
        Self::BonusActivated,
        Self::Repaired,
        Self::ItemDeposited,
        Self::ItemWithdrawn,
        Self::MaterialBought,
        Self::CoinsDeposited,
        Self::CoinsWithdrawn,
        Self::SpedUp,
        Self::NationChanged,
        Self::NameShown,
        Self::MaterialDestroyed,
    ];

    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Founded => 1,
            Self::Joined => 2,
            Self::Left => 3,
            Self::Kicked => 4,
            Self::AssistantAppointed => 5,
            Self::AssistantDismissed => 6,
            Self::LeaderChanged => 7,
            Self::Renamed => 8,
            Self::Donated => 9,
            Self::MaterialDonated => 10,
            Self::Refunded => 11,
            Self::CapeBought => 12,
            Self::UpgradeStarted => 13,
            Self::UpgradeFinished => 14,
            Self::PremiumBought => 15,
            Self::AllianceFormed => 16,
            Self::AllianceEnded => 17,
            Self::Disbanded => 18,
            Self::BonusActivated => 19,
            Self::Repaired => 20,
            Self::ItemDeposited => 21,
            Self::ItemWithdrawn => 22,
            Self::MaterialBought => 23,
            Self::CoinsDeposited => 24,
            Self::CoinsWithdrawn => 25,
            Self::SpedUp => 26,
            Self::NationChanged => 27,
            Self::NameShown => 28,
            Self::MaterialDestroyed => 29,
        }
    }

    /// The event with this code.
    pub fn from_code(code: i16) -> Option<Self> {
        Self::ALL.into_iter().find(|event| event.code() == code)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, reason = "test code")]
mod tests {
    use super::*;

    /// The value the catalog gives the member `name` of a server enum. This crate does not depend on the
    /// generated enums, so the two lists are compared here.
    fn catalog(name: &str) -> i16 {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../catalog/enums/server/social.toml"
        );
        let text = std::fs::read_to_string(path).unwrap();
        let key = format!("name = \"{name}\", value = ");
        let (_, rest) = text.split_once(&key).unwrap_or_else(|| panic!("{name}"));
        rest.split_once(' ').unwrap().0.parse().unwrap()
    }

    #[test]
    fn the_codes_are_the_catalogs() {
        for event in ClanLogEvent::ALL {
            assert_eq!(event.code(), catalog(&format!("ClanLogEvent::{event:?}")));
            assert_eq!(ClanLogEvent::from_code(event.code()), Some(event));
        }
        for currency in ClanCurrency::ALL {
            let name = format!("ClanCurrency::{currency:?}");
            assert_eq!(currency.code(), catalog(&name));
            assert_eq!(ClanCurrency::from_code(currency.code()), Some(currency));
        }
        for reason in [
            crate::market::ClaimReason::Sold,
            crate::market::ClaimReason::Bought,
            crate::market::ClaimReason::Cancelled,
            crate::market::ClaimReason::Expired,
            crate::market::ClaimReason::ClanRefund,
            crate::market::ClaimReason::LuckyDraw,
            crate::market::ClaimReason::LuckyDrawRefund,
            crate::market::ClaimReason::Recovered,
            crate::market::ClaimReason::KingdomGift,
            crate::market::ClaimReason::CastleTax,
        ] {
            assert_eq!(
                crate::market::ClaimReason::from_code(reason.code()),
                Some(reason)
            );
            let name = format!("MarketClaimReason::{reason:?}");
            assert_eq!(reason.code(), catalog(&name));
        }
        for (name, container) in [
            ("MarketEscrow", crate::MARKET_ESCROW_CONTAINER.0),
            ("MarketClaim", crate::MARKET_CLAIM_CONTAINER.0),
        ] {
            assert_eq!(container, catalog(&format!("ServerContainer::{name}")));
        }
        assert_eq!(ClanLogEvent::from_code(0), None);
        assert_eq!(ClanAuthority::from_code(3), None, "no clan is no rank");
    }
}
