//! The closing, ending and collecting steps of the market in memory, and the payment of a sale (P9-440: split
//! from `market.rs`).

use super::*;

impl Work {
    pub(super) fn pay_out(
        &mut self,
        seller: CharacterId,
        (unit_price, tax, reasons): (i64, i64, SaleReasons),
        listing: ListingId,
        (item_id, amount, partner): (i32, i32, CharacterId),
    ) -> Result<Option<(ClaimId, String)>, MarketError> {
        let total = unit_price
            .checked_mul(i64::from(amount))
            .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
        let gold = total
            .checked_sub(tax)
            .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
        if gold == 0 {
            // P9-430: as Postgres, the price and the tax are logged at once.
            for entry in refusal::taken_by_tax(total, reasons) {
                push_log_row(
                    &mut self.characters.economy_log,
                    seller,
                    self.at,
                    None,
                    &entry,
                );
            }
            return Ok(None);
        }
        let partner = self
            .characters
            .rows
            .iter()
            .find(|(row, _)| row.id == partner)
            .map(|(row, _)| row.name.clone())
            .ok_or(MarketError::Conflict(NO_CHARACTER))?;
        // K357 (6), P9-428: as Postgres, the gold of one listing collects in its one open entry, with the
        // newest buyer's name and time.
        let at = self.at;
        let open = self.market.claims.iter_mut().find(|(_, entry)| {
            entry.serial.is_none()
                && entry.row.owner == seller
                && entry.row.reason == ClaimReason::Sold
                && entry.row.listing == Some(listing)
                && entry.row.sold.is_some()
        });
        if let Some((id, entry)) = open {
            let ClaimContent::Gold {
                gold: held,
                tax: held_tax,
            } = &mut entry.row.content
            else {
                return Err(MarketError::Conflict(refusal::NO_STEP));
            };
            *held = held
                .checked_add(gold)
                .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
            *held_tax = held_tax
                .checked_add(tax)
                .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
            if let Some(sold) = entry.row.sold.as_mut() {
                sold.amount = sold
                    .amount
                    .checked_add(amount)
                    .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
                sold.partner.clone_from(&partner);
            }
            entry.row.created_at = at;
            return Ok(Some((*id, partner)));
        }
        let sold = Sold {
            item_id,
            amount,
            partner: partner.clone(),
        };
        let put = Put::Price { gold, tax, sold };
        let entry = self.claim(seller, ClaimReason::Sold, put, listing);
        Ok(Some((entry, partner)))
    }

    /// `slot`: the slot in the box for goods.
    pub(super) fn close(
        &mut self,
        listing: ListingId,
        owner: CharacterId,
        reason: ClaimReason,
        slot: Option<i32>,
    ) -> Result<MarketCommitted, MarketError> {
        let Some(found) = self
            .market
            .listings
            .get(&listing)
            .filter(|found| found.row.owner == owner)
            .cloned()
        else {
            return conflict(refusal::NO_LISTING);
        };
        self.market.listings.remove(&listing);
        let Some(serial) = found.serial else {
            let gold = found.row.escrow_gold;
            let entry = self.claim(owner, reason, Put::Gold(gold), listing);
            return Ok(MarketCommitted {
                gold: Some(entry),
                ..MarketCommitted::default()
            });
        };
        let slot = slot.ok_or(MarketError::Conflict(refusal::NO_SLOT))?;
        let to = slot_in(MARKET_CLAIM_CONTAINER, slot)?;
        let (stack, _) = self.goods(owner, serial, MARKET_ESCROW_CONTAINER.0)?;
        send(&mut self.characters, stack, stack.amount, serial, owner, to)?;
        let entry = self.claim(owner, reason, Put::Goods(serial), listing);
        Ok(MarketCommitted {
            goods: Some(entry),
            ..MarketCommitted::default()
        })
    }

    pub(super) fn expire(
        &mut self,
        goods: Goods,
        returned: crate::ReasonCode,
        ended: crate::ReasonCode,
    ) -> Result<(), MarketError> {
        let (owner, serial, container) = match goods {
            Goods::Listing(id) => match self.market.listings.remove(&id) {
                Some(listing) => (listing.row.owner, listing.serial, MARKET_ESCROW_CONTAINER.0),
                None => return conflict(refusal::NO_LISTING),
            },
            Goods::Claim(id) => match self.market.claims.remove(&id) {
                Some(claim) => (claim.row.owner, claim.serial, MARKET_CLAIM_CONTAINER.0),
                None => return conflict(refusal::NO_CLAIM),
            },
        };
        let serial = serial.ok_or(MarketError::Conflict(refusal::NO_LISTING))?;
        let (stack, item) = self.goods(owner, serial, container)?;
        if item.expires_at.is_none_or(|end| end > self.at) {
            return conflict(refusal::NOT_ENDED);
        }
        take_out(&mut self.characters, stack, stack.amount)?;
        let log = refusal::ended_rows(stack.amount, returned, ended)
            .map(|(amount, reason)| EconomyLogEntry::Item {
                serial,
                item_id: item.item_id,
                amount,
                reason,
            })
            .collect();
        let rows = ItemTxnRecord {
            character: owner,
            carried: Vec::new(),
            ops: Vec::new(),
            gold: None,
            bank_gold: None,
            seal_password: None,
            awake: None,
            animal: None,
            helper: None,
            service: None,
            log,
            counterpart: None,
            occurred_at: self.at,
            shop_order: None,
            reward: None,
            sign_in: None,
            bingo: None,
            skill_unlock: None,
            quest: None,
            recovery: None,
            broken_pool: None,
        };
        write_log(&mut self.characters.economy_log, &rows);
        Ok(())
    }

    pub(super) fn collect(
        &mut self,
        actor: &ItemTxnRecord,
        claim: ClaimId,
    ) -> Result<(), MarketError> {
        let owner = actor.character;
        let Some(entry) = self
            .market
            .claims
            .get(&claim)
            .filter(|entry| entry.row.owner == owner)
            .cloned()
        else {
            return conflict(refusal::NO_CLAIM);
        };
        self.market.claims.remove(&claim);
        let gold = match entry.row.content {
            ClaimContent::Gold { gold, .. } => gold,
            ClaimContent::Item(_) => 0,
        };
        if actor.gold.map_or(0, |change| change.delta.get()) != gold {
            return conflict(refusal::NO_CLAIM);
        }
        let Some(serial) = entry.serial else {
            return Ok(());
        };
        let (stack, item) = self.goods(owner, serial, MARKET_CLAIM_CONTAINER.0)?;
        if item.expires_at.is_some_and(|end| end <= self.at) {
            return conflict(refusal::ENDED);
        }
        let characters = &mut self.characters;
        receive(characters, stack, stack.amount, owner, &actor.ops)
    }
}
