-- Phase 6 Task 3 (Task 12b imports, K220 (3)): the clan buildings, what stands before them, what a level
-- costs and what it gives. Table document: docs/data/tables/clan_building_type.md.
-- The table is named ..._type because game.clan_building holds the buildings of a clan (rule N-3: a table name
-- is unique across both schemas).
-- Approved 2026-12-22 (K231 (2)). No foreign key from clan_building_material to content.item: the items are
-- imported, so they are not there yet when 0260 writes the rows (ruling P70); the import report counts them.

CREATE TABLE content.clan_building_type (
    building_id    integer NOT NULL,
    name_protean   text NOT NULL,
    name_lunaskar  text NOT NULL,
    maximum_level  integer NOT NULL,
    CONSTRAINT clan_building_type_pkey PRIMARY KEY (building_id),
    CONSTRAINT clan_building_type_building_id_check CHECK (building_id > 0),
    CONSTRAINT clan_building_type_maximum_level_check CHECK (maximum_level > 0)
);

CREATE TABLE content.clan_building_requirement (
    building_id          integer NOT NULL,
    level                integer NOT NULL,
    required_building_id integer NOT NULL,
    required_level       integer NOT NULL,
    CONSTRAINT clan_building_requirement_pkey PRIMARY KEY (building_id, level, required_building_id),
    CONSTRAINT clan_building_requirement_building_id_fkey FOREIGN KEY (building_id)
        REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT,
    CONSTRAINT clan_building_requirement_required_building_id_fkey FOREIGN KEY (required_building_id)
        REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT,
    CONSTRAINT clan_building_requirement_level_check CHECK (level > 0 AND required_level > 0)
);
CREATE INDEX clan_building_requirement_required_building_id_idx
    ON content.clan_building_requirement (required_building_id);

CREATE TABLE content.clan_building_level (
    cost_version    smallint NOT NULL,
    building_id     integer NOT NULL,
    level           integer NOT NULL,
    gold            bigint NOT NULL,
    battle_points   bigint NOT NULL,
    blueprints      integer NOT NULL,
    upgrade_seconds integer NOT NULL,
    CONSTRAINT clan_building_level_pkey PRIMARY KEY (cost_version, building_id, level),
    CONSTRAINT clan_building_level_building_id_fkey FOREIGN KEY (building_id)
        REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT,
    CONSTRAINT clan_building_level_cost_version_check CHECK (cost_version IN (1, 2)),
    CONSTRAINT clan_building_level_value_check CHECK (level > 0 AND gold >= 0 AND battle_points >= 0
        AND blueprints >= 0 AND upgrade_seconds > 0)
);
CREATE INDEX clan_building_level_building_id_idx ON content.clan_building_level (building_id);

CREATE TABLE content.clan_building_material (
    cost_version smallint NOT NULL,
    building_id  integer NOT NULL,
    level        integer NOT NULL,
    is_repair    boolean NOT NULL,
    item_id      integer NOT NULL,
    amount       integer NOT NULL,
    CONSTRAINT clan_building_material_pkey
        PRIMARY KEY (cost_version, building_id, level, is_repair, item_id),
    CONSTRAINT clan_building_material_level_fkey FOREIGN KEY (cost_version, building_id, level)
        REFERENCES content.clan_building_level (cost_version, building_id, level) ON DELETE RESTRICT,
    CONSTRAINT clan_building_material_amount_check CHECK (amount > 0)
);
CREATE INDEX clan_building_material_item_id_idx ON content.clan_building_material (item_id);

CREATE TABLE content.clan_building_effect (
    building_id integer NOT NULL,
    level       integer NOT NULL,
    effect_kind smallint NOT NULL,
    value       integer NOT NULL,
    CONSTRAINT clan_building_effect_pkey PRIMARY KEY (building_id, level, effect_kind),
    CONSTRAINT clan_building_effect_building_id_fkey FOREIGN KEY (building_id)
        REFERENCES content.clan_building_type (building_id) ON DELETE RESTRICT,
    CONSTRAINT clan_building_effect_level_check CHECK (level > 0)
);

COMMENT ON TABLE content.clan_building_type IS 'Rise: DT_ClanBuildingInfo (ClanBuildingInfoDT); the 15 clan buildings';
COMMENT ON COLUMN content.clan_building_type.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN content.clan_building_type.name_protean IS 'Rise: BuildNameProtean';
COMMENT ON COLUMN content.clan_building_type.name_lunaskar IS 'Rise: BuildNameLunaskar';
COMMENT ON COLUMN content.clan_building_type.maximum_level IS 'server: new; the highest level the official cost table names (F 31129)';
COMMENT ON TABLE content.clan_building_requirement IS 'Rise: DT_ClanBuildingInfo BuildingID_Control and BuildingLevel_Control; which building must stand before a level can be built';
COMMENT ON COLUMN content.clan_building_requirement.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN content.clan_building_requirement.level IS 'Rise: BuildLevel + 1; the level that is to be built (the client''s row of level n lists what n + 1 needs)';
COMMENT ON COLUMN content.clan_building_requirement.required_building_id IS 'Rise: BuildingID_Control';
COMMENT ON COLUMN content.clan_building_requirement.required_level IS 'Rise: BuildingLevel_Control';
COMMENT ON TABLE content.clan_building_level IS 'Rise: official forum thread 31129; price and time of a building level';
COMMENT ON COLUMN content.clan_building_level.cost_version IS 'server: new; 1 = Aarvad, 2 = Galantis; the setting clan_building_cost_version picks one (K227 (3))';
COMMENT ON COLUMN content.clan_building_level.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN content.clan_building_level.level IS 'Rise: BuildLevel; the level that is built';
COMMENT ON COLUMN content.clan_building_level.gold IS 'server: new; gold the clan pays';
COMMENT ON COLUMN content.clan_building_level.battle_points IS 'server: new; battle points the clan pays';
COMMENT ON COLUMN content.clan_building_level.blueprints IS 'server: new; blueprints out of the Warehouse';
COMMENT ON COLUMN content.clan_building_level.upgrade_seconds IS 'server: new; unit: seconds';
COMMENT ON TABLE content.clan_building_material IS 'Rise: official forum thread 31129; the materials of a building level, for building and for repair';
COMMENT ON COLUMN content.clan_building_material.cost_version IS 'server: new; 1 = Aarvad, 2 = Galantis';
COMMENT ON COLUMN content.clan_building_material.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN content.clan_building_material.level IS 'Rise: BuildLevel';
COMMENT ON COLUMN content.clan_building_material.is_repair IS 'server: new; true = the materials of a repair, false = of the upgrade';
COMMENT ON COLUMN content.clan_building_material.item_id IS 'server: new; the item the material name stands for';
COMMENT ON COLUMN content.clan_building_material.amount IS 'server: new; pieces';
COMMENT ON TABLE content.clan_building_effect IS 'Rise: official forum thread 31129; what a building level gives, the total at that level';
COMMENT ON COLUMN content.clan_building_effect.building_id IS 'Rise: BuildType';
COMMENT ON COLUMN content.clan_building_effect.level IS 'Rise: BuildLevel';
COMMENT ON COLUMN content.clan_building_effect.effect_kind IS 'Rise: type of the clan socket''s buffs and passives; enum: EExternalBonusTypes; from 1000 on server: new; enum: ClanBuildingEffect';
COMMENT ON COLUMN content.clan_building_effect.value IS 'server: new; in the unit of the effect kind';
