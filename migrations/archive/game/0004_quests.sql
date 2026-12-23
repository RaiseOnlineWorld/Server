-- Group 14d (quests), game tables: docs/data/tables/{quest_progress,character_skill_quest,
-- player_event_timing,character_quest_reset,account_quest_reset}.md. Approved 2026-12-07 (K61).
-- Dynamic: written by the server only, no rows here.
-- Planned foreign keys to game.character and game.account (group 14a, game migration 0002, not merged
-- when this was written) are not created here: quest_progress.character_id, character_skill_quest.
-- character_id, player_event_timing.character_id and .account_id, character_quest_reset.character_id,
-- account_quest_reset.account_id (all ON DELETE RESTRICT, table documents section 3). They are added by
-- the final cross-group migration (ruling P64), which also updates the constraint list asserted by
-- group_14d.rs.

CREATE TABLE game.quest_progress (
    character_id bigint NOT NULL,
    quest_id integer NOT NULL,
    quest_hash integer NOT NULL,
    completed integer NOT NULL,
    task1 integer NOT NULL,
    task2 integer NOT NULL,
    task3 integer NOT NULL,
    task4 integer NOT NULL,
    task5 integer NOT NULL,
    accepted_at timestamptz NOT NULL,
    completed_at timestamptz,
    count integer NOT NULL,
    repeatable_at timestamptz,
    expires_at timestamptz,
    CONSTRAINT quest_progress_pkey PRIMARY KEY (character_id, quest_id),
    CONSTRAINT quest_progress_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_progress_task1_check CHECK (task1 >= 0),
    CONSTRAINT quest_progress_task2_check CHECK (task2 >= 0),
    CONSTRAINT quest_progress_task3_check CHECK (task3 >= 0),
    CONSTRAINT quest_progress_task4_check CHECK (task4 >= 0),
    CONSTRAINT quest_progress_task5_check CHECK (task5 >= 0),
    CONSTRAINT quest_progress_count_check CHECK (count >= 0)
);
CREATE UNIQUE INDEX quest_progress_character_id_quest_hash_key ON game.quest_progress (character_id, quest_hash) WHERE completed = 0;
CREATE INDEX quest_progress_quest_id_idx ON game.quest_progress (quest_id);
COMMENT ON TABLE game.quest_progress IS 'Rise: SDK QuestDb';
COMMENT ON COLUMN game.quest_progress.character_id IS 'server: new';
COMMENT ON COLUMN game.quest_progress.quest_id IS 'Rise: Quest';
COMMENT ON COLUMN game.quest_progress.quest_hash IS 'Rise: QuestHash';
COMMENT ON COLUMN game.quest_progress.completed IS 'Rise: completed';
COMMENT ON COLUMN game.quest_progress.task1 IS 'Rise: task1';
COMMENT ON COLUMN game.quest_progress.task2 IS 'Rise: task2';
COMMENT ON COLUMN game.quest_progress.task3 IS 'Rise: task3';
COMMENT ON COLUMN game.quest_progress.task4 IS 'Rise: task4';
COMMENT ON COLUMN game.quest_progress.task5 IS 'Rise: task5';
COMMENT ON COLUMN game.quest_progress.accepted_at IS 'Rise: AccepDate';
COMMENT ON COLUMN game.quest_progress.completed_at IS 'Rise: ComplateDate';
COMMENT ON COLUMN game.quest_progress.count IS 'Rise: Count';
COMMENT ON COLUMN game.quest_progress.repeatable_at IS 'Rise: RepeatableDate';
COMMENT ON COLUMN game.quest_progress.expires_at IS 'Rise: QuestExpirationDate';

CREATE TABLE game.character_skill_quest (
    character_id bigint NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT character_skill_quest_pkey PRIMARY KEY (character_id, magic_id),
    CONSTRAINT character_skill_quest_magic_id_fkey FOREIGN KEY (magic_id) REFERENCES content.skill_quest (magic_id) ON DELETE RESTRICT
);
CREATE INDEX character_skill_quest_magic_id_idx ON game.character_skill_quest (magic_id);
COMMENT ON TABLE game.character_skill_quest IS 'Rise: SDK PlayerControllerNative.SkillQuestDb';
COMMENT ON COLUMN game.character_skill_quest.character_id IS 'server: new';
COMMENT ON COLUMN game.character_skill_quest.magic_id IS 'Rise: SkillQuest';

CREATE TABLE game.player_event_timing (
    player_event_timing_id integer NOT NULL GENERATED ALWAYS AS IDENTITY,
    data_type integer NOT NULL,
    character_id bigint,
    account_id bigint,
    dynamic_wheel_time integer NOT NULL,
    random_anti_defence_time integer NOT NULL,
    CONSTRAINT player_event_timing_pkey PRIMARY KEY (player_event_timing_id),
    CONSTRAINT player_event_timing_owner_check CHECK (character_id IS NOT NULL OR account_id IS NOT NULL)
);
CREATE INDEX player_event_timing_character_id_idx ON game.player_event_timing (character_id);
CREATE INDEX player_event_timing_account_id_idx ON game.player_event_timing (account_id);
COMMENT ON TABLE game.player_event_timing IS 'Rise: SDK PLAYER_EVENT_TIMING';
COMMENT ON COLUMN game.player_event_timing.player_event_timing_id IS 'Rise: ID';
COMMENT ON COLUMN game.player_event_timing.data_type IS 'Rise: data_type';
COMMENT ON COLUMN game.player_event_timing.character_id IS 'Rise: character_id';
COMMENT ON COLUMN game.player_event_timing.account_id IS 'Rise: account_id';
COMMENT ON COLUMN game.player_event_timing.dynamic_wheel_time IS 'Rise: dynamicwheeltime; unit: unresolved';
COMMENT ON COLUMN game.player_event_timing.random_anti_defence_time IS 'Rise: randomantideftime; unit: unresolved';

CREATE TABLE game.character_quest_reset (
    character_id bigint NOT NULL,
    reset_at timestamptz NOT NULL,
    CONSTRAINT character_quest_reset_pkey PRIMARY KEY (character_id)
);
COMMENT ON TABLE game.character_quest_reset IS 'server: new; last daily quest reset of a character (EQuestDailyResetType Character)';
COMMENT ON COLUMN game.character_quest_reset.character_id IS 'server: new';
COMMENT ON COLUMN game.character_quest_reset.reset_at IS 'server: new';

CREATE TABLE game.account_quest_reset (
    account_id bigint NOT NULL,
    reset_at timestamptz NOT NULL,
    CONSTRAINT account_quest_reset_pkey PRIMARY KEY (account_id)
);
COMMENT ON TABLE game.account_quest_reset IS 'server: new; last daily quest reset of an account (EQuestDailyResetType Account)';
COMMENT ON COLUMN game.account_quest_reset.account_id IS 'server: new';
COMMENT ON COLUMN game.account_quest_reset.reset_at IS 'server: new';
