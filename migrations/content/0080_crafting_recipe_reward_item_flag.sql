-- Phase 4 Task 32: the flag of the item a recipe gives (Rise ExchangeRewardItemInfo.bFlag), which the
-- server body of the craft passes on to the item it gives. Table document:
-- docs/data/tables/crafting_recipe_reward.md. Approved 2026-12-22 (K209 (1)); the meaning is inferred.
-- Rows of an earlier import get 0 until the next import fills the column.

ALTER TABLE content.crafting_recipe_reward ADD COLUMN item_flag smallint NOT NULL DEFAULT 0;
ALTER TABLE content.crafting_recipe_reward ALTER COLUMN item_flag DROP DEFAULT;

COMMENT ON COLUMN content.crafting_recipe_reward.item_flag IS 'Rise: bFlag; enum: ItemFlag';
