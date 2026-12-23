-- The auto-loot filter of a character (Phase 4 Task 35, G-P4-23). Table document:
-- docs/data/tables/character_auto_loot.md. Approved 2026-12-22 (K210 (1)).
-- Dynamic: written by the character save only (K171); no row = the captured default filter.

CREATE TABLE game.character_auto_loot (
    character_id       bigint NOT NULL,
    item_groups        smallint[] NOT NULL,
    item_classes       smallint[] NOT NULL,
    takes_countable    boolean NOT NULL,
    minimum_sell_price integer NOT NULL,
    CONSTRAINT character_auto_loot_pkey PRIMARY KEY (character_id),
    CONSTRAINT character_auto_loot_character_id_fkey FOREIGN KEY (character_id)
        REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_auto_loot_minimum_sell_price_check CHECK (minimum_sell_price >= 0)
);

COMMENT ON TABLE game.character_auto_loot IS 'Rise: AutoLootSettings; the auto-loot filter a character set';
COMMENT ON COLUMN game.character_auto_loot.character_id IS 'server: new; owner';
COMMENT ON COLUMN game.character_auto_loot.item_groups IS 'Rise: AutoLootSettings.ItemKindList; enum: AutoLootItemGroup; empty = every group';
COMMENT ON COLUMN game.character_auto_loot.item_classes IS 'Rise: AutoLootSettings.ItemClassList; enum: EItemClassQuality';
COMMENT ON COLUMN game.character_auto_loot.takes_countable IS 'Rise: AutoLootSettings.IsCounteableLoot';
COMMENT ON COLUMN game.character_auto_loot.minimum_sell_price IS 'Rise: AutoLootSettings.MinSellPrice; gold, 0 = no limit';
