-- K409 (4) (user 2026-12-29): the verified official schedule of Inferno Temple is switched on (supersedes K64 D6 for
-- this event): daily 08:00 and 20:30 Turkish time, as the official events page, the GM reward list F 31238
-- (24 Dec 2026) and the official guide F 18698 (edited 26 May 2026) give it, the same as the client's
-- DT_EventCalender (docs/research/guide/events-2026-12-29.md section 0.1). A new database gets the schedules switched
-- on from the seed (`ro-import level-spawner`, room_events.rs EVENTS); there this finds no row.
UPDATE content.event_schedule
SET is_enabled = true,
    row_basis = replace(row_basis, 'seeded disabled (decision 6)', 'on (K409 (4))')
WHERE event_id = -9 AND calendar_event_key IS NOT NULL;
