//! The mounts and pets a character registered (`game.character_animal`, Phase 4 Task 13, K202;
//! `docs/data/tables/character_animal.md`): inserted by the item transaction that uses the item up
//! ([`super::item::ItemTxnRecord::animal`]), read with the character's entry; a row whose end has
//! passed is deleted at the next entry (K191) and never read.

use jiff::Timestamp;

use super::timestamp;
use crate::DbError;

/// One registered mount or pet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CharacterAnimal {
    /// `animal_serial`: the serial of the item it was made from.
    pub serial: i64,
    /// `item_id`: the mount or pet item.
    pub item_id: i32,
    /// `expires_at`: its end, a whole second; `None`: none.
    pub expires_at: Option<Timestamp>,
    /// `item_flag`: the item's flag, carried over.
    pub item_flag: i16,
}

/// The living entries of `character` at `now` (the injected clock's time, P9-326), in the order they
/// were registered; the ones ended by then are deleted first (in the entry's transaction).
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
    now: Timestamp,
) -> Result<Vec<CharacterAnimal>, DbError> {
    sqlx::query!(
        "DELETE FROM game.character_animal WHERE character_id = $1
             AND expires_at <= TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'",
        character,
        now.as_microsecond()
    )
    .execute(&mut *tx)
    .await?;
    let rows = sqlx::query!(
        r#"SELECT animal_serial, item_id, item_flag,
                  (extract(epoch FROM expires_at) * 1000000)::bigint AS "expires_us?"
           FROM game.character_animal WHERE character_id = $1
           ORDER BY registered_at, animal_serial"#,
        character
    )
    .fetch_all(&mut *tx)
    .await?;
    rows.into_iter()
        .map(|r| {
            Ok(CharacterAnimal {
                serial: r.animal_serial,
                item_id: r.item_id,
                expires_at: r
                    .expires_us
                    .map(|us| timestamp("expires_at", us))
                    .transpose()?,
                item_flag: r.item_flag,
            })
        })
        .collect()
}

/// Inserts the entry `animal` of `character`, registered at `at` (in the item transaction's own
/// transaction). Its serial is the item's, so a second insert of it is refused by the key.
pub(crate) async fn insert(
    tx: &mut sqlx::PgConnection,
    character: i64,
    animal: &CharacterAnimal,
    at: Timestamp,
) -> Result<(), sqlx::Error> {
    sqlx::query!(
        r#"INSERT INTO game.character_animal
               (animal_serial, character_id, item_id, expires_at, item_flag, registered_at)
           VALUES ($1, $2, $3,
                   TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond',
                   $5,
                   TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')"#,
        animal.serial,
        character,
        animal.item_id,
        animal.expires_at.map(Timestamp::as_microsecond),
        animal.item_flag,
        at.as_microsecond(),
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
