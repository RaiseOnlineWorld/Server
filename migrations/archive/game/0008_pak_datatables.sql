-- Group 14g, game tables: docs/data/tables/{character_event_reward,collection_race_run,
-- character_collection_race,character_collection_race_kill_counter,character_collection_race_gather_counter,
-- character_collection_race_fish_counter}.md. Approved 2026-12-07 (K66, K67, K69). Dynamic: written by the
-- server only, no rows here.
-- character_event_reward_event_run_id_fkey and collection_race_run_event_run_id_fkey refer to game.event_run
-- (group 14h, game 0007, which runs before this migration).
-- The foreign keys of the three counter tables to game.character_collection_race are named
-- <table>_character_id_fkey: the documented names <table>_character_id_event_serial_fkey exceed the
-- PostgreSQL identifier limit of 63 bytes.

CREATE TABLE game.character_event_reward (
    character_id bigint NOT NULL,
    event_run_id bigint NOT NULL,
    team_number smallint,
    placement integer,
    reward_group smallint,
    granted_at timestamptz NOT NULL,
    CONSTRAINT character_event_reward_pkey PRIMARY KEY (character_id, event_run_id),
    CONSTRAINT character_event_reward_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_reward_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_reward_placement_check CHECK (placement IS NULL OR placement >= 1)
);
CREATE INDEX character_event_reward_event_run_id_idx ON game.character_event_reward (event_run_id);
COMMENT ON TABLE game.character_event_reward IS 'server: new; exactly-once grant record of an event reward (K66)';
COMMENT ON COLUMN game.character_event_reward.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.event_run_id IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.team_number IS 'Rise: TeamNumber';
COMMENT ON COLUMN game.character_event_reward.placement IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.reward_group IS 'server: new';
COMMENT ON COLUMN game.character_event_reward.granted_at IS 'server: new';

CREATE TABLE game.collection_race_run (
    event_serial integer NOT NULL,
    event_run_id bigint NOT NULL,
    scenario_id integer NOT NULL,
    title text NOT NULL,
    completed_total integer NOT NULL,
    maximum_completions integer NOT NULL,
    per_user_limit integer NOT NULL,
    count_per_completion integer NOT NULL,
    CONSTRAINT collection_race_run_pkey PRIMARY KEY (event_serial),
    CONSTRAINT collection_race_run_event_run_id_key UNIQUE (event_run_id),
    CONSTRAINT collection_race_run_event_run_id_fkey FOREIGN KEY (event_run_id) REFERENCES game.event_run (event_run_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_run_scenario_id_fkey FOREIGN KEY (scenario_id) REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_run_completed_total_check CHECK (completed_total >= 0)
);
COMMENT ON TABLE game.collection_race_run IS 'Rise: SDK CollectionRacePlusEventState';
COMMENT ON COLUMN game.collection_race_run.event_serial IS 'Rise: EventSerial';
COMMENT ON COLUMN game.collection_race_run.event_run_id IS 'server: new';
COMMENT ON COLUMN game.collection_race_run.scenario_id IS 'Rise: ScenarioId';
COMMENT ON COLUMN game.collection_race_run.title IS 'Rise: Title';
COMMENT ON COLUMN game.collection_race_run.completed_total IS 'Rise: CompletedTotal';
COMMENT ON COLUMN game.collection_race_run.maximum_completions IS 'Rise: MaxCompletions';
COMMENT ON COLUMN game.collection_race_run.per_user_limit IS 'Rise: PerUserLimit';
COMMENT ON COLUMN game.collection_race_run.count_per_completion IS 'Rise: CountPerCompletion';

CREATE TABLE game.character_collection_race (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    is_accepted boolean NOT NULL,
    accepted_at timestamptz,
    completed_count integer NOT NULL,
    CONSTRAINT character_collection_race_pkey PRIMARY KEY (character_id, event_serial),
    CONSTRAINT character_collection_race_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_event_serial_fkey FOREIGN KEY (event_serial) REFERENCES game.collection_race_run (event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_completed_count_check CHECK (completed_count >= 0),
    CONSTRAINT character_collection_race_accepted_check CHECK (is_accepted = (accepted_at IS NOT NULL))
);
COMMENT ON TABLE game.character_collection_race IS 'Rise: SDK CollectionRacePlusCurrentStatus';
COMMENT ON COLUMN game.character_collection_race.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race.is_accepted IS 'Rise: bAccepted';
COMMENT ON COLUMN game.character_collection_race.accepted_at IS 'Rise: AcceptUnixTimeUTC';
COMMENT ON COLUMN game.character_collection_race.completed_count IS 'Rise: CompletedCount';

CREATE TABLE game.character_collection_race_kill_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    npc_id integer NOT NULL,
    solo_count integer NOT NULL,
    party2_count integer NOT NULL,
    party3_count integer NOT NULL,
    party4_count integer NOT NULL,
    party5_count integer NOT NULL,
    party6_count integer NOT NULL,
    party7_count integer NOT NULL,
    party8_count integer NOT NULL,
    CONSTRAINT character_collection_race_kill_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id, npc_id),
    CONSTRAINT character_collection_race_kill_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_kill_counter_count_check CHECK (solo_count >= 0 AND party2_count >= 0 AND party3_count >= 0 AND party4_count >= 0 AND party5_count >= 0 AND party6_count >= 0 AND party7_count >= 0 AND party8_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_kill_counter IS 'Rise: SDK CollectionRacePlusKillCounter';
COMMENT ON COLUMN game.character_collection_race_kill_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_kill_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_kill_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_kill_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_kill_counter.npc_id IS 'Rise: Ssid';
COMMENT ON COLUMN game.character_collection_race_kill_counter.solo_count IS 'Rise: Solo';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party2_count IS 'Rise: Party2';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party3_count IS 'Rise: Party3';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party4_count IS 'Rise: Party4';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party5_count IS 'Rise: Party5';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party6_count IS 'Rise: Party6';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party7_count IS 'Rise: Party7';
COMMENT ON COLUMN game.character_collection_race_kill_counter.party8_count IS 'Rise: Party8';

CREATE TABLE game.character_collection_race_gather_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    gathering_object_id integer NOT NULL,
    gathered_count integer NOT NULL,
    CONSTRAINT character_collection_race_gather_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id, gathering_object_id),
    CONSTRAINT character_collection_race_gather_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_gather_counter_count_check CHECK (gathered_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_gather_counter IS 'Rise: SDK CollectionRacePlusGatherCounter';
COMMENT ON COLUMN game.character_collection_race_gather_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_gather_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_gather_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_gather_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_gather_counter.gathering_object_id IS 'Rise: ObjectId';
COMMENT ON COLUMN game.character_collection_race_gather_counter.gathered_count IS 'Rise: Count';

CREATE TABLE game.character_collection_race_fish_counter (
    character_id bigint NOT NULL,
    event_serial integer NOT NULL,
    character_class smallint NOT NULL,
    rule_id integer NOT NULL,
    catch_count integer NOT NULL,
    escape_count integer NOT NULL,
    CONSTRAINT character_collection_race_fish_counter_pkey PRIMARY KEY (character_id, event_serial, character_class, rule_id),
    CONSTRAINT character_collection_race_fish_counter_character_id_fkey FOREIGN KEY (character_id, event_serial) REFERENCES game.character_collection_race (character_id, event_serial) ON DELETE RESTRICT,
    CONSTRAINT character_collection_race_fish_counter_count_check CHECK (catch_count >= 0 AND escape_count >= 0)
);
COMMENT ON TABLE game.character_collection_race_fish_counter IS 'Rise: SDK CollectionRacePlusFishCounter';
COMMENT ON COLUMN game.character_collection_race_fish_counter.character_id IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_fish_counter.event_serial IS 'server: new';
COMMENT ON COLUMN game.character_collection_race_fish_counter.character_class IS 'server: new; enum: CharacterClass';
COMMENT ON COLUMN game.character_collection_race_fish_counter.rule_id IS 'Rise: KillId';
COMMENT ON COLUMN game.character_collection_race_fish_counter.catch_count IS 'Rise: CatchCount';
COMMENT ON COLUMN game.character_collection_race_fish_counter.escape_count IS 'Rise: EscapeCount';
