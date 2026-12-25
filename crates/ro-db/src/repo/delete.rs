//! The soft delete of a character with everything social it leaves behind (Phase 6 Task 3).
//!
//! No production code deletes a character yet; whoever adds it uses this function, so that a deleted
//! character never keeps a clan's place, a friend or goods on sale. Its box keeps what it holds: the row
//! can be restored.
//!
//! The actors of the clans, the friends and the market hold these rows in memory. The caller tells them
//! after the commit, and freezes the character's listings before it.

use jiff::Timestamp;
use ro_util::{CharacterId, ClanId};
use sqlx::PgPool;

use super::market::{ClaimReason, ListingId, close_listing};
use super::social::{SocialRepoError, one_row};
use super::{clan, item_pg, trade};

/// The conflict of a character that leads a clan.
pub(crate) const LEADS_A_CLAN: &str = "the character leads a clan";

/// Deletes characters.
#[derive(Debug, Clone)]
pub struct PgCharacterDeletion {
    pool: PgPool,
}

impl PgCharacterDeletion {
    /// On `pool`.
    pub fn new(pool: PgPool) -> Self {
        Self { pool }
    }

    /// Marks `character` deleted at `at` in one transaction with the end of its membership, applications
    /// and friendships; its listings end, their goods and deposits go to its box.
    ///
    /// # Errors
    /// [`SocialRepoError::Conflict`] for a clan's leader and for a character that is not there; nothing
    /// was changed.
    pub async fn delete(
        &self,
        character: CharacterId,
        at: Timestamp,
    ) -> Result<(), SocialRepoError> {
        let mut tx = self.pool.begin().await?;
        item_pg::defer_slot_keys(&mut tx).await?;
        trade::lock_characters(&mut tx, &[character]).await?;
        let clan_id = sqlx::query_scalar!(
            "SELECT clan_id FROM game.clan_member WHERE character_id = $1",
            character.0
        )
        .fetch_optional(&mut *tx)
        .await?;
        let leads = sqlx::query_scalar!(
            r#"SELECT count(*) AS "leads!" FROM game.clan
               WHERE leader_character_id = $1 AND disbanded_at IS NULL"#,
            character.0
        )
        .fetch_one(&mut *tx)
        .await?;
        if leads > 0 {
            return Err(SocialRepoError::Conflict(LEADS_A_CLAN));
        }
        if let Some(clan_id) = clan_id {
            clan::leave(&mut tx, ClanId(clan_id), character, at).await?;
        }
        clan::drop_applications(&mut tx, character).await?;
        sqlx::query!(
            "DELETE FROM game.character_friend WHERE character_id = $1 OR friend_character_id = $1",
            character.0
        )
        .execute(&mut *tx)
        .await?;
        let listings = sqlx::query_scalar!(
            "SELECT market_listing_id FROM game.market_listing
             WHERE character_id = $1 ORDER BY market_listing_id FOR UPDATE",
            character.0
        )
        .fetch_all(&mut *tx)
        .await?;
        for listing in listings {
            let (listing, reason) = (ListingId(listing), ClaimReason::Cancelled);
            close_listing(&mut tx, listing, character, reason, None, at).await?;
        }
        sqlx::query!(
            "DELETE FROM game.market_stall WHERE character_id = $1",
            character.0
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "DELETE FROM game.market_order_place WHERE character_id = $1",
            character.0
        )
        .execute(&mut *tx)
        .await?;
        let done = sqlx::query!(
            "UPDATE game.character
             SET deleted_at = TIMESTAMPTZ 'epoch' + $2::int8 * INTERVAL '1 microsecond'
             WHERE character_id = $1 AND deleted_at IS NULL",
            character.0,
            at.as_microsecond(),
        )
        .execute(&mut *tx)
        .await?;
        one_row(&done, super::item::NO_CHARACTER)?;
        item_pg::check_deferred_keys(&mut tx).await?;
        item_pg::commit(tx).await?;
        Ok(())
    }
}
