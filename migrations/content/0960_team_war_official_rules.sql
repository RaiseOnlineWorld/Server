-- Phase 11 events WP-A (docs/research/guide/events-2026-12-29.md section 9.2): the official rules of Crystal Fortress
-- War and Blood Valley the events did not follow yet, and their schedules switched on (K409 (4)) with the registration
-- 4 minutes before the start (K409 (10)), for a database whose events were seeded before; a new database gets the same
-- from the seed (`ro-import level-spawner`: level_spawner/settings.rs CRYSTAL_FORTRESS_RULES, BLOOD_VALLEY_RULES;
-- room_events.rs SCHEDULES_ON_K409, REGISTRATION_LEAD_K409). A value the operator has changed already is kept.

-- (1) Crystal Fortress War: admission by the season ranking (PN 3.3.1), no player under an attack restriction
-- (PN 2.0.9), out after more than two logouts (PN 5.0.0).
UPDATE content.event_definition SET
    configuration = '{"admits_by_ranking": true, "refuses_attack_restricted": true, "expelled_after_logouts": 3}'::jsonb || configuration,
    row_basis = row_basis || '; admitted by the season battle-point ranking, not by the time of registration (PN 3.3.1, 9 Dec 2022; the official guide F 12820); a player punished with an attack restriction cannot enter (PN 2.0.9, 3 Aug 2022); more than two logouts during the event put the player out (PN 5.0.0, 23 Mar 2023; docs/research/guide/events-2026-12-29.md)'
WHERE code = 'crystal_fortress_war' AND NOT configuration ? 'admits_by_ranking';

-- (2) Blood Valley: 160 against 160, parties apart from players alone, places by the season ranking, the share by the
-- battle points gained (F 13020, PN 4.0.0), no player under an attack restriction (PN 2.0.9), out after more than two
-- logouts (PN 5.0.0).
UPDATE content.event_definition SET
    configuration = '{"team_size": 160, "parties_apart": true, "admits_by_ranking": true, "share_by_battle_points": true, "refuses_attack_restricted": true, "expelled_after_logouts": 3}'::jsonb || configuration,
    row_basis = row_basis || '; 20 parties against 20 (160 against 160), a full room opens another, a party is matched with parties and a player alone with players alone, the reward share is 5 percent of the best battle-point gain of the group (the official guide F 13020, GM answer in its thread; edited after PN 14.0.0); places by the season battle points (PN 4.0.0, 23 Dec 2022); a player punished with an attack restriction cannot enter (PN 2.0.9, F 13020); more than two logouts put the player out (PN 5.0.0, 23 Mar 2023; docs/research/guide/events-2026-12-29.md)'
WHERE code = 'blood_valley' AND NOT configuration ? 'admits_by_ranking';

-- (3) Their calendar schedules run (K409 (4), supersedes K64 D6 for them) and open the registration 4 minutes before
-- the start (K409 (10)); a schedule the operator switched on or gave its own lead is left alone.
UPDATE content.event_schedule AS s SET
    is_enabled = true,
    registration_lead_minutes = 4,
    row_basis = s.row_basis || '; on (K409 (4)); registration 4 minutes before the start (K409 (10), the user''s decision; no official text gives it, guessed)'
FROM content.event_definition AS d
WHERE d.event_id = s.event_id
    AND d.code IN ('crystal_fortress_war', 'blood_valley')
    AND s.calendar_event_key IS NOT NULL
    AND NOT s.is_enabled
    AND s.registration_lead_minutes IS NULL;
