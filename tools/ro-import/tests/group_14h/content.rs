//! Behaviour of the content-table constraints of group 14h (section 3 of the table documents), with the
//! example rows of `docs/data/event-spawn-model.md` section 4 as the accepted cases. Each test has its
//! own database.

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::run_import;

use super::common::{count, texts, violated};
use super::{CHECK, FOREIGN_KEY, NOT_NULL, RESTRICT, UNIQUE, expect, insert, referred_options};

const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
const ISLE: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const KALEB: &str = "/Game/Maps/Dungeons/L_KalebDungeon";

/// A spawn group; `channel` is the SQL value of `channel_number` (`NULL` = every channel).
fn group(code: &str, level: &str, channel: &str) -> String {
    format!(
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, channel_number, row_status, row_basis)          VALUES ('{code}', '{level}', '', {channel}, 'verified', 'level export')"
    )
}

/// A spawn point of case 1 (Azurak in Dorion) with `changes` (column, value) applied.
fn point(level: &str, actor: &str, group: &str, changes: &[(&str, &str)]) -> String {
    let columns = vec![
        ("level_path", format!("'{level}'")),
        ("slot_object_name", format!("'{actor}'")),
        ("spawn_group_code", format!("'{group}'")),
        ("spawner_class", "'BP_SpawnerSlot_C'".to_owned()),
        ("slot_name", format!("'{actor}'")),
        ("slot_zone_id", "7000".to_owned()),
        ("position_x", "-203618.72".to_owned()),
        ("position_y", "-42829.4".to_owned()),
        ("position_z", "-1305.8417".to_owned()),
        ("radius", "200".to_owned()),
        ("parameters", "'{}'".to_owned()),
        (
            "source_reference",
            format!("'L_Dorion:PersistentLevel.{actor}'"),
        ),
        ("row_status", "'verified'".to_owned()),
        ("row_basis", "'level export'".to_owned()),
    ];
    insert("content.spawn_point", columns, changes)
}

fn entry(actor: &str, number: i32, count: i32, times: &str) -> String {
    format!(
        "INSERT INTO content.spawn_point_entry (level_path, slot_object_name, entry_number, npc_id, count, \
         respawn_time_seconds, maximum_respawn_time_seconds, disappear_time_seconds, row_status, row_basis) \
         VALUES ('{DORION}', '{actor}', {number}, 52021, {count}, {times}, 'guessed', 'IsLoadDB: the official server may replace it')"
    )
}

fn location(actor: &str, number: i32, radius: &str) -> String {
    format!(
        "INSERT INTO content.spawn_point_location (level_path, slot_object_name, location_number, position_x, position_y, \
         position_z, radius, row_status, row_basis) VALUES ('{DORION}', '{actor}', {number}, 1, 2, 3, {radius}, 'verified', 'bossPoint')"
    )
}

#[tokio::test]
async fn the_spawn_tables_refuse_what_the_documents_forbid() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    expect(pool, &group("L_Dorion/level", DORION, "NULL"), None).await;
    expect(pool, &group("L_Isle/level", ISLE, "NULL"), None).await;
    expect(pool, &group("L_Dorion/ch1", DORION, "1"), None).await;
    // channels are 1-based; codes are unique; status words and a basis are required (R-PROTO-10)
    expect(pool, &group("L_Dorion/ch0", DORION, "0"), Some(CHECK)).await;
    expect(pool, &group("L_Dorion/level", ISLE, "NULL"), Some(UNIQUE)).await;
    expect(
        pool,
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis) \
         VALUES ('x', '/x', '', 'maybe', 'b')",
        Some(CHECK),
    )
    .await;
    expect(
        pool,
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis) \
         VALUES ('x', '/x', '', 'guessed', '')",
        Some(CHECK),
    )
    .await;

    // case 1: Azurak; booleans default to false, is_enabled to true
    expect(pool, &point(DORION, "Azurak", "L_Dorion/level", &[]), None).await;
    assert_eq!(
        texts(
            pool,
            "SELECT concat_ws(' ', is_enabled::text, is_map_npc::text, hide_on_world_map::text, is_final_boss::text, is_dungeon::text, is_swamp_monster::text) \
             FROM content.spawn_point WHERE slot_object_name = 'Azurak'"
        )
        .await,
        ["true false false false false false"]
    );
    // a point never sits in a group of another level
    expect(
        pool,
        &point(DORION, "Azurak2", "L_Isle/level", &[]),
        Some(FOREIGN_KEY),
    )
    .await;
    // one row per level actor; radius above 0 or none (event-room actors, towers); parameters an object
    expect(
        pool,
        &point(ISLE, "Azurak", "L_Isle/level", &[]),
        Some(UNIQUE),
    )
    .await;
    expect(
        pool,
        &point(
            DORION,
            "Tower_1",
            "L_Dorion/level",
            &[("radius", "NULL"), ("source_reference", "NULL")],
        ),
        None,
    )
    .await;
    expect(
        pool,
        &point(
            DORION,
            "Tower_2",
            "L_Dorion/level",
            &[("radius", "NULL"), ("source_reference", "NULL")],
        ),
        None,
    )
    .await;
    expect(
        pool,
        &point(
            DORION,
            "Zero",
            "L_Dorion/level",
            &[("radius", "0"), ("source_reference", "NULL")],
        ),
        Some(CHECK),
    )
    .await;
    expect(
        pool,
        &point(
            DORION,
            "List",
            "L_Dorion/level",
            &[("parameters", "'[]'"), ("source_reference", "NULL")],
        ),
        Some(CHECK),
    )
    .await;

    // entries: count at least 1, times never negative or NULL (time bosses, towers); the Lizardflame row
    // (MaxRegTime 14400, DisappearTime 320) is allowed
    expect(pool, &entry("Azurak", 0, 1, "20, 0, 60"), None).await;
    expect(pool, &entry("Azurak", 1, 1, "3600, 14400, 320"), None).await;
    expect(pool, &entry("Tower_1", 0, 1, "NULL, NULL, NULL"), None).await;
    expect(pool, &entry("Azurak", 2, 0, "20, 0, 60"), Some(CHECK)).await;
    expect(pool, &entry("Azurak", 2, 1, "-1, 0, 60"), Some(CHECK)).await;
    expect(pool, &entry("Azurak", 2, 1, "20, -1, 60"), Some(CHECK)).await;
    expect(pool, &entry("Azurak", 2, 1, "20, 0, -1"), Some(CHECK)).await;
    expect(pool, &entry("Azurak", 0, 1, "20, 0, 60"), Some(UNIQUE)).await;
    expect(pool, &entry("Nobody", 0, 1, "20, 0, 60"), Some(FOREIGN_KEY)).await;

    // locations: radius 0 = exactly there, never negative
    expect(pool, &location("Azurak", 0, "0"), None).await;
    expect(pool, &location("Azurak", 1, "-1"), Some(CHECK)).await;
    expect(pool, &location("Nobody", 0, "0"), Some(FOREIGN_KEY)).await;

    // a zone default uses the group's own level and a level of the zone (14f content.zone_map)
    let zone_group = |level: &str| {
        format!(
            "INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis) \
             VALUES (7000, 'L_Dorion/level', '{level}', 'verified', 'zone_map')"
        )
    };
    expect(pool, &zone_group(ISLE), Some(FOREIGN_KEY)).await;
    expect(pool, &zone_group(DORION), None).await;
    // Dorion's level belongs to zone 7000 in content.zone_map, not to 2000 (content 0011, P64)
    assert_eq!(
        violated(
            pool,
            &zone_group(DORION).replace("VALUES (7000", "VALUES (2000")
        )
        .await
        .as_deref(),
        Some("zone_spawn_group_zone_id_level_path_fkey")
    );

    // nothing referred to can be deleted
    expect(
        pool,
        "DELETE FROM content.spawn_group WHERE spawn_group_code = 'L_Dorion/level'",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        "DELETE FROM content.spawn_point WHERE slot_object_name = 'Azurak'",
        Some(RESTRICT),
    )
    .await;
    // vacuum guard: the accepted rows are there and the two event NPCs of content migration 0240 (Ayaz Ata stands
    // in the level, K308 (3): content/0542 writes no point for him)
    assert_eq!(count(pool, "content.spawn_point").await, 3 + 2);
    assert_eq!(count(pool, "content.spawn_point_entry").await, 3 + 2);
}

/// An event definition with the columns of case 2 (time boss) and `set` (column, value) applied.
fn definition(id: i32, code: &str, set: &[(&str, &str)]) -> String {
    let columns: Vec<(&str, String)> = vec![
        ("event_id", id.to_string()),
        ("code", format!("'{code}'")),
        ("name", "'Thunderbreath'".to_owned()),
        ("module", "'boss_time'".to_owned()),
        ("zone_id", "6000".to_owned()),
        ("run_mode", "'attach'".to_owned()),
        ("priority", "0".to_owned()),
        ("rule_override", "'{}'".to_owned()),
        ("configuration", "'{}'".to_owned()),
        ("configuration_version", "1".to_owned()),
        ("row_status", "'guessed'".to_owned()),
        (
            "row_basis",
            "'level TimeBos values the official server may replace (IsLoadDB default true)'"
                .to_owned(),
        ),
    ];
    insert("content.event_definition", columns, set)
}

/// A schedule row: event, number, kind and the `column = value` pairs it sets.
fn schedule(event: i32, number: i32, kind: &str, set: &[(&str, &str)]) -> String {
    let columns: Vec<(&str, String)> = vec![
        ("event_id", event.to_string()),
        ("schedule_number", number.to_string()),
        ("kind", format!("'{kind}'")),
        ("channel_scope", "'all'".to_owned()),
        ("missed_start", "'skip'".to_owned()),
        ("row_status", "'guessed'".to_owned()),
        ("row_basis", "'example of event-spawn-model.md'".to_owned()),
    ];
    insert("content.event_schedule", columns, set)
}

async fn definitions_refuse_impossible_values(pool: &PgPool) {
    // case 2 (time boss), case 4 (Blood Valley), case 5 (Kaleb), case 6 (EXP weekend), case 8 (Santa)
    expect(
        pool,
        &definition(-1, "thunderbreath_time_boss_isle", &[]),
        None,
    )
    .await;
    expect(
        pool,
        &definition(
            -101,
            "blood_valley",
            &[
                ("name", "'Blood Valley'"),
                ("module", "'team_war'"),
                ("room_type", "3"),
                ("zone_id", "-1"),
                ("run_mode", "'instance'"),
                ("minimum_level", "70"),
                ("maximum_level", "85"),
                ("minimum_battle_point", "10000"),
                ("duration_minutes", "20"),
                ("winning_score", "750"),
                ("exclusive_group", "'pvp_event'"),
            ],
        ),
        None,
    )
    .await;
    expect(
        pool,
        &definition(
            -102,
            "kaleb_dungeon",
            &[
                ("module", "'dungeon'"),
                ("room_type", "104"),
                ("zone_id", "9000"),
                ("run_mode", "'instance'"),
                ("duration_minutes", "60"),
                (
                    "configuration",
                    "'{\"daily_limit\": 3, \"daily_limit_reset_day\": 1}'",
                ),
            ],
        ),
        None,
    )
    .await;
    expect(
        pool,
        &definition(
            -103,
            "dorion_experience_weekend",
            &[
                ("module", "'bonus'"),
                ("zone_id", "7000"),
                ("priority", "10"),
                (
                    "configuration",
                    "'{\"bonus_type\": 1, \"bonus_rate\": 100, \"scope\": \"zone\"}'",
                ),
            ],
        ),
        None,
    )
    .await;
    expect(
        pool,
        // A sample id far below the seeded and migrated ones (content 0910 seeds -104 and 0912 -105,
        // `five_clan_crystal`), so the sample cannot collide with a seeded row.
        &definition(
            -9105,
            "christmas_santa",
            &[("module", "'seasonal'"), ("zone_id", "5000")],
        ),
        None,
    )
    .await;
    // server-wide event: no zone; is_enabled defaults to true
    expect(
        pool,
        &definition(
            -4,
            "boss_hour_window",
            &[("module", "'boss_hour_window'"), ("zone_id", "NULL")],
        ),
        None,
    )
    .await;
    assert_eq!(
        texts(
            pool,
            "SELECT is_enabled::text FROM content.event_definition WHERE event_id = -4"
        )
        .await,
        ["true"]
    );
    for (changes, code) in [
        (vec![("code", "'blood_valley'")], UNIQUE),
        (vec![("run_mode", "'both'")], CHECK),
        (
            vec![("minimum_level", "86"), ("maximum_level", "70")],
            CHECK,
        ),
        (vec![("duration_minutes", "0")], CHECK),
        (vec![("preparation_minutes", "-1")], CHECK),
        (vec![("pause_minutes", "-1")], CHECK),
        (vec![("minimum_battle_point", "-1")], CHECK),
        (vec![("configuration", "'[]'")], CHECK),
        (vec![("rule_override", "'null'")], CHECK),
        (vec![("row_status", "'maybe'")], CHECK),
        (vec![("module", "NULL")], NOT_NULL),
    ] {
        expect(pool, &definition(-900, "probe", &changes), Some(code)).await;
    }
}

async fn schedules_refuse_impossible_combinations(pool: &PgPool) {
    let time_boss = |number: i32, minute: &str, delay: &str| {
        schedule(
            -1,
            number,
            "daily",
            &[
                ("start_minute_of_day", minute),
                ("random_delay_maximum_minutes", delay),
                ("channel_scope", "'main'"),
                ("missed_start", "'run_if_within'"),
                ("missed_grace_minutes", "59"),
            ],
        )
    };
    // case 2: the three Thunderbreath times
    expect(pool, &time_boss(1, "540", "10"), None).await;
    expect(pool, &time_boss(2, "1020", "12"), None).await;
    expect(pool, &time_boss(3, "1380", "24"), None).await;
    // case 4: weekly with registration and announcements
    expect(
        pool,
        &schedule(
            -101,
            1,
            "weekly",
            &[
                ("weekday_mask", "4"),
                ("start_minute_of_day", "1320"),
                ("registration_lead_minutes", "10"),
                ("announcement_minutes_before_start", "'[30, 10, 5]'"),
                ("calendar_event_key", "'BloodValley'"),
            ],
        ),
        None,
    )
    .await;
    // case 6: Saturday 00:00 for 2880 minutes, started late after a downtime
    expect(
        pool,
        &schedule(
            -103,
            1,
            "weekly",
            &[
                ("weekday_mask", "32"),
                ("start_minute_of_day", "0"),
                ("duration_minutes", "2880"),
                ("missed_start", "'run_late'"),
            ],
        ),
        None,
    )
    .await;
    // case 8: once
    expect(
        pool,
        &schedule(
            -9105,
            1,
            "once",
            &[
                ("start_at", "'2026-12-20T00:00:00+03:00'"),
                ("duration_minutes", "25920"),
                ("missed_start", "'run_late'"),
            ],
        ),
        None,
    )
    .await;
    // case 3: the hour window is seeded disabled with empty times (the values are not in the client)
    expect(
        pool,
        &schedule(
            -4,
            1,
            "window",
            &[("is_enabled", "false"), ("channel_scope", "'main'")],
        ),
        None,
    )
    .await;
    // an enabled window over midnight with its cooldown
    expect(
        pool,
        &schedule(
            -4,
            2,
            "window",
            &[
                ("start_minute_of_day", "1320"),
                ("end_minute_of_day", "120"),
                ("interval_minutes", "30"),
                ("interval_maximum_minutes", "60"),
                ("channel_scope", "'one'"),
                ("channel_number", "2"),
            ],
        ),
        None,
    )
    .await;
    // an interval anchored at valid_from
    expect(
        pool,
        &schedule(
            -103,
            2,
            "interval",
            &[
                ("interval_minutes", "120"),
                ("valid_from", "'2026-12-01T00:00:00+03:00'"),
                ("valid_until", "'2026-12-31T00:00:00+03:00'"),
            ],
        ),
        None,
    )
    .await;
    let refused: Vec<Refusal> = vec![
        ("monthly", vec![("start_minute_of_day", "0")], CHECK),
        ("weekly", vec![("start_minute_of_day", "0")], CHECK),
        (
            "daily",
            vec![("weekday_mask", "4"), ("start_minute_of_day", "0")],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("end_minute_of_day", "60")],
            CHECK,
        ),
        ("daily", vec![], CHECK),
        ("once", vec![("start_minute_of_day", "0")], CHECK),
        (
            "once",
            vec![
                ("start_at", "'2026-12-20T00:00:00+03:00'"),
                ("start_minute_of_day", "0"),
            ],
            CHECK,
        ),
        ("interval", vec![("interval_minutes", "60")], CHECK),
        (
            "interval",
            vec![("valid_from", "'2026-12-01T00:00:00+03:00'")],
            CHECK,
        ),
        ("window", vec![], CHECK),
        (
            "window",
            vec![
                ("is_enabled", "false"),
                ("start_at", "'2026-12-20T00:00:00+03:00'"),
            ],
            CHECK,
        ),
        ("daily", vec![("start_minute_of_day", "1440")], CHECK),
        ("daily", vec![("start_minute_of_day", "-1")], CHECK),
        (
            "weekly",
            vec![("weekday_mask", "0"), ("start_minute_of_day", "0")],
            CHECK,
        ),
        (
            "weekly",
            vec![("weekday_mask", "128"), ("start_minute_of_day", "0")],
            CHECK,
        ),
        (
            "daily",
            vec![
                ("start_minute_of_day", "0"),
                ("valid_from", "'2026-12-02T00:00:00Z'"),
                ("valid_until", "'2026-12-01T00:00:00Z'"),
            ],
            CHECK,
        ),
        (
            "interval",
            vec![
                ("interval_minutes", "0"),
                ("valid_from", "'2026-12-01T00:00:00Z'"),
            ],
            CHECK,
        ),
        (
            "interval",
            vec![
                ("interval_minutes", "60"),
                ("interval_maximum_minutes", "30"),
                ("valid_from", "'2026-12-01T00:00:00Z'"),
            ],
            CHECK,
        ),
        (
            "window",
            vec![("is_enabled", "false"), ("interval_maximum_minutes", "30")],
            CHECK,
        ),
        (
            "daily",
            vec![
                ("start_minute_of_day", "0"),
                ("missed_start", "'run_if_within'"),
            ],
            CHECK,
        ),
        (
            "daily",
            vec![
                ("start_minute_of_day", "0"),
                ("missed_start", "'run_if_within'"),
                ("missed_grace_minutes", "0"),
            ],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("missed_start", "'later'")],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("channel_scope", "'one'")],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("channel_number", "1")],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("channel_scope", "'some'")],
            CHECK,
        ),
        (
            "daily",
            vec![
                ("start_minute_of_day", "0"),
                ("announcement_minutes_before_start", "'{\"at\": 5}'"),
            ],
            CHECK,
        ),
        (
            "daily",
            vec![("start_minute_of_day", "0"), ("row_basis", "''")],
            CHECK,
        ),
    ];
    // vacuum guard: every refusal case of the list runs
    assert_eq!(refused.len(), 27);
    for (kind, set, code) in &refused {
        expect(pool, &schedule(-103, 9, kind, set), Some(code)).await;
    }
    expect(pool, &time_boss(1, "600", "10"), Some(UNIQUE)).await;
    expect(
        pool,
        &schedule(-999, 1, "daily", &[("start_minute_of_day", "0")]),
        Some(FOREIGN_KEY),
    )
    .await;
    // the start minute is stored as written: 540 = 09:00 local time
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(start_minute_of_day::text, ' ' ORDER BY schedule_number) FROM content.event_schedule WHERE event_id = -1"
        )
        .await,
        ["540 1020 1380"]
    );
}

/// A refused schedule: kind, the (column, value) pairs it sets, the SQLSTATE.
type Refusal<'a> = (&'a str, Vec<(&'a str, &'a str)>, &'a str);

fn stage(event: i32, number: i32, rule: &str, value: &str, seconds: &str) -> String {
    format!(
        "INSERT INTO content.event_stage (event_id, stage_number, name, advance_rule, advance_value, duration_seconds, row_status, row_basis) \
         VALUES ({event}, {number}, 'stage {number}', '{rule}', {value}, {seconds}, 'guessed', 'case 5')"
    )
}

fn event_spawn(event: i32, group: &str, action: &str, from: &str, to: &str) -> String {
    format!(
        "INSERT INTO content.event_spawn (event_id, spawn_group_code, action, stage_from, stage_to, despawn_on_end, row_status, row_basis) \
         VALUES ({event}, '{group}', '{action}', {from}, {to}, true, 'guessed', 'case 5')"
    )
}

async fn stages_and_event_spawns_refuse_what_the_documents_forbid(pool: &PgPool) {
    // case 5: Kaleb, clear (score 35), arena (script), final boss (kill_all)
    expect(pool, &stage(-102, 1, "score", "35", "NULL"), None).await;
    expect(pool, &stage(-102, 2, "script", "NULL", "NULL"), None).await;
    expect(pool, &stage(-102, 3, "kill_all", "NULL", "NULL"), None).await;
    expect(pool, &stage(-102, 4, "time", "NULL", "600"), None).await;
    for (rule, value, seconds) in [
        ("time", "NULL", "NULL"),
        ("time", "NULL", "0"),
        ("score", "NULL", "NULL"),
        ("score", "0", "NULL"),
        ("random", "NULL", "NULL"),
    ] {
        expect(pool, &stage(-102, 9, rule, value, seconds), Some(CHECK)).await;
    }
    expect(
        pool,
        &stage(-999, 1, "manual", "NULL", "NULL"),
        Some(FOREIGN_KEY),
    )
    .await;

    for (code, level) in [
        ("L_KalebDungeon/level", KALEB),
        ("L_KalebDungeon/arena", KALEB),
        ("L_KalebDungeon/final", KALEB),
        ("L_Isle/time_boss_09", ISLE),
    ] {
        expect(pool, &group(code, level, "NULL"), None).await;
    }
    expect(
        pool,
        &event_spawn(-102, "L_KalebDungeon/level", "add", "NULL", "NULL"),
        None,
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "L_KalebDungeon/arena", "add", "2", "2"),
        None,
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "L_KalebDungeon/final", "add", "3", "3"),
        None,
    )
    .await;
    expect(
        pool,
        &event_spawn(-1, "L_Isle/time_boss_09", "suppress", "NULL", "NULL"),
        None,
    )
    .await;
    // the stages must exist in the same event (the time boss has none); in order; known actions and groups
    expect(
        pool,
        &event_spawn(-1, "L_KalebDungeon/arena", "add", "2", "NULL"),
        Some(FOREIGN_KEY),
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "L_Isle/time_boss_09", "add", "NULL", "9"),
        Some(FOREIGN_KEY),
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "L_Isle/time_boss_09", "add", "3", "2"),
        Some(CHECK),
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "L_Isle/time_boss_09", "remove", "NULL", "NULL"),
        Some(CHECK),
    )
    .await;
    expect(
        pool,
        &event_spawn(-102, "no_such_group", "add", "NULL", "NULL"),
        Some(FOREIGN_KEY),
    )
    .await;
    // a stage, an event or a group in use cannot be deleted
    expect(
        pool,
        "DELETE FROM content.event_stage WHERE event_id = -102 AND stage_number = 2",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        "DELETE FROM content.event_definition WHERE event_id = -1",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        "DELETE FROM content.spawn_group WHERE spawn_group_code = 'L_KalebDungeon/final'",
        Some(RESTRICT),
    )
    .await;
}

#[tokio::test]
async fn the_event_tables_refuse_what_the_documents_forbid() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    definitions_refuse_impossible_values(pool).await;
    schedules_refuse_impossible_combinations(pool).await;
    stages_and_event_spawns_refuse_what_the_documents_forbid(pool).await;
    // events and schedules name only zones of 14f content.zone_definition (content 0011, P64); zone 21 is
    // none, and a zone an event names cannot be deleted
    let zones = [
        (
            definition(-106, "nowhere", &[("zone_id", "21")]),
            "event_definition_zone_id_fkey",
        ),
        (
            schedule(
                -1,
                99,
                "daily",
                &[("start_minute_of_day", "0"), ("zone_id", "21")],
            ),
            "event_schedule_zone_id_fkey",
        ),
        (
            // 16000, the old number of L_SoloDungeon, holds no level since K316 (content 0550)
            "UPDATE content.event_definition SET zone_id = 16000 WHERE event_id = -1".to_owned(),
            "",
        ),
        (
            "DELETE FROM content.zone_definition WHERE zone_id = 16000".to_owned(),
            "event_definition_zone_id_fkey",
        ),
    ];
    for (sql, constraint) in &zones {
        let expected = (!constraint.is_empty()).then_some(*constraint);
        assert_eq!(violated(pool, sql).await.as_deref(), expected, "{sql}");
    }
    // vacuum guard: the accepted example rows, the 5 bonus events of migration content/0360, the 7 New Year
    // events of content/0542 (with 2 schedules and 1 spawn) and the weekly hunting race of content/0544 (1
    // schedule; its prizes need imported items), the first Collection Race Plus of content/0910 (-104
    // `dorion_collection_race`, 1 schedule) and the Five Clan crystal of content/0912 (-105 `five_clan_crystal`, 1
    // schedule, K394)
    assert_eq!(
        count(pool, "content.event_definition").await,
        6 + 5 + 7 + 1 + 1 + 1
    );
    assert_eq!(
        count(pool, "content.event_schedule").await,
        9 + 2 + 1 + 1 + 1
    );
    assert_eq!(count(pool, "content.event_stage").await, 4);
    assert_eq!(count(pool, "content.event_spawn").await, 4 + 1 + 1);
}

/// A reward of event −101; `set` = `column = value` pairs over a win row without bracket.
fn reward(number: i32, set: &[(&str, &str)]) -> String {
    let columns: Vec<(&str, String)> = vec![
        ("event_id", "-101".to_owned()),
        ("reward_number", number.to_string()),
        ("result", "'win'".to_owned()),
        (
            "item_id",
            "(SELECT min(item_id) FROM content.item)".to_owned(),
        ),
        ("amount", "2".to_owned()),
        ("duration", "0".to_owned()),
        ("remaining_rental_time", "0".to_owned()),
        ("expiration_time", "0".to_owned()),
        ("flag", "0".to_owned()),
        ("is_enabled", "true".to_owned()),
        ("row_status", "'verified'".to_owned()),
        ("row_basis", "'placed room EventRoom_Bp'".to_owned()),
    ];
    insert("content.event_completion_reward", columns, set)
}

#[tokio::test]
async fn completion_rewards_are_exactly_one_kind_and_refuse_impossible_brackets() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    // the rewards refer to content.item (14b), imported from the real snapshot
    let (_dir, options) = referred_options(&["item"]);
    run_import(pool, &options).await.unwrap();
    assert!(count(pool, "content.item").await > 0);
    expect(pool, &definition(-101, "blood_valley", &[]), None).await;

    let place = [
        ("result", "'any'"),
        ("minimum_rank", "1"),
        ("maximum_rank", "1"),
    ];
    let pool_row = [("result", "'any'"), ("drop_rate", "2000")];
    // result rows (plain, by group and difficulty, by gear score with an open upper bound), a placement
    // row (rank 1, and a range 4..7) and a pool row: each one kind
    expect(pool, &reward(1, &[]), None).await;
    expect(
        pool,
        &reward(2, &[("gift_group", "1"), ("difficulty", "0")]),
        None,
    )
    .await;
    expect(
        pool,
        &reward(
            3,
            &[
                ("result", "'lose'"),
                ("minimum_gear_score", "7001"),
                ("rune_details", "'{\"slots\": []}'"),
            ],
        ),
        None,
    )
    .await;
    expect(pool, &reward(4, &place), None).await;
    expect(
        pool,
        &reward(
            5,
            &[
                ("result", "'any'"),
                ("minimum_rank", "4"),
                ("maximum_rank", "7"),
            ],
        ),
        None,
    )
    .await;
    expect(pool, &reward(6, &pool_row), None).await;
    let refused: Vec<Vec<(&str, &str)>> = vec![
        // no kind, two kinds
        vec![("result", "'any'")],
        vec![("drop_rate", "2000")],
        vec![("minimum_rank", "1"), ("maximum_rank", "1")],
        vec![
            ("result", "'any'"),
            ("minimum_rank", "1"),
            ("maximum_rank", "1"),
            ("drop_rate", "2000"),
        ],
        // ranks: both or neither, from 1, in order
        vec![("result", "'any'"), ("minimum_rank", "1")],
        vec![
            ("result", "'any'"),
            ("minimum_rank", "0"),
            ("maximum_rank", "1"),
        ],
        vec![
            ("result", "'any'"),
            ("minimum_rank", "3"),
            ("maximum_rank", "2"),
        ],
        // brackets only on result rows; group 1..5; gear scores in order
        vec![("gift_group", "6")],
        vec![("gift_group", "0")],
        vec![
            ("result", "'any'"),
            ("minimum_rank", "1"),
            ("maximum_rank", "1"),
            ("gift_group", "1"),
        ],
        vec![
            ("result", "'any'"),
            ("drop_rate", "2000"),
            ("difficulty", "1"),
        ],
        vec![
            ("result", "'any'"),
            ("drop_rate", "2000"),
            ("maximum_gear_score", "100"),
        ],
        vec![("minimum_gear_score", "200"), ("maximum_gear_score", "100")],
        // amounts and weights
        vec![("amount", "0")],
        vec![("result", "'any'"), ("drop_rate", "-1")],
        // result words and row status
        vec![("result", "'tie'")],
        vec![("row_status", "'unknown'")],
    ];
    // vacuum guard: every refusal case of the list runs
    assert_eq!(refused.len(), 17);
    for set in &refused {
        expect(pool, &reward(9, set), Some(CHECK)).await;
    }
    expect(pool, &reward(1, &[]), Some(UNIQUE)).await;
    expect(pool, &reward(9, &[("item_id", "-1")]), Some(FOREIGN_KEY)).await;
    expect(pool, &reward(9, &[("event_id", "-999")]), Some(FOREIGN_KEY)).await;
    // an item or an event that grants a reward cannot be deleted
    expect(
        pool,
        "DELETE FROM content.item WHERE item_id = (SELECT min(item_id) FROM content.item)",
        Some(RESTRICT),
    )
    .await;
    expect(
        pool,
        "DELETE FROM content.event_definition WHERE event_id = -101",
        Some(RESTRICT),
    )
    .await;
    assert_eq!(count(pool, "content.event_completion_reward").await, 6);
}
