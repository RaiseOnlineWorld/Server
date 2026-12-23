-- What a placed NPC tells its client when it is opened, beside its state (client build 2026-12-17 on;
-- K238 (3), K248). Design: docs/data/tables/map_npc_presentation.md. Imported by ro-import from the
-- level export (extractor level_actor, part npc_presentation).

CREATE TABLE content.map_npc_presentation (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    window_path text,
    nation smallint,
    description_key text,
    description text,
    is_tutorial boolean NOT NULL,
    CONSTRAINT map_npc_presentation_pkey PRIMARY KEY (level_path, actor_name)
);
COMMENT ON TABLE content.map_npc_presentation IS 'Rise: window, nation, description and tutorial flag of placed NPC_C actors that differ from the class defaults';
COMMENT ON COLUMN content.map_npc_presentation.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_npc_presentation.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_npc_presentation.window_path IS 'Rise: NpcWidget';
COMMENT ON COLUMN content.map_npc_presentation.nation IS 'Rise: NpcNation';
COMMENT ON COLUMN content.map_npc_presentation.description_key IS 'Rise: NpcDescriptionMsg.Key';
COMMENT ON COLUMN content.map_npc_presentation.description IS 'Rise: NpcDescriptionMsg.SourceString';
COMMENT ON COLUMN content.map_npc_presentation.is_tutorial IS 'Rise: isTutorialNpc';
