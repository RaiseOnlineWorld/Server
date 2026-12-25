//! What a payment consists of: the character's side, the owner's change, and the one record both become
//! ([`super`]).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use std::num::NonZeroI64;

use jiff::Timestamp;
use ro_db::clan::{ClanChange, ClanCommitted, ClanRecord, PointSide};
use ro_db::market::{MarketChange, MarketCommitted, MarketRecord};
use ro_db::{
    ClanRepo, EconomyLogEntry, ItemTxnRecord, LoggedCurrency, MarketRepo, PointChange, PointDelta,
    ReasonCode, SocialRepoError,
};
use ro_protocol::enums::EGoldLossType;
use ro_util::{ItemId, ItemSerial};

use super::ticket::Ticket;
use crate::item::{Counterpart, EconomyReason, ItemInstance, Receive};

/// Pieces a character gives, out of its inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Handing {
    /// None.
    Nothing,
    /// `count` pieces of the item `serial`. It changes hands, so it must be tradeable.
    Of {
        /// The item.
        serial: ItemSerial,
        /// Pieces.
        count: u32,
    },
    /// `count` pieces of a kind, the lowest slot first, passing over stacks that may not change hands.
    Kind {
        /// The kind.
        item: ItemId,
        /// Pieces.
        count: u32,
    },
    /// `count` pieces of a kind that are used up: a bound item serves too.
    UsedUp {
        /// The kind.
        item: ItemId,
        /// Pieces.
        count: u32,
    },
    /// `count` pieces of the item `item`, which must still be exactly this one: the owner's change already
    /// says what becomes of a whole stack and of a part. It changes hands, so it must be tradeable.
    Exactly {
        /// The item with everything it holds.
        item: ItemInstance,
        /// Pieces.
        count: u32,
    },
    /// Several different items, each as [`Self::Exactly`], in this order.
    Each(Vec<(ItemInstance, u32)>),
}

/// What a payment does to the character: always one Exchange, applied to the bag after the commit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterSide {
    /// The signed change of carried gold.
    pub gold_delta: i64,
    /// What it gives.
    pub give: Handing,
    /// What it gets.
    pub receive: Vec<Receive>,
    /// Why, for the economy log.
    pub reason: EconomyReason,
    /// The other side, for the economy log.
    pub counterpart: Counterpart,
}

impl CharacterSide {
    /// `amount` gold, above 0, leaves the character.
    pub fn pays(amount: i64, reason: EconomyReason, counterpart: Counterpart) -> Option<Self> {
        let gold_delta = amount.checked_neg().filter(|delta| *delta < 0)?;
        Some(Self {
            gold_delta,
            give: Handing::Nothing,
            receive: Vec::new(),
            reason,
            counterpart,
        })
    }
}

/// Points a character pays: battle points, action points or its account's Rise Cash (Phase 6 Task 12).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PointPrice {
    /// Each value 0 or below.
    pub change: PointChange,
    /// Why, for the economy log: the client's one enum of what a character pays.
    pub reason: EGoldLossType,
    /// The other side, for the economy log.
    pub counterpart: Counterpart,
}

impl PointPrice {
    /// The character's side of the record, with `carried`, what it earned since the last write. `None`
    /// for a reason the log cannot hold.
    pub fn side(self, character: ro_util::CharacterId, carried: PointDelta) -> Option<PointSide> {
        let reason = ReasonCode::new(u16::from(u8::from(self.reason)))?;
        let paid = [
            (LoggedCurrency::Cash, self.change.cash),
            (
                LoggedCurrency::ActionPoints,
                i64::from(self.change.action_points),
            ),
        ];
        let log = paid.into_iter().filter_map(|(currency, delta)| {
            Some(EconomyLogEntry::Currency {
                currency,
                delta: NonZeroI64::new(delta)?,
                reason,
            })
        });
        Some(PointSide {
            character,
            carried,
            change: self.change,
            log: log.collect(),
            counterpart: self.counterpart.log(),
        })
    }
}

/// What changes on the owner's side.
#[derive(Debug, Clone, PartialEq)]
pub enum SocialChange {
    /// Of a clan.
    Clan(ClanChange),
    /// Of the market.
    Market(MarketChange),
}

impl SocialChange {
    /// The record of the change alone, at `at`.
    pub fn alone(self, at: Timestamp) -> SocialRecord {
        self.record(None, at)
    }

    /// The record of the change and the character side `side`, in one.
    pub fn with(self, side: ItemTxnRecord) -> SocialRecord {
        let at = side.occurred_at;
        self.record(Some(side), at)
    }

    /// The record of the change and the points `side` pays; `None` for a service that takes none.
    pub fn with_points(self, side: PointSide, at: Timestamp) -> Option<SocialRecord> {
        match self {
            Self::Clan(change) => Some(SocialRecord::Clan(Box::new(ClanRecord {
                character_side: None,
                points: Some(side),
                change,
                at,
            }))),
            Self::Market(_) => None,
        }
    }

    fn record(self, side: Option<ItemTxnRecord>, at: Timestamp) -> SocialRecord {
        match self {
            Self::Clan(change) => SocialRecord::Clan(Box::new(ClanRecord {
                character_side: side,
                points: None,
                change,
                at,
            })),
            Self::Market(change) => SocialRecord::Market(Box::new(MarketRecord {
                actor: side,
                change,
                at,
            })),
        }
    }
}

/// One database transaction of a social service.
#[derive(Debug, Clone, PartialEq)]
pub enum SocialRecord {
    /// Of a clan.
    Clan(Box<ClanRecord>),
    /// Of the market.
    Market(Box<MarketRecord>),
}

/// What a committed record made.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SocialCommitted {
    /// Of a clan.
    Clan(ClanCommitted),
    /// Of the market.
    Market(MarketCommitted),
    /// Nothing was written: the owner remembers something ([`super::actor::Step::Remember`]).
    Nothing,
}

/// An owner asks an instance for a character's side of a change.
#[derive(Debug)]
pub struct SocialPayment {
    /// What the character gives and gets.
    pub side: CharacterSide,
    /// What changes with it.
    pub change: SocialChange,
    /// Tells the owner the end.
    pub ticket: Ticket,
}

/// An owner asks an instance for points of a character.
#[derive(Debug)]
pub struct PointPayment {
    /// What the character pays.
    pub price: PointPrice,
    /// What changes with it.
    pub change: SocialChange,
    /// Tells the owner the end.
    pub ticket: Ticket,
}

/// A commit under way.
pub type Committing =
    Pin<Box<dyn Future<Output = Result<SocialCommitted, SocialRepoError>> + Send + 'static>>;

/// Where social records are written: by the persistence writer for a record with a character's side, by
/// the owner itself for one without.
pub trait SocialCommit: Send + Sync {
    /// Applies `record` in one database transaction, or nothing of it.
    fn commit(&self, record: SocialRecord) -> Committing;
}

/// The repositories behind [`SocialCommit`].
#[derive(Debug)]
pub struct SocialRepos<C, M> {
    clans: Arc<C>,
    market: Arc<M>,
}

impl<C, M> SocialRepos<C, M> {
    /// The commits of `clans` and `market`.
    pub fn new(clans: Arc<C>, market: Arc<M>) -> Self {
        Self { clans, market }
    }
}

impl<C: ClanRepo + 'static, M: MarketRepo + 'static> SocialCommit for SocialRepos<C, M> {
    fn commit(&self, record: SocialRecord) -> Committing {
        match record {
            SocialRecord::Clan(record) => {
                let clans = Arc::clone(&self.clans);
                Box::pin(async move { clans.commit(&record).await.map(SocialCommitted::Clan) })
            }
            SocialRecord::Market(record) => {
                let market = Arc::clone(&self.market);
                Box::pin(async move { market.commit(&record).await.map(SocialCommitted::Market) })
            }
        }
    }
}

/// A server without social services (tests, tools): every record is refused.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoSocial;

impl SocialCommit for NoSocial {
    fn commit(&self, _record: SocialRecord) -> Committing {
        Box::pin(std::future::ready(Err(SocialRepoError::Conflict(
            "no social service runs here",
        ))))
    }
}
