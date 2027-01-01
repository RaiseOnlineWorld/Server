-- K409 (6) (user, 2026-12-29): the Castle Defence War runs every two weeks at the official 21:30 (UTC+3), the first on
-- Saturday 9 Jan 2027 (1799519400 = 2027-01-09 18:30 UTC; which week is guessed). Until now the war had only its one dated start of 2026-01-03, seeded disabled (K83). A database whose
-- events were seeded before gets the interval schedule here; a new database gets the same from the seed
-- (`ro-import level-spawner`: level_spawner/room_events.rs CASTLE_WAR_EVERY_TWO_WEEKS, the same text). A database
-- that has an interval schedule for the war already keeps it.

INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, valid_from, interval_minutes, channel_scope, missed_start, is_enabled,
     row_status, row_basis)
SELECT d.event_id,
    COALESCE((SELECT max(s.schedule_number) FROM content.event_schedule s WHERE s.event_id = d.event_id), 0) + 1,
    'interval', to_timestamp(1799519400), 20160, 'all', 'skip', true, 'guessed',
    'K409 (6) (user, 2026-12-29): every two weeks at the official 21:30 (official events page and forum thread 20959: Saturday 21:30 every two weeks; PN 10.0.6: every two weeks); the week of the first war, Saturday 9 Jan 2027, is guessed'
FROM content.event_definition d
WHERE d.code = 'castle_defence_war'
  AND NOT EXISTS (SELECT 1 FROM content.event_schedule s WHERE s.event_id = d.event_id AND s.kind = 'interval');
