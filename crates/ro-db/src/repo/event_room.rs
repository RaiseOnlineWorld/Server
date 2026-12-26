//! The room record of a character (`game.character_event_room`, `docs/data/tables/character_event_room.md`;
//! Phase 7 Task 4a): it exists from the paid entry until the character is home again or the room ends.
//!
//! - **Entry** ([`EventRoomRepo::enter`]): the records of all members and what each pays are one
//!   transaction, committed before anybody is moved. Either every member has paid and has a record, or
//!   nobody.
//! - **Arrival** ([`EventRoomRepo::arrived`]): written before the room's instance gets the player. From
//!   then on nothing comes back (K226 (4)).
//! - **Release** ([`EventRoomRepo::release`]): only a record without an arrival goes this way; the charge
//!   comes back in the same transaction. Arrival and release both change the one record, so exactly one of
//!   them happens, whatever the order.
//!
//! Lock order of every writer: the room run, the room records by character number, then the charges by
//! account number.

use jiff::Timestamp;
use ro_util::{AccountId, CharacterId, ItemId, ZoneId};
use sqlx::{PgConnection, PgPool};

use super::event_room_run::EventRoomRunId;
use crate::DbError;

/// What an entry costs (`entry_charge` and its columns).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EntryCharge {
    /// Nothing.
    Free,
    /// One entry of the dungeon day `day`.
    Count {
        /// The day's number. An entry comes back to this day only.
        day: i32,
    },
    /// A key.
    Item {
        /// The item.
        item: ItemId,
        /// How many of it.
        count: i32,
    },
}

/// The stored texts of [`EntryCharge`].
const CHARGE_FREE: &str = "free";
const CHARGE_COUNT: &str = "count";
const CHARGE_ITEM: &str = "item";

impl EntryCharge {
    fn columns(self) -> (&'static str, Option<i32>, Option<i32>, Option<i32>) {
        match self {
            Self::Free => (CHARGE_FREE, None, None, None),
            Self::Count { day } => (CHARGE_COUNT, Some(day), None, None),
            Self::Item { item, count } => (CHARGE_ITEM, None, Some(item.0), Some(count)),
        }
    }

    fn read(
        kind: &str,
        day: Option<i32>,
        item: Option<i32>,
        count: Option<i32>,
    ) -> Result<Self, DbError> {
        match (kind, day, item, count) {
            (CHARGE_FREE, None, None, None) => Ok(Self::Free),
            (CHARGE_COUNT, Some(day), None, None) => Ok(Self::Count { day }),
            (CHARGE_ITEM, None, Some(item), Some(count)) => Ok(Self::Item {
                item: ItemId(item),
                count,
            }),
            _ => Err(DbError::StoredValue("entry_charge")),
        }
    }
}

/// One character's charge for one room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargedEntry {
    /// The room.
    pub run: EventRoomRunId,
    /// Who pays.
    pub character: CharacterId,
    /// Its account: dungeon entries count per account (K229 (1)).
    pub account: AccountId,
    /// The dungeon's zone.
    pub zone: ZoneId,
    /// What.
    pub charge: EntryCharge,
}

/// Takes entry charges and gives them back, inside the transaction of the room record:
/// [`super::DungeonCharges`] in the server, [`NoCharges`] where nothing has a price.
pub trait ChargeBook: Send + Sync {
    /// Takes the charge at the moment `at`; `false` = the character cannot pay it, and the whole entry is
    /// refused.
    fn take(
        &self,
        tx: &mut PgConnection,
        entry: &ChargedEntry,
        at: Timestamp,
    ) -> impl Future<Output = Result<bool, DbError>> + Send;

    /// Gives the charge back. Called once per taken charge, by the transaction that deletes the record.
    fn give_back(
        &self,
        tx: &mut PgConnection,
        entry: &ChargedEntry,
    ) -> impl Future<Output = Result<(), DbError>> + Send;
}

/// The [`ChargeBook`] without prices.
#[derive(Debug, Clone, Copy, Default)]
pub struct NoCharges;

impl ChargeBook for NoCharges {
    async fn take(
        &self,
        _tx: &mut PgConnection,
        entry: &ChargedEntry,
        _at: Timestamp,
    ) -> Result<bool, DbError> {
        Ok(entry.charge == EntryCharge::Free)
    }

    async fn give_back(&self, _tx: &mut PgConnection, entry: &ChargedEntry) -> Result<(), DbError> {
        if entry.charge == EntryCharge::Free {
            Ok(())
        } else {
            // It took none, so a record with a price is another server's: not silently dropped.
            Err(DbError::StoredValue("entry_charge"))
        }
    }
}

/// The [`ChargeBook`] of an entry that is written with the item transaction which takes the key out of the
/// bag ([`super::item::RewardWrite::EnterRoom`]): the key is paid by that transaction, and nothing else can
/// be paid this way.
#[derive(Debug, Clone, Copy)]
pub(super) struct KeyFromTheBag;

impl ChargeBook for KeyFromTheBag {
    async fn take(
        &self,
        _tx: &mut PgConnection,
        entry: &ChargedEntry,
        _at: Timestamp,
    ) -> Result<bool, DbError> {
        Ok(matches!(entry.charge, EntryCharge::Item { .. }))
    }

    async fn give_back(
        &self,
        _tx: &mut PgConnection,
        _entry: &ChargedEntry,
    ) -> Result<(), DbError> {
        // An entry only takes.
        Err(DbError::StoredValue("entry_charge"))
    }
}

/// One character that enters a room.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EnteringCharacter {
    /// The character.
    pub character: CharacterId,
    /// Its team; 0 outside team events.
    pub team: i16,
    /// What it pays.
    pub charge: EntryCharge,
}

/// The characters that enter one room together.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EnterBatch {
    /// The room.
    pub run: EventRoomRunId,
    /// `RoomType`.
    pub room_type: i16,
    /// The characters; all or none enter.
    pub members: Vec<EnteringCharacter>,
    /// Now.
    pub at: Timestamp,
}

/// Why nobody of a batch entered. Nothing was written, but for an unknown commit ([`DbError`]).
#[derive(Debug, thiserror::Error)]
pub enum EnterError {
    /// The room has ended or never was.
    #[error("the room is not open")]
    RoomEnded,
    /// The character is in a room, or on the way to one.
    #[error("character {} is in a room already", .0.0)]
    AlreadyInRoom(CharacterId),
    /// The character does not exist.
    #[error("no such character: {}", .0.0)]
    NoCharacter(CharacterId),
    /// The character cannot pay: no entry left, no key, or a price nobody can take yet.
    #[error("character {} cannot pay the entry", .0.0)]
    NotPaid(CharacterId),
    /// The database failed. With [`DbError::CommitUnknown`] the batch may be in: the caller releases every
    /// member, which does nothing for a record that is not there.
    #[error(transparent)]
    Db(#[from] DbError),
}

/// A room record that was taken away.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ReleasedEntry {
    /// The character.
    pub character: CharacterId,
    /// Whether it had arrived: then nothing came back.
    pub arrived: bool,
    /// What it had paid.
    pub charge: EntryCharge,
}

/// What [`EventRoomRepo::release`] found.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Release {
    /// The record is gone and its charge is back.
    Released(EntryCharge),
    /// The character had arrived: the record stands, nothing came back.
    Arrived,
    /// No record of the character for this room: released before, or never entered.
    NoRecord,
}

/// `game.character_event_room` in Postgres; `B` takes entries and keys and gives them back.
#[derive(Debug, Clone)]
pub struct EventRoomRepo<B> {
    pool: PgPool,
    charges: B,
}

impl<B: ChargeBook> EventRoomRepo<B> {
    /// The repository over `pool`.
    pub fn new(pool: PgPool, charges: B) -> Self {
        Self { pool, charges }
    }

    /// Writes the records of `batch` and takes the charges, all or nothing. A record a character still has
    /// from a room that ended is removed first.
    ///
    /// # Errors
    /// [`EnterError`].
    pub async fn enter(&self, batch: &EnterBatch) -> Result<(), EnterError> {
        let mut tx = self.pool.begin().await.map_err(DbError::from)?;
        insert_members(&mut tx, &self.charges, batch).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The character reached the room's instance: written once, the first time. `false` = it has no record
    /// for this room (released, or the room has ended), so it must not be let in.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn arrived(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        // A clock that stepped back does not put the arrival before the entry.
        let done = sqlx::query!(
            "UPDATE game.character_event_room
             SET arrived_at = COALESCE(arrived_at,
                 GREATEST(entered_at, TIMESTAMPTZ 'epoch' + $3::int8 * INTERVAL '1 microsecond'))
             WHERE character_id = $1 AND event_room_run_id = $2",
            character.0,
            run.0,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Takes the record of a character that never arrived away and gives its charge back, once.
    ///
    /// # Errors
    /// [`DbError`]; calling it again is safe, also after an unknown commit.
    pub async fn release(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> Result<Release, DbError> {
        let mut tx = self.pool.begin().await?;
        let row = sqlx::query!(
            r#"DELETE FROM game.character_event_room AS c
               USING game.event_room_run AS r, game.character AS p
               WHERE c.character_id = $1 AND c.event_room_run_id = $2 AND c.arrived_at IS NULL
                 AND r.event_room_run_id = c.event_room_run_id AND p.character_id = c.character_id
               RETURNING r.zone_id, p.account_id, c.entry_charge, c.charge_day, c.charge_item_id, c.charge_item_count"#,
            character.0,
            run.0,
        )
        .fetch_optional(&mut *tx)
        .await?;
        let Some(row) = row else {
            let stands = sqlx::query_scalar!(
                r#"SELECT EXISTS (
                       SELECT 1 FROM game.character_event_room
                       WHERE character_id = $1 AND event_room_run_id = $2
                   ) AS "stands!""#,
                character.0,
                run.0,
            )
            .fetch_one(&mut *tx)
            .await?;
            return Ok(if stands {
                Release::Arrived
            } else {
                Release::NoRecord
            });
        };
        let charge = EntryCharge::read(
            &row.entry_charge,
            row.charge_day,
            row.charge_item_id,
            row.charge_item_count,
        )?;
        let entry = ChargedEntry {
            run,
            character,
            account: AccountId(row.account_id),
            zone: ZoneId(row.zone_id),
            charge,
        };
        self.charges.give_back(&mut tx, &entry).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(Release::Released(charge))
    }

    /// Takes the record of a character away that left the room for good; nothing comes back. `false` = it
    /// had none.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn leave(
        &self,
        run: EventRoomRunId,
        character: CharacterId,
    ) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        let done = sqlx::query!(
            "DELETE FROM game.character_event_room
             WHERE character_id = $1 AND event_room_run_id = $2",
            character.0,
            run.0,
        )
        .execute(&mut *tx)
        .await?;
        super::pending_reward::drop_held(&mut tx, character, run.0).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(done.rows_affected() == 1)
    }

    /// Takes the records of rooms that have ended away (the boot, after every open room was ended): what
    /// a player in its 60 seconds left behind when the server stopped. Nothing comes back: the end of the
    /// room had given back what there was. A reward that was held for such a player is free now: the server was the
    /// reason that it could not come back. Returns how many records went.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn clear_ended(&self) -> Result<u64, DbError> {
        let mut tx = self.pool.begin().await?;
        let freed = super::pending_reward::free_all_held(&mut tx).await?;
        if freed > 0 {
            tracing::info!(lines = freed, "held rewards of the last run are free");
        }
        let done = sqlx::query!(
            "DELETE FROM game.character_event_room AS c USING game.event_room_run AS r
             WHERE r.event_room_run_id = c.event_room_run_id AND r.ended_at IS NOT NULL"
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(done.rows_affected())
    }
}

/// [`EventRoomRepo::enter`] inside the caller's transaction: for an entry whose key leaves the bag, the item
/// transaction of the player carries the room record (Phase 7 Task 10). A refusal must roll the whole
/// transaction back.
pub(crate) async fn insert_members<B: ChargeBook>(
    tx: &mut PgConnection,
    charges: &B,
    batch: &EnterBatch,
) -> Result<(), EnterError> {
    // Shared with other entries, against the end of the room.
    let room = sqlx::query!(
        "SELECT zone_id, room_id, event_id FROM game.event_room_run
         WHERE event_room_run_id = $1 AND ended_at IS NULL FOR SHARE",
        batch.run.0
    )
    .fetch_optional(&mut *tx)
    .await
    .map_err(DbError::from)?
    .ok_or(EnterError::RoomEnded)?;
    let mut members = batch.members.clone();
    members.sort_by_key(|member| member.character);
    for member in &members {
        let ended = sqlx::query_scalar!(
            "DELETE FROM game.character_event_room AS c USING game.event_room_run AS r
             WHERE c.character_id = $1 AND r.event_room_run_id = c.event_room_run_id
               AND r.ended_at IS NOT NULL
             RETURNING c.event_room_run_id",
            member.character.0
        )
        .fetch_optional(&mut *tx)
        .await
        .map_err(DbError::from)?;
        if let Some(ended) = ended {
            super::pending_reward::drop_held(&mut *tx, member.character, ended)
                .await
                .map_err(DbError::from)?;
        }
        let (kind, day, item, count) = member.charge.columns();
        let inserted = sqlx::query!(
            "INSERT INTO game.character_event_room
                 (character_id, event_room_run_id, old_zone_id, room_id, event_id, room_type, team_number,
                  pvp_gold, entered_at, entry_charge, charge_day, charge_item_id, charge_item_count)
             SELECT character_id, $2, zone_id, $3, $4, $5, $6, 0,
                    TIMESTAMPTZ 'epoch' + $7::int8 * INTERVAL '1 microsecond', $8, $9, $10, $11
             FROM game.character WHERE character_id = $1 AND deleted_at IS NULL
             ON CONFLICT (character_id) DO NOTHING",
            member.character.0,
            batch.run.0,
            room.room_id,
            room.event_id,
            batch.room_type,
            member.team,
            batch.at.as_microsecond(),
            kind,
            day,
            item,
            count,
        )
        .execute(&mut *tx)
        .await
        .map_err(DbError::from)?;
        if inserted.rows_affected() == 0 {
            let held = sqlx::query_scalar!(
                r#"SELECT EXISTS (SELECT 1 FROM game.character_event_room WHERE character_id = $1) AS "held!""#,
                member.character.0
            )
            .fetch_one(&mut *tx)
            .await
            .map_err(DbError::from)?;
            return Err(if held {
                EnterError::AlreadyInRoom(member.character)
            } else {
                EnterError::NoCharacter(member.character)
            });
        }
    }
    // By account: two groups that share accounts wait for each other in one order.
    let characters: Vec<i64> = members.iter().map(|member| member.character.0).collect();
    let payers = sqlx::query!(
        "SELECT character_id, account_id FROM game.character
         WHERE character_id = ANY($1::int8[]) ORDER BY account_id, character_id",
        &characters[..],
    )
    .fetch_all(&mut *tx)
    .await
    .map_err(DbError::from)?;
    for payer in payers {
        let Some(member) = members
            .iter()
            .find(|member| member.character.0 == payer.character_id)
        else {
            continue;
        };
        let entry = ChargedEntry {
            run: batch.run,
            character: member.character,
            account: AccountId(payer.account_id),
            zone: ZoneId(room.zone_id),
            charge: member.charge,
        };
        if !charges.take(&mut *tx, &entry, batch.at).await? {
            return Err(EnterError::NotPaid(member.character));
        }
    }
    Ok(())
}

/// Takes the records of the room `run` away and gives the charges of the characters who never arrived back
/// (inside the transaction that ends the room, which holds the room's row). A character of `keep` that had
/// arrived keeps its record: it lost the connection a moment ago and may still be paid
/// ([`super::event_reward`]).
pub(crate) async fn release_room<B: ChargeBook>(
    tx: &mut PgConnection,
    charges: &B,
    run: EventRoomRunId,
    zone: ZoneId,
    keep: &[CharacterId],
) -> Result<Vec<ReleasedEntry>, DbError> {
    let keep: Vec<i64> = keep.iter().map(|character| character.0).collect();
    // Locked in character order first: a DELETE alone promises no order.
    let rows = sqlx::query!(
        r#"SELECT c.character_id, c.arrived_at IS NOT NULL AS "arrived!", c.entry_charge, c.charge_day,
                  c.charge_item_id, c.charge_item_count, p.account_id
           FROM game.character_event_room AS c
           JOIN game.character AS p ON p.character_id = c.character_id
           WHERE c.event_room_run_id = $1
             AND NOT (c.character_id = ANY($2::int8[]) AND c.arrived_at IS NOT NULL)
           ORDER BY c.character_id FOR UPDATE OF c"#,
        run.0,
        &keep[..],
    )
    .fetch_all(&mut *tx)
    .await?;
    sqlx::query!(
        "DELETE FROM game.character_event_room
         WHERE event_room_run_id = $1
           AND NOT (character_id = ANY($2::int8[]) AND arrived_at IS NOT NULL)",
        run.0,
        &keep[..],
    )
    .execute(&mut *tx)
    .await?;
    let mut released = Vec::with_capacity(rows.len());
    let mut unused = Vec::new();
    for row in rows {
        let charge = EntryCharge::read(
            &row.entry_charge,
            row.charge_day,
            row.charge_item_id,
            row.charge_item_count,
        )?;
        let character = CharacterId(row.character_id);
        if !row.arrived {
            unused.push(ChargedEntry {
                run,
                character,
                account: AccountId(row.account_id),
                zone,
                charge,
            });
        }
        released.push(ReleasedEntry {
            character,
            arrived: row.arrived,
            charge,
        });
    }
    unused.sort_by_key(|entry| (entry.account, entry.character));
    for entry in &unused {
        charges.give_back(&mut *tx, entry).await?;
    }
    Ok(released)
}
