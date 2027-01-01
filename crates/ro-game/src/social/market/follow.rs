//! Memory follows a committed step of the market.

use std::sync::Arc;

use ro_db::market::{
    BoxEntry, ClaimContent, ClaimId, ClaimReason, ClaimRow, Destination, Goods, ListingId,
    ListingKind, ListingRow, MarketChange, MarketCommitted, NewListing, Offer, Sold,
};
use ro_util::CharacterId;

use super::{Market, MarketNote, Shelf};

impl<R> Market<R> {
    /// Does in memory what the committed step of `note` did in the database, whose new entries are `made`;
    /// the characters whose things changed. `None`: memory did not fit, and the characters are read again.
    pub(super) fn follow(
        &mut self,
        note: MarketNote,
        made: MarketCommitted,
    ) -> Option<Vec<CharacterId>> {
        let MarketNote {
            by,
            at,
            change,
            goods,
        } = note;
        let mut goods = goods.into_iter();
        let partner = made.partner;
        let entry = |id, owner, reason, content, listing| ClaimRow {
            id,
            owner,
            reason,
            content,
            listing: Some(listing),
            sold: None,
            created_at: at,
        };
        match change {
            MarketChange::List {
                stall,
                place,
                lines,
            } => {
                if place.is_some() {
                    self.shelf(by).place = place;
                }
                let in_stall = stall.is_some();
                if in_stall {
                    self.shelf(by).stall = stall;
                }
                for line in lines {
                    let item = match line.offer {
                        Offer::Sale { .. } => Some(goods.next()?),
                        Offer::BuyOrder => None,
                    };
                    let row = ListingRow {
                        in_stall,
                        ..listed(by, &line, item, at)?
                    };
                    self.owner_of.insert(row.id, by);
                    self.shelf(by).listings.insert(row.id, row);
                }
                Some(vec![by])
            }
            MarketChange::Buy {
                listing,
                unit_price,
                amount,
                tax,
                to,
                ..
            } => {
                let (seller, item_id, in_stall) = self.lower(listing, amount)?;
                if !in_stall {
                    self.shelf(seller).last_sold_at = Some(at);
                }
                if let Destination::Box { .. } = to {
                    let content = ClaimContent::Item(Box::new(goods.next()?));
                    let claim = entry(made.goods?, by, ClaimReason::Bought, content, listing);
                    self.shelf(by).claims.insert(claim.id, claim);
                }
                self.pay(
                    seller,
                    (unit_price, amount, tax),
                    made.gold,
                    |id, content| ClaimRow {
                        sold: sold(item_id, amount, partner),
                        ..entry(id, seller, ClaimReason::Sold, content, listing)
                    },
                )?;
                Some(vec![by, seller])
            }
            MarketChange::Fill {
                listing,
                unit_price,
                amount,
                tax,
                to,
                ..
            } => {
                let (buyer, item_id, in_stall) = self.lower(listing, amount)?;
                if !in_stall {
                    self.shelf(buyer).last_filled_at = Some(at);
                }
                match to {
                    BoxEntry::New { .. } => {
                        let content = ClaimContent::Item(Box::new(goods.next()?));
                        let claim =
                            entry(made.goods?, buyer, ClaimReason::Bought, content, listing);
                        self.shelf(buyer).claims.insert(claim.id, claim);
                    }
                    BoxEntry::Join { claim, .. } => {
                        let held = self.shelf(buyer).claims.get_mut(&claim)?;
                        let ClaimContent::Item(item) = &mut held.content else {
                            return None;
                        };
                        item.amount = item.amount.checked_add(amount)?;
                    }
                }
                self.pay(by, (unit_price, amount, tax), made.gold, |id, content| {
                    ClaimRow {
                        sold: sold(item_id, amount, partner),
                        ..entry(id, by, ClaimReason::Sold, content, listing)
                    }
                })?;
                Some(vec![by, buyer])
            }
            MarketChange::Close {
                listing,
                owner,
                reason,
                ..
            } => {
                self.owner_of.remove(&listing);
                let row = self.shelf(owner).listings.remove(&listing)?;
                let (id, content) = match goods.next() {
                    Some(goods) => (made.goods?, ClaimContent::Item(Box::new(goods))),
                    None => (
                        made.gold?,
                        ClaimContent::Gold {
                            gold: row.escrow_gold,
                            tax: 0,
                        },
                    ),
                };
                let claim = entry(id, owner, reason, content, listing);
                self.shelf(owner).claims.insert(id, claim);
                Some(vec![owner])
            }
            MarketChange::Collect { claim }
            | MarketChange::ExpireGoods {
                goods: Goods::Claim(claim),
                ..
            } => {
                self.shelf(by).claims.remove(&claim)?;
                self.forget_empty(by);
                Some(vec![by])
            }
            MarketChange::ExpireGoods {
                goods: Goods::Listing(listing),
                ..
            } => {
                self.owner_of.remove(&listing);
                self.shelf(by).listings.remove(&listing)?;
                self.forget_empty(by);
                Some(vec![by])
            }
            MarketChange::CloseStall { owner, reason, .. } => {
                self.shelf(owner).stall.take()?;
                for (listing, id) in made.closed {
                    self.owner_of.remove(&listing);
                    let row = self.shelf(owner).listings.remove(&listing)?;
                    let content = match row.item {
                        Some(_) => ClaimContent::Item(Box::new(goods.next()?)),
                        None => ClaimContent::Gold {
                            gold: row.escrow_gold,
                            tax: 0,
                        },
                    };
                    let claim = entry(id, owner, reason, content, listing);
                    self.shelf(owner).claims.insert(id, claim);
                }
                // A line the database did not end would be sold out of nothing.
                if self.shelf(owner).stall_lines().next().is_some() {
                    return None;
                }
                self.forget_empty(owner);
                Some(vec![owner])
            }
        }
    }

    fn shelf(&mut self, character: CharacterId) -> &mut Shelf {
        Arc::make_mut(self.shelves.entry(character).or_default())
    }

    fn forget_empty(&mut self, character: CharacterId) {
        if self
            .shelves
            .get(&character)
            .is_some_and(|shelf| shelf.is_empty())
        {
            self.shelves.remove(&character);
        }
    }

    /// `amount` pieces leave the listing; it is gone with the last one. Its owner, its item and whether it is a
    /// line of a hired merchant.
    fn lower(&mut self, listing: ListingId, amount: i32) -> Option<(CharacterId, i32, bool)> {
        let owner = *self.owner_of.get(&listing)?;
        let listings = &mut self.shelf(owner).listings;
        let row = listings.get_mut(&listing)?;
        let (item_id, in_stall) = (row.item_id, row.in_stall);
        let left = row.amount_left.checked_sub(amount).filter(|n| *n >= 0)?;
        if left == 0 {
            listings.remove(&listing);
            self.owner_of.remove(&listing);
            return Some((owner, item_id, in_stall));
        }
        row.amount_left = left;
        match &mut row.item {
            Some(item) => item.amount = left,
            None => row.escrow_gold = row.unit_price.checked_mul(i64::from(left))?,
        }
        Some((owner, item_id, in_stall))
    }

    /// The price without the tax goes into the box of `seller`; nothing left is no entry.
    fn pay(
        &mut self,
        seller: CharacterId,
        (unit_price, amount, tax): (i64, i32, i64),
        id: Option<ClaimId>,
        entry: impl FnOnce(ClaimId, ClaimContent) -> ClaimRow,
    ) -> Option<()> {
        let gold = unit_price
            .checked_mul(i64::from(amount))?
            .checked_sub(tax)?;
        if gold > 0 {
            let id = id?;
            let claim = entry(id, ClaimContent::Gold { gold, tax });
            let claims = &mut self.shelf(seller).claims;
            // K357 (6), P9-428: the database joined the gold of the listing's open entry; the entry shows
            // the newest buyer's name and time (`guessed`, registered).
            if let Some(held) = claims.get_mut(&id) {
                let ClaimContent::Gold {
                    gold: held_gold,
                    tax: held_tax,
                } = &mut held.content
                else {
                    return None;
                };
                *held_gold = held_gold.checked_add(gold)?;
                *held_tax = held_tax.checked_add(tax)?;
                if let (Some(was), Some(now)) = (held.sold.as_mut(), claim.sold) {
                    was.amount = was.amount.checked_add(now.amount)?;
                    was.partner = now.partner;
                }
                held.created_at = claim.created_at;
            } else {
                claims.insert(id, claim);
            }
        }
        Some(())
    }
}

/// What the gold of an entry was paid for.
fn sold(item_id: i32, amount: i32, partner: Option<String>) -> Option<Sold> {
    Some(Sold {
        item_id,
        amount,
        partner: partner?,
    })
}

/// The row of a new order.
fn listed(
    owner: CharacterId,
    line: &NewListing,
    item: Option<ro_db::CharacterItem>,
    at: jiff::Timestamp,
) -> Option<ListingRow> {
    let (kind, escrow_gold) = match line.offer {
        Offer::Sale { .. } => (ListingKind::Sale, 0),
        Offer::BuyOrder => (ListingKind::BuyOrder, line.total()?),
    };
    Some(ListingRow {
        id: line.id,
        owner,
        kind,
        in_stall: false,
        item_id: line.item_id,
        unit_price: line.unit_price,
        amount_left: line.amount,
        escrow_gold,
        item,
        listed_at: at,
        expires_at: line.expires_at,
    })
}
