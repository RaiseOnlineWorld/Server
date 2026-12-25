-- Phase 5 Task 5b, packages 3, 4 and 6 (K219 (2), 2026-12-23): where a player lands in the closed zones. Data only.
--
-- DEPENDS ON PACKAGE 0 (branch phase-5/maps-stage2a, content 0300 .. 0309): the column
-- content.zone_map.landing_level_number (NULL = the zone's own number) and the rule that a town point of nation 0
-- (Nation::All) serves both nations. All of this branch's writes of that column stand in this one file, so a column of
-- another name is changed here only (C:\rizeonline\.superpowers\sdd\notes\p5-maps-stage2.md).
--
-- ZoneTable::town_points takes only the points whose LevelNumber is the zone's number; in these levels the town points
-- carry another zone's number (the zone their players come from, or a copy's) or 0. Each value below is the LevelNumber
-- the level's own PlayerTown_C actors carry (level export of build 2026-12-04), so every one of the level's town points
-- of the nation counts. Guessed: which point the official server takes is not observed (map_start_point.md question 2).
-- Without a landing a GM's order without a position, the town return and the revive have no target there.
--
-- Known hole: L_ClanBoss_5v5 (2500) has five town points, all of Karus: an El Morad player has none (a team arena,
-- Phase 7 Task 11c). A GM's order with a position still works.

UPDATE content.zone_map AS m
SET landing_level_number = v.level_number,
    row_basis = m.row_basis || '; landing: the town points with LevelNumber ' || v.level_number
        || ', those the level carries (guessed, Phase 5 Task 5b, content 0319)'
FROM (VALUES
    -- package 3: dungeons
    (2500, '/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5', 0),
    (8000, '/Game/Maps/ClanBoss/L_ClanBoss', 6000),
    (8500, '/Game/Maps/Svaland/L_Svaland', 6000),
    (9000, '/Game/Maps/KalebDungeon/L_KalebDungeon', 6000),
    (16000, '/Game/Maps/L_SoloDungeon', 22000),
    (16500, '/Game/Maps/LavaDungeon/L_LavaDungeon', 22000),
    (17000, '/Game/Maps/SwampDungeon/L_SwampDungeon', 6000),
    (17500, '/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon', 22000),
    -- package 4: event arenas
    (10000, '/Game/Maps/CrystalFortress/L_CrystalFortress', 8000),
    (11000, '/Game/Maps/MountRace/L_MountRace', 6000),
    (12000, '/Game/Maps/Inferno/L_InfernoTemple', 6000),
    (13000, '/Game/Maps/8v8/L_8v8Arena', 0),
    (18000, '/Game/Maps/Deathmatch/MAP/L_DeathMatch', 5000),
    (18000, '/Game/Maps/Deathmatch/MAP/L_SnowBall', 5000),
    -- package 6: provisional numbers (prepared; never served)
    (-1, '/Game/Maps/BloodValley/L_BloodValley', 8000),
    (-2, '/Game/Maps/Deathmatch/MAP/L_MageTournement', 6000),
    (-4, '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar', 5000),
    (-5, '/Game/Maps/ClanDungeon/L_ClanDungeon', 9000)
) AS v (zone_id, level_path, level_number)
WHERE m.zone_id = v.zone_id AND m.level_path = v.level_path;
