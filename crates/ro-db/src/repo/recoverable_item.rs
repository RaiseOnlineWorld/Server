//! Items kept for a buy-back (K319, `game.recoverable_item`, `docs/data/tables/recoverable_item.md`): what a
//! character sold to an NPC or lost in a failed upgrade, until it is claimed once.
//!
//! **Writes** ride the item transaction that removes or gives back the item ([`super::item::ItemTxnRecord::recovery`]):
//! [`RecoveryWrite::Keep`] inserts the rows in the database transaction of the sale or of the failed upgrade,
//! [`RecoveryWrite::Claim`] marks one row claimed in the transaction that gives the item back. The mark is a
//! conditional update (`claimed_at IS NULL`, the row is the character's and was kept after the oldest time still
//! served); when it changes no row the whole transaction is refused with [`RECOVERY_NOT_CLAIMABLE`], so a row is
//! bought back once even when two claims race (spec 11.4).
//!
//! **Reads** happen only when a window asks ([`RecoverableItems::kept`], K171).

use std::future::Future;

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::Row;

use super::character::ItemRune;
use super::item::{ItemRepoError, NewItemRow};
use super::timestamp;
use crate::DbError;

/// The conflict of a claim of a row that is not the character's, was claimed already or is too old.
pub const RECOVERY_NOT_CLAIMABLE: &str =
    "the kept item is not the character's, was claimed already or is too old";

/// Where a kept item comes from (`game.recoverable_item.source`), and so which window lists it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RecoverableSource {
    /// Sold to an NPC: the item-recovery window (`item-recovery`).
    Sold,
    /// Destroyed by a failed upgrade: the Gift of Reclamation window (`item-failed-pool`).
    LostInUpgrade,
}

impl RecoverableSource {
    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Sold => 1,
            Self::LostInUpgrade => 2,
        }
    }

    /// The source of a stored code.
    pub const fn from_code(code: i16) -> Option<Self> {
        match code {
            1 => Some(Self::Sold),
            2 => Some(Self::LostInUpgrade),
            _ => None,
        }
    }
}

/// An item a transaction removes and keeps.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KeptItem {
    /// Why it is kept.
    pub source: RecoverableSource,
    /// The item as it was removed, `amount` the pieces sold or lost; `serial` is the serial it had.
    pub item: NewItemRow,
    /// The gold the sale paid for these pieces; 0 for a loss.
    pub sale_price: i64,
    /// The gold a claim costs.
    pub price: i64,
}

/// What an item transaction writes of the kept items.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RecoveryWrite {
    /// Keeps these items for the transaction's character, kept at the transaction's time.
    Keep(Vec<KeptItem>),
    /// Marks the kept item `id` claimed at the transaction's time: refused with [`RECOVERY_NOT_CLAIMABLE`]
    /// unless it is the transaction's character's, is not claimed and was kept after `kept_after`.
    Claim {
        /// `recoverable_item_id`.
        id: i64,
        /// The oldest time still served (exclusive).
        kept_after: Timestamp,
    },
}

/// A kept item as a window lists it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RecoverableItem {
    /// `recoverable_item_id`: what a claim names.
    pub id: i64,
    /// The item, its prices and its source.
    pub kept: KeptItem,
    /// When it was kept.
    pub kept_at: Timestamp,
    /// When it was claimed; `None` = not yet.
    pub claimed_at: Option<Timestamp>,
}

/// Reads the kept items.
pub trait RecoverableItems: Send + Sync {
    /// The items of `character` from `source` kept after `kept_after`, newest first, at most `limit`;
    /// claimed ones included.
    fn kept(
        &self,
        character: CharacterId,
        source: RecoverableSource,
        kept_after: Timestamp,
        limit: i64,
    ) -> impl Future<Output = Result<Vec<RecoverableItem>, DbError>> + Send;
}

/// The columns of an item and its runes, in the order of [`bind_item`] and [`item_of`].
const ITEM_COLUMNS: &str = "item_serial, item_id, amount, duration, remaining_rental_time, expires_at, \
     item_flag, is_test_shop_item, \
     is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value, rune1_limited_slot, rune1_flag, rune1_expires_at, \
     is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value, rune2_limited_slot, rune2_flag, rune2_expires_at, \
     is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value, rune3_limited_slot, rune3_flag, rune3_expires_at, \
     is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value, rune4_limited_slot, rune4_flag, rune4_expires_at";

/// A `timestamptz` placeholder written as microseconds since the epoch.
fn at(n: usize) -> String {
    format!("TIMESTAMPTZ 'epoch' + ${n}::bigint * INTERVAL '1 microsecond'")
}

/// The insert of one kept item: `$1` character, `$2` source, `$3..=$38` the item, `$39` sale price, `$40` price,
/// `$41` kept at.
fn insert_sql() -> String {
    let plain = |range: std::ops::RangeInclusive<usize>| range.map(|n| format!("${n}"));
    let runes = (0..4).flat_map(|rune| {
        let first = 11 + rune * 7;
        plain(first..=first + 5).chain(std::iter::once(at(first + 6)))
    });
    let values = plain(1..=7)
        .chain(std::iter::once(at(8)))
        .chain(plain(9..=10))
        .chain(runes)
        .chain(plain(39..=40))
        .chain(std::iter::once(at(41)))
        .collect::<Vec<_>>();
    format!(
        "INSERT INTO game.recoverable_item (character_id, source, {ITEM_COLUMNS}, sale_price, price, kept_at) \
         VALUES ({})",
        values.join(", ")
    )
}

/// Binds the item of `kept` in the order of [`ITEM_COLUMNS`].
fn bind_item<'q>(
    query: sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments>,
    item: &NewItemRow,
) -> sqlx::query::Query<'q, sqlx::Postgres, sqlx::postgres::PgArguments> {
    let micros = |at: Option<Timestamp>| at.map(|t| t.as_microsecond());
    let mut query = query
        .bind(item.serial)
        .bind(item.item_id)
        .bind(item.amount)
        .bind(item.duration)
        .bind(item.remaining_rental_time)
        .bind(micros(item.expires_at))
        .bind(item.item_flag)
        .bind(item.is_test_shop_item);
    for rune in &item.runes {
        query = query
            .bind(rune.is_empty)
            .bind(rune.is_open)
            .bind(rune.kind)
            .bind(rune.value)
            .bind(rune.limited_slot)
            .bind(rune.flag)
            .bind(micros(rune.expires_at));
    }
    query
}

/// Writes `write` for `character` in the transaction `tx`, at `now`.
pub(super) async fn write(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    write: &RecoveryWrite,
    now: Timestamp,
) -> Result<(), ItemRepoError> {
    match write {
        RecoveryWrite::Keep(items) => {
            let sql = insert_sql();
            for kept in items {
                let query = sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
                    .bind(character.0)
                    .bind(kept.source.code());
                bind_item(query, &kept.item)
                    .bind(kept.sale_price)
                    .bind(kept.price)
                    .bind(now.as_microsecond())
                    .execute(&mut *tx)
                    .await?;
            }
            Ok(())
        }
        RecoveryWrite::Claim { id, kept_after } => {
            let done = sqlx::query(
                "UPDATE game.recoverable_item
                 SET claimed_at = TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond'
                 WHERE recoverable_item_id = $1 AND character_id = $2 AND claimed_at IS NULL
                   AND kept_at > TIMESTAMPTZ 'epoch' + $4::bigint * INTERVAL '1 microsecond'",
            )
            .bind(*id)
            .bind(character.0)
            .bind(now.as_microsecond())
            .bind(kept_after.as_microsecond())
            .execute(&mut *tx)
            .await?;
            if done.rows_affected() == 1 {
                Ok(())
            } else {
                Err(ItemRepoError::Conflict(RECOVERY_NOT_CLAIMABLE))
            }
        }
    }
}

/// The read of [`RecoverableItems::kept`]: `$1` character, `$2` source, `$3` kept after, `$4` limit.
fn select_sql() -> String {
    let micros =
        |column: &str| format!("(extract(epoch FROM {column}) * 1000000)::bigint AS {column}");
    let columns = ITEM_COLUMNS
        .split(", ")
        .map(|column| {
            if column.ends_with("expires_at") {
                micros(column)
            } else {
                column.to_owned()
            }
        })
        .collect::<Vec<_>>()
        .join(", ");
    format!(
        "SELECT recoverable_item_id, source, {columns}, sale_price, price, {}, {} \
         FROM game.recoverable_item \
         WHERE character_id = $1 AND source = $2 \
           AND kept_at > TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond' \
         ORDER BY kept_at DESC, recoverable_item_id DESC LIMIT $4",
        micros("kept_at"),
        micros("claimed_at"),
    )
}

/// A stored timestamp column read as microseconds; `None` for NULL.
fn optional_time(
    row: &sqlx::postgres::PgRow,
    column: &'static str,
) -> Result<Option<Timestamp>, DbError> {
    let micros: Option<i64> = row
        .try_get(column)
        .map_err(|_| DbError::StoredValue(column))?;
    micros.map(|micros| timestamp(column, micros)).transpose()
}

/// The item of a row read with [`select_sql`].
fn item_of(row: &sqlx::postgres::PgRow) -> Result<NewItemRow, DbError> {
    fn get<'r, T: sqlx::Decode<'r, sqlx::Postgres> + sqlx::Type<sqlx::Postgres>>(
        row: &'r sqlx::postgres::PgRow,
        column: &'static str,
    ) -> Result<T, DbError> {
        row.try_get(column)
            .map_err(|_| DbError::StoredValue(column))
    }
    const RUNES: [[&str; 7]; 4] = [
        [
            "is_rune1_slot_empty",
            "is_rune1_slot_open",
            "rune1_type",
            "rune1_value",
            "rune1_limited_slot",
            "rune1_flag",
            "rune1_expires_at",
        ],
        [
            "is_rune2_slot_empty",
            "is_rune2_slot_open",
            "rune2_type",
            "rune2_value",
            "rune2_limited_slot",
            "rune2_flag",
            "rune2_expires_at",
        ],
        [
            "is_rune3_slot_empty",
            "is_rune3_slot_open",
            "rune3_type",
            "rune3_value",
            "rune3_limited_slot",
            "rune3_flag",
            "rune3_expires_at",
        ],
        [
            "is_rune4_slot_empty",
            "is_rune4_slot_open",
            "rune4_type",
            "rune4_value",
            "rune4_limited_slot",
            "rune4_flag",
            "rune4_expires_at",
        ],
    ];
    let mut runes = [ItemRune::default(); 4];
    for (rune, [empty, open, kind, value, limited, flag, expires]) in runes.iter_mut().zip(RUNES) {
        *rune = ItemRune {
            is_empty: get(row, empty)?,
            is_open: get(row, open)?,
            kind: get(row, kind)?,
            value: get(row, value)?,
            limited_slot: get(row, limited)?,
            flag: get(row, flag)?,
            expires_at: optional_time(row, expires)?,
        };
    }
    Ok(NewItemRow {
        serial: get(row, "item_serial")?,
        item_id: get(row, "item_id")?,
        amount: get(row, "amount")?,
        duration: get(row, "duration")?,
        remaining_rental_time: get(row, "remaining_rental_time")?,
        expires_at: optional_time(row, "expires_at")?,
        item_flag: get(row, "item_flag")?,
        is_test_shop_item: get(row, "is_test_shop_item")?,
        runes,
    })
}

/// [`RecoverableItems::kept`] in Postgres.
pub(super) async fn kept(
    pool: &sqlx::PgPool,
    character: CharacterId,
    source: RecoverableSource,
    kept_after: Timestamp,
    limit: i64,
) -> Result<Vec<RecoverableItem>, DbError> {
    let sql = select_sql();
    let rows = sqlx::query(sqlx::AssertSqlSafe(sql.clone()))
        .bind(character.0)
        .bind(source.code())
        .bind(kept_after.as_microsecond())
        .bind(limit)
        .fetch_all(pool)
        .await?;
    rows.iter()
        .map(|row| {
            let code: i16 = row
                .try_get("source")
                .map_err(|_| DbError::StoredValue("source"))?;
            let kept_at = optional_time(row, "kept_at")?.ok_or(DbError::StoredValue("kept_at"))?;
            Ok(RecoverableItem {
                id: row
                    .try_get("recoverable_item_id")
                    .map_err(|_| DbError::StoredValue("recoverable_item_id"))?,
                kept: KeptItem {
                    source: RecoverableSource::from_code(code)
                        .ok_or(DbError::StoredValue("source"))?,
                    item: item_of(row)?,
                    sale_price: row
                        .try_get("sale_price")
                        .map_err(|_| DbError::StoredValue("sale_price"))?,
                    price: row
                        .try_get("price")
                        .map_err(|_| DbError::StoredValue("price"))?,
                },
                kept_at,
                claimed_at: optional_time(row, "claimed_at")?,
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{insert_sql, select_sql};

    #[test]
    fn the_insert_has_one_placeholder_for_each_column() {
        let sql = insert_sql();
        let columns = sql
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
            .map(|(columns, _)| columns.split(", ").count());
        assert_eq!(columns, Some(41), "{sql}");
        for n in 1..=41 {
            assert!(sql.contains(&format!("${n}")), "${n} missing: {sql}");
        }
        assert!(!sql.contains("$42"), "{sql}");
        // Six times: the item's end, the four runes' ends and the time it was kept.
        assert_eq!(sql.matches("INTERVAL '1 microsecond'").count(), 6, "{sql}");
    }

    #[test]
    fn the_read_turns_every_time_into_microseconds() {
        let sql = select_sql();
        assert_eq!(sql.matches("* 1000000)::bigint AS").count(), 7, "{sql}");
        assert!(sql.contains("ORDER BY kept_at DESC"), "{sql}");
    }
}
