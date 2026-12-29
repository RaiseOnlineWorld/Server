//! Group 14g (pak DataTables), plan Task 14 Steps 4-7 (`docs/data/tables/*.md` of the group, approved
//! 2026-12-07: K65, K66, K67, K69): the 23 imported tables against the real snapshot of build 2026-12-04
//! (parity, one sample row per table column by column, documented values, enums, checked references,
//! dropped list), and the operator and game tables without rows. `content.item` (14b), `content.magic`
//! (14c) and the registry `content.quest_map` (14d) come along: the group refers to them. The read-only
//! checks share ONE import (`common/shared.rs`); the migration and constraint tests keep their own
//! databases (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation,
    reason = "test helpers; floats are compared at the stored width"
)]

mod common;
#[path = "group_14g/schema.rs"]
mod schema;
#[path = "group_14g/source.rs"]
mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_db::PgPool;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use serde_json::Value;
use source::Origin;
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The mappings of the group, in approval order.
const GROUP: [&str; 32] = [
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "mount",
    "teleport_gate",
    "skill_tree_page",
    "skill_tree_page_skill",
    "skill_actor",
    "trigger_skill_pool",
    "trigger_skill_pool_skill",
    "magic_flying_effect",
    "awake_level",
    "awake_level_required_item",
    "awake_level_bonus",
    "dungeon",
    "dungeon_difficulty",
    "dungeon_feature",
    "dungeon_displayed_drop",
    "dungeon_quest",
    "event_calendar",
    "event_calendar_reward",
    "event_default_skill",
    "collection_race",
    "character_event_reward",
    "collection_race_scenario",
    "collection_race_run",
    "character_collection_race",
    "character_collection_race_kill_counter",
    "character_collection_race_gather_counter",
    "character_collection_race_fish_counter",
    "event_calendar_reward_server_setting",
    // approved later (Phase 2 Task 38, G-P2-21)
    "morph_random_limit",
];

/// The imported tables of the group and their rows (table documents, field "Rows").
const IMPORTED: [(&str, i64); 23] = [
    ("content.awake_level", 30),
    ("content.awake_level_bonus", 206),
    ("content.awake_level_required_item", 160),
    ("content.dungeon", 9),
    ("content.dungeon_difficulty", 38),
    ("content.dungeon_displayed_drop", 1101),
    ("content.dungeon_feature", 48),
    ("content.dungeon_quest", 10),
    ("content.event_calendar", 21),
    ("content.event_calendar_reward", 51),
    ("content.event_default_skill", 9),
    ("content.magic_flying_effect", 56),
    ("content.morph_random_limit", 424),
    ("content.morph_slider_limit", 224),
    // DT_MountInfoDB of build 2026-12-23: one row more than 12-04
    ("content.mount", 49),
    ("content.race_appearance_option", 632),
    ("content.race_tattoo_option", 162),
    ("content.skill_actor", 30),
    ("content.skill_tree_page", 200),
    ("content.skill_tree_page_skill", 1716),
    ("content.teleport_gate", 25),
    ("content.trigger_skill_pool", 13),
    ("content.trigger_skill_pool_skill", 36),
];

/// Imported with the group because it refers to them (groups 14b, 14c); the registry `quest_map`
/// (14d) is written by its step for the `id_map` column of `dungeon_quest`.
const REFERRED: [(&str, &str, i64); 2] = [
    // the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
    ("item", "content.item", 27711),
    // MAGIC of build 2026-12-23: 3 rows more than 12-04
    ("magic", "content.magic", 1894),
];
const REGISTRY: [&str; 2] = ["quest_map", "quest_map_former_path"];

/// The tables without rows: operator and game tables.
const EMPTY: [&str; 8] = [
    // its DataTable is gone from the client since 17.0.0
    "content.collection_race",
    "content.event_calendar_reward_server_setting",
    "game.character_event_reward",
    "game.collection_race_run",
    "game.character_collection_race",
    "game.character_collection_race_kill_counter",
    "game.character_collection_race_gather_counter",
    "game.character_collection_race_fish_counter",
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn snapshot() -> PathBuf {
    repository().join("data/builds").join(BUILD)
}

/// The mapping `docs/data/mapping/<name>.toml`.
fn mapping(name: &str) -> Mapping {
    let text =
        fs::read_to_string(repository().join(format!("docs/data/mapping/{name}.toml"))).unwrap();
    parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

/// The group's mappings, the two it refers to and the quest registry, in a directory of their own
/// (the full directory holds mappings whose tables and extractors do not exist yet).
fn group_options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    let names = GROUP
        .iter()
        .chain(REFERRED.iter().map(|(name, _, _)| name))
        .chain(REGISTRY.iter());
    for name in names {
        let file = format!("{name}.toml");
        fs::copy(
            repository().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(BUILD),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    (dir, options)
}

async fn row_json(pool: &PgPool, table: &str, condition: &str) -> serde_json::Map<String, Value> {
    let row: String = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT row_to_json(t)::text FROM {table} t WHERE {condition}"
    )))
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{table} {condition}: {e}"));
    match serde_json::from_str(&row).unwrap() {
        Value::Object(row) => row,
        other => panic!("{other}"),
    }
}

// --- parity -----------------------------------------------------------------------------------------

async fn the_group_imports_from_the_real_snapshot_with_parity(group: &ImportedGroup) {
    let expected: BTreeMap<String, i64> = IMPORTED
        .iter()
        .map(|(t, rows)| ((*t).to_owned(), *rows))
        .chain(REFERRED.iter().map(|(_, t, rows)| ((*t).to_owned(), *rows)))
        .collect();
    let imported: BTreeMap<String, i64> = group
        .import
        .tables
        .iter()
        .map(|t| {
            assert_eq!(
                (t.source_rows, t.diff, t.collapsed_rows),
                (t.db_rows, 0, 0),
                "{}",
                t.table
            );
            (t.table.clone(), t.db_rows)
        })
        .collect();
    assert_eq!(imported, expected);

    let parity = &group.parity;
    assert!(parity.complete && parity.is_parity(), "{parity}");
    let compared: BTreeMap<String, (i64, i64, i64, i64, i64)> = parity
        .tables
        .iter()
        .map(|t| {
            (
                t.table.clone(),
                (t.db_rows, t.diff, t.missing, t.extra, t.changed),
            )
        })
        .collect();
    let expected: BTreeMap<String, (i64, i64, i64, i64, i64)> = expected
        .iter()
        .map(|(t, rows)| (t.clone(), (*rows, 0, 0, 0, 0)))
        .collect();
    assert_eq!(compared, expected);
    for table in EMPTY {
        assert_eq!(count(group.db.pool(), table).await, 0, "{table}");
    }
    // content 0910 seeds the first Collection Race Plus scenario, "Dorion Hunt" (K391 (1))
    assert_eq!(
        count(group.db.pool(), "content.collection_race_scenario").await,
        1
    );
}

// --- sample rows ------------------------------------------------------------------------------------

const DT: &str = "/Game/MMO/DataTables";

/// One sample per imported table (table documents, section 6): table, key condition, origin.
fn samples() -> Vec<(&'static str, &'static str, Origin<'static>)> {
    let o =
        |table: &'static str, row: &'static str, element: Option<(&'static str, usize)>| Origin {
            table: Box::leak(format!("{DT}/{table}").into_boxed_str()),
            row,
            element,
        };
    let skin = "SkinSystem/CharacterSkins/DT_CharacterSkinMaterial";
    let awake = "Gameplay/DT_PlayerAwakening";
    let dungeon = "Dungeon/DT_DungeonInfoDB";
    let calendar = "Event/DT_EventCalender";
    vec![
        (
            "race_appearance_option",
            "race = 0 AND option_list = 'Skin_Color' AND position = 0",
            o(skin, "0", Some(("Skin_Color", 0))),
        ),
        (
            "race_appearance_option",
            "race = 4 AND option_list = 'Hair_Mesh' AND position = 2",
            o(skin, "4", Some(("Hair_Mesh", 2))),
        ),
        (
            "race_tattoo_option",
            "race = 0 AND position = 10",
            o(
                "Character/DT_TattooImageInfoDB",
                "0",
                Some(("TattooInfos", 10)),
            ),
        ),
        (
            "morph_slider_limit",
            "morph_table = 'DT_MorphSliderGroupDB_00' AND morph_key = 'Abdomen_Depth'",
            o("Character/DT_MorphSliderGroupDB_00", "Abdomen_Depth", None),
        ),
        (
            "morph_random_limit",
            "morph_table = 'DT_Male_RandomMorphSliderBaseDB' AND morph_key = 'Body_Tone'",
            o(
                "Character/DT_Male_RandomMorphSliderBaseDB",
                "Body_Tone",
                None,
            ),
        ),
        (
            "mount",
            "item_id = 800450010",
            o("Mount/DT_MountInfoDB", "800450010", None),
        ),
        (
            "teleport_gate",
            "gate_name = 'Dorion'",
            o("Zone/DT_TeleportGateInfoDB", "Dorion", None),
        ),
        (
            "skill_tree_page",
            "skill_page_id = 2105",
            o("Skill/DT_SkillTreeInfoDB", "2105", None),
        ),
        (
            "skill_tree_page_skill",
            "skill_page_id = 2105 AND position = 0",
            o("Skill/DT_SkillTreeInfoDB", "2105", Some(("SkillId", 0))),
        ),
        (
            "skill_actor",
            "action_id = 300500",
            o("Skill/DT_SkillActorInfo", "300500", None),
        ),
        (
            "trigger_skill_pool",
            "trigger_pool_id = 9",
            o("Skill/DT_TriggerSkillPoolWithItem", "9", None),
        ),
        (
            "trigger_skill_pool_skill",
            "trigger_pool_id = 9 AND position = 0",
            o(
                "Skill/DT_TriggerSkillPoolWithItem",
                "9",
                Some(("TriggerPool.TriggerSkillData", 0)),
            ),
        ),
        (
            "magic_flying_effect",
            "flying_effect_id = 1",
            o("VFX/DT_FlyVFXInfoDB", "1", None),
        ),
        ("awake_level", "awake_level = 1", o(awake, "Awake_I", None)),
        (
            "awake_level_required_item",
            "awake_level = 1 AND position = 0",
            o(
                awake,
                "Awake_I",
                Some(("CharacterAwakeData.RequiredItemList", 0)),
            ),
        ),
        (
            "awake_level_bonus",
            "awake_level = 1 AND bonus_list = 'CharacterAwakeData.BonusData' AND position = 0",
            o(awake, "Awake_I", Some(("CharacterAwakeData.BonusData", 0))),
        ),
        ("dungeon", "zone_id = 15000", o(dungeon, "1", None)),
        (
            "dungeon_difficulty",
            "zone_id = 15000 AND difficulty = 0",
            o(dungeon, "1", Some(("LevelDungeon", 0))),
        ),
        (
            "dungeon_feature",
            "zone_id = 15000 AND feature_list = 'HardDungeonFeatures' AND position = 0",
            o(dungeon, "1", Some(("HardDungeonFeatures", 0))),
        ),
        (
            "dungeon_displayed_drop",
            "zone_id = 15000 AND grade_list = 'DungeonDropItems_Grade1' AND position = 0",
            o(dungeon, "1", Some(("DungeonDropItems_Grade1", 0))),
        ),
        (
            "dungeon_quest",
            "zone_id = 15000 AND position = 0",
            o(dungeon, "1", Some(("DungeonQuest", 0))),
        ),
        (
            "event_calendar",
            "event_key = 'CrystalFortressWar'",
            o(calendar, "CrystalFortressWar", None),
        ),
        (
            "event_calendar_reward",
            "event_key = 'CrystalFortressWar' AND reward_list = 'RewardWinner.GiftInfo' AND position = 0",
            o(
                calendar,
                "CrystalFortressWar",
                Some(("RewardWinner.GiftInfo", 0)),
            ),
        ),
        (
            "event_default_skill",
            "level_name = 'L_MountRace' AND position = 0",
            o(
                "Event/DT_EventDefaultSkills",
                "L_MountRace",
                Some(("SkillId", 0)),
            ),
        ),
    ]
}

async fn a_sample_row_of_every_table_equals_its_source_column_by_column(group: &ImportedGroup) {
    let pool = group.db.pool();
    let tables = source::tables(&snapshot());
    let members = source::catalog_members(&repository().join("catalog/enums"));
    let quest_ids: BTreeMap<String, i64> = texts(
        pool,
        "SELECT quest_path || ' ' || quest_id FROM content.quest_map",
    )
    .await
    .iter()
    .map(|line| {
        let (path, id) = line.rsplit_once(' ').unwrap();
        (path.to_owned(), id.parse().unwrap())
    })
    .collect();
    let mut compared = 0;
    let mut covered = BTreeSet::new();
    for (table, condition, origin) in samples() {
        let mapping = mapping(table);
        let expected = source::expected_row(&mapping, &tables, &origin, &members, &quest_ids);
        let stored = row_json(pool, &mapping.target.to_string(), condition).await;
        for column in &mapping.columns {
            let (e, s) = (&expected[&column.target], &stored[&column.target]);
            assert!(
                source::same(column.ty, e, s),
                "{table}.{}: expected {e}, stored {s}",
                column.target
            );
            compared += 1;
        }
        covered.insert(table);
    }
    assert_eq!(covered.len(), IMPORTED.len());
    // vacuum guard: every column of the 25 sample rows (race_appearance_option twice)
    // content.collection_race is no longer imported (client 17.0.0 has no such table): its five
    // columns are not compared any more.
    assert_eq!(compared, 134);
}

async fn the_sample_rows_hold_the_documented_values(group: &ImportedGroup) {
    let pool = group.db.pool();
    let cases = [
        (
            "SELECT concat_ws(' ', color_red, color_green, color_blue, color_alpha, (asset_path IS NULL)::text) \
             FROM content.race_appearance_option WHERE race = 0 AND option_list = 'Skin_Color' AND position = 0",
            "0.590619 0.590619 0.590619 1 true",
        ),
        (
            "SELECT string_agg(race::text, ' ' ORDER BY race) FROM content.race_tattoo_option WHERE position = 10",
            "0 14",
        ),
        (
            "SELECT concat_ws(' ', morph_index, minimum_value, maximum_value) FROM content.morph_slider_limit \
             WHERE morph_table = 'DT_MorphSliderGroupDB_00' AND morph_key = 'Abdomen_Depth'",
            "0 -0.1 0.6",
        ),
        (
            "SELECT concat_ws(' ', minimum_value, maximum_value, default_value) FROM content.morph_random_limit \
             WHERE morph_table = 'DT_Male_RandomMorphSliderBaseDB' AND morph_key = 'Body_Tone'",
            "-1 1 0",
        ),
        (
            "SELECT speed::text FROM content.mount WHERE item_id = 800450010",
            "900",
        ),
        (
            "SELECT concat_ws(' ', minimum_level, maximum_level, zone_id, teleport_cost) FROM content.teleport_gate \
             WHERE gate_name = 'Dorion'",
            "1 85 7000 10000",
        ),
        (
            "SELECT concat_ws(' ', page_number, page_name) FROM content.skill_tree_page WHERE skill_page_id = 2105",
            "2105 Fire",
        ),
        (
            "SELECT page_number::text FROM content.skill_tree_page WHERE skill_page_id = 2120",
            "212",
        ),
        (
            "SELECT actor_name FROM content.skill_actor WHERE action_id = 300500",
            "Curse X",
        ),
        (
            "SELECT description FROM content.trigger_skill_pool WHERE trigger_pool_id = 9",
            "3lüsetwillpower",
        ),
        (
            "SELECT concat_ws(' ', magic_id, trigger_rate) FROM content.trigger_skill_pool_skill \
             WHERE trigger_pool_id = 9 AND position = 0",
            "30028713 3333",
        ),
        (
            "SELECT string_agg(trigger_pool_id || ':' || total, ' ' ORDER BY trigger_pool_id) FROM \
             (SELECT trigger_pool_id, sum(trigger_rate) AS total FROM content.trigger_skill_pool_skill GROUP BY 1) t \
             WHERE total <> 10000",
            "",
        ),
        (
            "SELECT concat_ws(' ', skill_name, velocity_x, velocity_y, velocity_z, life, fly_sleep) \
             FROM content.magic_flying_effect WHERE flying_effect_id = 1",
            "FireBall 3300 0 0 20 0",
        ),
        (
            "SELECT concat_ws(' ', need_maximum_experience, is_active::text, awake_key) FROM content.awake_level WHERE awake_level = 1",
            "8865804244 true Awake_I",
        ),
        (
            "SELECT string_agg(awake_level::text, ' ' ORDER BY awake_level) FROM content.awake_level WHERE is_active",
            "1 2 3 4 5 6 7 8 9 10",
        ),
        (
            "SELECT concat_ws(' ', item_id, amount) FROM content.awake_level_required_item WHERE awake_level = 1 AND position = 0",
            "900000000 50000000",
        ),
        (
            "SELECT concat_ws(' ', bonus_type, bonus_value) FROM content.awake_level_bonus \
             WHERE awake_level = 1 AND bonus_list = 'CharacterAwakeData.BonusData' AND position = 0",
            "10 10",
        ),
        (
            "SELECT concat_ws(' ', level_name, title, solo_maximum_players) FROM content.dungeon WHERE zone_id = 15000",
            "Bdv_MapV001 Land of Despair 1",
        ),
        (
            "SELECT level_range FROM content.dungeon_difficulty WHERE zone_id = 15000 AND difficulty = 0",
            "55-85",
        ),
        (
            "SELECT count(*)::text FROM content.dungeon_difficulty WHERE level_range !~ '^[0-9]+-[0-9]+$' AND level_range <> 'NOT ACTIVE'",
            "0",
        ),
        (
            "SELECT count(*)::text FROM content.dungeon_difficulty WHERE level_range = 'NOT ACTIVE'",
            "4",
        ),
        (
            "SELECT item_id::text FROM content.dungeon_displayed_drop \
             WHERE zone_id = 15000 AND grade_list = 'DungeonDropItems_Grade1' AND position = 0",
            "389044000",
        ),
        (
            "SELECT m.quest_path FROM content.dungeon_quest q JOIN content.quest_map m USING (quest_id) \
             WHERE zone_id = 15000 AND position = 0",
            "/Game/MMO/Quests/DorionQuest/Kesme/EarthWorm.EarthWorm",
        ),
        (
            "SELECT concat_ws(' ', event_day, event_hour || ':' || event_minute, need_level) FROM content.event_calendar \
             WHERE event_key = 'CrystalFortressWar'",
            "0 14:00 60-85",
        ),
        (
            "SELECT item_id::text FROM content.event_calendar_reward \
             WHERE event_key = 'CrystalFortressWar' AND reward_list = 'RewardWinner.GiftInfo' AND position = 0",
            "385053000",
        ),
        (
            "SELECT magic_id::text FROM content.event_default_skill WHERE level_name = 'L_MountRace' AND position = 0",
            "29960744",
        ),
    ];
    let mut differing = Vec::new();
    for (sql, expected) in cases {
        let found = texts(pool, &format!("SELECT coalesce(({sql}), '')")).await;
        if found != [expected] {
            differing.push(format!(
                "{sql}
  expected {expected:?}, found {found:?}"
            ));
        }
    }
    assert!(
        differing.is_empty(),
        "{}",
        differing.join(
            "
"
        )
    );
}

// --- values -----------------------------------------------------------------------------------------

async fn enum_columns_hold_only_values_of_their_catalog_enum(group: &ImportedGroup) {
    let members = source::catalog_members(&repository().join("catalog/enums"));
    let mut checked = Vec::new();
    for name in GROUP {
        let mapping = mapping(name);
        for column in &mapping.columns {
            let Some(enum_name) = &column.enum_name else {
                continue;
            };
            let values: BTreeSet<i64> = members
                .iter()
                .filter(|(member, _)| member.split("::").next() == Some(enum_name.as_str()))
                .map(|(_, value)| *value)
                .collect();
            assert!(!values.is_empty(), "enum {enum_name} is not in the catalog");
            let stored = texts(
                group.db.pool(),
                &format!(
                    "SELECT DISTINCT {}::text FROM {} WHERE {0} IS NOT NULL",
                    column.target, mapping.target
                ),
            )
            .await;
            if !stored.is_empty() {
                checked.push(format!("{}.{}", mapping.target, column.target));
            }
            for value in stored {
                assert!(
                    values.contains(&value.parse().unwrap()),
                    "{}.{} = {value} is not a member of {enum_name}",
                    mapping.target,
                    column.target
                );
            }
        }
    }
    checked.sort();
    // vacuum guard: the enum columns with rows
    assert_eq!(
        checked,
        [
            "content.awake_level_bonus.bonus_type",
            "content.dungeon_difficulty.difficulty",
            "content.morph_random_limit.morph_index",
            "content.morph_random_limit.morph_slider",
            "content.morph_slider_limit.morph_index",
            "content.morph_slider_limit.morph_slider",
            "content.race_appearance_option.race",
            "content.race_tattoo_option.race",
        ]
    );
}

async fn checked_references_reproduce_the_documented_counts(group: &ImportedGroup) {
    let ours = |table: &str| {
        GROUP
            .iter()
            .any(|g| table == format!("content.{g}") || table == format!("game.{g}"))
    };
    let counted: Vec<_> = group
        .parity
        .references
        .iter()
        .filter(|r| ours(&r.table))
        .collect();
    let pending: Vec<_> = group
        .parity
        .pending_references
        .iter()
        .filter(|r| ours(&r.table))
        .collect();
    let declared: usize = GROUP.iter().map(|n| mapping(n).references.len()).sum();
    // vacuum guard: the twelve references of the table documents
    assert_eq!(declared, 12);
    assert_eq!(counted.len() + pending.len(), declared);
    for reference in &counted {
        assert!(
            reference.expected.is_some() && reference.matches_expectation(),
            "{reference:?}"
        );
    }
    // the report orders references by table; sorted here so the test does not depend on that order
    let mut counts: Vec<(&str, i64)> = counted
        .iter()
        .map(|r| (r.table.as_str(), r.violations))
        .collect();
    counts.sort_unstable();
    assert_eq!(
        counts,
        [
            ("content.awake_level_required_item", 0),
            // 15500 (Dragon's Lair) has its zone row since K316 (content 0550)
            ("content.dungeon", 0),
            ("content.dungeon_displayed_drop", 0),
            ("content.event_calendar_reward", 0),
            // composite key of the reward; the operator table has no rows yet
            ("content.event_calendar_reward_server_setting", 0),
            ("content.event_default_skill", 0),
            ("content.mount", 0),
            ("content.skill_tree_page_skill", 430),
            ("content.teleport_gate", 0),
            ("content.trigger_skill_pool_skill", 0),
            // no character plays a collection race here, so no row is counted
            ("game.character_collection_race_gather_counter", 0),
            ("game.character_collection_race_kill_counter", 0),
        ]
    );
    let waiting: BTreeSet<(&str, &str)> = pending
        .iter()
        .flat_map(|p| p.missing.iter().map(|m| (p.table.as_str(), m.as_str())))
        .collect();
    // content.gathering_object (14i) exists, so no reference waits for a table
    assert!(waiting.is_empty(), "{waiting:?}");
    // the skills that no magic row has: the pages of the table document (428 distinct skills)
    let pages = texts(
        group.db.pool(),
        "SELECT count(DISTINCT s.magic_id)::text FROM content.skill_tree_page_skill s \
         LEFT JOIN content.magic m USING (magic_id) WHERE m.magic_id IS NULL",
    )
    .await;
    assert_eq!(pages, ["428"]);
}

async fn the_dropped_list_names_every_path_that_is_not_imported(group: &ImportedGroup) {
    let dropped: BTreeMap<(&str, &str), (&str, u64)> = group
        .parity
        .dropped
        .iter()
        .filter(|(_, d)| d.extractor == "pak_datatable")
        .map(|(table, d)| ((table.as_str(), d.path.as_str()), (d.reason, d.count)))
        .collect();
    let other = "another DataTable of the file; whole record, not parsed";
    // the 149 DataTables of build 2026-12-23 but the one read (12-04: 154, five removed)
    assert_eq!(dropped[&("content.teleport_gate", "$")], (other, 148));
    assert_eq!(
        dropped[&("content.teleport_gate", "exports[*].Rows.*.PlayerTown")],
        ("default in every row; checked", 25)
    );
    assert_eq!(
        dropped[&("content.teleport_gate", "exports[*].Rows.*.TeleportInfoTR")].1,
        25
    );
    assert_eq!(
        dropped[&(
            "content.race_appearance_option",
            "exports[*].Rows.*.Skin_Color[*].Hex"
        )],
        (
            "computed by the exporter (CUE4Parse) from R, G, B, not a member of the Rise struct LinearColor",
            200
        )
    );
    assert_eq!(
        dropped[&(
            "content.trigger_skill_pool",
            "exports[*].Rows.*.Description.Key"
        )]
            .1,
        13
    );
    // two DataTables in one block: 147 other records of the 149 (build 2026-12-23; 152 of 154 in 12-04)
    assert_eq!(dropped[&("content.morph_slider_limit", "$")], (other, 147));
}

async fn a_second_import_of_the_same_build_changes_nothing(group: &ImportedGroup) {
    let (_dir, options) = group_options();
    let again = run_import(group.db.pool(), &options).await.unwrap();
    for table in &again.tables {
        assert_eq!(
            (table.inserted, table.updated, table.deleted),
            (0, 0, 0),
            "{}",
            table.table
        );
    }
}

// --- the read-only checks, on one import --------------------------------------------------------------

#[tokio::test]
async fn read_only_checks_of_the_imported_group() {
    let (_dir, options) = group_options();
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        the_group_imports_from_the_real_snapshot_with_parity(&group),
    )
    .await;
    check(
        "sample rows",
        a_sample_row_of_every_table_equals_its_source_column_by_column(&group),
    )
    .await;
    check(
        "documented values",
        the_sample_rows_hold_the_documented_values(&group),
    )
    .await;
    check(
        "enum columns",
        enum_columns_hold_only_values_of_their_catalog_enum(&group),
    )
    .await;
    check(
        "checked references",
        checked_references_reproduce_the_documented_counts(&group),
    )
    .await;
    check(
        "dropped list",
        the_dropped_list_names_every_path_that_is_not_imported(&group),
    )
    .await;
    // last: it writes the import bookkeeping (no content changes)
    check(
        "re-import",
        a_second_import_of_the_same_build_changes_nothing(&group),
    )
    .await;
}
