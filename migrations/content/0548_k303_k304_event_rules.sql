-- The user's decisions K303 (3) and K304 (4) (2026-12-24) for a database seeded before; a new database gets the
-- prize rows from the seed (`ro-import level-spawner`, room_events.rs). A value the operator has changed already
-- is kept.
--
-- K303 (3): the fewest players of an event team stays 2; the value was ours, now it is the user's.
UPDATE content.mechanic_setting SET source = 'user decision K303 (3); no official source names a value'
WHERE setting_key = 'EventMinimumTeamSize' AND value = 2;

-- K304 (4): the prizes of the weekly hunting race cannot be traded (ItemFlag 6, NotTrade).
UPDATE content.event_completion_reward r SET
    flag = 6,
    row_basis = r.row_basis || '; K304 (4): not tradeable'
FROM content.event_definition d
WHERE d.event_id = r.event_id AND d.code = 'weekly_hunting_race' AND r.flag = 0;
