-- Titan's Arena (event -105 `five_clan_crystal`, content 0912) on the official rules: patch notes 10.0.0 item 32
-- (https://www.riseonlineworld.com/en/patch-notes/10-0-0-patch-notes) and 10.0.4
-- (https://www.riseonlineworld.com/en/patch-notes/10-0-4-patch-notes), fetched 2026-12-28; K394 with the controller
-- note of 2026-12-28 (the official rules replace "the last clan standing"). The fight is for the boss of the arena
-- (the level's one boss point, Balrog 21005): 5 death rights per character, 5 hours out after the last one or after
-- 3 crystal losses of a clan, nobody enters below 50 % of the boss's health, below 20 % only the clan with the most
-- players stays, a player dead longer than 2 minutes is put out. The crystals are NPC 4317: the five
-- ATeam_Kristal_C actors placed in L_ClanBoss_5v5, one per base, carry SSid = SpawnSSid 4317 (level export v10; 0912's
-- 4312 was a guess, and 4311 is the class default, not the placed value). The schedule, every two weeks on Saturday 21:30 Turkish
-- time, is from the official events page (https://www.riseonlineworld.com/en/events, read 2026-12-22, which also
-- lists it suspended since PN 13.0.0); the same Saturdays as the Castle Defence War are guessed. It stays off until
-- the crystals are placed.

UPDATE content.event_definition SET
    name = 'Titan''s Arena',
    configuration = configuration || '{"crystal_npc_id": 4317, "death_rights": 5, "boss_npc_id": 21005, "closed_below_percent": 50, "last_clan_below_percent": 20, "dead_out_seconds": 120}'::jsonb,
    row_basis = 'official patch notes 10.0.0 item 32 and 10.0.4 (fetched 2026-12-28): the first 5 clans, 5 bases and crystals, a destroyed crystal kills its clan''s players on the map, 3 crystal losses or 5 deaths put out for 5 hours, nobody enters below 50 % of the boss, below 20 % only the clan with the most players stays, dead over 2 minutes put out; the boss Balrog 21005 from the level (bossSpawner_C, ZoneID 2500); 5 seats per clan from DungeonsInfoDT; the crystals NPC 4317 from the five placed ATeam_Kristal_C actors (level export v10); guessed: the 60 minutes, the 10 of preparation, the tie at the last stage'
WHERE event_id = -105;

UPDATE content.event_schedule SET
    kind = 'interval',
    weekday_mask = NULL,
    start_minute_of_day = NULL,
    interval_minutes = 20160,
    valid_from = '2026-01-03 21:30:00+03',
    row_status = 'observed',
    row_basis = 'observed: the official events page (read 2026-12-22) lists every two weeks, Saturday 21:30 (GMT+3); guessed: the same Saturdays as the Castle Defence War (its first war of the new form 2026-01-03, PN 12.0.1); off until the crystals are placed'
WHERE event_id = -105 AND schedule_number = 1;
