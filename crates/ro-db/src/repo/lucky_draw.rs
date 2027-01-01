//! The rounds of the lucky draw and their tickets (`game.lucky_draw_round`, `game.lucky_draw_ticket`;
//! `docs/data/tables/lucky_draw_round.md`; Phase 7 Task 30a).
//!
//! **A ticket and its price are one transaction** ([`LuckyTicket`], a rider of the item transaction). It takes a
//! share of the round's row while tickets are sold. [`LuckyDrawRepo::close_sales`] takes the row for itself, so
//! it waits for every payment under way, and every later one is refused with its price untouched.
//!
//! **A round ends once** ([`LuckyDrawRepo::finish`]): the result, the winners or the refunds, and everything
//! that is paid out, on the condition that it is not finished. A second call finds it finished. What is paid out goes
//! into the players' My Orders boxes (K409 (9), [`super::lucky_box`]).

use std::collections::BTreeMap;

use jiff::Timestamp;
use ro_util::{CharacterId, ItemId};
use sqlx::{PgConnection, PgPool};

use super::event_run::EventRunId;
use super::lucky_box::{self, BoxLine};
use super::market::ClaimReason;
use super::pending_reward::RewardSource;
use crate::DbError;

/// Bytes of a stored seed.
const SEED_BYTES: usize = 32;
/// A sale that ends this shortly before its written end ended at its time: the end is counted by another clock.
const CLOCK_SLACK_SECONDS: i32 = 5;

/// A ticket bought with an item transaction. The items and the gold it costs are the transaction's own.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct LuckyTicket {
    /// The round.
    pub run: EventRunId,
    /// The tickets that come into the draw, a free one included.
    pub tickets: i16,
    /// The most tickets of one player.
    pub limit: i16,
    /// The gold that is paid.
    pub gold: i64,
    /// The pieces that are paid.
    pub items: BTreeMap<ItemId, i64>,
}

/// A round as the boot finds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct StoredRound {
    /// `content.lucky_draw`.
    pub draw: i32,
    /// No ticket is sold any more.
    pub is_closed: bool,
    /// The sale ended before its time: an operator stopped the round.
    pub is_stopped: bool,
    /// Drawn or paid back.
    pub is_finished: bool,
}

/// The tickets of a player and what was paid for them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TicketRow {
    /// The player.
    pub character: CharacterId,
    /// Tickets in the draw.
    pub tickets: i16,
    /// Gold paid for all of them.
    pub gold: i64,
    /// Pieces paid for all of them.
    pub items: BTreeMap<ItemId, i64>,
}

/// How a round ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LuckyResult {
    /// Winners were drawn.
    Drawn {
        /// The number of the calculation.
        method: i16,
        /// Its random source.
        seed: [u8; SEED_BYTES],
        /// The winner of each prize; a player stands once for each prize it won.
        winners: Vec<(CharacterId, i16)>,
    },
    /// Fewer players than the draw asks for: everything is paid back.
    TooFewPlayers,
    /// Stopped by an operator: everything is paid back.
    Stopped,
}

impl LuckyResult {
    const fn as_str(&self) -> &'static str {
        match self {
            Self::Drawn { .. } => "drawn",
            Self::TooFewPlayers => "too_few_players",
            Self::Stopped => "stopped",
        }
    }
}

/// The end of a round.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FinishRound {
    /// The round.
    pub run: EventRunId,
    /// How.
    pub result: LuckyResult,
    /// What each player gets in its My Orders box (K409 (9)): the prizes, or what the tickets had cost. One entry per
    /// player.
    pub payouts: Vec<(CharacterId, Vec<BoxLine>)>,
    /// Now.
    pub at: Timestamp,
}

/// A round that sells tickets, for the windows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenRound {
    /// The round.
    pub run: EventRunId,
    /// `content.lucky_draw`.
    pub draw: i32,
    /// The end of the sale.
    pub ends_at: Option<Timestamp>,
    /// The players in it.
    pub players: i64,
    /// All tickets.
    pub tickets: i64,
}

/// The tickets of a player under its name.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SoldTicket {
    /// The player.
    pub character: CharacterId,
    /// Its name.
    pub name: String,
    /// Its tickets.
    pub tickets: i16,
    /// The prizes it won, 1 = drawn first, in their order; empty = none (game 0975: several, one per ticket).
    pub winning_groups: Vec<i16>,
}

/// The rounds in Postgres.
#[derive(Debug, Clone)]
pub struct LuckyDrawRepo {
    pool: PgPool,
}

/// Writes a ticket of `character` inside the item transaction that takes its price. `false` = no ticket is
/// sold (any more), or the player would have too many: the transaction must be rolled back.
pub(super) async fn add_ticket(
    tx: &mut PgConnection,
    character: CharacterId,
    ticket: &LuckyTicket,
) -> Result<bool, DbError> {
    let open = sqlx::query_scalar!(
        "SELECT event_run_id FROM game.lucky_draw_round
         WHERE event_run_id = $1 AND sales_closed_at IS NULL FOR SHARE",
        ticket.run.0,
    )
    .fetch_optional(&mut *tx)
    .await?;
    if open.is_none() || ticket.tickets > ticket.limit {
        return Ok(false);
    }
    let (item_ids, pieces): (Vec<i32>, Vec<i64>) = ticket
        .items
        .iter()
        .map(|(item, pieces)| (item.0, *pieces))
        .unzip();
    let done = sqlx::query!(
        "INSERT INTO game.lucky_draw_ticket AS t
             (event_run_id, character_id, ticket_count, paid_gold, paid_items)
         VALUES ($1, $2, $3, $4,
                 (SELECT COALESCE(jsonb_object_agg(i.item::text, i.pieces), '{}'::jsonb)
                  FROM unnest($5::int4[], $6::int8[]) AS i(item, pieces)))
         ON CONFLICT (event_run_id, character_id) DO UPDATE
         SET ticket_count = t.ticket_count + excluded.ticket_count,
             paid_gold = t.paid_gold + excluded.paid_gold,
             paid_items = COALESCE((
                 SELECT jsonb_object_agg(paid.item, paid.pieces)
                 FROM (SELECT line.key AS item, sum(line.value::bigint) AS pieces
                       FROM (SELECT * FROM jsonb_each_text(t.paid_items)
                             UNION ALL
                             SELECT * FROM jsonb_each_text(excluded.paid_items)) AS line
                       GROUP BY line.key) AS paid), '{}'::jsonb)
         WHERE t.ticket_count::int4 + excluded.ticket_count <= $7::int4",
        ticket.run.0,
        character.0,
        ticket.tickets,
        ticket.gold,
        &item_ids,
        &pieces,
        i32::from(ticket.limit),
    )
    .execute(&mut *tx)
    .await?;
    Ok(done.rows_affected() == 1)
}

impl LuckyDrawRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Opens the round of the occurrence `run`. Safe to call again.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_round(&self, run: EventRunId, draw: i32) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.lucky_draw_round (event_run_id, lucky_draw_id) VALUES ($1, $2)
             ON CONFLICT (event_run_id) DO NOTHING",
            run.0,
            draw,
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// The round of an occurrence.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn round(&self, run: EventRunId) -> Result<Option<StoredRound>, DbError> {
        let row = sqlx::query!(
            r#"SELECT r.lucky_draw_id, r.sales_closed_at IS NOT NULL AS "is_closed!",
                      COALESCE(r.sales_closed_at + $2::int4 * INTERVAL '1 second' < e.ends_at, false)
                          AS "is_stopped!",
                      r.finished_at IS NOT NULL AS "is_finished!"
               FROM game.lucky_draw_round AS r JOIN game.event_run AS e USING (event_run_id)
               WHERE r.event_run_id = $1"#,
            run.0,
            CLOCK_SLACK_SECONDS,
        )
        .fetch_optional(&self.pool)
        .await?;
        Ok(row.map(|row| StoredRound {
            draw: row.lucky_draw_id,
            is_closed: row.is_closed,
            is_stopped: row.is_stopped,
            is_finished: row.is_finished,
        }))
    }

    /// Ends the sale. Returns once every payment that was under way has ended. Safe to call again.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn close_sales(&self, run: EventRunId, at: Timestamp) -> Result<(), DbError> {
        sqlx::query!(
            "UPDATE game.lucky_draw_round
             SET sales_closed_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'
             WHERE event_run_id = $1 AND sales_closed_at IS NULL",
            run.0,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }

    /// Every ticket of a round, by character.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn tickets(&self, run: EventRunId) -> Result<Vec<TicketRow>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT character_id, ticket_count, paid_gold,
                      ARRAY(SELECT key::int4 FROM jsonb_each_text(paid_items) ORDER BY key) AS "item_ids!",
                      ARRAY(SELECT value::int8 FROM jsonb_each_text(paid_items) ORDER BY key) AS "pieces!"
               FROM game.lucky_draw_ticket WHERE event_run_id = $1 ORDER BY character_id"#,
            run.0,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| TicketRow {
                character: CharacterId(row.character_id),
                tickets: row.ticket_count,
                gold: row.paid_gold,
                items: row
                    .item_ids
                    .into_iter()
                    .map(ItemId)
                    .zip(row.pieces)
                    .collect(),
            })
            .collect())
    }

    /// The rounds that sell tickets, the oldest first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn open_rounds(&self) -> Result<Vec<OpenRound>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT r.event_run_id, r.lucky_draw_id,
                      (extract(epoch FROM e.ends_at) * 1000000)::int8 AS ends_at,
                      count(t.character_id) AS "players!",
                      COALESCE(sum(t.ticket_count), 0)::int8 AS "tickets!"
               FROM game.lucky_draw_round AS r
               JOIN game.event_run AS e USING (event_run_id)
               LEFT JOIN game.lucky_draw_ticket AS t USING (event_run_id)
               WHERE r.sales_closed_at IS NULL AND e.ended_at IS NULL
               GROUP BY r.event_run_id, r.lucky_draw_id, e.ends_at ORDER BY r.event_run_id"#
        )
        .fetch_all(&self.pool)
        .await?;
        rows.into_iter()
            .map(|row| {
                let ends_at = row
                    .ends_at
                    .map(Timestamp::from_microsecond)
                    .transpose()
                    .map_err(|_| DbError::StoredValue("event_run.ends_at"))?;
                Ok(OpenRound {
                    run: EventRunId(row.event_run_id),
                    draw: row.lucky_draw_id,
                    ends_at,
                    players: row.players,
                    tickets: row.tickets,
                })
            })
            .collect()
    }

    /// The `limit` players with the most tickets of a round, or its winners, prize 1 first.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn named_tickets(
        &self,
        run: EventRunId,
        only_winners: bool,
        limit: i64,
    ) -> Result<Vec<SoldTicket>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT t.character_id, c.name, t.ticket_count,
                      ARRAY(SELECT g.value::int2 FROM jsonb_array_elements_text(t.winning_groups)
                            WITH ORDINALITY AS g(value, position) ORDER BY g.position) AS "winning_groups!"
             FROM game.lucky_draw_ticket AS t JOIN game.character AS c USING (character_id)
             WHERE t.event_run_id = $1 AND (NOT $2::bool OR jsonb_array_length(t.winning_groups) > 0)
             ORDER BY CASE WHEN $2::bool THEN (t.winning_groups->>0)::int2 END,
                      t.ticket_count DESC, t.character_id
             LIMIT $3"#,
            run.0,
            only_winners,
            limit,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|row| SoldTicket {
                character: CharacterId(row.character_id),
                name: row.name,
                tickets: row.ticket_count,
                winning_groups: row.winning_groups,
            })
            .collect())
    }

    /// The tickets of one player; `None` = none.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn tickets_of(
        &self,
        run: EventRunId,
        character: CharacterId,
    ) -> Result<Option<i16>, DbError> {
        Ok(sqlx::query_scalar!(
            "SELECT ticket_count FROM game.lucky_draw_ticket
             WHERE event_run_id = $1 AND character_id = $2",
            run.0,
            character.0,
        )
        .fetch_optional(&self.pool)
        .await?)
    }

    /// Ends a round whose sale is over. `false` = it had ended before, or its sale is not over: nothing changed.
    ///
    /// # Errors
    /// [`DbError`]; after an unknown commit a second call answers `false` when the first one held.
    pub async fn finish(&self, finish: &FinishRound) -> Result<bool, DbError> {
        let (method, seed) = match &finish.result {
            LuckyResult::Drawn { method, seed, .. } => (Some(*method), Some(seed.as_slice())),
            LuckyResult::TooFewPlayers | LuckyResult::Stopped => (None, None),
        };
        let mut tx = self.pool.begin().await?;
        let at = finish.at.as_microsecond();
        let done = sqlx::query!(
            "UPDATE game.lucky_draw_round
             SET finished_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond',
                 result = $3, draw_method = $4, draw_seed = $5
             WHERE event_run_id = $1 AND finished_at IS NULL AND sales_closed_at IS NOT NULL",
            finish.run.0,
            at,
            finish.result.as_str(),
            method,
            seed,
        )
        .execute(&mut *tx)
        .await?;
        if done.rows_affected() == 0 {
            return Ok(false);
        }
        let source = if let LuckyResult::Drawn { winners, .. } = &finish.result {
            let characters: Vec<i64> = winners.iter().map(|(who, _)| who.0).collect();
            let groups: Vec<i16> = winners.iter().map(|(_, group)| *group).collect();
            // A player that won several prizes gets all of them in its one row.
            let won = sqlx::query!(
                "UPDATE game.lucky_draw_ticket AS t SET winning_groups = w.prizes
                 FROM (SELECT u.winner, jsonb_agg(u.prize ORDER BY u.prize) AS prizes
                       FROM unnest($2::int8[], $3::int2[]) AS u(winner, prize)
                       GROUP BY u.winner) AS w
                 WHERE t.event_run_id = $1 AND t.character_id = w.winner",
                finish.run.0,
                &characters,
                &groups,
            )
            .execute(&mut *tx)
            .await?;
            let players = characters
                .iter()
                .collect::<std::collections::BTreeSet<_>>()
                .len();
            if usize::try_from(won.rows_affected()).is_ok_and(|rows| rows != players) {
                // A winner without a ticket: the caller drew from another list.
                return Err(DbError::StoredValue("lucky_draw_ticket.winning_groups"));
            }
            (ClaimReason::LuckyDraw, RewardSource::LuckyDraw)
        } else {
            sqlx::query!(
                "UPDATE game.lucky_draw_ticket
                 SET refunded_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'
                 WHERE event_run_id = $1",
                finish.run.0,
                at,
            )
            .execute(&mut *tx)
            .await?;
            (ClaimReason::LuckyDrawRefund, RewardSource::LuckyDrawRefund)
        };
        for (character, lines) in &finish.payouts {
            // A round pays each player once by its own condition above: the entries are made once.
            lucky_box::deliver(&mut tx, *character, source, finish.run.0, lines, finish.at).await?;
        }
        tx.commit().await.map_err(DbError::commit)?;
        Ok(true)
    }
}
