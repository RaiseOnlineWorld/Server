-- Phase 5 Task 5b, package 1 (K219 (2), docs/phase-5/maps.md): Narungard, zone 5000, as an ordinary zone. Data only.
--
-- The zone row (baseline), its only level L_Narungard as default, its spawn group (spawn seed) and its gates (import)
-- are there already; the zone is served with its endpoint (tools/ro-import/src/seed.rs, endpoint 8). Its two town
-- points carry LevelNumber 5000, one per nation, so it lands without the rule of content 0300.
-- Levels: the level's own Zone Info says 1 to 83; the official server sends the levels of the client's gate table
-- instead (observed for Haddar, content 0110). DT_TeleportGateInfoDB, Narungard: 1 to 85 ("Pve,Pvp, Lv1+"), which
-- also backs the level's "attack the other nation" and "player kill zone". Never recorded: guessed.
-- Its one spawner is the seasonal Santa Claus 62005 (bossSpawner_C), which has no npc_stat row on purpose: without
-- one it does not spawn, which is right until its event.

UPDATE content.zone_definition
SET maximum_level = 85,
    row_basis = row_basis || '; maximum level 85 (guessed): client gate table DT_TeleportGateInfoDB, Narungard 1 to 85 '
        '"Pve,Pvp, Lv1+", as observed for Haddar (content 0301)'
WHERE zone_id = 5000;
