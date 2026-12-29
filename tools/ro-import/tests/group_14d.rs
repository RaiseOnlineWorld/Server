//! Group 14d (quests), plan Task 14 Steps 5-6 (`docs/data/tables/quest*.md`, `skill_quest*.md` and the
//! game tables; approved 2026-12-07, K50, K59, K61): the registry `content.quest_map`, the twelve
//! imported tables against the real snapshot of build 2026-12-04 (parity, one sample row per table
//! column by column, documented values, enums, checked references, dropped list), and the tables
//! without rows. `content.item` (14b) and `content.magic` (14c) are imported too: the quest tables
//! have foreign keys to them. The read-only checks share ONE import (`common/shared.rs`); the migration
//! and constraint tests keep their own databases (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14d/schema.rs"]
mod schema;
#[path = "group_14d/source.rs"]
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
use serde_json::{Value, json};
use source::Object;
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The mappings of the group, in approval order.
const GROUP: [&str; 23] = [
    "quest_map",
    "quest_map_former_path",
    "quest",
    "quest_registration",
    "quest_kill_task",
    "quest_kill_task_slot",
    "quest_bring_task",
    "quest_bring_task_slot",
    "quest_reward_item",
    "quest_required_equipment",
    "quest_required_premium",
    "quest_required_zone",
    "skill_quest",
    "skill_quest_cost_item",
    "quest_progress",
    "character_skill_quest",
    "player_event_timing",
    "character_quest_reset",
    "account_quest_reset",
    "quest_reset_hash",
    "quest_disabled_hash",
    "quest_offer_switch",
    "quest_rule_override",
];

/// The imported tables of the group and their rows in build 2026-12-23 (P9-460): its QUEST_MANAGER dump has 128
/// more registrations than 12-04 (799), and its pak data 140 new assets under /Game/MMO/Quests: 128 quests
/// (60 LunaskarQuest2026, 60 ProteanQuest2026, 4 Haddar, 4 Haggard: 855) and 12 NewImage packages; their
/// tasks, slots, premium rules and rewards come with them. The parity check below holds each count to the
/// snapshot.
const IMPORTED: [(&str, i64); 12] = [
    ("content.quest", 855),
    ("content.quest_bring_task", 692),
    ("content.quest_bring_task_slot", 629),
    ("content.quest_kill_task", 714),
    ("content.quest_kill_task_slot", 1606),
    ("content.quest_registration", 799),
    ("content.quest_required_equipment", 52),
    ("content.quest_required_premium", 240),
    ("content.quest_required_zone", 4),
    ("content.quest_reward_item", 1557),
    ("content.skill_quest", 140),
    ("content.skill_quest_cost_item", 280),
];

/// Imported with the group because the quest tables refer to them (groups 14b, 14c and 14f; the
/// seeded content.zone_definition of 14f exists after the migration and needs no import).
const REFERRED: [(&str, &str, i64); 3] = [
    // the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
    ("item", "content.item", 27711),
    // MAGIC of build 2026-12-23: 3 rows more than 12-04
    ("magic", "content.magic", 1894),
    // monster-info of build 2026-12-23: 1 row more than 12-04
    ("npc_template", "content.npc_template", 1099),
];

/// The tables without rows: registry history, dynamic, schema-only and the operator's tables.
const EMPTY: [&str; 10] = [
    "content.quest_map_former_path",
    "content.quest_reset_hash",
    "content.quest_disabled_hash",
    "content.quest_offer_switch",
    "content.quest_rule_override",
    "game.quest_progress",
    "game.character_skill_quest",
    "game.player_event_timing",
    "game.character_quest_reset",
    "game.account_quest_reset",
];

const QUEST_50_KILL: &str =
    "/Game/MMO/Quests/DeathValleyQuest/Lunaskar/50KillDevelop.50KillDevelop";
const QUEST_WITHOUT_ASSET: &str =
    "/Game/MMO/Quests/Haggard/Kesme/DefeatTrollBeasts.DefeatTrollBeasts";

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

/// The group's mappings and the two it refers to, in a directory of their own (the full directory
/// holds the mappings of groups whose tables and extractors do not exist yet). The snapshot is real.
fn group_options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in GROUP.iter().chain(REFERRED.iter().map(|(name, _, _)| name)) {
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

async fn number(pool: &PgPool, sql: &str) -> i64 {
    texts(pool, &format!("SELECT ({sql})::text")).await[0]
        .parse()
        .unwrap()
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
    assert!(parity.null_columns.is_empty(), "{:?}", parity.null_columns);
    for table in EMPTY {
        assert_eq!(count(group.db.pool(), table).await, 0, "{table}");
    }
}

// --- the registry -----------------------------------------------------------------------------------

async fn the_registry_numbers_every_quest_path_in_byte_order(group: &ImportedGroup) {
    let pool = group.db.pool();
    let assets = source::assets(&snapshot());
    let ids = source::expected_ids(&assets, &source::registrations(&snapshot()));
    // vacuum guard: 855 assets (build 2026-12-23) and the one path only QUEST_MANAGER names (quest_map.md
    // section 6)
    assert_eq!(ids.len(), 856);
    let stored: BTreeMap<String, i64> = texts(
        pool,
        "SELECT quest_path || ' ' || quest_id FROM content.quest_map WHERE first_build = '2026-12-23' \
         AND last_seen_build = '2026-12-23' AND removed_in_build IS NULL",
    )
    .await
    .iter()
    .map(|line| {
        let (path, id) = line.rsplit_once(' ').unwrap();
        (path.to_owned(), id.parse().unwrap())
    })
    .collect();
    assert_eq!(stored, ids);
    assert_eq!(ids[QUEST_50_KILL], 1);
    // 529 in build 2026-12-23: five of its new paths sort before it (the four of Haddar and
    // Haggard/Kesme/DefeatGloomgongs); 524 in 12-04
    assert_eq!(ids[QUEST_WITHOUT_ASSET], 529);
    // the copies: from the asset, NULL for the path without asset
    assert_eq!(
        texts(
            pool,
            "SELECT quest_id || ' ' || coalesce(name, '-') || ' ' || coalesce(quest_hash::text, '-') || ' ' \
             || coalesce(quest_nation::text, '-') FROM content.quest_map WHERE quest_id IN (1, 529) ORDER BY 1"
        )
        .await,
        [
            "1 Objectives: Kill 50 enemies daily (Chest of Development) 2003522335 1",
            "529 - - -"
        ]
    );
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.quest_map m JOIN content.quest q USING (quest_id) \
             WHERE (m.name, m.quest_hash, m.quest_nation) IS DISTINCT FROM (q.name, q.quest_hash, q.quest_nation)"
        )
        .await,
        0
    );
    // every registration resolves; only 529 has no quest row (quest_registration.md section 3)
    assert_eq!(
        texts(
            pool,
            "SELECT DISTINCT r.quest_id::text FROM content.quest_registration r \
             LEFT JOIN content.quest q USING (quest_id) WHERE q.quest_id IS NULL"
        )
        .await,
        ["529"]
    );
    let report = &group.import.registries;
    assert_eq!(report.len(), 1);
    assert_eq!(
        report[0].lines,
        [
            "new: 856 quest ids (1 .. 856), in the byte order of their paths",
            "856 paths in the build: 856 new, 0 removed, 0 moved, 856 quest ids in all",
        ]
    );
}

// --- sample rows ------------------------------------------------------------------------------------

/// The stored row of `mapping` with the key values `key` (in key order), as JSON.
async fn stored_row(pool: &PgPool, mapping: &Mapping, key: &[i64]) -> Object {
    assert_eq!(key.len(), mapping.key.len(), "{}", mapping.target);
    let condition = mapping
        .key
        .iter()
        .zip(key)
        .map(|(column, value)| format!("{column} = {value}"))
        .collect::<Vec<_>>()
        .join(" AND ");
    let row: String = sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT row_to_json(t)::text FROM {} t WHERE {condition}",
        mapping.target
    )))
    .fetch_one(pool)
    .await
    .unwrap_or_else(|e| panic!("{} {key:?}: {e}", mapping.target));
    match serde_json::from_str(&row).unwrap() {
        Value::Object(row) => row,
        other => panic!("{other}"),
    }
}

/// One sample per imported table (table documents, section 6): the table, its key values, the source
/// object and the values the extractor writes itself.
struct Sample {
    table: &'static str,
    key: Vec<i64>,
    object: Object,
    fixed: Vec<(&'static str, Value)>,
}

fn element(object: &Object, list: &str, index: usize) -> Object {
    match &object[list][index] {
        Value::Object(o) => o.clone(),
        other => panic!("{list}[{index}]: {other}"),
    }
}

fn single(key: &str, value: Value) -> Object {
    [(key.to_owned(), value)].into_iter().collect()
}

fn samples(
    assets: &source::Assets,
    ids: &BTreeMap<String, i64>,
    members: &BTreeMap<String, i64>,
) -> Vec<Sample> {
    let quest = |name: &str| (&assets.quests[name], ids[name]);
    let (fifty, fifty_id) = quest(QUEST_50_KILL);
    let (undeads, undeads_id) =
        quest("/Game/MMO/Quests/Haddar/85Quest/Kesme/SweepingUndeads.SweepingUndeads");
    let (challenger, challenger_id) =
        quest("/Game/MMO/Quests/DeathValleyQuest/Lunaskar/Challanger1.Challanger1");
    let (sigil, sigil_id) = quest(
        "/Game/MMO/Quests/DeathValleyQuest/Lunaskar/ObtainBookofDorionSigil.ObtainBookofDorionSigil",
    );
    let (rug, rug_id) = quest("/Game/MMO/Quests/DorionQuest/NewDorionToplama/BearRug.BearRug");
    let (fairy, fairy_id) =
        quest("/Game/MMO/Quests/DeathValleyQuest/Lunaskar/FairyChest.FairyChest");
    let (wheel, wheel_id) = quest(
        "/Game/MMO/Quests/DynamicWheel/Party/Lunaskar/WheelQuest10Protean.WheelQuest10Protean",
    );
    let (narun, zone_id) =
        quest("/Game/MMO/Quests/Narungard/100KillNarungardLunaskar.100KillNarungardLunaskar");
    let baton_path = "/Game/MMO/Quests/PlayerSkillQuest/LunaskarMage/BatonofFire.BatonofFire";
    let baton = &assets.skill_quests[baton_path];
    let registration = source::registrations(&snapshot())
        .into_iter()
        .find(|r| r["ID"] == json!(11))
        .unwrap();
    let registration_id = ids[registration["AssetPath"].as_str().unwrap()];
    // the first slot-item combination of the first equipment requirement, the first premium and zone
    let requirement = element(fairy, "NeedEquipments", 0);
    let (slot_value, item_value) = (
        requirement["EquipmentSlots"][0].clone(),
        requirement["ItemIDs"][0].clone(),
    );
    let premium = wheel["NeedPremiums"][0].clone();
    let premium_type = members[premium.as_str().unwrap()];
    let zone = narun["NeedZones"][0].clone();
    let slot = |object: &Object, list: &str| {
        single("SlotName", element(object, list, 0)["SlotName"][0].clone())
    };
    let asset = |id: i64| ("AssetPath", json!(id));
    vec![
        Sample {
            table: "quest",
            key: vec![fifty_id],
            object: fifty.clone(),
            fixed: vec![asset(fifty_id)],
        },
        Sample {
            table: "quest_registration",
            key: vec![11],
            object: registration,
            fixed: vec![asset(registration_id)],
        },
        Sample {
            table: "quest_kill_task",
            key: vec![undeads_id, 0],
            object: element(undeads, "KillTasks", 0),
            fixed: vec![asset(undeads_id), ("task_number", json!(0))],
        },
        Sample {
            table: "quest_kill_task_slot",
            key: vec![challenger_id, 0, 0],
            object: slot(challenger, "KillTasks"),
            fixed: vec![
                asset(challenger_id),
                ("task_number", json!(0)),
                ("slot_number", json!(0)),
            ],
        },
        Sample {
            table: "quest_bring_task",
            key: vec![sigil_id, 0],
            object: element(sigil, "BringTasks", 0),
            fixed: vec![asset(sigil_id), ("task_number", json!(0))],
        },
        Sample {
            table: "quest_bring_task_slot",
            key: vec![rug_id, 0, 0],
            object: slot(rug, "BringTasks"),
            fixed: vec![
                asset(rug_id),
                ("task_number", json!(0)),
                ("slot_number", json!(0)),
            ],
        },
        Sample {
            table: "quest_reward_item",
            key: vec![fifty_id, 0],
            object: element(fifty, "RewardsItemList", 0),
            fixed: vec![asset(fifty_id), ("reward_number", json!(0))],
        },
        Sample {
            table: "quest_required_equipment",
            key: vec![
                fairy_id,
                0,
                slot_value.as_i64().unwrap(),
                item_value.as_i64().unwrap(),
            ],
            object: single("EquipmentSlots", slot_value)
                .into_iter()
                .chain(single("ItemIDs", item_value))
                .collect(),
            fixed: vec![asset(fairy_id), ("requirement_number", json!(0))],
        },
        Sample {
            table: "quest_required_premium",
            key: vec![wheel_id, premium_type],
            object: single("NeedPremiums", premium),
            fixed: vec![asset(wheel_id)],
        },
        Sample {
            table: "quest_required_zone",
            key: vec![zone_id, zone.as_i64().unwrap()],
            object: single("NeedZones", zone),
            fixed: vec![asset(zone_id)],
        },
        Sample {
            table: "skill_quest",
            key: vec![30_162_744],
            object: baton.clone(),
            fixed: vec![("AssetPath", json!(baton_path))],
        },
        Sample {
            table: "skill_quest_cost_item",
            key: vec![30_162_744, 1, 0],
            object: element(baton, "RewardItem", 0),
            fixed: vec![
                ("SkillId", json!(30_162_744)),
                ("item_group", json!(1)),
                ("item_number", json!(0)),
            ],
        },
    ]
}

async fn a_sample_row_of_every_table_equals_its_source_column_by_column(group: &ImportedGroup) {
    let assets = source::assets(&snapshot());
    let ids = source::expected_ids(&assets, &source::registrations(&snapshot()));
    let members = source::catalog_members(&repository().join("catalog/enums"));
    let mut compared = 0;
    let mut tables = BTreeSet::new();
    for sample in samples(&assets, &ids, &members) {
        let mapping = mapping(sample.table);
        let expected =
            source::expected_row(&mapping, &sample.object, &sample.fixed, &members, &ids);
        let stored = stored_row(group.db.pool(), &mapping, &sample.key).await;
        compared += source::assert_same_row(&mapping, &expected, &stored);
        tables.insert(sample.table);
    }
    assert_eq!(tables.len(), IMPORTED.len());
    // vacuum guard: every column of the twelve tables (43 + 8 + 18 + 4 + 5 + 4 + 9 + 4 + 2 + 2 + 7 + 5)
    assert_eq!(compared, 111);
}

async fn the_sample_rows_hold_the_documented_values(group: &ImportedGroup) {
    let pool = group.db.pool();
    let cases = [
        (
            "SELECT minimum_level || ' ' || maximum_level || ' ' || repeat_hours || ' ' || quest_nation || ' ' || regional_limit \
             || ' ' || quest_hash || ' ' || is_party || ' ' || is_all_item_give FROM content.quest WHERE quest_id = 1",
            "74 76 9 1 1 2003522335 false true",
        ),
        (
            "SELECT server_id || ' ' || zone_base_id || ' ' || npc_id || ' ' || nation || ' ' || quest_type || ' ' || status || ' ' || m.quest_path \
             FROM content.quest_registration r JOIN content.quest_map m USING (quest_id) WHERE quest_registration_id = 11",
            "0 7000 7102 2 2 1 /Game/MMO/Quests/DorionRework/ProteanChats/ChampionsAscent.ChampionsAscent",
        ),
        (
            "SELECT string_agg(number_of_kills || '/' || number_of_kills_rogue_class_assassin, ' ' ORDER BY task_number) \
             FROM content.quest_kill_task k JOIN content.quest_map m USING (quest_id) WHERE m.quest_path = '/Game/MMO/Quests/Haddar/85Quest/Kesme/SweepingUndeads.SweepingUndeads'",
            // build 2026-12-23 sets every count of the quest to 10 (12-04: "20/16 20/20 20/20")
            "10/10 10/10 10/10",
        ),
        (
            "SELECT slot_name FROM content.quest_kill_task_slot s JOIN content.quest_map m USING (quest_id) \
             WHERE m.quest_path = '/Game/MMO/Quests/DeathValleyQuest/Lunaskar/Challanger1.Challanger1' AND task_number = 0 AND slot_number = 0",
            "LunaskarBael",
        ),
        (
            "SELECT item_id || ' ' || amount_to_bring FROM content.quest_bring_task b JOIN content.quest_map m USING (quest_id) \
             WHERE m.quest_path = '/Game/MMO/Quests/DeathValleyQuest/Lunaskar/ObtainBookofDorionSigil.ObtainBookofDorionSigil' AND task_number = 0",
            "910253000 7",
        ),
        (
            "SELECT slot_name FROM content.quest_bring_task_slot s JOIN content.quest_map m USING (quest_id) \
             WHERE m.quest_path = '/Game/MMO/Quests/DorionQuest/NewDorionToplama/BearRug.BearRug' AND task_number = 0 AND slot_number = 0",
            "HornedBear_7",
        ),
        (
            "SELECT item_id || ' ' || amount || ' ' || give_flag FROM content.quest_reward_item WHERE quest_id = 1 AND reward_number = 0",
            "385070000 1 10",
        ),
        (
            "SELECT string_agg(premium_type::text, ' ' ORDER BY premium_type) FROM content.quest_required_premium p \
             JOIN content.quest_map m USING (quest_id) WHERE m.quest_path = '/Game/MMO/Quests/DynamicWheel/Party/Lunaskar/WheelQuest10Protean.WheelQuest10Protean'",
            "3 4 5 6",
        ),
        (
            "SELECT min(equipment_slot) || ' ' || max(equipment_slot) || ' ' || min(item_id) FROM content.quest_required_equipment e              JOIN content.quest_map m USING (quest_id) WHERE m.quest_path = '/Game/MMO/Quests/DeathValleyQuest/Lunaskar/FairyChest.FairyChest'              AND requirement_number = 0",
            "21 21 620012034",
        ),
        (
            "SELECT string_agg(zone_id::text, ' ') FROM content.quest_required_zone z JOIN content.quest_map m USING (quest_id)              WHERE m.quest_path = '/Game/MMO/Quests/Narungard/100KillNarungardLunaskar.100KillNarungardLunaskar'",
            "5000",
        ),
        (
            "SELECT asset_path || ' ' || quest_nation || ' ' || quest_class_player || ' ' || quest_player_level || ' ' || gold_cost \
             FROM content.skill_quest WHERE magic_id = 30162744",
            "/Game/MMO/Quests/PlayerSkillQuest/LunaskarMage/BatonofFire.BatonofFire 1 110 82 20000000",
        ),
        (
            "SELECT string_agg(item_group || ':' || item_id || 'x' || amount, ' ' ORDER BY item_group) \
             FROM content.skill_quest_cost_item WHERE magic_id = 30162744",
            "1:389044000x20 2:389045000x1",
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, [expected], "{sql}");
    }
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
    // vacuum guard: the nine enum columns with rows (table documents, section 6)
    assert_eq!(
        checked,
        [
            "content.quest.quest_nation",
            "content.quest.quest_system_type",
            "content.quest.regional_limit",
            "content.quest_map.quest_nation",
            "content.quest_registration.nation",
            "content.quest_required_premium.premium_type",
            "content.quest_reward_item.give_flag",
            "content.skill_quest.quest_class_player",
            "content.skill_quest.quest_nation",
        ]
    );
}

async fn checked_references_reproduce_the_documented_counts(group: &ImportedGroup) {
    let ours = |table: &str| GROUP.iter().any(|g| table == format!("content.{g}"));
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
    // vacuum guard: the four references of the table documents
    assert_eq!(counted.len() + pending.len(), 4);
    for reference in &counted {
        assert!(
            reference.expected.is_some() && reference.matches_expectation(),
            "{reference:?}"
        );
    }
    let counts: Vec<(&str, i64, &[String])> = counted
        .iter()
        .map(|r| (r.table.as_str(), r.violations, r.values.as_slice()))
        .collect();
    // quest_registration.md section 3: the 631 non-zero NPC ids are templates;
    // quest_required_zone.md section 3: both zones (5000, 7500) are seeded zone definitions
    assert_eq!(
        counts,
        [
            ("content.quest", 0, &[][..]),
            ("content.quest_bring_task", 1, &["120110001".to_owned()][..]),
            ("content.quest_registration", 0, &[][..]),
            ("content.quest_required_zone", 0, &[][..]),
        ]
    );
    assert!(pending.is_empty(), "{pending:?}");
}

async fn the_dropped_list_covers_every_other_export(group: &ImportedGroup) {
    let dropped: BTreeMap<&str, u64> = group
        .parity
        .dropped
        .iter()
        .filter(|(table, _)| table == "content.quest")
        .map(|(_, d)| (d.path.as_str(), d.count))
        .collect();
    // build 2026-12-23: 4024 exports of 67 other types in 40 widget packages (the 12 NewImage packages are new;
    // 12-04: 4002, 65, 28); the 995 quest and skill quest exports (855 + 140)
    assert_eq!(dropped["exports[*]"], 4024);
    assert_eq!(dropped["exports[*].Flags"], 995);
    assert_eq!(dropped["exports[*].Class"], 995);
    assert_eq!(dropped["exports[*].Properties.Name.LocalizedString"], 855);
}

async fn a_second_import_of_the_same_build_changes_nothing(group: &ImportedGroup) {
    let (_dir, options) = group_options();
    let before = texts(
        group.db.pool(),
        "SELECT xmin::text FROM content.quest_map ORDER BY quest_id",
    )
    .await;
    let again = run_import(group.db.pool(), &options).await.unwrap();
    for table in &again.tables {
        assert_eq!(
            (table.inserted, table.updated, table.deleted),
            (0, 0, 0),
            "{}",
            table.table
        );
    }
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT xmin::text FROM content.quest_map ORDER BY quest_id"
        )
        .await,
        before
    );
    assert_eq!(
        again.registries[0].lines,
        ["856 paths in the build: 0 new, 0 removed, 0 moved, 856 quest ids in all"]
    );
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
        "registry",
        the_registry_numbers_every_quest_path_in_byte_order(&group),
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
        the_dropped_list_covers_every_other_export(&group),
    )
    .await;
    // last: it writes the import bookkeeping (no content changes)
    check(
        "re-import",
        a_second_import_of_the_same_build_changes_nothing(&group),
    )
    .await;
}
