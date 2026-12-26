//! NPC stats, spawns, AI profiles, magic, the mechanic settings, the class and bonus tables and the
//! area skill rule (Phase 3 Task 14) against a migrated test database with hand-written rows, and
//! the approved `npc_stat` rows of the Phase 3 monsters (Task 35, K161, content 0035).
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::time::Duration;

use ro_content::{
    AiProfile, BoxMode, CastRange, CharacterClass, ClassVerdict, CmKey, ContentError, CountKey,
    DamageReaction, DropLevelLimit, EffectSlot, EntryDrop, EnumBehaviorType, EnumIdleType,
    EnumScanType, EventSettingKey, EventSettings, MagicEffect, MagicId, MagicTriggerId,
    MechanicKey, MechanicProblem, MsKey, NpcStat, PercentKey, RawAiDelay, RawAiSpeed, RawCastTime,
    SkillPointCategory, SkillRuleList, SpawnReportLine, SpawnerClass, TagTrigerGroup, ValueStatus,
    load_content,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_util::{Exp, Gold, ItemId, NpcId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-04";
/// A level with a `content.zone_map` row of zone 7000 (seeded by the migrations).
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
const LEVEL_GROUP: &str = "L_Dorion/level";
const EVENT_GROUP: &str = "L_Dorion/time_boss_09";

/// A database with the build row and the migrations' seeds, without the monster rows of content
/// 0035 … 0037, 0111, 0175 and 0177, the Death Valley group (K161, K162, K219; [`phase3_rows`]) and the points of the
/// event NPCs (0240): these tests
/// write their own `npc_stat` rows, some with the same monster numbers, and their own spawn groups.
async fn empty() -> TestDb {
    let db = TestDb::pooled().await;
    let ids = phase3_rows::PHASE3_MONSTERS
        .iter()
        .chain(phase3_rows::DEATH_VALLEY_MONSTERS.iter())
        .chain(phase3_rows::PHASE5_MONSTERS.iter())
        .chain(phase3_rows::BUILD_17_MONSTERS.iter())
        .chain(phase3_rows::CHRISTMAS_MONSTERS.iter())
        .map(i32::to_string)
        .collect::<Vec<_>>()
        .join(", ");
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); \
             DELETE FROM content.npc_stat_value_status WHERE npc_id IN ({ids}); \
             DELETE FROM content.npc_stat WHERE npc_id IN ({ids}); \
             DELETE FROM content.spawn_point_entry; \
             DELETE FROM content.spawn_point; \
             DELETE FROM content.zone_spawn_group \
             WHERE spawn_group_code IN ('L_IsleOfConquest_Revize/level', 'L_IsleOfConquest_Revize/skill_book', 'L_Dorion/event_npc'); \
             DELETE FROM content.spawn_group \
             WHERE spawn_group_code IN ('L_IsleOfConquest_Revize/level', 'L_IsleOfConquest_Revize/skill_book', 'L_Dorion/event_npc'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    db
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Inserts one row into `content.<table>`: every NOT NULL column that `set` does not name gets 0, ''
/// or false; `set` holds `(column, SQL literal)` and may name nullable columns too.
async fn insert(pool: &PgPool, table: &str, set: &[(&str, &str)]) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'content' AND table_name = $1 AND is_nullable = 'NO' \
         AND column_default IS NULL ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!columns.is_empty(), "no table content.{table}");
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (name, data_type) in &columns {
        names.push(name.clone());
        values.push(match set.iter().find(|(n, _)| n == name) {
            Some((_, literal)) => (*literal).to_owned(),
            None if data_type == "text" => "''".to_owned(),
            None if data_type == "boolean" => "false".to_owned(),
            None if data_type == "jsonb" => "'{}'".to_owned(),
            None if data_type.starts_with("timestamp") => "now()".to_owned(),
            None => "0".to_owned(),
        });
    }
    for (name, literal) in set {
        if !names.iter().any(|n| n == name) {
            names.push((*name).to_owned());
            values.push((*literal).to_owned());
        }
    }
    exec(
        pool,
        &format!(
            "INSERT INTO content.{table} ({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        ),
    )
    .await;
}

/// An `npc_stat` row with `values` (column, SQL literal, status); every value gets its status row.
async fn npc_stat(pool: &PgPool, npc_id: i32, values: &[(&str, &str, &str)]) {
    let id = npc_id.to_string();
    let mut set = vec![("npc_id", id.as_str())];
    set.extend(values.iter().map(|(c, v, _)| (*c, *v)));
    insert(pool, "npc_stat", &set).await;
    for (column, _, status) in values {
        exec(
            pool,
            &format!(
                "INSERT INTO content.npc_stat_value_status VALUES \
                 ({npc_id}, '{column}', '{status}', 'test', now())"
            ),
        )
        .await;
    }
}

/// A monster that can fight: level, maximum HP, damage and defense, all guessed.
async fn combat_ready(pool: &PgPool, npc_id: i32) {
    npc_stat(
        pool,
        npc_id,
        &[
            ("level", "10", "guessed"),
            ("maximum_health", "500", "guessed"),
            ("damage", "40", "guessed"),
            ("defense", "20", "guessed"),
        ],
    )
    .await;
}

async fn template(pool: &PgPool, npc_id: i32, set: &[(&str, &str)]) {
    let id = npc_id.to_string();
    let mut all = vec![("npc_id", id.as_str()), ("name", "'Monster'")];
    all.extend_from_slice(set);
    insert(pool, "npc_template", &all).await;
}

async fn group(pool: &PgPool, code: &str, enabled: bool, level_group: bool) {
    insert(
        pool,
        "spawn_group",
        &[
            ("spawn_group_code", &format!("'{code}'")),
            ("level_path", &format!("'{DORION}'")),
            ("is_enabled", if enabled { "true" } else { "false" }),
            ("row_status", "'guessed'"),
            ("row_basis", "'test'"),
        ],
    )
    .await;
    if level_group {
        insert(
            pool,
            "zone_spawn_group",
            &[
                ("zone_id", "7000"),
                ("spawn_group_code", &format!("'{code}'")),
                ("level_path", &format!("'{DORION}'")),
                ("row_status", "'guessed'"),
                ("row_basis", "'test'"),
            ],
        )
        .await;
    }
}

async fn point(pool: &PgPool, name: &str, group: &str, class: &str, extra: &[(&str, &str)]) {
    let mut set = vec![
        ("level_path", format!("'{DORION}'")),
        ("slot_object_name", format!("'{name}'")),
        ("spawn_group_code", format!("'{group}'")),
        ("spawner_class", format!("'{class}'")),
        ("position_x", "-203618.72".to_owned()),
        ("position_y", "-42829.4".to_owned()),
        ("position_z", "-1305.8417".to_owned()),
        ("radius", "200".to_owned()),
        ("row_status", "'verified'".to_owned()),
        ("row_basis", "'test'".to_owned()),
    ];
    for (column, value) in extra {
        set.retain(|(c, _)| c != column);
        set.push((column, (*value).to_owned()));
    }
    let set: Vec<(&str, &str)> = set.iter().map(|(c, v)| (*c, v.as_str())).collect();
    insert(pool, "spawn_point", &set).await;
}

/// An entry of `point`: (npc, count, RegTime, MaxRegTime, DisappearTime); `None` times are NULL.
async fn entry(pool: &PgPool, point: &str, number: i16, npc: i32, times: Option<(f32, f32, f32)>) {
    let (respawn, maximum, corpse) = match times {
        Some((a, b, c)) => (a.to_string(), b.to_string(), c.to_string()),
        None => ("NULL".to_owned(), "NULL".to_owned(), "NULL".to_owned()),
    };
    exec(
        pool,
        &format!(
            "INSERT INTO content.spawn_point_entry (level_path, slot_object_name, entry_number, \
             npc_id, count, respawn_time_seconds, maximum_respawn_time_seconds, \
             disappear_time_seconds, row_status, row_basis) VALUES ('{DORION}', '{point}', {number}, \
             {npc}, 1, {respawn}, {maximum}, {corpse}, 'guessed', 'test')"
        ),
    )
    .await;
}

/// The `npc_ai_setting` row and the ten behaviour rows of `npc`, with `triggers` (configuration,
/// list, index, actor tag, to, distance, scan type, message tag).
#[allow(clippy::type_complexity, reason = "test rows")]
async fn ai_rows(
    pool: &PgPool,
    npc: i32,
    setting: &[(&str, &str)],
    triggers: &[(&str, &str, i16, &str, i16, &str, &str, &str)],
) {
    let row = format!("'{npc}'");
    let id = npc.to_string();
    let mut set = vec![("row_name", row.as_str()), ("npc_id", id.as_str())];
    set.extend_from_slice(setting);
    insert(pool, "npc_ai_setting", &set).await;
    for (configuration, speed) in [
        ("IdleSetting.IdleBehaviorConfig", "300"),
        ("AttackSetting.Melee.AttackMeleeBehaviorConfig", "700"),
        ("AttackSetting.Ranged.AttackRangedBehaviorConfig", "600"),
        ("FleeSetting.FleeBehaviorConfig", "650"),
        ("FollowSetting.FollowBehaviorConfig", "600"),
        ("PatrolSetting.PatrolBehaviorConfig", "600"),
        ("SeekSetting.SeekBehaviorConfig", "600"),
        ("DefendSetting.DefendBehaviorConfig", "600"),
        ("HitSetting.HitBehaviorConfig", "600"),
        ("Investigate.InvestigateBehaviorConfig", "600"),
    ] {
        insert(
            pool,
            "npc_ai_behavior",
            &[
                ("row_name", row.as_str()),
                ("npc_id", id.as_str()),
                ("behavior_configuration", &format!("'{configuration}'")),
                ("movement_speed", speed),
            ],
        )
        .await;
    }
    for (configuration, list, index, tag, to, distance, scan, message) in triggers {
        exec(
            pool,
            &format!(
                "INSERT INTO content.npc_ai_trigger VALUES ({row}, {npc}, '{configuration}', \
                 '{list}', {index}, {tag}, {to}, {distance}, {los}, {scan}, {message})",
                los = if *list == "MessageTriggers" {
                    "NULL"
                } else {
                    "false"
                },
            ),
        )
        .await;
    }
}

const IDLE: &str = "IdleSetting.IdleBehaviorConfig";

const MELEE: &str = "AttackSetting.Melee.AttackMeleeBehaviorConfig";

const RANGED: &str = "AttackSetting.Ranged.AttackRangedBehaviorConfig";

const WITHIN: &str = "WithinDistanceTriggers";

const BEYOND: &str = "BeyondDistanceTriggers";

const MESSAGE: &str = "MessageTriggers";

/// The settings of the Beast 40021 (npcst §1.3).
const BEAST: [(&str, &str); 9] = [
    ("attack_melee_distance", "500"),
    ("attack_ranged_distance", "1000"),
    ("flee_distance", "1000"),
    ("idle_maximum_slot_distance", "7000"),
    ("idle_type", "1"),
    ("idle_maximum_random_location_distance", "1500"),
    ("idle_random_location_delay", "5"),
    ("targets_consideration_radius", "3500"),
    ("idle_group_radius", "2000"),
];

async fn magic(pool: &PgPool, magic_id: i32, set: &[(&str, &str)]) {
    let id = magic_id.to_string();
    let mut all = vec![("magic_id", id.as_str()), ("target_type", "1")];
    for (column, value) in set {
        all.retain(|(c, _)| c != column);
        all.push((column, value));
    }
    insert(pool, "magic", &all).await;
}

mod ai;
mod edits;
mod magic;
mod mechanic;
mod npc_stat;
mod phase3_rows;
mod spawn;
mod spawn_channels;
mod tables;
