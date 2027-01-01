//! What one character has in the market ([`Shelf`]): the hired merchant, the open listings and the My
//! Orders box, and the arithmetic of the two containers behind them.
//!
//! **Booked slots.** The box has [`MARKET_CLAIM_CONTAINER`] slots for goods. Everything that will put goods
//! into it needs its place before it starts, or goods would have nowhere to go: a sale one slot (it may
//! come back), a buy order one per stack of its open pieces. Gold has no slot. A new listing, a new order
//! and a purchase are refused when the free slots do not hold them beside what is booked.

use std::collections::{BTreeMap, BTreeSet};

use jiff::Timestamp;
use ro_content::ItemTable;
use ro_db::market::{
    ClaimContent, ClaimId, ClaimReason, ClaimRow, ListingId, ListingKind, ListingRow, MarketRows,
    PlaceRow, StallRow,
};
use ro_db::{MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER};
use ro_util::{CharacterId, ItemId};

/// Everything of one character in the market (module documentation).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Shelf {
    /// The hired merchant.
    pub stall: Option<StallRow>,
    /// Where the figure of the orders stands; it means nothing without orders.
    pub place: Option<PlaceRow>,
    /// The lines of the merchant and the orders of the marketplace.
    pub listings: BTreeMap<ListingId, ListingRow>,
    /// The My Orders box.
    pub claims: BTreeMap<ClaimId, ClaimRow>,
    /// When a piece of the marketplace sales was last bought: the seller's time on the auction socket (sweep A,
    /// P11-029). In memory only: a shelf read again from the database has none until the next sale.
    pub last_sold_at: Option<Timestamp>,
    /// When goods were last given to one of the marketplace buy orders (the same for the buy orders, `guessed`).
    pub last_filled_at: Option<Timestamp>,
}

/// The slots `pieces` of an item need: one per started stack.
pub(super) fn slots_for(items: &ItemTable, item: ItemId, pieces: i32) -> usize {
    let stack = items
        .get(item)
        .and_then(ro_content::ItemDef::stack_limit)
        .unwrap_or(1)
        .max(1);
    let pieces = u32::try_from(pieces).unwrap_or(0);
    usize::try_from(pieces.div_ceil(stack)).unwrap_or(usize::MAX)
}

/// The `count` lowest slots below `size` that are not `taken`; `None` when there are fewer.
fn lowest_free(size: i32, taken: impl Iterator<Item = i32>, count: usize) -> Option<Vec<i32>> {
    let taken: BTreeSet<i32> = taken.collect();
    let free: Vec<i32> = (0..size)
        .filter(|slot| !taken.contains(slot))
        .take(count)
        .collect();
    (free.len() == count).then_some(free)
}

impl Shelf {
    /// Whether nothing is there.
    pub fn is_empty(&self) -> bool {
        self.stall.is_none() && self.listings.is_empty() && self.claims.is_empty()
    }

    /// The orders of `kind` in the marketplace; the lines of a merchant are none.
    pub fn orders(&self, kind: ListingKind) -> impl Iterator<Item = &ListingRow> {
        self.listings
            .values()
            .filter(move |row| row.kind == kind && !row.in_stall)
    }

    fn goods_in_box(&self) -> impl Iterator<Item = i32> + '_ {
        self.claims
            .values()
            .filter_map(|claim| match &claim.content {
                ClaimContent::Item(item) => Some(item.slot_number),
                ClaimContent::Gold { .. } => None,
            })
    }

    /// The slots the listing `row` may still need in the box.
    fn booked_by(items: &ItemTable, row: &ListingRow) -> usize {
        match row.kind {
            ListingKind::Sale => 1,
            ListingKind::BuyOrder => slots_for(items, ItemId(row.item_id), row.amount_left),
        }
    }

    /// The slots of the box that are neither filled nor booked.
    pub fn box_room(&self, items: &ItemTable) -> usize {
        let size = usize::try_from(MARKET_CLAIM_CONTAINER.1).unwrap_or(0);
        let booked = self
            .listings
            .values()
            .map(|row| Self::booked_by(items, row))
            .fold(self.goods_in_box().count(), usize::saturating_add);
        size.saturating_sub(booked)
    }

    /// Whether one more entry fits when `pieces` of the buy order `row` arrive as a stack of their own: it
    /// may take a slot the order booked for them. The first stack of the order always takes one of its own
    /// booked slots, also when the pieces left still book as many (P9-431).
    pub fn has_room_to_fill(&self, items: &ItemTable, row: &ListingRow, pieces: i32) -> bool {
        let before = slots_for(items, ItemId(row.item_id), row.amount_left);
        let left = row.amount_left.saturating_sub(pieces);
        let after = slots_for(items, ItemId(row.item_id), left);
        let has_goods = self
            .claims
            .values()
            .any(|claim| claim.reason == ClaimReason::Bought && claim.listing == Some(row.id));
        let freed = before.saturating_sub(after);
        let freed = if has_goods || before == 0 {
            freed
        } else {
            freed.max(1)
        };
        self.box_room(items).saturating_add(freed) >= 1
    }

    /// The lowest empty slot of the box.
    pub fn free_box_slot(&self) -> Option<i32> {
        self.free_box_slots(1)?.pop()
    }

    /// The `count` lowest empty slots of the box.
    pub fn free_box_slots(&self, count: usize) -> Option<Vec<i32>> {
        lowest_free(MARKET_CLAIM_CONTAINER.1, self.goods_in_box(), count)
    }

    /// The `count` lowest empty slots for goods on sale.
    pub fn free_escrow_slots(&self, count: usize) -> Option<Vec<i32>> {
        let taken = self
            .listings
            .values()
            .filter_map(|row| row.item.as_ref().map(|item| item.slot_number));
        lowest_free(MARKET_ESCROW_CONTAINER.1, taken, count)
    }
}

/// The rows of the market by character.
pub(super) fn by_character(rows: MarketRows) -> BTreeMap<CharacterId, Shelf> {
    let mut shelves: BTreeMap<CharacterId, Shelf> = BTreeMap::new();
    for stall in rows.stalls {
        let owner = stall.owner;
        shelves.entry(owner).or_default().stall = Some(stall);
    }
    for place in rows.places {
        let owner = place.owner;
        shelves.entry(owner).or_default().place = Some(place);
    }
    for row in rows.listings {
        let shelf = shelves.entry(row.owner).or_default();
        shelf.listings.insert(row.id, row);
    }
    for claim in rows.claims {
        let shelf = shelves.entry(claim.owner).or_default();
        shelf.claims.insert(claim.id, claim);
    }
    shelves
}
