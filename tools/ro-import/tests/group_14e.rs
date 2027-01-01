//! Group 14e (economy), plan Task 14 Steps 5-6 (`docs/data/tables/*.md` of group 14e; approved
//! 2026-12-07, K55, K56, K59, K61, K69; ruling P59): the fifteen imported tables against the real
//! snapshot of build 2026-12-04 (parity, one sample row per table column by column, documented values,
//! enums, the display lists against their pools and items, the dropped list), the three empty designs and
//! the nine operator tables (no rows but the start values of `upgrade_rate`; an import never touches them). `content.item` (14b) is imported
//! too: the economy tables have foreign keys to it. The read-only checks share ONE import
//! (`common/shared.rs`); the migration and constraint tests keep their own databases
//! (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14e/schema.rs"]
mod schema;
#[path = "group_14e/source.rs"]
mod source;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, exec, texts};
use ro_db::PgPool;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, Mapping, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use serde_json::{Value, json};
use source::Object;
use tempfile::TempDir;

/// The mappings of the group, in the order of `_approvals.md` (event_gift is not created, K69).
const GROUP: [&str; 27] = [
    "npc_shop_item",
    "premium_type",
    "premium_exp",
    "monster_drop_info",
    "monster_drop_pool_item",
    "exchange_reward_info",
    "exchange_pool_item",
    "gathering_tool",
    "gathering_class_bonus",
    "class_reduce",
    "bonus_clamp_limit",
    "bonus_max_limit",
    "rank_reward",
    "specific_title_bonus",
    "specific_title_bonus_effect",
    "zone_bonus",
    "gathering_tool_bonus",
    "item_list",
    "upgrade_rate",
    "monster_drop_table",
    "monster_drop_slot",
    "monster_drop_group",
    "monster_drop_group_item",
    "exchange_reward",
    "exchange_reward_group",
    "exchange_reward_group_item",
    "item_drop_limit",
];

/// The imported tables: rows in the table and identical repetitions dropped (table documents, "Rows"), in build
/// 2026-12-23 (P9-460): RATE_INFO_MONSTER 3,187 (12-04: 3,706; 5 added, 524 removed), RATE_INFO_MONSTER_POOL 2,937
/// (12 removed), and game_db_GATHERING_TOOLBONUS 704 (a file builds before 2026-12-17 do not have).
const IMPORTED: [(&str, i64, i64); 16] = [
    ("content.bonus_clamp_limit", 51, 0),
    ("content.bonus_max_limit", 60, 0),
    ("content.class_reduce", 4, 0),
    ("content.exchange_pool_item", 936, 0),
    ("content.exchange_reward_info", 1695, 0),
    ("content.gathering_class_bonus", 18, 0),
    ("content.gathering_tool", 979, 0),
    ("content.gathering_tool_bonus", 704, 0),
    ("content.monster_drop_info", 3187, 0),
    ("content.monster_drop_pool_item", 2937, 0),
    ("content.npc_shop_item", 613, 2),
    ("content.premium_exp", 31, 0),
    ("content.premium_type", 9, 0),
    ("content.rank_reward", 10, 0),
    ("content.specific_title_bonus", 21, 0),
    ("content.specific_title_bonus_effect", 160, 0),
];

/// Imported with the group because its tables refer to them: the items (group 14b) and the monsters of
/// `monster_drop_info_npc_id_fkey` (group 14f; cross-group migration content 0011, ruling P64).
const REFERRED: [(&str, &str, i64); 2] = [
    // the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
    ("item", "content.item", 27711),
    // monster-info of build 2026-12-23: 1 row more than 12-04
    ("npc_template", "content.npc_template", 1099),
];

/// The empty designs (K27).
const SCHEMA_ONLY: [&str; 2] = ["content.item_list", "content.zone_bonus"];

/// Imported from a later build than this one (`first_build`, K265): the import empties them and the report expects
/// them empty. None since the tests read build 2026-12-23: `content.gathering_tool_bonus` (from 2026-12-17 on) is
/// imported.
const LATER: [&str; 0] = [];

/// The operator tables (K61, P59): never written by the import; empty but for `upgrade_rate`, whose start
/// values content 0045 writes (K188).
const OPERATOR: [&str; 9] = [
    UPGRADE_RATE,
    "content.monster_drop_table",
    "content.monster_drop_slot",
    "content.monster_drop_group",
    "content.monster_drop_group_item",
    "content.exchange_reward",
    "content.exchange_reward_group",
    "content.exchange_reward_group_item",
    "content.item_drop_limit",
];

const UPGRADE_RATE: &str = "content.upgrade_rate";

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

/// The group's mappings and the one it refers to, in a directory of their own (the full directory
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
    let expected: BTreeMap<String, (i64, i64)> = IMPORTED
        .iter()
        .map(|(t, rows, collapsed)| ((*t).to_owned(), (*rows, *collapsed)))
        .chain(
            REFERRED
                .iter()
                .map(|(_, table, rows)| ((*table).to_owned(), (*rows, 0))),
        )
        .collect();
    let imported: BTreeMap<String, (i64, i64)> = group
        .import
        .tables
        .iter()
        .map(|t| {
            assert_eq!((t.source_rows, t.diff), (t.db_rows, 0), "{}", t.table);
            (t.table.clone(), (t.db_rows, t.collapsed_rows))
        })
        .collect();
    let mut with_later = expected.clone();
    with_later.extend(LATER.iter().map(|t| ((*t).to_owned(), (0, 0))));
    assert_eq!(imported, with_later);
    assert!(group.import.build_info_updated);

    let parity = &group.parity;
    assert!(parity.complete && parity.is_parity(), "{parity}");
    let compared: BTreeMap<String, (i64, i64, i64, i64, i64, i64)> = parity
        .tables
        .iter()
        .map(|t| {
            (
                t.table.clone(),
                (
                    t.db_rows,
                    t.collapsed_rows,
                    t.diff,
                    t.missing,
                    t.extra,
                    t.changed,
                ),
            )
        })
        .collect();
    let expected: BTreeMap<String, (i64, i64, i64, i64, i64, i64)> = expected
        .iter()
        .map(|(t, (rows, collapsed))| (t.clone(), (*rows, *collapsed, 0, 0, 0, 0)))
        .collect();
    assert_eq!(compared, expected);
    assert!(parity.null_columns.is_empty(), "{:?}", parity.null_columns);
    let mut schema_only = parity.schema_only.clone();
    schema_only.sort();
    assert_eq!(schema_only, SCHEMA_ONLY);
    let later: Vec<&str> = parity
        .later_builds
        .iter()
        .map(|t| t.table.as_str())
        .collect();
    assert_eq!(later, LATER);
    for table in SCHEMA_ONLY
        .iter()
        .chain(OPERATOR.iter())
        .chain(LATER.iter())
    {
        // content 0045 seeds 888 start values; content 1000 drops the six accessory degrades the guide excludes
        let rows = if *table == UPGRADE_RATE { 882 } else { 0 };
        assert_eq!(count(group.db.pool(), table).await, rows, "{table}");
    }
}

// --- sample rows ------------------------------------------------------------------------------------

/// One sample per imported table (table documents, section 6): the table, its key values in key order,
/// and the source row (keys and file of the mapping, or built from the `bonus` list).
fn samples() -> Vec<(&'static str, Vec<i64>, Object)> {
    let snapshot = snapshot();
    let plain = |table: &'static str, key: &[(&str, i64)]| {
        let row = source::row(&snapshot, &mapping(table), key);
        (table, key.iter().map(|(_, v)| *v).collect(), row)
    };
    let mut samples = vec![
        plain(
            "npc_shop_item",
            &[("SellingGroup", 253), ("ItemNum", 389_017_000)],
        ),
        plain("premium_type", &[("Type", 2)]),
        plain("premium_exp", &[("nIndex", 7)]),
        plain("monster_drop_info", &[("id", 2276)]),
        plain("monster_drop_pool_item", &[("id", 1)]),
        plain("exchange_reward_info", &[("id", 2)]),
        plain("exchange_pool_item", &[("id", 1)]),
        plain("gathering_tool", &[("Id", 191_331_000)]),
        // build 2026-12-23: a tool with 5 % speed and 5 % experience
        plain("gathering_tool_bonus", &[("Id", 191_391_001)]),
        plain("gathering_class_bonus", &[("gathering_type", 8)]),
        plain("class_reduce", &[("_load_index", 1)]),
        plain("bonus_clamp_limit", &[("Id", 7)]),
        plain("bonus_max_limit", &[("Id", 38)]),
        plain("rank_reward", &[("Id", 14)]),
        plain("specific_title_bonus", &[("Id", 1)]),
    ];
    // (1, 7): the element with tag 7 of the bonus list of title 1, with the title's Id
    let title = source::row(&snapshot, &mapping("specific_title_bonus"), &[("Id", 1)]);
    let list: Value = serde_json::from_str(title["bonus"].as_str().unwrap()).unwrap();
    let elements: Vec<&Value> = list["titleBonuses"]
        .as_array()
        .unwrap()
        .iter()
        .filter(|e| e["tag"] == json!(7))
        .collect();
    assert_eq!(elements.len(), 1);
    let mut effect = elements[0].as_object().unwrap().clone();
    effect.insert("Id".to_owned(), json!(1));
    samples.push(("specific_title_bonus_effect", vec![1, 7], effect));
    samples
}

async fn a_sample_row_of_every_table_equals_its_source_column_by_column(group: &ImportedGroup) {
    let mut compared = 0;
    let mut tables = BTreeSet::new();
    for (table, key, row) in samples() {
        let mapping = mapping(table);
        assert_eq!(mapping.kind, Kind::Imported);
        let stored = source::stored_row(group.db.pool(), &mapping, &key).await;
        compared += source::assert_same_row(&mapping, &row, &stored);
        tables.insert(table);
    }
    assert_eq!(tables.len(), IMPORTED.len());
    // vacuum guard: every column of the sixteen tables
    // (4 + 32 + 5 + 7 + 7 + 7 + 7 + 13 + 7 + 3 + 6 + 3 + 13 + 6 + 4, and 6 of gathering_tool_bonus)
    assert_eq!(compared, 130);
}

async fn the_sample_rows_hold_the_documented_values(group: &ImportedGroup) {
    let pool = group.db.pool();
    let cases = [
        (
            "SELECT buy_price || ' ' || sell_price FROM content.npc_shop_item WHERE selling_group_id = 253 AND item_id = 389017000",
            "320 0",
        ),
        (
            "SELECT repair_discount_percent || ' ' || item_sell_percent || ' ' || gathering_different_tick_rate_seconds \
             FROM content.premium_type WHERE premium_type = 2",
            "30 10 120",
        ),
        (
            "SELECT premium_type || ' ' || minimum_level || ' ' || maximum_level || ' ' || percent FROM content.premium_exp WHERE premium_exp_id = 7",
            "2 1 30 300",
        ),
        (
            "SELECT npc_id || ' ' || item_or_pool_id || ' ' || amount || ' ' || duration || ' ' || server_id \
             FROM content.monster_drop_info WHERE monster_drop_info_id = 2276",
            "55001 650008070 1 1 0",
        ),
        (
            "SELECT monster_drop_pool_id || ' ' || item_id || ' ' || amount FROM content.monster_drop_pool_item WHERE monster_drop_pool_item_id = 1",
            "1 140450041 1",
        ),
        (
            "SELECT exchange_item_id || ' ' || item_or_pool_id || ' ' || amount FROM content.exchange_reward_info WHERE exchange_reward_info_id = 2",
            "379101000 391010000 50",
        ),
        (
            "SELECT exchange_pool_id || ' ' || item_id FROM content.exchange_pool_item WHERE exchange_pool_item_id = 1",
            "1 379016000",
        ),
        (
            "SELECT item_kind || ' ' || item_level || ' ' || player_level_minimum || ' ' || crafting_type FROM content.gathering_tool WHERE item_id = 191331000",
            "154 10 60 13",
        ),
        (
            "SELECT description || ' ' || mage_turn_speed_percent || ' ' || priest_turn_speed_percent FROM content.gathering_class_bonus WHERE gathering_type = 8",
            "Alchemy 15 10",
        ),
        (
            "SELECT string_agg(class_type || ':' || shield_defense_rate_percent, ' ' ORDER BY class_type) FROM content.class_reduce",
            "0:100 1:50 2:100 3:100",
        ),
        (
            "SELECT description || ' ' || minimum_clamp || ' ' || maximum_clamp || ' ' || minimum_clamp_percent || ' ' || maximum_clamp_percent \
             FROM content.bonus_clamp_limit WHERE bonus_type = 7",
            "MaxHpBonus -300 300 -50 50",
        ),
        (
            "SELECT description || ' ' || value FROM content.bonus_max_limit WHERE limit_type = 38",
            "Sets And Item Gold Bonus 50",
        ),
        (
            "SELECT ranking_index || ' ' || zone_id || ' ' || item_id || ' ' || item_duration || ' ' || item_flag || ' ' || drop_rate \
             FROM content.rank_reward WHERE rank_reward_id = 14",
            "3 6000 810415800 1000 10 10000",
        ),
        (
            "SELECT title || ' ' || rank_index || ' ' || rank_type || ' ' || status FROM content.specific_title_bonus WHERE specific_title_bonus_id = 1",
            "Legend_PrimaryRank 1 1 1",
        ),
        (
            "SELECT string_agg(bonus_type || ':' || value || CASE WHEN is_percent THEN '%' ELSE '' END, ' ' ORDER BY bonus_type) \
             FROM content.specific_title_bonus_effect WHERE specific_title_bonus_id = 1",
            "1:5 6:10 7:100 8:200 9:20 10:2% 17:20 18:20 19:20 22:20%",
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, [expected], "{sql}");
    }
}

// --- values -----------------------------------------------------------------------------------------

async fn enum_columns_hold_only_values_of_their_catalog_enum(group: &ImportedGroup) {
    let catalog = source::catalog_enums(&repository().join("catalog/enums"));
    let mut checked = Vec::new();
    for name in GROUP {
        let mapping = mapping(name);
        for column in &mapping.columns {
            let Some(enum_name) = &column.enum_name else {
                continue;
            };
            let values = source::values(
                catalog
                    .get(enum_name)
                    .unwrap_or_else(|| panic!("enum {enum_name} is not in the catalog")),
            );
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
    // vacuum guard: the fourteen enum columns with rows (table documents, section 2; the two of
    // gathering_tool_bonus since build 2026-12-17)
    assert_eq!(
        checked,
        [
            "content.bonus_clamp_limit.bonus_type",
            "content.bonus_max_limit.limit_type",
            "content.class_reduce.class_type",
            "content.gathering_class_bonus.gathering_type",
            "content.gathering_tool.crafting_type",
            "content.gathering_tool.item_kind",
            "content.gathering_tool.item_quality",
            "content.gathering_tool_bonus.item_kind",
            "content.gathering_tool_bonus.item_quality",
            "content.rank_reward.item_flag",
            "content.rank_reward.nation",
            "content.specific_title_bonus.rank_type",
            "content.specific_title_bonus_effect.bonus_type",
            "content.upgrade_rate.item_class",
        ]
    );
}

async fn the_class_descriptions_name_their_class(group: &ImportedGroup) {
    // class_reduce.md section 6: description = the CharacterClass name of class_type, all 4 rows
    let catalog = source::catalog_enums(&repository().join("catalog/enums"));
    let names: BTreeMap<i64, String> = catalog["CharacterClass"]
        .iter()
        .map(|(member, value)| {
            (
                *value,
                member.trim_start_matches("CharacterClass::").to_owned(),
            )
        })
        .collect();
    let rows = texts(
        group.db.pool(),
        "SELECT class_type || ' ' || description FROM content.class_reduce ORDER BY class_type",
    )
    .await;
    assert_eq!(rows.len(), 4);
    for row in rows {
        let (class, description) = row.split_once(' ').unwrap();
        assert_eq!(names[&class.parse().unwrap()], description, "{row}");
    }
}

/// `(rows, rows whose target does not exist)` of a display list, for direct items or for pools.
async fn resolved(pool: &PgPool, sql_from: &str, target_exists: &str) -> (i64, i64) {
    (
        number(pool, &format!("SELECT count(*) FROM {sql_from}")).await,
        number(
            pool,
            &format!("SELECT count(*) FROM {sql_from} AND NOT EXISTS ({target_exists})"),
        )
        .await,
    )
}

async fn the_display_lists_name_existing_items_and_pools(group: &ImportedGroup) {
    // monster_drop_info.md and exchange_reward_info.md section 3: item_or_pool_id has no foreign key;
    // above 100,000,000 an item, else a pool
    let pool = group.db.pool();
    let item = |alias: &str| {
        format!("SELECT 1 FROM content.item i WHERE i.item_id = {alias}.item_or_pool_id")
    };
    assert_eq!(
        resolved(
            pool,
            "content.monster_drop_info d WHERE d.item_or_pool_id > 100000000",
            &item("d")
        )
        .await,
        (488, 0)
    );
    assert_eq!(
        resolved(
            pool,
            "content.monster_drop_info d WHERE d.item_or_pool_id <= 100000000",
            "SELECT 1 FROM content.monster_drop_pool_item p WHERE p.monster_drop_pool_id = d.item_or_pool_id"
        )
        .await,
        // build 2026-12-23: 2,699 rows name a pool (12-04: 3,218; RATE_INFO_MONSTER lost 524 rows, gained 5)
        (2699, 5)
    );
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(DISTINCT item_or_pool_id::text, ' ') FROM content.monster_drop_info d \
             WHERE d.item_or_pool_id <= 100000000 AND NOT EXISTS (SELECT 1 FROM content.monster_drop_pool_item p \
             WHERE p.monster_drop_pool_id = d.item_or_pool_id)"
        )
        .await,
        ["11008 11011 55006"]
    );
    assert_eq!(
        resolved(
            pool,
            "content.exchange_reward_info d WHERE d.item_or_pool_id > 100000000",
            &item("d")
        )
        .await,
        (1582, 0)
    );
    assert_eq!(
        resolved(
            pool,
            "content.exchange_reward_info d WHERE d.item_or_pool_id <= 100000000",
            "SELECT 1 FROM content.exchange_pool_item p WHERE p.exchange_pool_id = d.item_or_pool_id"
        )
        .await,
        (113, 0)
    );
    // pools no display row uses: 49 of 185 monster pools (build 2026-12-23: RATE_INFO_MONSTER_POOL lost the 12
    // rows of three pools; 188 in 12-04), 18 of 49 chest pools
    let figures = [
        (
            "SELECT count(DISTINCT monster_drop_pool_id) FROM content.monster_drop_pool_item",
            185,
        ),
        (
            "SELECT count(DISTINCT p.monster_drop_pool_id) FROM content.monster_drop_pool_item p WHERE NOT EXISTS \
             (SELECT 1 FROM content.monster_drop_info d WHERE d.item_or_pool_id = p.monster_drop_pool_id)",
            49,
        ),
        (
            "SELECT count(DISTINCT exchange_pool_id) FROM content.exchange_pool_item",
            49,
        ),
        (
            "SELECT count(DISTINCT p.exchange_pool_id) FROM content.exchange_pool_item p WHERE NOT EXISTS \
             (SELECT 1 FROM content.exchange_reward_info d WHERE d.item_or_pool_id = p.exchange_pool_id)",
            18,
        ),
        // repeated rows are kept (2c): 18 monster pairs with 25 extra rows, 61 chest pairs with 133
        (
            "SELECT count(*) FROM (SELECT 1 FROM content.monster_drop_info GROUP BY npc_id, item_or_pool_id HAVING count(*) > 1) r",
            18,
        ),
        (
            "SELECT sum(n - 1) FROM (SELECT count(*) AS n FROM content.monster_drop_info GROUP BY npc_id, item_or_pool_id HAVING count(*) > 1) r",
            25,
        ),
        (
            "SELECT count(*) FROM (SELECT 1 FROM content.exchange_reward_info GROUP BY exchange_item_id, item_or_pool_id HAVING count(*) > 1) r",
            61,
        ),
        (
            "SELECT sum(n - 1) FROM (SELECT count(*) AS n FROM content.exchange_reward_info GROUP BY exchange_item_id, item_or_pool_id HAVING count(*) > 1) r",
            133,
        ),
        // monster_drop_info question 2: 141 pool rows with Amount 50..5000 and ExpirationTime 1
        (
            "SELECT count(*) FROM content.monster_drop_info WHERE item_or_pool_id <= 100000000 AND amount >= 50 \
             AND expiration_time = 1 AND monster_drop_info_id BETWEEN 3539 AND 3679",
            141,
        ),
        // npc_shop_item 2c: the list price never equals the item price
        (
            "SELECT count(*) FROM content.npc_shop_item s JOIN content.item i USING (item_id) WHERE s.buy_price = i.buy_price",
            0,
        ),
        // premium_exp: brackets of one premium kind never overlap
        (
            "SELECT count(*) FROM content.premium_exp a JOIN content.premium_exp b ON a.premium_type = b.premium_type \
             AND a.premium_exp_id < b.premium_exp_id AND a.minimum_level <= b.maximum_level AND b.minimum_level <= a.maximum_level \
             AND NOT (a.premium_type = 0 AND a.maximum_level = 0)",
            0,
        ),
        // npc_shop_item 2d.1: the highest premium sell bonus keeps every pay-back below the price
        (
            "SELECT max(item_sell_percent) FROM content.premium_type",
            15,
        ),
    ];
    for (sql, expected) in figures {
        assert_eq!(number(pool, sql).await, expected, "{sql}");
    }
    // npc_shop_item 2c: rows per list (the two repeated rows of list 1000 are collapsed)
    assert_eq!(
        texts(
            pool,
            "SELECT string_agg(selling_group_id || ':' || n, ' ' ORDER BY selling_group_id) FROM \
             (SELECT selling_group_id, count(*) AS n FROM content.npc_shop_item GROUP BY selling_group_id) g"
        )
        .await,
        ["201:42 202:40 253:13 254:36 255:70 1000:412"]
    );
}

async fn only_the_upgrade_scroll_is_a_checked_reference(group: &ImportedGroup) {
    // in this build; upgrade_rate.required_item_id (P70: a migration seeds the table); the keys to group 14f are real
    // keys of the cross-group migration (content 0011, P64)
    let ours = |table: &str| GROUP.iter().any(|g| table == format!("content.{g}"));
    let counted: Vec<(&str, i64)> = group
        .parity
        .references
        .iter()
        .filter(|r| ours(&r.table))
        .map(|r| (r.table.as_str(), r.violations))
        .collect();
    // and, since build 2026-12-17, gathering_tool_bonus.item_id (its 704 tools are items)
    assert_eq!(
        counted,
        [("content.gathering_tool_bonus", 0), (UPGRADE_RATE, 0)]
    );
    assert!(
        group
            .parity
            .pending_references
            .iter()
            .all(|r| !ours(&r.table)),
        "{:?}",
        group.parity.pending_references
    );
    // gathering_tool_bonus.item_id -> gathering_tool (K265): counted only from build 2026-12-17 on, when the
    // table has rows (`first_build`); the report of this build does not compare the table
    for name in GROUP {
        let expected = usize::from(name == "upgrade_rate" || name == "gathering_tool_bonus");
        assert_eq!(mapping(name).references.len(), expected, "{name}");
    }
}

/// `monster_drop_info_npc_id_fkey` (content 0011, P64) links an imported table to another imported one:
/// the import writes them in one transaction, the monsters first (db/order.rs), and the official rows
/// hold the key (0 of 3,187 name an unknown monster in build 2026-12-23, 0 of 3,706 in 12-04,
/// monster_drop_info.md section 3).
async fn the_monster_key_holds_and_the_monsters_are_written_first(group: &ImportedGroup) {
    let position = |table: &str| {
        group
            .import
            .tables
            .iter()
            .position(|t| t.table == table)
            .unwrap_or_else(|| panic!("{table} not imported"))
    };
    assert!(position("content.npc_template") < position("content.monster_drop_info"));
    assert_eq!(
        texts(
            group.db.pool(),
            "SELECT count(*) || ' ' || count(DISTINCT d.npc_id) || ' ' || count(n.npc_id) FROM content.monster_drop_info d \
             LEFT JOIN content.npc_template n ON n.npc_id = d.npc_id"
        )
        .await,
        // build 2026-12-23: 753 monsters (90025 and 90026 lost their rows, 70037 has new ones)
        ["3187 753 3187"]
    );
}

async fn the_dropped_list_names_the_columns_of_the_title_table(group: &ImportedGroup) {
    let dropped: BTreeMap<&str, (u64, &str)> = group
        .parity
        .dropped
        .iter()
        .filter(|(table, _)| table == "content.specific_title_bonus_effect")
        .map(|(_, d)| (d.path.as_str(), (d.count, d.reason)))
        .collect();
    let reason = "imported by content.specific_title_bonus from the same file";
    let expected: BTreeMap<&str, (u64, &str)> =
        ["description", "rank_idx", "rank_type", "status", "title"]
            .into_iter()
            .map(|path| (path, (21, reason)))
            .collect();
    assert_eq!(dropped, expected);
}

/// Rows written by hand into the tables the import never touches, one or two per table.
const HAND_ROWS: [&str; 11] = [
    "INSERT INTO content.zone_bonus VALUES (7000, 100, 100, 100)",
    "INSERT INTO content.item_list VALUES (389017000, 'hand row')",
    "INSERT INTO content.upgrade_rate VALUES (100001, 2, 1, 1, 0, 379016000, 5000, 1000, '1', 'guessed', 'hand row')",
    "INSERT INTO content.monster_drop_table VALUES (55001, 55001)",
    "INSERT INTO content.monster_drop_group VALUES (1, 'hand row')",
    "INSERT INTO content.monster_drop_slot VALUES (55001, 1, 650008070, NULL, NULL, 0), (55001, 2, NULL, 1, 100, 0)",
    "INSERT INTO content.monster_drop_group_item VALUES (1, 1, 170110501, 1, 0, 0, 1)",
    "INSERT INTO content.exchange_reward_group VALUES (1, 'hand row')",
    "INSERT INTO content.exchange_reward VALUES \
     (2, 379101000, 1, '', 0, 0, 0, 255, 391010000, NULL, 0, 50, 0, 0, 0, NULL, 10000, true), \
     (3, 379101000, 2, '', 0, 0, 0, 255, NULL, 1, NULL, NULL, 0, 0, NULL, 1, NULL, true)",
    "INSERT INTO content.exchange_reward_group_item VALUES (1, 1, 379016000, 1, 0, 0, 1)",
    "INSERT INTO content.item_drop_limit VALUES (389017000, 10, 60, 1, 60)",
];

async fn rows_of(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!("SELECT to_jsonb(t)::text FROM {table} t ORDER BY 1"),
    )
    .await
}

async fn a_second_import_changes_nothing_and_keeps_the_rows_written_by_hand(group: &ImportedGroup) {
    // last check: it writes rows into the empty tables (table documents, section 6 "Empty")
    let pool = group.db.pool();
    for sql in HAND_ROWS {
        exec(pool, sql).await;
    }
    let mut before = Vec::new();
    for table in SCHEMA_ONLY.iter().chain(OPERATOR.iter()) {
        let rows = rows_of(pool, table).await;
        // vacuum guard: every one of these tables holds a row written by hand
        assert!(!rows.is_empty(), "{table}");
        before.push(rows);
    }
    let (_dir, options) = group_options();
    let again = run_import(pool, &options).await.unwrap();
    assert_eq!(
        again.tables.len(),
        IMPORTED.len() + REFERRED.len() + LATER.len()
    );
    for table in &again.tables {
        assert_eq!(
            (table.inserted, table.updated, table.deleted),
            (0, 0, 0),
            "{}",
            table.table
        );
    }
    let mut after = Vec::new();
    for table in SCHEMA_ONLY.iter().chain(OPERATOR.iter()) {
        after.push(rows_of(pool, table).await);
    }
    assert_eq!(after, before);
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
        "class descriptions",
        the_class_descriptions_name_their_class(&group),
    )
    .await;
    check(
        "display lists",
        the_display_lists_name_existing_items_and_pools(&group),
    )
    .await;
    check(
        "checked references",
        only_the_upgrade_scroll_is_a_checked_reference(&group),
    )
    .await;
    check(
        "monster key",
        the_monster_key_holds_and_the_monsters_are_written_first(&group),
    )
    .await;
    check(
        "dropped list",
        the_dropped_list_names_the_columns_of_the_title_table(&group),
    )
    .await;
    // last: it writes rows by hand and the import bookkeeping
    check(
        "re-import",
        a_second_import_changes_nothing_and_keeps_the_rows_written_by_hand(&group),
    )
    .await;
}
