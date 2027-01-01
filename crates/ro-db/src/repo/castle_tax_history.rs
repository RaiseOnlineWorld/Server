//! The history of a castle's tax balance (`game.castle_tax_history`, `docs/data/tables/castle_tax_history.md`; K418 (1),
//! P11-116, RE 67fa7689b): what the castle tax window `CDW_MainTaxMenu` shows on its history page. An entry is a
//! treasury movement: a withdrawal of the owner clan's leader ([`EventStateRepo::withdraw_tax_to_box`]) or the weekly
//! collection that moves the owner's share into the balance ([`EventStateRepo::assign_tax`]). Each one is written by
//! its money move, in the same transaction ([`record`]); nothing else writes the table and nothing keeps it in memory
//! (K171: one insert per movement, one read per opening of the page).

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId, Gold};
use sqlx::PgConnection;

use super::event_state::{EventStateKey, EventStateRepo};
use super::timestamp;
use crate::DbError;

/// What moved the balance (`kind`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CastleTaxEntryKind {
    /// The owner clan's leader took gold of the balance (1).
    Withdrawal,
    /// The owner's weekly share of the market tax reached the balance (2).
    Collection,
}

impl CastleTaxEntryKind {
    /// The stored code.
    pub const fn code(self) -> i16 {
        match self {
            Self::Withdrawal => 1,
            Self::Collection => 2,
        }
    }

    /// The kind of a stored code; `None` for any other.
    pub const fn from_code(code: i16) -> Option<Self> {
        match code {
            1 => Some(Self::Withdrawal),
            2 => Some(Self::Collection),
            _ => None,
        }
    }
}

/// One movement as the window shows it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CastleTaxEntry {
    /// What moved the balance.
    pub kind: CastleTaxEntryKind,
    /// The gold moved, above 0.
    pub amount: Gold,
    /// The clan that owned the castle then.
    pub clan: ClanId,
    /// Its name now; empty when no clan row has the id.
    pub clan_name: String,
    /// The name of the leader who withdrew; `None` for a collection.
    pub character_name: Option<String>,
    /// When it moved.
    pub at: Timestamp,
}

/// Writes a movement of the castle `key`'s balance inside `tx`, the transaction of the money move itself. `character`
/// is the withdrawing leader (`None` for a collection), `amount` above 0.
///
/// # Errors
/// [`DbError`]; the caller's transaction is then rolled back, so the gold did not move either.
pub(crate) async fn record(
    tx: &mut PgConnection,
    key: EventStateKey,
    kind: CastleTaxEntryKind,
    clan: ClanId,
    character: Option<CharacterId>,
    amount: Gold,
    at: Timestamp,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.castle_tax_history
             (event_id, zone_id, channel_number, clan_id, character_id, kind, amount, created_at)
         VALUES ($1, $2::int4, $3, $4, $5, $6, $7, TIMESTAMPTZ 'epoch' + $8::int8 * INTERVAL '1 microsecond')",
        key.event.0,
        key.zone.map(|zone| zone.0),
        key.channel_number,
        clan.0,
        character.map(|character| character.0),
        kind.code(),
        amount.0,
        at.as_microsecond(),
    )
    .execute(tx)
    .await?;
    Ok(())
}

impl EventStateRepo {
    /// The castle `key`'s movements, the newest first, at most `limit` of them (none for 0 or less).
    ///
    /// # Errors
    /// [`DbError`]; [`DbError::StoredValue`] for a stored kind no code knows.
    pub async fn tax_history(
        &self,
        key: EventStateKey,
        limit: i64,
    ) -> Result<Vec<CastleTaxEntry>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT h.kind, h.amount, h.clan_id, c.name AS "clan_name?", p.name AS "character_name?",
                      (extract(epoch FROM h.created_at) * 1000000)::bigint AS "created_us!"
               FROM game.castle_tax_history h
               LEFT JOIN game.clan c ON c.clan_id = h.clan_id
               LEFT JOIN game.character p ON p.character_id = h.character_id
               WHERE h.event_id = $1 AND h.zone_id IS NOT DISTINCT FROM $2::int4 AND h.channel_number = $3
               ORDER BY h.created_at DESC, h.castle_tax_history_id DESC
               LIMIT GREATEST($4::int8, 0)"#,
            key.event.0,
            key.zone.map(|zone| zone.0),
            key.channel_number,
            limit,
        )
        .fetch_all(self.pool())
        .await?;
        rows.into_iter()
            .map(|row| {
                Ok(CastleTaxEntry {
                    kind: CastleTaxEntryKind::from_code(row.kind)
                        .ok_or(DbError::StoredValue("castle_tax_history.kind"))?,
                    amount: Gold(row.amount),
                    clan: ClanId(row.clan_id),
                    clan_name: row.clan_name.unwrap_or_default(),
                    character_name: row.character_name,
                    at: timestamp("created_at", row.created_us)?,
                })
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The codes the migration's check allows (`kind IN (1, 2)`), and no other.
    #[test]
    fn the_kinds_keep_their_stored_codes() {
        for kind in [
            CastleTaxEntryKind::Withdrawal,
            CastleTaxEntryKind::Collection,
        ] {
            assert_eq!(CastleTaxEntryKind::from_code(kind.code()), Some(kind));
        }
        assert_eq!(CastleTaxEntryKind::Withdrawal.code(), 1);
        assert_eq!(CastleTaxEntryKind::Collection.code(), 2);
        assert_eq!(CastleTaxEntryKind::from_code(0), None);
        assert_eq!(CastleTaxEntryKind::from_code(3), None);
    }
}
