//! The market repository (Phase 6 Task 3, used by Tasks 15 to 17; `docs/data/tables/market_listing.md`,
//! `market_stall.md`, `market_claim.md`): one step of the market is one [`MarketRecord`], applied in one
//! database transaction.
//!
//! **One acting character.** A record changes the bags and the gold of one character, the one who acts.
//! The other side only ever gets an entry in its My Orders box, so an offline seller needs no lock, no
//! memory and no second instance.
//!
//! **The database moves the goods.** An item on sale lies in container 100 of its seller, an item in the
//! box in container 101 of its owner ([`super::character::MARKET_ESCROW_CONTAINER`],
//! [`super::character::MARKET_CLAIM_CONTAINER`]). The acting side's ops say which stacks of its bags give
//! or take pieces; the repository moves exactly those pieces between the bag and the escrow
//! (`super::pieces`), so no item is made or lost by a record that is wrong. Every amount, price and deposit
//! is read from the row, never taken from the record alone.
//!
//! **Applied once.** A record written twice is refused the second time: a listing's number is drawn by the
//! server and is the primary key; a purchase and a filled order name the slot or stack that takes or gives
//! the goods, with the amount it held; a closed listing and a collected entry are gone. After
//! [`SocialRepoError::OutcomeUnknown`] a record is never tried again: the caller reads the listing
//! ([`MarketRepo::listing`]) and the character's box ([`MarketRepo::claims`]) first, or everything of a
//! character at once ([`MarketRepo::holdings`]), which waits for a record that still runs.
//!
//! **Lock order:** the acting character, its items, the listing or claim, the goods in escrow. Two
//! purchases of one listing wait for each other at the listing.
//!
//! **Many small deliveries.** Goods given to a buy order may join an entry of the same item
//! ([`BoxEntry::Join`]); otherwise a buyer of 1,000 potions delivered one by one would need 1,000 slots.
//!
//! **Economy log.** `gold_delta` and `amount` of a log row are changes of what a character carries, so a
//! step writes rows for the acting side only. A sale's tax is written when the seller takes the money: the
//! price as one row and the tax as another ([`ClaimRow::tax`]); a sale whose tax takes the whole price leaves
//! no entry and writes the two rows at once (P9-430).

mod commit;
mod read;
mod record;
mod rows;

use std::future::Future;

use glam::IVec3;
use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

pub(super) use commit::close_listing;
/// The reasons a record is refused with, for the memory repository, which must give the same.
pub(super) mod refusal {
    pub(in crate::repo) use super::commit::{ended_rows, taken_by_tax};
    pub(in crate::repo) use super::rows::{
        ENDED, LISTED, LISTING_CHANGED, NO_CLAIM, NO_LISTING, NO_SLOT, NO_STALL, NO_STEP,
        NOT_ENDED, OWN_LISTING, STALL_STANDS, WRONG_PLACE,
    };
}
pub(super) use record::moves_pieces_and_gold;
pub use record::{
    BoxEntry, ClaimReason, Destination, Goods, ListingKind, MarketChange, MarketRecord, NewListing,
    Offer, SaleReasons,
};
pub(super) use rows::{free_slot, in_box, insert_claim, insert_item_claim};

use super::character::CharacterItem;
use super::social::SocialRepoError;
use crate::DbError;

/// Why a market record was refused.
pub type MarketError = SocialRepoError;

/// Test support (mutations P9-427-M3, M4): the write that takes `amount` pieces out of listing `listing` as a sale that
/// read `left` pieces, in a transaction of its own. Under the row lock of a real step the purchase check refuses a stale
/// sale first, so only this entry reaches the write's own guard, which must touch nothing and name itself.
#[cfg(feature = "test-support")]
pub async fn lower_for_test(
    pool: &PgPool,
    listing: ListingId,
    left: i32,
    amount: i32,
) -> Result<(), MarketError> {
    let mut tx = pool.begin().await?;
    rows::lower(&mut tx, listing, left, amount).await?;
    tx.commit().await?;
    Ok(())
}

/// `market_listing_id`: drawn by the server like an item serial (K58), 1 ..= 2^63 - 1.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ListingId(pub i64);

/// `market_claim_id`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClaimId(pub i64);

/// A hired merchant (`game.market_stall`).
#[derive(Debug, Clone, PartialEq)]
pub struct StallRow {
    /// Who hired it.
    pub owner: CharacterId,
    /// Where it stands.
    pub zone_id: i32,
    /// The channel of the zone, from 1.
    pub channel: u16,
    /// Whole centimetres.
    pub position: IVec3,
    /// Degrees.
    pub yaw: f32,
    /// Its message.
    pub title: String,
    /// The name of its owner, read with the row and never written.
    pub name: String,
    /// The race of its owner (`game.character.race`), as [`Self::name`].
    pub race: i32,
    /// When it was opened.
    pub opened_at: Timestamp,
    /// When it ends, fixed at the opening.
    pub closes_at: Timestamp,
}

/// Where the figure of a character's marketplace orders stands (`game.market_order_place`): where it made the
/// last of them. The row stays when the orders are gone, and the next order takes it.
#[derive(Debug, Clone, PartialEq)]
pub struct PlaceRow {
    /// Whose orders.
    pub owner: CharacterId,
    /// The zone.
    pub zone_id: i32,
    /// The channel of the zone, from 1.
    pub channel: u16,
    /// Whole centimetres.
    pub position: IVec3,
    /// Degrees.
    pub yaw: f32,
    /// The name of its owner, read with the row and never written.
    pub name: String,
    /// The race of its owner (`game.character.race`), as [`Self::name`].
    pub race: i32,
}

/// A stored listing (`game.market_listing`).
#[derive(Debug, Clone, PartialEq)]
pub struct ListingRow {
    /// Its number.
    pub id: ListingId,
    /// The seller, or the buyer of an order.
    pub owner: CharacterId,
    /// A sale or a buy order.
    pub kind: ListingKind,
    /// It is a line of the owner's hired stall; otherwise an order of the marketplace.
    pub in_stall: bool,
    /// `content.item`.
    pub item_id: i32,
    /// Gold for one piece.
    pub unit_price: i64,
    /// Pieces still open.
    pub amount_left: i32,
    /// The gold a buy order holds.
    pub escrow_gold: i64,
    /// The goods of a sale with their place in container 100; `None` for a buy order.
    pub item: Option<CharacterItem>,
    /// When it was listed.
    pub listed_at: Timestamp,
    /// When it ends.
    pub expires_at: Option<Timestamp>,
}

/// What waits in a box entry.
#[derive(Debug, Clone, PartialEq)]
pub enum ClaimContent {
    /// An item with its place in container 101 (boxed: the row is many times the size of the gold).
    Item(Box<CharacterItem>),
    /// Gold.
    Gold {
        /// What the player gets.
        gold: i64,
        /// The tax a sale already paid (module documentation, economy log).
        tax: i64,
    },
}

/// An entry of the My Orders box (`game.market_claim`).
#[derive(Debug, Clone, PartialEq)]
pub struct ClaimRow {
    /// Its number.
    pub id: ClaimId,
    /// Who may take it.
    pub owner: CharacterId,
    /// Where it came from.
    pub reason: ClaimReason,
    /// What it holds.
    pub content: ClaimContent,
    /// The listing it came from; gone or not.
    pub listing: Option<ListingId>,
    /// What the gold is for, when it is of a sale.
    pub sold: Option<Sold>,
    /// When it arrived.
    pub created_at: Timestamp,
}

/// The goods an entry of gold was paid for: the window of the box shows them, nothing else reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Sold {
    /// `content.item`.
    pub item_id: i32,
    /// Pieces.
    pub amount: i32,
    /// The name of the other side when it was sold.
    pub partner: String,
}

/// Everything the market holds, as the actor loads it at its start.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct MarketRows {
    /// The hired merchants, by owner.
    pub stalls: Vec<StallRow>,
    /// Where the figures of the orders stand, by owner.
    pub places: Vec<PlaceRow>,
    /// The listings, by number.
    pub listings: Vec<ListingRow>,
    /// The box entries, by number.
    pub claims: Vec<ClaimRow>,
    /// Items in the market's containers that no listing and no entry names. Always empty; one is a server
    /// bug and is reported, never moved by itself.
    pub strays: Vec<CharacterItem>,
}

/// The entries a committed step made; the database gives them their numbers.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct MarketCommitted {
    /// The new entry of goods.
    pub goods: Option<ClaimId>,
    /// The new entry of gold.
    pub gold: Option<ClaimId>,
    /// The name of the other side of a sale that made an entry of gold ([`Sold::partner`]).
    pub partner: Option<String>,
    /// The entry of every line of a merchant that ended.
    pub closed: Vec<(ListingId, ClaimId)>,
}

/// Reads the market and applies its records.
pub trait MarketRepo: Send + Sync {
    /// Everything the market holds, read in one snapshot.
    fn load_all(&self) -> impl Future<Output = Result<MarketRows, DbError>> + Send;

    /// One listing; `None` when it is gone.
    fn listing(
        &self,
        id: ListingId,
    ) -> impl Future<Output = Result<Option<ListingRow>, DbError>> + Send;

    /// The box of a character, oldest entry first.
    fn claims(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<ClaimRow>, DbError>> + Send;

    /// The stall, the listings and the box of one character, once no earlier record that changes them
    /// runs any more: after an unknown outcome this is the truth.
    fn holdings(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<MarketRows, DbError>> + Send;

    /// Applies `record` in one database transaction, or nothing of it (module documentation).
    fn commit(
        &self,
        record: &MarketRecord,
    ) -> impl Future<Output = Result<MarketCommitted, MarketError>> + Send;
}

/// The market in Postgres.
#[derive(Debug, Clone)]
pub struct PgMarketRepo {
    pool: PgPool,
}

impl PgMarketRepo {
    /// A repository on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }
}

impl MarketRepo for PgMarketRepo {
    fn load_all(&self) -> impl Future<Output = Result<MarketRows, DbError>> + Send {
        read::load_all(self.pool.clone())
    }

    fn listing(
        &self,
        id: ListingId,
    ) -> impl Future<Output = Result<Option<ListingRow>, DbError>> + Send {
        read::listing(self.pool.clone(), id)
    }

    fn claims(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<ClaimRow>, DbError>> + Send {
        read::claims(self.pool.clone(), character)
    }

    fn holdings(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<MarketRows, DbError>> + Send {
        read::holdings(self.pool.clone(), character)
    }

    fn commit(
        &self,
        record: &MarketRecord,
    ) -> impl Future<Output = Result<MarketCommitted, MarketError>> + Send {
        commit::apply(self.pool.clone(), record.clone())
    }
}
