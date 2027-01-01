//! Group 14f, maps, zones, NPCs and monsters, points of interest (`docs/data/tables/_approvals.md` group
//! 14f, approved 2026-12-07: K62, K63): migration `archive/content/0006_npcs_maps_zones.sql` against the mappings
//! and table documents, the import of the real snapshot `data/builds/2026-12-04` with parity, one sample
//! row per imported table, the documented values, the enum values, the checked references, the seed
//! rows of the server-owned tables, and the curve points of the region splines.
//! The read-only checks share ONE import (`read_only_checks_of_the_imported_group`, see
//! `common/shared.rs`); every other test has its own database (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14f/extractor.rs"]
mod extractor;
#[path = "group_14f/schema.rs"]
mod schema;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::{Path, PathBuf};

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, load_mappings, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::snapshot::Snapshot;
use ro_import::source::{IdMaps, read_table};
use ro_import::value::Cell;
use ro_import::{ImportError, ImportOptions};
use serde_json::Value;
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The imported tables of the group and their rows in the snapshot (table documents, field "Rows").
const IMPORTED: &[(&str, i64)] = &[
    ("map", 49),
    // worldmap-pois.jsonl of build 2026-12-23: 1,777 rows (576 added, 563 removed against 12-04)
    ("map_poi", 1777),
    // monster-info of build 2026-12-23: 1 row more than 12-04
    ("npc_template", 1099),
    ("npc_template_variant", 6),
    // one setting and ten behaviours a monster: 1,105 and 11,050 for the 1,105 rows of monster-info in build
    // 2026-12-23 (12-04: 1,104)
    ("npc_ai_setting", 1105),
    ("npc_ai_behavior", 11050),
    // the elements of the Within- and BeyondDistanceTriggers and MessageTriggers lists: 1,728 + 1,074 + 1,001 in
    // build 2026-12-23 (12-04: 1,804 + 1,071 + 1,000 = 3,875)
    ("npc_ai_trigger", 3803),
    ("npc_agree_mode", 589),
    ("npc_agree_spawn", 144),
    ("deathmatch_character_data", 48),
    ("map_level_setting", 13),
    // the new level L_HaddarLighlandsNew of build 2026-12-23 brings 2 towns, 1 gate and 5 regions
    ("map_start_point", 190),
    ("map_gate", 57),
    // the 165 GateList entries of build 2026-12-23: L_ProteanKingdomNew 22 more, L_HaddarLighlandsNew 3,
    // L_HagardCastleNew 2 more, L_IsleOfConquest_Revize and L_LunaskarKingdomNew 2 fewer each (12-04: 142 entries,
    // 140 rows)
    ("map_gate_destination", 165),
    ("map_region", 354),
    // 196 points per curve: 36 splines store no Rotation or Scale curve or no SplineCurves and take
    // the two-point default curves of USplineComponent (native defaults, task 14E-2)
    ("map_region_point", 588),
    ("map_region_skill_rule", 8),
];

/// The server-owned tables of the group (never touched by the import).
const SERVER_OWNED: &[&str] = &[
    "npc_stat",
    "npc_stat_value_status",
    "npc_server_template",
    "zone_definition",
    "zone_map",
    "zone_channel_rule",
    "zone_requirement",
];

/// Imported with the group, for the checked reference npc_agree_mode.magic_id -> content.magic (14c).
const MAGIC: &str = "magic";

/// Imported with the group, for the checked reference map_gate_destination.destination_name ->
/// content.teleport_gate (14g).
const TELEPORT_GATE: &str = "teleport_gate";

pub fn repository() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Every table of the group.
pub fn group_tables() -> impl Iterator<Item = &'static str> {
    IMPORTED
        .iter()
        .map(|(t, _)| *t)
        .chain(SERVER_OWNED.iter().copied())
}

/// The mapping `docs/data/mapping/<table>.toml`.
pub fn mapping(table: &str) -> Mapping {
    let text =
        fs::read_to_string(repository().join(format!("docs/data/mapping/{table}.toml"))).unwrap();
    parse_mapping(table, &text, &ExtractorRegistry::builtin()).unwrap()
}

/// A directory with the mappings of `tables` only.
fn options_for(tables: impl Iterator<Item = &'static str>) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    let source = repository().join("docs/data/mapping");
    for table in tables {
        let name = format!("{table}.toml");
        fs::copy(source.join(&name), dir.path().join(&name)).unwrap();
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

/// The group plus content.magic and content.teleport_gate.
fn group_options() -> (TempDir, ImportOptions) {
    options_for(
        IMPORTED
            .iter()
            .map(|(t, _)| *t)
            .chain(SERVER_OWNED.iter().copied())
            .chain([MAGIC, TELEPORT_GATE]),
    )
}

fn snapshot() -> Snapshot {
    Snapshot::open(&repository().join("data/builds").join(BUILD), &build(BUILD)).unwrap()
}

/// The rows the import writes for a mapping: the cells of the extractor rows (or plain rows).
fn source_cells(mapping: &Mapping) -> Result<Vec<Vec<Cell>>, ImportError> {
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    read_table(
        mapping,
        &snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok(rows)
}

// --- the import -------------------------------------------------------------------------------------

#[allow(
    clippy::print_stdout,
    reason = "prints the report like the other group tests"
)]
async fn the_group_imports_from_the_real_snapshot_with_parity(shared: &ImportedGroup) {
    let db = &shared.db;
    assert!(shared.import.build_info_updated);
    let imported: BTreeMap<&str, (i64, i64)> = shared
        .import
        .tables
        .iter()
        .map(|t| (t.table.as_str(), (t.db_rows, t.diff)))
        .collect();
    for (table, rows) in IMPORTED {
        let name = format!("content.{table}");
        assert_eq!(imported.get(name.as_str()), Some(&(*rows, 0)), "{name}");
        assert_eq!(count(db.pool(), &name).await, *rows, "{name}");
    }
    // the group, content.magic and content.teleport_gate
    assert_eq!(imported.len(), IMPORTED.len() + 2);

    let report = &shared.parity;
    println!("{report}");
    assert!(report.is_parity(), "{report}");
    assert_eq!(report.tables.len(), IMPORTED.len() + 2);
    for t in &report.tables {
        assert_eq!(
            (t.diff, t.missing, t.extra, t.changed, t.collapsed_rows),
            (0, 0, 0, 0, 0),
            "{}",
            t.table
        );
    }
    // no column of the group is always NULL by mapping (null_reason)
    assert!(
        report
            .null_columns
            .iter()
            .all(|c| !c.table.starts_with("content.map") && !c.table.starts_with("content.npc")),
        "{:?}",
        report.null_columns
    );
}

/// The key of the sample row of each imported table (table documents, section 6).
fn sample_keys() -> Vec<(&'static str, Vec<Cell>)> {
    let text = |s: &str| Cell::Text(s.to_owned());
    vec![
        ("map", vec![text("Dorion")]),
        ("map_poi", vec![Cell::Integer(3)]),
        ("npc_template", vec![Cell::Integer(7111)]),
        ("npc_template_variant", vec![text("20005_0")]),
        ("npc_ai_setting", vec![text("40021")]),
        (
            "npc_ai_behavior",
            vec![text("40021"), text("IdleSetting.IdleBehaviorConfig")],
        ),
        // build 2026-12-23 empties the idle WithinDistanceTriggers of 40021 (one element in 12-04); 10001 has the
        // same trigger (Player, 500, behaviour 4)
        (
            "npc_ai_trigger",
            vec![
                text("10001"),
                text("IdleSetting.IdleBehaviorConfig"),
                text("WithinDistanceTriggers"),
                Cell::SmallInt(0),
            ],
        ),
        (
            "npc_agree_mode",
            vec![text("11001"), Cell::SmallInt(0), Cell::SmallInt(0)],
        ),
        (
            "npc_agree_spawn",
            vec![
                text("11001"),
                Cell::SmallInt(0),
                Cell::SmallInt(0),
                Cell::SmallInt(0),
            ],
        ),
        (
            "deathmatch_character_data",
            vec![Cell::Integer(1), Cell::Integer(1001), Cell::Integer(85)],
        ),
        ("map_level_setting", vec![text("L_CastleDefenceWar")]),
        (
            "map_start_point",
            vec![text("/Game/Maps/8v8/L_8v8Arena"), text("PlayerTown_TeamA")],
        ),
        (
            "map_gate",
            vec![
                text("/Game/Maps/ArdenValley/L_65LVLMap"),
                text("GateActor_Child1_2"),
            ],
        ),
        (
            "map_gate_destination",
            vec![
                text("/Game/Maps/ArdenValley/L_65LVLMap"),
                text("GateActor_Child1_2"),
                Cell::SmallInt(0),
            ],
        ),
        (
            "map_region",
            vec![
                text("/Game/Maps/Dorion/L_Dorion"),
                text("BP_SpecialRegionArea_C_1"),
            ],
        ),
        (
            "map_region_point",
            vec![
                text("/Game/Maps/8v8/L_8v8Arena"),
                text("RegionAreaEvent2"),
                text("Position"),
                Cell::SmallInt(0),
            ],
        ),
        (
            "map_region_skill_rule",
            vec![
                text("/Game/Maps/CastleDefenceWar/L_CastleDefenceWar"),
                text("BP_SpecialSkillArea_C_1"),
                text("BlockedSkillList"),
                text("RogueSkillList"),
                Cell::SmallInt(0),
            ],
        ),
    ]
}

/// Compares a stored JSON value (`row_to_json`) with the cell the import wrote.
fn assert_cell(actual: &Value, expected: &Cell, at: &str) {
    match expected {
        Cell::Null => assert!(actual.is_null(), "{at}: {actual}"),
        Cell::SmallInt(v) => assert_eq!(actual.as_i64(), Some(i64::from(*v)), "{at}"),
        Cell::Integer(v) => assert_eq!(actual.as_i64(), Some(i64::from(*v)), "{at}"),
        Cell::BigInt(v) => assert_eq!(actual.as_i64(), Some(*v), "{at}"),
        #[allow(
            clippy::cast_possible_truncation,
            reason = "a real column holds an f32"
        )]
        Cell::Real(v) => assert_eq!(actual.as_f64().map(|a| a as f32), Some(*v), "{at}"),
        Cell::Double(v) => assert_eq!(actual.as_f64(), Some(*v), "{at}"),
        Cell::Boolean(v) => assert_eq!(actual.as_bool(), Some(*v), "{at}"),
        Cell::Text(v) => assert_eq!(actual.as_str(), Some(v.as_str()), "{at}"),
    }
}

async fn a_sample_row_of_every_table_equals_its_source_row(shared: &ImportedGroup) {
    let db = &shared.db;
    let mut compared = 0;
    let keys = sample_keys();
    assert_eq!(keys.len(), IMPORTED.len());
    for (table, key) in keys {
        let mapping = mapping(table);
        let positions: Vec<usize> = mapping
            .key
            .iter()
            .map(|k| mapping.columns.iter().position(|c| &c.target == k).unwrap())
            .collect();
        let rows = source_cells(&mapping).unwrap();
        let matching: Vec<&Vec<Cell>> = rows
            .iter()
            .filter(|row| positions.iter().zip(&key).all(|(p, k)| &row[*p] == k))
            .collect();
        assert_eq!(matching.len(), 1, "{table}: sample key {key:?}");
        let source = matching[0];
        let condition = mapping
            .key
            .iter()
            .zip(&key)
            .map(|(column, value)| match value {
                Cell::Text(t) => format!("{column} = '{}'", t.replace('\'', "''")),
                other => format!("{column} = {other}"),
            })
            .collect::<Vec<_>>()
            .join(" AND ");
        let row: String = sqlx::query_scalar(AssertSqlSafe(format!(
            "SELECT row_to_json(t)::text FROM content.{table} t WHERE {condition}"
        )))
        .fetch_one(db.pool())
        .await
        .unwrap();
        let Value::Object(row) = serde_json::from_str(&row).unwrap() else {
            panic!("{table}: not an object");
        };
        assert_eq!(row.len(), mapping.columns.len(), "{table}: {row:?}");
        for (column, cell) in mapping.columns.iter().zip(source) {
            assert_cell(
                &row[&column.target],
                cell,
                &format!("{table}.{}", column.target),
            );
            compared += 1;
        }
    }
    // vacuum guard: every column of every imported table (15 + 12 + 34 + 35 + 44 + 15 + 11 + 30 + 11
    // + 25 + 16 + 21 + 19 + 4 + 34 + 18 + 6; npc_agree_mode 27 + the three trigger paths of content
    // migration 0132, K243 (1), commit 1bfc855b4)
    assert_eq!(compared, 350);
}

/// The values the table documents state in section 6, read from the database.
async fn the_sample_rows_hold_the_documented_values(shared: &ImportedGroup) {
    let pool = shared.db.pool();
    let one = |sql: &'static str, expected: &'static str| async move {
        assert_eq!(texts(pool, sql).await, [expected], "{sql}");
    };
    one(
        "SELECT display_name || ' ' || map_package FROM content.map WHERE map_name = 'Dorion'",
        "Dorion /Game/Maps/Dorion/L_Dorion",
    )
    .await;
    one(
        "SELECT string_agg(layer || ':' || n, ' ' ORDER BY layer) FROM (SELECT layer, count(*) n FROM content.map_poi WHERE map_name = 'Dorion' GROUP BY layer) t",
        // build 2026-12-23 adds one Fishing point (layer 6) to the Dorion map
        "0:47 1:323 5:4 6:1",
    )
    .await;
    one(
        "SELECT map_name || ' ' || layer || ' ' || label || ' ' || identifier || ' ' || x || ' ' || y || ' ' || z FROM content.map_poi WHERE source_row = 3",
        "65LVLMap 1 Spider 50036 -9920.858 -27189.426 221.61967",
    )
    .await;
    // a culture-invariant label (K73)
    one(
        "SELECT map_name || ' ' || layer || ' ' || label || ' ' || identifier || ' ' || x || ' ' || y || ' ' || z FROM content.map_poi WHERE source_row = 63",
        "AbondenersCaveDungeon 2 Scarvenom 94004 1169.7051 -6168.8154 417.41824",
    )
    .await;
    one(
        "SELECT name || '|' || nation_label || '|' || ssid || '|' || sitem || '|' || family_type FROM content.npc_template WHERE npc_id = 7111",
        // npc_template.md section 6 says "Protean Potion": the snapshot export holds "Other" (report)
        "[Potion Merchant] Althea|Other|6000|0|0",
    )
    .await;
    one(
        "SELECT npc_id || ' ' || name FROM content.npc_template_variant WHERE row_name = '20005_0'",
        "20005 Cobrak",
    )
    .await;
    one(
        "SELECT idle_maximum_random_location_distance || ' ' || idle_maximum_slot_distance FROM content.npc_ai_setting WHERE row_name = '40021'",
        "1500 7000",
    )
    .await;
    one(
        "SELECT movement_speed::text FROM content.npc_ai_behavior WHERE row_name = '40021' AND behavior_configuration = 'IdleSetting.IdleBehaviorConfig'",
        "300",
    )
    .await;
    one(
        "SELECT distance || ' ' || behavior_to FROM content.npc_ai_trigger WHERE row_name = '10001' AND behavior_configuration = 'IdleSetting.IdleBehaviorConfig' AND trigger_list = 'WithinDistanceTriggers' AND trigger_index = 0",
        "500 5",
    )
    .await;
    one(
        "SELECT trigger_info || ' ' || health_threshold || ' ' || mode FROM content.npc_agree_mode WHERE row_name = '11001' AND turn_index = 0 AND mode_index = 0",
        "2 0.5 6",
    )
    .await;
    one(
        "SELECT trigger_animation_path FROM content.npc_agree_mode WHERE row_name = '62002' AND turn_index = 0 AND mode_index = 0",
        "/Game/Monster/Monsters/Snowman/snowman_Attack2_Montage.snowman_Attack2_Montage",
    )
    .await;
    one(
        "SELECT count(trigger_animation_path) || ' ' || count(trigger_effect_path) || ' ' || count(trigger_niagara_path) FROM content.npc_agree_mode",
        "428 61 5",
    )
    .await;
    one(
        "SELECT spawn_npc_id || ' ' || spawn_monster_count || ' ' || spawn_radius || ' ' || lifetime FROM content.npc_agree_spawn WHERE row_name = '11001' AND turn_index = 0 AND mode_index = 0 AND spawn_index = 0",
        "12002 1 1000 3600",
    )
    .await;
    one(
        "SELECT preset_name FROM content.deathmatch_character_data WHERE deathmatch_preset_id = 1 AND job_id = 1001 AND level = 85",
        "Warrior Attack",
    )
    .await;
    one(
        "SELECT is_castle_defense_war_map || ' ' || level_global_type FROM content.map_level_setting WHERE level_name = 'L_CastleDefenceWar'",
        "true 4",
    )
    .await;
    one(
        "SELECT location_x || ' ' || location_y || ' ' || location_z || ' ' || town_nation FROM content.map_start_point WHERE level_path = '/Game/Maps/8v8/L_8v8Arena' AND actor_name = 'PlayerTown_TeamA'",
        "2265.3967 7834.399 321.86554 1",
    )
    .await;
    one(
        "SELECT gate_location_name || ' ' || click_distance FROM content.map_gate WHERE level_path = '/Game/Maps/ArdenValley/L_65LVLMap' AND actor_name = 'GateActor_Child1_2'",
        "Lunaskar Gate 2500",
    )
    .await;
    // K75: the click distance of every gate
    one(
        "SELECT count(*) || ' ' || min(click_distance) || ' ' || max(click_distance) FROM content.map_gate",
        // build 2026-12-23: the gate of L_HaddarLighlandsNew, 2500 too
        "57 2500 2500",
    )
    .await;
    one(
        "SELECT destination_name FROM content.map_gate_destination WHERE level_path = '/Game/Maps/ArdenValley/L_65LVLMap' AND actor_name = 'GateActor_Child1_2' AND list_index = 0",
        "LunaskarKingdom",
    )
    .await;
    // resolved Blueprint and native defaults (level-export.md section 4): a start point without
    // instance values is a Karus town for levels 1 to 83 (Default__PlayerTown_C), and P67 gives the
    // empty gate name to the 142 start points without one; MMOPlayerStart.TownNation defaults to ALL
    one(
        "SELECT count(*) FILTER (WHERE gate_name = '') || ' ' || count(*) FILTER (WHERE town_nation = 0) || ' ' || count(*) FROM content.map_start_point",
        // build 2026-12-23: the two towns of L_HaddarLighlandsNew, without a gate name, Karus and El Morad
        "144 45 190",
    )
    .await;
    // the regions: 349 actors in 20 levels; the Dorion arena takes its radii and room number from
    // the native default of SpecialRegionArea (task 14E-2)
    one(
        "SELECT count(*) || ' ' || count(DISTINCT level_path) FROM content.map_region",
        // build 2026-12-23: the five regions of L_HaddarLighlandsNew, a level of its own
        "354 21",
    )
    .await;
    one(
        "SELECT actor_class || '|' || region_name || '|' || area_info_flag || '|' || area_nation || '|' || protean_base_radius || '|' || lunaskar_base_radius || '|' || room_number FROM content.map_region WHERE level_path = '/Game/Maps/Dorion/L_Dorion' AND actor_name = 'BP_SpecialRegionArea_C_1'",
        "BP_SpecialRegionArea_C|Dorion Arena I|8|0|200|200|0",
    )
    .await;
    one(
        "SELECT value_x || ' ' || value_y || ' ' || value_z FROM content.map_region_point WHERE level_path = '/Game/Maps/8v8/L_8v8Arena' AND actor_name = 'RegionAreaEvent2' AND curve = 'Position' AND point_index = 0",
        "-4021 -176.60664 0",
    )
    .await;
    one(
        "SELECT magic_id::text FROM content.map_region_skill_rule WHERE level_path = '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar' AND actor_name = 'BP_SpecialSkillArea_C_1' AND rule_list = 'BlockedSkillList' AND class_list = 'RogueSkillList' AND list_index = 0",
        "30326358",
    )
    .await;
    // the 8 skill rules are the blocked Rogue and Mage skills; EnabledSkillList is four empty lists
    one(
        "SELECT string_agg(rule_list || ' ' || class_list || ' ' || list_index || ' ' || magic_id, ', ' ORDER BY class_list DESC, list_index) FROM content.map_region_skill_rule",
        "BlockedSkillList RogueSkillList 0 30326358, BlockedSkillList RogueSkillList 1 30325374, BlockedSkillList RogueSkillList 2 30160094, BlockedSkillList RogueSkillList 3 30160694, BlockedSkillList MageSkillList 0 30320522, BlockedSkillList MageSkillList 1 30154858, BlockedSkillList MageSkillList 2 30320529, BlockedSkillList MageSkillList 3 30154865",
    )
    .await;
}

/// The curve points of the region splines (`map_region_point.md`): every spline region has its
/// three curves with the same number of points, so the default curves of the splines that store none
/// (two points, USplineComponent constructor, task 14E-2) belong to two-point splines; the skill area
/// stores no SplineCurves and takes all three default curves.
async fn the_region_splines_have_three_curves_of_equal_length(shared: &ImportedGroup) {
    let pool = shared.db.pool();
    // vacuum guard and the per-spline equality: 56 spline regions, none with curves of different length
    assert_eq!(
        texts(
            pool,
            "SELECT count(*) || ' ' || count(*) FILTER (WHERE curves = 3 AND shortest = longest) FROM (SELECT level_path, actor_name, count(DISTINCT curve) curves, min(n) shortest, max(n) longest FROM (SELECT level_path, actor_name, curve, count(*) n FROM content.map_region_point GROUP BY 1, 2, 3) c GROUP BY 1, 2) s"
        )
        .await,
        ["56 56"]
    );
    // per region class: rows, rows with a box extent, rows with curve points; the box regions have
    // their BoxExtent resolved (`map_region.md` open question 1), every spline region has points
    assert_eq!(
        texts(
            pool,
            "SELECT actor_class || ' ' || count(*) || ' ' || count(box_extent_x) || ' ' || count(*) FILTER (WHERE EXISTS (SELECT 1 FROM content.map_region_point p WHERE p.level_path = r.level_path AND p.actor_name = r.actor_name)) FROM content.map_region r GROUP BY actor_class ORDER BY actor_class COLLATE \"C\""
        )
        .await,
        [
            "BP_AntiAllianceArea_C 3 0 3",
            "BP_SpecialRegionArea_C 2 0 2",
            "BP_SpecialSkillArea_C 1 0 1",
            "QuestAreaRegion_C 5 0 5",
            "RegionAreaEvent_C 43 0 43",
// build 2026-12-23: L_HaddarLighlandsNew brings 4 Region_C and 1 SafeTown_Base_C
            "Region_C 54 54 0",
            "SafeTown_Base_C 244 244 0",
            "SafetyAreaRegion_C 2 0 2",
        ]
    );
    // 196 points per curve; points per curve over the splines: 38 splines of 2, 2 of 4, 2 of 5, 8 of
    // 6, 2 of 7, 4 of 10
    assert_eq!(
        texts(
            pool,
            "SELECT curve || ' ' || count(*) FROM content.map_region_point GROUP BY curve ORDER BY curve"
        )
        .await,
        ["Position 196", "Rotation 196", "Scale 196"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT n || ':' || count(*) FROM (SELECT level_path, actor_name, count(*) n FROM content.map_region_point WHERE curve = 'Position' GROUP BY 1, 2) s GROUP BY n ORDER BY n"
        )
        .await,
        ["2:38", "4:2", "5:2", "6:8", "7:2", "10:4"]
    );
    // the default Rotation curve of the skill area: identity quaternions at input keys 0 and 1
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(point_index || ' ' || input_key || ' ' || value_x || ' ' || value_y || ' ' || value_z || ' ' || value_w, ', ' ORDER BY point_index) FROM content.map_region_point WHERE level_path = '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar' AND actor_name = 'BP_SpecialSkillArea_C_1' AND curve = 'Rotation'"
        )
        .await,
        ["0 0 0 0 0 1, 1 1 0 0 0 1"]
    );
}

/// The HP thresholds are 0-1 fractions; the outliers above 1 stay raw (K63): exactly the documented
/// rows (`npc_agree_mode.md` decision 3, `npc_ai_setting.md`). The report's `[[range]]` blocks list
/// them (K80, `_format.md` section 5b) and state the documented count.
async fn the_health_threshold_outliers_are_the_documented_ones(shared: &ImportedGroup) {
    let pool = shared.db.pool();
    let found: Vec<(&str, &str, i64, Option<i64>, bool)> = shared
        .parity
        .outliers
        .iter()
        .map(|o| {
            (
                o.table.as_str(),
                o.range.as_str(),
                o.outliers,
                o.expected,
                o.matches_expectation(),
            )
        })
        .collect();
    assert_eq!(
        found,
        [
            (
                "content.npc_agree_mode",
                "health_threshold in [0, 1]",
                2,
                Some(2),
                true
            ),
            (
                "content.npc_agree_mode",
                "minimum_health_threshold in [0, 1]",
                2,
                Some(2),
                true
            ),
            (
                "content.npc_ai_setting",
                "agree_maximum_health_threshold in [0, 1]",
                2,
                Some(2),
                true
            ),
        ]
    );
    assert!(shared.parity.pending_outliers.is_empty());
    // the listed rows carry the raw values (70 / 40 / 99)
    for (outlier, value) in shared.parity.outliers.iter().zip(["70", "40", "99"]) {
        assert!(
            outlier
                .entries
                .iter()
                .all(|e| e.ends_with(&format!(" = {value}"))),
            "{outlier:?}"
        );
    }
    let report = shared.parity.to_string();
    assert!(
        report.contains(
            "outliers (values outside a declared range):
"
        ),
        "{report}"
    );
    // which templates: 21011 and 70027
    assert_eq!(
        texts(
            pool,
            "SELECT npc_id || ' ' || health_threshold || ' ' || minimum_health_threshold FROM content.npc_agree_mode WHERE health_threshold > 1 OR minimum_health_threshold > 1 ORDER BY 1"
        )
        .await,
        ["21011 70 40", "70027 70 40"]
    );
    // the 587 other agree modes are fractions
    assert_eq!(
        texts(
            pool,
            "SELECT count(*)::text FROM content.npc_agree_mode WHERE health_threshold BETWEEN 0 AND 0.9"
        )
        .await,
        ["587"]
    );
}

/// The AI and agree rows name a MonsterInfoDb row (`npc_ai_setting.md` section 3: a column cannot
/// reference two tables, so this is tested); server-only ids stay disjoint from the client ids.
async fn the_row_names_and_server_ids_are_consistent(shared: &ImportedGroup) {
    let pool = shared.db.pool();
    for table in [
        "npc_ai_setting",
        "npc_ai_behavior",
        "npc_ai_trigger",
        "npc_agree_mode",
        "npc_agree_spawn",
    ] {
        let orphans = texts(
            pool,
            &format!(
                "SELECT count(*)::text FROM content.{table} t WHERE NOT EXISTS (SELECT 1 FROM content.npc_template n WHERE n.npc_id::text = t.row_name) AND NOT EXISTS (SELECT 1 FROM content.npc_template_variant v WHERE v.row_name = t.row_name)"
            ),
        )
        .await;
        assert_eq!(orphans, ["0"], "{table}");
        // npc_id is the number of the row name
        let wrong = texts(
            pool,
            &format!(
                "SELECT count(*)::text FROM content.{table} WHERE npc_id::text <> split_part(row_name, '_', 1)"
            ),
        )
        .await;
        assert_eq!(wrong, ["0"], "{table}");
    }
    assert_eq!(
        texts(
            pool,
            "SELECT count(*)::text FROM content.npc_server_template s JOIN content.npc_template n USING (npc_id)"
        )
        .await,
        ["0"]
    );
    // every Npc, Mob and Boss POI names a template; Gate and Fishing POIs hold 0 (map_poi.md 3)
    assert_eq!(
        texts(
            pool,
            "SELECT layer || ' ' || count(*) || ' ' || count(DISTINCT identifier) || ' ' || count(n.npc_id) FROM content.map_poi p LEFT JOIN content.npc_template n ON n.npc_id = p.identifier GROUP BY layer ORDER BY layer"
        )
        .await,
// worldmap-pois.jsonl of build 2026-12-23 (12-04: Npc 307/103, Mob 1,390/247, Gate 39, Fishing 3)
        ["0 306 102 306", "1 1386 248 1386", "2 25 22 25", "5 45 1 0", "6 15 1 0"]
    );
}

async fn enum_columns_hold_only_values_of_their_catalog_enum(shared: &ImportedGroup) {
    let db = &shared.db;
    let enums = schema::catalog_enums();
    let mut checked = 0;
    for table in IMPORTED.iter().map(|(t, _)| *t).chain(["zone_definition"]) {
        let mapping = mapping(table);
        for column in &mapping.columns {
            let Some(name) = &column.enum_name else {
                continue;
            };
            let known = enums
                .get(name)
                .unwrap_or_else(|| panic!("{name} is no catalog enum"));
            let values: Vec<i64> = sqlx::query_scalar(AssertSqlSafe(format!(
                "SELECT DISTINCT {}::bigint FROM {} WHERE {0} IS NOT NULL ORDER BY 1",
                column.target, mapping.target
            )))
            .fetch_all(db.pool())
            .await
            .unwrap();
            assert!(!values.is_empty(), "{table}.{}", column.target);
            let unknown: Vec<_> = values.iter().filter(|v| !known.contains(v)).collect();
            assert!(
                unknown.is_empty(),
                "{table}.{}: {unknown:?} not in {name}",
                column.target
            );
            checked += 1;
        }
    }
    // vacuum guard: map_poi 1, npc_template 1, variant 1, ai_setting 12, ai_behavior 3, ai_trigger 3,
    // agree_mode 2, map_level_setting 1, start_point 2, gate 1, map_region 5, map_region_point 1,
    // zone_definition 4
    assert_eq!(checked, 37);
}

/// The checked references of the group (`[[reference]]`): every documented count is reproduced,
/// including map_gate_destination -> content.teleport_gate (group 14g, imported here too).
async fn checked_references_reproduce_the_documented_counts(shared: &ImportedGroup) {
    let report = &shared.parity;
    let ours = |table: &str| group_tables().any(|t| table == format!("content.{t}"));
    let counted: Vec<_> = report
        .references
        .iter()
        .filter(|r| ours(&r.table))
        .collect();
    let pending: Vec<_> = report
        .pending_references
        .iter()
        .filter(|r| ours(&r.table))
        .collect();
    let declared: usize = group_tables().map(|t| mapping(t).references.len()).sum();
    // vacuum guard: map_poi, npc_template_variant, npc_agree_mode, npc_stat, zone_map,
    // map_gate_destination
    assert_eq!(declared, 6);
    assert_eq!(counted.len() + pending.len(), declared, "{report}");
    // Build 2026-12-23 holds the template of Hexcaller 70037 (content 0175's npc_stat row, from 2026-12-17 on), so
    // every count matches its mapping, npc_stat's 0 included.
    for r in &counted {
        assert!(r.matches_expectation() && r.expected.is_some(), "{r:?}");
    }
    let variant = counted
        .iter()
        .find(|r| r.table == "content.npc_template_variant")
        .unwrap();
    assert_eq!(variant.values, ["5605"]);
    assert!(pending.is_empty(), "{pending:?}");
    let gate = counted
        .iter()
        .find(|r| r.table == "content.map_gate_destination")
        .unwrap();
    // the 37 destination names of build 2026-12-23 spelled in another case than their gate (34 in 12-04)
    assert_eq!(gate.violations, 37);
}

/// The seed rows of the server-owned tables (`zone_definition.md` section 7, `zone_map.md`,
/// `npc_server_template.md`); the import has not touched them.
async fn the_seed_rows_are_the_documented_ones(shared: &ImportedGroup) {
    let pool = shared.db.pool();
    for (table, rows) in [
        // and Dragon's Lair 15500 of K316 (content 0550), and the Snowball War's 18501 of K349 (content 0553)
        ("zone_definition", 32),
        // the 34 of the baseline; content 0171 (the levels of client build 2026-12-17) adds the renewed
        // Lunaskar and Haddar levels and keeps every older row as a candidate
        ("zone_map", 36),
        // and the Five Clan crystal 4317 of export v10 (content 0915, K390 (3))
        ("npc_server_template", 11),
        // the Dorion seed of content migration 0014 (npc_init_seed.md, K106), the 102 Phase 3
        // monsters of content migrations 0035 and 0036 and the 38 of Death Valley of 0037
        // (npc_stat.md section 7, K161, K162; 31 values each), the 72 town NPCs of 0039 (8 values
        // each) and its 5 maximum MP of Dorion NPCs (npc_init_seed.md section 7), the 54 monsters of
        // 0111 (Phase 5 Task 6), the 2 event NPCs of 0240 (Phase 5 Task 15a; 8 values each), the 8 monsters of
        // Sevenfold of 0304 and Balrog of 0311 (Phase 5 Task 5b; 31 values each), Hexcaller of 0175 (client build
        // 2026-12-17, 31 values), the 2 Christmas monsters of 0177 (K268), Ayaz Ata of 0330 (8 values) and
        // Narungard's 23:00 Ayaz Ata 62018 of 0552 (K331, 31 values), and the 230 monsters of the dungeon spawners of
        // 0927 (P11, tools/monster-calibration/dungeon_rows.py; 31 values each; 9018 and 9019 update theirs), and
        // Death Valley's monument and three portals of 1032 (K415 (10); 31 values each; 9020 updates theirs), and the
        // guard tower 100000 of 1040 (BATCH21-M; 31 values and its name's status row; 1041 its npc_type's)
        (
            "npc_stat",
            31 + 102 + 38 + 72 + 54 + 2 + 8 + 1 + 1 + 2 + 1 + 1 + 230 + 4 + 1,
        ),
        (
            "npc_stat_value_status",
            221 + (102 + 38 + 54 + 8 + 1 + 1 + 2 + 1 + 230 + 4 + 1) * 31
                + 72 * 8
                + 5
                + 2 * 8
                + 8
                + 1
                + 1,
        ),
        // the channels of the player helper, content migration 0090 (zone_channel_rule.md section 7)
        ("zone_channel_rule", 21),
        ("zone_requirement", 0),
    ] {
        assert_eq!(
            count(pool, &format!("content.{table}")).await,
            rows,
            "{table}"
        );
    }
    // seed check of zone_definition.md section 6 (wire values of 6000)
    assert_eq!(
        texts(
            pool,
            "SELECT zone_name || '|' || is_attack_other_nation || '|' || is_player_kill_zone || '|' || is_blink_enabled || '|' || loyalty_source || '|' || loyalty_target || '|' || row_status FROM content.zone_definition WHERE zone_id = 6000"
        )
        .await,
        ["Death Valley|true|true|false|50|-50|observed"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(zone_id::text, ' ' ORDER BY zone_id) FROM content.zone_definition WHERE zone_id < 0"
        )
        .await,
        ["-5 -4 -3 -2 -1"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT row_status || ' ' || count(*) FROM content.zone_definition GROUP BY row_status ORDER BY 1"
        )
        .await,
        // K316 (content 0550) adds 15500 Dragon's Lair, K349 (content 0553) 18501 SnowWar, both guessed; content 0940
        // (P11-039/063, the official 0x35 of 2026-12-25/26) makes 15000 (guessed) and 1000 (verified) observed
        ["guessed 15", "observed 6", "verified 11"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT zone_id || '|' || level_path || '|' || map_name || '|' || level_selection || '|' || is_default || '|' || row_status FROM content.zone_map WHERE zone_id = 7000"
        )
        .await,
        ["7000|/Game/Maps/Dorion/L_Dorion|Dorion|only|true|observed"]
    );
    // every level of zone_map is there once; build 2026-12-23 has the two renewed levels of content 0171 with
    // their start points (REMAKE/LunaskarKingdom/L_LunaskarKingdomNew 7, REMAKE/HaddarHagard/L_HaddarLighlandsNew
    // 2), and no longer the older Lunaskar remake, the one level of zone_map without start points
    assert_eq!(
        texts(
            pool,
            "SELECT count(*) || ' ' || count(DISTINCT level_path) || ' ' || count(*) FILTER (WHERE level_path IN (SELECT level_path FROM content.map_start_point)) FROM content.zone_map"
        )
        .await,
        ["36 36 35"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(level_path, ' ' ORDER BY level_path) FROM content.zone_map \
             WHERE level_path NOT IN (SELECT level_path FROM content.map_start_point)"
        )
        .await,
        ["/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew"]
    );
    // the older Lunaskar remake, gone from client build 2026-12-17, stays a candidate of 2000 that nothing
    // loads (content 0171): build 2026-12-23 has neither the level nor its start points
    assert_eq!(
        texts(
            pool,
            "SELECT zone_id || '|' || is_default || '|' || level_selection || '|' \
                 || (level_path IN (SELECT level_path FROM content.map_start_point)) \
             FROM content.zone_map WHERE level_path = '/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew'"
        )
        .await,
        ["2000|false|candidate|false"]
    );
    assert_eq!(
        texts(
            pool,
            "SELECT actor_class_path FROM content.npc_server_template WHERE npc_id = 4311"
        )
        .await,
        ["/Game/MMO/AI/Buyuk_Kristal.Buyuk_Kristal_C"]
    );
}

/// The RE peer's table of the attack-montage counts (`docs/phase-3/npc-attack-montage-count.md`), one
/// line per MonsterInfoDb row.
const MONTAGE_COUNTS: &str = "docs/phase-3/npc-attack-montage-count.jsonl";

/// The behaviour configurations whose montage lists bound the s2c 0x26 index.
const MELEE: &str = "AttackSetting.Melee.AttackMeleeBehaviorConfig";
const RANGED: &str = "AttackSetting.Ranged.AttackRangedBehaviorConfig";

/// G-P3-70: the length of the AttackMelee and AttackRanged configurations' montage lists
/// (`npc_ai_behavior.animation_count`) is the RE peer's `V_melee` and `V_ranged` for every one of
/// the 1105 MonsterInfoDb rows of build 2026-12-23 (joined on the row key, whose number is the peer's `id`), with the
/// peer's distribution of `V_melee`.
async fn the_montage_counts_reproduce_the_peer_table(shared: &ImportedGroup) {
    let rows: Vec<(String, i32, String, i16)> = sqlx::query_as(
        "SELECT row_name, npc_id, behavior_configuration, animation_count \
         FROM content.npc_ai_behavior WHERE behavior_configuration IN ($1, $2)",
    )
    .bind(MELEE)
    .bind(RANGED)
    .fetch_all(shared.db.pool())
    .await
    .unwrap();
    let mut imported: BTreeMap<String, (i32, BTreeMap<String, i16>)> = BTreeMap::new();
    for (row, npc, config, count) in rows {
        let entry = imported.entry(row).or_insert((npc, BTreeMap::new()));
        assert_eq!(entry.0, npc);
        entry.1.insert(config, count);
    }
    let text = fs::read_to_string(repository().join(MONTAGE_COUNTS)).unwrap();
    let mut distribution: BTreeMap<i64, usize> = BTreeMap::new();
    let mut compared = 0;
    for line in text.lines() {
        let peer: Value = serde_json::from_str(line).unwrap();
        let key = peer["rowKey"].as_str().unwrap();
        let (npc, counts) = imported
            .remove(key)
            .unwrap_or_else(|| panic!("{key}: not imported"));
        assert_eq!(Some(i64::from(npc)), peer["id"].as_i64(), "{key}");
        let melee = peer["V_melee"].as_i64().unwrap();
        assert_eq!(
            counts.get(MELEE).map(|c| i64::from(*c)),
            Some(melee),
            "{key}"
        );
        assert_eq!(
            counts.get(RANGED).map(|c| i64::from(*c)),
            peer["V_ranged"].as_i64(),
            "{key}"
        );
        *distribution.entry(melee).or_default() += 1;
        compared += 1;
    }
    assert!(
        imported.is_empty(),
        "rows the peer table lacks: {imported:?}"
    );
    // vacuum guard: every MonsterInfoDb row was compared, the 1,105 of build 2026-12-23 (the peer table holds
    // Hexcaller 70037 since 191b996bb, with 2 melee montages)
    assert_eq!(compared, 1105);
    assert_eq!(
        distribution,
        BTreeMap::from([
            (0, 230),
            (1, 94),
            (2, 513),
            (3, 214),
            (4, 43),
            (5, 7),
            (10, 4)
        ])
    );
}

/// The extractors list what they do not import (`ro-import report`, dropped list): the documented
/// client-presentation paths and the trace lines of the level export.
async fn the_dropped_lists_name_the_documented_paths(shared: &ImportedGroup) {
    let dropped: BTreeSet<(&str, &str)> = shared
        .parity
        .dropped
        .iter()
        .map(|(table, d)| (table.as_str(), d.path.as_str()))
        .collect();
    for expected in [
        ("content.map", "*.poiCounts"),
        ("content.npc_template", "monsterFx"),
        ("content.npc_template", "aiSummary"),
        ("content.npc_ai_setting", "ai.AgrryAnim"),
        (
            "content.npc_agree_spawn",
            "agreeHpTurns[*].AgreeModeList[*].TringerNotityfNiagra",
        ),
        ("content.map_start_point", "$"),
        ("content.map_start_point", "exports[*].origins"),
        (
            "content.map_start_point",
            "exports[*].properties.FiveClanCrystal",
        ),
        ("content.map_gate", "exports[*].properties.GateList"),
        ("content.map_level_setting", "other sections"),
    ] {
        assert!(dropped.contains(&expected), "{expected:?} not dropped");
    }
}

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
        a_sample_row_of_every_table_equals_its_source_row(&group),
    )
    .await;
    check(
        "documented values",
        the_sample_rows_hold_the_documented_values(&group),
    )
    .await;
    check(
        "threshold outliers",
        the_health_threshold_outliers_are_the_documented_ones(&group),
    )
    .await;
    check(
        "row names",
        the_row_names_and_server_ids_are_consistent(&group),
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
        "region spline curves",
        the_region_splines_have_three_curves_of_equal_length(&group),
    )
    .await;
    check("seed rows", the_seed_rows_are_the_documented_ones(&group)).await;
    check(
        "montage counts",
        the_montage_counts_reproduce_the_peer_table(&group),
    )
    .await;
    check(
        "dropped lists",
        the_dropped_lists_name_the_documented_paths(&group),
    )
    .await;
}

/// The load of all group mappings works with the builtin extractors (no planned extractor left).
#[test]
fn every_mapping_of_the_group_names_a_registered_extractor() {
    let (_dir, options) = options_for(group_tables());
    let mappings = load_mappings(&options.mapping_dir, &options.registry).unwrap();
    assert_eq!(mappings.len(), IMPORTED.len() + SERVER_OWNED.len());
    let registry = ExtractorRegistry::builtin();
    for m in &mappings {
        for source in &m.sources {
            if let Some(name) = &source.extractor {
                assert!(registry.get(name).is_some(), "{}: {name}", m.target);
            }
        }
    }
}
