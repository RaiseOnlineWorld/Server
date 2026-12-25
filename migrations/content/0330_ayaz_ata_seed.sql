-- Phase 5 Task 1c (the switch to client 17.0.0): the init seed of Ayaz Ata 62019, the placed NPC `AgathaQuest_0`
-- that L_Dorion holds since client build 2026-12-17 (every placed NPC has its seed, K187; npc_init_seed.md). Data
-- only. Its quests are the New Year quests, which stay off until their event (K271); the NPC stands and answers
-- `ServerGetNpcClinet` all the same.
--
-- Values: guessed after the other quest NPCs of the town, as content 0240 did for Dorion's event NPCs
-- (npc_init_seed.md section 8). Its open was never recorded.

INSERT INTO content.npc_stat (npc_id, name, npc_type, selling_group, level, title, box_drop_type, maximum_health, maximum_mana) VALUES
    (62019, 'Ayaz Ata', 0, 0, 70, 0, 0, 100000, 2000);

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT 62019, c.column_name, 'guessed', c.value_basis, TIMESTAMPTZ '2026-12-24 00:00:00+00'
FROM (VALUES
    ('name', 'name of the NPC template (client build 2026-12-17); InitNpcClinet of this NPC was never captured'),
    ('npc_type', 'as every captured [Quest] NPC'),
    ('selling_group', 'as every captured [Quest] NPC: no shop'),
    ('level', 'as every captured town NPC'),
    ('title', 'as every captured [Quest] NPC'),
    ('box_drop_type', 'as every captured town NPC'),
    ('maximum_health', 'as Agatha 7114 (observed there)'),
    ('maximum_mana', 'as Agatha 7114 (observed there)')
) AS c (column_name, value_basis);
