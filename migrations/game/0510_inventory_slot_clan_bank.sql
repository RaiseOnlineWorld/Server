-- Phase 6 Task 12c (K227 (2)): the Clan Bank, a place of game.inventory_slot that belongs to a clan.
-- Approved 2026-12-22 (K240 (1)). Table document: docs/data/tables/inventory_slot.md section 8.
--   103 ClanBank   slots 0..255 (how many a clan uses is a setting of the server)
-- One new column, empty for every stored row, and two checks replaced by wider ones: everything they
-- accepted before they accept now.

ALTER TABLE game.inventory_slot
    ADD COLUMN clan_id integer,
    ADD CONSTRAINT inventory_slot_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    ADD CONSTRAINT inventory_slot_clan_id_container_slot_number_key
        UNIQUE (clan_id, container, slot_number) DEFERRABLE INITIALLY IMMEDIATE,
    DROP CONSTRAINT inventory_slot_owner_check,
    ADD CONSTRAINT inventory_slot_owner_check CHECK (CASE container
        WHEN 5 THEN account_id IS NOT NULL AND character_id IS NULL AND clan_id IS NULL
        WHEN 103 THEN clan_id IS NOT NULL AND character_id IS NULL AND account_id IS NULL
        ELSE character_id IS NOT NULL AND account_id IS NULL AND clan_id IS NULL END),
    DROP CONSTRAINT inventory_slot_slot_number_check,
    ADD CONSTRAINT inventory_slot_slot_number_check CHECK (slot_number >= 0 AND (
        (container = 2 AND slot_number < 32)
        OR (container = 3 AND slot_number < 40)
        OR (container = 4 AND slot_number < 100)
        OR (container = 5 AND slot_number < 160)
        OR (container = 100 AND slot_number < 128)
        OR (container = 101 AND slot_number < 256)
        OR (container = 103 AND slot_number < 256)));
-- The column's comment is its mapping's (docs/data/mapping/inventory_slot.toml), which says the rest.
COMMENT ON COLUMN game.inventory_slot.clan_id IS 'server: new';
