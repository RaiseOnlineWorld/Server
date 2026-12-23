-- Group 14h (events, schedules, spawns), content tables: docs/data/tables/{spawn_group,spawn_point,
-- spawn_point_entry,spawn_point_location,zone_spawn_group,event_definition,event_schedule,event_stage,
-- event_spawn,event_completion_reward}.md and docs/data/event-spawn-model.md. Approved 2026-12-07 (K64, K69).
-- Kind server_owned: no rows here. The spawn tables and the time-boss and hour-window events are filled by the
-- seed command `level_spawner` (spawn_point.md section 7, not built yet); the event and room rewards once their
-- events exist (event_completion_reward.md); the calendar schedules from 14g content.event_calendar (decision 6).
-- Foreign keys to tables of groups that are not merged when this was written are not created here (ruling
-- P64; added by the final cross-group migration, which also updates group_14h/schema.rs):
--   zone_spawn_group (zone_id, level_path) -> content.zone_map (zone_id, level_path)   (14f)
--   event_definition.zone_id                -> content.zone_definition (zone_id)       (14f)
--   event_schedule.zone_id                  -> content.zone_definition (zone_id)       (14f)
-- all ON DELETE RESTRICT. Booleans default to false, is_enabled to true (table documents section 3).

CREATE TABLE content.spawn_group (
    spawn_group_code text NOT NULL,
    level_path text NOT NULL,
    description text NOT NULL,
    channel_number smallint,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_group_pkey PRIMARY KEY (spawn_group_code),
    CONSTRAINT spawn_group_spawn_group_code_level_path_key UNIQUE (spawn_group_code, level_path),
    CONSTRAINT spawn_group_channel_number_check CHECK (channel_number IS NULL OR channel_number >= 1),
    CONSTRAINT spawn_group_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_group_level_path_idx ON content.spawn_group (level_path);
COMMENT ON TABLE content.spawn_group IS 'server: new; named set of spawn points in one level that zones and events switch on and off (K64)';
COMMENT ON COLUMN content.spawn_group.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.spawn_group.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_group.description IS 'server: new';
COMMENT ON COLUMN content.spawn_group.channel_number IS 'server: new';
COMMENT ON COLUMN content.spawn_group.is_enabled IS 'server: new';
COMMENT ON COLUMN content.spawn_group.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_group.row_basis IS 'server: new';

CREATE TABLE content.spawn_point (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    spawn_group_code text NOT NULL,
    spawner_class text NOT NULL,
    slot_name text,
    map_label text,
    slot_zone_id integer,
    position_x real NOT NULL,
    position_y real NOT NULL,
    position_z real NOT NULL,
    yaw real,
    radius double precision,
    is_enabled boolean NOT NULL DEFAULT true,
    is_map_npc boolean NOT NULL DEFAULT false,
    hide_on_world_map boolean NOT NULL DEFAULT false,
    is_final_boss boolean NOT NULL DEFAULT false,
    is_dungeon boolean NOT NULL DEFAULT false,
    is_swamp_monster boolean NOT NULL DEFAULT false,
    parameters jsonb NOT NULL,
    source_reference text,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_pkey PRIMARY KEY (level_path, slot_object_name),
    CONSTRAINT spawn_point_spawn_group_code_level_path_fkey FOREIGN KEY (spawn_group_code, level_path) REFERENCES content.spawn_group (spawn_group_code, level_path) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_source_reference_key UNIQUE (source_reference),
    CONSTRAINT spawn_point_radius_check CHECK (radius IS NULL OR radius > 0),
    CONSTRAINT spawn_point_parameters_check CHECK (jsonb_typeof(parameters) = 'object'),
    CONSTRAINT spawn_point_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_point_spawn_group_code_idx ON content.spawn_point (spawn_group_code);
COMMENT ON TABLE content.spawn_point IS 'Rise: level spawner actors (SpawnMosterSlotInfo) and placed towers; seeded by level_spawner (K64)';
COMMENT ON COLUMN content.spawn_point.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point.slot_object_name IS 'Rise: SlotObjeName';
COMMENT ON COLUMN content.spawn_point.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.spawn_point.spawner_class IS 'server: new';
COMMENT ON COLUMN content.spawn_point.slot_name IS 'Rise: SlotName';
COMMENT ON COLUMN content.spawn_point.map_label IS 'Rise: MapName';
COMMENT ON COLUMN content.spawn_point.slot_zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.spawn_point.position_x IS 'Rise: PosX';
COMMENT ON COLUMN content.spawn_point.position_y IS 'Rise: PosY';
COMMENT ON COLUMN content.spawn_point.position_z IS 'Rise: PosZ';
COMMENT ON COLUMN content.spawn_point.yaw IS 'server: new';
COMMENT ON COLUMN content.spawn_point.radius IS 'Rise: Radius';
COMMENT ON COLUMN content.spawn_point.is_enabled IS 'Rise: EnableSlot';
COMMENT ON COLUMN content.spawn_point.is_map_npc IS 'Rise: Map Npc';
COMMENT ON COLUMN content.spawn_point.hide_on_world_map IS 'Rise: BigMapHide';
COMMENT ON COLUMN content.spawn_point.is_final_boss IS 'Rise: IsFinalBoss';
COMMENT ON COLUMN content.spawn_point.is_dungeon IS 'Rise: Is Dungeon';
COMMENT ON COLUMN content.spawn_point.is_swamp_monster IS 'Rise: IsSwampMonster';
COMMENT ON COLUMN content.spawn_point.parameters IS 'server: new';
COMMENT ON COLUMN content.spawn_point.source_reference IS 'server: new';
COMMENT ON COLUMN content.spawn_point.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point.row_basis IS 'server: new';

CREATE TABLE content.spawn_point_entry (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    entry_number smallint NOT NULL,
    npc_id integer NOT NULL,
    count integer NOT NULL,
    difficulty smallint,
    respawn_time_seconds real,
    maximum_respawn_time_seconds real,
    disappear_time_seconds real,
    announce_spawn boolean NOT NULL DEFAULT false,
    announce_death boolean NOT NULL DEFAULT false,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_entry_pkey PRIMARY KEY (level_path, slot_object_name, entry_number),
    CONSTRAINT spawn_point_entry_level_path_fkey FOREIGN KEY (level_path, slot_object_name) REFERENCES content.spawn_point (level_path, slot_object_name) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_entry_count_check CHECK (count >= 1),
    CONSTRAINT spawn_point_entry_time_check CHECK ((respawn_time_seconds IS NULL OR respawn_time_seconds >= 0) AND (maximum_respawn_time_seconds IS NULL OR maximum_respawn_time_seconds >= 0) AND (disappear_time_seconds IS NULL OR disappear_time_seconds >= 0)),
    CONSTRAINT spawn_point_entry_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_point_entry_npc_id_idx ON content.spawn_point_entry (npc_id);
COMMENT ON TABLE content.spawn_point_entry IS 'Rise: SlotAIInfo (SIDSlotAIList) and SpawnMosterSlotInfo: what a spawn point spawns, how many and when';
COMMENT ON COLUMN content.spawn_point_entry.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.slot_object_name IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.entry_number IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.npc_id IS 'Rise: SSid';
COMMENT ON COLUMN content.spawn_point_entry.count IS 'Rise: Count';
COMMENT ON COLUMN content.spawn_point_entry.difficulty IS 'server: new; enum: EDungeonDifficulty';
COMMENT ON COLUMN content.spawn_point_entry.respawn_time_seconds IS 'Rise: RegTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.maximum_respawn_time_seconds IS 'Rise: MaxRegTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.disappear_time_seconds IS 'Rise: DisappearTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.announce_spawn IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.announce_death IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.row_basis IS 'server: new';

CREATE TABLE content.spawn_point_location (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    location_number smallint NOT NULL,
    position_x real NOT NULL,
    position_y real NOT NULL,
    position_z real NOT NULL,
    radius double precision NOT NULL,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_location_pkey PRIMARY KEY (level_path, slot_object_name, location_number),
    CONSTRAINT spawn_point_location_level_path_fkey FOREIGN KEY (level_path, slot_object_name) REFERENCES content.spawn_point (level_path, slot_object_name) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_location_radius_check CHECK (radius >= 0),
    CONSTRAINT spawn_point_location_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.spawn_point_location IS 'Rise: bossPoint_C actors referenced by pointList (BossPointLocation): random positions of a spawn point';
COMMENT ON COLUMN content.spawn_point_location.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.slot_object_name IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.location_number IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_x IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_y IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_z IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.radius IS 'Rise: Radius';
COMMENT ON COLUMN content.spawn_point_location.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.row_basis IS 'server: new';

CREATE TABLE content.zone_spawn_group (
    zone_id integer NOT NULL,
    spawn_group_code text NOT NULL,
    level_path text NOT NULL,
    channel_number smallint,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT zone_spawn_group_pkey PRIMARY KEY (zone_id, spawn_group_code),
    CONSTRAINT zone_spawn_group_spawn_group_code_level_path_fkey FOREIGN KEY (spawn_group_code, level_path) REFERENCES content.spawn_group (spawn_group_code, level_path) ON DELETE RESTRICT,
    CONSTRAINT zone_spawn_group_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX zone_spawn_group_spawn_group_code_idx ON content.zone_spawn_group (spawn_group_code);
COMMENT ON TABLE content.zone_spawn_group IS 'server: new; spawn groups a zone level spawns by default';
COMMENT ON COLUMN content.zone_spawn_group.zone_id IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.level_path IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.channel_number IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.row_status IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.row_basis IS 'server: new';

CREATE TABLE content.event_definition (
    event_id integer NOT NULL,
    code text NOT NULL,
    name text NOT NULL,
    module text NOT NULL,
    room_type smallint,
    zone_id integer,
    run_mode text NOT NULL,
    minimum_level integer,
    maximum_level integer,
    minimum_battle_point integer,
    duration_minutes integer,
    preparation_minutes integer,
    pause_minutes integer,
    winning_score integer,
    priority smallint NOT NULL,
    exclusive_group text,
    rule_override jsonb NOT NULL,
    configuration jsonb NOT NULL,
    configuration_version smallint NOT NULL,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_definition_pkey PRIMARY KEY (event_id),
    CONSTRAINT event_definition_code_key UNIQUE (code),
    CONSTRAINT event_definition_run_mode_check CHECK (run_mode IN ('attach', 'instance')),
    CONSTRAINT event_definition_level_check CHECK (minimum_level IS NULL OR maximum_level IS NULL OR minimum_level <= maximum_level),
    CONSTRAINT event_definition_minute_check CHECK ((duration_minutes IS NULL OR duration_minutes > 0) AND (preparation_minutes IS NULL OR preparation_minutes >= 0) AND (pause_minutes IS NULL OR pause_minutes >= 0) AND (minimum_battle_point IS NULL OR minimum_battle_point >= 0)),
    CONSTRAINT event_definition_json_check CHECK (jsonb_typeof(configuration) = 'object' AND jsonb_typeof(rule_override) = 'object'),
    CONSTRAINT event_definition_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_definition IS 'Rise: SDK NativeEVTRoomBase, MMOEventRoom, BeaconEventInfo; one event kind';
COMMENT ON COLUMN content.event_definition.event_id IS 'Rise: EventId';
COMMENT ON COLUMN content.event_definition.code IS 'server: new';
COMMENT ON COLUMN content.event_definition.name IS 'Rise: EventName';
COMMENT ON COLUMN content.event_definition.module IS 'server: new';
COMMENT ON COLUMN content.event_definition.room_type IS 'Rise: EventRoomType; enum: EEVTRoomType';
COMMENT ON COLUMN content.event_definition.zone_id IS 'Rise: MainZoneId';
COMMENT ON COLUMN content.event_definition.run_mode IS 'server: new';
COMMENT ON COLUMN content.event_definition.minimum_level IS 'Rise: RegisterMinLevel';
COMMENT ON COLUMN content.event_definition.maximum_level IS 'Rise: RegisterMaxLevel';
COMMENT ON COLUMN content.event_definition.minimum_battle_point IS 'Rise: MinBattlePoint';
COMMENT ON COLUMN content.event_definition.duration_minutes IS 'Rise: EventDurationMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.preparation_minutes IS 'Rise: EventPrepareMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.pause_minutes IS 'Rise: EventPauseMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.winning_score IS 'Rise: WinningScore';
COMMENT ON COLUMN content.event_definition.priority IS 'server: new';
COMMENT ON COLUMN content.event_definition.exclusive_group IS 'server: new';
COMMENT ON COLUMN content.event_definition.rule_override IS 'server: new';
COMMENT ON COLUMN content.event_definition.configuration IS 'server: new';
COMMENT ON COLUMN content.event_definition.configuration_version IS 'server: new';
COMMENT ON COLUMN content.event_definition.is_enabled IS 'Rise: IsDisabled';
COMMENT ON COLUMN content.event_definition.row_status IS 'server: new';
COMMENT ON COLUMN content.event_definition.row_basis IS 'server: new';

CREATE TABLE content.event_schedule (
    event_id integer NOT NULL,
    schedule_number smallint NOT NULL,
    kind text NOT NULL,
    weekday_mask smallint,
    start_minute_of_day smallint,
    end_minute_of_day smallint,
    start_at timestamptz,
    interval_minutes integer,
    interval_maximum_minutes integer,
    random_delay_maximum_minutes integer,
    duration_minutes integer,
    valid_from timestamptz,
    valid_until timestamptz,
    registration_lead_minutes integer,
    announcement_minutes_before_start jsonb,
    zone_id integer,
    channel_scope text NOT NULL,
    channel_number smallint,
    missed_start text NOT NULL,
    missed_grace_minutes integer,
    is_enabled boolean NOT NULL DEFAULT true,
    calendar_event_key text,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_schedule_pkey PRIMARY KEY (event_id, schedule_number),
    CONSTRAINT event_schedule_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_schedule_kind_check CHECK (CASE kind
        WHEN 'weekly' THEN weekday_mask IS NOT NULL AND start_minute_of_day IS NOT NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'daily' THEN weekday_mask IS NULL AND start_minute_of_day IS NOT NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'once' THEN weekday_mask IS NULL AND start_minute_of_day IS NULL AND end_minute_of_day IS NULL AND start_at IS NOT NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'interval' THEN weekday_mask IS NULL AND start_minute_of_day IS NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NOT NULL AND valid_from IS NOT NULL
        WHEN 'window' THEN weekday_mask IS NULL AND start_at IS NULL AND (NOT is_enabled OR (start_minute_of_day IS NOT NULL AND end_minute_of_day IS NOT NULL AND interval_minutes IS NOT NULL))
        ELSE false END),
    CONSTRAINT event_schedule_minute_check CHECK ((start_minute_of_day IS NULL OR start_minute_of_day BETWEEN 0 AND 1439) AND (end_minute_of_day IS NULL OR end_minute_of_day BETWEEN 0 AND 1439)),
    CONSTRAINT event_schedule_weekday_mask_check CHECK (weekday_mask IS NULL OR weekday_mask BETWEEN 1 AND 127),
    CONSTRAINT event_schedule_validity_check CHECK (valid_until IS NULL OR valid_from IS NULL OR valid_until > valid_from),
    CONSTRAINT event_schedule_interval_check CHECK ((interval_minutes IS NULL OR interval_minutes > 0) AND (interval_maximum_minutes IS NULL OR (interval_minutes IS NOT NULL AND interval_maximum_minutes >= interval_minutes))),
    CONSTRAINT event_schedule_missed_check CHECK (missed_start IN ('skip', 'run_late', 'run_if_within') AND (missed_start <> 'run_if_within' OR (missed_grace_minutes IS NOT NULL AND missed_grace_minutes > 0))),
    CONSTRAINT event_schedule_channel_check CHECK (channel_scope IN ('all', 'main', 'one') AND (channel_scope = 'one') = (channel_number IS NOT NULL)),
    CONSTRAINT event_schedule_announce_check CHECK (announcement_minutes_before_start IS NULL OR jsonb_typeof(announcement_minutes_before_start) = 'array'),
    CONSTRAINT event_schedule_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX event_schedule_zone_id_idx ON content.event_schedule (zone_id);
COMMENT ON TABLE content.event_schedule IS 'Rise: DT_EventCalender (EventDay, EventHour, EventMinute), BeaconEventInfo; when an event runs, local time in event_time_zone (K64)';
COMMENT ON COLUMN content.event_schedule.event_id IS 'server: new';
COMMENT ON COLUMN content.event_schedule.schedule_number IS 'server: new';
COMMENT ON COLUMN content.event_schedule.kind IS 'server: new';
COMMENT ON COLUMN content.event_schedule.weekday_mask IS 'Rise: EventDay';
COMMENT ON COLUMN content.event_schedule.start_minute_of_day IS 'Rise: EventHour, EventMinute';
COMMENT ON COLUMN content.event_schedule.end_minute_of_day IS 'server: new';
COMMENT ON COLUMN content.event_schedule.start_at IS 'server: new';
COMMENT ON COLUMN content.event_schedule.interval_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.interval_maximum_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.random_delay_maximum_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.duration_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.valid_from IS 'server: new';
COMMENT ON COLUMN content.event_schedule.valid_until IS 'server: new';
COMMENT ON COLUMN content.event_schedule.registration_lead_minutes IS 'Rise: RegisterStartTime; unit: minutes';
COMMENT ON COLUMN content.event_schedule.announcement_minutes_before_start IS 'server: new';
COMMENT ON COLUMN content.event_schedule.zone_id IS 'server: new';
COMMENT ON COLUMN content.event_schedule.channel_scope IS 'server: new';
COMMENT ON COLUMN content.event_schedule.channel_number IS 'server: new';
COMMENT ON COLUMN content.event_schedule.missed_start IS 'server: new';
COMMENT ON COLUMN content.event_schedule.missed_grace_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.is_enabled IS 'server: new';
COMMENT ON COLUMN content.event_schedule.calendar_event_key IS 'server: new';
COMMENT ON COLUMN content.event_schedule.row_status IS 'server: new';
COMMENT ON COLUMN content.event_schedule.row_basis IS 'server: new';

CREATE TABLE content.event_stage (
    event_id integer NOT NULL,
    stage_number smallint NOT NULL,
    name text NOT NULL,
    advance_rule text NOT NULL,
    advance_value integer,
    duration_seconds integer,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_stage_pkey PRIMARY KEY (event_id, stage_number),
    CONSTRAINT event_stage_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_stage_rule_check CHECK (advance_rule IN ('time', 'kill_all', 'score', 'script', 'manual') AND (advance_rule <> 'time' OR (duration_seconds IS NOT NULL AND duration_seconds > 0)) AND (advance_rule <> 'score' OR (advance_value IS NOT NULL AND advance_value > 0))),
    CONSTRAINT event_stage_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_stage IS 'server: new; phases and waves inside an event';
COMMENT ON COLUMN content.event_stage.event_id IS 'server: new';
COMMENT ON COLUMN content.event_stage.stage_number IS 'server: new';
COMMENT ON COLUMN content.event_stage.name IS 'server: new';
COMMENT ON COLUMN content.event_stage.advance_rule IS 'server: new';
COMMENT ON COLUMN content.event_stage.advance_value IS 'server: new';
COMMENT ON COLUMN content.event_stage.duration_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.event_stage.row_status IS 'server: new';
COMMENT ON COLUMN content.event_stage.row_basis IS 'server: new';

CREATE TABLE content.event_spawn (
    event_id integer NOT NULL,
    spawn_group_code text NOT NULL,
    action text NOT NULL,
    stage_from smallint,
    stage_to smallint,
    despawn_on_end boolean NOT NULL DEFAULT false,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_spawn_pkey PRIMARY KEY (event_id, spawn_group_code),
    CONSTRAINT event_spawn_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_spawn_group_code_fkey FOREIGN KEY (spawn_group_code) REFERENCES content.spawn_group (spawn_group_code) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_stage_from_fkey FOREIGN KEY (event_id, stage_from) REFERENCES content.event_stage (event_id, stage_number) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_stage_to_fkey FOREIGN KEY (event_id, stage_to) REFERENCES content.event_stage (event_id, stage_number) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_action_check CHECK (action IN ('add', 'suppress')),
    CONSTRAINT event_spawn_stage_check CHECK (stage_to IS NULL OR stage_from IS NULL OR stage_to >= stage_from),
    CONSTRAINT event_spawn_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX event_spawn_spawn_group_code_idx ON content.event_spawn (spawn_group_code);
COMMENT ON TABLE content.event_spawn IS 'server: new; spawn groups an event adds or suppresses while it runs';
COMMENT ON COLUMN content.event_spawn.event_id IS 'server: new';
COMMENT ON COLUMN content.event_spawn.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.event_spawn.action IS 'server: new';
COMMENT ON COLUMN content.event_spawn.stage_from IS 'server: new';
COMMENT ON COLUMN content.event_spawn.stage_to IS 'server: new';
COMMENT ON COLUMN content.event_spawn.despawn_on_end IS 'server: new';
COMMENT ON COLUMN content.event_spawn.row_status IS 'server: new';
COMMENT ON COLUMN content.event_spawn.row_basis IS 'server: new';

CREATE TABLE content.event_completion_reward (
    event_id integer NOT NULL,
    reward_number smallint NOT NULL,
    result text NOT NULL,
    gift_group smallint,
    difficulty smallint,
    minimum_gear_score integer,
    maximum_gear_score integer,
    minimum_rank smallint,
    maximum_rank smallint,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    remaining_rental_time integer NOT NULL,
    expiration_time integer NOT NULL,
    flag smallint NOT NULL,
    drop_rate integer,
    rune_details jsonb,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_completion_reward_pkey PRIMARY KEY (event_id, reward_number),
    CONSTRAINT event_completion_reward_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_completion_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT event_completion_reward_result_check CHECK (result IN ('any', 'win', 'lose', 'draw')),
    CONSTRAINT event_completion_reward_kind_check CHECK ((result <> 'any')::integer + (minimum_rank IS NOT NULL)::integer + (drop_rate IS NOT NULL)::integer = 1),
    CONSTRAINT event_completion_reward_rank_check CHECK ((minimum_rank IS NULL) = (maximum_rank IS NULL) AND (minimum_rank IS NULL OR (minimum_rank >= 1 AND maximum_rank >= minimum_rank))),
    CONSTRAINT event_completion_reward_bracket_check CHECK ((gift_group IS NULL OR gift_group BETWEEN 1 AND 5) AND (result <> 'any' OR (gift_group IS NULL AND difficulty IS NULL AND minimum_gear_score IS NULL AND maximum_gear_score IS NULL)) AND (minimum_gear_score IS NULL OR maximum_gear_score IS NULL OR maximum_gear_score >= minimum_gear_score)),
    CONSTRAINT event_completion_reward_amount_check CHECK (amount >= 1 AND (drop_rate IS NULL OR drop_rate >= 0)),
    CONSTRAINT event_completion_reward_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_completion_reward IS 'Rise: EVENTGIFT_MANAGER and the EventRoom_* gift arrays; every non-calendar event and room reward (K64, K69)';
COMMENT ON COLUMN content.event_completion_reward.event_id IS 'Rise: EventID';
COMMENT ON COLUMN content.event_completion_reward.reward_number IS 'Rise: ID';
COMMENT ON COLUMN content.event_completion_reward.result IS 'Rise: GiftType';
COMMENT ON COLUMN content.event_completion_reward.gift_group IS 'Rise: GiftType';
COMMENT ON COLUMN content.event_completion_reward.difficulty IS 'Rise: Level; enum: EDungeonDifficulty';
COMMENT ON COLUMN content.event_completion_reward.minimum_gear_score IS 'Rise: GearScore.LowerBound';
COMMENT ON COLUMN content.event_completion_reward.maximum_gear_score IS 'Rise: GearScore.UpperBound';
COMMENT ON COLUMN content.event_completion_reward.minimum_rank IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.maximum_rank IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.event_completion_reward.amount IS 'Rise: Count';
COMMENT ON COLUMN content.event_completion_reward.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.event_completion_reward.flag IS 'Rise: Flag; enum: ItemFlag';
COMMENT ON COLUMN content.event_completion_reward.drop_rate IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.rune_details IS 'Rise: RuneDetails';
COMMENT ON COLUMN content.event_completion_reward.is_enabled IS 'Rise: Status';
COMMENT ON COLUMN content.event_completion_reward.row_status IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.row_basis IS 'server: new';
