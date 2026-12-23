-- Decision K109 (2026-12-09): every foreign key gets a covering index, an index whose leading columns
-- are exactly the foreign key's child columns. Without one, every check of a parent row (the DELETE
-- of `ro-import` sync with one EXISTS per referencing foreign key, ON DELETE RESTRICT) scans the whole
-- child table; such a DELETE on content.item ran 50-70 s. These are the content foreign keys that had
-- none (ro-db tests/migrate.rs `every_foreign_key_has_a_covering_index`). Table documents, section 3.
-- Not an import change: the mappings and rows stay as they are.

CREATE INDEX dungeon_quest_quest_id_fk_idx ON content.dungeon_quest (quest_id);

CREATE INDEX event_spawn_event_id_stage_from_fk_idx ON content.event_spawn (event_id, stage_from);
CREATE INDEX event_spawn_event_id_stage_to_fk_idx ON content.event_spawn (event_id, stage_to);

CREATE INDEX map_region_skill_rule_magic_id_fk_idx ON content.map_region_skill_rule (magic_id);

CREATE INDEX npc_agree_spawn_spawn_npc_id_fk_idx ON content.npc_agree_spawn (spawn_npc_id);

CREATE INDEX quest_required_equipment_item_id_fk_idx ON content.quest_required_equipment (item_id);

CREATE INDEX skill_quest_cost_item_item_id_fk_idx ON content.skill_quest_cost_item (item_id);

CREATE INDEX spawn_point_spawn_group_code_level_path_fk_idx
    ON content.spawn_point (spawn_group_code, level_path);

CREATE INDEX zone_spawn_group_spawn_group_code_level_path_fk_idx
    ON content.zone_spawn_group (spawn_group_code, level_path);
CREATE INDEX zone_spawn_group_zone_id_level_path_fk_idx ON content.zone_spawn_group (zone_id, level_path);
