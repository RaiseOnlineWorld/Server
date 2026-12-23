-- The upgrade anvils of the levels (K197; Phase 4 Task 26). Design: docs/data/tables/map_anvil.md.
-- Imported by ro-import from the level export (extractor level_actor, part anvil): a placed
-- Bp_Anvil_C or a subclass. An upgrade needs one of the player's level within the client's reach.

CREATE TABLE content.map_anvil (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    CONSTRAINT map_anvil_pkey PRIMARY KEY (level_path, actor_name)
);
COMMENT ON TABLE content.map_anvil IS 'Rise: placed upgrade anvils (Bp_Anvil_C and its subclasses) of every client level';
COMMENT ON COLUMN content.map_anvil.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_anvil.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_anvil.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_anvil.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_anvil.location_z IS 'Rise: Location.Z';
