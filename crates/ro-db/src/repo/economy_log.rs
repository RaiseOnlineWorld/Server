//! `game.economy_log`: the append-only audit of item and gold exchanges
//! (`docs/data/tables/economy_log.md`, K133, D-8).
//!
//! **Append-only.** This module is the only writer. It offers an insert, which runs only inside the
//! transaction of the change it records (an item transaction, [`super::item`], or the creation of a
//! character with its gift, [`super::character`]), and a read. There is no update and no delete: the table has
//! no role or grant that enforces it yet (gap list), so the API is the guard.
//!
//! **Rows that cannot be written.** The table's payload check accepts rows that mean nothing
//! (Phase 3 Task 9 review M9). The types here make them unrepresentable instead:
//! - an item row never carries a gold change and a gold row never carries an item, a serial or an
//!   amount: [`EconomyLogEntry`] is one or the other;
//! - an amount and a gold change are never 0 ([`NonZeroI32`], [`NonZeroI64`]);
//! - a counterpart id exists only inside a counterpart with a kind ([`LogCounterpart`]);
//! - a reason is never negative ([`ReasonCode`]).

use std::num::{NonZeroI32, NonZeroI64};

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use super::timestamp;
use crate::DbError;

/// `economy_log.kind` of an item row.
pub(crate) const KIND_ITEM: i16 = 1;
/// `economy_log.kind` of a gold row.
pub(crate) const KIND_GOLD: i16 = 2;

/// `economy_log.kind` of a row about a waiting web shop order that changed its owner.
pub(crate) const KIND_ORDER_GIVEN: i16 = 5;

/// The currency of a [`EconomyLogEntry::Currency`] row (Phase 4 Task 28, `economy_log.md` §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum LoggedCurrency {
    /// The account's Cash (Rise Cash): kind 3.
    Cash,
    /// The character's Action Points: kind 4.
    ActionPoints,
}

impl LoggedCurrency {
    /// The stored `kind`.
    pub const fn kind(self) -> i16 {
        match self {
            Self::Cash => 3,
            Self::ActionPoints => 4,
        }
    }
}

/// The `reason` of a log row: a code of the enum the decoding rule of `economy_log.md` section 2
/// picks for the row. Never negative.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct ReasonCode(i16);

impl ReasonCode {
    /// The reason with this code; `None` when the code does not fit the column (above 32767).
    pub fn new(code: u16) -> Option<Self> {
        i16::try_from(code).ok().map(Self)
    }

    /// The stored code.
    pub const fn get(self) -> i16 {
        self.0
    }
}

/// The other side of an exchange: its kind (`EconomyCounterpartKind`) and, for a kind that has
/// one, its id (the npc id; from Phase 4 the other character). A row without another side has no
/// counterpart at all, so an id without a kind cannot be written.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LogCounterpart {
    /// `counterpart_kind`: a value of the catalog server enum `EconomyCounterpartKind`.
    pub kind: u8,
    /// `counterpart_id`; `None` for ground, GM and test shop.
    pub id: Option<i64>,
}

/// What one log row records.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EconomyLogEntry {
    /// An item row: `amount` pieces of `item_id` gained (positive) or removed (negative).
    Item {
        /// Serial of the item involved.
        serial: i64,
        /// Its item id.
        item_id: i32,
        /// Signed piece count; the sign selects the reason enum.
        amount: NonZeroI32,
        /// Why.
        reason: ReasonCode,
    },
    /// A gold row: the signed change of carried gold.
    Gold {
        /// Signed change; negative = loss.
        delta: NonZeroI64,
        /// Why.
        reason: ReasonCode,
    },
    /// A Cash or Action Point row: the signed change of the currency (`currency_delta`).
    Currency {
        /// Which currency.
        currency: LoggedCurrency,
        /// Signed change; negative = spent.
        delta: NonZeroI64,
        /// Why.
        reason: ReasonCode,
    },
}

/// A stored row, as an audit reads it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EconomyLogRow {
    /// Row number.
    pub log_id: i64,
    /// Server time of the commit.
    pub occurred_at: Timestamp,
    /// The character whose items or gold changed.
    pub character: CharacterId,
    /// 1 = item, 2 = gold, 3 = Cash, 4 = Action Points, 5 = a web shop order given away.
    pub kind: i16,
    /// The reason code.
    pub reason: i16,
    /// Serial of the item; `None` on a gold row.
    pub item_serial: Option<i64>,
    /// Item id; `None` on a gold row.
    pub item_id: Option<i32>,
    /// Signed piece count; `None` on a gold row.
    pub amount: Option<i32>,
    /// Signed gold change; `None` on an item row.
    pub gold_delta: Option<i64>,
    /// Signed Cash or Action Point change; `None` on an item or gold row.
    pub currency_delta: Option<i64>,
    /// The other side's kind; `None` without another side.
    pub counterpart_kind: Option<i16>,
    /// The other side's id.
    pub counterpart_id: Option<i64>,
}

/// Writes one row on the caller's transaction. Only the transaction of the change it records calls
/// it (an item transaction, or a character's creation for its gift), so the row commits with the
/// change or not at all (D-8).
pub(crate) async fn insert(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    occurred_at: Timestamp,
    counterpart: Option<LogCounterpart>,
    entry: &EconomyLogEntry,
) -> Result<(), DbError> {
    let counterpart_kind = counterpart.map(|c| i16::from(c.kind));
    let counterpart_id = counterpart.and_then(|c| c.id);
    let occurred = occurred_at.as_microsecond();
    match *entry {
        EconomyLogEntry::Item {
            serial,
            item_id,
            amount,
            reason,
        } => {
            sqlx::query!(
                r#"INSERT INTO game.economy_log
                       (occurred_at, character_id, kind, reason, item_serial, item_id, amount,
                        counterpart_kind, counterpart_id)
                   VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                           $2, $3, $4, $5, $6, $7, $8, $9)"#,
                occurred,
                character.0,
                KIND_ITEM,
                reason.get(),
                serial,
                item_id,
                amount.get(),
                counterpart_kind,
                counterpart_id,
            )
            .execute(&mut *tx)
            .await?;
        }
        EconomyLogEntry::Gold { delta, reason } => {
            sqlx::query!(
                r#"INSERT INTO game.economy_log
                       (occurred_at, character_id, kind, reason, gold_delta,
                        counterpart_kind, counterpart_id)
                   VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                           $2, $3, $4, $5, $6, $7)"#,
                occurred,
                character.0,
                KIND_GOLD,
                reason.get(),
                delta.get(),
                counterpart_kind,
                counterpart_id,
            )
            .execute(&mut *tx)
            .await?;
        }
        EconomyLogEntry::Currency {
            currency,
            delta,
            reason,
        } => {
            sqlx::query!(
                r#"INSERT INTO game.economy_log
                       (occurred_at, character_id, kind, reason, currency_delta,
                        counterpart_kind, counterpart_id)
                   VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                           $2, $3, $4, $5, $6, $7)"#,
                occurred,
                character.0,
                currency.kind(),
                reason.get(),
                delta.get(),
                counterpart_kind,
                counterpart_id,
            )
            .execute(&mut *tx)
            .await?;
        }
    }
    Ok(())
}

/// Writes the row of a web shop order `character` gave away while it waited: nothing but its owner
/// changed, so the row names the order (its counterpart) and no value. Runs in the transaction that
/// changes the owner.
pub(crate) async fn insert_order_given(
    tx: &mut sqlx::PgConnection,
    character: CharacterId,
    occurred_at: Timestamp,
    reason: ReasonCode,
    counterpart_kind: u8,
    order: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO game.economy_log
               (occurred_at, character_id, kind, reason, counterpart_kind, counterpart_id)
           VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond',
                   $2, $3, $4, $5, $6)"#,
        occurred_at.as_microsecond(),
        character.0,
        KIND_ORDER_GIVEN,
        reason.get(),
        i16::from(counterpart_kind),
        order,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The most rows one purge statement removes: short statements, so no write of the game waits long
/// for the table (ours).
pub const PURGE_BATCH: u32 = 10_000;

/// Reads the audit. It changes no row; the one exception is [`PgEconomyLog::purge`], which removes the
/// rows past the log's period through `game.purge_economy_log` (K276 (3)).
#[derive(Debug, Clone)]
pub struct PgEconomyLog {
    pool: PgPool,
}

impl PgEconomyLog {
    /// A reader on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Removes every row older than `keep_days` days, [`PURGE_BATCH`] rows per statement (K276 (3)),
    /// and returns how many went. The server role may call the database function, not delete a row.
    ///
    /// # Errors
    /// [`DbError`] when a statement fails (`keep_days` 0 is refused by the database); the batches
    /// before it stay removed.
    pub async fn purge(&self, keep_days: u16) -> Result<u64, DbError> {
        self.purge_in_batches(keep_days, PURGE_BATCH).await
    }

    /// [`Self::purge`] with batches of `batch` rows.
    ///
    /// # Errors
    /// As [`Self::purge`]; a batch of 0 or above 100,000 is refused by the database.
    pub async fn purge_in_batches(&self, keep_days: u16, batch: u32) -> Result<u64, DbError> {
        let batch_rows = i32::try_from(batch).unwrap_or(i32::MAX);
        let mut removed: u64 = 0;
        loop {
            let gone: i64 = sqlx::query_scalar("SELECT game.purge_economy_log($1, $2)")
                .bind(i32::from(keep_days))
                .bind(batch_rows)
                .fetch_one(&self.pool)
                .await?;
            let gone = u64::try_from(gone).unwrap_or(0);
            removed = removed.saturating_add(gone);
            if gone < u64::from(batch) {
                return Ok(removed);
            }
        }
    }

    /// The rows of a character, oldest first (by row number).
    ///
    /// # Errors
    /// [`DbError`] when the query fails or a stored time is out of range.
    pub async fn rows_of(&self, character: CharacterId) -> Result<Vec<EconomyLogRow>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT log_id,
                      (extract(epoch FROM occurred_at) * 1000000)::bigint AS "occurred_micros!",
                      character_id, kind, reason, item_serial, item_id, amount, gold_delta,
                      currency_delta, counterpart_kind, counterpart_id
               FROM game.economy_log
               WHERE character_id = $1
               ORDER BY log_id"#,
            character.0
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|r| {
                Ok(EconomyLogRow {
                    log_id: r.log_id,
                    occurred_at: timestamp("occurred_at", r.occurred_micros)?,
                    character: CharacterId(r.character_id),
                    kind: r.kind,
                    reason: r.reason,
                    item_serial: r.item_serial,
                    item_id: r.item_id,
                    amount: r.amount,
                    gold_delta: r.gold_delta,
                    currency_delta: r.currency_delta,
                    counterpart_kind: r.counterpart_kind,
                    counterpart_id: r.counterpart_id,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Every Rust source file below `dir`.
    fn sources(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
        let Ok(entries) = std::fs::read_dir(dir) else {
            return;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            if path.is_dir() {
                sources(&path, out);
            } else if path.extension().is_some_and(|e| e == "rs") {
                out.push(path);
            }
        }
    }

    /// The table has no grant that forbids UPDATE and DELETE yet (gap list), so the code is the
    /// guard: no production source of the workspace holds a statement that changes or removes a
    /// log row.
    #[test]
    fn no_statement_updates_or_deletes_the_economy_log() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let mut files = Vec::new();
        for crates in ["crates", "tools"] {
            let Ok(members) = std::fs::read_dir(root.join(crates)) else {
                continue;
            };
            for member in members.flatten() {
                sources(&member.path().join("src"), &mut files);
            }
        }
        // Vacuum guard: this file is among them, and so is the item repository.
        assert!(files.len() > 100, "only {} source files found", files.len());
        assert!(files.iter().any(|f| f.ends_with("economy_log.rs")));
        let forbidden = [
            "update",
            "delete from",
            "truncate",
            "alter table",
            "drop table",
        ];
        // Built here, so that this test's own text is not counted as a writer.
        let insert = format!("insert into {}", "game.economy_log");
        let mut inserts = 0;
        for file in &files {
            let text = std::fs::read_to_string(file).unwrap().to_lowercase();
            // SQL keywords and the table name may be split by whitespace and line breaks.
            let flat: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
            for verb in forbidden {
                for table in ["game.economy_log", "only game.economy_log"] {
                    assert!(
                        !flat.contains(&format!("{verb} {table}")),
                        "{} changes game.economy_log with `{verb}`",
                        file.display()
                    );
                }
            }
            inserts += flat.matches(insert.as_str()).count();
        }
        // The four inserts of this module (an item, a gold, a currency row and an order given away)
        // are the only writers.
        assert_eq!(inserts, 4, "another writer of game.economy_log exists");
    }

    #[test]
    fn a_reason_code_is_never_negative() {
        assert_eq!(ReasonCode::new(0).map(ReasonCode::get), Some(0));
        assert_eq!(ReasonCode::new(1001).map(ReasonCode::get), Some(1001));
        assert_eq!(ReasonCode::new(32767).map(ReasonCode::get), Some(32767));
        // A code that would wrap into a negative smallint is refused.
        assert_eq!(ReasonCode::new(32768), None);
        assert_eq!(ReasonCode::new(u16::MAX), None);
    }
}
