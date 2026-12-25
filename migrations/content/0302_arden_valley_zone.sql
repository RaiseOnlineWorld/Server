-- Phase 5 Task 5b, package 2 (K219 (2), docs/phase-5/maps.md): Arden Valley, zone 3500, as an ordinary zone. Data only.
--
-- The zone row (baseline), its only level L_ArdenValley as default and its spawn group (spawn seed) are there
-- already; the zone is served with its endpoint (tools/ro-import/src/seed.rs, endpoint 9). The client's gate table
-- has a row for it, but no gate of any level offers it: only a GM reaches it.
-- Landing (content 0300, guessed): both town points of the level, PlayerTown5 (El Morad) and PlayerTown6_1 (Karus),
-- carry LevelNumber 21, a number no zone has; they are the zone's landing.
-- Levels: the level's own Zone Info says 1 to 83; the official server sends the levels of the client's gate table
-- instead (observed for Haddar, content 0110). DT_TeleportGateInfoDB, ArdenValley: 50 to 65 ("PvP & PvE, Lv50/65").
-- Never recorded: guessed.
-- Spawns: its 7 field slots (Draha 60023, Black Mummy 60009, Diviner 60010, Soul 60025, all with rows of content
-- 0037); its 26 towers and its monument (Nation Crystal 65001) belong to Phase 7 and do not spawn.

UPDATE content.zone_map
SET landing_level_number = 21,
    row_basis = row_basis || '; landing LevelNumber 21 (guessed): the only town points of the level (content 0302)'
WHERE zone_id = 3500 AND level_path = '/Game/Maps/ArdenValley/L_ArdenValley';

UPDATE content.zone_definition
SET minimum_level = 50,
    maximum_level = 65,
    row_basis = row_basis || '; levels 50 to 65 (guessed): client gate table DT_TeleportGateInfoDB, ArdenValley '
        '"PvP & PvE, Lv50/65", as observed for Haddar (content 0302)'
WHERE zone_id = 3500;
