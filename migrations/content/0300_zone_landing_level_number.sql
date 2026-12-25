-- Phase 5 Task 5b, package 0 (K219 (2), docs/phase-5/maps.md): the landing rule. Schema and comment only; the
-- values come with the package of each zone.
--
-- A player lands at the town points (PlayerTown_C) of a level whose LevelNumber is the zone's number
-- (ZoneTable::town_points). 21 of the 34 levels have no such point: their town points carry the number of another
-- zone (21, 5000, 6000, 8000, 9000, 22000) or 0, so the gate, the GM transfer without a position, the town return
-- and the revive find no target there. This column names, per zone_map row, the LevelNumber whose points are that
-- zone's landing in that level; NULL keeps the zone's own number, so every served zone is unchanged. A town point
-- of nation 0 (Nation::ALL; Castle Defence War, Death Match, Snowball) lands both nations (code, not a column).
-- Both are guessed: no recording shows a landing in any of these levels.

ALTER TABLE content.zone_map
    ADD COLUMN landing_level_number integer;

COMMENT ON COLUMN content.zone_map.landing_level_number IS 'server: new';
