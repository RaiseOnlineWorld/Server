-- K316 (user, 2026-12-25): the two dungeons of the client's dungeon window whose level client 17.0.0 does not ship
-- open on a best-guess shipped level, marked guessed (R-PROTO-10). Source: docs/phase-9/re-p9-dungeon-window-zone-level.md
-- (sections 2 and the map reuse answer); P9-340 stays open: an official entry names the exact package.
--   15000 Land of Despair (Bdv_MapV001) -> /Game/Maps/L_SoloDungeon, the only solo dungeon level without a title of
--         its own in DT_DungeonInfoDB; it was zone 16000, a number read from the level alone (content 0310).
--   15500 Dragon's Lair (Dungeon_Final) -> /Game/Maps/ClanDungeon/L_ClanDungeon, content's row of the provisional zone
--         -5 until the RE peer names the shared group host (FLAGGED: P9-340).
-- A level belongs to one zone (the seed `level_spawner` refuses two), so both levels move: zone 16000 and the
-- provisional zone -5 keep their rows but load no level any more, and their closed entry goes to the new numbers.
-- Data only: no new table and no new column.

-- 1. Zone 15500 as the copy of -5's row (15000 has its baseline row).
CREATE TEMP TABLE k316_zone AS SELECT * FROM content.zone_definition WHERE zone_id = -5;
UPDATE k316_zone SET
    zone_id = 15500,
    row_status = 'guessed',
    row_basis = 'K316: the number of the client''s dungeon table (DungeonsInfoDT 15500, Dragon''s Lair); the values of the provisional zone -5';
INSERT INTO content.zone_definition SELECT * FROM k316_zone;
DROP TABLE k316_zone;

-- 2. The two levels to the dungeons' numbers, with their landing (content 0319).
INSERT INTO content.zone_map
    (zone_id, level_path, map_name, level_selection, is_default, landing_level_number, row_status, row_basis)
SELECT v.zone_id, m.level_path, m.map_name, m.level_selection, m.is_default, m.landing_level_number, 'guessed', v.basis
FROM content.zone_map AS m
JOIN (VALUES
    (16000, 15000, '/Game/Maps/L_SoloDungeon',
     'K316 (guessed): Land of Despair (Bdv_MapV001) has no cooked level in client 17.0.0; L_SoloDungeon is the only solo dungeon level without a title of its own in DT_DungeonInfoDB (re-p9-dungeon-window-zone-level.md); P9-340'),
    (-5, 15500, '/Game/Maps/ClanDungeon/L_ClanDungeon',
     'K316 (guessed, FLAGGED): Dragon''s Lair (Dungeon_Final) has no cooked level in client 17.0.0; content''s level of the provisional zone -5 until the RE peer names the shared group host; P9-340')
) AS v (old_zone, zone_id, level_path, basis)
    ON m.zone_id = v.old_zone AND m.level_path = v.level_path;

-- 3. What a seeded database holds of the old numbers follows the levels (a new database gets them from the seed).
UPDATE content.zone_spawn_group SET zone_id = 15000 WHERE zone_id = 16000 AND level_path = '/Game/Maps/L_SoloDungeon';
UPDATE content.zone_spawn_group SET zone_id = 15500 WHERE zone_id = -5 AND level_path = '/Game/Maps/ClanDungeon/L_ClanDungeon';
UPDATE content.event_definition SET zone_id = 15000 WHERE zone_id = 16000;
UPDATE content.event_definition SET zone_id = 15500 WHERE zone_id = -5;
UPDATE content.event_schedule SET zone_id = 15000 WHERE zone_id = 16000;
UPDATE content.event_schedule SET zone_id = 15500 WHERE zone_id = -5;
DELETE FROM content.zone_map
WHERE (zone_id, level_path) IN ((16000, '/Game/Maps/L_SoloDungeon'), (-5, '/Game/Maps/ClanDungeon/L_ClanDungeon'));

-- 4. The entry stays closed to gates as for every dungeon: only the dungeon window enters (Phase 7 Task 10).
DELETE FROM content.zone_entry_closed WHERE zone_id IN (16000, -5);
INSERT INTO content.zone_entry_closed (zone_id, opened_by, row_basis) VALUES
    (15000, 'Phase 7 Task 10', 'Land of Despair (L_SoloDungeon, K316 guessed): the dungeon window, solo'),
    (15500, 'Phase 7 Task 11c', 'Dragon''s Lair (L_ClanDungeon, K316 guessed and flagged): the dungeon window, group');
