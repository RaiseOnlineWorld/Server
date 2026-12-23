//! The auto-loot filter of a character (`game.character_auto_loot`, Rise `AutoLootSettings`;
//! `docs/data/tables/character_auto_loot.md`; Phase 4 Task 35, K210 (1)): read with the character's
//! entry and written by its save. A character that never set one has no row.

use crate::DbError;

/// One stored filter.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CharacterAutoLoot {
    /// `item_groups` (`AutoLootItemGroup`).
    pub item_groups: Vec<i16>,
    /// `item_classes` (`EItemClassQuality`).
    pub item_classes: Vec<i16>,
    /// `takes_countable`.
    pub takes_countable: bool,
    /// `minimum_sell_price`, not negative.
    pub minimum_sell_price: i32,
}

/// The filter of `character`, if it set one.
pub(crate) async fn fetch(
    tx: &mut sqlx::PgConnection,
    character: i64,
) -> Result<Option<CharacterAutoLoot>, DbError> {
    Ok(sqlx::query_as!(
        CharacterAutoLoot,
        "SELECT item_groups, item_classes, takes_countable, minimum_sell_price
         FROM game.character_auto_loot WHERE character_id = $1",
        character
    )
    .fetch_optional(&mut *tx)
    .await?)
}

/// Writes the filter of `character` over the stored one.
pub(crate) async fn store(
    tx: &mut sqlx::PgConnection,
    character: i64,
    filter: &CharacterAutoLoot,
) -> Result<(), DbError> {
    sqlx::query!(
        "INSERT INTO game.character_auto_loot
             (character_id, item_groups, item_classes, takes_countable, minimum_sell_price)
         VALUES ($1, $2, $3, $4, $5)
         ON CONFLICT (character_id) DO UPDATE SET
             item_groups = EXCLUDED.item_groups, item_classes = EXCLUDED.item_classes,
             takes_countable = EXCLUDED.takes_countable,
             minimum_sell_price = EXCLUDED.minimum_sell_price",
        character,
        &filter.item_groups[..],
        &filter.item_classes[..],
        filter.takes_countable,
        filter.minimum_sell_price,
    )
    .execute(&mut *tx)
    .await?;
    Ok(())
}
