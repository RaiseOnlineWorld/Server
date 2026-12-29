//! One step of the market in memory: what each change does to the rows (P9-440: split from `market.rs`).

use super::*;

impl Work {
    pub(super) fn change(&mut self, record: &MarketRecord) -> Result<MarketCommitted, MarketError> {
        let nothing_new = |()| MarketCommitted::default();
        match (&record.change, &record.actor) {
            (
                MarketChange::List {
                    stall,
                    place,
                    lines,
                },
                Some(actor),
            ) => {
                if let Some(place) = place {
                    let (name, race) = self.who(place.owner)?;
                    let place = PlaceRow {
                        name,
                        race,
                        ..place.clone()
                    };
                    self.market.places.insert(place.owner, place);
                }
                self.list(actor, stall.as_ref(), lines).map(nothing_new)
            }
            (
                &MarketChange::Buy {
                    listing,
                    unit_price,
                    amount,
                    tax,
                    to,
                    reasons,
                },
                Some(actor),
            ) => {
                let buyer = actor.character;
                let kind = ListingKind::Sale;
                let (row, goods) = self.open(buyer, listing, kind, unit_price, amount)?;
                let goods = goods.ok_or(MarketError::Conflict(refusal::NO_LISTING))?;
                // P9-437: as Postgres, the listing decides where the goods go.
                if matches!(to, Destination::Bag) != row.in_stall {
                    return conflict(refusal::WRONG_PLACE);
                }
                self.lower(listing, amount)?;
                let entry = match to {
                    Destination::Bag => {
                        receive(&mut self.characters, goods, amount, buyer, &actor.ops)?;
                        None
                    }
                    Destination::Box { slot, serial } => {
                        let to = slot_in(MARKET_CLAIM_CONTAINER, slot)?;
                        send(&mut self.characters, goods, amount, serial, buyer, to)?;
                        let put = Put::Goods(serial);
                        Some(self.claim(buyer, ClaimReason::Bought, put, listing))
                    }
                };
                let sold = (row.item_id, amount, buyer);
                let paid = self.pay_out(row.owner, (unit_price, tax, reasons), listing, sold)?;
                let (gold, partner) = paid.unzip();
                Ok(MarketCommitted {
                    goods: entry,
                    gold,
                    partner,
                    closed: Vec::new(),
                })
            }
            (
                &MarketChange::Fill {
                    listing,
                    unit_price,
                    amount,
                    tax,
                    to,
                    reasons,
                    flag,
                },
                Some(actor),
            ) => {
                let seller = actor.character;
                let kind = ListingKind::BuyOrder;
                let (row, _) = self.open(seller, listing, kind, unit_price, amount)?;
                let (stack, given) = actor
                    .ops
                    .first()
                    .and_then(|op| taken(seller, op))
                    .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
                let fits = stored(&self.characters.held, &seller).iter().any(|item| {
                    item.serial == stack.serial
                        && item.item_id == row.item_id
                        && item.item_flag == flag
                        && item.expires_at.is_none_or(|end| end > self.at)
                });
                if !fits {
                    return conflict(OTHER_ITEM);
                }
                self.lower(listing, amount)?;
                let entry = match to {
                    BoxEntry::New {
                        slot,
                        serial,
                        duration,
                    } => {
                        self.set_duration(stack, duration)?;
                        let to = slot_in(MARKET_CLAIM_CONTAINER, slot)?;
                        send(&mut self.characters, stack, given, serial, row.owner, to)?;
                        let put = Put::Goods(serial);
                        Some(self.claim(row.owner, ClaimReason::Bought, put, listing))
                    }
                    BoxEntry::Join {
                        claim,
                        slot,
                        serial,
                        from,
                    } => {
                        let known = self.market.claims.get(&claim).is_some_and(|entry| {
                            entry.row.owner == row.owner && entry.serial == Some(serial)
                        });
                        if !known {
                            return conflict(refusal::NO_CLAIM);
                        }
                        let into = Stack {
                            character: row.owner,
                            at: slot_in(MARKET_CLAIM_CONTAINER, slot)?,
                            serial,
                            amount: from,
                        };
                        pour(&mut self.characters, stack, given, into)?;
                        None
                    }
                };
                let sold = (row.item_id, amount, row.owner);
                let paid = self.pay_out(seller, (unit_price, tax, reasons), listing, sold)?;
                let (gold, partner) = paid.unzip();
                Ok(MarketCommitted {
                    goods: entry,
                    gold,
                    partner,
                    closed: Vec::new(),
                })
            }
            (&MarketChange::Collect { claim }, Some(actor)) => {
                self.collect(actor, claim).map(nothing_new)
            }
            (
                &MarketChange::Close {
                    listing,
                    owner,
                    reason,
                    slot,
                },
                None,
            ) => self.close(listing, owner, reason, Some(slot)),
            (
                MarketChange::CloseStall {
                    owner,
                    reason,
                    slots,
                },
                None,
            ) => {
                let lines: Vec<ListingId> = self
                    .market
                    .listings
                    .values()
                    .filter(|l| l.row.owner == *owner && l.row.in_stall)
                    .map(|l| l.row.id)
                    .collect();
                let mut closed = Vec::new();
                for line in lines {
                    let slot = slots.iter().find(|(id, _)| *id == line).map(|(_, s)| *s);
                    let made = self.close(line, *owner, *reason, slot)?;
                    closed.extend(made.goods.or(made.gold).map(|entry| (line, entry)));
                }
                let before = self.market.stalls.len();
                self.market.stalls.retain(|stall| stall.owner != *owner);
                if self.market.stalls.len() == before {
                    return conflict(refusal::NO_STALL);
                }
                Ok(MarketCommitted {
                    closed,
                    ..MarketCommitted::default()
                })
            }
            (
                &MarketChange::ExpireGoods {
                    goods,
                    returned,
                    ended,
                },
                None,
            ) => self.expire(goods, returned, ended).map(nothing_new),
            _ => conflict(refusal::NO_STEP),
        }
    }
}
