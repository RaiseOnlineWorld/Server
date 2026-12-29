-- K391 (1) (2026-12-27, user decision; plan Phase 7 P16): the rule tables of a Collection Race Plus scenario, the
-- client's `CollectionRacePlusScenario` rule lists. Table document: docs/data/tables/collection_race_scenario_rules.md
-- (approved as proposed). Every row of these tables is written by an operator; the first scenario below is guessed.
-- `kill_id` is the client's rule number (`KillId` of every rule struct, `rule_id` of the game counters).

CREATE TABLE content.collection_race_scenario_profession (
    scenario_id integer NOT NULL,
    crafting_type smallint NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    CONSTRAINT collection_race_scenario_profession_pkey PRIMARY KEY (scenario_id, crafting_type),
    CONSTRAINT collection_race_scenario_profession_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_profession_level_check CHECK (minimum_level <= maximum_level)
);
-- No foreign key on crafting_type: content.profession is imported and keyed by its asset (profession_asset), and the
-- import replaces its rows by that key, so a reference must name it; the craft type is only unique there. The column
-- is the enum CraftSytemType, as crafting_recipe.crafting_type.
COMMENT ON TABLE content.collection_race_scenario_profession IS 'Rise: SDK CollectionRacePlusScenario.ReqProfessions';
COMMENT ON COLUMN content.collection_race_scenario_profession.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_profession.crafting_type IS 'Rise: Profession; enum: CraftSytemType';
COMMENT ON COLUMN content.collection_race_scenario_profession.minimum_level IS 'Rise: MinLevel';
COMMENT ON COLUMN content.collection_race_scenario_profession.maximum_level IS 'Rise: MaxLevel';

CREATE TABLE content.collection_race_scenario_kill_target (
    scenario_id integer NOT NULL,
    kill_id integer NOT NULL,
    target_number smallint NOT NULL,
    npc_id integer NOT NULL,
    is_bowl_only boolean NOT NULL,
    solo_count integer NOT NULL,
    party2_count integer NOT NULL,
    party3_count integer NOT NULL,
    party4_count integer NOT NULL,
    party5_count integer NOT NULL,
    party6_count integer NOT NULL,
    party7_count integer NOT NULL,
    party8_count integer NOT NULL,
    CONSTRAINT collection_race_scenario_kill_target_pkey PRIMARY KEY (scenario_id, kill_id, target_number),
    CONSTRAINT collection_race_scenario_kill_target_npc_key UNIQUE (scenario_id, kill_id, npc_id),
    CONSTRAINT collection_race_scenario_kill_target_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_kill_target_npc_id_fkey FOREIGN KEY (npc_id)
        REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_kill_target_count_check CHECK (solo_count >= 0 AND party2_count >= 0
        AND party3_count >= 0 AND party4_count >= 0 AND party5_count >= 0 AND party6_count >= 0
        AND party7_count >= 0 AND party8_count >= 0)
);
COMMENT ON TABLE content.collection_race_scenario_kill_target IS 'Rise: SDK CollectionRacePlusKillRule.Targets';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.kill_id IS 'Rise: KillId';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.target_number IS 'server: new';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.npc_id IS 'Rise: Ssid';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.is_bowl_only IS 'Rise: BowlOnly';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.solo_count IS 'Rise: Solo';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party2_count IS 'Rise: Party2';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party3_count IS 'Rise: Party3';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party4_count IS 'Rise: Party4';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party5_count IS 'Rise: Party5';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party6_count IS 'Rise: Party6';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party7_count IS 'Rise: Party7';
COMMENT ON COLUMN content.collection_race_scenario_kill_target.party8_count IS 'Rise: Party8';

CREATE TABLE content.collection_race_scenario_consume_target (
    scenario_id integer NOT NULL,
    kill_id integer NOT NULL,
    target_number smallint NOT NULL,
    item_id integer NOT NULL,
    solo_count integer NOT NULL,
    party2_count integer NOT NULL,
    party3_count integer NOT NULL,
    party4_count integer NOT NULL,
    party5_count integer NOT NULL,
    party6_count integer NOT NULL,
    party7_count integer NOT NULL,
    party8_count integer NOT NULL,
    CONSTRAINT collection_race_scenario_consume_target_pkey PRIMARY KEY (scenario_id, kill_id, target_number),
    CONSTRAINT collection_race_scenario_consume_target_item_key UNIQUE (scenario_id, kill_id, item_id),
    CONSTRAINT collection_race_scenario_consume_target_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_consume_target_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_consume_target_count_check CHECK (solo_count >= 0 AND party2_count >= 0
        AND party3_count >= 0 AND party4_count >= 0 AND party5_count >= 0 AND party6_count >= 0
        AND party7_count >= 0 AND party8_count >= 0)
);
COMMENT ON TABLE content.collection_race_scenario_consume_target IS 'Rise: SDK CollectionRacePlusConsumeRule.Targets';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.kill_id IS 'Rise: KillId';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.target_number IS 'server: new';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.item_id IS 'Rise: Num';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.solo_count IS 'Rise: Solo';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party2_count IS 'Rise: Party2';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party3_count IS 'Rise: Party3';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party4_count IS 'Rise: Party4';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party5_count IS 'Rise: Party5';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party6_count IS 'Rise: Party6';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party7_count IS 'Rise: Party7';
COMMENT ON COLUMN content.collection_race_scenario_consume_target.party8_count IS 'Rise: Party8';

CREATE TABLE content.collection_race_scenario_gather_target (
    scenario_id integer NOT NULL,
    kill_id integer NOT NULL,
    target_number smallint NOT NULL,
    gathering_object_id integer NOT NULL,
    required_count integer NOT NULL,
    CONSTRAINT collection_race_scenario_gather_target_pkey PRIMARY KEY (scenario_id, kill_id, target_number),
    CONSTRAINT collection_race_scenario_gather_target_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_gather_target_gathering_object_id_fkey FOREIGN KEY (gathering_object_id)
        REFERENCES content.gathering_object (gathering_object_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_gather_target_count_check CHECK (required_count > 0)
);
COMMENT ON TABLE content.collection_race_scenario_gather_target IS 'Rise: SDK CollectionRacePlusGatherRule.Targets';
COMMENT ON COLUMN content.collection_race_scenario_gather_target.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_gather_target.kill_id IS 'Rise: KillId';
COMMENT ON COLUMN content.collection_race_scenario_gather_target.target_number IS 'server: new';
COMMENT ON COLUMN content.collection_race_scenario_gather_target.gathering_object_id IS 'Rise: ObjectId';
COMMENT ON COLUMN content.collection_race_scenario_gather_target.required_count IS 'Rise: Count';

CREATE TABLE content.collection_race_scenario_fish_rule (
    scenario_id integer NOT NULL,
    kill_id integer NOT NULL,
    catch_count integer NOT NULL,
    escape_count integer NOT NULL,
    CONSTRAINT collection_race_scenario_fish_rule_pkey PRIMARY KEY (scenario_id, kill_id),
    CONSTRAINT collection_race_scenario_fish_rule_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_fish_rule_count_check CHECK (catch_count >= 0 AND escape_count >= 0
        AND catch_count + escape_count > 0)
);
COMMENT ON TABLE content.collection_race_scenario_fish_rule IS 'Rise: SDK CollectionRacePlusFishRule';
COMMENT ON COLUMN content.collection_race_scenario_fish_rule.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_fish_rule.kill_id IS 'Rise: KillId';
COMMENT ON COLUMN content.collection_race_scenario_fish_rule.catch_count IS 'Rise: CatchCount';
COMMENT ON COLUMN content.collection_race_scenario_fish_rule.escape_count IS 'Rise: EscapeCount';

CREATE TABLE content.collection_race_scenario_reward (
    scenario_id integer NOT NULL,
    kill_id integer NOT NULL,
    line_number smallint NOT NULL,
    reward_type smallint NOT NULL,
    rate_basis_points integer NOT NULL,
    item_id integer NOT NULL,
    item_count integer NOT NULL,
    duration_hours integer NOT NULL,
    item_flag smallint NOT NULL,
    pool_number smallint,
    CONSTRAINT collection_race_scenario_reward_pkey PRIMARY KEY (scenario_id, kill_id, line_number),
    CONSTRAINT collection_race_scenario_reward_scenario_id_fkey FOREIGN KEY (scenario_id)
        REFERENCES content.collection_race_scenario (scenario_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_reward_item_id_fkey FOREIGN KEY (item_id)
        REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT collection_race_scenario_reward_check CHECK (rate_basis_points BETWEEN 1 AND 10000 AND item_count > 0
        AND duration_hours >= 0 AND reward_type IN (0, 1) AND ((pool_number IS NULL) = (reward_type = 0)))
);
COMMENT ON TABLE content.collection_race_scenario_reward IS 'Rise: SDK CollectionRacePlusRewardRule.rewards';
COMMENT ON COLUMN content.collection_race_scenario_reward.scenario_id IS 'Rise: CollectionRacePlusScenario.ID';
COMMENT ON COLUMN content.collection_race_scenario_reward.kill_id IS 'Rise: KillId';
COMMENT ON COLUMN content.collection_race_scenario_reward.line_number IS 'server: new';
COMMENT ON COLUMN content.collection_race_scenario_reward.reward_type IS 'Rise: Type; enum: ECollectionRacePlusRewardType';
COMMENT ON COLUMN content.collection_race_scenario_reward.rate_basis_points IS 'Rise: Rate; unit: basis points';
COMMENT ON COLUMN content.collection_race_scenario_reward.item_id IS 'Rise: Num';
COMMENT ON COLUMN content.collection_race_scenario_reward.item_count IS 'Rise: Count';
COMMENT ON COLUMN content.collection_race_scenario_reward.duration_hours IS 'Rise: Duration; unit: hours';
COMMENT ON COLUMN content.collection_race_scenario_reward.item_flag IS 'Rise: Flag';
COMMENT ON COLUMN content.collection_race_scenario_reward.pool_number IS 'server: new';

-- Every foreign key gets a covering index (K109, ro-db tests/migrate.rs `every_foreign_key_has_a_covering_index`);
-- the scenario's are covered by the primary keys.
CREATE INDEX collection_race_scenario_kill_target_npc_id_fk_idx ON content.collection_race_scenario_kill_target (npc_id);
CREATE INDEX collection_race_scenario_consume_target_item_id_fk_idx
    ON content.collection_race_scenario_consume_target (item_id);
CREATE INDEX collection_race_scenario_gather_target_object_fk_idx
    ON content.collection_race_scenario_gather_target (gathering_object_id);
CREATE INDEX collection_race_scenario_reward_item_id_fk_idx ON content.collection_race_scenario_reward (item_id);

-- The first scenario (K391 (1): guessed, edited later in the content editor): a week in Dorion, level 60 to 85, 500
-- completions in all, one per player. Its header refers to no imported table, so every database has it.
INSERT INTO content.collection_race_scenario
    (scenario_id, title, duration_seconds, maximum_completions, per_user_limit, is_completion_notice,
     count_per_completion, minimum_level, maximum_level, minimum_awake_level, maximum_awake_level,
     minimum_game_master_level, maximum_game_master_level, minimum_gear_score, maximum_gear_score,
     created_by, created_at, updated_at)
VALUES
    (1, 'Dorion Hunt', 604800, 500, 1, true, 1, 60, 85, 0, 100, 0, 255, 0, 2147483647,
     0, TIMESTAMPTZ '2026-12-27 00:00:00+00', TIMESTAMPTZ '2026-12-27 00:00:00+00');

-- Its rules name imported rows (monsters, a gathering object, an item): content.npc_template, content.gathering_object
-- and content.item are imported, so a database migrated before its import finds none of them here and has the header
-- alone; the race then runs without targets and is never finished (docs/data/tables/collection_race_scenario_rules.md
-- section 4).
INSERT INTO content.collection_race_scenario_kill_target
    (scenario_id, kill_id, target_number, npc_id, is_bowl_only, solo_count, party2_count, party3_count,
     party4_count, party5_count, party6_count, party7_count, party8_count)
SELECT 1, 1, target.number, npc.npc_id, false, target.solo, target.solo * 3 / 2, target.solo * 2,
       target.solo * 5 / 2, target.solo * 3, target.solo * 7 / 2, target.solo * 4, target.solo * 9 / 2
FROM (VALUES (1::smallint, 50001, 100), (2::smallint, 55001, 50)) AS target(number, npc, solo)
JOIN content.npc_template AS npc ON npc.npc_id = target.npc;

INSERT INTO content.collection_race_scenario_gather_target
    (scenario_id, kill_id, target_number, gathering_object_id, required_count)
SELECT 1, 2, 1, object.gathering_object_id, 20
FROM content.gathering_object AS object
ORDER BY object.object_level, object.gathering_object_id
LIMIT 1;

INSERT INTO content.collection_race_scenario_fish_rule (scenario_id, kill_id, catch_count, escape_count)
VALUES (1, 3, 10, 0);

INSERT INTO content.collection_race_scenario_reward
    (scenario_id, kill_id, line_number, reward_type, rate_basis_points, item_id, item_count, duration_hours, item_flag, pool_number)
SELECT 1, 1, 1, 0, 10000, item.item_id, 1, 0, 0, NULL
FROM content.item AS item
WHERE item.item_id = 385054000;

-- The event that runs it: like the weekly hunting race (content 0544), Monday 00:00 Turkish time for a week.
INSERT INTO content.event_definition
    (event_id, code, name, module, run_mode, duration_minutes, priority, rule_override, configuration,
     configuration_version, is_enabled, row_status, row_basis)
VALUES
    (-104, 'dorion_collection_race', 'Collection Race: Dorion Hunt', 'collection_race', 'attach', 10070, 0, '{}',
     '{"scenario_id": 1}', 1, true, 'guessed',
     'K391 (1): the first Collection Race Plus scenario; its week and its start are our own');

INSERT INTO content.event_schedule
    (event_id, schedule_number, kind, weekday_mask, start_minute_of_day, channel_scope, missed_start, is_enabled, row_status, row_basis)
VALUES
    (-104, 1, 'weekly', 1, 0, 'all', 'run_late', true, 'guessed', 'K391 (1): a week from Monday 00:00, as the weekly hunting race');
