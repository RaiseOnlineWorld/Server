//! The rows of the market in Postgres: a listing locked for a step, what a step takes out of it, and the
//! entries of the My Orders box.

use jiff::Timestamp;
use ro_util::CharacterId;

use super::record::{ClaimReason, ListingKind};
use super::{ClaimId, ListingId, MarketError};
use crate::DbError;
use crate::repo::character::{MARKET_CLAIM_CONTAINER, MARKET_ESCROW_CONTAINER};
use crate::repo::item::Place;
use crate::repo::pieces::{self, Stack};
use crate::repo::social::one_row;
use crate::repo::timestamp;

/// The conflict of a record that is no step of the market.
pub(crate) const NO_STEP: &str = "the record is no step of the market";
/// The conflict of a listing that is gone, belongs to another or is of the other kind.
pub(crate) const NO_LISTING: &str = "no such listing";
/// The conflict of a listing with another price or too few pieces.
pub(crate) const LISTING_CHANGED: &str = "the listing has another price or too few pieces";
/// The conflict of a locked listing whose pieces the write did not find: the check above it passed, so a second
/// guard caught what the lock should have kept out (P9-548: its own text tells the two guards apart).
pub(crate) const PIECES_MOVED: &str = "the locked listing does not hold the pieces the check saw";
/// The conflict of a listing or goods whose time has passed.
pub(crate) const ENDED: &str = "the time of the listing or of its goods has passed";
/// The conflict of a trade with one's own listing.
pub(crate) const OWN_LISTING: &str = "the listing is the character's own";
/// The conflict of an entry that is gone, another's or holds something else.
pub(crate) const NO_CLAIM: &str = "no such entry in the box";
/// The conflict of a listing number that exists.
pub(crate) const LISTED: &str = "the listing exists already";
/// The conflict of a second hired merchant.
pub(crate) const STALL_STANDS: &str = "the character has a hired merchant already";
/// The conflict of a merchant that is not there.
pub(crate) const NO_STALL: &str = "no such hired merchant";
/// P9-437: a merchant's goods go into the bag and a marketplace listing's into the box, never the other way.
pub(crate) const WRONG_PLACE: &str = "the goods go elsewhere";
/// The conflict of a line of a stall for whose goods no slot was given.
pub(crate) const NO_SLOT: &str = "no slot for the goods of a line";
/// The conflict of goods whose time has not passed.
pub(crate) const NOT_ENDED: &str = "the goods have time left";

pub(super) fn escrow(slot_number: i32) -> Place {
    Place {
        container: MARKET_ESCROW_CONTAINER.0,
        slot_number,
    }
}

pub(in crate::repo) fn in_box(slot_number: i32) -> Place {
    Place {
        container: MARKET_CLAIM_CONTAINER.0,
        slot_number,
    }
}

/// What the two sides agreed on.
#[derive(Clone, Copy)]
pub(super) struct Price {
    pub(super) unit_price: i64,
    pub(super) amount: i32,
    pub(super) tax: i64,
}

impl Price {
    pub(super) fn total(self) -> Result<i64, MarketError> {
        super::record::total(self.unit_price, self.amount).ok_or(MarketError::Conflict(NO_STEP))
    }
}

/// A listing as stored, its row locked until the transaction ends.
pub(super) struct Locked {
    pub(super) owner: CharacterId,
    pub(super) kind: ListingKind,
    pub(super) item_id: i32,
    pub(super) unit_price: i64,
    pub(super) amount_left: i32,
    pub(super) escrow_gold: i64,
    pub(super) expires_at: Option<Timestamp>,
    /// The goods of a sale and their own end.
    pub(super) goods: Option<(Stack, Option<Timestamp>)>,
    /// Sold by a hired merchant (P9-437).
    pub(super) in_stall: bool,
}

impl Locked {
    /// Refuses a listing that `actor` cannot trade with for `price` at `at`.
    pub(super) fn check(
        &self,
        actor: CharacterId,
        kind: ListingKind,
        price: Price,
        at: Timestamp,
    ) -> Result<(), MarketError> {
        let over = |end: Option<Timestamp>| end.is_some_and(|end| end <= at);
        if self.kind != kind {
            Err(MarketError::Conflict(NO_LISTING))
        } else if self.owner == actor {
            Err(MarketError::Conflict(OWN_LISTING))
        } else if self.unit_price != price.unit_price || self.amount_left < price.amount {
            Err(MarketError::Conflict(LISTING_CHANGED))
        } else if over(self.expires_at) || self.goods.is_some_and(|(_, end)| over(end)) {
            Err(MarketError::Conflict(ENDED))
        } else {
            Ok(())
        }
    }
}

pub(super) async fn lock_listing(
    tx: &mut sqlx::PgConnection,
    listing: ListingId,
) -> Result<Locked, MarketError> {
    let row = sqlx::query!(
        r#"SELECT character_id, kind, item_id, unit_price, amount_left, escrow_gold, item_serial,
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS expires_us,
                  stall_character_id IS NOT NULL AS "in_stall!"
           FROM game.market_listing WHERE market_listing_id = $1
           FOR UPDATE"#,
        listing.0
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or(MarketError::Conflict(NO_LISTING))?;
    let owner = CharacterId(row.character_id);
    let goods = match row.item_serial {
        Some(serial) => {
            let goods = goods_at(tx, owner, serial, MARKET_ESCROW_CONTAINER.0).await?;
            if goods.0.amount != row.amount_left {
                return Err(MarketError::Conflict(pieces::STACK_MISSED));
            }
            Some(goods)
        }
        None => None,
    };
    Ok(Locked {
        owner,
        kind: ListingKind::from_code(row.kind).ok_or(DbError::StoredValue("kind"))?,
        item_id: row.item_id,
        unit_price: row.unit_price,
        amount_left: row.amount_left,
        escrow_gold: row.escrow_gold,
        expires_at: row
            .expires_us
            .map(|us| timestamp("expires_at", us))
            .transpose()?,
        goods,
        in_stall: row.in_stall,
    })
}

/// The item `serial` in `container` of `owner`, with its own end.
pub(super) async fn goods_at(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    serial: i64,
    container: i16,
) -> Result<(Stack, Option<Timestamp>), MarketError> {
    let row = sqlx::query!(
        r#"SELECT s.slot_number, i.amount,
                  (extract(epoch FROM i.expires_at) * 1000000)::bigint AS expires_us
           FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
           WHERE s.item_serial = $1 AND s.character_id = $2 AND s.container = $3"#,
        serial,
        owner.0,
        container,
    )
    .fetch_optional(tx)
    .await?
    .ok_or(MarketError::Conflict(pieces::STACK_MISSED))?;
    let stack = Stack {
        character: owner,
        at: Place {
            container,
            slot_number: row.slot_number,
        },
        serial,
        amount: row.amount,
    };
    let end = row
        .expires_us
        .map(|us| timestamp("expires_at", us))
        .transpose()?;
    Ok((stack, end))
}

/// Takes `amount` pieces out of the locked listing; the row is deleted with the last one.
pub(super) async fn lower(
    tx: &mut sqlx::PgConnection,
    listing: ListingId,
    left: i32,
    amount: i32,
) -> Result<(), MarketError> {
    let done = if left == amount {
        sqlx::query!(
            "DELETE FROM game.market_listing WHERE market_listing_id = $1 AND amount_left = $2",
            listing.0,
            amount,
        )
        .execute(tx)
        .await?
    } else {
        // The deposit of a buy order follows its open pieces (market_listing_payload_check).
        sqlx::query!(
            "UPDATE game.market_listing
             SET amount_left = amount_left - $2,
                 escrow_gold = CASE WHEN item_serial IS NULL
                                    THEN escrow_gold - unit_price * $2 ELSE 0 END
             WHERE market_listing_id = $1 AND amount_left > $2",
            listing.0,
            amount,
        )
        .execute(tx)
        .await?
    };
    one_row(&done, PIECES_MOVED)
}

/// A new entry of gold in the box of `owner`. Also the clan's refund (`super::super::clan`).
pub(in crate::repo) async fn insert_claim(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    reason: ClaimReason,
    gold: i64,
    tax: i64,
    listing: Option<ListingId>,
    at: Timestamp,
) -> Result<ClaimId, MarketError> {
    let entry = sqlx::query_scalar!(
        "INSERT INTO game.market_claim
             (character_id, reason, item_serial, gold, tax, market_listing_id, created_at)
         VALUES ($1, $2, NULL, $3, $4, $5,
                 TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')
         RETURNING market_claim_id",
        owner.0,
        reason.code(),
        gold,
        tax,
        listing.map(|listing| listing.0),
        at.as_microsecond(),
    )
    .fetch_one(tx)
    .await?;
    Ok(ClaimId(entry))
}

/// A new entry for the item `serial`, which lies in the box of `owner` already and comes from no listing (the prize
/// of a lucky draw, K409 (9)).
pub(in crate::repo) async fn insert_item_claim(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    reason: ClaimReason,
    serial: i64,
    at: Timestamp,
) -> Result<ClaimId, MarketError> {
    let entry = sqlx::query_scalar!(
        "INSERT INTO game.market_claim
             (character_id, reason, item_serial, gold, tax, market_listing_id, created_at)
         VALUES ($1, $2, $3, 0, 0, NULL,
                 TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond')
         RETURNING market_claim_id",
        owner.0,
        reason.code(),
        serial,
        at.as_microsecond(),
    )
    .fetch_one(tx)
    .await?;
    Ok(ClaimId(entry))
}

/// The goods of a sale and who was its other side.
#[derive(Clone, Copy)]
pub(super) struct SoldTo {
    pub(super) item_id: i32,
    pub(super) amount: i32,
    pub(super) partner: CharacterId,
}

/// The entry of `gold` for `owner` out of the sale `sold`, and the name of its other side, which is kept as
/// it is now: the character may be renamed or deleted before the entry is taken. The gold of one listing
/// collects in one open entry, as goods do (K357 (6), P9-428): a later sale adds its gold, tax and pieces to
/// it and puts its buyer's name and time there (the newest, `guessed`). One listing never asks more gold than
/// its total, so the sum stays within what one entry holds.
pub(super) async fn insert_sold(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    (gold, tax): (i64, i64),
    listing: ListingId,
    sold: SoldTo,
    at: Timestamp,
) -> Result<(ClaimId, String), MarketError> {
    let joined = sqlx::query!(
        r#"UPDATE game.market_claim m
           SET gold = m.gold + $3, tax = m.tax + $4, sold_amount = m.sold_amount + $7,
               partner_name = c.name,
               created_at = TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond'
           FROM game.character c
           WHERE c.character_id = $8
             AND m.market_claim_id = (
                 SELECT market_claim_id FROM game.market_claim
                 WHERE character_id = $1 AND reason = $2 AND market_listing_id = $5
                   AND item_serial IS NULL AND sold_item_id IS NOT NULL
                 ORDER BY market_claim_id
                 LIMIT 1
                 FOR UPDATE)
           RETURNING m.market_claim_id, m.partner_name AS "partner_name!" "#,
        owner.0,
        ClaimReason::Sold.code(),
        gold,
        tax,
        listing.0,
        at.as_microsecond(),
        sold.amount,
        sold.partner.0,
    )
    .fetch_optional(&mut *tx)
    .await?;
    if let Some(joined) = joined {
        return Ok((ClaimId(joined.market_claim_id), joined.partner_name));
    }
    let entry = sqlx::query!(
        r#"INSERT INTO game.market_claim
               (character_id, reason, item_serial, gold, tax, market_listing_id, created_at,
                sold_item_id, sold_amount, partner_name)
           SELECT $1, $2, NULL, $3, $4, $5,
                  TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond', $7, $8, c.name
           FROM game.character c WHERE c.character_id = $9
           RETURNING market_claim_id, partner_name AS "partner_name!" "#,
        owner.0,
        ClaimReason::Sold.code(),
        gold,
        tax,
        listing.0,
        at.as_microsecond(),
        sold.item_id,
        sold.amount,
        sold.partner.0,
    )
    .fetch_one(tx)
    .await?;
    Ok((ClaimId(entry.market_claim_id), entry.partner_name))
}

/// A new entry for the item `serial`, which lies in the box of `owner` already.
pub(super) async fn insert_goods(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
    reason: ClaimReason,
    serial: i64,
    listing: ListingId,
    at: Timestamp,
) -> Result<ClaimId, MarketError> {
    let entry = sqlx::query_scalar!(
        "INSERT INTO game.market_claim
             (character_id, reason, item_serial, gold, tax, market_listing_id, created_at)
         VALUES ($1, $2, $3, 0, 0, $4,
                 TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond')
         RETURNING market_claim_id",
        owner.0,
        reason.code(),
        serial,
        listing.0,
        at.as_microsecond(),
    )
    .fetch_one(tx)
    .await?;
    Ok(ClaimId(entry))
}

pub(in crate::repo) async fn free_slot(
    tx: &mut sqlx::PgConnection,
    owner: CharacterId,
) -> Result<i32, MarketError> {
    sqlx::query_scalar!(
        r#"SELECT n AS "slot!" FROM generate_series(0, $3::int4 - 1) AS n
           WHERE NOT EXISTS (SELECT 1 FROM game.inventory_slot
                             WHERE character_id = $1 AND container = $2 AND slot_number = n)
           ORDER BY n LIMIT 1"#,
        owner.0,
        MARKET_CLAIM_CONTAINER.0,
        MARKET_CLAIM_CONTAINER.1,
    )
    .fetch_optional(tx)
    .await?
    .ok_or(MarketError::Conflict(NO_SLOT))
}

/// Deletes the entry `claim` (of `owner`, when one is named): its owner, gold and item.
pub(super) async fn take_claim(
    tx: &mut sqlx::PgConnection,
    claim: ClaimId,
    owner: Option<CharacterId>,
) -> Result<(CharacterId, i64, Option<i64>), MarketError> {
    let row = sqlx::query!(
        "DELETE FROM game.market_claim
         WHERE market_claim_id = $1 AND ($2::int8 IS NULL OR character_id = $2)
         RETURNING character_id, gold, item_serial",
        claim.0,
        owner.map(|owner| owner.0),
    )
    .fetch_optional(tx)
    .await?
    .ok_or(MarketError::Conflict(NO_CLAIM))?;
    Ok((CharacterId(row.character_id), row.gold, row.item_serial))
}
