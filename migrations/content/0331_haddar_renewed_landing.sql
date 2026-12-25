-- Phase 5 Task 1c (the switch to client 17.0.0) with the landing rule of Task 5b (content 0300): the renewed
-- Haddar level `L_HaddarLighlandsNew`, zone 3000's default since content 0171, carries town points whose
-- `LevelNumber` is 4000, copied from the Hagard level it was made from (docs/tools/level-data-17.0.0.md
-- section 1). Without this row zone 3000 lands nobody: its landing takes the points of number 4000.

UPDATE content.zone_map
SET landing_level_number = 4000,
    row_basis = row_basis || '; landing 4000 (content 0331): its town points carry LevelNumber 4000'
WHERE zone_id = 3000 AND level_path = '/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew';
