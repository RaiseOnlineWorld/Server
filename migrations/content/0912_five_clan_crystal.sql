-- K394: the Five Clan crystal of Titan's Arena (zone 2500, L_ClanBoss_5v5), run by the event director (module
-- `five_clan`, docs/phase-9/world-events-plan.md). Official rules (RE a6fd44936, observed-old): the first 5 clans,
-- 5 bases and 5 crystals; a destroyed crystal kills its clan's players and costs a death-right; 3 losses remove the
-- clan for 5 hours. K394: the last clan standing wins, no reward for now. Seats: 5 per clan from the DungeonsInfoDT
-- row of the arena (clan players 5). Guessed: the hour, the 10 minutes of preparation and the 60 of fight (as the
-- castle war), the crystal NPC 4312 (ATeam_Kristal, the crystal AI RE names for the mode). Where the crystals stand
-- is not in the level export yet, so the schedule stays off: an operator starts it by hand until they are placed.

INSERT INTO content.event_definition
    (event_id, code, name, module, zone_id, run_mode, duration_minutes, preparation_minutes, priority, rule_override,
     configuration, configuration_version, is_enabled, row_status, row_basis)
VALUES
    (-105, 'five_clan_crystal', 'Five Clan Crystal', 'five_clan', 2500, 'attach', 60, 10, 0, '{}',
     '{"maximum_clans": 5, "clan_seats": 5, "crystal_losses": 3, "out_hours": 5, "crystal_npc_id": 4312}', 1, true,
     'guessed',
     'K394; official rules RE a6fd44936 (observed-old): the first 5 clans, 5 bases and crystals, 3 losses put a clan out for 5 hours; the last clan standing wins and no reward (K394, guessed); 5 seats per clan from DungeonsInfoDT (clan players 5); the 60 minutes, the 10 of preparation and the crystal NPC 4312 are guessed');

INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, weekday_mask, start_minute_of_day, channel_scope, missed_start, is_enabled, row_status, row_basis)
VALUES
    (-105, 1, 'weekly', 64, 1290, 'all', 'skip', false, 'guessed',
     'K394: Sunday 21:30, the hour of the castle war on the other weekend day; off until the crystals are placed');
