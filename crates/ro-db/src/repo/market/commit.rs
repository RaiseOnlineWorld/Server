//! Applies a market record in Postgres ([`super`] has the rules).

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::record::{BoxEntry, ClaimReason, Destination, Goods, ListingKind, MarketChange, Offer};
use super::rows::{
    ENDED, LISTED, NO_CLAIM, NO_LISTING, NO_SLOT, NO_STALL, NO_STEP, NOT_ENDED, Price,
    STALL_STANDS, SoldTo, escrow, free_slot, goods_at, in_box, insert_claim, insert_goods,
    insert_sold, lock_listing, lower, take_claim,
};
use super::{
    ClaimId, ListingId, MarketCommitted, MarketError, MarketRecord, NewListing, PlaceRow, StallRow,
};
use crate::DbError;
use crate::repo::character::MARKET_CLAIM_CONTAINER;
use crate::repo::economy_log::{self, EconomyLogEntry, ReasonCode};
use crate::repo::item::{ItemOpRecord, ItemTxnRecord};
use crate::repo::item_owner::Owners;
use crate::repo::item_pg;
use crate::repo::pieces::{self, Stack};
use crate::repo::social::one_row;
use crate::repo::{trade, violated_constraint};

/// Applies `record` in one database transaction.
pub(super) async fn apply(
    pool: PgPool,
    record: MarketRecord,
) -> Result<MarketCommitted, MarketError> {
    if !record.is_valid() {
        return Err(MarketError::Conflict(NO_STEP));
    }
    let mut tx = pool.begin().await?;
    item_pg::defer_slot_keys(&mut tx).await?;
    if let Some(actor) = &record.actor {
        // The acting character before its items and before the listing (the lock order).
        trade::lock_characters(&mut tx, &[actor.character]).await?;
        if let Some(gold) = actor.gold {
            item_pg::change_gold(&mut tx, actor.character.0, gold).await?;
        }
        let owners = Owners::of_character(actor.character.0);
        for carried in &actor.carried {
            item_pg::apply_op(&mut tx, owners, &carried.op()).await?;
        }
    }
    let made = step(&mut tx, &record).await?;
    item_pg::check_deferred_keys(&mut tx).await?;
    if let Some(actor) = &record.actor {
        item_pg::write_log(&mut tx, actor).await?;
    }
    item_pg::commit(tx).await?;
    Ok(made)
}

async fn step(
    tx: &mut sqlx::PgConnection,
    record: &MarketRecord,
) -> Result<MarketCommitted, MarketError> {
    let at = record.at;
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
                put_place(tx, place).await?;
            }
            list(tx, actor, stall.as_ref(), lines, at).await?;
            Ok(MarketCommitted::default())
        }
        (
            MarketChange::Buy {
                listing,
                unit_price,
                amount,
                tax,
                to,
            },
            Some(actor),
        ) => {
            let price = Price {
                unit_price: *unit_price,
                amount: *amount,
                tax: *tax,
            };
            buy(tx, actor, *listing, price, *to, at).await
        }
        (
            MarketChange::Fill {
                listing,
                unit_price,
                amount,
                tax,
                to,
            },
            Some(actor),
        ) => {
            let price = Price {
                unit_price: *unit_price,
                amount: *amount,
                tax: *tax,
            };
            fill(tx, actor, *listing, price, *to, at).await
        }
        (MarketChange::Collect { claim }, Some(actor)) => {
            collect(tx, actor, *claim, at).await?;
            Ok(MarketCommitted::default())
        }
        (
            MarketChange::Close {
                listing,
                owner,
                reason,
                slot,
            },
            None,
        ) => close_listing(tx, *listing, *owner, *reason, Some(*slot), at).await,
        (
            MarketChange::CloseStall {
                owner,
                reason,
                slots,
            },
            None,
        ) => close_stall(tx, *owner, *reason, slots, at).await,
        (
            MarketChange::ExpireGoods {
                goods,
                returned,
                ended,
            },
            None,
        ) => {
            expire(tx, *goods, *returned, *ended, at).await?;
            Ok(MarketCommitted::default())
        }
        _ => Err(MarketError::Conflict(NO_STEP)),
    }
}

async fn list(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    stall: Option<&StallRow>,
    lines: &[NewListing],
    at: Timestamp,
) -> Result<(), MarketError> {
    let owner = actor.character;
    if let Some(stall) = stall {
        insert_stall(tx, stall).await?;
    }
    let mut gives = actor.ops.iter();
    for line in lines {
        let (serial, deposit) = match line.offer {
            Offer::Sale {
                serial,
                slot,
                duration,
            } => {
                let (stack, pieces) = gives
                    .next()
                    .and_then(|op| pieces::taken(owner, op))
                    .ok_or(MarketError::Conflict(NO_STEP))?;
                pieces::set_duration(tx, stack, duration).await?;
                pieces::send(tx, stack, pieces, serial, owner, escrow(slot)).await?;
                (Some(serial), 0)
            }
            Offer::BuyOrder => (None, line.total().ok_or(MarketError::Conflict(NO_STEP))?),
        };
        let kind = if serial.is_some() {
            ListingKind::Sale
        } else {
            ListingKind::BuyOrder
        };
        // The item number and the pieces of a sale are the stored item's.
        let done = sqlx::query!(
            "INSERT INTO game.market_listing
                 (market_listing_id, character_id, kind, stall_character_id, item_id, unit_price,
                  amount_left, item_serial, escrow_gold, listed_at, expires_at)
             SELECT $1::int8, $2::int8, $3::int2, $4::int8, $5::int4, $6::int8, $7::int4, $8::int8,
                    $9::int8, TIMESTAMPTZ 'epoch' + $10::int8 * INTERVAL '1 microsecond',
                    TIMESTAMPTZ 'epoch' + $11::int8 * INTERVAL '1 microsecond'
             WHERE $8::int8 IS NULL
                OR EXISTS (SELECT 1 FROM game.item_instance
                           WHERE item_serial = $8 AND item_id = $5 AND amount = $7)",
            line.id.0,
            owner.0,
            kind.code(),
            stall.map(|stall| stall.owner.0),
            line.item_id,
            line.unit_price,
            line.amount,
            serial,
            deposit,
            at.as_microsecond(),
            line.expires_at.map(|end| end.as_microsecond()),
        )
        .execute(&mut *tx)
        .await
        .map_err(|error| match violated_constraint(&error) {
            Some("market_listing_pkey") => MarketError::Conflict(LISTED),
            _ => MarketError::from(error),
        })?;
        one_row(&done, pieces::OTHER_ITEM)?;
    }
    Ok(())
}

async fn put_place(tx: &mut sqlx::PgConnection, place: &PlaceRow) -> Result<(), MarketError> {
    let channel = i16::try_from(place.channel).map_err(|_| DbError::StoredValue("channel"))?;
    sqlx::query!(
        "INSERT INTO game.market_order_place
             (character_id, zone_id, channel, position_x, position_y, position_z, yaw)
         VALUES ($1, $2, $3, $4, $5, $6, $7)
         ON CONFLICT (character_id) DO UPDATE
         SET zone_id = excluded.zone_id, channel = excluded.channel,
             position_x = excluded.position_x, position_y = excluded.position_y,
             position_z = excluded.position_z, yaw = excluded.yaw",
        place.owner.0,
        place.zone_id,
        channel,
        place.position.x,
        place.position.y,
        place.position.z,
        place.yaw,
    )
    .execute(tx)
    .await?;
    Ok(())
}

async fn insert_stall(tx: &mut sqlx::PgConnection, stall: &StallRow) -> Result<(), MarketError> {
    let channel = i16::try_from(stall.channel).map_err(|_| DbError::StoredValue("channel"))?;
    sqlx::query!(
        "INSERT INTO game.market_stall
             (character_id, zone_id, channel, position_x, position_y, position_z, yaw, title,
              opened_at, closes_at)
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8,
                 TIMESTAMPTZ 'epoch' + $9::int8 * INTERVAL '1 microsecond',
                 TIMESTAMPTZ 'epoch' + $10::int8 * INTERVAL '1 microsecond')",
        stall.owner.0,
        stall.zone_id,
        channel,
        stall.position.x,
        stall.position.y,
        stall.position.z,
        stall.yaw,
        stall.title,
        stall.opened_at.as_microsecond(),
        stall.closes_at.as_microsecond(),
    )
    .execute(tx)
    .await
    .map_err(|error| match violated_constraint(&error) {
        Some("market_stall_pkey") => MarketError::Conflict(STALL_STANDS),
        _ => MarketError::from(error),
    })?;
    Ok(())
}

async fn buy(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    listing: ListingId,
    price: Price,
    to: Destination,
    at: Timestamp,
) -> Result<MarketCommitted, MarketError> {
    let sale = lock_listing(tx, listing).await?;
    sale.check(actor.character, ListingKind::Sale, price, at)?;
    let (goods, _) = sale.goods.ok_or(MarketError::Conflict(NO_LISTING))?;
    lower(tx, listing, sale.amount_left, price.amount).await?;
    let entry = match to {
        Destination::Bag => {
            pieces::receive(tx, goods, price.amount, actor.character, &actor.ops).await?;
            None
        }
        Destination::Box { slot, serial } => {
            let to = in_box(slot);
            pieces::send(tx, goods, price.amount, serial, actor.character, to).await?;
            let bought = ClaimReason::Bought;
            Some(insert_goods(tx, actor.character, bought, serial, listing, at).await?)
        }
    };
    let sold = SoldTo {
        item_id: sale.item_id,
        amount: price.amount,
        partner: actor.character,
    };
    let (gold, partner) = pay_out(tx, sale.owner, price, listing, sold, at)
        .await?
        .unzip();
    Ok(MarketCommitted {
        goods: entry,
        gold,
        partner,
        closed: Vec::new(),
    })
}

async fn fill(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    listing: ListingId,
    price: Price,
    to: BoxEntry,
    at: Timestamp,
) -> Result<MarketCommitted, MarketError> {
    let order = lock_listing(tx, listing).await?;
    order.check(actor.character, ListingKind::BuyOrder, price, at)?;
    let (stack, given) = actor
        .ops
        .first()
        .and_then(|op| pieces::taken(actor.character, op))
        .ok_or(MarketError::Conflict(NO_STEP))?;
    let same = sqlx::query_scalar!(
        r#"SELECT count(*) AS "same!" FROM game.item_instance
           WHERE item_serial = $1 AND item_id = $2
             AND (expires_at IS NULL
                  OR expires_at > TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond')"#,
        stack.serial,
        order.item_id,
        at.as_microsecond(),
    )
    .fetch_one(&mut *tx)
    .await?;
    if same != 1 {
        return Err(MarketError::Conflict(pieces::OTHER_ITEM));
    }
    lower(tx, listing, order.amount_left, price.amount).await?;
    let entry = match to {
        BoxEntry::New {
            slot,
            serial,
            duration,
        } => {
            pieces::set_duration(tx, stack, duration).await?;
            pieces::send(tx, stack, given, serial, order.owner, in_box(slot)).await?;
            let bought = ClaimReason::Bought;
            Some(insert_goods(tx, order.owner, bought, serial, listing, at).await?)
        }
        BoxEntry::Join {
            claim,
            slot,
            serial,
            from,
        } => {
            // The entry is locked, so its owner cannot take it in between.
            sqlx::query_scalar!(
                "SELECT market_claim_id FROM game.market_claim
                 WHERE market_claim_id = $1 AND character_id = $2 AND item_serial = $3
                 FOR UPDATE",
                claim.0,
                order.owner.0,
                serial,
            )
            .fetch_optional(&mut *tx)
            .await?
            .ok_or(MarketError::Conflict(NO_CLAIM))?;
            let into = Stack {
                character: order.owner,
                at: in_box(slot),
                serial,
                amount: from,
            };
            pieces::pour(tx, stack, given, into).await?;
            None
        }
    };
    let sold = SoldTo {
        item_id: order.item_id,
        amount: price.amount,
        partner: order.owner,
    };
    let (gold, partner) = pay_out(tx, actor.character, price, listing, sold, at)
        .await?
        .unzip();
    Ok(MarketCommitted {
        goods: entry,
        gold,
        partner,
        closed: Vec::new(),
    })
}

/// The seller's gold goes into its box: the price without the tax. Nothing left is no entry.
async fn pay_out(
    tx: &mut sqlx::PgConnection,
    seller: CharacterId,
    price: Price,
    listing: ListingId,
    sold: SoldTo,
    at: Timestamp,
) -> Result<Option<(ClaimId, String)>, MarketError> {
    let gold = price
        .total()?
        .checked_sub(price.tax)
        .ok_or(MarketError::Conflict(NO_STEP))?;
    if gold == 0 {
        return Ok(None);
    }
    insert_sold(tx, seller, (gold, price.tax), listing, sold, at)
        .await
        .map(Some)
}

/// Ends the listing `listing` of `owner`: what its row holds goes to the owner's box. `slot`: the slot in
/// the box for goods, `None` for the lowest free one (a deleted character, `super::super::delete`).
pub(in crate::repo) async fn close_listing(
    tx: &mut sqlx::PgConnection,
    listing: ListingId,
    owner: CharacterId,
    reason: ClaimReason,
    slot: Option<i32>,
    at: Timestamp,
) -> Result<MarketCommitted, MarketError> {
    let closed = lock_listing(tx, listing).await?;
    if closed.owner != owner {
        return Err(MarketError::Conflict(NO_LISTING));
    }
    lower(tx, listing, closed.amount_left, closed.amount_left).await?;
    match closed.goods {
        Some((goods, _)) => {
            let slot = match slot {
                Some(slot) => slot,
                None => free_slot(tx, owner).await?,
            };
            pieces::hand_over(tx, goods, owner, in_box(slot)).await?;
            let entry = insert_goods(tx, owner, reason, goods.serial, listing, at).await?;
            Ok(MarketCommitted {
                goods: Some(entry),
                ..MarketCommitted::default()
            })
        }
        None => {
            let gold = closed.escrow_gold;
            let entry = insert_claim(tx, owner, reason, gold, 0, Some(listing), at).await?;
            Ok(MarketCommitted {
                gold: Some(entry),
                ..MarketCommitted::default()
            })
        }
    }
}

async fn close_stall(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    reason: ClaimReason,
    slots: &[(ListingId, i32)],
    at: Timestamp,
) -> Result<MarketCommitted, MarketError> {
    let lines = sqlx::query!(
        r#"SELECT market_listing_id, item_serial IS NOT NULL AS "sells!"
           FROM game.market_listing WHERE stall_character_id = $1
           ORDER BY market_listing_id FOR UPDATE"#,
        owner.0
    )
    .fetch_all(&mut *tx)
    .await?;
    let mut closed = Vec::new();
    for line in lines {
        let listing = ListingId(line.market_listing_id);
        let slot = slots.iter().find(|(id, _)| *id == listing).map(|(_, s)| *s);
        if line.sells && slot.is_none() {
            return Err(MarketError::Conflict(NO_SLOT));
        }
        let made = close_listing(tx, listing, owner, reason, slot, at).await?;
        closed.extend(made.goods.or(made.gold).map(|entry| (listing, entry)));
    }
    let done = sqlx::query!(
        "DELETE FROM game.market_stall WHERE character_id = $1",
        owner.0
    )
    .execute(tx)
    .await?;
    one_row(&done, NO_STALL)?;
    Ok(MarketCommitted {
        closed,
        ..MarketCommitted::default()
    })
}

async fn collect(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    claim: ClaimId,
    at: Timestamp,
) -> Result<(), MarketError> {
    let (owner, gold, serial) = take_claim(tx, claim, Some(actor.character)).await?;
    // The gold was added before; it must be the entry's.
    if actor.gold.map_or(0, |change| change.delta.get()) != gold {
        return Err(MarketError::Conflict(NO_CLAIM));
    }
    let Some(serial) = serial else {
        return Ok(());
    };
    let (goods, end) = goods_at(tx, owner, serial, MARKET_CLAIM_CONTAINER.0).await?;
    if end.is_some_and(|end| end <= at) {
        return Err(MarketError::Conflict(ENDED));
    }
    pieces::receive(tx, goods, goods.amount, owner, &actor.ops).await?;
    Ok(())
}

async fn expire(
    tx: &mut sqlx::PgConnection,
    goods: Goods,
    returned: ReasonCode,
    ended: ReasonCode,
    at: Timestamp,
) -> Result<(), MarketError> {
    let (stack, end) = match goods {
        Goods::Listing(listing) => {
            let sale = lock_listing(tx, listing).await?;
            let goods = sale.goods.ok_or(MarketError::Conflict(NO_LISTING))?;
            lower(tx, listing, sale.amount_left, sale.amount_left).await?;
            goods
        }
        Goods::Claim(claim) => {
            let (owner, _, serial) = take_claim(tx, claim, None).await?;
            let serial = serial.ok_or(MarketError::Conflict(NO_CLAIM))?;
            goods_at(tx, owner, serial, MARKET_CLAIM_CONTAINER.0).await?
        }
    };
    if end.is_none_or(|end| end > at) {
        return Err(MarketError::Conflict(NOT_ENDED));
    }
    let item_id = sqlx::query_scalar!(
        "SELECT item_id FROM game.item_instance WHERE item_serial = $1",
        stack.serial
    )
    .fetch_one(&mut *tx)
    .await?;
    let owners = Owners::of_character(stack.character.0);
    let delete = ItemOpRecord::Delete {
        at: stack.at,
        serial: stack.serial,
        amount: stack.amount,
    };
    item_pg::apply_op(tx, owners, &delete).await?;
    // The pieces left the bag when they were listed or were never in it: they come back and end, so the
    // sum of the character's rows stays what it carries.
    for (amount, reason) in ended_rows(stack.amount, returned, ended) {
        let entry = EconomyLogEntry::Item {
            serial: stack.serial,
            item_id,
            amount,
            reason,
        };
        economy_log::insert(tx, stack.character, at, None, &entry).await?;
    }
    Ok(())
}

/// The two log rows of goods that ended in the market's hands.
pub(crate) fn ended_rows(
    amount: i32,
    returned: ReasonCode,
    ended: ReasonCode,
) -> impl Iterator<Item = (std::num::NonZeroI32, ReasonCode)> {
    [(Some(amount), returned), (amount.checked_neg(), ended)]
        .into_iter()
        .filter_map(|(amount, reason)| Some((std::num::NonZeroI32::new(amount?)?, reason)))
}
