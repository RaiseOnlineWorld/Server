//! The rate of a bonus event that runs (`game.event_state`, Phase 7 Task 24): what a game master typed at
//! its start, so that it goes on with the same rate after a restart. One row per event and place; the next
//! start there overwrites it. It says nothing about whether the event runs: that is the row of
//! [`super::EventRunRepo`], which is opened after the rate is stored.

use jiff::Timestamp;
use ro_util::{EventId, ZoneId};
use sqlx::PgPool;

use crate::DbError;

/// `channel_number` of a whole zone (`docs/data/tables/event_state.md`). The whole server has no zone: `zone_id` is
/// NULL (K289).
const WHOLE_ZONE: i16 = 0;
/// `state`: a bonus event has no states.
const NO_STATE: i16 = 0;

/// Where a bonus event runs; both `None` = the whole server.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BonusPlace {
    /// The event.
    pub event: EventId,
    /// The zone.
    pub zone: Option<ZoneId>,
    /// The channel of the zone; `None` = every one.
    pub channel: Option<i16>,
}

impl BonusPlace {
    fn key(&self) -> (i32, Option<i32>, i16) {
        (
            self.event.0,
            self.zone.map(|zone| zone.0),
            self.channel.unwrap_or(WHOLE_ZONE),
        )
    }
}

/// The rates in Postgres.
#[derive(Debug, Clone)]
pub struct BonusRateRepo {
    pool: PgPool,
}

impl BonusRateRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Stores the rate `percent` for `place`, over an older one.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn store(
        &self,
        place: BonusPlace,
        percent: u16,
        at: Timestamp,
    ) -> Result<(), DbError> {
        let (event, zone, channel) = place.key();
        sqlx::query!(
            "INSERT INTO game.event_state (event_id, zone_id, channel_number, state, data, updated_at)
             VALUES ($1, $2::int4, $3, $4, jsonb_build_object('percent', $5::int4),
                     TIMESTAMPTZ 'epoch' + $6::int8 * INTERVAL '1 microsecond')
             ON CONFLICT (event_id, zone_id, channel_number) DO UPDATE SET
                 state = excluded.state, data = excluded.data, updated_at = excluded.updated_at",
            event,
            zone,
            channel,
            NO_STATE,
            i32::from(percent),
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The stored rate of `place`; `None` without one, or when an operator wrote something that is no rate.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn percent(&self, place: BonusPlace) -> Result<Option<u16>, DbError> {
        let (event, zone, channel) = place.key();
        let text = sqlx::query_scalar!(
            r#"SELECT data->>'percent' AS "percent?" FROM game.event_state
               WHERE event_id = $1 AND zone_id IS NOT DISTINCT FROM $2::int4 AND channel_number = $3"#,
            event,
            zone,
            channel,
        )
        .fetch_optional(&self.pool)
        .await?
        .flatten();
        Ok(text
            .and_then(|text| text.parse::<u16>().ok())
            .filter(|percent| *percent > 0))
    }
}
