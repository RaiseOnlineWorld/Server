-- The levels the nation zones load from client build 2026-12-17 on (K238 (3); docs/tools/level-data-17.0.0.md).
-- Data only. Moved into migrations/content with the switch of the server to client build 2026-12-17 (Phase 5 Task 1c,
-- K248, K261): from then on the server serves only that build, whose content comes with the import of its snapshot.
--
-- Each castle belongs to one nation (user, 2026-12-23): Haddar (Karus) is zone 3000, Hagard (El Morad) is zone 4000.
--
-- Content 0110 (Phase 5) gives the older castle levels the same two zones and holds the RULES of both zones
-- (content.zone_definition). It must run before this file: after it, it would set a second default for zone 3000. The
-- numbers give that order (0110 < 0171) on a new database and on one migrated before (sqlx applies every missing
-- migration in version order). This file binds the levels right with and without 0110, but without it zone 4000 has
-- only the rules of its level.

-- At most one default per zone (zone_map_zone_id_is_default_idx): the old ones go first. A world map belongs to the
-- level its definition names, so the old levels lose theirs.
UPDATE content.zone_map
SET is_default = false,
    level_selection = 'candidate',
    map_name = NULL,
    row_basis = row_basis || '; since client build 2026-12-17 its world map names another level, so the zone no longer loads it'
WHERE level_path IN (
    '/Game/Maps/ProteanKingdom/L_ProteanKingdom',
    '/Game/Maps/LunaskarKingdom/L_LunaskarKingdom',
    '/Game/Maps/HagardCastle/L_HagardCastle',
    '/Game/Maps/HaddarLighlands/L_HaddarLighlands');

UPDATE content.zone_map
SET is_default = true,
    map_name = 'ProteanKingdomNew',
    row_status = 'observed',
    row_basis = 'level ChatArea Zone Info says 1000; world map ProteanKingdomNew; level_selection candidate; live '
        'level: NMT_Welcome LevelName in the zones 1000 and 1002 of the official recording of 2026-12-22 '
        '(client build 2026-12-17)'
WHERE zone_id = 1000 AND level_path = '/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew';

INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis) VALUES
    (2000, '/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew', 'LunaskarKingdom', 'candidate', true, 'verified',
     'level ChatArea Zone Info says 2000; the world map LunaskarKingdom of client build 2026-12-17 names this level; '
     'level_selection candidate; no recording shows it yet'),
    (3000, '/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew', 'HaddarLighlands', 'candidate', true, 'verified',
     'zone: the official server sent 3000 for Haddar (session 2026-12-12, K190), gate table DT_TeleportGateInfoDB '
     '(Haddar = 3000), level ChatArea Zone Info says 3000; level: the world map HaddarLighlands of client build '
     '2026-12-17 names it; no recording shows it yet; its town points say 4000, as those of the Hagard level it was '
     'copied from; level_selection candidate');

INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis) VALUES
    (4000, '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew', 'HagardCastle', 'candidate', true, 'guessed',
     'zone: gate table DT_TeleportGateInfoDB (Hagard = 4000), LevelNumber 4000 of its town points, zone_base_id 4000 of '
     'the Hagard quests, its gate belongs to El Morad; against it: its ChatArea Zone Info and 351 of its 353 gathering '
     'nodes say 3000, as in the Haddar level; level: the world map HagardCastle of client build 2026-12-17 names it. '
     'To observe: ZoneNumber in s2c 0x35 and the port (24000) when an El Morad character takes the Hagard gate; '
     'level_selection candidate')
ON CONFLICT (zone_id, level_path) DO UPDATE
SET map_name = EXCLUDED.map_name,
    is_default = EXCLUDED.is_default,
    row_status = EXCLUDED.row_status,
    row_basis = EXCLUDED.row_basis;

-- Without 0110 the baseline's binding of this level to 3000 is still there: its spawn groups move along.
UPDATE content.zone_spawn_group
SET zone_id = 4000,
    row_basis = replace(row_basis, 'zone_map row (3000, ', 'zone_map row (4000, ')
WHERE zone_id = 3000 AND level_path = '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew';

DELETE FROM content.zone_map
WHERE zone_id = 3000 AND level_path = '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew';

-- This package is gone from client build 2026-12-17: it moved to REMAKE. The row stays a candidate that nothing
-- loads, because the snapshot of 2026-12-04 still has the level (178 spawners): its import and spawn seed need the
-- binding, and going back to that build needs it too (K248).
UPDATE content.zone_map
SET row_basis = row_basis || '; client build 2026-12-17 no longer has this package (it moved to REMAKE): kept for the older build'
WHERE zone_id = 2000 AND level_path = '/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew';
