-- Phase 7 (Tasks 6, 17, 21, 24): the New Year event 2027 as data, switched off. Nothing here starts by itself;
-- the operator starts it (docs/data/new-year-event.md). Source of every value without another note: the official
-- patch 17.0.0 and its forum topics (docs/research/web/2026-12-17-patch-17.0.0.md). Data only: no new table and
-- no new column.
--
-- 62019 "Ayaz Ata" gives ten quests of Dorion. Client 17.0.0 places him in L_Dorion (`AgathaQuest_0`, Phase 5
-- content 0330), and he is the one Ayaz Ata of the server (K308 (3), the RE answer of
-- docs/phase-9/re-p9-k308-ayaz-ata-single-placement.md): the event writes no point of its own for him. The boss
-- AyazATA of Sevenfold and Bingo is another actor.
-- Place, level and health: the official recording of 2026-12-22 (he has 1,000,000 health, other quest NPCs 100,000).
-- The Snowmen (62002) and the Chestmunch (62006) stand in the level file of client 17.0.0; the seed
-- `level_spawner` puts them into the same group. Their stat rows are Phase 5's (content 0177, K268): one row per
-- monster, so this migration writes none. Ayaz Ata's row is Phase 5's too (content 0330, the placed NPC of client
-- 17.0.0, guessed); the official recording of 2026-12-22 shows his name, type, shop, level and health, so those
-- values and their status are set here.

UPDATE content.npc_stat SET
    name = 'Ayaz Ata', npc_type = 0, selling_group = 0, level = 70, maximum_health = 1000000
WHERE npc_id = 62019;

UPDATE content.npc_stat_value_status AS s SET
    value_status = 'observed',
    value_basis = c.value_basis,
    recorded_at = TIMESTAMPTZ '2026-12-22 00:00:00+00'
FROM (VALUES
    ('name', 'official recording of 2026-12-22: InitNpcClinet'),
    ('npc_type', 'official recording of 2026-12-22: InitNpcClinet, not sent = 0'),
    ('selling_group', 'official recording of 2026-12-22: InitNpcClinet, not sent = 0: no shop'),
    ('level', 'official recording of 2026-12-22: InitNpcClinet'),
    ('maximum_health', 'official recording of 2026-12-22: opening of the actor')
) AS c (column_name, value_basis)
WHERE s.npc_id = 62019 AND s.column_name = c.column_name;

INSERT INTO content.spawn_group (spawn_group_code, level_path, description, is_enabled, row_status, row_basis) VALUES
    ('L_Dorion/christmas', '/Game/Maps/Dorion/L_Dorion', 'New Year: Snowmen and Chestmunch; only the event christmas brings it', true,
     'guessed', 'server: new; patch 17.0.0');

INSERT INTO content.event_definition
    (event_id, code, name, module, zone_id, run_mode, duration_minutes, priority, rule_override, configuration,
     configuration_version, is_enabled, row_status, row_basis)
VALUES
    (-24, 'christmas', 'New Year', 'seasonal', 7000, 'attach', NULL, 0, '{}', '{"basic_attack_only": [62002, 62006], "basic_attack_damage": 20, "gathering_nodes": ["Lv_1_XmasTree_C"]}', 1, true, 'guessed',
     'patch 17.0.0: Ayaz Ata in Dorion until 11 January; F 31191: a Snowman is hurt by the basic attack alone; official recording of 2026-12-22: every basic hit takes 20 from both kinds, whoever strikes, and no skill was seen on them; provisional event number, no fixed length: the operator starts and stops it'),
    (-25, 'santa_death_valley', 'Ayaz Ata in Death Valley', 'boss_time', 6000, 'attach', NULL, 0, '{}', '{}', 1, false, 'guessed',
     'patch 17.0.0: event boss in the middle of Death Valley, every hour; off: its spawn group is missing; provisional event number'),
    (-26, 'santa_narungard', 'Ayaz Ata in Narungard', 'boss_time', 5000, 'attach', NULL, 0, '{}', '{}', 1, false, 'guessed',
     'patch 17.0.0: Narungard, daily 23:00; off: its spawn group is missing; provisional event number'),
    (-27, 'new_year_experience', 'New Year: experience', 'bonus', NULL, 'attach', 36000, 0, '{}', '{"bonus_type": 1, "bonus_rate": 300}', 1, true, 'guessed',
     'patch 17.0.0, picture 7: 300 percent; that it comes on top, and the length (17 December to 11 January), are guessed; provisional event number'),
    (-28, 'new_year_battle_points', 'New Year: battle points', 'bonus', NULL, 'attach', 36000, 0, '{}', '{"bonus_type": 3, "bonus_rate": 15}', 1, true, 'guessed',
     'patch 17.0.0, picture 7: 15 percent; the length is guessed; provisional event number'),
    (-29, 'new_year_gathering', 'New Year: gathering', 'bonus', NULL, 'attach', 36000, 0, '{}', '{"bonus_type": 4, "bonus_rate": 20}', 1, true, 'guessed',
     'patch 17.0.0, picture 7: 20 percent; that it is the experience of gathering, and the length, are guessed; provisional event number'),
    (-30, 'new_year_crafting', 'New Year: crafting', 'bonus', NULL, 'attach', 36000, 0, '{}', '{"bonus_type": 5, "bonus_rate": 10}', 1, true, 'guessed',
     'patch 17.0.0, picture 7: 10 percent; that it is the experience of crafting, and the length, are guessed; provisional event number');

INSERT INTO content.event_spawn (event_id, spawn_group_code, action, despawn_on_end, row_status, row_basis) VALUES
    (-24, 'L_Dorion/christmas', 'add', true, 'guessed', 'server: new; he leaves with the event');

INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, start_minute_of_day, interval_minutes, valid_from, valid_until,
     channel_scope, missed_start, missed_grace_minutes, is_enabled, row_status, row_basis)
VALUES
    (-25, 1, 'interval', NULL, 60, '2026-12-17 00:00:00+03', '2027-01-12 00:00:00+03', 'main', 'skip', NULL, false, 'guessed',
     'patch 17.0.0: every hour; at the full hour and the main channel are guessed; the last day is the one of the Snowmen'),
    (-26, 1, 'daily', 1380, NULL, '2026-12-17 00:00:00+03', '2027-01-12 00:00:00+03', 'main', 'run_if_within', 59, false, 'guessed',
     'patch 17.0.0: daily at 23:00; the main channel and the late start (as the time bosses) are guessed; the last day is the one of the Snowmen');

-- The Death Match in snowball mode is the Snowball War the client has already: its room pays the official prizes.
-- A new database gets this row from the seed (`ro-import level-spawner`); there this statement finds no event.
INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, start_minute_of_day, channel_scope, missed_start, is_enabled, row_status, row_basis)
SELECT event_id, 1, 'daily', 1140, 'all', 'skip', false, 'guessed',
       'patch 17.0.0: Death Match in snowball mode, daily at 19:00 during the New Year event; seeded disabled'
FROM content.event_definition
WHERE code = 'snowball_war'
ON CONFLICT DO NOTHING;
