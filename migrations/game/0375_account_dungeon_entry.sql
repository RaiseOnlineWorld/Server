-- Phase 7 Task 10 (P2, approved: K240 (1)): the dungeon entries an account has used. They count per
-- account (K229 (1)), so `game.character_dungeon_entry` (per character, no day) stays empty and unused.
-- Design: docs/data/tables/account_dungeon_entry.md. New table, additive.
CREATE TABLE game.account_dungeon_entry (
    account_id bigint NOT NULL,
    zone_id integer NOT NULL,
    counted_day integer NOT NULL,
    entry_count integer NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT account_dungeon_entry_pkey PRIMARY KEY (account_id, zone_id),
    CONSTRAINT account_dungeon_entry_account_id_fkey FOREIGN KEY (account_id) REFERENCES game.account (account_id) ON DELETE RESTRICT,
    CONSTRAINT account_dungeon_entry_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT,
    CONSTRAINT account_dungeon_entry_entry_count_check CHECK (entry_count >= 0)
);
CREATE INDEX account_dungeon_entry_zone_id_idx ON game.account_dungeon_entry (zone_id);
COMMENT ON TABLE game.account_dungeon_entry IS 'server: new; dungeon entries an account used, per dungeon and dungeon day';
COMMENT ON COLUMN game.account_dungeon_entry.account_id IS 'server: new';
COMMENT ON COLUMN game.account_dungeon_entry.zone_id IS 'Rise: Dungeon_Characters_Info.ZonePort';
COMMENT ON COLUMN game.account_dungeon_entry.counted_day IS 'server: new';
COMMENT ON COLUMN game.account_dungeon_entry.entry_count IS 'Rise: Dungeon_Characters_Info.counter';
COMMENT ON COLUMN game.account_dungeon_entry.updated_at IS 'server: new';
