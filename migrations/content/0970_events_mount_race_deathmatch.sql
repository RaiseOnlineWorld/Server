-- Phase 11 events, work package C (Mount Race and Deathmatch; docs/research/guide/events-2026-12-29.md section 9.2), for a
-- database whose events were seeded before; a new database gets the same from the seed (`ro-import level-spawner`:
-- level_spawner/settings.rs DEATHMATCH_ONE_CLASS; room_events.rs OFFICIAL_SCHEDULES_ON, REGISTRATION_LEAD,
-- DEATHMATCH_LEVEL_85_ROUND). Where nothing was seeded these statements find no row.

-- (1) Every death match round plays one class for everyone (PN 11.0.0); PN 10.0.0's new class after each death is older.
UPDATE content.event_definition SET
    configuration = '{"one_class": true}'::jsonb || configuration,
    row_basis = row_basis || '; one class: every room draws one class family and all its characters are of it (PN 11.0.0, 14 Aug 2025; PN 10.0.6 began it at 17:00; the official guide F 20151 of 2026 agrees; docs/research/guide/events-2026-12-29.md section 8), not another class after each death (PN 10.0.0 is older); which job of the class a player takes stays its own (guessed)'
WHERE code = 'deathmatch' AND NOT configuration ? 'one_class';

-- (2) K409 (4): the official schedules of the Mount Race (06:00, 10:00, 15:00, 18:00) and the death match (03:00,
-- 11:00, 17:00) are switched on; K409 (10): their registration opens 4 minutes before the start.
UPDATE content.event_schedule SET
    is_enabled = true,
    registration_lead_minutes = 4,
    row_basis = replace(row_basis, 'seeded disabled (decision 6)', 'on (K409 (4))') || '; K409 (10): the registration opens 4 minutes before the start (the guide''s join window; no official text gives it)'
WHERE event_id IN (-8, -10) AND calendar_event_key IS NOT NULL AND NOT is_enabled;

-- (3) K409 (5): the death match keeps two profiles, the level 65 round of 17:00 (schedule 2, `schedule_levels`) and a
-- level 85 round at 18:00 (schedule 4, the event's `character_level`); each schedule may be switched off on its own.
INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, start_minute_of_day, registration_lead_minutes, channel_scope, missed_start,
     is_enabled, row_status, row_basis)
SELECT event_id, 4, 'daily', 1080, 4, 'all', 'skip', true, 'guessed',
       'K409 (5): the death match keeps two profiles, the level 65 set at 17:00 (the calendar''s round, schedule_levels) and the level 85 set at 18:00 (this round, the event''s character_level); either may be switched off; on (K409 (4)); K409 (10): the registration opens 4 minutes before the start (the guide''s join window; no official text gives it)'
FROM content.event_definition
WHERE code = 'deathmatch'
ON CONFLICT DO NOTHING;
