//! Who holds a title of the king (`game.king_title_holder`, Phase 7 Task 26). The keys of the table are the
//! rules: a title has one holder per nation and a character one title, so of two assignments at the same
//! time one is refused, whatever the server believed.

use jiff::Timestamp;
use ro_util::CharacterId;
use sqlx::PgPool;

use crate::DbError;

/// The king's own title (`content.king_title`).
pub(crate) const KING: i16 = 1;

/// A title held.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct KingTitleHolder {
    /// `Nation`, 1 or 2.
    pub nation: i32,
    /// `content.king_title.title_id`.
    pub title: i16,
    /// Who holds it.
    pub character: CharacterId,
}

/// The king's own note (K325, K331): written while he reigns, gone with his row.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KingNote {
    /// `Nation`, 1 or 2.
    pub nation: i32,
    /// The king.
    pub king: CharacterId,
    /// The note, 1 to 255 characters.
    pub note: String,
}

/// The holders in Postgres.
#[derive(Debug, Clone)]
pub struct KingTitleRepo {
    pool: PgPool,
}

impl KingTitleRepo {
    /// The repository over `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Every holder that still exists and still belongs to the nation, by nation and title.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn holders(&self) -> Result<Vec<KingTitleHolder>, DbError> {
        let rows = sqlx::query!(
            "SELECT h.nation, h.title_id, h.character_id
             FROM game.king_title_holder h
             JOIN game.character c ON c.character_id = h.character_id
             WHERE c.deleted_at IS NULL AND c.nation = h.nation
             ORDER BY h.nation, h.title_id"
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| KingTitleHolder {
                nation: r.nation,
                title: r.title_id,
                character: CharacterId(r.character_id),
            })
            .collect())
    }

    /// Gives a title; `by` = the king, `None` = an operator. `false` = the title is taken, the character has
    /// one already, or it is gone or of the other nation; nothing changes then.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn assign(
        &self,
        holder: KingTitleHolder,
        by: Option<CharacterId>,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let mut tx = self.pool.begin().await?;
        // A holder that was deleted or changed its nation has lost the title; its row must not keep the
        // place taken.
        sqlx::query!(
            "DELETE FROM game.king_title_holder h
             USING game.character c
             WHERE c.character_id = h.character_id
               AND ((h.nation = $1 AND h.title_id = $2) OR h.character_id = $3)
               AND (c.deleted_at IS NOT NULL OR c.nation <> h.nation)",
            holder.nation,
            holder.title,
            holder.character.0,
        )
        .execute(&mut *tx)
        .await?;
        let done = sqlx::query!(
            "INSERT INTO game.king_title_holder
                 (nation, title_id, character_id, assigned_by_character_id, assigned_at)
             SELECT $1::int4, $2::int2, c.character_id, $4::int8,
                    TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond'
             FROM game.character c
             WHERE c.character_id = $3 AND c.deleted_at IS NULL AND c.nation = $1::int4
             ON CONFLICT DO NOTHING",
            holder.nation,
            holder.title,
            holder.character.0,
            by.map(|character| character.0),
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        Ok(done.rows_affected() == 1)
    }

    /// The notes of the kings that still exist and still belong to their nation.
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn notes(&self) -> Result<Vec<KingNote>, DbError> {
        let rows = sqlx::query!(
            r#"SELECT h.nation, h.character_id, h.note AS "note!"
             FROM game.king_title_holder h
             JOIN game.character c ON c.character_id = h.character_id
             WHERE h.title_id = $1 AND h.note IS NOT NULL
               AND c.deleted_at IS NULL AND c.nation = h.nation
             ORDER BY h.nation"#,
            KING,
        )
        .fetch_all(&self.pool)
        .await?;
        Ok(rows
            .into_iter()
            .map(|r| KingNote {
                nation: r.nation,
                king: CharacterId(r.character_id),
                note: r.note,
            })
            .collect())
    }

    /// Writes the note of `king`, the king of `nation`; `None` takes it away. `false` = he does not reign there (any
    /// more); nothing changes then.
    ///
    /// # Errors
    /// [`DbError`], also for a note the table refuses (empty or longer than 255 characters).
    pub async fn set_note(
        &self,
        nation: i32,
        king: CharacterId,
        note: Option<&str>,
        at: Timestamp,
    ) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "UPDATE game.king_title_holder
             SET note = $4::text,
                 note_written_at = CASE WHEN $4::text IS NULL THEN NULL
                     ELSE TIMESTAMPTZ 'epoch' + $5::int8 * INTERVAL '1 microsecond' END
             WHERE nation = $1 AND title_id = $2 AND character_id = $3",
            nation,
            KING,
            king.0,
            note,
            at.as_microsecond(),
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// Takes a title from exactly this holder; `false` = the character does not hold it (any more).
    ///
    /// # Errors
    /// [`DbError`].
    pub async fn take(&self, holder: KingTitleHolder) -> Result<bool, DbError> {
        let done = sqlx::query!(
            "DELETE FROM game.king_title_holder
             WHERE nation = $1 AND title_id = $2 AND character_id = $3",
            holder.nation,
            holder.title,
            holder.character.0,
        )
        .execute(&self.pool)
        .await?;
        Ok(done.rows_affected() == 1)
    }

    /// The end of a reign: every title of the nation falls, and `king`, if there is one, gets the king's. One that was
    /// deleted or changed its nation at this moment gets nothing: the throne stays empty.
    /// For the transaction that counts the votes (Task 36).
    ///
    /// # Errors
    /// The database refused it; the caller rolls its transaction back.
    pub async fn crown(
        tx: &mut sqlx::PgConnection,
        nation: i32,
        king: Option<CharacterId>,
        at: Timestamp,
    ) -> Result<(), sqlx::Error> {
        // A character that changed its nation may still have a row in the other one.
        sqlx::query!(
            "DELETE FROM game.king_title_holder WHERE nation = $1 OR character_id = $2",
            nation,
            king.map(|character| character.0),
        )
        .execute(&mut *tx)
        .await?;
        if let Some(king) = king {
            sqlx::query!(
                "INSERT INTO game.king_title_holder
                     (nation, title_id, character_id, assigned_by_character_id, assigned_at)
                 SELECT $1::int4, $2::int2, c.character_id, NULL,
                        TIMESTAMPTZ 'epoch' + $4::int8 * INTERVAL '1 microsecond'
                 FROM game.character c
                 WHERE c.character_id = $3 AND c.deleted_at IS NULL AND c.nation = $1::int4
                 FOR SHARE",
                nation,
                KING,
                king.0,
                at.as_microsecond(),
            )
            .execute(&mut *tx)
            .await?;
        }
        Ok(())
    }
}
