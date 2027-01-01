//! The item repository: one item transaction of a character, applied in one database transaction
//! (spec 11.4, R-ARCH-7; `docs/data/tables/item_instance.md` section 4, `inventory_slot.md`
//! section 3).
//!
//! Every statement is conditional on what the server expects to find, so a stale write changes
//! nothing and is reported as [`ItemRepoError::Conflict`]:
//! - a move, a swap and a durability write name the item's serial and its expected place; a
//!   delete also names the pieces it expects ([`ItemOpRecord::Delete`]), so a sale or a drop is
//!   never priced and logged for pieces the database does not hold;
//! - an amount is written conditional on the amount read ([`ItemOpRecord::SetAmount`]) or relative
//!   to the stored one ([`ItemOpRecord::Decrement`]), never as an absolute value of a stale state;
//! - gold is written relative to the stored balance: a loss never below 0, a gain never above the
//!   carry cap.
//!
//! **At most once.** Gold and [`ItemOpRecord::Decrement`] are relative, so the same transaction
//! applied twice would take or give twice. An error before the commit rolls the whole transaction
//! back ([`ItemRepoError::Db`]: the caller may try it again). An error of the commit itself leaves
//! the outcome unknown, since the connection may have broken after the database committed
//! ([`ItemRepoError::OutcomeUnknown`]): such a transaction is never tried again (Task 15 review
//! C1).
//!
//! **The bank** (Phase 4 Task 8). The slots of container 5 and `game.account.bank_money` belong to the
//! account. A transaction that names them locks the account's row first, so two characters of one
//! account never change the bank at the same time, and each write is conditional on the account as
//! the others are on the character.
//!
//! The economy log rows of the transaction are written in the same database transaction (D-8).
//! Nothing here updates or deletes a log row ([`super::economy_log`]).
//!
//! Inspiration (K138, K40): HDKO `docs/server/PersistenceSystem.md` (the audit row in the change's
//! own transaction); the conditional writes are this project's rule.

use std::future::Future;
use std::num::NonZeroI64;

use jiff::Timestamp;
use ro_util::CharacterId;

use super::character::ItemRune;
use super::economy_log::{EconomyLogEntry, LogCounterpart};
use crate::DbError;
use crate::password::PasswordHash;

pub use super::item_pg::PgItemRepo;

/// A slot of a character's containers or of its account's bank: `game.inventory_slot.container` and
/// `slot_number`. The container says who owns it ([`super::character::BANK_CONTAINER`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Place {
    /// `ELogTimingProcessSourceType`: 2 inventory, 3 equipment, 4 bag, 5 the account's bank.
    pub container: i16,
    /// Index inside the container.
    pub slot_number: i32,
}

/// The `game.item_instance` row of a new item.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NewItemRow {
    /// `item_serial`: 1 ..= 2^63 - 1 (K58).
    pub serial: i64,
    /// `item_id` (`content.item`).
    pub item_id: i32,
    /// Stack count, at least 1.
    pub amount: i32,
    /// What is left of the item's duration.
    pub duration: i32,
    /// `remaining_rental_time` as sent.
    pub remaining_rental_time: i32,
    /// `None` = never expires.
    pub expires_at: Option<Timestamp>,
    /// `ItemFlag` value.
    pub item_flag: i16,
    /// The open test shop gave the item (K59).
    pub is_test_shop_item: bool,
    /// The four rune sockets.
    pub runes: [ItemRune; 4],
}

/// One change of an item transaction.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ItemOpRecord {
    /// Insert the item and its slot: a new item, or an item that exists again with its own serial
    /// (a ground item picked up, D-2). The primary key refuses a serial that exists
    /// ([`ItemRepoError::SerialTaken`]).
    Create {
        /// Where the item goes.
        at: Place,
        /// The item.
        item: NewItemRow,
    },
    /// Remove the slot, then the item, where the item is at `at` and holds `amount` pieces.
    Delete {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The pieces the server read: the delete is refused when the database holds another
        /// amount (Task 15 review I3).
        amount: i32,
    },
    /// Move the item from `from` to the empty slot `to`.
    Move {
        /// The item.
        serial: i64,
        /// Where it is expected.
        from: Place,
        /// Where it goes.
        to: Place,
    },
    /// Two items change places.
    Swap {
        /// The first slot and the item expected there.
        a: (Place, i64),
        /// The second slot and the item expected there.
        b: (Place, i64),
    },
    /// Set the amount of the item at `at` to `to` where it is `from`.
    SetAmount {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The amount the server read.
        from: i32,
        /// The new amount, at least 1.
        to: i32,
    },
    /// Take `by` pieces from the item at `at`; the row is removed when none is left. Refused when
    /// the stored amount is below `by`.
    Decrement {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// Pieces to take, at least 1.
        by: i32,
    },
    /// Set the duration of the item at `at`.
    SetDuration {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The new duration, not negative.
        to: i32,
    },
    /// Set the expiry of the item at `at` (a bag expansion worn by `ServerBagProcess` operation 3
    /// gets `now + Duration` hours, Phase 4 Task 7).
    SetExpiry {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The new expiry; `None` = never expires.
        to: Option<Timestamp>,
    },
    /// Set the flag of the item at `at` to `to` where it is `from` (the item protection, Phase 4
    /// Task 11c), or where it is the bound form of `from` ([`bound_form`]) with an end of the binding: the
    /// server frees such a piece in memory only (K249). The end goes with it.
    SetFlag {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The flag the server read (`ItemFlag`).
        from: i16,
        /// The new flag.
        to: i16,
    },
    /// The single item at `at` becomes another item where it is the item `from` (an upgrade, Phase 4
    /// Task 11b): it keeps its serial, its runes, its expiry, its rental time and its test-shop mark.
    Become {
        /// Where the item is expected.
        at: Place,
        /// The item.
        serial: i64,
        /// The item number the server read.
        from: i32,
        /// The new item number (`content.item`).
        to: i32,
        /// The new duration, not negative.
        duration: i32,
        /// The new flag (`ItemFlag`).
        flag: i16,
    },
}

/// Pieces of one stack a character used in memory (K173 (1): a consumable's use is kept in the
/// player's memory, never written as one job per use), taken relative to the stored amount: the
/// row is removed when none is left, and a stack that is not at `at` or holds fewer pieces is not
/// touched. Written first by an item transaction that carries it ([`ItemTxnRecord::carried`],
/// refused there like [`ItemOpRecord::Decrement`]) or by a character save
/// ([`super::character::CharacterSnapshot::item_decrements`], skipped and logged there).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemDecrement {
    /// Where the item is expected.
    pub at: Place,
    /// `item_serial`.
    pub serial: i64,
    /// Pieces to take, at least 1.
    pub by: i32,
}

impl ItemDecrement {
    /// The decrement as an item transaction's op.
    pub fn op(&self) -> ItemOpRecord {
        ItemOpRecord::Decrement {
            at: self.at,
            serial: self.serial,
            by: self.by,
        }
    }
}

/// The gold change of an item transaction.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct GoldChange {
    /// Signed change of `game.character.gold`.
    pub delta: NonZeroI64,
    /// The most gold a character carries: a gain is refused when the balance would pass it. A
    /// loss is refused only below 0, so a balance stored above the cap can still pay.
    pub cap: i64,
}

/// The awakening an item transaction carries out (Phase 4 Task 27): the owner's awake level goes from
/// `from` to `to`, the experience counter becomes `experience` and `action_points` action points are
/// spent, in the transaction that takes the gold and the items the awakening costs. Refused as a
/// conflict when the stored awake level is not `from` or the stored action points do not cover the
/// cost ([`AWAKE_REFUSED`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AwakeChange {
    /// The awake level the server read.
    pub from: i32,
    /// The new awake level.
    pub to: i32,
    /// The experience counter after the awakening, not negative.
    pub experience: i64,
    /// The action points spent, not negative.
    pub action_points: i32,
}

/// One item transaction of a character, as the repository applies it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ItemTxnRecord {
    /// The owner of every item of the transaction; a slot of the bank belongs to its account.
    pub character: CharacterId,
    /// The owner's consumable uses kept in memory that the transaction carries (K173 (1)): the
    /// pending decrements of the stacks the transaction touches. Applied before `ops`, each as an
    /// [`ItemOpRecord::Decrement`] (the transaction is refused when a stack holds fewer pieces), so
    /// the transaction's own conditions meet the stacks as memory holds them. No log row.
    pub carried: Vec<ItemDecrement>,
    /// The item changes, in order.
    pub ops: Vec<ItemOpRecord>,
    /// The gold change, if any.
    pub gold: Option<GoldChange>,
    /// The change of the gold in the owner's account bank (`game.account.bank_money`), if any
    /// (Phase 4 Task 8): checked like [`Self::gold`], never below 0 and no gain above the cap.
    pub bank_gold: Option<GoldChange>,
    /// The item protection password the transaction creates for the owner's account
    /// (`game.account.seal_password_hash`), if any (Phase 4 Task 11c, K193 (2)): refused as a
    /// conflict when the account has one, never an overwrite.
    pub seal_password: Option<PasswordHash>,
    /// The awakening the transaction carries out, if any (Phase 4 Task 27).
    pub awake: Option<AwakeChange>,
    /// The mount or pet entry the transaction registers for the owner (`game.character_animal`,
    /// Phase 4 Task 13, K202): inserted in the same transaction as the ops that use its item up; its
    /// serial is the item's, so it is never inserted twice.
    pub animal: Option<super::animal::CharacterAnimal>,
    /// The time the player helper gets for the item the transaction uses up
    /// (`game.character_helper`, Phase 4 Task 33, K211): added in the same transaction as the use.
    pub helper: Option<super::helper::HelperCharge>,
    /// What the transaction changes of the owner's unlocked quest skills (`game.character_skill_quest`,
    /// Phase 5 Task 16), with the gold and the items it costs or the change of class that gives them;
    /// refused as a conflict when a skill is unlocked already ([`super::skill_unlock`]).
    pub skill_unlock: Option<super::skill_unlock::SkillUnlockChange>,
    /// The quest the transaction accepts or finishes, if any (Phase 5 Tasks 9b and 11): refused as a
    /// conflict unless the stored row is the one memory knows ([`super::quest_txn`]).
    pub quest: Option<super::quest_txn::QuestWrite>,
    /// The character service or premium coupon the transaction carries out, if any (Phase 4 Task 34).
    pub service: Option<Box<super::service::ServiceChange>>,
    /// The economy log rows of the transaction (D-8): none for a Consume of items or a Rearrange.
    pub log: Vec<EconomyLogEntry>,
    /// The other side of the exchange, written on every log row.
    pub counterpart: Option<LogCounterpart>,
    /// Server time of the transaction (injected clock, R-ARCH-8): `occurred_at` of the log rows.
    pub occurred_at: Timestamp,
    /// The web shop order the transaction delivers (Phase 4 Task 28, K204 (4)), if any.
    pub shop_order: Option<Box<ShopOrderWrite>>,
    /// The items the transaction keeps for a buy-back, or the kept item it gives back (K319,
    /// [`super::recoverable_item`]), if any.
    pub recovery: Option<super::recoverable_item::RecoveryWrite>,
    /// What the transaction writes of the New Year pool of broken items (K412 (3),
    /// [`super::event_broken_item`]), if anything: the item a failed upgrade broke goes in, or a box draws one
    /// (refused as a conflict when another box drew it, [`super::event_broken_item::POOL_ITEM_TAKEN`]).
    pub broken_pool: Option<super::event_broken_item::BrokenPoolWrite>,
    /// The daily sign-in gift the transaction gives (`game.account_sign_in`, Phase 7 Task 27, K217),
    /// if any: refused as a conflict when it is not the account's next one or its day is taken.
    pub sign_in: Option<super::sign_in::SignInClaim>,
    /// The step of the account's bingo card the transaction carries (`game.account_bingo_*`, Phase 7 Task 29), if
    /// any: refused as a conflict when the card is not as the server read it.
    pub bingo: Option<super::bingo::BingoWrite>,
    /// What the transaction writes of a reward (Phase 7 Task 7), if anything.
    pub reward: Option<Box<RewardWrite>>,
}

/// What an item transaction writes of a reward (Phase 7 Task 7, [`super::event_reward`],
/// [`super::pending_reward`]). The items and the gold it gives are the transaction's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RewardWrite {
    /// Waiting lines are delivered: each row once, or the whole transaction is refused ([`REWARD_TAKEN`]).
    Deliver {
        /// `pending_reward_id` of each line, no number twice.
        rows: Vec<i64>,
        /// The action points among them, not negative.
        action_points: i32,
    },
    /// The transaction writes the experience counter as a number that holds these waiting lines already (an
    /// awakening): they are settled with it, as a save would do.
    Settle {
        /// `pending_reward_id` of each line.
        rows: Vec<i64>,
    },
    /// The transaction takes the key of a dungeon, and the character enters the room with it (Phase 7 Task
    /// 10): the room record and the key are one transaction. Refused as a conflict when the room has ended
    /// or the character is in one already ([`ENTRY_REFUSED`]).
    EnterRoom(super::event_room::EnterBatch),
    /// The transaction pays for tickets of a lucky draw (Phase 7 Task 30a). Refused as a conflict when no
    /// ticket is sold any more or the player has too many ([`TICKET_REFUSED`]).
    LuckyTicket(super::lucky_draw::LuckyTicket),
    /// The transaction pays for a spin and gives its prize (Phase 7 Task 28). Refused as a conflict when the limit of
    /// the day is reached ([`SPIN_REFUSED`]).
    Spin(super::spin::SpinCount),
    /// The transaction takes battle points and experience as its price (P9-481; plan Phase 7 Task 7 and its rule
    /// 4), and pays for spins of a wheel when `spin` says so (refused like [`Self::Spin`]). Refused as a conflict
    /// when the stored values do not cover the price ([`PRICE_REFUSED`]).
    Points {
        /// The price.
        price: PricePoints,
        /// The spins it pays for, if it is a spin.
        spin: Option<super::spin::SpinCount>,
    },
}

impl RewardWrite {
    /// The spins the transaction pays for, with whatever price.
    pub fn spin(&self) -> Option<&super::spin::SpinCount> {
        match self {
            Self::Spin(spin) => Some(spin),
            Self::Points { spin, .. } => spin.as_ref(),
            _ => None,
        }
    }
}

/// Battle points and experience an item transaction takes as a price (P9-481). Both are taken relative to
/// the stored values and only when these cover them, so two writers never overwrite each other.
///
/// - **Battle points** are a difference everywhere ([`super::points`]): `carried`, what the character earned
///   since its last write, is written before the price, and memory leaves it out of every later save.
/// - **Experience** is stored as a number by every save: the character's saves leave level and experience
///   out while the price waits and after an unknown outcome ([`super::character::CharacterSnapshot::writes_level_and_experience`]),
///   and a save that writes them goes before the price, so the stored experience is the one memory checked.
///   It is the experience within the level, so a price never lowers the level.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PricePoints {
    /// The unsaved difference of the character's points, written first; `None` = nothing to carry.
    pub carried: Option<super::points::PointDelta>,
    /// Battle points (`loyalty`) taken, 0 or above.
    pub battle_points: i64,
    /// Experience taken, 0 or above.
    pub experience: i64,
}

impl ItemTxnRecord {
    /// Whether an op or a carried use names a place of the server's own
    /// ([`super::character::SERVER_CONTAINERS_FROM`]: goods on sale, the My Orders box). Refused in an
    /// item transaction: only the market's records move items there (Phase 6 Task 3).
    pub(crate) fn touches_server_places(&self) -> bool {
        let server = |at: &Place| at.container >= super::character::SERVER_CONTAINERS_FROM;
        self.carried.iter().any(|carried| server(&carried.at))
            || self.ops.iter().any(|op| match op {
                ItemOpRecord::Create { at, .. }
                | ItemOpRecord::Delete { at, .. }
                | ItemOpRecord::SetAmount { at, .. }
                | ItemOpRecord::Decrement { at, .. }
                | ItemOpRecord::SetDuration { at, .. }
                | ItemOpRecord::SetExpiry { at, .. }
                | ItemOpRecord::SetFlag { at, .. }
                | ItemOpRecord::Become { at, .. } => server(at),
                ItemOpRecord::Move { from, to, .. } => server(from) || server(to),
                ItemOpRecord::Swap { a, b } => server(&a.0) || server(&b.0),
            })
    }
}

/// What a transaction writes of a web shop order (Phase 4 Task 28): its delivery into the game, or
/// its purchase paid with the character's Action Points or gold (fix round 1, K203).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShopOrderWrite {
    /// A waiting order sent into the game.
    Deliver(ShopOrderDelivery),
    /// An order bought with the character's Action Points or gold (the gold is the transaction's
    /// own gold change).
    Purchase(ShopOrderPurchase),
}

/// An order bought with the character's Action Points or gold: the points (never below 0), the
/// stock, and the order row, in the transaction's own database transaction. Its economy rows are in
/// [`ItemTxnRecord::log`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopOrderPurchase {
    /// The account the order is written for (the transaction's character must be one of it).
    pub account: i64,
    /// `cash_shop_product_id`.
    pub product: i32,
    /// The price, above 0.
    pub price: i64,
    /// `CashShopCurrency`.
    pub currency: i16,
    /// The product has a stock.
    pub limited_stock: bool,
    /// The change of the character's Action Points (negative), for an Action Point purchase.
    pub action_points: Option<NonZeroI64>,
    /// The items of a premium's free pieces: each gets an order of its own at price 0.
    pub rewards: Vec<i32>,
}

/// A web shop order the transaction delivers into the game (Phase 4 Task 28, K204 (4)): the order
/// is marked delivered to the transaction's character with a conditional update, so it is
/// delivered once, and the premiums the product gives are written with it. Its items are the
/// transaction's own ops.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShopOrderDelivery {
    /// `cash_shop_order_id`.
    pub order: i64,
    /// The account the order must belong to.
    pub account: i64,
    /// The product the order must name.
    pub product: i32,
    /// The free piece of the premium `product` the order must name; `None` for the product itself.
    pub reward: Option<i32>,
    /// The account's premiums after the delivery, when the product gives premiums.
    pub premiums: Option<super::premium::AccountPremiumSave>,
}

/// The conflict of a delete that found no slot row of the item at the expected place holding the
/// expected pieces (the same answer from Postgres and from memory).
pub(crate) const DELETE_MISSED: &str =
    "the item is not at the expected place or holds another amount";
/// The conflict of an upgrade that found no single item of the expected number at the expected place.
pub(crate) const BECOME_MISSED: &str =
    "the item is not at the expected place or is another item by now";
/// The conflict of a gold change the balance does not allow.
pub(crate) const GOLD_REFUSED: &str =
    "the gold balance would fall below 0 or a gain pass the carry cap";

/// The conflict of a bank gold change the account's balance does not allow.
pub(crate) const BANK_GOLD_REFUSED: &str =
    "the bank's gold would fall below 0 or a gain pass the cap";
/// The conflict of a protection password for an account that has one.
pub(crate) const SEAL_PASSWORD_EXISTS: &str = "the account has an item protection password";
/// The flag a piece whose binding ended (`from`, open or protected) had while it was bound (`ItemFlag`):
/// 5 `BOUND` for 0, 10 `NOT_TRADEMERCHANT` for 6 `NOT_TRADE` (K252 (1)), and their protected forms, 100
/// above; `None` for a flag no binding leads to.
pub(crate) fn bound_form(from: i16) -> Option<i16> {
    match from {
        0 => Some(5),
        6 => Some(10),
        100 => Some(105),
        106 => Some(110),
        _ => None,
    }
}

/// The conflict of a flag change of an item that carries another flag.
pub(crate) const FLAG_MISSED: &str =
    "the item is not at the expected place or carries another flag";
/// The conflict of a delivery of an order that is not this account's, names another product, or
/// was delivered already.
pub const ORDER_NOT_WAITING: &str = "the order is not a waiting order of the account";
/// The conflict of a purchase the character's Action Points do not cover.
pub const ACTION_POINTS_REFUSED: &str = "the character's Action Points would fall below 0";
/// The conflict of a reward that was paid or delivered before.
pub const REWARD_TAKEN: &str = "the reward was paid or delivered before";
/// The conflict of a price in battle points or experience the stored values do not cover (P9-481).
pub const PRICE_REFUSED: &str =
    "the character's battle points or experience do not cover the price";
/// The conflict of a key for a room that cannot be entered (any more).
pub const ENTRY_REFUSED: &str = "the room is not open or the character is in a room";
/// The conflict of a ticket for a lucky draw that is over, or of one too many.
pub const TICKET_REFUSED: &str = "no ticket of the lucky draw is sold or the player has too many";
/// The conflict of a spin beyond the limit of the day.
pub const SPIN_REFUSED: &str = "the daily limit of the spin board is reached";
/// The conflict of action points that would pass what the column holds.
pub const ACTION_POINTS_FULL: &str = "the character's Action Points would pass the maximum";
/// The conflict of an awakening whose awake level is another by now or whose action points do not
/// cover its cost.
pub(crate) const AWAKE_REFUSED: &str =
    "the awake level is another by now or the action points do not cover the cost";
/// The conflict of an item transaction that names a place only the market moves items into and out of.
pub(crate) const SERVER_PLACE: &str = "the place is the market's";
/// The conflict of a transaction of an unknown or deleted character.
pub(crate) const NO_CHARACTER: &str = "no such character";

/// Why an item transaction was not applied: nothing of it was written, except after
/// [`ItemRepoError::OutcomeUnknown`].
#[derive(Debug, thiserror::Error)]
pub enum ItemRepoError {
    /// The database does not hold what the transaction expects (a stale or repeated write, an
    /// occupied slot, too few pieces, gold outside 0 ..= cap); names the check that failed.
    #[error("item transaction conflict: {0}")]
    Conflict(&'static str),
    /// The serial of an inserted item already exists. For a new item the caller draws a new one
    /// (K58); for an item inserted again with its own serial (D-2) it is a dupe attempt.
    #[error("item serial {0} is taken")]
    SerialTaken(i64),
    /// Another living character has the name a service asks for (ignoring case, K68).
    #[error("the character name is taken")]
    NameTaken,
    /// A web shop purchase paid with Action Points or gold finds its product's limited stock used
    /// up (P9-324): memory holds the stock as it was loaded, only the database sees the last piece
    /// go. Nothing was paid or written.
    #[error("the product is sold out")]
    SoldOut,
    /// Another character of the account has an unfinished quest, so the nation stays (K252 (2)).
    #[error("another character of the account has an unfinished quest")]
    AccountQuests,
    /// The commit failed: the database may hold the whole transaction or none of it (the
    /// connection broke after the commit was sent). Never tried again: gold and
    /// [`ItemOpRecord::Decrement`] are relative, so a second run could apply them twice.
    #[error("item transaction commit failed, its outcome is unknown: {0}")]
    OutcomeUnknown(DbError),
    /// The database failed before the commit; nothing of the transaction was written.
    #[error(transparent)]
    Db(#[from] DbError),
}

impl From<sqlx::Error> for ItemRepoError {
    fn from(error: sqlx::Error) -> Self {
        Self::Db(DbError::from(error))
    }
}

/// Applies item transactions.
pub trait ItemRepo: Send + Sync {
    /// Applies `txn` in one database transaction: every change and every log row, or nothing.
    /// Only [`ItemRepoError::OutcomeUnknown`] leaves open which of the two happened.
    fn apply_txn(
        &self,
        txn: &ItemTxnRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send;

    /// Applies both sides of `trade` in one database transaction, or nothing of either
    /// ([`super::trade`], Phase 4 Task 10). A repository that has no trades refuses every one.
    fn apply_trade(
        &self,
        trade: &super::trade::TradeRecord,
    ) -> impl Future<Output = Result<(), ItemRepoError>> + Send {
        let _ = trade;
        std::future::ready(Err(ItemRepoError::Conflict(super::trade::NO_TRADE)))
    }
}
