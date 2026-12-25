-- Phase 5 Task 15a (K219 (4), 2026-12-22): Dorion's two event NPCs, present and switched off. Data only: no new
-- table and no new column.
--
-- 8100 [Quest] Darcia and 8325 [Quest] Ramazan are in the client's monster data and start quests in the official
-- registrations, but stand in no level file. They are operator rows of content.spawn_point (spawner_class
-- 'server'), both in one group that Dorion spawns. The one switch is
-- spawn_point.is_enabled, read when a zone server starts:
--     UPDATE content.spawn_point SET is_enabled = true WHERE slot_object_name = 'EventNpc_Ramazan';
-- While it is false the NPC is not in the world, not on the wire, and offers nothing.
--
-- Its quests: Ramazan offers the three cooking quests. Darcia offers none, because the 18 sponsor quests that
-- start only with this NPC stay off by their own rows (content.quest_offer_switch, K230 (2), K236 (2)).
--
-- Places: guessed, beside the quest NPC Agatha (7114), on flat ground of the committed grid. The server puts the
-- NPC on the ground of the point. The values of InitNpcClinet and the health are guessed after the other quest
-- NPCs of the town (npc_init_seed.md section 8).

INSERT INTO content.npc_stat (npc_id, name, npc_type, selling_group, level, title, box_drop_type, maximum_health, maximum_mana) VALUES
    (8100, '[Quest] Darcia', 0, 0, 70, 0, 0, 100000, 2000),
    (8325, '[Quest] Ramazan', 0, 0, 70, 0, 0, 100000, 2000);

INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, value_basis, recorded_at)
SELECT n.npc_id, c.column_name, 'guessed', c.value_basis, TIMESTAMPTZ '2026-12-22 00:00:00+00'
FROM (VALUES (8100), (8325)) AS n (npc_id)
CROSS JOIN (VALUES
    ('name', 'name of the NPC template; InitNpcClinet of this NPC was never captured'),
    ('npc_type', 'as every captured [Quest] NPC'),
    ('selling_group', 'as every captured [Quest] NPC: no shop'),
    ('level', 'as every captured town NPC'),
    ('title', 'as every captured [Quest] NPC'),
    ('box_drop_type', 'as every captured town NPC'),
    ('maximum_health', 'as Agatha 7114 (observed there)'),
    ('maximum_mana', 'as Agatha 7114 (observed there)')
) AS c (column_name, value_basis);

INSERT INTO content.spawn_group (spawn_group_code, level_path, description, is_enabled, row_status, row_basis) VALUES
    ('L_Dorion/event_npc', '/Game/Maps/Dorion/L_Dorion', 'event NPCs of Dorion; each is switched by its own point', true,
     'guessed', 'server: new; K219 (4)');

INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis) VALUES
    (7000, 'L_Dorion/event_npc', '/Game/Maps/Dorion/L_Dorion', 'guessed', 'server: new; the zone of their registrations');

INSERT INTO content.spawn_point (level_path, slot_object_name, spawn_group_code, spawner_class, position_x, position_y, position_z, yaw, is_enabled, parameters, row_status, row_basis) VALUES
    ('/Game/Maps/Dorion/L_Dorion', 'EventNpc_Darcia', 'L_Dorion/event_npc', 'server', -110796, -3978, -292, -164.6, false, '{}',
     'guessed', 'server: new; K219 (4); place: 5 m beside Agatha 7114, facing as Agatha'),
    ('/Game/Maps/Dorion/L_Dorion', 'EventNpc_Ramazan', 'L_Dorion/event_npc', 'server', -110717, -4267, -292, -164.6, false, '{}',
     'guessed', 'server: new; K219 (4); place: 8 m beside Agatha 7114, facing as Agatha');

-- No times: an NPC that stands, not a monster that comes back.
INSERT INTO content.spawn_point_entry (level_path, slot_object_name, entry_number, npc_id, count, row_status, row_basis) VALUES
    ('/Game/Maps/Dorion/L_Dorion', 'EventNpc_Darcia', 0, 8100, 1, 'guessed', 'server: new; K219 (4)'),
    ('/Game/Maps/Dorion/L_Dorion', 'EventNpc_Ramazan', 0, 8325, 1, 'guessed', 'server: new; K219 (4)');
