//! Reports of players about chat (`game.chat_report`, Phase 6 Task 3, used by Task 19;
//! `docs/data/tables/chat_report.md`). The text is personal: it never reaches a log line (R-SEC-1).

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use crate::DbError;

/// One report; its `Debug` hides the text.
#[derive(Clone, PartialEq, Eq)]
pub struct ChatReport {
    /// Who reports.
    pub reporter: CharacterId,
    /// Who is reported.
    pub target: CharacterId,
    /// At most 200 characters.
    pub title: String,
    /// At most 4000 characters.
    pub body: String,
    /// Server time.
    pub at: Timestamp,
}

impl std::fmt::Debug for ChatReport {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ChatReport")
            .field("reporter", &self.reporter)
            .field("target", &self.target)
            .field("at", &self.at)
            .finish_non_exhaustive()
    }
}

/// Writes reports to Postgres.
#[derive(Debug, Clone)]
pub struct PgChatReports {
    pool: PgPool,
}

impl PgChatReports {
    /// A writer on `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Stores `report`.
    ///
    /// # Errors
    /// [`DbError`]; a text that is too long is refused by the table.
    pub async fn insert(&self, report: &ChatReport) -> Result<(), DbError> {
        sqlx::query!(
            "INSERT INTO game.chat_report
                 (reporter_character_id, target_character_id, title, body, created_at)
             VALUES ($1, $2, $3, $4, TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond')",
            report.reporter.0,
            report.target.0,
            report.title,
            report.body,
            report.at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(())
    }
}
