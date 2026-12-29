-- P9-539 (K387 controller ruling; K397 (7), 2026-12-28): the floor gates (AbysActor_C) to which client 17.0.1 gives a
-- GateGUID for the first time, seeded as content 0280 seeded Narun Tower's, and a column that keeps the rules of a
-- level of floors on Narun Tower alone.
--
-- The column (CRP approved by K397 (7); docs/data/tables/map_floor_gate.md): a level whose floor gate leads to one of
-- its own points was a level of floors in ro_game::teleport::floor (its landing disks kept to the ground, a fall below
-- its lowest ground caught). That fits Narun Tower, whose floors lie kilometres apart in the air; it does not fit the
-- open valleys. `is_floor_level` says which gates' level keeps those rules: true for Narun Tower's 20, false for the
-- new ones.
--
-- The gates: two of Death Valley (zone 6000), "Dungeon Gate"s that each lead to a Tarron Camp point ("Battle Arena").
-- Blood Valley's two (Gate1_0, Gate1_1) are left out until the Five Clan event that uses that map (K397 (7), group G5):
-- their rows are in docs/data/tables/map_floor_gate.md section 6, ready for that round. Every value is read from the
-- level export v9 of build 2026-12-23 (data/levels/level-actors.jsonl, sha256 1dad0b69...): the actor's GateGUID,
-- Nation (Nation::ALL = 0) and ClickDistance (2000, the class default), the RelativeLocation of its DefaultSceneRoot
-- (the f32 values written as doubles), and its AbsList (PlayerTown = an actor of content.map_start_point in the same
-- level; zoneNumber 0 = the gate's own zone). None is chosen.

ALTER TABLE content.map_floor_gate ADD COLUMN is_floor_level boolean;
UPDATE content.map_floor_gate SET is_floor_level = true;
ALTER TABLE content.map_floor_gate ALTER COLUMN is_floor_level SET NOT NULL;
COMMENT ON COLUMN content.map_floor_gate.is_floor_level IS 'server: new (K397 (7)); true = the gate''s level is a level of floors: its landings keep to the ground and a fall below its lowest ground is caught (Narun Tower); false = a gate inside an open map';

INSERT INTO content.map_floor_gate
    (level_path, actor_name, gate_guid, location_x, location_y, location_z, nation, click_distance, is_floor_level)
VALUES
    ('/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'Gate3_0', '9CFA2518-48C23EE2-B75B0A9D-F4CD7B8E', 99790.0, 46740.0, -14801.5390625, 0, 2000, false),
    ('/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'Gate3_1', 'BA399ABD-46FEB891-CA40D9B4-66DB772E', 107840.0, 126350.0, -14721.5390625, 0, 2000, false);

INSERT INTO content.map_floor_gate_destination (level_path, actor_name, list_index, start_point_name, zone_id)
VALUES
    ('/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'Gate3_0', 0, 'TarronCamp_0', 0),
    ('/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'Gate3_1', 0, 'TarronCamp_1', 0);
