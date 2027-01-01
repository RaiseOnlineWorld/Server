-- Phase 11 BATCH17-A item 4 (RE E2 and A4, 2026-12-30; PN 11.0.3): the two gates of Blood Valley (zone -1,
-- L_BloodValley), seeded as content 0914 seeded Death Valley's two floor gates of client 17.0.1.
--
-- RE E2 (docs/phase-11/re-p11-e2-bloodvalley-gates.md on phase-4-item): the gates of Blood Valley are exactly the two
-- AbysActor_C Gate1_0 and Gate1_1 (the six NPC_C of the level are the nations' vendors); their "Pass through" menu sends
-- no gate-specific request: the jump is the generic gate request c2s 0x05/0x03 (the menu index and the gate's GUID),
-- the same request as every floor gate (docs/phase-5/narun-tower.md section 3). RE A4
-- (re-p11-a4-bloodvalley-gate-props.md): each instance carries only GateMesh and GateGUID; GateName and GatePlayetTown
-- stay at the class default. The menu (AbsList) is the class's own property and the level export holds it per actor.
-- PN 11.0.3 (29 Oct 2025): a gate takes a player near the left, central or right monument; the menus are "Top Left",
-- "Center", "Top Right".
--
-- Every value is read from the level export v9 of build 2026-12-23 (data/levels/level-actors.jsonl): GateGUID,
-- Nation (Nation::ALL = 0), ClickDistance (2000), the RelativeLocation of each gate's DefaultSceneRoot (the f32 values
-- written as doubles) and its AbsList (PlayerTown = a PlayerTown_C of the same level, imported into
-- content.map_start_point; zoneNumber 0 = the gate's own zone). Gate1_0 leads to the Karus points CzHumanGate_6..8,
-- Gate1_1 to the El Morad points CzHumanGate_0..2. None is chosen. Blood Valley stays a level of an open map
-- (is_floor_level false, K397 (7)). The rows are those of docs/data/tables/map_floor_gate.md section 6, which waited
-- for this round.

INSERT INTO content.map_floor_gate
    (level_path, actor_name, gate_guid, location_x, location_y, location_z, nation, click_distance, is_floor_level)
VALUES
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_0', '42F47A26-4C9264AC-DB0BB7BB-804012F5', -345152.3125, -434688.15625, -46117.95703125, 0, 2000, false),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_1', 'CF7961EA-44942059-352A9F94-78644579', -375379.28125, -402102.59375, -46237.95703125, 0, 2000, false);

INSERT INTO content.map_floor_gate_destination (level_path, actor_name, list_index, start_point_name, zone_id)
VALUES
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_0', 0, 'CzHumanGate_6', 0),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_0', 1, 'CzHumanGate_7', 0),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_0', 2, 'CzHumanGate_8', 0),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_1', 0, 'CzHumanGate_0', 0),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_1', 1, 'CzHumanGate_1', 0),
    ('/Game/Maps/BloodValley/L_BloodValley', 'Gate1_1', 2, 'CzHumanGate_2', 0);
