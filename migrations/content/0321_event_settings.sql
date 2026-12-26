-- Phase 7 Task 3: the settings of the calendar and room events (docs/data/event-configuration.md), for a
-- database whose events were seeded before. A new database gets the same values from the seed
-- (`ro-import level-spawner`, level_spawner/settings.rs); there this migration finds no row.
-- Sources: the client's own texts and rooms, the official notes (PN) and guides (F) of
-- docs/research/web/tables, and decisions of the user (K34, K226, K229). What is guessed says so in
-- row_basis. A value the operator has set already is kept. Events are found by their code: the operator
-- may have replaced a provisional number.

UPDATE content.event_definition SET
    configuration = '{"gift_groups": [{"group": 1, "minimum_level": 60, "maximum_level": 69}, {"group": 2, "minimum_level": 70, "maximum_level": 79}, {"group": 3, "minimum_level": 80, "maximum_level": 85}], "match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}], "draw_minimum_score": 25, "loser_minimum_winner_percent": 50, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}'::jsonb || configuration,
    row_basis = row_basis || '; settings: gift groups 1, 2, 3 are the levels 60-69, 70-79, 80-85, because the experience of their lists equals the official list by level (PN 5.0.1); a draw pays from 25 points (PN 2.0.9), the loser from half of the winner''s score (PN 3.0.0); surrender from the room (bIsSurrenderableRoom) and PN 14.0.0; leave ban PN 4.2.0; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)'
WHERE code = 'crystal_fortress_war';

UPDATE content.event_definition SET
    minimum_battle_point = CASE WHEN minimum_battle_point IS NULL THEN 10000 ELSE minimum_battle_point END,
    configuration = '{"is_nation_war": true, "match_groups": [{"minimum_level": 60, "maximum_level": 69}, {"minimum_level": 70, "maximum_level": 79}, {"minimum_level": 80, "maximum_level": 85}], "draw_minimum_score": 375, "loser_minimum_score": 375, "reward_minimum_share_percent": 5, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}'::jsonb || configuration,
    row_basis = row_basis || '; settings: the room''s 750 points (WinningScore of the placed room, and the official guide F 13020 as edited after PN 14.0.0 of 16 Jul 2026, https://forum.riseonlineworld.com/konular/13020; the client''s calendar text and PN 2.0.9 of 2022 name 1500, older); draw and loser are paid from 375 points (F 13020; PN 2.0.9 named 750 with the old 1500); 10,000 battle points from the client''s calendar text; 5 percent of the best member''s points (PN 5.0.0); nation against nation from the client''s calendar text (the faction that reaches); leave ban PN 4.2.0; matched by the level groups 60-69, 70-79, 80-85, free places filled from the next lower group (PN 3.1.2)'
WHERE code = 'blood_valley';

UPDATE content.event_definition SET
    configuration = '{"leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}'::jsonb || configuration,
    row_basis = row_basis || '; settings: leave ban PN 4.2.0'
WHERE code = 'mount_race';

UPDATE content.event_definition SET
    configuration = '{"gift_groups": [{"group": 1, "minimum_level": 79, "maximum_level": 81}, {"group": 2, "minimum_level": 82, "maximum_level": 83}, {"group": 3, "minimum_level": 84, "maximum_level": 85}], "minimum_gear_score": 3000, "premium_types": [3, 4, 5, 6], "party": {"maximum_per_class": 2, "minimum_priests": 1, "minimum_mages": 1}, "door_interval_minutes": 10, "is_surrender_allowed": true, "leave_ban": {"leaves": 2, "window_days": 7, "barred_events": 3}}'::jsonb || configuration,
    row_basis = row_basis || '; settings: gear score, premium (Farm, XP, Battle or Craft), party and doors from the official guide F 18698; surrender from the room (bIsSurrenderableRoom) and PN 14.0.0; leave ban PN 4.2.0; gift groups 1, 2, 3 are the levels 79-81, 82-83, 84-85 (F 31140)'
WHERE code = 'inferno_temple';

UPDATE content.event_definition SET
    preparation_minutes = CASE WHEN preparation_minutes IS NULL THEN 1 ELSE preparation_minutes END,
    configuration = '{"level_path": "/Game/Maps/Deathmatch/MAP/L_DeathMatch", "maximum_players": 50, "character_level": 85, "schedule_levels": [{"schedule_number": 2, "character_level": 65}], "expelled_after_leaves": 3, "pool_minimum_kills": 10}'::jsonb || configuration,
    row_basis = row_basis || '; settings: 50 players and 1 minute of preparation (PN 9.3.0); the random reward from 10 kills (PN 12.0.0, 25 Dec 2025, https://www.riseonlineworld.com/en/patch-notes/12-0-0-patch-notes); room characters of level 85, in the round of 17:00 of level 65 (PN 9.3.1, PN 15.0.0; both levels are in deathmatch_character_data); out after three leaves (PN 10.0.3)'
WHERE code = 'deathmatch';

UPDATE content.event_definition SET
    duration_minutes = CASE WHEN duration_minutes IS NULL THEN 120 ELSE duration_minutes END,
    configuration = '{"monument_minutes": 30, "owner_clan_minutes": 5, "owner_nation_minutes": 5, "nation_excess_percent": 20}'::jsonb || configuration,
    row_basis = row_basis || '; settings: 120 minutes (PN 11.0.0); 5 minutes for the clan and 5 for its nation (PN 15.0.0); 20 percent more players (PN 12.0.0); that the monument may stand 30 minutes is guessed'
WHERE code = 'sevenfold';

UPDATE content.event_definition SET
    configuration = '{"level_path": "/Game/Maps/Deathmatch/MAP/L_SnowBall"}'::jsonb || configuration,
    row_basis = row_basis || '; settings: the level, because its zone has two'
WHERE code = 'snowball_war';

UPDATE content.event_definition SET
    configuration = '{"entry": {"key": {"price_gold": 10000000}}, "minimum_players": 1}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one key per entry, no daily limit, 10,000,000 gold (PN 11.0.0); the number of the key is not known'
WHERE code = 'abandoners_cave_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"key": {"price_gold": 15000000}}, "minimum_players": 1}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one key per entry, no daily limit, 15,000,000 gold (PN 11.0.0); the number of the key is not known'
WHERE code = 'lava_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 1}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one entry a day (PN 4.3.0)'
WHERE code = 'swamp_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 8}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one entry a day, at least 8 players (official guide F 17977)'
WHERE code = 'clan_boss';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 8}'::jsonb || configuration,
    row_basis = row_basis || '; settings: the zone of the level is Dragon''s Lair: one entry a day (PN 2.0.0), a group starts with 8 players (PN 4.0.0)'
WHERE code = 'clan_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 8}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one entry a day (PN 7.0.0), a group starts with 8 players (PN 4.0.0)'
WHERE code = 'kaleb_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 1}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one entry a day is our own default (guessed): which dungeon the level is, is not proven'
WHERE code = 'solo_dungeon';

UPDATE content.event_definition SET
    configuration = '{"entry": {"daily": 1}, "minimum_players": 1}'::jsonb || configuration,
    row_basis = row_basis || '; settings: one entry a day is our own default (guessed): no official text names a number'
WHERE code = 'svaland_dungeon';

UPDATE content.event_definition SET
    configuration = '{"hold_minutes": 30, "maximum_clans": 15, "clan_seats": 30, "maximum_players": 500, "tax_share_percent": 3}'::jsonb || configuration,
    row_basis = row_basis || '; settings: held for 30 minutes (PN 12.0.1), the first 15 clans of the ranking (PN 10.0.0), 500 players (K34), a tax share of 3 percent (K229); 30 seats per clan are guessed'
WHERE code = 'castle_defence_war';
