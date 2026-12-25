//! The stall a player stands behind (Phase 6 Task 16a; `docs/phase-6/re-market.md`): "Your character stands
//! by your stall, you can't do anything else" (client text).
//!
//! **Not the market.** Its goods stay in the owner's bag, held like the offers of a trade
//! ([`crate::item::Inventory::is_offered`]): nothing else moves, uses, sells or lists them. A purchase is
//! the two-sided Exchange of a trade, with buyer and seller in one instance and one database transaction,
//! and without tax (`guessed`: client text C8 names a tax for the hired merchant only). The hired merchant and
//! the orders of the marketplace, whose goods and gold lie in the market's escrow, are the market's
//! ([`crate::social::market`]); the instance stands them in the world and asks for them
//! (`instance::market_desk`).
//!
//! **What a buyer pays** is what the window showed: `ServerPazarSatinAlNative` names a line and pieces and
//! no price, so a purchase counts only while the buyer views this very stall and once its client has
//! received the last list sent to it. The prices of an open stall never change; closing it ends every view.
//!
//! **Lines keep their place.** A sold-out line stays in the list as an empty record, so the number a buyer
//! sends means the same line however the client counts (`slot` as the place in the list and as
//! `Items.SlotNumber`, which are equal here).
//!
//! The parts: what may stand in a stall ([`lines_of`], [`orders_of`]), the records ([`wire`]), the actor of a
//! merchant ([`merchant`]), the window of the box ([`my_orders`]), the marketplace ([`marketplace`]); the
//! instance keeps the stalls and sells (`instance::stall`).

pub mod marketplace;
pub mod merchant;
pub mod my_orders;
pub mod wire;

use ro_content::{ItemDef, ItemTable};
use ro_db::market::ListingId;
use ro_protocol::structs::PazarSlotInfo;
use ro_protocol::ue::ObjectRef;
use ro_util::{ItemId, ItemSerial};

use self::marketplace::MarketDeal;
use crate::item::{Container, Inventory, ItemInstance, SlotRef};
use crate::social::market::{MarketRules, may_not_be_sold};

/// How far a stall stands from every other one and from every other character, in cm: 3 m (PN 4.3.0; the
/// distance to characters from client text C11, its number `guessed`).
pub const SPACING_CM: f32 = 300.0;
/// How far its owner may be from the place where the stall was opened before it closes, in cm (`guessed`:
/// the client does not let the owner walk; this catches a push, a fall, a placement by the server).
pub const STEP_CM: f32 = 100.0;
/// The buyers that wait at one stall while a sale is written; more are refused.
pub const WAITING_MAX: usize = 16;
/// The most lines of one request to order goods; the client's window has 16 places.
pub const BUY_LINES_MAX: usize = 16;

/// A stall request of a client (the pawn's RPCs), decoded. An absent parameter is 0.
#[derive(Debug, Clone, PartialEq)]
pub enum StallRpc {
    /// `AskServerIfPazarCreationAllowed()`.
    MayOpen,
    /// `ServerPazarKurNativeV2(IsOffline, newPazarItemler)`: a stall, or a hired merchant. Also
    /// `ServerPazarKurNative` with `IsOffline`.
    Open {
        /// A hired merchant is asked for.
        hired: bool,
        /// The goods with their prices.
        goods: Vec<PazarSlotInfo>,
    },
    /// `ServerGetPazarItem()`: the own goods.
    Own,
    /// `GetPazarPlayerServer(TargetPazarPlayer)`: look at a stall.
    View {
        /// The pawn of its owner.
        owner: Option<ObjectRef>,
    },
    /// `CloseMerhantBakan()`: stop looking.
    StopViewing,
    /// `CloseMerhantKuran()`: close the own stall.
    Close,
    /// `ServerPazarSatinAlNative(slot, Adet)`: buy from the stall looked at.
    Buy {
        /// The line as sent.
        line: i32,
        /// The pieces as sent.
        count: i32,
    },
    /// `GetPazarOflineServer(TargetPazarPlayer)`: look at a hired merchant.
    ViewHired {
        /// Its actor.
        merchant: Option<ObjectRef>,
    },
    /// `ServerPazarKurNative(false, newPazarItemler)`: sell goods in the marketplace. That this one of the two
    /// calls with the same fields is the marketplace's is `guessed` ([`Self::set_up`]).
    Offer {
        /// The goods with their prices.
        goods: Vec<PazarSlotInfo>,
    },
    /// `ServerBuyPazarKurNative(newPazarItemler)`: order goods in the marketplace.
    Order {
        /// The goods asked for with their prices.
        goods: Vec<PazarSlotInfo>,
    },
    /// `AuctionHouse_Buy_Items(SellerId, Adet, ItemToBuy)` and `AuctionHouse_Give_Items(RequesterId, Adet,
    /// ItemToSell)`.
    Deal(MarketDeal),
    /// `AuctionHouse_Remove_Items(RemovedItem)` and `AuctionHouse_Remove_BuyPazar_Items(RemovedItem)`: take an
    /// own order back. The market knows which kind it is.
    TakeBack {
        /// The order, which the entry carries as its serial number.
        listing: ListingId,
    },
    /// `ServerGetAuctionMyOrders(CheckForAutoRemove)`: the own open orders. Ended ones leave by themselves
    /// here, so the parameter changes nothing.
    MyOrders,
    /// `ServerOflinePazarClose()` on the `SocialSystemComponent`: send the hired merchant away.
    Dismiss,
    /// `ServerGetofflineinventory()`: the My Orders box.
    Box,
    /// `ServerGetOfflineInventorySlotItem(NPC, itemslot, ItemId, Amount, isActionHouse)`: take an entry.
    TakeFromBox {
        /// The NPC whose window it is.
        npc: Option<ObjectRef>,
        /// The place in the list last sent.
        place: i32,
        /// The item the client saw there.
        item: i32,
        /// The pieces the client saw there.
        amount: i32,
        /// Out of the marketplace's window, which needs no NPC.
        is_marketplace: bool,
    },
}

impl StallRpc {
    /// What one of the two calls with the fields `(IsOffline, newPazarItemler)` asks for. The client decides
    /// natively which of them it sends; until that is read (`docs/phase-6/re-market.md`, open questions),
    /// `ServerPazarKurNativeV2`, which was seen for a stall, is the stall's, and the other one the
    /// marketplace's (`guessed`). This is the only place that knows.
    pub fn set_up(is_v2: bool, hired: bool, goods: Vec<PazarSlotInfo>) -> Self {
        if is_v2 || hired {
            Self::Open { hired, goods }
        } else {
            Self::Offer { goods }
        }
    }
}

/// One line of a stall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Line {
    /// Where the goods lie in the owner's inventory; the whole slot is held.
    pub at: SlotRef,
    /// The stack as it was when the stall opened; what identifies it is its serial.
    pub item: ItemInstance,
    /// The item's kind stacks.
    pub is_stack: bool,
    /// Pieces still for sale.
    pub left: u32,
    /// Gold for one piece.
    pub price: i64,
}

/// Why a list of goods is no stall.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum StallRefusal {
    /// No goods.
    #[error("no goods")]
    Empty,
    /// A price that is no number above 0.
    #[error("not a price")]
    Price,
    /// More gold than a stall may ask for (client text C9).
    #[error("the prices pass the limit")]
    TooDear,
    /// One item for two prices (C10).
    #[error("one item for two prices")]
    OtherPrice,
    /// Goods the bag does not hold, or fewer pieces of them.
    #[error("the goods are not in the bag")]
    NotHeld,
    /// Two lines out of one slot.
    #[error("a slot named twice")]
    Twice,
    /// Goods that may not be sold to a player.
    #[error("the goods may not be sold")]
    Untradeable,
    /// Goods another transaction holds.
    #[error("the goods are in use")]
    InUse,
    /// An order for no pieces.
    #[error("no pieces")]
    Amount,
    /// More orders than the window has places.
    #[error("too many orders")]
    TooMany,
}

impl StallRefusal {
    /// The line the player reads beside `PazarKurmaFailed` (C9 and C10 are the client's own words, the rest
    /// ours, `guessed`).
    pub const fn text(self) -> &'static str {
        match self {
            Self::Empty => "There is nothing on your merchant.",
            Self::Price => "This price is not valid.",
            Self::TooDear => "You cannot put items for more than 2.100.000.000",
            Self::OtherPrice => {
                "You can't have the same items with different prices on your merchant."
            }
            Self::NotHeld | Self::Twice | Self::InUse => "These items are not free in your bag.",
            Self::Untradeable => "One of these items cannot be sold.",
            Self::Amount => "This amount is not valid.",
            Self::TooMany => "You cannot have more orders.",
        }
    }
}

/// Buy orders for the goods `asked`: checked whole, one bad line refuses all. An empty cell (item 0) is no
/// line.
///
/// # Errors
/// [`StallRefusal`].
pub fn orders_of(
    items: &ItemTable,
    rules: &MarketRules,
    asked: &[PazarSlotInfo],
) -> Result<Vec<(ItemId, u32, i64)>, StallRefusal> {
    let mut lines: Vec<(ItemId, u32, i64)> = Vec::new();
    let mut sum = 0i64;
    for goods in asked.iter().filter(|goods| goods.items.item_num != 0) {
        let price = price_of(&goods.price).ok_or(StallRefusal::Price)?;
        let item = ItemId(goods.items.item_num);
        if items.get(item).is_none_or(ItemDef::is_pseudo) || !items.is_reachable(item) {
            return Err(StallRefusal::Untradeable);
        }
        let pieces = goods.items.amount;
        let wanted = u32::try_from(pieces)
            .ok()
            .filter(|wanted| *wanted > 0)
            .ok_or(StallRefusal::Amount)?;
        if lines
            .iter()
            .any(|(other, _, asks)| *other == item && *asks != price)
        {
            return Err(StallRefusal::OtherPrice);
        }
        sum = rules
            .total(price, pieces)
            .and_then(|total| sum.checked_add(total))
            .filter(|sum| *sum <= rules.total_max)
            .ok_or(StallRefusal::TooDear)?;
        lines.push((item, wanted, price));
    }
    if lines.is_empty() {
        return Err(StallRefusal::Empty);
    }
    // The window has that many places.
    if lines.len() > BUY_LINES_MAX {
        return Err(StallRefusal::TooMany);
    }
    Ok(lines)
}

/// The price a client wrote: decimal digits, above 0.
pub(crate) fn price_of(text: &ro_protocol::FString) -> Option<i64> {
    let text = text.to_text().ok()?;
    let is_number = !text.is_empty() && text.bytes().all(|b| b.is_ascii_digit());
    is_number
        .then(|| text.parse::<i64>().ok())
        .flatten()
        .filter(|price| *price > 0)
}

/// Where the goods `asked` lie: by serial; a plain stack, which the client knows without one, by its slot,
/// or by its kind when only one slot holds it. The slot number of a client is a hint and never trusted.
fn find(inventory: &Inventory, asked: &PazarSlotInfo) -> Option<(SlotRef, ItemInstance, bool)> {
    let info = &asked.items;
    let mut of_kind = inventory
        .entries(Container::Inventory)
        .filter(|entry| entry.item.item.0 == info.item_num);
    let entry = if info.serial_num != 0 {
        of_kind.find(|entry| entry.item.serial == ItemSerial(info.serial_num))?
    } else {
        let all: Vec<_> = of_kind.filter(|entry| entry.is_stack).collect();
        let named = all
            .iter()
            .position(|entry| i32::from(entry.at.index()) == info.slot_number);
        let index = named.or_else(|| (all.len() == 1).then_some(0))?;
        *all.get(index)?
    };
    Some((entry.at, *entry.item, entry.is_stack))
}

/// The lines of a stall with the goods `asked` out of `inventory`, checked whole: one bad line refuses the
/// stall. An empty cell of the client's window (item 0) is no line.
///
/// # Errors
/// [`StallRefusal`].
pub fn lines_of(
    inventory: &Inventory,
    items: &ItemTable,
    rules: &MarketRules,
    asked: &[PazarSlotInfo],
) -> Result<Vec<Line>, StallRefusal> {
    let mut lines: Vec<Line> = Vec::new();
    let mut sum = 0i64;
    for goods in asked.iter().filter(|goods| goods.items.item_num != 0) {
        let price = price_of(&goods.price).ok_or(StallRefusal::Price)?;
        let (at, item, is_stack) = find(inventory, goods).ok_or(StallRefusal::NotHeld)?;
        let pieces = goods.items.amount;
        let left = u32::try_from(pieces)
            .ok()
            .filter(|left| (1..=item.amount).contains(left))
            .ok_or(StallRefusal::NotHeld)?;
        if lines.iter().any(|line| line.at == at) {
            return Err(StallRefusal::Twice);
        }
        if inventory.is_locked(at) {
            return Err(StallRefusal::InUse);
        }
        if may_not_be_sold(&item) || items.get(item.item).is_none() {
            return Err(StallRefusal::Untradeable);
        }
        if lines
            .iter()
            .any(|line| line.item.item == item.item && line.price != price)
        {
            return Err(StallRefusal::OtherPrice);
        }
        sum = rules
            .total(price, pieces)
            .and_then(|total| sum.checked_add(total))
            .filter(|sum| *sum <= rules.total_max)
            .ok_or(StallRefusal::TooDear)?;
        lines.push(Line {
            at,
            item,
            is_stack,
            left,
            price,
        });
    }
    if lines.is_empty() {
        return Err(StallRefusal::Empty);
    }
    Ok(lines)
}
