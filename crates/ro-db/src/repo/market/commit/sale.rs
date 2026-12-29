//! The steps that pay a seller: a purchase from a listing, the goods for an order, and the seller's gold
//! (P9-440: split from `commit.rs`).

use super::*;

pub(super) async fn buy(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    listing: ListingId,
    (price, reasons): (Price, SaleReasons),
    to: Destination,
    at: Timestamp,
) -> Result<MarketCommitted, MarketError> {
    let sale = lock_listing(tx, listing).await?;
    sale.check(actor.character, ListingKind::Sale, price, at)?;
    let (goods, _) = sale.goods.ok_or(MarketError::Conflict(NO_LISTING))?;
    // P9-437: the listing decides where the goods go, never the record.
    if matches!(to, Destination::Bag) != sale.in_stall {
        return Err(MarketError::Conflict(WRONG_PLACE));
    }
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
    let (gold, partner) = pay_out(tx, sale.owner, (price, reasons), listing, sold, at)
        .await?
        .unzip();
    Ok(MarketCommitted {
        goods: entry,
        gold,
        partner,
        closed: Vec::new(),
    })
}

pub(super) async fn fill(
    tx: &mut sqlx::PgConnection,
    actor: &ItemTxnRecord,
    (listing, flag): (ListingId, i16),
    (price, reasons): (Price, SaleReasons),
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
           WHERE item_serial = $1 AND item_id = $2 AND item_flag = $4
             AND (expires_at IS NULL
                  OR expires_at > TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond')"#,
        stack.serial,
        order.item_id,
        at.as_microsecond(),
        flag,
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
    let (gold, partner) = pay_out(tx, actor.character, (price, reasons), listing, sold, at)
        .await?
        .unzip();
    Ok(MarketCommitted {
        goods: entry,
        gold,
        partner,
        closed: Vec::new(),
    })
}

/// The seller's gold goes into its box: the price without the tax. Nothing left is no entry; then the price
/// and the tax are logged at once, as the entry's collection would log them (P9-430).
pub(super) async fn pay_out(
    tx: &mut sqlx::PgConnection,
    seller: CharacterId,
    (price, reasons): (Price, SaleReasons),
    listing: ListingId,
    sold: SoldTo,
    at: Timestamp,
) -> Result<Option<(ClaimId, String)>, MarketError> {
    let total = price.total()?;
    let gold = total
        .checked_sub(price.tax)
        .ok_or(MarketError::Conflict(NO_STEP))?;
    if gold == 0 {
        for entry in taken_by_tax(total, reasons) {
            economy_log::insert(tx, seller, at, None, &entry).await?;
        }
        return Ok(None);
    }
    insert_sold(tx, seller, (gold, price.tax), listing, sold, at)
        .await
        .map(Some)
}

/// The two log rows of a sale whose tax took the whole price `total` (P9-430): the price, and the tax that
/// takes it back. None for a sale of nothing.
pub(crate) fn taken_by_tax(
    total: i64,
    reasons: SaleReasons,
) -> impl Iterator<Item = EconomyLogEntry> {
    let price = std::num::NonZeroI64::new(total);
    let tax = price.and_then(|price| price.checked_neg());
    [(price, reasons.sold), (tax, reasons.tax)]
        .into_iter()
        .filter_map(|(delta, reason)| {
            Some(EconomyLogEntry::Gold {
                delta: delta?,
                reason,
            })
        })
}
