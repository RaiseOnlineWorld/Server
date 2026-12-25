-- Phase 5 Task 5b, package 2 (K219 (2), docs/phase-5/maps.md): Exile Island (L_JailIsland), zone 5500, prepared and
-- closed. Data only.
--
-- The zone row (baseline, number guessed from the level's own Zone Info) and its only level L_JailIsland as default
-- are there already; the level has no spawner, two merchants and no gate. It is a GM's jail with no way in and, in
-- build 2026-12-04, no way out; its rules are Phase 8's (Q15). Closed: it gets no endpoint in the development rows;
-- docs/tools/game-servers.md has the rows an operator adds to open it (endpoint 11).
-- Landing (content 0300, guessed): both town points of the level, PlayerTown5 (El Morad) and PlayerTown6 (Karus),
-- carry LevelNumber 21, a number no zone has; they are the zone's landing.
-- Client 17.0.0 adds one actor to the level, BP_JailEscape_C (a portal, by its components); the server does not
-- read that class yet (docs/phase-5/maps.md section 7).

UPDATE content.zone_map
SET landing_level_number = 21,
    row_basis = row_basis || '; landing LevelNumber 21 (guessed): the only town points of the level (content 0303)'
WHERE zone_id = 5500 AND level_path = '/Game/Maps/JailIsland/L_JailIsland';
