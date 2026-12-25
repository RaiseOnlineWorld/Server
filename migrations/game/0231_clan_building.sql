-- Phase 6 Task 3 (used by Task 12b, K220 (3)): the buildings of a clan and the building materials in its
-- Warehouse. Table documents: docs/data/tables/{clan_building,clan_material}.md. Approved 2026-12-22 (K231).

CREATE TABLE game.clan_building (
    clan_id            integer NOT NULL,
    building_id        integer NOT NULL,
    level              integer NOT NULL,
    upgrade_ends_at    timestamptz,
    bonus_uses         integer NOT NULL DEFAULT 0,
    bonus_ends_at      timestamptz,
    bonus_available_at timestamptz,
    CONSTRAINT clan_building_pkey PRIMARY KEY (clan_id, building_id),
    CONSTRAINT clan_building_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_building_building_id_fkey FOREIGN KEY (building_id)
        REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT,
    -- level 0 stands only while the first level is being built
    CONSTRAINT clan_building_bonus_uses_check CHECK (bonus_uses >= 0),
    CONSTRAINT clan_building_level_check CHECK (level > 0 OR (level = 0 AND upgrade_ends_at IS NOT NULL))
);
CREATE INDEX clan_building_building_id_idx ON game.clan_building (building_id);

CREATE TABLE game.clan_material (
    clan_id integer NOT NULL,
    item_id integer NOT NULL,
    amount  bigint NOT NULL,
    CONSTRAINT clan_material_pkey PRIMARY KEY (clan_id, item_id),
    CONSTRAINT clan_material_clan_id_fkey FOREIGN KEY (clan_id)
        REFERENCES game.clan (clan_id) ON DELETE RESTRICT,
    CONSTRAINT clan_material_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT clan_material_amount_check CHECK (amount > 0)
);
CREATE INDEX clan_material_item_id_idx ON game.clan_material (item_id);

COMMENT ON TABLE game.clan_building IS 'server: new; the buildings of a clan; no row = level 0';
COMMENT ON COLUMN game.clan_building.clan_id IS 'server: new';
COMMENT ON COLUMN game.clan_building.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN game.clan_building.level IS 'Rise: BuildLevel; the finished level';
COMMENT ON COLUMN game.clan_building.upgrade_ends_at IS 'server: new; when the next level is finished; NULL = nothing is being built';
COMMENT ON COLUMN game.clan_building.bonus_uses IS 'Rise: used_buff_count; how often the bonus was activated since the last repair';
COMMENT ON COLUMN game.clan_building.bonus_ends_at IS 'Rise: time (seconds of a bonus); when the running bonus ends; NULL = never activated';
COMMENT ON COLUMN game.clan_building.bonus_available_at IS 'Rise: couldown (seconds until the next one); when it can be activated again; NULL = at once';
COMMENT ON TABLE game.clan_material IS 'Rise: warehouse_slot; the building materials in the Warehouse of a clan';
COMMENT ON COLUMN game.clan_material.clan_id IS 'server: new';
COMMENT ON COLUMN game.clan_material.item_id IS 'Rise: resource_id';
COMMENT ON COLUMN game.clan_material.amount IS 'Rise: resource_quantity';
