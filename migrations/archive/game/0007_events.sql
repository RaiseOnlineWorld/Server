-- Group 14h (events, schedules, spawns), game tables: docs/data/tables/{event_run,character_event_room,
-- event_state,character_event_ban,character_dungeon_entry}.md. Approved 2026-12-07 (K64, K69).
-- Dynamic: written by the server only; game.spawn_state is not created (decision 4 A).
-- Foreign keys to tables of groups that are not merged when this was written are not created here (ruling
-- P64; added by the final cross-group migration, which also updates group_14h/schema.rs):
--   event_run.zone_id                 -> content.zone_definition (zone_id)   (14f)
--   character_event_room.old_zone_id  -> content.zone_definition (zone_id)   (14f)
--   event_state.zone_id               -> content.zone_definition (zone_id)   (14f)
--   character_event_ban.zone_id       -> content.zone_definition (zone_id)   (14f)
--   character_dungeon_entry.zone_id   -> content.dungeon (zone_id)           (14g)
-- all ON DELETE RESTRICT.

CREATE TABLE game.event_run (
    event_run_id bigint NOT NULL GENERATED ALWAYS AS IDENTITY,
    event_id integer NOT NULL,
    schedule_number smallint,
    planned_start_at timestamptz,
    trigger text NOT NULL,
    requested_by text,
    zone_id integer,
    channel_number smallint,
    room_id integer,
    room_unique_tag text,
    exclusive_group text,
    state smallint NOT NULL,
    stage_number smallint,
    registration_opened_at timestamptz,
    started_at timestamptz,
    prepare_completed_at timestamptz,
    paused_at timestamptz,
    pause_until_at timestamptz,
    ends_at timestamptz,
    ended_at timestamptz,
    end_reason text,
    winner smallint,
    team_a_score integer,
    team_b_score integer,
    updated_at timestamptz NOT NULL,
    CONSTRAINT event_run_pkey PRIMARY KEY (event_run_id),
    CONSTRAINT event_run_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_run_event_id_schedule_number_fkey FOREIGN KEY (event_id, schedule_number) REFERENCES content.event_schedule (event_id, schedule_number) ON DELETE RESTRICT,
    CONSTRAINT event_run_event_run_id_event_id_key UNIQUE (event_run_id, event_id),
    CONSTRAINT event_run_trigger_check CHECK (trigger IN ('schedule', 'admin', 'script') AND (trigger = 'schedule') = (schedule_number IS NOT NULL)),
    CONSTRAINT event_run_end_check CHECK ((ended_at IS NULL) = (end_reason IS NULL) AND (ended_at IS NULL OR started_at IS NULL OR ended_at >= started_at))
);
CREATE UNIQUE INDEX event_run_event_id_schedule_number_planned_start_at_key ON game.event_run (event_id, schedule_number, planned_start_at) WHERE schedule_number IS NOT NULL;
CREATE UNIQUE INDEX event_run_exclusive_group_key ON game.event_run (exclusive_group) WHERE ended_at IS NULL AND exclusive_group IS NOT NULL;
CREATE INDEX event_run_active_idx ON game.event_run (event_id) WHERE ended_at IS NULL;
COMMENT ON TABLE game.event_run IS 'Rise: SDK NativeEVTRoomBase, MMOEventRoom; one run of an event (also every collection race run, K69)';
COMMENT ON COLUMN game.event_run.event_run_id IS 'server: new';
COMMENT ON COLUMN game.event_run.event_id IS 'server: new';
COMMENT ON COLUMN game.event_run.schedule_number IS 'server: new';
COMMENT ON COLUMN game.event_run.planned_start_at IS 'server: new';
COMMENT ON COLUMN game.event_run.trigger IS 'server: new';
COMMENT ON COLUMN game.event_run.requested_by IS 'server: new';
COMMENT ON COLUMN game.event_run.zone_id IS 'server: new';
COMMENT ON COLUMN game.event_run.channel_number IS 'server: new';
COMMENT ON COLUMN game.event_run.room_id IS 'Rise: RoomID';
COMMENT ON COLUMN game.event_run.room_unique_tag IS 'Rise: EventRoomUniqueTag';
COMMENT ON COLUMN game.event_run.exclusive_group IS 'server: new';
COMMENT ON COLUMN game.event_run.state IS 'Rise: EventRoomState; enum: EEVTRoomStatement';
COMMENT ON COLUMN game.event_run.stage_number IS 'server: new';
COMMENT ON COLUMN game.event_run.registration_opened_at IS 'server: new';
COMMENT ON COLUMN game.event_run.started_at IS 'Rise: EventStartDT';
COMMENT ON COLUMN game.event_run.prepare_completed_at IS 'Rise: EventPrepareCompleteDT';
COMMENT ON COLUMN game.event_run.paused_at IS 'Rise: EventPauseDT';
COMMENT ON COLUMN game.event_run.pause_until_at IS 'Rise: EventMaxPauseDT';
COMMENT ON COLUMN game.event_run.ends_at IS 'Rise: EventEndDT';
COMMENT ON COLUMN game.event_run.ended_at IS 'server: new';
COMMENT ON COLUMN game.event_run.end_reason IS 'server: new';
COMMENT ON COLUMN game.event_run.winner IS 'server: new; enum: EEventRoomWinnerType';
COMMENT ON COLUMN game.event_run.team_a_score IS 'Rise: TeamAScore';
COMMENT ON COLUMN game.event_run.team_b_score IS 'Rise: TeamBScore';
COMMENT ON COLUMN game.event_run.updated_at IS 'server: new';

CREATE TABLE game.character_event_room (
    character_id bigint NOT NULL,
    event_run_id bigint NOT NULL,
    old_zone_id integer NOT NULL,
    room_id integer NOT NULL,
    event_id integer NOT NULL,
    room_type smallint NOT NULL,
    team_number smallint NOT NULL,
    pvp_gold bigint NOT NULL,
    entered_at timestamptz NOT NULL,
    CONSTRAINT character_event_room_pkey PRIMARY KEY (character_id),
    CONSTRAINT character_event_room_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_event_run_id_event_id_fkey FOREIGN KEY (event_run_id, event_id) REFERENCES game.event_run (event_run_id, event_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_room_pvp_gold_check CHECK (pvp_gold >= 0)
);
CREATE INDEX character_event_room_event_run_id_idx ON game.character_event_room (event_run_id);
COMMENT ON TABLE game.character_event_room IS 'Rise: SDK PlayerInfoDb OldZone, RoomID, EventId, PRoomType, TeamNumber, PvPGold (the event-room record of 14a, K68)';
COMMENT ON COLUMN game.character_event_room.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.event_run_id IS 'server: new';
COMMENT ON COLUMN game.character_event_room.old_zone_id IS 'Rise: OldZone';
COMMENT ON COLUMN game.character_event_room.room_id IS 'Rise: RoomID';
COMMENT ON COLUMN game.character_event_room.event_id IS 'Rise: EventId';
COMMENT ON COLUMN game.character_event_room.room_type IS 'Rise: PRoomType; enum: RoomType';
COMMENT ON COLUMN game.character_event_room.team_number IS 'Rise: TeamNumber';
COMMENT ON COLUMN game.character_event_room.pvp_gold IS 'Rise: PvPGold';
COMMENT ON COLUMN game.character_event_room.entered_at IS 'server: new';

CREATE TABLE game.event_state (
    event_id integer NOT NULL,
    zone_id integer NOT NULL,
    channel_number smallint NOT NULL,
    state smallint NOT NULL,
    next_state_change_at timestamptz,
    cancel_at timestamptz,
    owner_clan_id integer,
    owner_alliance_id integer,
    owner_nation smallint,
    gold_balance bigint,
    data jsonb NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT event_state_pkey PRIMARY KEY (event_id, zone_id, channel_number),
    CONSTRAINT event_state_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_state_gold_balance_check CHECK (gold_balance IS NULL OR gold_balance >= 0),
    CONSTRAINT event_state_data_check CHECK (jsonb_typeof(data) = 'object')
);
COMMENT ON TABLE game.event_state IS 'Rise: SDK CDWOptions, SevenFoldOptions; lasting state of an event per zone and channel';
COMMENT ON COLUMN game.event_state.event_id IS 'server: new';
COMMENT ON COLUMN game.event_state.zone_id IS 'server: new';
COMMENT ON COLUMN game.event_state.channel_number IS 'server: new';
COMMENT ON COLUMN game.event_state.state IS 'Rise: EventState';
COMMENT ON COLUMN game.event_state.next_state_change_at IS 'Rise: dtNextStateChange';
COMMENT ON COLUMN game.event_state.cancel_at IS 'Rise: dtCancel';
COMMENT ON COLUMN game.event_state.owner_clan_id IS 'Rise: OwnerClanId';
COMMENT ON COLUMN game.event_state.owner_alliance_id IS 'Rise: OwnerClanAllianceID';
COMMENT ON COLUMN game.event_state.owner_nation IS 'Rise: OwnerNation; enum: Nation';
COMMENT ON COLUMN game.event_state.gold_balance IS 'Rise: TaxGoldBalance';
COMMENT ON COLUMN game.event_state.data IS 'server: new';
COMMENT ON COLUMN game.event_state.updated_at IS 'server: new';

CREATE TABLE game.character_event_ban (
    character_id bigint NOT NULL,
    zone_id integer NOT NULL,
    escape_count integer NOT NULL,
    ban_count integer NOT NULL,
    last_operation_at timestamptz NOT NULL,
    last_escape_at timestamptz,
    CONSTRAINT character_event_ban_pkey PRIMARY KEY (character_id, zone_id),
    CONSTRAINT character_event_ban_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_event_ban_count_check CHECK (escape_count >= 0 AND ban_count >= 0)
);
COMMENT ON TABLE game.character_event_ban IS 'Rise: SDK Events_Ban (PlayerControllerNative.Events_BanDb)';
COMMENT ON COLUMN game.character_event_ban.character_id IS 'server: new';
COMMENT ON COLUMN game.character_event_ban.zone_id IS 'Rise: map_port';
COMMENT ON COLUMN game.character_event_ban.escape_count IS 'Rise: escape_count';
COMMENT ON COLUMN game.character_event_ban.ban_count IS 'Rise: ban_count';
COMMENT ON COLUMN game.character_event_ban.last_operation_at IS 'Rise: last_operation_time';
COMMENT ON COLUMN game.character_event_ban.last_escape_at IS 'Rise: last_escape_time';

CREATE TABLE game.character_dungeon_entry (
    character_id bigint NOT NULL,
    zone_id integer NOT NULL,
    entry_count integer NOT NULL,
    CONSTRAINT character_dungeon_entry_pkey PRIMARY KEY (character_id, zone_id),
    CONSTRAINT character_dungeon_entry_character_id_fkey FOREIGN KEY (character_id) REFERENCES game.character (character_id) ON DELETE RESTRICT,
    CONSTRAINT character_dungeon_entry_entry_count_check CHECK (entry_count >= 0)
);
COMMENT ON TABLE game.character_dungeon_entry IS 'Rise: SDK Dungeon_Characters_Info (PlayerControllerNative.DungeonCharacterInfoDb)';
COMMENT ON COLUMN game.character_dungeon_entry.character_id IS 'server: new';
COMMENT ON COLUMN game.character_dungeon_entry.zone_id IS 'Rise: ZonePort';
COMMENT ON COLUMN game.character_dungeon_entry.entry_count IS 'Rise: counter';

-- Decision 5 A (K64): every schedule time is local wall-clock time in one fixed zone, UTC+3 as the client
-- calendar prints it (POSIX sign: Etc/GMT-3 is three hours east of UTC).
INSERT INTO game.server_settings (key, value, description)
VALUES ('event_time_zone', 'Etc/GMT-3', 'K64 decision 5: time zone of all event schedules (fixed UTC+3)');
