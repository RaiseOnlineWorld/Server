-- Phase 5 Task 5 (K190, K219 (2), 2026-12-22): Haddar and Hagard as ordinary zones. Data only.
--
-- Zone 3000 is L_HaddarLighlands. Its rules are those of the s2c 0x35 ZONE_INFO the official server sent (session
-- 2026-12-12, TCP 23000, frame 29623). They replace the ChatArea defaults of a level: those say "player kill
-- zone" and "attack the other nation" where the server says neither.
-- Zone 4000 is L_HagardCastle, verified by two client sources: the client's gate table DT_TeleportGateInfoDB
-- (Hagard = 4000) and LevelNumber 4000 of the level's two town points. The level's own Zone Info says 3000, but
-- Haddar's says 4000 where the server sent 3000, so it proves nothing. No session of Hagard was recorded: its
-- name and its rules (Haddar's) are guessed, so its zone_definition row stays guessed.
-- The packet names follow the levels (the baseline had them the other way round).
-- content.zone_spawn_group references the pair (zone_id, level_path): on an imported database its rows move
-- between the insert of the new binding and the delete of the old one, as in content 0051.

UPDATE content.zone_definition
SET zone_name = 'Haddar Lighlands',
    zone_packet_name = 'Eslant_Karuss',
    minimum_level = 59,
    maximum_level = 85,
    loyalty_source = 0,
    loyalty_target = 0,
    is_add_loyalty_monthly = false,
    is_attack_other_nation = false,
    is_player_kill_zone = false,
    row_status = 'observed',
    row_basis = 'wire at TCP 23000; gate table; town points. Rules: TCP 0x35 ZONE_INFO of the official session '
        '2026-12-12 ("Haddar Lighlands 1", frame 29623); packet name and network values (inferred, not on the '
        'wire): level L_HaddarLighlands ChatArea; room: inferred: no event room actor in the level'
WHERE zone_id = 3000;

UPDATE content.zone_definition
SET zone_name = 'Hagard Castle',
    zone_packet_name = 'Eslant_Human',
    minimum_level = 59,
    maximum_level = 85,
    loyalty_source = 0,
    loyalty_target = 0,
    is_add_loyalty_monthly = false,
    is_attack_other_nation = false,
    is_player_kill_zone = false,
    row_basis = 'number (verified): client gate table DT_TeleportGateInfoDB (Hagard = 4000) and LevelNumber of the '
        'town points; the level''s Zone Info says 3000. Name (guessed): the level''s. Rules (guessed): those '
        'observed in Haddar 3000, the same map of the other nation; packet name '
        'and network values: level L_HagardCastle ChatArea; room: inferred: no event room actor in the level'
WHERE zone_id = 4000;

UPDATE content.zone_map
SET is_default = true,
    level_selection = 'only'
WHERE zone_id = 3000 AND level_path = '/Game/Maps/HaddarLighlands/L_HaddarLighlands';

INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis)
SELECT 4000, level_path, map_name, 'candidate', level_path = '/Game/Maps/HagardCastle/L_HagardCastle',
    CASE level_path WHEN '/Game/Maps/HagardCastle/L_HagardCastle' THEN 'verified' ELSE 'guessed' END,
    'client gate table DT_TeleportGateInfoDB (Hagard = 4000) and LevelNumber 4000 of the level''s town points; the level''s ChatArea Zone Info '
        'says 3000; which of the two Hagard levels is live was not observed'
FROM content.zone_map
WHERE zone_id = 3000
  AND level_path IN ('/Game/Maps/HagardCastle/L_HagardCastle',
                     '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew');

UPDATE content.zone_spawn_group
SET zone_id = 4000,
    row_basis = replace(row_basis, 'zone_map row (3000, ', 'zone_map row (4000, ')
WHERE zone_id = 3000
  AND level_path IN ('/Game/Maps/HagardCastle/L_HagardCastle',
                     '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew');

DELETE FROM content.zone_map
WHERE zone_id = 3000
  AND level_path IN ('/Game/Maps/HagardCastle/L_HagardCastle',
                     '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew');
