//! Reads the market from Postgres.

use std::collections::HashMap;

use glam::IVec3;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::{
    ClaimContent, ClaimId, ClaimReason, ClaimRow, ListingId, ListingKind, ListingRow, MarketRows,
    PlaceRow, Sold, StallRow,
};
use crate::DbError;
use crate::repo::character::{CharacterItem, fetch_server_items};
use crate::repo::timestamp;

/// Every read of the transaction sees one snapshot.
const BEGIN_SNAPSHOT: &str = "BEGIN ISOLATION LEVEL REPEATABLE READ READ ONLY";

/// The merchants (or that of `owner`).
async fn stalls(
    conn: &mut sqlx::PgConnection,
    owner: Option<CharacterId>,
) -> Result<Vec<StallRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT s.character_id, s.zone_id, s.channel, s.position_x, s.position_y, s.position_z,
                  s.yaw, s.title, c.name, c.race,
                  (extract(epoch FROM s.opened_at) * 1000000)::bigint AS "opened_us!",
                  (extract(epoch FROM s.closes_at) * 1000000)::bigint AS "closes_us!"
           FROM game.market_stall s JOIN game.character c USING (character_id)
           WHERE $1::int8 IS NULL OR s.character_id = $1
           ORDER BY s.character_id"#,
        owner.map(|owner| owner.0),
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(StallRow {
                owner: CharacterId(r.character_id),
                zone_id: r.zone_id,
                channel: u16::try_from(r.channel).map_err(|_| DbError::StoredValue("channel"))?,
                position: IVec3::new(r.position_x, r.position_y, r.position_z),
                yaw: r.yaw,
                title: r.title,
                name: r.name,
                race: r.race,
                opened_at: timestamp("opened_at", r.opened_us)?,
                closes_at: timestamp("closes_at", r.closes_us)?,
            })
        })
        .collect()
}

/// The places of the orders' figures (or that of `owner`).
async fn places(
    conn: &mut sqlx::PgConnection,
    owner: Option<CharacterId>,
) -> Result<Vec<PlaceRow>, DbError> {
    let rows = sqlx::query!(
        "SELECT p.character_id, p.zone_id, p.channel, p.position_x, p.position_y, p.position_z,
                p.yaw, c.name, c.race
         FROM game.market_order_place p JOIN game.character c USING (character_id)
         WHERE $1::int8 IS NULL OR p.character_id = $1
         ORDER BY p.character_id",
        owner.map(|owner| owner.0),
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(PlaceRow {
                owner: CharacterId(r.character_id),
                zone_id: r.zone_id,
                channel: u16::try_from(r.channel).map_err(|_| DbError::StoredValue("channel"))?,
                position: IVec3::new(r.position_x, r.position_y, r.position_z),
                yaw: r.yaw,
                name: r.name,
                race: r.race,
            })
        })
        .collect()
}

/// The listings (or the one with `id`, or those of `owner`), each taking its goods out of `goods`.
async fn listings(
    conn: &mut sqlx::PgConnection,
    id: Option<ListingId>,
    owner: Option<CharacterId>,
    goods: &mut HashMap<i64, CharacterItem>,
) -> Result<Vec<ListingRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT market_listing_id, character_id, kind,
                  stall_character_id IS NOT NULL AS "in_stall!", item_id, unit_price, amount_left,
                  item_serial, escrow_gold,
                  (extract(epoch FROM listed_at) * 1000000)::bigint AS "listed_us!",
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS expires_us
           FROM game.market_listing
           WHERE ($1::int8 IS NULL OR market_listing_id = $1)
             AND ($2::int8 IS NULL OR character_id = $2)
           ORDER BY market_listing_id"#,
        id.map(|id| id.0),
        owner.map(|owner| owner.0),
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ListingRow {
                id: ListingId(r.market_listing_id),
                owner: CharacterId(r.character_id),
                kind: ListingKind::from_code(r.kind).ok_or(DbError::StoredValue("kind"))?,
                in_stall: r.in_stall,
                item_id: r.item_id,
                unit_price: r.unit_price,
                amount_left: r.amount_left,
                escrow_gold: r.escrow_gold,
                item: r
                    .item_serial
                    .map(|serial| {
                        goods
                            .remove(&serial)
                            .ok_or(DbError::NoSuchRow("item of a listing"))
                    })
                    .transpose()?,
                listed_at: timestamp("listed_at", r.listed_us)?,
                expires_at: r
                    .expires_us
                    .map(|us| timestamp("expires_at", us))
                    .transpose()?,
            })
        })
        .collect()
}

/// The box entries (or those of `owner`), each taking its item out of `goods`.
async fn box_entries(
    conn: &mut sqlx::PgConnection,
    owner: Option<CharacterId>,
    goods: &mut HashMap<i64, CharacterItem>,
) -> Result<Vec<ClaimRow>, DbError> {
    let rows = sqlx::query!(
        r#"SELECT market_claim_id, character_id, reason, item_serial, gold, tax, market_listing_id,
                  sold_item_id, sold_amount, partner_name,
                  (extract(epoch FROM created_at) * 1000000)::bigint AS "created_us!"
           FROM game.market_claim WHERE $1::int8 IS NULL OR character_id = $1
           ORDER BY market_claim_id"#,
        owner.map(|owner| owner.0),
    )
    .fetch_all(conn)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(ClaimRow {
                id: ClaimId(r.market_claim_id),
                owner: CharacterId(r.character_id),
                reason: ClaimReason::from_code(r.reason).ok_or(DbError::StoredValue("reason"))?,
                content: match r.item_serial {
                    Some(serial) => ClaimContent::Item(Box::new(
                        goods
                            .remove(&serial)
                            .ok_or(DbError::NoSuchRow("item of a box entry"))?,
                    )),
                    None => ClaimContent::Gold {
                        gold: r.gold,
                        tax: r.tax,
                    },
                },
                listing: r.market_listing_id.map(ListingId),
                // Item and pieces come with the buyer (`market_claim_sold_check`); a name alone says nothing
                // of a sale.
                sold: r.sold_item_id.zip(r.sold_amount).zip(r.partner_name).map(
                    |((item_id, amount), partner)| Sold {
                        item_id,
                        amount,
                        partner,
                    },
                ),
                created_at: timestamp("created_at", r.created_us)?,
            })
        })
        .collect()
}

/// The goods in the market's containers (or those of `owner`), by serial.
async fn goods(
    conn: &mut sqlx::PgConnection,
    owner: Option<CharacterId>,
) -> Result<HashMap<i64, CharacterItem>, DbError> {
    let items = fetch_server_items(conn, owner.map(|owner| owner.0), None, false).await?;
    Ok(items.into_iter().map(|item| (item.serial, item)).collect())
}

pub(super) async fn load_all(pool: PgPool) -> Result<MarketRows, DbError> {
    let mut tx = pool.begin_with(BEGIN_SNAPSHOT).await?;
    let rows = rows(&mut tx, None).await?;
    tx.commit().await?;
    Ok(rows)
}

/// The market (or what `owner` has in it), read on the snapshot of the transaction.
async fn rows(
    tx: &mut sqlx::PgConnection,
    owner: Option<CharacterId>,
) -> Result<MarketRows, DbError> {
    let mut goods = goods(tx, owner).await?;
    let stalls = stalls(tx, owner).await?;
    let places = places(tx, owner).await?;
    let listings = listings(tx, None, owner, &mut goods).await?;
    let claims = box_entries(tx, owner, &mut goods).await?;
    let mut strays: Vec<CharacterItem> = goods.into_values().collect();
    strays.sort_by_key(|item| item.serial);
    if !strays.is_empty() {
        tracing::error!(
            target: "db",
            count = strays.len(),
            "items in the market's containers that no listing and no box entry names"
        );
    }
    Ok(MarketRows {
        stalls,
        places,
        listings,
        claims,
        strays,
    })
}

pub(super) async fn listing(pool: PgPool, id: ListingId) -> Result<Option<ListingRow>, DbError> {
    let mut tx = pool.begin_with(BEGIN_SNAPSHOT).await?;
    let serial = sqlx::query_scalar!(
        "SELECT item_serial FROM game.market_listing WHERE market_listing_id = $1",
        id.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .flatten();
    let mut goods = HashMap::new();
    if let Some(serial) = serial {
        let items = fetch_server_items(&mut tx, None, Some(serial), false).await?;
        goods.extend(items.into_iter().map(|item| (item.serial, item)));
    }
    let mut rows = listings(&mut tx, Some(id), None, &mut goods).await?;
    tx.commit().await?;
    Ok(rows.pop())
}

pub(super) async fn claims(pool: PgPool, owner: CharacterId) -> Result<Vec<ClaimRow>, DbError> {
    let mut tx = pool.begin_with(BEGIN_SNAPSHOT).await?;
    let mut goods = goods(&mut tx, Some(owner)).await?;
    let rows = box_entries(&mut tx, Some(owner), &mut goods).await?;
    tx.commit().await?;
    Ok(rows)
}

/// Everything `owner` has in the market, once every record that changes it has ended. Such a record holds
/// one of these rows until its transaction ends, a commit whose connection broke included: the acting
/// character's, or that of the listing or the entry it changes. `FOR SHARE` waits for it. The rows are read
/// in a transaction of their own afterwards, whose snapshot is therefore younger than the record.
///
/// The locks are not held together with a wait for another: each statement is its own transaction, so
/// this read is part of no deadlock.
pub(super) async fn holdings(pool: PgPool, owner: CharacterId) -> Result<MarketRows, DbError> {
    sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM game.character WHERE character_id = $1 FOR SHARE"#,
        owner.0
    )
    .fetch_optional(&pool)
    .await?;
    sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM game.market_listing WHERE character_id = $1
           ORDER BY market_listing_id FOR SHARE"#,
        owner.0
    )
    .fetch_all(&pool)
    .await?;
    sqlx::query_scalar!(
        r#"SELECT 1 AS "one!" FROM game.market_claim WHERE character_id = $1
           ORDER BY market_claim_id FOR SHARE"#,
        owner.0
    )
    .fetch_all(&pool)
    .await?;
    let mut tx = pool.begin_with(BEGIN_SNAPSHOT).await?;
    let rows = rows(&mut tx, Some(owner)).await?;
    tx.commit().await?;
    Ok(rows)
}
