-- Phase 5 Task 5c (K219 (2), K63, 2026-12-22): Narun Tower, zone 19000. Design:
-- docs/data/tables/{map_floor_gate,map_floor_gate_destination,map_sublevel}.md, evidence: docs/phase-5/narun-tower.md.
--
-- The tower is one level with 20 floors that lie 3.3 km and more apart. Its floor gates are actors of the class
-- AbysActor_C, which the level export does not hold: their rows, and those of the level's streaming sublevels, are
-- read from the client's own L_NarunTower.umap (build 2026-12-04, SHA-256 a19ba79dc978..., the file the ground data of
-- data/zones/2026-12-04 was made from); none is chosen. start_point_name names a row of
-- the imported content.map_start_point, so it is no foreign key (a server-owned table may not hold an import back);
-- the content loader refuses a name without a row.

CREATE TABLE content.map_floor_gate (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    gate_guid text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    nation smallint NOT NULL,
    click_distance real NOT NULL,
    CONSTRAINT map_floor_gate_pkey PRIMARY KEY (level_path, actor_name),
    CONSTRAINT map_floor_gate_level_path_gate_guid_key UNIQUE (level_path, gate_guid)
);
COMMENT ON TABLE content.map_floor_gate IS 'Rise: placed floor gates (AbysActor_C) of a level with floors';
COMMENT ON COLUMN content.map_floor_gate.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_floor_gate.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_floor_gate.gate_guid IS 'Rise: GateGUID; the text the client sends in c2s 0x05/0x03';
COMMENT ON COLUMN content.map_floor_gate.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_floor_gate.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_floor_gate.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_floor_gate.nation IS 'Rise: Nation; enum Nation, 0 = every nation';
COMMENT ON COLUMN content.map_floor_gate.click_distance IS 'Rise: ClickDistance; cm';

CREATE TABLE content.map_floor_gate_destination (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    list_index smallint NOT NULL,
    start_point_name text NOT NULL,
    zone_id integer NOT NULL,
    CONSTRAINT map_floor_gate_destination_pkey PRIMARY KEY (level_path, actor_name, list_index),
    CONSTRAINT map_floor_gate_destination_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name)
        REFERENCES content.map_floor_gate (level_path, actor_name) ON DELETE RESTRICT
);
COMMENT ON TABLE content.map_floor_gate_destination IS 'Rise: AbysActor_C.AbsList (absStruct); the menu of a floor gate';
COMMENT ON COLUMN content.map_floor_gate_destination.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_floor_gate_destination.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_floor_gate_destination.list_index IS 'Rise: position in AbsList; the index of c2s 0x05/0x03';
COMMENT ON COLUMN content.map_floor_gate_destination.start_point_name IS 'Rise: absStruct.PlayerTown; an actor of content.map_start_point in the same level';
COMMENT ON COLUMN content.map_floor_gate_destination.zone_id IS 'Rise: absStruct.zoneNumber; 0 = the gate''s own zone';

CREATE TABLE content.map_sublevel (
    level_path text NOT NULL,
    package_name text NOT NULL,
    CONSTRAINT map_sublevel_pkey PRIMARY KEY (level_path, package_name)
);
COMMENT ON TABLE content.map_sublevel IS 'Rise: UWorld.StreamingLevels of a level: the packages its client loads with it';
COMMENT ON COLUMN content.map_sublevel.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_sublevel.package_name IS 'Rise: ULevelStreaming.WorldAsset, its package';

INSERT INTO content.map_floor_gate
    (level_path, actor_name, gate_guid, location_x, location_y, location_z, nation, click_distance)
VALUES
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate1', '3590D17A-47D9D337-9C99868F-B297BAD7', -727298.1875, -864872.8125, -90.61615753173828, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate2', '6293E899-4BD8DF56-146DB4A8-CA77F96E', -270638.4375, -853567.1875, 307.1405029296875, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate3', 'DDDDACEB-418D0497-0BF098B9-D0160F1F', 467470.0, 119270.0, 138.46092224121094, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate4', '418CFACE-4A6E838E-37A0469B-AFC81C9B', -269770.09375, -342525.65625, 57.0, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate5', '20984E7F-410C8523-95C0198A-118464C8', -717007.75, -354115.03125, -17.999755859375, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate6', '9A92289C-41928C03-3DA295B5-AA708CF8', 130216.265625, -859586.0, -62.47966003417969, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate7', '0B27F690-494E0811-FAF6D295-858D4AFF', 126625.25, -339553.9375, -89.001708984375, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate8', '69049887-445ED3D2-E64CF099-FA85787E', 162354.84375, 629627.4375, 312.0, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate9', '470D2D15-4140FFCB-1EC5AE95-2305D67D', 849326.9375, -353317.84375, -31.001953125, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate10', 'A4099063-4A95D31D-20384A9D-EE7BC139', 481051.28125, -353753.375, -70.0, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate11', '30ECDF49-4E288EA4-CC98B0B3-7D9CC1CE', 480273.0625, -868252.375, 64.9998779296875, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate12', 'BD592F4E-4A5BA8F1-F1EE60A5-AFCAB4FA', 849087.4375, -859009.25, 52.21672058105469, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate13', '017B650A-4783106D-54406287-7423F02A', -259055.703125, 129567.4296875, 579.1691284179688, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate14', '29E6820F-4F8A6326-0BF44295-E6819F57', 499273.0, 616314.6875, -18.26612091064453, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate15', 'E8319EDF-4F5228AE-1066E5A2-AFE3649B', -714432.625, 123845.3203125, -62.0, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate16', '4257FB68-4E4FD52F-A95B79A6-081A2C16', 142442.0, 137486.75, 308.6164855957031, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate17', 'A57D4664-4FC69020-C5FF88B4-3FE20523', -268145.0, 626118.0, -70.33839416503906, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate18', '99D10D5B-470EC1B0-F7D3CD96-CDD2A0EE', -723782.0, 628313.0, 46.0, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate19', '25C0CD7D-4A3125C1-7359B4B4-40B6F5BF', 826862.75, 119882.1328125, 578.6314697265625, 0, 2000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate20', 'DAFCE549-4A741F20-3E5A8D9E-FB639EE7', 855844.625, 603511.25, -34.43231201171875, 0, 2000);

INSERT INTO content.map_floor_gate_destination (level_path, actor_name, list_index, start_point_name, zone_id)
VALUES
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate1', 0, 'Floor2', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate1', 1, 'PlayerTown_2', 7000),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate2', 0, 'Floor3_0', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate2', 1, 'HumanTown', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate3', 0, 'Floor4', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate3', 1, 'Floor2', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate4', 0, 'Floor5', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate4', 1, 'Floor3_0', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate5', 0, 'Floor6', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate5', 1, 'Floor4', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate6', 0, 'Floor7', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate6', 1, 'Floor5', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate7', 0, 'Floor8', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate7', 1, 'Floor6', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate8', 0, 'Floor9', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate8', 1, 'Floor7', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate9', 0, 'Floor10', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate9', 1, 'Floor8', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate10', 0, 'Floor11', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate10', 1, 'Floor9', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate11', 0, 'Floor12', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate11', 1, 'Floor10', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate12', 0, 'Floor13', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate12', 1, 'Floor11', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate13', 0, 'Floor14', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate13', 1, 'Floor12', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate14', 0, 'Floor15', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate14', 1, 'Floor13', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate15', 0, 'Floor16', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate15', 1, 'Floor14', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate16', 0, 'Floor17', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate16', 1, 'Floor15', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate17', 0, 'Floor18', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate17', 1, 'Floor16', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate18', 0, 'Floor19', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate18', 1, 'Floor17', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate19', 0, 'Floor20', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate19', 1, 'Floor18', 0),
    ('/Game/Maps/NarunTower/L_NarunTower', 'Gate20', 0, 'Floor19', 0);

INSERT INTO content.map_sublevel (level_path, package_name)
SELECT '/Game/Maps/NarunTower/L_NarunTower', '/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat' || n || '_P'
FROM generate_series(1, 20) AS n;

-- The level's own Zone Info says 1 to 83; the official server sends the levels of the client's gate table instead
-- (observed for Haddar, content 0110). DT_TeleportGateInfoDB, NarunDungeons: 1 to 85.
UPDATE content.zone_definition
SET maximum_level = 85,
    row_basis = row_basis || '; maximum level 85 (guessed): client gate table, as observed for Haddar (content 0280)'
WHERE zone_id = 19000;
