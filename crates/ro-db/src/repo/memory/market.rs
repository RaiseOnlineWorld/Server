//! The market in memory, with the rules of the Postgres repository ([`crate::repo::market`]): the same
//! records, whole or not at all, on the characters of a shared [`MemCharacterRepo`].
//!
//! A record works on a copy of both states and replaces them at its end, so a refusal halfway leaves
//! nothing behind. The goods lie in the characters' own state (containers 100 and 101), so a serial is
//! known wherever it is. A queued [`super::TxnFault`] of the character repository is taken as by any other
//! transaction. Differences from Postgres: `content` keys and the slot limits of a stall's zone are not
//! checked.

use std::collections::BTreeMap;
use std::future::Future;
use std::sync::{Arc, Mutex};

use ro_util::CharacterId;

use super::items::{
    INJECTED_LOST_ANSWER, INJECTED_REFUSAL, TxnFault, gold_after, slots_shared, step, store,
    stored, write_log,
};
use super::pieces::{pour, receive, send, take_out};
use super::{Characters, MemCharacterRepo, locked};
use crate::DbError;
use crate::repo::character::{CharacterItem, MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER};
use crate::repo::economy_log::EconomyLogEntry;
use crate::repo::item::{ItemTxnRecord, NO_CHARACTER, Place};
use crate::repo::market::{
    BoxEntry, ClaimContent, ClaimId, ClaimReason, ClaimRow, Destination, Goods, ListingId,
    ListingKind, ListingRow, MarketChange, MarketCommitted, MarketError, MarketRecord, MarketRepo,
    MarketRows, NewListing, Offer, PlaceRow, Sold, StallRow, refusal,
};
use crate::repo::pieces::{OTHER_ITEM, STACK_MISSED, Stack, taken};

/// A box entry without its goods, which lie with the characters.
#[derive(Debug, Clone)]
struct Entry {
    row: ClaimRow,
    serial: Option<i64>,
}

/// A listing without its goods.
#[derive(Debug, Clone)]
struct Listing {
    row: ListingRow,
    serial: Option<i64>,
}

#[derive(Debug, Clone, Default)]
struct Market {
    next_claim: i64,
    stalls: Vec<StallRow>,
    places: BTreeMap<CharacterId, PlaceRow>,
    listings: BTreeMap<ListingId, Listing>,
    claims: BTreeMap<ClaimId, Entry>,
}

/// The market in memory.
#[derive(Debug)]
pub struct MemMarketRepo {
    characters: Arc<MemCharacterRepo>,
    state: Mutex<Market>,
}

/// What a new box entry holds.
enum Put {
    /// The item with this serial, which lies in the box already.
    Goods(i64),
    /// Gold.
    Gold(i64),
    /// Gold of a sale, with the tax it paid.
    Price { gold: i64, tax: i64, sold: Sold },
}

/// The copies a record works on.
struct Work {
    characters: Characters,
    market: Market,
    at: jiff::Timestamp,
}

fn conflict<T>(what: &'static str) -> Result<T, MarketError> {
    Err(MarketError::Conflict(what))
}

fn slot_in(container: (i16, i32), slot_number: i32) -> Result<Place, MarketError> {
    if (0..container.1).contains(&slot_number) {
        Ok(Place {
            container: container.0,
            slot_number,
        })
    } else {
        Err(DbError::StoredValue("slot_number").into())
    }
}

impl Work {
    /// The item `serial` in `container` of `owner`.
    fn goods(
        &self,
        owner: CharacterId,
        serial: i64,
        container: i16,
    ) -> Result<(Stack, CharacterItem), MarketError> {
        stored(&self.characters.escrowed, &owner)
            .into_iter()
            .find(|item| item.serial == serial && item.container == container)
            .map(|item| {
                let stack = Stack {
                    character: owner,
                    at: Place {
                        container,
                        slot_number: item.slot_number,
                    },
                    serial,
                    amount: item.amount,
                };
                (stack, item)
            })
            .ok_or(MarketError::Conflict(STACK_MISSED))
    }

    /// The gold and the pending uses of the acting character.
    fn act(&mut self, actor: &ItemTxnRecord) -> Result<(), MarketError> {
        let Some((row, _)) = self
            .characters
            .rows
            .iter_mut()
            .find(|(row, deleted)| !*deleted && row.id == actor.character)
        else {
            return conflict(NO_CHARACTER);
        };
        if let Some(gold) = actor.gold {
            row.gold = gold_after(row.gold, gold)?;
        }
        let mut items = stored(&self.characters.held, &actor.character);
        for carried in &actor.carried {
            step(&mut items, &carried.op(), &|_| false)?;
        }
        store(&mut self.characters.held, actor.character, items);
        Ok(())
    }

    fn claim(
        &mut self,
        owner: CharacterId,
        reason: ClaimReason,
        content: Put,
        listing: ListingId,
    ) -> ClaimId {
        self.market.next_claim = self.market.next_claim.saturating_add(1);
        let id = ClaimId(self.market.next_claim);
        let (serial, gold, tax, sold) = match content {
            Put::Goods(serial) => (Some(serial), 0, 0, None),
            Put::Gold(gold) => (None, gold, 0, None),
            Put::Price { gold, tax, sold } => (None, gold, tax, Some(sold)),
        };
        self.market.claims.insert(
            id,
            Entry {
                serial,
                row: ClaimRow {
                    id,
                    owner,
                    reason,
                    content: ClaimContent::Gold { gold, tax },
                    listing: Some(listing),
                    sold,
                    created_at: self.at,
                },
            },
        );
        id
    }

    /// [`crate::repo::pieces::set_duration`] in memory.
    fn set_duration(&mut self, stack: Stack, duration: i32) -> Result<(), MarketError> {
        let items = super::pieces::shelf(&mut self.characters, stack.character, stack.at)?;
        let Some(item) = items.iter_mut().find(|item| {
            item.serial == stack.serial
                && item.container == stack.at.container
                && item.slot_number == stack.at.slot_number
        }) else {
            return conflict(STACK_MISSED);
        };
        item.duration = duration;
        Ok(())
    }

    /// The name and the race of `owner`: they come from the character, as with every read of its rows.
    fn who(&self, owner: CharacterId) -> Result<(String, i32), MarketError> {
        let mut rows = self.characters.rows.iter();
        rows.find(|(row, _)| row.id == owner)
            .map(|(row, _)| (row.name.clone(), row.race))
            .ok_or(MarketError::Conflict(NO_CHARACTER))
    }

    fn list(
        &mut self,
        actor: &ItemTxnRecord,
        stall: Option<&StallRow>,
        lines: &[NewListing],
    ) -> Result<(), MarketError> {
        let owner = actor.character;
        if let Some(stall) = stall {
            if self.market.stalls.iter().any(|s| s.owner == owner) {
                return conflict(refusal::STALL_STANDS);
            }
            let (name, race) = self.who(owner)?;
            self.market.stalls.push(StallRow {
                name,
                race,
                ..stall.clone()
            });
            self.market.stalls.sort_by_key(|s| s.owner);
        }
        let mut gives = actor.ops.iter();
        for line in lines {
            let (serial, escrow_gold) = match line.offer {
                Offer::Sale {
                    serial,
                    slot,
                    duration,
                } => {
                    let (stack, pieces) = gives
                        .next()
                        .and_then(|op| taken(owner, op))
                        .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
                    let to = slot_in(MARKET_ESCROW_CONTAINER, slot)?;
                    self.set_duration(stack, duration)?;
                    send(&mut self.characters, stack, pieces, serial, owner, to)?;
                    let (_, item) = self.goods(owner, serial, MARKET_ESCROW_CONTAINER.0)?;
                    if item.item_id != line.item_id || item.amount != line.amount {
                        return conflict(OTHER_ITEM);
                    }
                    (Some(serial), 0)
                }
                Offer::BuyOrder => (
                    None,
                    line.total()
                        .ok_or(MarketError::Conflict(refusal::NO_STEP))?,
                ),
            };
            if self.market.listings.contains_key(&line.id) {
                return conflict(refusal::LISTED);
            }
            let row = ListingRow {
                id: line.id,
                owner,
                kind: if serial.is_some() {
                    ListingKind::Sale
                } else {
                    ListingKind::BuyOrder
                },
                in_stall: stall.is_some(),
                item_id: line.item_id,
                unit_price: line.unit_price,
                amount_left: line.amount,
                escrow_gold,
                item: None,
                listed_at: self.at,
                expires_at: line.expires_at,
            };
            self.market
                .listings
                .insert(line.id, Listing { row, serial });
        }
        Ok(())
    }

    /// A listing the acting character can trade with, and the goods of a sale.
    fn open(
        &self,
        actor: CharacterId,
        listing: ListingId,
        kind: ListingKind,
        unit_price: i64,
        amount: i32,
    ) -> Result<(ListingRow, Option<Stack>), MarketError> {
        let Some(found) = self.market.listings.get(&listing) else {
            return conflict(refusal::NO_LISTING);
        };
        let row = found.row.clone();
        let goods = found
            .serial
            .map(|serial| self.goods(row.owner, serial, MARKET_ESCROW_CONTAINER.0))
            .transpose()?;
        let over = |end: Option<jiff::Timestamp>| end.is_some_and(|end| end <= self.at);
        if row.kind != kind {
            conflict(refusal::NO_LISTING)
        } else if row.owner == actor {
            conflict(refusal::OWN_LISTING)
        } else if row.unit_price != unit_price || row.amount_left < amount {
            conflict(refusal::LISTING_CHANGED)
        } else if over(row.expires_at)
            || goods
                .as_ref()
                .is_some_and(|(_, item)| over(item.expires_at))
        {
            conflict(refusal::ENDED)
        } else {
            Ok((row, goods.map(|(stack, _)| stack)))
        }
    }

    fn lower(&mut self, listing: ListingId, amount: i32) -> Result<(), MarketError> {
        let Some(found) = self.market.listings.get_mut(&listing) else {
            return conflict(refusal::NO_LISTING);
        };
        if found.row.amount_left == amount {
            self.market.listings.remove(&listing);
            return Ok(());
        }
        let row = &mut found.row;
        row.amount_left = row.amount_left.saturating_sub(amount);
        if row.kind == ListingKind::BuyOrder {
            row.escrow_gold = row
                .unit_price
                .checked_mul(i64::from(row.amount_left))
                .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
        }
        Ok(())
    }

    fn pay_out(
        &mut self,
        seller: CharacterId,
        unit_price: i64,
        tax: i64,
        listing: ListingId,
        (item_id, amount, partner): (i32, i32, CharacterId),
    ) -> Result<Option<(ClaimId, String)>, MarketError> {
        let gold = unit_price
            .checked_mul(i64::from(amount))
            .and_then(|total| total.checked_sub(tax))
            .ok_or(MarketError::Conflict(refusal::NO_STEP))?;
        if gold == 0 {
            return Ok(None);
        }
        let partner = self
            .characters
            .rows
            .iter()
            .find(|(row, _)| row.id == partner)
            .map(|(row, _)| row.name.clone())
            .ok_or(MarketError::Conflict(NO_CHARACTER))?;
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
    fn close(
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

    fn expire(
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
        };
        write_log(&mut self.characters.economy_log, &rows);
        Ok(())
    }

    fn collect(&mut self, actor: &ItemTxnRecord, claim: ClaimId) -> Result<(), MarketError> {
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

    fn change(&mut self, record: &MarketRecord) -> Result<MarketCommitted, MarketError> {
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
                },
                Some(actor),
            ) => {
                let buyer = actor.character;
                let kind = ListingKind::Sale;
                let (row, goods) = self.open(buyer, listing, kind, unit_price, amount)?;
                let goods = goods.ok_or(MarketError::Conflict(refusal::NO_LISTING))?;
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
                let paid = self.pay_out(row.owner, unit_price, tax, listing, sold)?;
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
                let paid = self.pay_out(seller, unit_price, tax, listing, sold)?;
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

impl MemMarketRepo {
    /// A market whose goods and gold are those of `characters`.
    pub fn new(characters: Arc<MemCharacterRepo>) -> Self {
        Self {
            characters,
            state: Mutex::new(Market::default()),
        }
    }

    fn apply_now(&self, record: &MarketRecord) -> Result<MarketCommitted, MarketError> {
        if !record.is_valid() {
            return conflict(refusal::NO_STEP);
        }
        let mut market = locked(&self.state);
        let mut characters = locked(&self.characters.state);
        let mut work = Work {
            characters: characters.clone(),
            market: market.clone(),
            at: record.at,
        };
        if let Some(actor) = &record.actor {
            work.act(actor)?;
        }
        let made = work.change(record)?;
        // The slot keys, checked once after every change (deferred in Postgres).
        let mut shelves = work.characters.held.iter().chain(&work.characters.escrowed);
        if shelves.any(|(_, items)| slots_shared(items)) {
            return conflict("the slot holds another item");
        }
        if let Some(actor) = &record.actor {
            write_log(&mut work.characters.economy_log, actor);
        }
        *characters = work.characters;
        *market = work.market;
        Ok(made)
    }

    /// What Postgres reads in one snapshot.
    fn rows(&self) -> Result<MarketRows, DbError> {
        let market = locked(&self.state);
        let characters = locked(&self.characters.state);
        let mut goods: BTreeMap<i64, CharacterItem> = characters
            .escrowed
            .iter()
            .flat_map(|(_, items)| items)
            .map(|item| (item.serial, item.clone()))
            .collect();
        let mut take = |serial: i64| {
            goods
                .remove(&serial)
                .ok_or(DbError::NoSuchRow("item of the market"))
        };
        let listings = market
            .listings
            .values()
            .map(|listing| {
                Ok(ListingRow {
                    item: listing.serial.map(&mut take).transpose()?,
                    ..listing.row.clone()
                })
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        let claims = market
            .claims
            .values()
            .map(|entry| {
                let mut row = entry.row.clone();
                if let Some(serial) = entry.serial {
                    row.content = ClaimContent::Item(Box::new(take(serial)?));
                }
                Ok(row)
            })
            .collect::<Result<Vec<_>, DbError>>()?;
        Ok(MarketRows {
            stalls: market.stalls.clone(),
            places: market.places.values().cloned().collect(),
            listings,
            claims,
            strays: goods.into_values().collect(),
        })
    }

    /// An entry of gold the clan's refund makes ([`super::clan`]).
    pub(super) fn add_gold(
        &self,
        owner: CharacterId,
        reason: ClaimReason,
        gold: i64,
        at: jiff::Timestamp,
    ) {
        let mut market = locked(&self.state);
        market.next_claim = market.next_claim.saturating_add(1);
        let id = ClaimId(market.next_claim);
        let row = ClaimRow {
            id,
            owner,
            reason,
            content: ClaimContent::Gold { gold, tax: 0 },
            listing: None,
            sold: None,
            created_at: at,
        };
        market.claims.insert(id, Entry { row, serial: None });
    }
}

impl MarketRepo for MemMarketRepo {
    fn load_all(&self) -> impl Future<Output = Result<MarketRows, DbError>> + Send {
        std::future::ready(self.rows())
    }

    fn listing(
        &self,
        id: ListingId,
    ) -> impl Future<Output = Result<Option<ListingRow>, DbError>> + Send {
        let found = self
            .rows()
            .map(|rows| rows.listings.into_iter().find(|listing| listing.id == id));
        std::future::ready(found)
    }

    fn claims(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<Vec<ClaimRow>, DbError>> + Send {
        let found = self.rows().map(|mut rows| {
            rows.claims.retain(|claim| claim.owner == character);
            rows.claims
        });
        std::future::ready(found)
    }

    fn holdings(
        &self,
        character: CharacterId,
    ) -> impl Future<Output = Result<MarketRows, DbError>> + Send {
        // A record in memory is applied whole before anything else is read: none runs meanwhile.
        let found = self.rows().map(|mut rows| {
            rows.stalls.retain(|stall| stall.owner == character);
            rows.places.retain(|place| place.owner == character);
            rows.listings.retain(|listing| listing.owner == character);
            rows.claims.retain(|claim| claim.owner == character);
            // A stray names no owner here.
            rows.strays.clear();
            rows
        });
        std::future::ready(found)
    }

    fn commit(
        &self,
        record: &MarketRecord,
    ) -> impl Future<Output = Result<MarketCommitted, MarketError>> + Send {
        let fault = locked(&self.characters.state).faults.pop_front();
        let result = match fault {
            None => self.apply_now(record),
            Some(TxnFault::Refuse) => conflict(INJECTED_REFUSAL),
            Some(TxnFault::LoseAnswer) => {
                // Whatever the record did, its answer does not arrive.
                let _ = self.apply_now(record);
                Err(MarketError::OutcomeUnknown(DbError::Connect(
                    INJECTED_LOST_ANSWER.to_owned(),
                )))
            }
        };
        std::future::ready(result)
    }
}
