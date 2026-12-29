//! Group 14i (professions: crafting, gathering, fishing, dismantling), plan Task 14 Steps 5-6
//! (`docs/data/tables/*.md` of the group, `docs/data/profession-sources.md`; approved 2026-12-07, K60,
//! K70). The tables of the data assets (extractor `pak_data_asset`), of the career level RAM table and
//! of the level actors (`level_actor`, the 14i parts) against the real snapshot of build 2026-12-04:
//! parity, one sample row per table column by column, documented values, native class defaults,
//! enums, checked references and the dropped list.
//! `content.item` (14b) is imported too: the recipe, dismantle, fish and rod tables have foreign keys
//! to it. The read-only checks share ONE import (`common/shared.rs`); the migration and constraint
//! tests keep their own databases (`RO_TEST_DB_URL` is mandatory).
//!
//! The two tables of the pak DataTables (`crafting_recipe_list`, `gathering_object`) come through 14g's
//! `pak_datatable`. The gathering nodes import since export v3 (task 14E-3: enum FName numbers).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14i/extractor.rs"]
mod extractor;
#[path = "group_14i/schema.rs"]
mod schema;
#[path = "group_14i/shared_pass.rs"]
mod shared_pass;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;
use std::time::Instant;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_db::PgPool;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use serde_json::{Map, Value, json};
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The mappings of the group, in approval order (`_approvals.md`, group 14i).
const GROUP: [&str; 25] = [
    "profession",
    "profession_level",
    "character_profession",
    "crafting_recipe",
    "crafting_recipe_input",
    "crafting_recipe_profession",
    "crafting_recipe_reward",
    "crafting_recipe_list",
    "dismantle_rule",
    "dismantle_rule_reward",
    "gathering_object",
    "map_gathering_node",
    "map_gathering_node_tool",
    "map_gathering_node_drop",
    "gathering_equipment",
    "gathering_item",
    "gathering_item_group",
    "map_gathering_point",
    "map_gathering_spawner",
    "fish",
    "fishing_rod",
    "map_fishing_area",
    "map_fishing_area_fish",
    "map_fishing_area_rod",
    "map_fishing_area_spline_point",
];

/// The imported tables of this test and their rows (table documents, field "Rows").
const IMPORTED: [(&str, i64); 22] = [
    ("profession", 19),
    ("profession_level", 900),
    ("crafting_recipe", 1485),
    ("crafting_recipe_input", 3929),
    ("crafting_recipe_profession", 951),
    ("crafting_recipe_reward", 4697),
    ("dismantle_rule", 9),
    ("dismantle_rule_reward", 25),
    ("gathering_equipment", 49),
    ("fish", 41),
    // build 2026-12-23 (P9-460): 30 new fishing rod assets
    ("fishing_rod", 59),
    ("crafting_recipe_list", 3309),
    ("gathering_object", 101),
    // the ObjetRandomPoint_C actors of the 12-23 level export (12-04: 4,593)
    ("map_gathering_point", 5935),
    ("map_gathering_spawner", 8),
    // 197 FishArea_C in 12 levels (12-04: 148 in 9): their catch lists (3,243 entries, 104 of them
    // without a fish, as the 104 of the 2,465 of 12-04), their rod lists (6,744 EquipItem entries;
    // 12-04: 2,398) and their outline splines
    ("map_fishing_area", 197),
    ("map_fishing_area_fish", 3139),
    ("map_fishing_area_rod", 6744),
    ("map_fishing_area_spline_point", 595),
    // the 4,519 placed nodes of the 12-23 level export (12-04: 3,387), their tool and drop lists
    ("map_gathering_node", 4519),
    ("map_gathering_node_tool", 22775),
    ("map_gathering_node_drop", 130831),
];

/// Imported with the group because its tables refer to them (14b items; 14e gathering tools, whose
/// bonuses the gathering equipment must equal).
// the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
const REFERRED: [(&str, i64); 2] = [("item", 27711), ("gathering_tool", 979)];

/// Imported tables whose extractor is another group's and not merged yet, with that extractor.
const PENDING: [(&str, &str); 0] = [];

/// The tables without rows: operator and dynamic tables.
const EMPTY: [&str; 3] = [
    "content.gathering_item",
    "content.gathering_item_group",
    "game.character_profession",
];

const MARBLE_BLOCK: &str = "/Game/MMO/MMOObje/Exchanging/Stonemasonry/MarbleBlock.MarbleBlock";
const ALCHEMY: &str = "/Game/MMO/MMOObje/CareerDatabase/Alchemy.Alchemy";
const STONEMASONRY: &str = "/Game/MMO/MMOObje/CareerDatabase/Stonemasonry.Stonemasonry";
const EPIC_ACCESSORY: &str =
    "/Game/MMO/Dismantle/SingleDismantle/Accessories/EpicAccessory.EpicAccessory";
const AXE_1: &str = "/Game/MMO/MMOObje/MineObjects/MineItemsDataAsset/Axe1.Axe1";
const BLOOD_STAR: &str = "/Game/MMO/MMOObje/FishSystem/FishAsset/Baliklar/BloodStar.BloodStar";
const BASIC_ROD_1: &str = "/Game/MMO/MMOObje/FishSystem/FishAsset/BasicRodLevel1.BasicRodLevel1";
const CLAN_DUNGEON: &str = "/Game/Maps/ClanDungeon/L_ClanDungeon";
const LEVEL_65: &str = "/Game/Maps/ArdenValley/L_65LVLMap";
const FISH_ASSETS: &str = "/Game/MMO/MMOObje/FishSystem/FishAsset";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Prints how long a step of the shared import took (`--success-output` shows it), to see where the
/// time of the group test goes.
#[allow(
    clippy::print_stdout,
    reason = "timing of the steps in the test output"
)]
fn elapsed(step: &str, started: Instant) {
    println!("time: {step}: {:.1} s", started.elapsed().as_secs_f64());
}

/// The extractors of this tool, and the planned ones of other groups (for parsing only).
fn registry() -> ExtractorRegistry {
    ExtractorRegistry::builtin().with_planned()
}

/// The mapping `docs/data/mapping/<name>.toml`.
fn mapping(name: &str) -> Mapping {
    let text =
        fs::read_to_string(repository().join(format!("docs/data/mapping/{name}.toml"))).unwrap();
    parse_mapping(name, &text, &registry()).unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// The imported mappings of this test and the one they refer to, in a directory of their own (the full
/// directory holds mappings whose extractors are not registered yet). The snapshot is real.
fn group_options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in IMPORTED
        .iter()
        .chain(REFERRED.iter())
        .map(|(name, _)| *name)
    {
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

async fn one(pool: &PgPool, sql: &str) -> String {
    let rows = texts(pool, sql).await;
    assert_eq!(rows.len(), 1, "{sql}: {rows:?}");
    rows[0].clone()
}

// --- parity -----------------------------------------------------------------------------------------

async fn the_group_imports_from_the_real_snapshot_with_parity(group: &ImportedGroup) {
    let expected: BTreeMap<String, i64> = IMPORTED
        .iter()
        .chain(REFERRED.iter())
        .map(|(t, rows)| (format!("content.{t}"), *rows))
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
    assert!(group.import.build_info_updated);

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
    // NULL by mapping (null_reason): the two fields of the official layout the client holds no value of
    // (K264, commit f6a9d8ff2).
    let null: Vec<(&str, &str)> = parity
        .null_columns
        .iter()
        .map(|c| (c.table.as_str(), c.column.as_str()))
        .collect();
    assert_eq!(
        null,
        [
            ("content.map_fishing_area", "area_status"),
            ("content.map_fishing_area", "server_id"),
        ],
        "{:?}",
        parity.null_columns
    );
    let pool = group.db.pool();
    for table in EMPTY {
        assert_eq!(count(pool, table).await, 0, "{table}");
    }
    for (table, _) in PENDING {
        assert_eq!(count(pool, &format!("content.{table}")).await, 0, "{table}");
    }
}

// --- sample rows ------------------------------------------------------------------------------------

/// The stored row of `table` whose key columns hold `key` (text values, in key order), as JSON.
async fn stored_row(pool: &PgPool, table: &str, key: &[Value]) -> Map<String, Value> {
    let mapping = mapping(table);
    assert_eq!(key.len(), mapping.key.len(), "{table}");
    let condition = mapping
        .key
        .iter()
        .zip(key)
        .map(|(column, value)| match value {
            Value::String(s) => format!("{column} = '{}'", s.replace('\'', "''")),
            other => format!("{column} = {other}"),
        })
        .collect::<Vec<_>>()
        .join(" AND ");
    let row: String = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT row_to_json(t)::text FROM {} t WHERE {condition}",
        mapping.target
    )))
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{table} {key:?}: {e}"));
    match serde_json::from_str(&row).unwrap() {
        Value::Object(row) => row,
        other => panic!("{other}"),
    }
}

/// The 28 rune columns of a reward whose four sockets are locked and empty (`ERuinType::LOCK`,
/// `ERuinLimitedSlotType::None`, `ERuinFlagType::None`, every number 0), as all sample assets store them.
fn locked_runes() -> Vec<(String, Value)> {
    let mut columns = Vec::new();
    for slot in 1..=4 {
        columns.extend([
            (format!("is_rune{slot}_slot_empty"), json!(false)),
            (format!("is_rune{slot}_slot_open"), json!(false)),
            (format!("rune{slot}_type"), json!(0)),
            (format!("rune{slot}_value"), json!(0)),
            (format!("rune{slot}_limited_slot"), json!(0)),
            (format!("rune{slot}_flag"), json!(0)),
            (format!("rune{slot}_expiration_time"), json!(0)),
        ]);
    }
    columns
}

/// One sample per imported table (table documents, section 6): its key and the whole expected row.
/// The values are the stored members of the sample asset in `data/assets/pak_data_assets.jsonl` (enum
/// members as their catalog value, object references as `<package>.<name>`), the native class defaults
/// of `profession-sources.md` section 3a for members the asset does not store, and for
/// `profession_level` the RAM row of `dump_ram_MMOCraftInfoLevel_ExpLevel.jsonl`.
/// A sample: table, key values in key order, and the expected row (column, value) in mapping order.
type Sample = (&'static str, Vec<Value>, Vec<(String, Value)>);

fn samples() -> Vec<Sample> {
    let row = |pairs: &[(&str, Value)]| -> Vec<(String, Value)> {
        pairs
            .iter()
            .map(|(k, v)| ((*k).to_owned(), v.clone()))
            .collect()
    };
    let mut reward = row(&[
        ("recipe_asset", json!(MARBLE_BLOCK)),
        ("reward_array", json!("RewardItemArray")),
        ("position", json!(0)),
        ("item_id", json!(650_012_110)),
        ("amount", json!(1)),
        ("duration", json!(1)),
        ("remaining_rental_time", json!(0)),
        ("expiration_time", json!(0)),
        ("drop_rate", json!(10_000)),
    ]);
    reward.extend(locked_runes());
    reward.push(("item_flag".to_owned(), json!(0)));
    let mut dismantle_reward = row(&[
        ("dismantle_asset", json!(EPIC_ACCESSORY)),
        ("position", json!(1)),
        ("item_id", json!(370_021_000)),
        ("amount", json!(2)),
        ("duration", json!(1)),
        ("remaining_rental_time", json!(0)),
        ("expiration_time", json!(0)),
        ("drop_rate", json!(2000)),
    ]);
    dismantle_reward.extend(locked_runes());
    vec![
        (
            "profession",
            vec![json!(ALCHEMY)],
            // CraftGrup not stored: native default 0 (Professions)
            row(&[
                ("profession_asset", json!(ALCHEMY)),
                ("crafting_type", json!(8)),
                ("profession_group", json!(0)),
            ]),
        ),
        (
            "profession_level",
            vec![json!(ALCHEMY), json!(11)],
            row(&[
                ("profession_asset", json!(ALCHEMY)),
                ("level", json!(11)),
                ("minimum_experience", json!(402_001)),
                ("maximum_experience", json!(522_000)),
                ("crafting_group", json!("Acemi")),
            ]),
        ),
        (
            "crafting_recipe",
            vec![json!(MARBLE_BLOCK)],
            // bIsActive, TimeMinutes, bGiveAllReward(Ex), LoseCraftingExp, cLoseType and
            // cNonCareeringType not stored: native defaults true, 0, false, 0, 0, 0
            row(&[
                ("recipe_asset", json!(MARBLE_BLOCK)),
                ("asset_hash", json!(5_784_891_148_466_418_776_i64)),
                ("is_active", json!(true)),
                ("crafting_type", json!(6)),
                ("profession_asset", json!(STONEMASONRY)),
                ("required_weight", json!(3)),
                ("minimum_crafting_level", json!(20)),
                ("success_time", json!(15)),
                ("time_minutes", json!(0)),
                ("is_give_all_reward", json!(false)),
                ("gain_crafting_experience", json!(600)),
                ("lose_crafting_experience", json!(0)),
                ("lose_crafting_type", json!(0)),
                ("lose_gold", json!(120)),
                ("non_career_type", json!(0)),
                ("is_give_all_reward_extra", json!(false)),
                ("required_level", json!(70)),
                ("main_item_id", json!(650_012_110)),
            ]),
        ),
        (
            "crafting_recipe_input",
            vec![json!(MARBLE_BLOCK), json!(0)],
            row(&[
                ("recipe_asset", json!(MARBLE_BLOCK)),
                ("position", json!(0)),
                ("item_id", json!(650_011_030)),
                ("amount", json!(5)),
            ]),
        ),
        (
            "crafting_recipe_profession",
            vec![json!(MARBLE_BLOCK), json!(0)],
            // CraftSytemType::FarmCraft
            row(&[
                ("recipe_asset", json!(MARBLE_BLOCK)),
                ("position", json!(0)),
                ("crafting_type", json!(3)),
                ("required_experience", json!(1_407_001)),
            ]),
        ),
        (
            "crafting_recipe_reward",
            vec![json!(MARBLE_BLOCK), json!("RewardItemArray"), json!(0)],
            reward,
        ),
        (
            "dismantle_rule",
            vec![json!(EPIC_ACCESSORY)],
            // bIsActive, GiveAllReward, SuccesTime not stored: native defaults true, false, 1.0
            row(&[
                ("dismantle_asset", json!(EPIC_ACCESSORY)),
                ("is_active", json!(true)),
                ("is_give_all_reward", json!(false)),
                ("equip_type", json!(3)),
                ("required_weight", json!(3)),
                ("success_time", json!(1)),
                ("owner_item_class", json!(3)),
                ("lose_gold", json!(50_000)),
            ]),
        ),
        (
            "dismantle_rule_reward",
            vec![json!(EPIC_ACCESSORY), json!(1)],
            dismantle_reward,
        ),
        (
            "gathering_equipment",
            vec![json!(AXE_1)],
            // only ItemId stored: ItemLevel native default 1, bonuses 0
            row(&[
                ("equipment_asset", json!(AXE_1)),
                ("item_id", json!(191_352_000)),
                ("item_level", json!(1)),
                ("gain_experience_bonus", json!(0)),
                ("drop_speed_bonus", json!(0)),
            ]),
        ),
        (
            "fish",
            vec![json!(BLOOD_STAR)],
            // bIsCountable not stored: native default true
            row(&[
                ("fish_asset", json!(BLOOD_STAR)),
                ("name", json!("Blood Star")),
                ("drop_item_id", json!(650_004_040)),
                ("is_countable", json!(true)),
                ("fish_weight", json!(2)),
                ("watch_minimum", json!(10)),
                ("watch_rate", json!(80)),
                ("fish_experience", json!(36)),
            ]),
        ),
        (
            "crafting_recipe_list",
            vec![
                json!("DT_CraftExchange_AArvadDB"),
                json!("Carpentry_OakTimber"),
            ],
            row(&[
                ("list_table", json!("DT_CraftExchange_AArvadDB")),
                ("row_name", json!("Carpentry_OakTimber")),
                (
                    "recipe_asset",
                    json!("/Game/MMO/MMOObje/Exchanging/Carpentry/OakTimber.OakTimber"),
                ),
            ]),
        ),
        (
            "gathering_object",
            vec![json!(5010)],
            // CraftSytemType::Herbalism
            row(&[
                ("gathering_object_id", json!(5010)),
                ("row_name", json!("Dill(Lv2)")),
                ("name", json!("Dill (Lv2)")),
                ("crafting_type", json!(18)),
                ("object_level", json!(2)),
            ]),
        ),
        (
            "map_gathering_node",
            vec![json!(KALEB), json!("Silver_C_1")],
            // position and rotation of the root StaticMeshComponent0; ObjectDropID, CraftingType,
            // CraftLevelInfo, ObjectLevel, GameObjectType, GameObjectSpawnType, AnimType and
            // MaxPlayerPosses from the class Silver_C (an ore mine: Player_USER_IS_FARM_5 = 10), the
            // limits from the native defaults (all 0)
            row(&[
                ("level_path", json!(KALEB)),
                ("actor_name", json!("Silver_C_1")),
                ("node_class", json!("Silver_C")),
                ("location_x", json!(-42016.0)),
                ("location_y", json!(18176.0)),
                ("location_z", json!(-2410.0)),
                ("rotation_pitch", json!(0.0)),
                ("rotation_yaw", json!(0.0)),
                ("rotation_roll", json!(0.0)),
                ("gathering_object_id", json!(6006)),
                ("object_drop_zone_id", json!(9000)),
                ("crafting_type", json!(4)),
                (
                    "profession_asset",
                    json!("/Game/MMO/MMOObje/CareerDatabase/Mining.Mining"),
                ),
                ("object_level", json!(3)),
                ("game_object_type", json!(0)),
                ("game_object_spawn_type", json!(3)),
                ("animation_type", json!(10)),
                ("is_respawn", json!(true)),
                ("spawn_time", json!(3600)),
                ("turn_item_maximum_count", json!(3)),
                ("maximum_player_count", json!(4)),
                ("minimum_gear_score", json!(0)),
                ("maximum_gear_score", json!(0)),
                ("minimum_action_points", json!(0)),
                ("maximum_action_points", json!(0)),
                ("minimum_grand_master_level", json!(0)),
                ("maximum_grand_master_level", json!(0)),
            ]),
        ),
        (
            "map_gathering_node_tool",
            vec![json!(KALEB), json!("Silver_C_1"), json!(0)],
            // UseItemID 0 (no item) -> NULL
            row(&[
                ("level_path", json!(KALEB)),
                ("actor_name", json!("Silver_C_1")),
                ("position", json!(0)),
                (
                    "equipment_asset",
                    json!("/Game/MMO/MMOObje/MineObjects/MineItemsDataAsset/Kazma3.Kazma3"),
                ),
                ("use_item_id", Value::Null),
                ("gain_experience", json!(3600)),
                ("drop_time", json!(15.0)),
            ]),
        ),
        (
            "map_gathering_node_drop",
            vec![
                json!(KALEB),
                json!("Excavation_Site4_C_1"),
                json!(0),
                json!(0),
            ],
            // ItemFlag::ITEM_FLAG_NONE
            row(&[
                ("level_path", json!(KALEB)),
                ("actor_name", json!("Excavation_Site4_C_1")),
                ("tool_position", json!(0)),
                ("position", json!(0)),
                ("item_id", json!(650_007_010)),
                ("item_flag", json!(0)),
                ("duration", json!(0)),
                ("expiration_time", json!(0)),
                ("rental_time", json!(0)),
            ]),
        ),
        (
            "map_gathering_point",
            vec![
                json!(CLAN_DUNGEON),
                json!("ObjetRandomPoint2"),
                json!(CLAN_DUNGEON),
            ],
            // MMOObjeType::Farm, MMOObjeSpawnType::Herbalism1
            row(&[
                ("level_path", json!(CLAN_DUNGEON)),
                ("actor_name", json!("ObjetRandomPoint2")),
                ("location_x", json!(-51070.0)),
                ("location_y", json!(48522.0)),
                ("location_z", json!(153.28458)),
                ("object_type", json!(2)),
                ("spawn_type", json!(10)),
                ("maximum_object_spawn", json!(1)),
                ("package_path", json!(CLAN_DUNGEON)),
            ]),
        ),
        (
            "map_gathering_spawner",
            vec![json!(CLAN_DUNGEON), json!("ObjectSpawner2_5")],
            row(&[
                ("level_path", json!(CLAN_DUNGEON)),
                ("actor_name", json!("ObjectSpawner2_5")),
                ("location_x", json!(-69073.14)),
                ("location_y", json!(30309.93)),
                ("location_z", json!(-18532.441)),
                (
                    "object_class",
                    json!(
                        "/Game/MMO/MMOObje/GameObject/\u{130}nciBluenormal.\u{130}nciBluenormal_C"
                    ),
                ),
                ("spawn_count", json!(2)),
                ("spawn_add_z", json!(250)),
                ("is_force_spawn", json!(true)),
                ("object_zone_id", json!(15500)),
                ("spawn_radius", json!(5000)),
            ]),
        ),
        (
            "map_fishing_area",
            vec![json!(LEVEL_65), json!("FishArea10")],
            // MaxPlayerPosses: native default 100
            row(&[
                ("level_path", json!(LEVEL_65)),
                ("actor_name", json!("FishArea10")),
                ("location_x", json!(-32517.154)),
                ("location_y", json!(-8058.792)),
                ("location_z", json!(-92.0)),
                ("rotation_pitch", json!(0.0)),
                ("rotation_yaw", json!(101.36932)),
                ("rotation_roll", json!(0.0)),
                ("scale_x", json!(1.5625)),
                ("scale_y", json!(5.8125)),
                ("scale_z", json!(6.28125)),
                ("segment_length", json!(300)),
                ("use_item_id", json!(650_004_160)),
                ("fish_point_actor_name", json!("FishPoint2")),
                ("maximum_player_count", json!(100)),
                // The fields of the official layout (K264, commit f6a9d8ff2): the snapshot of build
                // build 2026-12-23 reads AreaTypeIdentity: -1, the native default, outside Dorion (12-04 had no
                // such field: NULL); the client holds no status or server.
                ("area_type", json!(-1)),
                ("area_status", Value::Null),
                ("server_id", Value::Null),
            ]),
        ),
        (
            "map_fishing_area_fish",
            vec![json!(LEVEL_65), json!("FishArea10"), json!(1), json!(0)],
            row(&[
                ("level_path", json!(LEVEL_65)),
                ("actor_name", json!("FishArea10")),
                ("tier", json!(1)),
                ("position", json!(0)),
                (
                    "fish_asset",
                    json!(format!(
                        "{FISH_ASSETS}/Baliklar/GreenStarfish.GreenStarfish"
                    )),
                ),
                ("drop_count", json!(5)),
            ]),
        ),
        (
            "map_fishing_area_rod",
            vec![json!(LEVEL_65), json!("FishArea10"), json!(0)],
            row(&[
                ("level_path", json!(LEVEL_65)),
                ("actor_name", json!("FishArea10")),
                ("position", json!(0)),
                (
                    "fishing_rod_asset",
                    json!(format!("{FISH_ASSETS}/Elite_RodLevel5.Elite_RodLevel5")),
                ),
            ]),
        ),
        (
            "map_fishing_area_spline_point",
            vec![json!(LEVEL_65), json!("FishArea10"), json!(1)],
            // EInterpCurveMode::CIM_CurveAuto
            row(&[
                ("level_path", json!(LEVEL_65)),
                ("actor_name", json!("FishArea10")),
                ("point_index", json!(1)),
                ("input_key", json!(1)),
                ("position_x", json!(938.9941)),
                ("position_y", json!(0.006836)),
                ("position_z", json!(0)),
                ("arrive_tangent_x", json!(938.9941)),
                ("arrive_tangent_y", json!(0.006836)),
                ("arrive_tangent_z", json!(0)),
                ("leave_tangent_x", json!(938.9941)),
                ("leave_tangent_y", json!(0.006836)),
                ("leave_tangent_z", json!(0)),
                ("interpolation_mode", json!(1)),
            ]),
        ),
        (
            "fishing_rod",
            vec![json!(BASIC_ROD_1)],
            // the three bonuses not stored: native default 0
            row(&[
                ("fishing_rod_asset", json!(BASIC_ROD_1)),
                ("item_id", json!(191_382_000)),
                ("item_level", json!(1)),
                ("minimum_watch_fish_time", json!(16)),
                ("maximum_watch_fish_time", json!(20)),
                ("watch_speed_bonus", json!(0)),
                ("rate_bonus", json!(0)),
                ("experience_bonus", json!(0)),
            ]),
        ),
    ]
}

async fn a_sample_row_of_every_table_equals_its_source_column_by_column(group: &ImportedGroup) {
    let mut compared = 0;
    let mut tables = BTreeSet::new();
    for (table, key, expected) in samples() {
        let stored = stored_row(group.db.pool(), table, &key).await;
        let columns: Vec<String> = mapping(table)
            .columns
            .iter()
            .map(|c| c.target.clone())
            .collect();
        let names: Vec<String> = expected.iter().map(|(k, _)| k.clone()).collect();
        assert_eq!(names, columns, "{table}: the sample names every column");
        for (column, value) in &expected {
            let found = &stored[column];
            let equal = match (found.as_f64(), value.as_f64()) {
                (Some(a), Some(b)) if found.is_f64() || value.is_f64() => a == b,
                _ => found == value,
            };
            assert!(equal, "{table}.{column}: stored {found}, source {value}");
            compared += 1;
        }
        tables.insert(table);
    }
    assert_eq!(tables.len(), IMPORTED.len());
    // vacuum guard: every column of the twenty-two tables (3 + 5 + 18 + 4 + 4 + 38 + 8 + 36 + 5 + 8 + 8,
    // then 9 (map_gathering_point with its package, P9-460) + 11 + 18 + 6 + 4 + 14 (map_fishing_area with
    // the three K264 fields), then 3 + 5, then the nodes 27 + 7 + 9)
    assert_eq!(compared, 137 + 62 + 8 + 43);
}

async fn the_tables_hold_the_documented_values(group: &ImportedGroup) {
    let pool = group.db.pool();
    let cases = [
        // native class defaults (profession-sources.md section 3a) applied where the asset is silent
        (
            "SELECT count(*) FILTER (WHERE is_active) || ' ' || count(*) FILTER (WHERE NOT is_active) \
             FROM content.crafting_recipe",
            // build 2026-12-23: bIsActive false in 38 recipe assets (12-04: 44)
            "1447 38",
        ),
        (
            "SELECT min(minimum_crafting_level) || ' ' || max(minimum_crafting_level) || ' ' \
             || min(success_time) || ' ' || max(success_time) FROM content.crafting_recipe",
            "1 50 1 720",
        ),
        (
            "SELECT count(*) FILTER (WHERE crafting_type = 0) || ' ' || count(*) FILTER (WHERE profession_asset IS NULL) \
             || ' ' || count(*) FILTER (WHERE non_career_type = 2) || ' ' || count(*) FILTER (WHERE main_item_id IS NULL) \
             FROM content.crafting_recipe",
            "896 896 903 1",
        ),
        (
            "SELECT count(DISTINCT required_level) || ' ' || max(required_level) FROM content.crafting_recipe",
            "7 85",
        ),
        (
            "SELECT count(*) FILTER (WHERE reward_array = 'RewardItemArray') || ' ' \
             || count(*) FILTER (WHERE reward_array = 'RewardItemExArray') || ' ' || count(*) FILTER (WHERE item_id IS NULL) \
             FROM content.crafting_recipe_reward",
            "4629 68 33",
        ),
        (
            "SELECT count(*) FILTER (WHERE item_flag = 8) || ' ' || count(*) FILTER (WHERE item_flag = 0) \
             FROM content.crafting_recipe_reward",
            "59 4638",
        ),
        (
            "SELECT string_agg(sum::text, ' ') FROM (SELECT sum(drop_rate) FROM content.dismantle_rule_reward \
             GROUP BY dismantle_asset) s WHERE sum = 10000 HAVING count(*) = 9",
            "10000 10000 10000 10000 10000 10000 10000 10000 10000",
        ),
        (
            "SELECT count(*) FILTER (WHERE is_countable) || ' ' || min(watch_minimum) || ' ' || max(watch_minimum) \
             FROM content.fish",
            "41 5 20",
        ),
        (
            "SELECT min(minimum_watch_fish_time) || ' ' || max(minimum_watch_fish_time) || ' ' \
             || min(maximum_watch_fish_time) || ' ' || max(maximum_watch_fish_time) FROM content.fishing_rod",
            "5 16 6 20",
        ),
        (
            "SELECT count(*) FILTER (WHERE item_level = 1)::text FROM content.gathering_equipment",
            "25",
        ),
        // the career curves: 18 careers of 50 levels in RAM; Others (MaxCraft) has no RAM rows (D5-A)
        (
            "SELECT count(DISTINCT profession_asset) || ' ' || min(level) || ' ' || max(level) FROM content.profession_level",
            "18 1 50",
        ),
        (
            "SELECT p.profession_asset FROM content.profession p LEFT JOIN content.profession_level l USING (profession_asset) \
             WHERE l.level IS NULL",
            "/Game/MMO/MMOObje/CareerDatabase/Others.Others",
        ),
        (
            "SELECT count(*) FILTER (WHERE profession_group = 1) || ' ' || count(*) FILTER (WHERE profession_group = 0) \
             FROM content.profession",
            "8 11",
        ),
        // the recipe lists of the server profiles and the gathering objects (crafting_recipe_list.md,
        // gathering_object.md): one empty row (NewRow_810 of the non-career list) has no recipe
        (
            "SELECT string_agg(list_table || ':' || n, ' ' ORDER BY list_table) FROM \
             (SELECT list_table, count(*) n FROM content.crafting_recipe_list GROUP BY list_table) s",
            "DT_CraftExchange_AArvadDB:522 DT_CraftExchange_DefaultDB:459 DT_CraftExchange_GalantisDB:522 \
             DT_CraftExchange_TestServerDB:442 DT_CraftExchange_TournamentDB:458 DT_NonCareer_Craft_ExchangeDB:906",
        ),
        (
            "SELECT row_name FROM content.crafting_recipe_list WHERE recipe_asset IS NULL",
            "NewRow_810",
        ),
        (
            "SELECT count(DISTINCT recipe_asset) || ' ' || (SELECT count(*) FROM content.crafting_recipe r \
             WHERE NOT EXISTS (SELECT FROM content.crafting_recipe_list l WHERE l.recipe_asset = r.recipe_asset)) \
             FROM content.crafting_recipe_list",
            "1485 0",
        ),
        (
            "SELECT count(*) || ' ' || min(gathering_object_id) || ' ' || max(gathering_object_id) \
             FROM content.gathering_object",
            "101 1000 8007",
        ),
        // the gathering nodes (map_gathering_node.md section 2): one animation per class
        (
            "SELECT string_agg(animation_type || ':' || n, ' ' ORDER BY animation_type) FROM \
             (SELECT animation_type, count(*) n FROM content.map_gathering_node GROUP BY animation_type) s",
            // the 4,519 nodes of build 2026-12-23 by animation (12-04: 3,387)
            "3:443 4:637 6:852 7:1057 8:669 9:313 10:548",
        ),
        (
            "SELECT count(DISTINCT node_class) || ' ' || count(DISTINCT (node_class, animation_type)) || ' ' \
             || count(DISTINCT level_path) || ' ' || count(*) FILTER (WHERE gathering_object_id IN (3005, 3007)) \
             FROM content.map_gathering_node",
            // build 2026-12-23: 95 node classes in 16 levels (12-04: 94 in 14)
            "95 95 16 40",
        ),
        (
            "SELECT count(*) FILTER (WHERE equipment_asset IS NULL) || ' ' || count(DISTINCT equipment_asset) \
             FROM content.map_gathering_node_tool",
            // build 2026-12-23: 262 tool entries without equipment (12-04: 172)
            "262 49",
        ),
        (
            "SELECT count(*) FILTER (WHERE item_id IS NULL) || ' ' || count(*) FILTER (WHERE item_flag = 10) \
             FROM content.map_gathering_node_drop",
            // build 2026-12-23: 1,183 NOT_TRADEMERCHANT drop entries (12-04: 889)
            "80 1183",
        ),
        // the level actors (map_*.md sections 2 and 6)
        (
            "SELECT string_agg(use_item_id || ':' || n, ' ' ORDER BY use_item_id) FROM \
             (SELECT use_item_id, count(*) n FROM content.map_fishing_area GROUP BY use_item_id) s",
            // the 197 areas of build 2026-12-23 by bait (12-04: 148)
            "650004050:16 650004160:55 650007010:126",
        ),
        (
            "SELECT count(*) FILTER (WHERE fish_point_actor_name IS NULL) || ' ' || min(maximum_player_count) || ' ' \
             || max(maximum_player_count) || ' ' || count(DISTINCT level_path) FROM content.map_fishing_area",
            // build 2026-12-23: one area of the 197 without a FishPoint (12-04: 15 of 148), in 12 levels
            "1 100 100 12",
        ),
        (
            "SELECT count(*) FILTER (WHERE interpolation_mode = 1) || ' ' || count(*) FILTER (WHERE interpolation_mode = 3) \
             FROM content.map_fishing_area_spline_point",
            // the outline points of the 197 areas of build 2026-12-23 by interpolation (12-04: 440 and 71)
            "466 129",
        ),
        (
            "SELECT count(*) FILTER (WHERE object_type = 0) || ' ' || count(*) FILTER (WHERE spawn_type = 0) || ' ' \
             || count(DISTINCT level_path) FROM content.map_gathering_point",
            // the 5,935 points of build 2026-12-23 (12-04: 4,593 in 13 levels)
            "1737 1045 15",
        ),
        (
            "SELECT count(*) FILTER (WHERE is_force_spawn) || ' ' || count(*) FILTER (WHERE NOT is_force_spawn) || ' ' \
             || min(object_zone_id) || ' ' || max(object_zone_id) FROM content.map_gathering_spawner",
            "4 4 15500 15500",
        ),
        (
            "SELECT count(*) || ' ' || min(tier) || ' ' || max(tier) FROM content.map_fishing_area_fish f \
             JOIN content.fish USING (fish_asset)",
            // the catch lists of the 197 areas of build 2026-12-23 (12-04: 2,361)
            "3139 1 4",
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(one(pool, sql).await, expected, "{sql}");
    }
}

// --- values -----------------------------------------------------------------------------------------

/// Catalog enums to their member values, from every catalog file below `catalog/enums`.
fn catalog_values() -> BTreeMap<String, BTreeSet<i64>> {
    #[derive(serde::Deserialize)]
    struct File {
        #[serde(default, rename = "enum")]
        enums: Vec<Enum>,
    }
    #[derive(serde::Deserialize)]
    struct Enum {
        name: String,
        values: Vec<Member>,
    }
    #[derive(serde::Deserialize)]
    struct Member {
        value: i64,
    }
    let mut enums: BTreeMap<String, BTreeSet<i64>> = BTreeMap::new();
    let mut dirs = vec![repository().join("catalog/enums")];
    while let Some(dir) = dirs.pop() {
        for entry in fs::read_dir(dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                dirs.push(path);
            } else if path.extension().is_some_and(|e| e == "toml") {
                let file: File = toml::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
                for e in file.enums {
                    enums
                        .entry(e.name)
                        .or_default()
                        .extend(e.values.iter().map(|m| m.value));
                }
            }
        }
    }
    enums
}

async fn enum_columns_hold_only_values_of_their_catalog_enum(group: &ImportedGroup) {
    let catalog = catalog_values();
    let mut checked = Vec::new();
    for (name, _) in IMPORTED {
        let mapping = mapping(name);
        for column in &mapping.columns {
            let Some(enum_name) = &column.enum_name else {
                continue;
            };
            let values = catalog
                .get(enum_name)
                .unwrap_or_else(|| panic!("enum {enum_name} is not in the catalog"));
            let stored = texts(
                group.db.pool(),
                &format!(
                    "SELECT DISTINCT {}::text FROM {} WHERE {0} IS NOT NULL",
                    column.target, mapping.target
                ),
            )
            .await;
            assert!(!stored.is_empty(), "{}.{}", mapping.target, column.target);
            for value in stored {
                assert!(
                    values.contains(&value.parse().unwrap()),
                    "{}.{} = {value} is not a member of {enum_name}",
                    mapping.target,
                    column.target
                );
            }
            checked.push(format!("{}.{}", mapping.target, column.target));
        }
    }
    checked.sort();
    // vacuum guard: profession 2, crafting_recipe 3, crafting_recipe_profession 1, the two reward
    // tables 4 x 3 rune columns each, dismantle_rule 2, map_gathering_point 2, the spline points 1,
    // gathering_object 1, map_gathering_node 4, map_gathering_node_drop 1, and the item flag of a
    // recipe reward (K209 (1))
    assert_eq!(
        checked.len(),
        2 + 3 + 1 + 12 + 12 + 2 + 2 + 1 + 1 + 4 + 1 + 1
    );
    assert!(checked.contains(&"content.dismantle_rule.owner_item_class".to_owned()));
}

async fn checked_references_reproduce_the_documented_counts(group: &ImportedGroup) {
    let ours = |table: &str| GROUP.iter().any(|g| table == format!("content.{g}"));
    let counted: Vec<_> = group
        .parity
        .references
        .iter()
        .filter(|r| ours(&r.table))
        .collect();
    let pending = group
        .parity
        .pending_references
        .iter()
        .filter(|r| ours(&r.table))
        .count();
    // vacuum guard: the three references of the imported tables: gathering_equipment.md section 3
    // (import check D8-A against 14e gathering_tool) and map_gathering_node.md section 3 (the planned
    // foreign key and the import check node_object_profession)
    assert_eq!((counted.len(), pending), (3, 0));
    for reference in &counted {
        assert!(
            reference.expected.is_some() && reference.matches_expectation(),
            "{reference:?}"
        );
    }
    let mut counts: Vec<(&str, i64, &[String])> = counted
        .iter()
        .map(|r| (r.table.as_str(), r.violations, r.values.as_slice()))
        .collect();
    counts.sort_unstable();
    // the 40 nodes of the objects 3005 (20) and 3007 (20) that DT_GatheringObjectInfo lacks; no node
    // has another profession than its object
    assert_eq!(counts[0], ("content.gathering_equipment", 0, &[][..]));
    assert_eq!(counts[1].0, "content.map_gathering_node");
    assert_eq!(counts[2].0, "content.map_gathering_node");
    assert_eq!((counts[1].1, counts[2].1), (40, 40));
    // the distinct breaking values of the two references: the object ids, and (object, profession)
    // with CraftSytemType::Harvesting 13 (a composite value is joined with ", ")
    let mut values: Vec<Vec<String>> = vec![counts[1].2.to_vec(), counts[2].2.to_vec()];
    values.sort_unstable();
    assert_eq!(
        values,
        [
            vec!["3005".to_owned(), "3007".to_owned()],
            vec!["3005, 13".to_owned(), "3007, 13".to_owned()],
        ]
    );
}

async fn the_dropped_list_covers_every_other_export(group: &ImportedGroup) {
    let dropped = |table: &str| -> BTreeMap<String, u64> {
        group
            .parity
            .dropped
            .iter()
            .filter(|(t, _)| t == table)
            .map(|(_, d)| (d.path.clone(), d.count))
            .collect()
    };
    let recipe = dropped("content.crafting_recipe");
    // build 2026-12-23: 4118 exports in 1989 packages (12-04: 3870 in 1953; 16 upgrade assets of one export
    // each since Phase 4 Task 11a); 1485 of them are recipes
    assert_eq!(recipe["exports[*]"], 4118 - 1485);
    assert_eq!(recipe["exports[*].Flags"], 1485);
    assert_eq!(recipe["exports[*].Properties.Level"], 539);
    assert_eq!(recipe["exports[*].Properties.NeedItemArray"], 1484);
    assert_eq!(recipe["exports[*].Properties.Description"], 1484);
    assert_eq!(
        recipe["exports[*].Properties.CraftLevelInfo.ObjectName"],
        589
    );
    let input = dropped("content.crafting_recipe_input");
    // in array mode the asset members are checked and listed, not output
    assert_eq!(input["exports[*].Properties.AssetHash"], 1485);
    let profession = dropped("content.crafting_recipe_profession");
    assert_eq!(
        profession["exports[*].Properties.NeedCraftTypeAndXPInfo[*].TimeDuration"],
        951
    );
    // `bFlag` of a reward is a column since Phase 4 Task 32 (K209 (1)).
    let reward = dropped("content.crafting_recipe_reward");
    assert!(
        reward.keys().all(|path| !path.ends_with(".bFlag")),
        "{reward:?}"
    );
    // the node part: every node value it does not map, with its reason (the actor-level drops of
    // NODE_DROPS and the references to the node's own components)
    // (the 4,519 nodes of build 2026-12-23; 12-04: 3,387, 658 CrystalDynMatNoDissolve and 66 Biber)
    let nodes = dropped("content.map_gathering_node");
    for (path, count) in [
        ("PlayerEquipItems", 4519),
        ("IsServer", 4519),
        ("ObjeStatus", 4519),
        ("HitLocation", 4519),
        ("StaticMeshComponent", 4519),
        // the null members checked by the node part (NODE_NULL_MEMBERS)
        ("Arrow", 33),
        ("Arrow1", 22),
        ("Arrow2", 22),
        ("Billboard", 33),
        ("Billboard1", 22),
        ("Billboard2", 22),
        ("CrystalDynMatNoDissolve", 858),
        ("Biber", 76),
    ] {
        assert_eq!(
            nodes.get(&format!("exports[*].properties.{path}")),
            Some(&count),
            "{path}"
        );
    }
    let catches = dropped("content.map_fishing_area_fish");
    // the empty catch slots (FishInfo null, DropCount 0)
    let empty: u64 = catches
        .iter()
        .filter(|(path, _)| path.ends_with("Drop[*]"))
        .map(|(_, count)| *count)
        .sum();
    assert_eq!(empty, 104, "{catches:?}");
    let career = dropped("content.profession");
    assert_eq!(career["exports[*].Properties.ExpLevel"], 19);
    assert_eq!(career["exports[*].Properties.Status"], 17);
}

async fn a_second_import_of_the_same_build_changes_nothing(group: &ImportedGroup) {
    let (_dir, options) = group_options();
    let again = run_import(group.db.pool(), &options).await.unwrap();
    assert_eq!(again.tables.len(), IMPORTED.len() + REFERRED.len());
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
    let started = Instant::now();
    let group = ImportedGroup::import(&options).await;
    elapsed("import and parity report", started);
    let started = Instant::now();
    check(
        "parity",
        the_group_imports_from_the_real_snapshot_with_parity(&group),
    )
    .await;
    elapsed("parity", started);
    let started = Instant::now();
    check(
        "sample rows",
        a_sample_row_of_every_table_equals_its_source_column_by_column(&group),
    )
    .await;
    elapsed("sample rows", started);
    let started = Instant::now();
    check(
        "documented values",
        the_tables_hold_the_documented_values(&group),
    )
    .await;
    elapsed("documented values", started);
    let started = Instant::now();
    check(
        "enum columns",
        enum_columns_hold_only_values_of_their_catalog_enum(&group),
    )
    .await;
    elapsed("enum columns", started);
    let started = Instant::now();
    check(
        "checked references",
        checked_references_reproduce_the_documented_counts(&group),
    )
    .await;
    elapsed("checked references", started);
    let started = Instant::now();
    check(
        "dropped list",
        the_dropped_list_covers_every_other_export(&group),
    )
    .await;
    elapsed("dropped list", started);
    // last: it writes the import bookkeeping (no content changes)
    let started = Instant::now();
    check(
        "re-import",
        a_second_import_of_the_same_build_changes_nothing(&group),
    )
    .await;
    elapsed("re-import", started);
}

#[test]
fn every_mapping_of_the_group_parses_and_the_pending_ones_wait_for_their_extractor() {
    let builtin = ExtractorRegistry::builtin();
    let mut pending = Vec::new();
    for name in GROUP {
        let mapping = mapping(name);
        for source in &mapping.sources {
            let Some(extractor) = &source.extractor else {
                continue;
            };
            if builtin.get(extractor).is_none() {
                pending.push((name, extractor.clone()));
            }
        }
    }
    let expected: Vec<(&str, String)> =
        PENDING.iter().map(|(t, e)| (*t, (*e).to_owned())).collect();
    pending.sort();
    let mut sorted = expected;
    sorted.sort();
    assert_eq!(pending, sorted);
}

/// The rows of an imported mapping read from the real snapshot without a database, as `column=value`
/// texts in mapping order, and the dropped list (path, count).
fn read_without_database(table: &str) -> (Vec<Vec<String>>, BTreeMap<String, u64>) {
    let snapshot = ro_import::snapshot::Snapshot::open(
        &repository().join("data/builds").join(BUILD),
        &build(BUILD),
    )
    .unwrap();
    let mapping = mapping(table);
    let mut rows = Vec::new();
    let facts = ro_import::source::read_table(
        &mapping,
        &snapshot,
        &ExtractorRegistry::builtin(),
        &ro_import::source::IdMaps::default(),
        &mut |row| {
            rows.push(
                mapping
                    .columns
                    .iter()
                    .zip(&row)
                    .map(|(c, cell)| format!("{}={cell}", c.target))
                    .collect(),
            );
            Ok(())
        },
    )
    .unwrap_or_else(|e| panic!("{table}: {e}"));
    let dropped = facts
        .dropped
        .iter()
        .map(|d| (d.path.clone(), d.count))
        .collect();
    (rows, dropped)
}

/// The number of rows whose cell `column=value` is present.
fn rows_with(rows: &[Vec<String>], cell: &str) -> usize {
    rows.iter().filter(|r| r.iter().any(|c| c == cell)).count()
}

const KALEB: &str = "/Game/Maps/KalebDungeon/L_KalebDungeon";

/// The tool part reads every node of the real level file (it needs no AnimType, so C1 does not stop it;
/// its rows wait only for their node rows, foreign key). Table document map_gathering_node_tool.md.
#[test]
fn the_tool_part_reads_every_tool_of_the_placed_nodes() {
    let (rows, dropped) = read_without_database("map_gathering_node_tool");
    // vacuum guard: the 22,775 tool entries of the 4,519 nodes of build 2026-12-23, 262 without equipment
    // (12-04: 17,221 entries of 3,387 nodes, 172 without equipment)
    assert_eq!(rows.len(), 22_775);
    assert_eq!(rows_with(&rows, "equipment_asset=NULL"), 262);
    assert_eq!(rows_with(&rows, "use_item_id=NULL"), 22_775);
    let silver = format!("level_path={KALEB}");
    let sample: Vec<&Vec<String>> = rows
        .iter()
        .filter(|r| r[0] == silver && r[1] == "actor_name=Silver_C_1")
        .collect();
    assert_eq!(sample.len(), 4);
    assert_eq!(
        *sample[0],
        [
            silver.clone(),
            "actor_name=Silver_C_1".to_owned(),
            "position=0".to_owned(),
            "equipment_asset=/Game/MMO/MMOObje/MineObjects/MineItemsDataAsset/Kazma3.Kazma3"
                .to_owned(),
            "use_item_id=NULL".to_owned(),
            "gain_experience=3600".to_owned(),
            "drop_time=15".to_owned(),
        ]
    );
    // the drop lists are the drop part's; the node values the node part's
    assert_eq!(
        dropped["exports[*].properties.PlayerEquipItems[*].DropItem"],
        22_775
    );
    assert_eq!(dropped["exports[*].properties.SpawnTime"], 4_519);
}

/// The drop part reads every drop entry of the real level file (rows wait for their tool rows).
/// Table document map_gathering_node_drop.md.
#[test]
fn the_drop_part_reads_every_drop_entry_of_the_placed_nodes() {
    let (rows, dropped) = read_without_database("map_gathering_node_drop");
    // vacuum guard: the 130,831 drop entries of the nodes of build 2026-12-23; 80 with item 0 (NULL); 1,183
    // NOT_TRADEMERCHANT (ItemFlag 10) (12-04: 98,101, 80 and 889)
    assert_eq!(rows.len(), 130_831);
    assert_eq!(rows_with(&rows, "item_id=NULL"), 80);
    assert_eq!(rows_with(&rows, "item_flag=10"), 1_183);
    let site = |r: &&Vec<String>| {
        r[0] == format!("level_path={KALEB}")
            && r[1] == "actor_name=Excavation_Site4_C_1"
            && r[2] == "tool_position=0"
    };
    let sample: Vec<&Vec<String>> = rows.iter().filter(site).collect();
    // the first tool of the excavation site has 80 drop entries
    assert_eq!(sample.len(), 80);
    assert_eq!(
        *sample[0],
        [
            format!("level_path={KALEB}"),
            "actor_name=Excavation_Site4_C_1".to_owned(),
            "tool_position=0".to_owned(),
            "position=0".to_owned(),
            "item_id=650007010".to_owned(),
            "item_flag=0".to_owned(),
            "duration=0".to_owned(),
            "expiration_time=0".to_owned(),
            "rental_time=0".to_owned(),
        ]
    );
    assert_eq!(
        dropped["exports[*].properties.PlayerEquipItems[*].EquipItemID"],
        22_775
    );
    assert_eq!(
        dropped["exports[*].properties.PlayerEquipItems[*].DropTime"],
        22_775
    );
}
