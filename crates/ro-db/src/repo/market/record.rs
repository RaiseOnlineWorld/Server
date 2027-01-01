//! What a step of the market writes, and which records are none.

use jiff::Timestamp;
use ro_util::CharacterId;

use super::{ClaimId, ListingId, PlaceRow, StallRow};
use crate::repo::item::{ItemOpRecord, ItemTxnRecord};
use crate::repo::pieces;
use crate::repo::trade::writes_what_it_logs;

/// `market_listing.kind`: the two values of the client's `EPazarOpType` that are stored.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ListingKind {
    /// `EPazarOpType::SellPazar`.
    Sale,
    /// `EPazarOpType::BuyPazar`.
    BuyOrder,
}

impl ListingKind {
    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Sale => 2,
            Self::BuyOrder => 3,
        }
    }

    /// The kind with this code.
    pub fn from_code(code: i16) -> Option<Self> {
        [Self::Sale, Self::BuyOrder]
            .into_iter()
            .find(|kind| kind.code() == code)
    }
}

/// `market_claim.reason` (catalog server enum `MarketClaimReason`): for the audit, never sent.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ClaimReason {
    /// Gold of sold goods.
    Sold,
    /// Goods bought in the marketplace or by a buy order.
    Bought,
    /// What a cancelled listing held.
    Cancelled,
    /// What an ended listing held.
    Expired,
    /// Half of the gold a removed clan member donated (K227 (1)).
    ClanRefund,
    /// A prize of a lucky draw round (K409 (9): official, the Auction House inbox).
    LuckyDraw,
    /// What a called-off lucky draw round gives back (K409 (9)).
    LuckyDrawRefund,
    /// An item bought back from the item recovery: it arrives through the Auction House box (official forum
    /// F 31073, 2026-10-29; `crate::RecoveryWrite::Claim`).
    Recovered,
    /// Gold a king sent from the treasury (official F 18550; WP-2.2, K412 (5)).
    KingdomGift,
    /// Castle tax gold the leader of the owner clan took in the castle tax window (P11-104; that it waits in the box
    /// is `guessed`).
    CastleTax,
}

impl ClaimReason {
    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Sold => 1,
            Self::Bought => 2,
            Self::Cancelled => 3,
            Self::Expired => 4,
            Self::ClanRefund => 5,
            Self::LuckyDraw => 6,
            Self::LuckyDrawRefund => 7,
            Self::Recovered => 8,
            Self::KingdomGift => 9,
            Self::CastleTax => 10,
        }
    }

    /// The reason with this code.
    pub fn from_code(code: i16) -> Option<Self> {
        [
            Self::Sold,
            Self::Bought,
            Self::Cancelled,
            Self::Expired,
            Self::ClanRefund,
            Self::LuckyDraw,
            Self::LuckyDrawRefund,
            Self::Recovered,
            Self::KingdomGift,
            Self::CastleTax,
        ]
        .into_iter()
        .find(|reason| reason.code() == code)
    }
}

/// What a new listing offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Offer {
    /// Goods out of the owner's bags.
    Sale {
        /// The serial the goods have on sale: the stack's own when all of it goes, a new one for a part.
        serial: i64,
        /// Their slot in container 100.
        slot: i32,
        /// What is left of their duration in the server's memory. A save writes it later than a sale, so
        /// the row may still hold the uses and the durability of before.
        duration: i32,
        /// The flag the game judged the goods by (P9-604): the stored item must carry it, be unexpired and
        /// not of the test shop, as a buy order's delivery must (P9-437).
        flag: i16,
    },
    /// Gold for goods; the deposit is price times amount.
    BuyOrder,
}

/// A new listing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NewListing {
    /// Its number, drawn by the server.
    pub id: ListingId,
    /// `content.item`.
    pub item_id: i32,
    /// Gold for one piece, above 0.
    pub unit_price: i64,
    /// Pieces, above 0.
    pub amount: i32,
    /// What it offers.
    pub offer: Offer,
    /// When it ends; the end of the stall for a line of one.
    pub expires_at: Option<Timestamp>,
}

impl NewListing {
    /// Price times amount; `None` on overflow.
    pub fn total(&self) -> Option<i64> {
        self.unit_price.checked_mul(i64::from(self.amount))
    }
}

/// Where the goods of a purchase go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Destination {
    /// Into the bags, at a hired merchant: the acting side's ops say into which slots and stacks.
    Bag,
    /// Into the buyer's My Orders box, in the marketplace.
    Box {
        /// The free slot in container 101.
        slot: i32,
        /// The serial there: the listing's own when all of it is bought, a new one for a part.
        serial: i64,
    },
}

/// Where the goods given to a buy order go in its owner's box.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BoxEntry {
    /// A new entry.
    New {
        /// The free slot in container 101.
        slot: i32,
        /// The serial there: the stack's own when all of it is given, a new one for a part.
        serial: i64,
        /// What is left of its duration in the server's memory ([`Offer::Sale`]).
        duration: i32,
    },
    /// An entry of the same item grows, so that many small deliveries do not fill the box.
    Join {
        /// The entry.
        claim: ClaimId,
        /// Its slot in container 101.
        slot: i32,
        /// Its item.
        serial: i64,
        /// The pieces it holds.
        from: i32,
    },
}

/// Goods whose own time has passed, wherever the market holds them.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Goods {
    /// On sale.
    Listing(ListingId),
    /// In a box.
    Claim(ClaimId),
}

/// One step of the market.
#[derive(Debug, Clone, PartialEq)]
pub enum MarketChange {
    /// Goods go on sale or gold into buy orders; with a stall, a hired merchant opens with its lines. The
    /// acting side gives one op per sale, in the order of the lines, and the deposits of the orders.
    List {
        /// The hired merchant the lines lie in.
        stall: Option<StallRow>,
        /// Where the figure of orders of the marketplace stands from now on; never with a stall.
        place: Option<PlaceRow>,
        /// At least one.
        lines: Vec<NewListing>,
    },
    /// The acting side buys out of a sale.
    Buy {
        /// The sale.
        listing: ListingId,
        /// The price the buyer agreed to; another stored one is refused.
        unit_price: i64,
        /// Pieces.
        amount: i32,
        /// What the seller does not get, 0 up to the whole price.
        tax: i64,
        /// Where the goods go.
        to: Destination,
        /// How the seller's log names the sale (P9-430).
        reasons: SaleReasons,
    },
    /// The acting side gives goods to a buy order (one op).
    Fill {
        /// The order.
        listing: ListingId,
        /// The price the seller agreed to.
        unit_price: i64,
        /// Pieces.
        amount: i32,
        /// What the seller does not get.
        tax: i64,
        /// Where the goods go in the box of the order's owner.
        to: BoxEntry,
        /// How the seller's log names the sale (P9-430).
        reasons: SaleReasons,
        /// The flag of the given stack as the game judged it fit for a sale (`ItemFlag`); a stored stack with
        /// another flag is refused (P9-437).
        flag: i16,
    },
    /// A listing ends: what it holds goes to its owner's box. No acting side.
    Close {
        /// The listing.
        listing: ListingId,
        /// Its owner.
        owner: CharacterId,
        /// [`ClaimReason::Cancelled`] or [`ClaimReason::Expired`].
        reason: ClaimReason,
        /// The free slot in container 101 for goods; unused by a buy order.
        slot: i32,
    },
    /// A hired merchant ends with every line that is left. No acting side.
    CloseStall {
        /// Its owner.
        owner: CharacterId,
        /// [`ClaimReason::Cancelled`] or [`ClaimReason::Expired`].
        reason: ClaimReason,
        /// A free slot in container 101 for each line that sells.
        slots: Vec<(ListingId, i32)>,
    },
    /// The acting side takes an entry out of its box, whole.
    Collect {
        /// The entry.
        claim: ClaimId,
    },
    /// Goods whose time has passed are removed with their listing or entry. No acting side.
    ExpireGoods {
        /// Where they are.
        goods: Goods,
        /// The economy reason of the pieces that come back (`ServerEconomyReason::MarketReturned`).
        returned: crate::repo::economy_log::ReasonCode,
        /// The economy reason of their removal
        /// (`EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut`).
        ended: crate::repo::economy_log::ReasonCode,
    },
}

/// The economy reasons of a sale's gold in the seller's log (P9-430). A collected entry logs the price under
/// `sold` and the tax under `tax`; a sale whose tax takes the whole price leaves no entry, so the commit of the
/// sale writes the same two rows at once.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SaleReasons {
    /// The price (`EGoldLossType::Pazar`, as the entry's collection logs it).
    pub sold: crate::repo::economy_log::ReasonCode,
    /// The tax (`ServerEconomyReason::MarketTax`).
    pub tax: crate::repo::economy_log::ReasonCode,
}

/// A step with the side of the character that acts.
#[derive(Debug, Clone, PartialEq)]
pub struct MarketRecord {
    /// The bags and the gold of the acting character: its pending uses, its ops, its gold and its economy
    /// log rows. `None` for a step the server takes by itself.
    pub actor: Option<ItemTxnRecord>,
    /// The step.
    pub change: MarketChange,
    /// Server time (injected clock).
    pub at: Timestamp,
}

/// Price times amount for a valid step.
pub(super) fn total(unit_price: i64, amount: i32) -> Option<i64> {
    (unit_price > 0 && amount > 0)
        .then(|| unit_price.checked_mul(i64::from(amount)))
        .flatten()
}

impl MarketRecord {
    /// Whether it is a step of the market: the acting side is there exactly when the step has one, moves
    /// only pieces and gold, gives and pays what the step names, and logs what it does. What only the
    /// stored rows can say is checked with them.
    pub(crate) fn is_valid(&self) -> bool {
        self.fits().unwrap_or(false)
    }

    fn fits(&self) -> Option<bool> {
        let actor = self.actor.as_ref();
        let gold = actor.and_then(|a| a.gold).map_or(0, |g| g.delta.get());
        let ops = actor.map_or(&[][..], |a| &a.ops[..]);
        let acts = actor.is_some_and(|a| moves_pieces_and_gold(a) && writes_what_it_logs(a));
        Some(match &self.change {
            MarketChange::List {
                stall,
                place,
                lines,
            } => {
                let owner = actor?.character;
                let mut gives = ops.iter();
                let mut deposit = 0i64;
                for line in lines {
                    let total = total(line.unit_price, line.amount)?;
                    match line.offer {
                        Offer::Sale { serial, .. } => {
                            let (stack, pieces) = pieces::taken(owner, gives.next()?)?;
                            let whole = pieces == stack.amount;
                            if pieces != line.amount || whole != (serial == stack.serial) {
                                return Some(false);
                            }
                        }
                        Offer::BuyOrder => deposit = deposit.checked_add(total)?,
                    }
                    if let Some(stall) = stall
                        && line.expires_at != Some(stall.closes_at)
                    {
                        return Some(false);
                    }
                }
                acts && !lines.is_empty()
                    && gives.next().is_none()
                    && gold == deposit.checked_neg()?
                    && stall.as_ref().is_none_or(|stall| stall.owner == owner)
                    && place
                        .as_ref()
                        .is_none_or(|place| place.owner == owner && stall.is_none())
            }
            MarketChange::Buy {
                unit_price,
                amount,
                tax,
                to,
                ..
            } => {
                let total = total(*unit_price, *amount)?;
                let arrives = match to {
                    Destination::Bag => pieces::pieces_received(ops) == Some(*amount),
                    Destination::Box { .. } => ops.is_empty(),
                };
                acts && arrives && gold == total.checked_neg()? && (0..=total).contains(tax)
            }
            MarketChange::Fill {
                unit_price,
                amount,
                tax,
                ..
            } => {
                let total = total(*unit_price, *amount)?;
                let [op] = ops else { return Some(false) };
                let (_, pieces) = pieces::taken(actor?.character, op)?;
                acts && pieces == *amount && gold == 0 && (0..=total).contains(tax)
            }
            MarketChange::Collect { .. } => {
                let item = pieces::pieces_received(ops)?;
                acts && gold >= 0 && (item > 0) != (gold > 0)
            }
            MarketChange::Close { reason, .. } | MarketChange::CloseStall { reason, .. } => {
                actor.is_none() && matches!(reason, ClaimReason::Cancelled | ClaimReason::Expired)
            }
            MarketChange::ExpireGoods { .. } => actor.is_none(),
        })
    }
}

/// Whether an item transaction carries nothing but uses, ops on the character's bags, gold and log rows.
pub(crate) fn moves_pieces_and_gold(txn: &ItemTxnRecord) -> bool {
    let bank = crate::repo::character::BANK_CONTAINER.0;
    txn.bank_gold.is_none()
        && txn.seal_password.is_none()
        && txn.awake.is_none()
        && txn.animal.is_none()
        && txn.helper.is_none()
        && txn.service.is_none()
        && txn.shop_order.is_none()
        && txn.skill_unlock.is_none()
        && txn.quest.is_none()
        && txn.reward.is_none()
        && txn.sign_in.is_none()
        && txn.bingo.is_none()
        && !txn.touches_server_places()
        && txn
            .carried
            .iter()
            .all(|carried| carried.at.container != bank)
        && txn.ops.iter().all(|op| match op {
            ItemOpRecord::Create { at, .. }
            | ItemOpRecord::Delete { at, .. }
            | ItemOpRecord::SetAmount { at, .. } => at.container != bank,
            _ => false,
        })
}
