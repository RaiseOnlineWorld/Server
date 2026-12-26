//! The migrations of group 14h against the mappings and the table documents (section 2 and 3): columns,
//! types, nullability, defaults, comments, keys, checks and indexes.

use ro_db::PgPool;
use ro_import::mapping::{Column, ValueSource};
use ro_import::value::ColumnType;

use super::common::texts;
use super::{GROUP, mapping};

/// Table comments (N-24; the 14h documents name none, so they are chosen here and asserted).
const TABLE_COMMENTS: [(&str, &str); 16] = [
    (
        "content.spawn_group",
        "server: new; named set of spawn points in one level that zones and events switch on and off (K64)",
    ),
    (
        "content.spawn_point",
        "Rise: level spawner actors (SpawnMosterSlotInfo) and placed towers; seeded by level_spawner (K64)",
    ),
    (
        "content.spawn_point_entry",
        "Rise: SlotAIInfo (SIDSlotAIList) and SpawnMosterSlotInfo: what a spawn point spawns, how many and when",
    ),
    (
        "content.spawn_point_location",
        "Rise: bossPoint_C actors referenced by pointList (BossPointLocation): random positions of a spawn point",
    ),
    (
        "content.zone_spawn_group",
        "server: new; spawn groups a zone level spawns by default",
    ),
    (
        "content.event_definition",
        "Rise: SDK NativeEVTRoomBase, MMOEventRoom, BeaconEventInfo; one event kind",
    ),
    (
        "content.event_schedule",
        "Rise: DT_EventCalender (EventDay, EventHour, EventMinute), BeaconEventInfo; when an event runs, local time in event_time_zone (K64)",
    ),
    (
        "content.event_stage",
        "server: new; phases and waves inside an event",
    ),
    (
        "content.event_spawn",
        "server: new; spawn groups an event adds or suppresses while it runs",
    ),
    (
        "content.event_completion_reward",
        "Rise: EVENTGIFT_MANAGER and the EventRoom_* gift arrays; every non-calendar event and room reward (K64, K69)",
    ),
    (
        "game.event_run",
        "Rise: SDK NativeEVTRoomBase, MMOEventRoom; one run of an event (also every collection race run, K69)",
    ),
    (
        "game.event_room_run",
        "Rise: SDK MMOEventRoom; one opened room of an event or dungeon (K226)",
    ),
    (
        "game.character_event_room",
        "Rise: SDK PlayerInfoDb OldZone, RoomID, EventId, PRoomType, TeamNumber, PvPGold (the event-room record of 14a, K68)",
    ),
    (
        "game.event_state",
        "Rise: SDK CDWOptions, SevenFoldOptions; lasting state of an event per zone and channel",
    ),
    (
        "game.character_event_ban",
        "Rise: SDK Events_Ban (PlayerControllerNative.Events_BanDb)",
    ),
    (
        "game.character_dungeon_entry",
        "Rise: SDK Dungeon_Characters_Info (PlayerControllerNative.DungeonCharacterInfoDb)",
    ),
];

/// The comment N-24 asks for: the original name or `server: new`, then unit and enum.
fn expected_comment(column: &Column) -> String {
    let ValueSource::NotImported { original } = &column.value else {
        panic!("{}: {:?}", column.target, column.value)
    };
    let mut parts = vec![
        original
            .as_ref()
            .map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}")),
    ];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

/// The default the table documents give (section 3: "Booleans default to `false`, except `is_enabled`
/// (`true`)"); the identities of `game.event_run` and `game.event_room_run` ("Surrogate key
/// (identity)").
fn expected_default(table: &str, column: &Column) -> &'static str {
    match (table, column.target.as_str(), column.ty) {
        ("game.event_run", "event_run_id", _) | ("game.event_room_run", "event_room_run_id", _) => {
            "identity always"
        }
        (_, "is_enabled", ColumnType::Boolean) => "default true",
        (_, _, ColumnType::Boolean) => "default false",
        _ => "",
    }
}

pub async fn every_table_and_column_is_as_its_mapping_says_with_its_rise_name(pool: &PgPool) {
    let mut columns = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        let comment = TABLE_COMMENTS.iter().find(|(t, _)| *t == table).unwrap().1;
        assert_eq!(
            texts(
                pool,
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [comment]
        );
        let stored = texts(
            pool,
            &format!(
                "SELECT a.attname || ' ' || format_type(a.atttypid, a.atttypmod) || ' ' \
                 || CASE WHEN a.attnotnull THEN 'not null' ELSE 'null' END || ' ' \
                 || CASE WHEN a.attidentity = 'a' THEN 'identity always' WHEN a.attidentity = 'd' THEN 'identity by default' \
                    WHEN d.adbin IS NOT NULL THEN 'default ' || pg_get_expr(d.adbin, d.adrelid) ELSE '' END \
                 || ' | ' || coalesce(col_description(a.attrelid, a.attnum), '') \
                 FROM pg_attribute a LEFT JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum \
                 WHERE a.attrelid = '{table}'::regclass AND a.attnum > 0 AND NOT a.attisdropped ORDER BY a.attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                format!(
                    "{} {} {null} {} | {}",
                    c.target,
                    c.ty.sql_name(),
                    expected_default(&table, c),
                    expected_comment(c)
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // vacuum guard: 8 + 22 + 13 + 9 + 6 + 22 + 24 + 8 + 8 + 20 + 25 + 15 + 14 + 12 + 7 + 3 (Phase 7: the
    // channel limit of a spawn group, the columns of a room's player, the event of a leave ban)
    assert_eq!(columns, 216);
}

async fn constraints(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
        ),
    )
    .await
}

async fn indexes(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT indexdef FROM pg_indexes i WHERE schemaname || '.' || tablename = '{table}' AND NOT EXISTS \
             (SELECT FROM pg_constraint c WHERE c.conrelid = '{table}'::regclass AND c.conname = i.indexname) \
             ORDER BY indexdef COLLATE \"C\""
        ),
    )
    .await
}

const R: &str = "ON DELETE RESTRICT";
const ROW_STATUS: &str = "CHECK (((row_status = ANY (ARRAY['verified'::text, 'observed'::text, 'guessed'::text])) AND (row_basis <> ''::text)))";

fn fk(name: &str, columns: &str, target: &str) -> String {
    format!("{name} FOREIGN KEY ({columns}) REFERENCES {target} {R}")
}

fn row_status(table: &str) -> String {
    format!("{table}_row_status_check {ROW_STATUS}")
}

/// The constraints of section 3 of every table document, in `pg_get_constraintdef` form, by name.
/// The keys to `content.zone_map`, `content.zone_definition` (14f) and `content.dungeon` (14g) come with
/// the cross-group migration (content 0011, game 0010; ruling P64).
#[allow(
    clippy::too_many_lines,
    reason = "one list of all designed constraints"
)]
fn designed_constraints() -> Vec<(&'static str, Vec<String>)> {
    vec![
        ("content.spawn_group", vec![
            "spawn_group_channel_number_check CHECK (((channel_number IS NULL) OR (channel_number >= 1)))".to_owned(),
            "spawn_group_maximum_channel_number_check CHECK (((maximum_channel_number IS NULL) OR (maximum_channel_number >= 1)))".to_owned(),
            "spawn_group_pkey PRIMARY KEY (spawn_group_code)".to_owned(),
            row_status("spawn_group"),
            "spawn_group_spawn_group_code_level_path_key UNIQUE (spawn_group_code, level_path)".to_owned(),
        ]),
        ("content.spawn_point", vec![
            "spawn_point_parameters_check CHECK ((jsonb_typeof(parameters) = 'object'::text))".to_owned(),
            "spawn_point_pkey PRIMARY KEY (level_path, slot_object_name)".to_owned(),
            "spawn_point_radius_check CHECK (((radius IS NULL) OR (radius > (0)::double precision)))".to_owned(),
            row_status("spawn_point"),
            "spawn_point_source_reference_key UNIQUE (source_reference)".to_owned(),
            fk("spawn_point_spawn_group_code_level_path_fkey", "spawn_group_code, level_path", "content.spawn_group(spawn_group_code, level_path)"),
        ]),
        ("content.spawn_point_entry", vec![
            "spawn_point_entry_count_check CHECK ((count >= 1))".to_owned(),
            fk("spawn_point_entry_level_path_fkey", "level_path, slot_object_name", "content.spawn_point(level_path, slot_object_name)"),
            "spawn_point_entry_pkey PRIMARY KEY (level_path, slot_object_name, entry_number)".to_owned(),
            row_status("spawn_point_entry"),
            "spawn_point_entry_time_check CHECK ((((respawn_time_seconds IS NULL) OR (respawn_time_seconds >= (0)::double precision)) AND ((maximum_respawn_time_seconds IS NULL) OR (maximum_respawn_time_seconds >= (0)::double precision)) AND ((disappear_time_seconds IS NULL) OR (disappear_time_seconds >= (0)::double precision))))".to_owned(),
        ]),
        ("content.spawn_point_location", vec![
            fk("spawn_point_location_level_path_fkey", "level_path, slot_object_name", "content.spawn_point(level_path, slot_object_name)"),
            "spawn_point_location_pkey PRIMARY KEY (level_path, slot_object_name, location_number)".to_owned(),
            "spawn_point_location_radius_check CHECK ((radius >= (0)::double precision))".to_owned(),
            row_status("spawn_point_location"),
        ]),
        ("content.zone_spawn_group", vec![
            "zone_spawn_group_pkey PRIMARY KEY (zone_id, spawn_group_code)".to_owned(),
            row_status("zone_spawn_group"),
            fk("zone_spawn_group_spawn_group_code_level_path_fkey", "spawn_group_code, level_path", "content.spawn_group(spawn_group_code, level_path)"),
            fk("zone_spawn_group_zone_id_level_path_fkey", "zone_id, level_path", "content.zone_map(zone_id, level_path)"),
        ]),
        ("content.event_definition", vec![
            "event_definition_code_key UNIQUE (code)".to_owned(),
            "event_definition_json_check CHECK (((jsonb_typeof(configuration) = 'object'::text) AND (jsonb_typeof(rule_override) = 'object'::text)))".to_owned(),
            "event_definition_level_check CHECK (((minimum_level IS NULL) OR (maximum_level IS NULL) OR (minimum_level <= maximum_level)))".to_owned(),
            "event_definition_minute_check CHECK ((((duration_minutes IS NULL) OR (duration_minutes > 0)) AND ((preparation_minutes IS NULL) OR (preparation_minutes >= 0)) AND ((pause_minutes IS NULL) OR (pause_minutes >= 0)) AND ((minimum_battle_point IS NULL) OR (minimum_battle_point >= 0))))".to_owned(),
            "event_definition_pkey PRIMARY KEY (event_id)".to_owned(),
            row_status("event_definition"),
            "event_definition_run_mode_check CHECK ((run_mode = ANY (ARRAY['attach'::text, 'instance'::text])))".to_owned(),
            fk("event_definition_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("content.event_schedule", vec![
            "event_schedule_announce_check CHECK (((announcement_minutes_before_start IS NULL) OR (jsonb_typeof(announcement_minutes_before_start) = 'array'::text)))".to_owned(),
            "event_schedule_channel_check CHECK (((channel_scope = ANY (ARRAY['all'::text, 'main'::text, 'one'::text])) AND ((channel_scope = 'one'::text) = (channel_number IS NOT NULL))))".to_owned(),
            fk("event_schedule_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            "event_schedule_interval_check CHECK ((((interval_minutes IS NULL) OR (interval_minutes > 0)) AND ((interval_maximum_minutes IS NULL) OR ((interval_minutes IS NOT NULL) AND (interval_maximum_minutes >= interval_minutes)))))".to_owned(),
            "event_schedule_kind_check CHECK (\nCASE kind\n    WHEN 'weekly'::text THEN ((weekday_mask IS NOT NULL) AND (start_minute_of_day IS NOT NULL) AND (end_minute_of_day IS NULL) AND (start_at IS NULL) AND (interval_minutes IS NULL) AND (interval_maximum_minutes IS NULL))\n    WHEN 'daily'::text THEN ((weekday_mask IS NULL) AND (start_minute_of_day IS NOT NULL) AND (end_minute_of_day IS NULL) AND (start_at IS NULL) AND (interval_minutes IS NULL) AND (interval_maximum_minutes IS NULL))\n    WHEN 'once'::text THEN ((weekday_mask IS NULL) AND (start_minute_of_day IS NULL) AND (end_minute_of_day IS NULL) AND (start_at IS NOT NULL) AND (interval_minutes IS NULL) AND (interval_maximum_minutes IS NULL))\n    WHEN 'interval'::text THEN ((weekday_mask IS NULL) AND (start_minute_of_day IS NULL) AND (end_minute_of_day IS NULL) AND (start_at IS NULL) AND (interval_minutes IS NOT NULL) AND (valid_from IS NOT NULL))\n    WHEN 'window'::text THEN ((weekday_mask IS NULL) AND (start_at IS NULL) AND ((NOT is_enabled) OR ((start_minute_of_day IS NOT NULL) AND (end_minute_of_day IS NOT NULL) AND (interval_minutes IS NOT NULL))))\n    ELSE false\nEND)".to_owned(),
            "event_schedule_minute_check CHECK ((((start_minute_of_day IS NULL) OR ((start_minute_of_day >= 0) AND (start_minute_of_day <= 1439))) AND ((end_minute_of_day IS NULL) OR ((end_minute_of_day >= 0) AND (end_minute_of_day <= 1439)))))".to_owned(),
            "event_schedule_missed_check CHECK (((missed_start = ANY (ARRAY['skip'::text, 'run_late'::text, 'run_if_within'::text])) AND ((missed_start <> 'run_if_within'::text) OR ((missed_grace_minutes IS NOT NULL) AND (missed_grace_minutes > 0)))))".to_owned(),
            "event_schedule_pkey PRIMARY KEY (event_id, schedule_number)".to_owned(),
            row_status("event_schedule"),
            "event_schedule_validity_check CHECK (((valid_until IS NULL) OR (valid_from IS NULL) OR (valid_until > valid_from)))".to_owned(),
            "event_schedule_weekday_mask_check CHECK (((weekday_mask IS NULL) OR ((weekday_mask >= 1) AND (weekday_mask <= 127))))".to_owned(),
            fk("event_schedule_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("content.event_stage", vec![
            fk("event_stage_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            "event_stage_pkey PRIMARY KEY (event_id, stage_number)".to_owned(),
            row_status("event_stage"),
            "event_stage_rule_check CHECK (((advance_rule = ANY (ARRAY['time'::text, 'kill_all'::text, 'score'::text, 'script'::text, 'manual'::text])) AND ((advance_rule <> 'time'::text) OR ((duration_seconds IS NOT NULL) AND (duration_seconds > 0))) AND ((advance_rule <> 'score'::text) OR ((advance_value IS NOT NULL) AND (advance_value > 0)))))".to_owned(),
        ]),
        ("content.event_spawn", vec![
            "event_spawn_action_check CHECK ((action = ANY (ARRAY['add'::text, 'suppress'::text])))".to_owned(),
            fk("event_spawn_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            "event_spawn_pkey PRIMARY KEY (event_id, spawn_group_code)".to_owned(),
            row_status("event_spawn"),
            fk("event_spawn_spawn_group_code_fkey", "spawn_group_code", "content.spawn_group(spawn_group_code)"),
            "event_spawn_stage_check CHECK (((stage_to IS NULL) OR (stage_from IS NULL) OR (stage_to >= stage_from)))".to_owned(),
            fk("event_spawn_stage_from_fkey", "event_id, stage_from", "content.event_stage(event_id, stage_number)"),
            fk("event_spawn_stage_to_fkey", "event_id, stage_to", "content.event_stage(event_id, stage_number)"),
        ]),
        ("content.event_completion_reward", vec![
            "event_completion_reward_amount_check CHECK (((amount >= 1) AND ((drop_rate IS NULL) OR (drop_rate >= 0))))".to_owned(),
            "event_completion_reward_bracket_check CHECK ((((gift_group IS NULL) OR ((gift_group >= 1) AND (gift_group <= 5))) AND ((result <> 'any'::text) OR ((gift_group IS NULL) AND (difficulty IS NULL) AND (minimum_gear_score IS NULL) AND (maximum_gear_score IS NULL))) AND ((minimum_gear_score IS NULL) OR (maximum_gear_score IS NULL) OR (maximum_gear_score >= minimum_gear_score))))".to_owned(),
            fk("event_completion_reward_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            fk("event_completion_reward_item_id_fkey", "item_id", "content.item(item_id)"),
            "event_completion_reward_kind_check CHECK ((((((result <> 'any'::text))::integer + ((minimum_rank IS NOT NULL))::integer) + ((drop_rate IS NOT NULL))::integer) = 1))".to_owned(),
            "event_completion_reward_pkey PRIMARY KEY (event_id, reward_number)".to_owned(),
            "event_completion_reward_rank_check CHECK ((((minimum_rank IS NULL) = (maximum_rank IS NULL)) AND ((minimum_rank IS NULL) OR ((minimum_rank >= 1) AND (maximum_rank >= minimum_rank)))))".to_owned(),
            "event_completion_reward_result_check CHECK ((result = ANY (ARRAY['any'::text, 'win'::text, 'lose'::text, 'draw'::text])))".to_owned(),
            row_status("event_completion_reward"),
        ]),
        ("game.event_run", vec![
            "event_run_end_check CHECK ((((ended_at IS NULL) = (end_reason IS NULL)) AND ((ended_at IS NULL) OR (started_at IS NULL) OR (ended_at >= started_at))))".to_owned(),
            fk("event_run_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            fk("event_run_event_id_schedule_number_fkey", "event_id, schedule_number", "content.event_schedule(event_id, schedule_number)"),
            "event_run_event_run_id_event_id_key UNIQUE (event_run_id, event_id)".to_owned(),
            "event_run_pkey PRIMARY KEY (event_run_id)".to_owned(),
            "event_run_trigger_check CHECK (((trigger = ANY (ARRAY['schedule'::text, 'admin'::text, 'script'::text])) AND ((trigger = 'schedule'::text) = (schedule_number IS NOT NULL))))".to_owned(),
            fk("event_run_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("game.event_room_run", vec![
            "event_room_run_difficulty_check CHECK (((difficulty IS NULL) OR (difficulty >= 0)))".to_owned(),
            "event_room_run_end_check CHECK ((((ended_at IS NULL) = (end_reason IS NULL)) AND ((ended_at IS NULL) OR (started_at IS NULL) OR (ended_at >= started_at))))".to_owned(),
            fk("event_room_run_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            "event_room_run_event_room_run_id_event_id_key UNIQUE (event_room_run_id, event_id)".to_owned(),
            fk("event_room_run_event_run_id_event_id_fkey", "event_run_id, event_id", "game.event_run(event_run_id, event_id)"),
            "event_room_run_opened_by_check CHECK ((opened_by = ANY (ARRAY['match'::text, 'player'::text, 'admin'::text])))".to_owned(),
            "event_room_run_pkey PRIMARY KEY (event_room_run_id)".to_owned(),
            fk("event_room_run_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("game.character_event_room", vec![
            "character_event_room_arrived_at_check CHECK (((arrived_at IS NULL) OR (arrived_at >= entered_at)))".to_owned(),
            fk("character_event_room_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "character_event_room_charge_item_count_check CHECK (((charge_item_count IS NULL) OR (charge_item_count > 0)))".to_owned(),
            fk("character_event_room_charge_item_id_fkey", "charge_item_id", "content.item(item_id)"),
            "character_event_room_charge_shape_check CHECK ((((entry_charge = 'count'::text) = (charge_day IS NOT NULL)) AND ((entry_charge = 'item'::text) = (charge_item_id IS NOT NULL)) AND ((charge_item_id IS NULL) = (charge_item_count IS NULL))))".to_owned(),
            "character_event_room_entry_charge_check CHECK ((entry_charge = ANY (ARRAY['free'::text, 'count'::text, 'item'::text])))".to_owned(),
            fk("character_event_room_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            fk("character_event_room_event_room_run_id_event_id_fkey", "event_room_run_id, event_id", "game.event_room_run(event_room_run_id, event_id)"),
            fk("character_event_room_old_zone_id_fkey", "old_zone_id", "content.zone_definition(zone_id)"),
            "character_event_room_pkey PRIMARY KEY (character_id)".to_owned(),
            "character_event_room_pvp_gold_check CHECK ((pvp_gold >= 0))".to_owned(),
        ]),
        ("game.event_state", vec![
            "event_state_data_check CHECK ((jsonb_typeof(data) = 'object'::text))".to_owned(),
            fk("event_state_event_id_fkey", "event_id", "content.event_definition(event_id)"),
            "event_state_event_id_zone_id_channel_number_key UNIQUE NULLS NOT DISTINCT (event_id, zone_id, channel_number)".to_owned(),
            "event_state_gold_balance_check CHECK (((gold_balance IS NULL) OR (gold_balance >= 0)))".to_owned(),
            fk("event_state_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("game.character_event_ban", vec![
            fk("character_event_ban_banned_after_run_id_fkey", "banned_after_run_id", "game.event_run(event_run_id)"),
            fk("character_event_ban_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "character_event_ban_count_check CHECK (((escape_count >= 0) AND (ban_count >= 0)))".to_owned(),
            "character_event_ban_pkey PRIMARY KEY (character_id, zone_id)".to_owned(),
            fk("character_event_ban_zone_id_fkey", "zone_id", "content.zone_definition(zone_id)"),
        ]),
        ("game.character_dungeon_entry", vec![
            fk("character_dungeon_entry_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "character_dungeon_entry_entry_count_check CHECK ((entry_count >= 0))".to_owned(),
            "character_dungeon_entry_pkey PRIMARY KEY (character_id, zone_id)".to_owned(),
            fk("character_dungeon_entry_zone_id_fkey", "zone_id", "content.dungeon(zone_id)"),
        ]),
    ]
}

pub async fn keys_checks_and_indexes_are_as_the_table_documents_say(pool: &PgPool) {
    let expected = designed_constraints();
    assert_eq!(expected.len(), GROUP.len());
    let mut checked = 0;
    for (table, designed) in &expected {
        assert_eq!(&constraints(pool, table).await, designed, "{table}");
        checked += designed.len();
    }
    // vacuum guard: the designed constraints of the tables above, 99 before Phase 7 (4 + 6 + 5 + 4 + 4 + 8 + 12 + 4
    // + 8 + 9 + 7 + 8 + 7 + 5 + 4 + 4) and the 6 its migrations added (the channel limit of a spawn group, the room
    // and leave records of Tasks 4a and 11a, the server-wide event state of K289)
    assert_eq!(checked, 105);

    // indexes besides those of the keys (table documents, section 3; N-28; the `_fk_idx` covering
    // indexes of foreign keys: content 0015 and game 0011, K109)
    let extra = [
        (
            "content.spawn_group",
            vec![
                "CREATE INDEX spawn_group_level_path_idx ON content.spawn_group USING btree (level_path)",
            ],
        ),
        (
            "content.spawn_point",
            vec![
                "CREATE INDEX spawn_point_spawn_group_code_idx ON content.spawn_point USING btree (spawn_group_code)",
                "CREATE INDEX spawn_point_spawn_group_code_level_path_fk_idx ON content.spawn_point USING btree (spawn_group_code, level_path)",
            ],
        ),
        (
            "content.spawn_point_entry",
            vec![
                "CREATE INDEX spawn_point_entry_npc_id_idx ON content.spawn_point_entry USING btree (npc_id)",
            ],
        ),
        (
            "content.zone_spawn_group",
            vec![
                "CREATE INDEX zone_spawn_group_spawn_group_code_idx ON content.zone_spawn_group USING btree (spawn_group_code)",
                "CREATE INDEX zone_spawn_group_spawn_group_code_level_path_fk_idx ON content.zone_spawn_group USING btree (spawn_group_code, level_path)",
                "CREATE INDEX zone_spawn_group_zone_id_level_path_fk_idx ON content.zone_spawn_group USING btree (zone_id, level_path)",
            ],
        ),
        (
            "content.event_definition",
            vec![
                "CREATE INDEX event_definition_zone_id_idx ON content.event_definition USING btree (zone_id)",
            ],
        ),
        (
            "content.event_completion_reward",
            vec![
                "CREATE INDEX event_completion_reward_item_id_idx ON content.event_completion_reward USING btree (item_id)",
            ],
        ),
        (
            "content.event_schedule",
            vec![
                "CREATE INDEX event_schedule_zone_id_idx ON content.event_schedule USING btree (zone_id)",
            ],
        ),
        (
            "content.event_spawn",
            vec![
                "CREATE INDEX event_spawn_event_id_stage_from_fk_idx ON content.event_spawn USING btree (event_id, stage_from)",
                "CREATE INDEX event_spawn_event_id_stage_to_fk_idx ON content.event_spawn USING btree (event_id, stage_to)",
                "CREATE INDEX event_spawn_spawn_group_code_idx ON content.event_spawn USING btree (spawn_group_code)",
            ],
        ),
        (
            "game.event_run",
            vec![
                "CREATE INDEX event_run_active_idx ON game.event_run USING btree (event_id) WHERE (ended_at IS NULL)",
                "CREATE INDEX event_run_event_id_schedule_number_fk_idx ON game.event_run USING btree (event_id, schedule_number)",
                "CREATE UNIQUE INDEX event_run_event_id_schedule_number_planned_start_at_key ON game.event_run USING btree (event_id, schedule_number, planned_start_at) WHERE (schedule_number IS NOT NULL)",
                "CREATE UNIQUE INDEX event_run_exclusive_group_key ON game.event_run USING btree (exclusive_group) WHERE ((ended_at IS NULL) AND (exclusive_group IS NOT NULL))",
                "CREATE INDEX event_run_zone_id_idx ON game.event_run USING btree (zone_id)",
            ],
        ),
        (
            "game.event_room_run",
            vec![
                "CREATE INDEX event_room_run_event_id_event_run_id_fk_idx ON game.event_room_run USING btree (event_id, event_run_id)",
                "CREATE UNIQUE INDEX event_room_run_open_room_key ON game.event_room_run USING btree (zone_id, room_id) WHERE (ended_at IS NULL)",
                "CREATE INDEX event_room_run_zone_id_idx ON game.event_room_run USING btree (zone_id)",
            ],
        ),
        (
            "game.character_event_room",
            vec![
                "CREATE INDEX character_event_room_charge_item_id_idx ON game.character_event_room USING btree (charge_item_id)",
                "CREATE INDEX character_event_room_event_id_event_room_run_id_fk_idx ON game.character_event_room USING btree (event_id, event_room_run_id)",
                "CREATE INDEX character_event_room_event_room_run_id_idx ON game.character_event_room USING btree (event_room_run_id)",
                "CREATE INDEX character_event_room_old_zone_id_idx ON game.character_event_room USING btree (old_zone_id)",
            ],
        ),
        (
            "game.event_state",
            vec!["CREATE INDEX event_state_zone_id_idx ON game.event_state USING btree (zone_id)"],
        ),
        (
            "game.character_event_ban",
            vec![
                "CREATE INDEX character_event_ban_banned_after_run_id_idx ON game.character_event_ban USING btree (banned_after_run_id)",
                "CREATE INDEX character_event_ban_zone_id_idx ON game.character_event_ban USING btree (zone_id)",
            ],
        ),
        (
            "game.character_dungeon_entry",
            vec![
                "CREATE INDEX character_dungeon_entry_zone_id_idx ON game.character_dungeon_entry USING btree (zone_id)",
            ],
        ),
    ];
    let mut checked = 0;
    for (table, _) in &expected {
        let mut designed: Vec<String> = extra
            .iter()
            .find(|(t, _)| t == table)
            .map(|(_, i)| i.iter().map(|s| (*s).to_owned()).collect())
            .unwrap_or_default();
        designed.sort();
        assert_eq!(indexes(pool, table).await, designed, "{table}");
        checked += designed.len();
    }
    // vacuum guard: 9 of the group's migrations, 6 of the cross-group migration, 1 of 0012 (N-28), 6
    // covering indexes of foreign keys (K109), 5 of game 0300 (K226), and 2 of Phase 7: the ban's run
    // (game 0540) and the item a room's entry charges (game 0320)
    assert_eq!(checked, 29);
}
