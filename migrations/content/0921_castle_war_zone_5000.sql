-- K399 (1) (user, 2026-12-28): the castle war is fought in a room of its own on L_CastleDefenceWar, an event level of
-- zone 5000 (Narungard), reached at Narungard's endpoint, as the room events share their numbers (Dragon's Lair
-- 15500, Deathmatch 18000). 5000 is the number the level's own ChatArea Zone Info says; it stays guessed until a
-- recording of the official war. Until now the level stood in the provisional zone -4, which no server can serve (K62
-- D5, G-P7-05); zone -4 keeps its row, without a level.
--
-- 1. The level moves to zone 5000 as an event level, not its default (Narungard stays the default). A database whose
--    spawn groups were seeded already moves their zone link with it; a new database gets the link from the seed
--    (`ro-import level-spawner` links a level's groups to every zone content.zone_map lists for it).
-- 2. Event -23 runs in rooms in zone 5000, and a schedule that names zone -4 names 5000. A new database gets the same from the seed (level_spawner/room_events.rs).
-- 3. Its settings name the level (level_spawner/settings.rs CASTLE_WAR_LEVEL, the same text). A value the operator has
--    set already is kept.

INSERT INTO content.zone_map
    (zone_id, level_path, map_name, level_selection, is_default, landing_level_number, row_status, row_basis)
SELECT 5000, level_path, map_name, 'event', false, landing_level_number, 'guessed',
    row_basis || '; K399 (1): an event level of zone 5000, moved from the provisional zone -4 (content 0921)'
FROM content.zone_map
WHERE zone_id = -4 AND level_path = '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar'
ON CONFLICT (zone_id, level_path) DO NOTHING;

UPDATE content.zone_spawn_group
SET zone_id = 5000,
    row_basis = row_basis || '; K399 (1): zone 5000, moved from the provisional zone -4 (content 0921)'
WHERE zone_id = -4 AND level_path = '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar';

DELETE FROM content.zone_map
WHERE zone_id = -4 AND level_path = '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar';

UPDATE content.event_definition
SET zone_id = 5000, run_mode = 'instance'
WHERE code = 'castle_defence_war' AND zone_id = -4;

UPDATE content.event_schedule AS s
SET zone_id = 5000
FROM content.event_definition AS e
WHERE s.event_id = e.event_id AND e.code = 'castle_defence_war' AND s.zone_id = -4;

UPDATE content.event_definition SET
    configuration = '{"level_path": "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"}'::jsonb || configuration,
    row_basis = row_basis || '; K399 (1): fought in a room of its own on L_CastleDefenceWar, an event level of zone 5000 (Narungard) on Narungard''s endpoint, as the room events share their numbers; 5000 is the number the level''s ChatArea Zone Info says, guessed until a recording (it was the provisional zone -4)'
WHERE code = 'castle_defence_war' AND NOT configuration ? 'level_path';
