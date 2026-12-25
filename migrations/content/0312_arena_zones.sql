-- Phase 5 Task 5b, package 4 (K219 (2), 2026-12-23): the event arenas, prepared as closed zones. Data only. The list
-- and what is guessed: docs/phase-5/maps.md section 6.
--
-- Zones 10000 Crystal Fortress, 11000 Mount Race, 12000 Inferno Temple and 13000 8v8 Arena already have their zone row
-- and their one default level (content 0000; the number is the level's own Zone Info, guessed: these arenas stand in no
-- client table). Their entry is closed by content 0310 and their landing is set by content 0319. None of them has a
-- field slot or a boss point: every spawner is an event-room or tower spawner of Phase 7 and stays off, so no monster
-- stat is needed to boot them (the room objects without a template, 4311 .. 4323 and 100010 .. 100111, are Phase 7's).
--
-- Zone 18000 has two levels of the same event registration, L_DeathMatch and L_SnowBall, and no default: one zone serves
-- one level, so it could not boot. L_DeathMatch becomes its default (docs/phase-5/maps.md section 4, package 4:
-- guessed; the event picks the level, Phase 7 Task 17). L_SnowBall stays an 'event' level of the zone.

UPDATE content.zone_map
SET is_default = true,
    row_basis = row_basis || '; the default of zone 18000 until its event picks the level (Phase 5 Task 5b, content 0312; '
        'guessed: one zone serves one level; the level of the zone''s own name, as docs/phase-5/maps.md proposed)'
WHERE zone_id = 18000 AND level_path = '/Game/Maps/Deathmatch/MAP/L_DeathMatch';
