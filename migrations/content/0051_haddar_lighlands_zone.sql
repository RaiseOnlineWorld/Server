-- K190 (user, 2026-12-20): L_HaddarLighlands is a level of zone 3000, as the official session of
-- 2026-12-12 sent it, not of the guessed zone 4000, which then has no known level. Data only. The level
-- stays a candidate without a default beside the two Hagard levels of zone 3000: no zone opens by this.
-- content.zone_spawn_group references the pair (zone_id, level_path), so on a database that was imported
-- before, its rows move between the insert of the new binding and the delete of the old one.

INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis)
SELECT 3000, level_path, map_name, level_selection, is_default, 'observed',
    'official session 2026-12-12 (phase3-official-20261212-173003, TCP 23000): ZoneNumber 3000, "Haddar '
        'Lighlands 1", with the NPCs of this level (Lilith 80108); its PlayerTown points have LevelNumber '
        '3000; the level''s ChatArea Zone Info says 4000; world map HaddarLighlands; K190'
FROM content.zone_map
WHERE zone_id = 4000 AND level_path = '/Game/Maps/HaddarLighlands/L_HaddarLighlands';

UPDATE content.zone_spawn_group
SET zone_id = 3000,
    row_basis = replace(row_basis, 'zone_map row (4000, ', 'zone_map row (3000, ')
WHERE zone_id = 4000 AND level_path = '/Game/Maps/HaddarLighlands/L_HaddarLighlands';

DELETE FROM content.zone_map
WHERE zone_id = 4000 AND level_path = '/Game/Maps/HaddarLighlands/L_HaddarLighlands';
