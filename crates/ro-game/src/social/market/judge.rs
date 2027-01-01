//! What a command comes to: judged on memory, whose objects no other step holds meanwhile.

use jiff::Timestamp;
use ro_content::ItemDef;
use ro_db::market::{
    BoxEntry, ClaimContent, ClaimId, ClaimReason, Destination, Goods, ListingId, ListingKind,
    ListingRow, MarketChange,
};
use ro_db::{CharacterItem, MARKET_CLAIM_CONTAINER, MarketRepo};
use ro_protocol::enums::{
    EGiveItemType, EGoldLossType, EItemDeleteOperationType, ServerEconomyReason,
};
use ro_util::{CharacterId, ItemId};

use super::{Ended, Ending, Market, MarketAnswer, MarketNote, MarketRules, may_not_be_sold};
use crate::item::{Counterpart, EconomyReason, ItemInstance, NewItem, Receive};
use crate::social::actor::Step;
use crate::social::{CharacterSide, Handing, SocialChange, SocialRefusal};

pub(super) type Judged = Result<Step<MarketAnswer, MarketNote>, SocialRefusal>;

/// A price a buyer or a giver agreed to, with what follows from it.
struct Price {
    unit_price: i64,
    amount: i32,
    total: i64,
    tax: i64,
}

pub(super) fn over(end: Option<Timestamp>, at: Timestamp) -> bool {
    end.is_some_and(|end| end <= at)
}

fn at_market(listing: ListingId) -> Counterpart {
    Counterpart::Market(Some(listing.0))
}

/// `item` as it is stored in the slot `slot` of `container`: `amount` pieces under `serial`.
pub(in crate::social) fn stored(
    item: &ItemInstance,
    serial: i64,
    amount: i32,
    container: i16,
    slot: i32,
) -> Option<CharacterItem> {
    let row = item.to_row().ok()?;
    Some(CharacterItem {
        serial,
        item_id: row.item_id,
        container,
        slot_number: slot,
        amount,
        duration: row.duration,
        remaining_rental_time: row.remaining_rental_time,
        expires_at: row.expires_at,
        item_flag: row.item_flag,
        is_test_shop_item: row.is_test_shop_item,
        runes: row.runes,
    })
}

pub(super) fn pays(side: CharacterSide, note: MarketNote) -> Judged {
    Ok(Step::Pay {
        side,
        change: SocialChange::Market(note.change.clone()),
        note,
    })
}

/// A step the server takes by itself.
pub(super) fn alone(note: MarketNote) -> Judged {
    Ok(Step::Commit {
        change: SocialChange::Market(note.change.clone()),
        note,
    })
}

impl<R: MarketRepo + 'static> Market<R> {
    /// The slots of a box `pieces` of `item` may need.
    pub(super) fn slots_for(&self, item: ItemId, pieces: i32) -> usize {
        super::shelf::slots_for(&self.content.items, item, pieces)
    }

    /// A number nobody has: of a listing, or of a part of a stack.
    pub(super) fn draw(&self) -> i64 {
        self.serials.borrow_mut().draw().0
    }

    /// The row of an item that can lie in a slot.
    pub(super) fn def(&self, item: ItemId) -> Result<&ItemDef, SocialRefusal> {
        let items = &self.content.items;
        items
            .get(item)
            .filter(|def| !def.is_pseudo() && items.is_reachable(item))
            .ok_or(SocialRefusal::Invalid)
    }

    /// The serial `count` pieces of `item` get in the market: a whole stack keeps its own.
    pub(super) fn serial_of(&self, item: &ItemInstance, count: u32) -> i64 {
        if count == item.amount {
            item.serial.0
        } else {
            self.draw()
        }
    }

    /// The listing `id` of `kind`, open for another character at the price it saw.
    fn open(
        &self,
        by: CharacterId,
        id: ListingId,
        kind: ListingKind,
        (unit_price, count): (i64, u32),
        at: Timestamp,
    ) -> Result<(&ListingRow, Price), SocialRefusal> {
        let row = self.listing(id)?;
        let goods_end = row.item.as_ref().and_then(|item| item.expires_at);
        if row.kind != kind || over(row.expires_at, at) || over(goods_end, at) {
            return Err(SocialRefusal::NoListing);
        }
        if row.owner == by {
            return Err(SocialRefusal::OwnListing);
        }
        if row.unit_price != unit_price {
            return Err(SocialRefusal::PriceChanged);
        }
        let amount = i32::try_from(count).map_err(|_| SocialRefusal::TooFewLeft)?;
        if amount == 0 {
            return Err(SocialRefusal::Invalid);
        }
        if amount > row.amount_left {
            return Err(SocialRefusal::TooFewLeft);
        }
        let total = unit_price
            .checked_mul(i64::from(amount))
            .ok_or(SocialRefusal::PriceLimit)?;
        // Who gets the price pays the tax: the owner of goods on sale, the giver of goods to a buy order.
        let seller = match kind {
            ListingKind::Sale => row.owner,
            ListingKind::BuyOrder => by,
        };
        let percent = self.seller_percent(seller, row.in_stall);
        let tax = MarketRules::tax(total, percent).ok_or(SocialRefusal::PriceLimit)?;
        let price = Price {
            unit_price,
            amount,
            total,
            tax,
        };
        Ok((row, price))
    }

    pub(super) fn buy(
        &self,
        by: CharacterId,
        listing: ListingId,
        count: u32,
        unit_price: i64,
        at: Timestamp,
    ) -> Judged {
        let (row, price) = self.open(by, listing, ListingKind::Sale, (unit_price, count), at)?;
        let goods = row.item.as_ref().ok_or(SocialRefusal::NoListing)?;
        let is_whole = price.amount == row.amount_left;
        let reasons = EconomyReason::sale_reasons().ok_or(SocialRefusal::Invalid)?;
        let change = |to| MarketChange::Buy {
            listing,
            unit_price: price.unit_price,
            amount: price.amount,
            tax: price.tax,
            to,
            reasons,
        };
        if row.in_stall {
            let held = ItemInstance::from_stored(goods).map_err(|_| SocialRefusal::Invalid)?;
            let receive = if is_whole {
                Receive::Existing(held)
            } else {
                Receive::New(NewItem {
                    amount: count,
                    ..NewItem::from(held)
                })
            };
            let side = CharacterSide {
                gold_delta: price.total.checked_neg().ok_or(SocialRefusal::Invalid)?,
                give: Handing::Nothing,
                receive: vec![receive],
                reason: EconomyReason::MarketPurchase,
                counterpart: at_market(listing),
            };
            return pays(
                side,
                MarketNote {
                    by,
                    at,
                    change: change(Destination::Bag),
                    goods: Vec::new(),
                },
            );
        }
        // One listing is one stack: one slot, which nothing booked before.
        let own = self.own(by);
        let slot = own
            .free_box_slot()
            .filter(|_| own.box_room(&self.content.items) >= 1)
            .ok_or(SocialRefusal::BoxFull)?;
        let serial = if is_whole { goods.serial } else { self.draw() };
        let goods = CharacterItem {
            serial,
            container: MARKET_CLAIM_CONTAINER.0,
            slot_number: slot,
            amount: price.amount,
            ..goods.clone()
        };
        let pazar = EconomyReason::Gold(EGoldLossType::Pazar);
        let side = CharacterSide::pays(price.total, pazar, at_market(listing))
            .ok_or(SocialRefusal::Invalid)?;
        pays(
            side,
            MarketNote {
                by,
                at,
                change: change(Destination::Box { slot, serial }),
                goods: vec![goods],
            },
        )
    }

    pub(super) fn fill(
        &self,
        by: CharacterId,
        listing: ListingId,
        item: ItemInstance,
        count: u32,
        unit_price: i64,
        at: Timestamp,
    ) -> Judged {
        let (row, price) =
            self.open(by, listing, ListingKind::BuyOrder, (unit_price, count), at)?;
        if item.item.0 != row.item_id {
            return Err(SocialRefusal::Invalid);
        }
        if may_not_be_sold(&item) {
            return Err(SocialRefusal::Untradeable);
        }
        if count > item.amount {
            return Err(SocialRefusal::NotEnoughItems);
        }
        let (to, goods) = match self.entry_to_join(row, &item, count)? {
            Some(join) => (join, Vec::new()),
            None => {
                let theirs = self.own(row.owner);
                let slot = theirs
                    .free_box_slot()
                    .filter(|_| theirs.has_room_to_fill(&self.content.items, row, price.amount))
                    .ok_or(SocialRefusal::BoxFull)?;
                let serial = self.serial_of(&item, count);
                let entry = BoxEntry::New {
                    slot,
                    serial,
                    duration: item.duration,
                };
                let container = MARKET_CLAIM_CONTAINER.0;
                let goods = stored(&item, serial, price.amount, container, slot);
                (entry, vec![goods.ok_or(SocialRefusal::Invalid)?])
            }
        };
        let side = CharacterSide {
            gold_delta: 0,
            give: Handing::Exactly { item, count },
            receive: Vec::new(),
            reason: EconomyReason::Server(ServerEconomyReason::MarketListed),
            counterpart: at_market(listing),
        };
        let change = MarketChange::Fill {
            listing,
            unit_price: price.unit_price,
            amount: price.amount,
            tax: price.tax,
            to,
            reasons: EconomyReason::sale_reasons().ok_or(SocialRefusal::Invalid)?,
            flag: i16::from(u8::from(item.flag)),
        };
        pays(
            side,
            MarketNote {
                by,
                at,
                change,
                goods,
            },
        )
    }

    /// The entry in the box of `order`'s owner that `count` pieces of `item` join: bought goods of the
    /// very same kind (flag, runes and end included) with room for all of them.
    fn entry_to_join(
        &self,
        order: &ListingRow,
        item: &ItemInstance,
        count: u32,
    ) -> Result<Option<BoxEntry>, SocialRefusal> {
        let Some(limit) = self.def(item.item)?.stack_limit() else {
            return Ok(None);
        };
        let theirs = self.own(order.owner);
        Ok(theirs.claims.values().find_map(|claim| {
            let ClaimContent::Item(held) = &claim.content else {
                return None;
            };
            let known = ItemInstance::from_stored(held).ok()?;
            let fits = claim.reason == ClaimReason::Bought
                && known.stacks_with(item)
                && known.amount.checked_add(count)? <= limit;
            fits.then_some(BoxEntry::Join {
                claim: claim.id,
                slot: held.slot_number,
                serial: held.serial,
                from: held.amount,
            })
        }))
    }

    pub(super) fn cancel(&self, by: CharacterId, listing: ListingId, at: Timestamp) -> Judged {
        let row = self.listing(listing)?;
        if row.owner != by {
            return Err(SocialRefusal::NoListing);
        }
        self.close(row, ClaimReason::Cancelled, at)
    }

    /// The listing `row` ends: what the database holds of it goes into its owner's box.
    fn close(&self, row: &ListingRow, reason: ClaimReason, at: Timestamp) -> Judged {
        let slot = match &row.item {
            // Booked when it was listed.
            Some(_) => self
                .own(row.owner)
                .free_box_slot()
                .ok_or(SocialRefusal::BoxFull)?,
            None => 0,
        };
        let goods = row.item.iter().map(|item| CharacterItem {
            container: MARKET_CLAIM_CONTAINER.0,
            slot_number: slot,
            ..item.clone()
        });
        alone(MarketNote {
            by: row.owner,
            at,
            change: MarketChange::Close {
                listing: row.id,
                owner: row.owner,
                reason,
                slot,
            },
            goods: goods.collect(),
        })
    }

    pub(super) fn end(&self, ending: Ending, at: Timestamp) -> Judged {
        let own = self.own(ending.owner);
        let goods = match ending.what {
            Ended::Goods(goods) => goods,
            Ended::Merchant => return self.end_merchant(ending.owner, at),
        };
        let goods_end = match goods {
            Goods::Listing(id) => {
                let row = own.listings.get(&id).ok_or(SocialRefusal::NoListing)?;
                let goods_end = row.item.as_ref().and_then(|item| item.expires_at);
                if !over(goods_end, at) {
                    return if over(row.expires_at, at) {
                        self.close(row, ClaimReason::Expired, at)
                    } else {
                        Err(SocialRefusal::Invalid)
                    };
                }
                goods_end
            }
            Goods::Claim(id) => match own.claims.get(&id).map(|claim| &claim.content) {
                Some(ClaimContent::Item(item)) => item.expires_at,
                _ => return Err(SocialRefusal::NoClaim),
            },
        };
        if !over(goods_end, at) {
            return Err(SocialRefusal::Invalid);
        }
        let code = |code| ro_db::ReasonCode::new(code).ok_or(SocialRefusal::Invalid);
        alone(MarketNote {
            by: ending.owner,
            at,
            change: MarketChange::ExpireGoods {
                goods,
                returned: code(u16::from(ServerEconomyReason::MarketReturned))?,
                ended: code(u16::from(u8::from(
                    EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut,
                )))?,
            },
            goods: Vec::new(),
        })
    }

    pub(super) fn collect(&self, by: CharacterId, claim: ClaimId, at: Timestamp) -> Judged {
        let own = self.own(by);
        let entry = own.claims.get(&claim).ok_or(SocialRefusal::NoClaim)?;
        let returned = EconomyReason::Server(ServerEconomyReason::MarketReturned);
        let (gold_delta, receive, reason) = match &entry.content {
            ClaimContent::Item(item) => {
                if over(item.expires_at, at) {
                    return Err(SocialRefusal::NoClaim);
                }
                let held = ItemInstance::from_stored(item).map_err(|_| SocialRefusal::Invalid)?;
                let reason = match entry.reason {
                    ClaimReason::Bought => EconomyReason::ItemGain(EGiveItemType::AuctionHouse),
                    // K409 (9): the prize or the refund of a lucky draw, under the client's own names.
                    ClaimReason::LuckyDraw => {
                        EconomyReason::ItemGain(EGiveItemType::LuckyDrawWinner)
                    }
                    ClaimReason::LuckyDrawRefund => {
                        EconomyReason::ItemGain(EGiveItemType::LuckyDrawCancelled)
                    }
                    // A recovered item (F 31073): its price was paid with the claim.
                    ClaimReason::Recovered => crate::item_recovery::REASON,
                    _ => returned,
                };
                // Whole, under its own serial.
                (0, vec![Receive::Existing(held)], reason)
            }
            ClaimContent::Gold { gold, tax } => {
                let reason = match entry.reason {
                    ClaimReason::Sold => EconomyReason::MarketSold { tax: *tax },
                    ClaimReason::ClanRefund => EconomyReason::Gold(EGoldLossType::ClanRefund),
                    ClaimReason::LuckyDraw => EconomyReason::Gold(EGoldLossType::LuckyDrawWinner),
                    ClaimReason::LuckyDrawRefund => {
                        EconomyReason::Gold(EGoldLossType::LuckyDrawCancelled)
                    }
                    // Gold a king sent from the treasury (WP-2.2).
                    ClaimReason::KingdomGift => {
                        EconomyReason::Server(ServerEconomyReason::KingdomGift)
                    }
                    // Castle tax the owner clan's leader took (P11-104).
                    ClaimReason::CastleTax => {
                        EconomyReason::Server(ServerEconomyReason::CastleTaxWithdrawn)
                    }
                    _ => returned,
                };
                (*gold, Vec::new(), reason)
            }
        };
        let side = CharacterSide {
            gold_delta,
            give: Handing::Nothing,
            receive,
            reason,
            counterpart: match entry.reason {
                ClaimReason::ClanRefund => Counterpart::Clan(None),
                ClaimReason::LuckyDraw | ClaimReason::LuckyDrawRefund => Counterpart::None,
                // As the claim that paid for it (K319).
                ClaimReason::Recovered => Counterpart::None,
                _ => Counterpart::Market(entry.listing.map(|listing| listing.0)),
            },
        };
        pays(
            side,
            MarketNote {
                by,
                at,
                change: MarketChange::Collect { claim },
                goods: Vec::new(),
            },
        )
    }
}
