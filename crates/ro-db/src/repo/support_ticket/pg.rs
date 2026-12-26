//! The Postgres side of [`super`]: one transaction per request, the rules of the module documentation.

use jiff::{SignedDuration, Timestamp};
use ro_util::{AccountId, CharacterId};
use sqlx::{PgConnection, PgPool};

use super::{
    GM_PAGE_ROWS, OWN_TICKETS_SHOWN, TicketBody, TicketCategory, TicketError, TicketMessage,
    TicketStatus, TicketSummary, TicketView, audit_detail, check_limits,
};
use crate::DbError;
use crate::repo::account_event::{AccountEventKind, AccountEventSource};
use crate::repo::timestamp;

/// The selected columns of a summary, `t` the ticket, `a` its account, `c` its character.
const SUMMARY_COLUMNS: &str = "t.support_ticket_id, t.account_id, a.login_name, t.character_id, c.name, \
     t.category, t.status, (extract(epoch FROM t.created_at) * 1000000)::bigint, \
     (extract(epoch FROM t.updated_at) * 1000000)::bigint, \
     (extract(epoch FROM t.closed_at) * 1000000)::bigint, t.player_unread, t.gm_unread \
     FROM game.support_ticket t JOIN game.account a ON a.account_id = t.account_id \
     LEFT JOIN game.character c ON c.character_id = t.character_id";

type SummaryRow = (
    i64,
    i64,
    String,
    Option<i64>,
    Option<String>,
    i16,
    i16,
    i64,
    i64,
    Option<i64>,
    bool,
    bool,
);

fn summary_of(row: SummaryRow) -> Result<TicketSummary, DbError> {
    let (id, account, account_name, character, character_name, category, status) =
        (row.0, row.1, row.2, row.3, row.4, row.5, row.6);
    let (created, updated, closed, player_unread, gm_unread) =
        (row.7, row.8, row.9, row.10, row.11);
    Ok(TicketSummary {
        id,
        account: AccountId(account),
        account_name,
        character: character.map(|c| (CharacterId(c), character_name.unwrap_or_default())),
        category: TicketCategory::from_code(category)
            .ok_or(DbError::StoredValue("support_ticket.category"))?,
        status: TicketStatus::from_code(status)
            .ok_or(DbError::StoredValue("support_ticket.status"))?,
        created_at: timestamp("created_at", created)?,
        updated_at: timestamp("updated_at", updated)?,
        closed_at: closed.map(|at| timestamp("closed_at", at)).transpose()?,
        player_unread,
        gm_unread,
    })
}

/// The support tickets on Postgres.
#[derive(Debug, Clone)]
pub struct PgSupportTickets {
    pool: PgPool,
}

impl PgSupportTickets {
    /// The tickets on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    // ------------------------------------------------------------ the player's side

    /// Opens a ticket of `account` with its first message; returns its number.
    ///
    /// # Errors
    /// [`TicketError::TooManyOpen`], [`TicketError::TooManyMessages`], [`TicketError::Db`].
    pub async fn open(
        &self,
        account: AccountId,
        character: Option<CharacterId>,
        category: TicketCategory,
        body: &TicketBody,
        at: Timestamp,
    ) -> Result<i64, TicketError> {
        let mut tx = self.pool.begin().await?;
        lock_account(&mut tx, account).await?;
        let open: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM game.support_ticket WHERE account_id = $1 AND status <> $2",
        )
        .bind(account.0)
        .bind(TicketStatus::Closed.code())
        .fetch_one(&mut *tx)
        .await?;
        check_limits(open, written_since(&mut tx, account, at).await?, true)?;
        let id: i64 = sqlx::query_scalar(
            "INSERT INTO game.support_ticket
                 (account_id, character_id, category, status, created_at, updated_at, player_unread,
                  gm_unread)
             VALUES ($1, $2, $3, $4, TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond',
                     TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond', false, true)
             RETURNING support_ticket_id",
        )
        .bind(account.0)
        .bind(character.map(|c| c.0))
        .bind(category.code())
        .bind(TicketStatus::Open.code())
        .bind(at.as_microsecond())
        .fetch_one(&mut *tx)
        .await?;
        add_message(&mut tx, id, account, false, body, at).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(id)
    }

    /// The newest [`OWN_TICKETS_SHOWN`] tickets of `account`, the last changed first.
    ///
    /// # Errors
    /// [`TicketError::Db`].
    pub async fn own(&self, account: AccountId) -> Result<Vec<TicketSummary>, TicketError> {
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS} WHERE t.account_id = $1 \
             ORDER BY t.updated_at DESC, t.support_ticket_id DESC LIMIT $2"
        );
        let rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(account.0)
            .bind(OWN_TICKETS_SHOWN)
            .fetch_all(&self.pool)
            .await?;
        let tickets: Vec<TicketSummary> = rows
            .into_iter()
            .map(summary_of)
            .collect::<Result<_, DbError>>()?;
        Ok(tickets)
    }

    /// How many tickets of `account` have a GM's answer or close the player has not looked at.
    ///
    /// # Errors
    /// [`TicketError::Db`].
    pub async fn unread(&self, account: AccountId) -> Result<i64, TicketError> {
        Ok(sqlx::query_scalar(
            "SELECT count(*) FROM game.support_ticket WHERE account_id = $1 AND player_unread",
        )
        .bind(account.0)
        .fetch_one(&self.pool)
        .await?)
    }

    /// The ticket `ticket` of `account` with its messages; the player has looked at it now.
    ///
    /// # Errors
    /// [`TicketError::NotFound`] (also for a ticket of another account), [`TicketError::Db`].
    pub async fn read_own(
        &self,
        account: AccountId,
        ticket: i64,
    ) -> Result<TicketView, TicketError> {
        let mut tx = self.pool.begin().await?;
        let seen = sqlx::query(
            "UPDATE game.support_ticket SET player_unread = false
             WHERE support_ticket_id = $1 AND account_id = $2",
        )
        .bind(ticket)
        .bind(account.0)
        .execute(&mut *tx)
        .await?;
        if seen.rows_affected() != 1 {
            return Err(TicketError::NotFound);
        }
        let view = view(&mut tx, ticket).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(view)
    }

    /// The player of `account` writes `body` to its ticket `ticket`, which waits for a GM again.
    ///
    /// # Errors
    /// [`TicketError::NotFound`], [`TicketError::Closed`], [`TicketError::TooManyMessages`],
    /// [`TicketError::Db`].
    pub async fn reply(
        &self,
        account: AccountId,
        ticket: i64,
        body: &TicketBody,
        at: Timestamp,
    ) -> Result<(), TicketError> {
        let mut tx = self.pool.begin().await?;
        lock_account(&mut tx, account).await?;
        let (owner, status) = lock_ticket(&mut tx, ticket).await?;
        if owner != account {
            return Err(TicketError::NotFound);
        }
        if status == TicketStatus::Closed {
            return Err(TicketError::Closed);
        }
        check_limits(0, written_since(&mut tx, account, at).await?, false)?;
        add_message(&mut tx, ticket, account, false, body, at).await?;
        sqlx::query(
            "UPDATE game.support_ticket SET status = $2, gm_unread = true, player_unread = false,
                 updated_at = greatest(updated_at,
                     TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond')
             WHERE support_ticket_id = $1",
        )
        .bind(ticket)
        .bind(TicketStatus::Open.code())
        .bind(at.as_microsecond())
        .execute(&mut *tx)
        .await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The player of `account` closes its ticket `ticket`. A closed one stays as it is.
    ///
    /// # Errors
    /// [`TicketError::NotFound`], [`TicketError::Closed`], [`TicketError::Db`].
    pub async fn close_own(
        &self,
        account: AccountId,
        ticket: i64,
        at: Timestamp,
    ) -> Result<(), TicketError> {
        let mut tx = self.pool.begin().await?;
        let (owner, status) = lock_ticket(&mut tx, ticket).await?;
        if owner != account {
            return Err(TicketError::NotFound);
        }
        if status == TicketStatus::Closed {
            return Err(TicketError::Closed);
        }
        close(&mut tx, ticket, account, false, at).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    // ------------------------------------------------------------ the GM's side

    /// Page `page` (from 0) of the tickets in `status` (all with `None`): the ones a GM has not looked at
    /// first, then the oldest change first; and whether another page follows.
    ///
    /// # Errors
    /// [`TicketError::Db`].
    pub async fn gm_list(
        &self,
        status: Option<TicketStatus>,
        page: u16,
    ) -> Result<(Vec<TicketSummary>, bool), TicketError> {
        let sql = format!(
            "SELECT {SUMMARY_COLUMNS} WHERE ($1::int2 IS NULL OR t.status = $1) \
             ORDER BY t.gm_unread DESC, t.updated_at, t.support_ticket_id LIMIT $2 OFFSET $3"
        );
        let mut rows: Vec<SummaryRow> = sqlx::query_as(sqlx::AssertSqlSafe(sql))
            .bind(status.map(TicketStatus::code))
            .bind(GM_PAGE_ROWS.saturating_add(1))
            .bind(GM_PAGE_ROWS.saturating_mul(i64::from(page)))
            .fetch_all(&self.pool)
            .await?;
        let more = i64::try_from(rows.len()).unwrap_or(i64::MAX) > GM_PAGE_ROWS;
        rows.truncate(usize::try_from(GM_PAGE_ROWS).unwrap_or(usize::MAX));
        let tickets: Vec<TicketSummary> = rows
            .into_iter()
            .map(summary_of)
            .collect::<Result<_, DbError>>()?;
        Ok((tickets, more))
    }

    /// The ticket `ticket` with its messages; a GM has looked at it now.
    ///
    /// # Errors
    /// [`TicketError::NotFound`], [`TicketError::Db`].
    pub async fn gm_read(&self, ticket: i64) -> Result<TicketView, TicketError> {
        let mut tx = self.pool.begin().await?;
        let seen = sqlx::query(
            "UPDATE game.support_ticket SET gm_unread = false WHERE support_ticket_id = $1",
        )
        .bind(ticket)
        .execute(&mut *tx)
        .await?;
        if seen.rows_affected() != 1 {
            return Err(TicketError::NotFound);
        }
        let view = view(&mut tx, ticket).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(view)
    }

    /// The GM `gm` answers `ticket` with `body`: the ticket waits for its player, who sees it as new; one
    /// line in the history of the ticket's account.
    ///
    /// # Errors
    /// [`TicketError::NotFound`], [`TicketError::Closed`], [`TicketError::Db`].
    pub async fn gm_answer(
        &self,
        gm: AccountId,
        ticket: i64,
        body: &TicketBody,
        at: Timestamp,
    ) -> Result<(), TicketError> {
        let mut tx = self.pool.begin().await?;
        let (owner, status) = lock_ticket(&mut tx, ticket).await?;
        if status == TicketStatus::Closed {
            return Err(TicketError::Closed);
        }
        add_message(&mut tx, ticket, gm, true, body, at).await?;
        sqlx::query(
            "UPDATE game.support_ticket SET status = $2, player_unread = true, gm_unread = false,
                 updated_at = greatest(updated_at,
                     TIMESTAMPTZ 'epoch' + $3::bigint * INTERVAL '1 microsecond')
             WHERE support_ticket_id = $1",
        )
        .bind(ticket)
        .bind(TicketStatus::Answered.code())
        .bind(at.as_microsecond())
        .execute(&mut *tx)
        .await?;
        audit(&mut tx, owner, gm, ticket, "answered", at).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }

    /// The GM `gm` closes `ticket`; its player sees that as new. One line in the history of the ticket's
    /// account.
    ///
    /// # Errors
    /// [`TicketError::NotFound`], [`TicketError::Closed`], [`TicketError::Db`].
    pub async fn gm_close(
        &self,
        gm: AccountId,
        ticket: i64,
        at: Timestamp,
    ) -> Result<(), TicketError> {
        let mut tx = self.pool.begin().await?;
        let (owner, status) = lock_ticket(&mut tx, ticket).await?;
        if status == TicketStatus::Closed {
            return Err(TicketError::Closed);
        }
        close(&mut tx, ticket, gm, true, at).await?;
        audit(&mut tx, owner, gm, ticket, "closed", at).await?;
        tx.commit().await.map_err(DbError::commit)?;
        Ok(())
    }
}

/// Holds the account's row until the transaction ends: the writes of one account are counted one after the
/// other. `NO KEY UPDATE` leaves the rows that only refer to the account free.
async fn lock_account(tx: &mut PgConnection, account: AccountId) -> Result<(), TicketError> {
    let found: Option<i64> = sqlx::query_scalar(
        "SELECT account_id FROM game.account WHERE account_id = $1 FOR NO KEY UPDATE",
    )
    .bind(account.0)
    .fetch_optional(&mut *tx)
    .await?;
    found.map(|_| ()).ok_or(TicketError::NotFound)
}

/// Locks the ticket and returns its account and state.
async fn lock_ticket(
    tx: &mut PgConnection,
    ticket: i64,
) -> Result<(AccountId, TicketStatus), TicketError> {
    let row: Option<(i64, i16)> = sqlx::query_as(
        "SELECT account_id, status FROM game.support_ticket WHERE support_ticket_id = $1
         FOR NO KEY UPDATE",
    )
    .bind(ticket)
    .fetch_optional(&mut *tx)
    .await?;
    let (account, status) = row.ok_or(TicketError::NotFound)?;
    let status =
        TicketStatus::from_code(status).ok_or(DbError::StoredValue("support_ticket.status"))?;
    Ok((AccountId(account), status))
}

/// The messages the player of `account` wrote in the hour before `at`.
async fn written_since(
    tx: &mut PgConnection,
    account: AccountId,
    at: Timestamp,
) -> Result<i64, TicketError> {
    let since = at
        .checked_sub(SignedDuration::from_hours(1))
        .unwrap_or(Timestamp::MIN);
    Ok(sqlx::query_scalar(
        "SELECT count(*) FROM game.support_ticket_message
         WHERE author_account_id = $1 AND NOT from_gm
           AND written_at > TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond'",
    )
    .bind(account.0)
    .bind(since.as_microsecond())
    .fetch_one(&mut *tx)
    .await?)
}

async fn add_message(
    tx: &mut PgConnection,
    ticket: i64,
    author: AccountId,
    from_gm: bool,
    body: &TicketBody,
    at: Timestamp,
) -> Result<(), TicketError> {
    sqlx::query(
        "INSERT INTO game.support_ticket_message
             (support_ticket_id, written_at, author_account_id, from_gm, body)
         VALUES ($1, TIMESTAMPTZ 'epoch' + $2::bigint * INTERVAL '1 microsecond', $3, $4, $5)",
    )
    .bind(ticket)
    .bind(at.as_microsecond())
    .bind(author.0)
    .bind(from_gm)
    .bind(body.as_str())
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// Closes the ticket; `by_gm` lets its player see it as new.
async fn close(
    tx: &mut PgConnection,
    ticket: i64,
    by: AccountId,
    by_gm: bool,
    at: Timestamp,
) -> Result<(), TicketError> {
    sqlx::query(
        "UPDATE game.support_ticket SET status = $2, player_unread = $4, gm_unread = false,
             closed_by_account_id = $3,
             closed_at = greatest(updated_at, TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond'),
             updated_at = greatest(updated_at, TIMESTAMPTZ 'epoch' + $5::bigint * INTERVAL '1 microsecond')
         WHERE support_ticket_id = $1",
    )
    .bind(ticket)
    .bind(TicketStatus::Closed.code())
    .bind(by.0)
    .bind(by_gm)
    .bind(at.as_microsecond())
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The history line of a GM's action on a ticket of `owner`: what and which ticket, never the text.
async fn audit(
    tx: &mut PgConnection,
    owner: AccountId,
    gm: AccountId,
    ticket: i64,
    what: &'static str,
    at: Timestamp,
) -> Result<(), TicketError> {
    sqlx::query(
        "INSERT INTO game.account_event
             (occurred_at, account_id, kind, source, actor_account_id, detail)
         VALUES (TIMESTAMPTZ 'epoch' + $1::bigint * INTERVAL '1 microsecond', $2, $3, $4, $5, $6)",
    )
    .bind(at.as_microsecond())
    .bind(owner.0)
    .bind(AccountEventKind::GmCommand.code())
    .bind(AccountEventSource::Gm.code())
    .bind(gm.0)
    .bind(audit_detail(ticket, what))
    .execute(&mut *tx)
    .await?;
    Ok(())
}

/// The ticket and its messages.
async fn view(tx: &mut PgConnection, ticket: i64) -> Result<TicketView, TicketError> {
    let sql = format!("SELECT {SUMMARY_COLUMNS} WHERE t.support_ticket_id = $1");
    let row: SummaryRow = sqlx::query_as(sqlx::AssertSqlSafe(sql))
        .bind(ticket)
        .fetch_one(&mut *tx)
        .await?;
    let messages: Vec<(i64, bool, String)> = sqlx::query_as(
        "SELECT (extract(epoch FROM written_at) * 1000000)::bigint, from_gm, body
         FROM game.support_ticket_message WHERE support_ticket_id = $1
         ORDER BY written_at, support_ticket_message_id",
    )
    .bind(ticket)
    .fetch_all(&mut *tx)
    .await?;
    let messages = messages
        .into_iter()
        .map(|(at, from_gm, body)| {
            Ok(TicketMessage {
                written_at: timestamp("written_at", at)?,
                from_gm,
                body,
            })
        })
        .collect::<Result<_, DbError>>()?;
    Ok(TicketView {
        summary: summary_of(row)?,
        messages,
    })
}
