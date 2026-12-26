-- K349 (user, 2026-12-25; numbering ruled by the controller under K356, 2026-12-26): the Snowball War moves to zone
-- 18501 "SnowWar". The official recording (docs/phase-9/re-p9-snowball-event.md, RE 76f35af1e) has
-- `TeleportUserSucces` ZoneID 18501, ZoneKanalID 6 and `SetZoneName` "SnowWar-18501": a room is told the zone's own
-- number, and the channel of the endpoint row that serves the zone (game 0546 and the seed: channel 6).
-- L_SnowBall was the second level of zone 18000 (Death Match, content 0312); a level belongs to one zone (the seed
-- `level_spawner` refuses two), so it moves. Data only: no new table and no new column.

-- 1. Zone 18501 as the copy of 18000's row, with its own name and number.
CREATE TEMP TABLE k349_zone AS SELECT * FROM content.zone_definition WHERE zone_id = 18000;
UPDATE k349_zone SET
    zone_id = 18501,
    zone_name = 'SnowWar',
    zone_packet_name = 'SnowWar',
    general_chat_id = 18501,
    trade_chat_id = 18501,
    row_status = 'guessed',
    row_basis = 'K349: the official Snowball War room is zone 18501 "SnowWar" on channel 6 (RE 76f35af1e); the values of zone 18000, whose second level L_SnowBall was';
INSERT INTO content.zone_definition SELECT * FROM k349_zone;
DROP TABLE k349_zone;

-- 2. The level to the new zone, with its landing (content 0319).
INSERT INTO content.zone_map
    (zone_id, level_path, map_name, level_selection, is_default, landing_level_number, row_status, row_basis)
SELECT 18501, m.level_path, m.map_name, m.level_selection, true, m.landing_level_number, 'guessed',
       'K349: the Snowball War''s level in its own zone 18501 (RE 76f35af1e)'
FROM content.zone_map AS m
WHERE m.zone_id = 18000 AND m.level_path = '/Game/Maps/Deathmatch/MAP/L_SnowBall';

-- 3. What a seeded database holds of the old number follows the level (a new database gets it from the seed).
UPDATE content.zone_spawn_group SET zone_id = 18501
WHERE zone_id = 18000 AND level_path = '/Game/Maps/Deathmatch/MAP/L_SnowBall';
UPDATE content.event_definition SET zone_id = 18501 WHERE code = 'snowball_war' AND zone_id = 18000;
UPDATE content.event_schedule AS s SET zone_id = 18501
FROM content.event_definition AS d
WHERE s.event_id = d.event_id AND d.code = 'snowball_war' AND s.zone_id = 18000;
DELETE FROM content.zone_map WHERE zone_id = 18000 AND level_path = '/Game/Maps/Deathmatch/MAP/L_SnowBall';

-- 4. The entry stays closed to gates: only the event's registration enters (Phase 7 Task 17).
INSERT INTO content.zone_entry_closed (zone_id, opened_by, row_basis) VALUES
    (18501, 'Phase 7 Task 17', 'Snowball War (L_SnowBall, K349): event registration');
