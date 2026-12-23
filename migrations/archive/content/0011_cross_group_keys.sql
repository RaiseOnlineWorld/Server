-- Final cross-group migration, content side (ruling P64, task 14Z): the foreign keys between content tables
-- that a group could not create because the referenced table belonged to a group whose migration was not
-- merged yet. Merged migrations are never edited (checksums); the keys are added here, after all groups.
-- Each key is exactly as section 3 of the table document says (name, columns, target, ON DELETE RESTRICT,
-- not deferrable); the documents name the group that listed it:
--   monster_drop_info.npc_id                 -> content.npc_template (npc_id)                (14e -> 14f)
--   monster_drop_table.npc_id                -> content.npc_template (npc_id)                (14e -> 14f)
--   zone_bonus.zone_id                       -> content.zone_definition (zone_id)            (14e -> 14f)
--   zone_spawn_group (zone_id, level_path)   -> content.zone_map (zone_id, level_path)       (14h -> 14f)
--   event_definition.zone_id                 -> content.zone_definition (zone_id)            (14h -> 14f)
--   event_schedule.zone_id                   -> content.zone_definition (zone_id)            (14h -> 14f)
-- monster_drop_info is imported and refers to the imported npc_template: ro-import puts both in one linked
-- group and writes npc_template first (db/order.rs); 0 of 3,706 official rows name an unknown monster
-- (monster_drop_info.md section 3). The other children are server-owned or empty designs (no rows here).
-- Not keys, by ruling (checked references of the import report or of the content loader instead): every
-- zone reference of an imported table (class_start, quest_required_zone, teleport_gate, dungeon; R-DATA-4),
-- zone_map.map_name -> content.map (P70), map_gate_destination.destination_name -> content.teleport_gate
-- (case-insensitive in Rise), quest_registration.npc_id and map_poi.identifier -> content.npc_template
-- (0 = no NPC), npc_stat / spawn_point_entry npc_id (one of two template tables).
-- Index (N-28): event_definition.zone_id; the other key columns are already the first column of a key or
-- of an index (monster_drop_info_npc_id_idx, event_schedule_zone_id_idx, the primary keys).

ALTER TABLE content.monster_drop_info
    ADD CONSTRAINT monster_drop_info_npc_id_fkey FOREIGN KEY (npc_id)
        REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT;

ALTER TABLE content.monster_drop_table
    ADD CONSTRAINT monster_drop_table_npc_id_fkey FOREIGN KEY (npc_id)
        REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT;

ALTER TABLE content.zone_bonus
    ADD CONSTRAINT zone_bonus_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE content.zone_spawn_group
    ADD CONSTRAINT zone_spawn_group_zone_id_level_path_fkey FOREIGN KEY (zone_id, level_path)
        REFERENCES content.zone_map (zone_id, level_path) ON DELETE RESTRICT;

ALTER TABLE content.event_definition
    ADD CONSTRAINT event_definition_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE content.event_schedule
    ADD CONSTRAINT event_schedule_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

CREATE INDEX event_definition_zone_id_idx ON content.event_definition (zone_id);
