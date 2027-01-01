-- Titan's Arena (event -105 `five_clan_crystal`, content 0912, 0913, 0920) on the newest official rules, Phase 11 WP-F
-- (docs/research/guide/events-2026-12-29.md sections 7 and 9.2; all sources read 2026-12-29):
--
-- (1) Entry: the first clan of the Lunaskar ranking and the first of the Protean ranking (PN 12.0.1, 2 Jan 2026,
--     https://www.riseonlineworld.com/patch-notes/12-0-1-patch-notes): `nation_places` 1. The place a player carries
--     is its clan's place in its own nation's ranking. PN 10.0.0's "first 5 clans of the ranking" is older; the five
--     bases stay (`maximum_clans`).
-- (2) No death limit: the official forum post on Titan's Arena (forum.riseonlineworld.com, thread 20957, edited
--     27 Mar 2025) removed PN 10.0.0's five deaths: `death_rights` goes (the setting stays optional).
-- (3) The boss appears, and the doors open, between 5 and 7 minutes after the map opens (thread 20957):
--     `boss_delay_seconds` [300, 420], the moment drawn evenly between them (guessed). The preparation minutes give way
--     to it (NULL); the run keeps its 60 minutes (guessed, content 0912).
-- (4) The boss comes back 72 hours after it was slain (PN 10.0.4, K409 (8)): `boss_respawn_hours` 72. The level's
--     spawner gives 36 to 48 hours (RegTime 129,600 s, MaxRegTime 172,800 s), which no longer applies: the fight
--     brings the boss once, without respawn, and the director keeps the 72 hours between fights.
-- (5) So the boss (Balrog 21005, point BossRazorclaw_0) is no spawn of the zone any more: its point moves to the group
--     L_ClanBoss_5v5/titan_boss, which nothing attaches to a zone, and the fight brings it when the boss is due
--     (`boss_spawn_group`). A new database gets the same from the seed (`ro-import level-spawner`:
--     level_spawner/seed.rs SEASONS).
-- (6) The schedule: every two weeks, Saturday 21:30 Turkish time (the official events page,
--     https://www.riseonlineworld.com/events), on the Saturdays between the Castle Defence War's (K410 (15), user
--     2026-12-29: the war runs 9 and 23 Jan 2027, content 0980; Titan's Arena from 16 Jan 2027). It stays OFF by default: the event is officially closed "until a further
--     notice" since PN 13.0.0 (18 Jun 2026, https://www.riseonlineworld.com/patch-notes/13-0-0-patch-notes), although
--     the events page still lists it. An operator who reopens it switches the schedule on.
--
-- Not here: the drop rule of thread 20957 (with Farm Premium 100 %, without it 50 %) is the drop generator's own (Farm
-- Premium's DropPercent 100 doubles a slot's chance); the boss's three lists take 50 % each through data/official-values
-- (K410 (14): decided-chances.csv, content 9015 and 9016).
-- A value the operator has changed already is kept.

INSERT INTO content.spawn_group (spawn_group_code, level_path, description, is_enabled, row_status, row_basis) VALUES
    ('L_ClanBoss_5v5/titan_boss', '/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5',
     'Titan''s Arena: its boss; only the fight brings it (event -105, setting boss_spawn_group)', true, 'guessed',
     'server: new; official forum thread 20957 (edited 27 Mar 2025): the boss appears 5 to 7 minutes after the map opens; PN 10.0.4: it returns 72 hours after its death')
ON CONFLICT (spawn_group_code) DO NOTHING;

-- A seeded database: the boss point moves to the fight's group.
UPDATE content.spawn_point SET spawn_group_code = 'L_ClanBoss_5v5/titan_boss'
WHERE level_path = '/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5'
  AND slot_object_name = 'BossRazorclaw_0'
  AND spawn_group_code = 'L_ClanBoss_5v5/level';

UPDATE content.event_definition SET
    configuration = (configuration - 'death_rights')
        || '{"nation_places": 1, "boss_delay_seconds": [300, 420], "boss_respawn_hours": 72, "boss_spawn_group": "L_ClanBoss_5v5/titan_boss"}'::jsonb,
    preparation_minutes = NULL,
    row_basis = row_basis || '; content 0985 (docs/research/guide/events-2026-12-29.md section 7): the first clan of each nation''s ranking (PN 12.0.1, 2 Jan 2026), no death limit (official forum thread 20957, edited 27 Mar 2025), the boss and the open doors 5 to 7 minutes after the map opens (thread 20957; the even draw guessed), the boss back 72 hours after its death (PN 10.0.4, K409 (8)), the boss in its own group L_ClanBoss_5v5/titan_boss that the fight brings; no preparation minutes'
WHERE event_id = -105
  AND code = 'five_clan_crystal'
  AND NOT configuration ? 'nation_places';

UPDATE content.event_schedule SET
    valid_from = '2027-01-16 21:30:00+03',
    row_basis = 'observed: the official events page (read 2026-12-22 and 2026-12-29) lists every two weeks, Saturday 21:30 (GMT+3); K410 (15) (user, 2026-12-29): on the Saturdays between the Castle Defence War''s (the war 9 and 23 Jan 2027, content 0980), so from 16 Jan 2027; off by default: Titan''s Arena is officially closed until a further notice since PN 13.0.0 (18 Jun 2026)'
WHERE event_id = -105
  AND schedule_number = 1
  AND kind = 'interval'
  AND valid_from = '2026-01-03 21:30:00+03';
