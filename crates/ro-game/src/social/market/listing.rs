//! New lines, checked whole: of a hired merchant ([`super::merchant`]) and of the marketplace
//! ([`super::orders`]). One line that may not stand refuses all of them.

use jiff::{SignedDuration, Timestamp};
use ro_db::market::{ListingId, ListingRow, NewListing, Offer};
use ro_db::{CharacterItem, MARKET_ESCROW_CONTAINER, MarketRepo};
use ro_protocol::enums::{EGoldLossType, ServerEconomyReason};
use ro_util::{CharacterId, ItemId};

use super::judge::stored;
use super::{Market, may_not_be_sold};
use crate::item::{Counterpart, EconomyReason, ItemInstance};
use crate::social::{CharacterSide, Handing, SocialRefusal};

/// New lines: goods, pieces and the price of one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NewLines {
    /// These stacks, or parts of them, are for sale, exactly as the bag holds them.
    Sells(Vec<(ItemInstance, u32, i64)>),
    /// These are ordered; the whole price is paid now and held.
    Buys(Vec<(ItemId, u32, i64)>),
}

/// Lines that may stand.
pub(super) struct Draft {
    pub(super) lines: Vec<NewListing>,
    /// The goods in the escrow, in the order of the lines.
    pub(super) goods: Vec<CharacterItem>,
    /// What the owner gives.
    pub(super) side: CharacterSide,
}

/// `at` and `lasts` later; `None` for no time at all.
pub(super) fn ends(at: Timestamp, lasts: SignedDuration) -> Option<Timestamp> {
    at.checked_add(lasts).ok().filter(|end| *end > at)
}

impl<R: MarketRepo + 'static> Market<R> {
    /// The pieces and the whole price of a line, which must be ones.
    fn line(&self, item: ItemId, count: u32, price: i64) -> Result<(i32, i64), SocialRefusal> {
        self.def(item)?;
        let amount = i32::try_from(count)
            .ok()
            .filter(|amount| *amount > 0)
            .ok_or(SocialRefusal::Invalid)?;
        let total = self.rules.total(price, amount);
        Ok((amount, total.ok_or(SocialRefusal::PriceLimit)?))
    }

    /// The lines `new` of `by`, which end at `ends`, beside the open ones `beside` of the same kind: no
    /// item for two prices (C10), not more gold together than allowed (C9), and a place in the box for
    /// everything that may come back or arrive.
    pub(super) fn draft(
        &self,
        by: CharacterId,
        new: NewLines,
        beside: &[&ListingRow],
        ends: Timestamp,
    ) -> Result<Draft, SocialRefusal> {
        let own = self.own(by);
        let mut lines: Vec<NewListing> = Vec::new();
        let mut goods: Vec<CharacterItem> = Vec::new();
        let mut give: Vec<(ItemInstance, u32)> = Vec::new();
        let mut asked = 0i64;
        let mut needed = 0usize;
        let mut push = |item: ItemId, unit_price, amount, offer| {
            lines.push(NewListing {
                id: ListingId(self.draw()),
                item_id: item.0,
                unit_price,
                amount,
                offer,
                expires_at: Some(ends),
            });
        };
        let is_buying = matches!(new, NewLines::Buys(_));
        match new {
            NewLines::Sells(sold) => {
                let slots = own
                    .free_escrow_slots(sold.len())
                    .ok_or(SocialRefusal::TooManyOrders)?;
                // One slot takes a line back, whatever it holds.
                needed = sold.len();
                for ((item, count, price), slot) in sold.into_iter().zip(slots) {
                    let (amount, total) = self.line(item.item, count, price)?;
                    if may_not_be_sold(&item) {
                        return Err(SocialRefusal::Untradeable);
                    }
                    if count > item.amount {
                        return Err(SocialRefusal::NotEnoughItems);
                    }
                    if give.iter().any(|(other, _)| other.serial == item.serial) {
                        return Err(SocialRefusal::Invalid);
                    }
                    asked = asked.checked_add(total).ok_or(SocialRefusal::PriceLimit)?;
                    let serial = self.serial_of(&item, count);
                    let row = stored(&item, serial, amount, MARKET_ESCROW_CONTAINER.0, slot);
                    goods.push(row.ok_or(SocialRefusal::Invalid)?);
                    let duration = item.duration;
                    let offer = Offer::Sale {
                        serial,
                        slot,
                        duration,
                        flag: i16::from(u8::from(item.flag)),
                    };
                    push(item.item, price, amount, offer);
                    give.push((item, count));
                }
            }
            NewLines::Buys(wanted) => {
                for (item, count, price) in wanted {
                    let (amount, total) = self.line(item, count, price)?;
                    if self.not_ordered.contains(&item) {
                        return Err(SocialRefusal::NotOrdered);
                    }
                    asked = asked.checked_add(total).ok_or(SocialRefusal::PriceLimit)?;
                    needed = needed.saturating_add(self.slots_for(item, amount));
                    push(item, price, amount, Offer::BuyOrder);
                }
            }
        }
        let [first, ..] = &lines[..] else {
            return Err(SocialRefusal::Invalid);
        };
        // Several lines name their own numbers.
        let counterpart = Counterpart::Market((lines.len() == 1).then_some(first.id.0));
        let mut prices = lines
            .iter()
            .map(|line| (line.item_id, line.unit_price))
            .chain(beside.iter().map(|row| (row.item_id, row.unit_price)));
        let is_mixed = prices.any(|(item, price)| {
            lines
                .iter()
                .any(|line| line.item_id == item && line.unit_price != price)
        });
        if is_mixed {
            return Err(SocialRefusal::OtherPrice);
        }
        beside
            .iter()
            .try_fold(asked, |sum, row| {
                let open = row.unit_price.checked_mul(i64::from(row.amount_left))?;
                sum.checked_add(open)
            })
            .filter(|sum| *sum <= self.rules.total_max)
            .ok_or(SocialRefusal::PriceLimit)?;
        if own.box_room(&self.content.items) < needed {
            return Err(SocialRefusal::BoxFull);
        }
        let deposit = if is_buying { asked } else { 0 };
        let (give, reason) = if is_buying {
            (Handing::Nothing, EconomyReason::Gold(EGoldLossType::Pazar))
        } else {
            let listed = ServerEconomyReason::MarketListed;
            (Handing::Each(give), EconomyReason::Server(listed))
        };
        let side = CharacterSide {
            gold_delta: deposit.checked_neg().ok_or(SocialRefusal::Invalid)?,
            give,
            receive: Vec::new(),
            reason,
            counterpart,
        };
        Ok(Draft { lines, goods, side })
    }
}
