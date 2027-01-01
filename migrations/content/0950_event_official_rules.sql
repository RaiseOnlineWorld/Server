-- Phase 11 events sweep (docs/research/guide/events-2026-12-29.md): official rules the events did not follow yet, for
-- a database whose events were seeded before; a new database gets the same from the seed (`ro-import level-spawner`:
-- level_spawner/settings.rs MOUNT_RACE_NO_LEAVE_BAN, CRYSTAL_FORTRESS_LOSER, INFERNO_TEMPLE_LEVEL,
-- DEATHMATCH_LEVEL; room_events.rs
-- DAY_CORRECTIONS). A value the operator has changed already is kept.

-- (1) Mount Race: leaving is not punished (PN 4.3.1, 3 Mar 2023); the leave ban of PN 4.2.0 does not hold there.
UPDATE content.event_definition SET
    configuration = configuration - 'leave_ban',
    row_basis = row_basis || '; no leave ban: leaving the mount race is not punished since PN 4.3.1 (3 Mar 2023, https://www.riseonlineworld.com/patch-notes/4-3-1-patch-notes), newer than the ban of PN 4.2.0 (docs/research/guide/events-2026-12-29.md)'
WHERE code = 'mount_race' AND configuration ? 'leave_ban';

-- (1b) Crystal Fortress War: the loser is paid from 25 points (F 12820, 2026 text; GM list F 31238, 24 Dec 2026), not
-- from half of the winner's points (PN 3.0.0, 2022).
UPDATE content.event_definition SET
    configuration = '{"loser_minimum_score": 25}'::jsonb || (configuration - 'loser_minimum_winner_percent'),
    row_basis = row_basis || '; loser paid from 25 points: the official guide F 12820 (2026 text) and the GM reward list F 31238 (24 Dec 2026), newer than PN 3.0.0''s half of the winner''s points (docs/research/guide/events-2026-12-29.md)'
WHERE code = 'crystal_fortress_war' AND configuration ? 'loser_minimum_winner_percent';

-- (2) Inferno Temple from level 84; the client calendar's 79 is older.
UPDATE content.event_definition SET
    minimum_level = 84,
    row_basis = row_basis || '; level 84: PN 11.0.3 (29 Oct 2025), the official guide F 18698 (edited 26 May 2026) and the GM reward list F 31238 (24 Dec 2026); the client calendar''s 79 is older (docs/research/guide/events-2026-12-29.md)'
WHERE code = 'inferno_temple' AND minimum_level = 79;

-- (3) The death match from level 84; the client calendar's 70 is older.
UPDATE content.event_definition SET
    minimum_level = 84,
    row_basis = row_basis || '; level 84: PN 9.5.0 (21 Aug 2024), the official guide F 20151 and the GM reward list F 31238 (24 Dec 2026); the client calendar''s 70 is older (docs/research/guide/events-2026-12-29.md)'
WHERE code = 'deathmatch' AND minimum_level = 70;

-- (4) The second Sevenfold starts on Sunday 00:00 (bit 6), not on the client's Saturday (bit 5).
UPDATE content.event_schedule SET
    weekday_mask = 64,
    row_basis = row_basis || '; official: the second Sevenfold starts on Sunday 00:00, after Saturday''s Global Death Valley (forum F 21627, edited 15 Dec 2026); the client''s day 6 (Saturday) is older'
WHERE calendar_event_key = 'Sevenfold2' AND weekday_mask = 32;

-- (5) The first lucky draw runs at 14:00 since K302 (4) (content 0547); its title still named the client's 14:30.
UPDATE content.lucky_draw SET
    title = 'Lucky Draw (14:00)',
    row_basis = row_basis || '; title: 14:00, the hour of its schedule since K302 (4) (content 0547)'
WHERE lucky_draw_id = 1 AND title = 'Lucky Draw (14:30)';
