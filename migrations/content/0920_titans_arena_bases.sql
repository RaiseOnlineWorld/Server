-- Titan's Arena (event -105 `five_clan_crystal`): its five bases from level export v11 of build 2026-12-23 (G5,
-- docs/tools/ro-uexport.md): the FiveClansTownArena_C placed in L_ClanBoss_5v5, each named by its PlayerTown property
-- (the base) and its box, the Volume component at scale 1 (half extent, centre and yaw, cm and degrees). The arena
-- actors are placed, not spawned at run time (the export corrects RE-TA-6); the server opens them by their path and
-- takes their boxes as the base areas. Observed (level export v11).

UPDATE content.event_definition SET
    configuration = configuration || jsonb_build_object('bases', '[{"arena": "FiveClansTownArena_C_1", "town": "PlayerTown_C_1", "center_cm": [65501, 40530, -19850], "half_extent_cm": [8706, 5788, 21416], "yaw_deg": -20}, {"arena": "FiveClansTownArena_C_2", "town": "PlayerTown_C_3", "center_cm": [44460, 27180, -19850], "half_extent_cm": [5550, 8635, 12090], "yaw_deg": 0}, {"arena": "FiveClansTownArena_C_3", "town": "PlayerTown_C_5", "center_cm": [25710, 40500, -19820], "half_extent_cm": [11219, 5147, 27663], "yaw_deg": 20}, {"arena": "FiveClansTownArena_C_5", "town": "PlayerTown_C_7", "center_cm": [37369, 65540, -19850], "half_extent_cm": [7721, 9444, 27647], "yaw_deg": 20}, {"arena": "FiveClansTownArena_C_7", "town": "PlayerTown_C_9", "center_cm": [60010, 62240, -19818], "half_extent_cm": [5783, 8471, 11345], "yaw_deg": -45}]'::jsonb),
    row_basis = row_basis || '; bases: the five placed FiveClansTownArena_C of L_ClanBoss_5v5 with their PlayerTown and Volume box (observed, level export v11)'
WHERE event_id = -105;
