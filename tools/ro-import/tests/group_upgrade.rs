//! The upgrade tables (Phase 4 Task 11a, K188; `docs/phase-4/upgrade-tables.md`) against the real
//! snapshot of build 2026-12-04: the import of the eight tables the client data fills (parity, sample
//! rows, documented values), the rows the migrations content 0041 and 0045 write, and how both fit
//! together. `content.item` (14b) is imported too: the tables refer to it. The read-only checks share
//! ONE import (`common/shared.rs`; `RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_upgrade/results.rs"]
mod results;

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, count, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Column, Mapping, ValueSource, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The tables the import fills and their rows (table documents, field "Rows").
const IMPORTED: [(&str, i64); 10] = [
    // the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
    ("item", 27711),
    ("rewindable_upgrade", 65),
    ("rewindable_upgrade_material", 147),
    ("upgrade_external_booster", 28),
    ("item_cross_exchange", 13),
    ("item_cross_exchange_item", 418),
    ("item_recovery", 1),
    ("costume_rune", 5),
    ("rune_stone", 21581),
    ("rune_stone_type", 2695),
];

/// The tables the migrations fill and their rows.
const SEEDED: [(&str, i64); 5] = [
    ("upgrade_cost", 303),
    ("upgrade_enchant_scroll", 54),
    ("upgrade_material", 40),
    ("jewelry_upgrade", 41),
    // 888 start values (content 0045) less the six accessory degrades the official guide excludes (content 1000)
    ("upgrade_rate", 882),
];

const NYRA: &str = "/Game/MMO/RewindableConversion/NyraUpgrade.NyraUpgrade";
const RELIC: &str = "/Game/MMO/RewindableConversion/RelicUpgrade.RelicUpgrade";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn mapping(name: &str) -> Mapping {
    let text =
        fs::read_to_string(repository().join(format!("docs/data/mapping/{name}.toml"))).unwrap();
    parse_mapping(name, &text, &ExtractorRegistry::builtin())
        .unwrap_or_else(|e| panic!("{name}: {e:?}"))
}

/// The mappings of the group in a directory of their own, on the real snapshot.
fn options() -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for (name, _) in IMPORTED.iter().chain(&SEEDED) {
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

async fn the_import_is_complete_and_leaves_the_seeded_rows(group: &ImportedGroup) {
    let imported: BTreeMap<&str, i64> = group
        .import
        .tables
        .iter()
        .map(|t| (t.table.as_str(), t.db_rows))
        .collect();
    let expected: BTreeMap<String, i64> = IMPORTED
        .iter()
        .map(|(t, rows)| (format!("content.{t}"), *rows))
        .collect();
    assert_eq!(
        imported,
        expected.iter().map(|(t, r)| (t.as_str(), *r)).collect()
    );
    assert!(
        group.parity.complete && group.parity.is_parity(),
        "{}",
        group.parity
    );
    for (table, rows) in SEEDED {
        assert_eq!(
            count(group.db.pool(), &format!("content.{table}")).await,
            rows,
            "{table}"
        );
    }
}

/// Every item a seeded row names exists (checked references, ruling P70).
async fn every_checked_reference_holds(group: &ImportedGroup) {
    let counted: Vec<(&str, i64, Option<i64>)> = group
        .parity
        .references
        .iter()
        .map(|r| (r.table.as_str(), r.violations, r.expected))
        .collect();
    assert_eq!(
        counted.len(),
        6,
        "five tables, jewelry_upgrade twice: {counted:?}"
    );
    assert!(
        counted.iter().all(|(_, v, e)| (*v, *e) == (0, Some(0))),
        "{counted:?}"
    );
    assert!(group.parity.pending_references.is_empty());
}

/// `row_to_json` of the rows `condition` selects, in key order.
async fn rows(pool: &PgPool, table: &str, condition: &str) -> Vec<String> {
    texts(
        pool,
        &format!("SELECT row_to_json(t)::text FROM content.{table} t WHERE {condition} ORDER BY t"),
    )
    .await
}

async fn the_sample_rows_are_the_client_assets(group: &ImportedGroup) {
    let pool = group.db.pool();
    let cases: [(&str, &str, String); 11] = [
        (
            "rewindable_upgrade",
            "item_id = 620012006",
            format!(
                r#"{{"rewindable_upgrade_asset":"{NYRA}","item_id":620012006,"is_active":true,"grade":6,"next_grade":7,"booster_item_id":379258000,"success_item_id":620012007,"success_item_amount":1,"success_item_duration":1,"success_item_drop_rate":10000,"fail_item_id":620012005,"fail_item_amount":1,"fail_item_duration":1,"fail_item_drop_rate":10000}}"#
            ),
        ),
        (
            "rewindable_upgrade_material",
            "item_id = 620011006",
            format!(
                r#"{{"rewindable_upgrade_asset":"{RELIC}","item_id":620011006,"scroll_item_id":379260000,"success_rate_basis_points":5000,"booster_rate_basis_points":3000,"gold_cost":0}}"#
            ),
        ),
        (
            "upgrade_external_booster",
            "upgrade_external_booster_id = 202",
            r#"{"row_name":"EpicItemXP","upgrade_external_booster_id":202,"description":"Epic Item XP Booster","item_group_type":3,"price_type":2,"maximum_price":1000000000,"maximum_bonus":4}"#.to_owned(),
        ),
        (
            "item_cross_exchange",
            "item_cross_exchange_asset LIKE '%/CloakExchange.CloakExchange'",
            r#"{"item_cross_exchange_asset":"/Game/MMO/Blueprints/UserInterface/Emre/ItemChangerModule/ItemChangeGroups/CloakExchange/CloakExchange.CloakExchange","group_name":"Cloak Exchange","main_item_slot":112,"price_type":1,"price":100000}"#.to_owned(),
        ),
        (
            "item_cross_exchange_item",
            "item_cross_exchange_asset LIKE '%/CloakExchange.CloakExchange' AND position = 1",
            r#"{"item_cross_exchange_asset":"/Game/MMO/Blueprints/UserInterface/Emre/ItemChangerModule/ItemChangeGroups/CloakExchange/CloakExchange.CloakExchange","position":1,"item_id":810437000}"#.to_owned(),
        ),
        (
            "item_recovery",
            "true",
            r#"{"item_recovery_asset":"/Game/MMO/Blueprints/UserInterface/Emre/ItemRecoverModule/SoulBoundRecoverySystem.SoulBoundRecoverySystem","item_id":121210047,"item_flag":12,"recovered_item_id":121210046,"recovered_item_flag":0,"gold_cost":50000}"#.to_owned(),
        ),
        (
            "costume_rune",
            "coupon_item_id = 680007010",
            r#"{"coupon_item_id":680007010,"bonus_name":"HP Bonus","bonus_place":1,"useable_item_kind":252,"cost_price":0,"rune_type":3,"rune_value":75,"rune_flag":0,"limited_slot":0}"#.to_owned(),
        ),
        (
            "rune_stone",
            "rune_table = 'DT_ReforgableRune' AND rune_stone_id = 508161000",
            r#"{"rune_table":"DT_ReforgableRune","rune_stone_id":508161000,"rune_stone_name":"Reforgable Rune Upgrade","success_rate_basis_points":10000}"#.to_owned(),
        ),
        (
            "rune_stone_type",
            "rune_table = 'DT_ReforgableRune' AND rune_stone_id = 508161000 AND position = 2",
            r#"{"rune_table":"DT_ReforgableRune","rune_stone_id":508161000,"position":2,"rune_type":5,"minimum_value":1,"maximum_value":5,"drop_rate":1000,"rune_flag":2,"limited_slot":0,"expiration_time":0}"#.to_owned(),
        ),
        // the cell of the parity test (docs/phase-4/upgrade-parity.md)
        (
            "upgrade_rate",
            "(item_type, item_class, item_grade, required_item_id) = (1, 1, 6, 379221000)",
            r#""item_type":1,"item_class":1,"item_grade":6,"item_sub_grade":0,"required_item_id":379221000,"rate_basis_points":7500,"boosted_rate_basis_points":1000,"server_id":"0","row_status":"guessed","row_basis":"HDKO item_upgrade_settings, scroll 379221000 (K188); bonus: scroll 379021000 with its booster item 700002000"}"#.to_owned(),
        ),
        (
            "jewelry_upgrade",
            "(item_class, item_grade, is_degrade) = (3, 4, false)",
            r#"{"item_class":3,"item_grade":4,"is_degrade":false,"scroll_item_id":379165000,"gold_cost":200000000,"material_item_id":370021000,"material_count":8}"#.to_owned(),
        ),
    ];
    for (table, condition, expected) in &cases {
        let stored: Vec<String> = rows(pool, table, condition)
            .await
            .into_iter()
            // the row number of upgrade_rate has no meaning
            .map(|r| match r.strip_prefix(r#"{"upgrade_rate_id":"#) {
                Some(rest) => rest.split_once(',').unwrap().1.to_owned(),
                None => r,
            })
            .collect();
        assert_eq!(stored, [expected.as_str()], "{table} {condition}");
    }
}

async fn the_documented_values_hold(group: &ImportedGroup) {
    let pool = group.db.pool();
    for (sql, expected) in [
        // K188: the source flag stays in the data; the server accepts the inactive recipes
        (
            format!(
                "SELECT count(*) || ' ' || count(*) FILTER (WHERE is_active) FROM content.rewindable_upgrade WHERE rewindable_upgrade_asset = '{RELIC}'"
            ),
            "24 0",
        ),
        (
            "SELECT count(*)::text FROM content.rewindable_upgrade_material WHERE (item_id = 620012000) <> (success_rate_basis_points = 10000)".to_owned(),
            "0",
        ),
        (
            "SELECT string_agg(DISTINCT row_status, ',' ORDER BY row_status) FROM content.upgrade_rate".to_owned(),
            "guessed,observed",
        ),
        (
            "SELECT string_agg(item_grade || ':' || gold_cost, ' ' ORDER BY item_grade) FROM content.upgrade_cost WHERE scroll_item_id = 379221000".to_owned(),
            "1:800 2:1200 3:1600 4:2400 5:4800 6:8000 7:12000 8:16000 9:20000",
        ),
        (
            "SELECT string_agg(required_item_sub_grade || 'x' || n, ' ') FROM (SELECT required_item_sub_grade, count(*) n FROM content.upgrade_cost WHERE required_item_sub_grade IS NOT NULL GROUP BY 1) g".to_owned(),
            "1x16",
        ),
        // 22 of the 23 stored tables hold stones; the ten copies are not stored
        (
            "SELECT count(DISTINCT rune_table)::text FROM content.rune_stone".to_owned(),
            "22",
        ),
        (
            "SELECT string_agg(DISTINCT rune_table, ',') FROM content.rune_stone WHERE rune_table LIKE '%Expirated'".to_owned(),
            "DT_DefaultRuneValue_Expirated,DT_WeaponOneHandRuneValue_Expirated,DT_WeaponShieldRuneValue_Expirated,DT_WeaponTwoHandRuneValue_Expirated",
        ),
    ] {
        assert_eq!(texts(pool, &sql).await, [expected], "{sql}");
    }
}

/// Every seeded row, pinned: the MD5 of all rows of a table as text, one per line in byte order. The
/// expected values were computed outside the database from the sources of the rows (the output of the
/// client's functions; HDKO's ladders), so a later migration that alters any cell fails here.
async fn the_seeded_rows_are_pinned(group: &ImportedGroup) {
    for (table, expected) in [
        ("upgrade_cost", "5706e7191e0b874675d70188115d1a21"),
        ("upgrade_enchant_scroll", "fa3500c821ed140852f26e5634f98d00"),
        ("upgrade_material", "9b3035c6044b6df277fb730ac6dd7b08"),
        ("jewelry_upgrade", "bf23cf1854dc490c919f8bbbb827997b"),
        ("upgrade_rate", "09f3d549883824f6d146cba7fccb5084"),
    ] {
        let stored = texts(
            group.db.pool(),
            &format!(
                "SELECT md5(string_agg(t::text, E'\\n' ORDER BY t::text COLLATE \"C\")) FROM content.{table} t"
            ),
        )
        .await;
        assert_eq!(stored, [expected], "{table}");
    }
}

/// The six grade-up scrolls of the anvil (`upgrade_rate.md` §7c), as an SQL list.
const GRADE_SCROLLS: &str = "(379016000, 379021000, 379023000, 379024000, 379205000, 379221000)";

/// The chances the official guides state (content 1000, WP-1.2, K411): each one pinned by its rows, the
/// count of rows of each rule first (vacuum guard), then the values.
async fn the_official_chances_hold(group: &ImportedGroup) {
    let pool = group.db.pool();
    for (sql, expected) in [
        // to +2 and +3 Certain for every quality of weapons and armour (F 11848, 2022-12-28)
        (
            format!(
                "SELECT count(*) || ' ' || count(*) FILTER (WHERE rate_basis_points = 10000 AND row_status = 'observed') \
                 FROM content.upgrade_rate WHERE item_type IN (1, 2) AND item_class IN (1, 2, 3, 33) \
                 AND item_grade IN (1, 2) AND required_item_id IN {GRADE_SCROLLS}"
            ),
            "72 72",
        ),
        // Epic +2 to +3 was 79.2 % (HDKO): now Certain
        (
            "SELECT rate_basis_points || ' ' || row_status FROM content.upgrade_rate \
             WHERE (item_type, item_class, item_grade, required_item_id) = (1, 3, 2, 379016000)"
                .to_owned(),
            "10000 observed",
        ),
        // with the Arcana Scroll to +2..+5 Certain for every quality, to +6 for Common
        (
            format!(
                "SELECT count(*) || ' ' || count(*) FILTER (WHERE rate_basis_points + boosted_rate_basis_points >= 10000) \
                 FROM content.upgrade_rate WHERE item_type IN (1, 2) AND item_class IN (1, 2, 3, 33) \
                 AND (item_grade BETWEEN 1 AND 4 OR (item_class = 1 AND item_grade = 5)) AND required_item_id IN {GRADE_SCROLLS}"
            ),
            "156 156",
        ),
        // a cell below Certain is never 100 % (K411 (4): HDKO in the official order)
        (
            format!(
                "SELECT count(*)::text FROM content.upgrade_rate WHERE item_type IN (1, 2) \
                 AND item_grade BETWEEN 3 AND 9 AND required_item_id IN {GRADE_SCROLLS} AND rate_basis_points >= 10000"
            ),
            "0",
        ),
        // Common +4, +5, +6 and Unique +6, the cells the order moved
        (
            format!(
                "SELECT string_agg(DISTINCT item_class || ':' || item_grade || ':' || rate_basis_points || '+' || boosted_rate_basis_points, ' ' ORDER BY item_class || ':' || item_grade || ':' || rate_basis_points || '+' || boosted_rate_basis_points) \
                 FROM content.upgrade_rate WHERE item_type IN (1, 2) AND required_item_id IN {GRADE_SCROLLS} \
                 AND ((item_class = 1 AND item_grade BETWEEN 3 AND 5) OR (item_class = 33 AND item_grade = 5))"
            ),
            "1:3:9500+500 1:4:9500+500 1:5:8000+2000 33:5:3960+1000",
        ),
        // every refined step 25 %, 50 % with the Lucky Charm (F 20468 / F 20484)
        (
            "SELECT count(*) || ' ' || string_agg(DISTINCT rate_basis_points || '+' || boosted_rate_basis_points || ' ' || row_status, ',') \
             FROM content.upgrade_rate WHERE required_item_id = 379257000"
                .to_owned(),
            "80 2500+2500 observed",
        ),
        // the refinement always succeeds (F 20468)
        (
            "SELECT count(*) || ' ' || string_agg(DISTINCT rate_basis_points || ' ' || row_status, ',') \
             FROM content.upgrade_rate WHERE required_item_id = 379256000"
                .to_owned(),
            "16 10000 observed",
        ),
        // every enchant succeeds (F 11847)
        (
            "SELECT count(*) || ' ' || string_agg(DISTINCT rate_basis_points || ' ' || row_status, ',') \
             FROM content.upgrade_rate r WHERE EXISTS (SELECT 1 FROM content.upgrade_enchant_scroll e \
             WHERE e.scroll_item_id = r.required_item_id AND e.item_class = r.item_class)"
                .to_owned(),
            "244 10000 observed",
        ),
        // an accessory degrade only for Epic (3) and Unique (34) at +4 and +5 (F 21292)
        (
            "SELECT string_agg(item_class || ':' || item_grade, ' ' ORDER BY item_class, item_grade) \
             FROM content.upgrade_rate WHERE required_item_id IN (379167000, 379168000, 379169000)"
                .to_owned(),
            "3:4 3:5 34:4 34:5",
        ),
        // the gathering tools are not in the chart: their rows stay as content 0045 wrote them
        (
            "SELECT count(*) || ' ' || string_agg(DISTINCT row_status, ',') FROM content.upgrade_rate WHERE item_type = 4".to_owned(),
            "189 guessed",
        ),
    ] {
        assert_eq!(texts(pool, &sql).await, [expected], "{sql}");
    }
}

/// Every chance of an anvil scroll has its fee: the client offers no upgrade without one.
async fn every_anvil_chance_has_a_fee(group: &ImportedGroup) {
    let unmatched = texts(
        group.db.pool(),
        "SELECT count(*) || ' ' || count(c.gold_cost) || ' ' || count(e.gold_cost) || ' ' || count(j.gold_cost) \
         FROM content.upgrade_rate r \
         LEFT JOIN content.upgrade_cost c ON (c.scroll_item_id, c.item_class, c.item_grade) = (r.required_item_id, r.item_class, r.item_grade) \
              AND coalesce(c.required_item_sub_grade, r.item_sub_grade) = r.item_sub_grade \
         LEFT JOIN (SELECT DISTINCT item_class, scroll_item_id, gold_cost FROM content.upgrade_enchant_scroll) e \
              ON (e.scroll_item_id, e.item_class) = (r.required_item_id, r.item_class) \
         LEFT JOIN content.jewelry_upgrade j ON r.item_type = 3 \
              AND (j.scroll_item_id, j.item_class, j.item_grade) = (r.required_item_id, r.item_class, r.item_grade)",
    )
    .await;
    assert_eq!(unmatched, ["882 621 244 17"]);
}

/// The ten repeated rune tables are read, compared and listed as dropped, never silently skipped.
async fn the_rune_copies_are_on_the_dropped_list(group: &ImportedGroup) {
    for table in ["content.rune_stone", "content.rune_stone_type"] {
        let copies: u64 = group
            .parity
            .dropped
            .iter()
            .filter(|(t, d)| t == table && d.path == "exports[*].Rows")
            .map(|(_, d)| d.count)
            .sum();
        assert_eq!(copies, 10, "{table}");
    }
}

async fn a_second_import_changes_nothing(group: &ImportedGroup) {
    let seeded = |pool: PgPool| async move {
        let mut all = Vec::new();
        for (table, _) in SEEDED {
            all.push(rows(&pool, table, "true").await);
        }
        all
    };
    let pool = group.db.pool();
    let before = seeded(pool.clone()).await;
    let (_dir, options) = options();
    let again = run_import(pool, &options).await.unwrap();
    assert_eq!(again.tables.len(), IMPORTED.len());
    for table in &again.tables {
        assert_eq!(
            (table.inserted, table.updated, table.deleted),
            (0, 0, 0),
            "{}",
            table.table
        );
    }
    assert_eq!(seeded(pool.clone()).await, before);
}

#[tokio::test]
async fn read_only_checks_of_the_imported_upgrade_tables() {
    let (_dir, options) = options();
    let group = ImportedGroup::import(&options).await;
    check(
        "parity",
        the_import_is_complete_and_leaves_the_seeded_rows(&group),
    )
    .await;
    check("references", every_checked_reference_holds(&group)).await;
    check("sample rows", the_sample_rows_are_the_client_assets(&group)).await;
    check("documented values", the_documented_values_hold(&group)).await;
    check("fees", every_anvil_chance_has_a_fee(&group)).await;
    check("official chances", the_official_chances_hold(&group)).await;
    check(
        "rune copies",
        the_rune_copies_are_on_the_dropped_list(&group),
    )
    .await;
    check("pinned rows", the_seeded_rows_are_pinned(&group)).await;
    check(
        "results",
        results::every_upgradeable_item_has_one_result(&group),
    )
    .await;
    check("re-import", a_second_import_changes_nothing(&group)).await;
}

// --- the migrations ---------------------------------------------------------------------------------

/// The comment N-24 asks for: the Rise name or `server: new`, then unit and enum.
fn expected_comment(column: &Column) -> String {
    let original = match &column.value {
        ValueSource::Key { name, .. } => Some(match name.as_str() {
            "_asset" => "asset object path".to_owned(),
            "_index" => "array position".to_owned(),
            "_row" => "row key".to_owned(),
            "_table" => "DataTable name".to_owned(),
            "_value" => "array element".to_owned(),
            other => other.trim_start_matches('^').to_owned(),
        }),
        ValueSource::NotImported { original } => original.clone(),
        other => panic!("{}: {other:?}", column.target),
    };
    let mut parts =
        vec![original.map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}"))];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    // item is group 14b's
    for (name, _) in IMPORTED.iter().skip(1).chain(&SEEDED) {
        let mapping = mapping(name);
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') FROM pg_attribute \
                 WHERE attrelid = 'content.{name}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                format!(
                    "{} {} {null} | {}",
                    c.target,
                    c.ty.sql_name(),
                    expected_comment(c)
                )
            })
            .collect();
        assert_eq!(stored, designed, "{name}");
        columns += designed.len();
    }
    // vacuum guard: 14 + 6 + 7 + 5 + 3 + 6 + 4 + 10 + 9 imported, 5 + 4 + 5 + 7 + 11 seeded
    assert_eq!(columns, 64 + 32);
}

/// The SQLSTATE of the statement's error; `None` if it succeeded.
async fn refusal(pool: &PgPool, sql: &str) -> Option<String> {
    match sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
    {
        Ok(_) => None,
        Err(sqlx::Error::Database(e)) => e.code().map(|c| c.into_owned()),
        Err(other) => panic!("{sql}: {other}"),
    }
}

#[tokio::test]
async fn the_constraints_refuse_what_the_documents_exclude() {
    const UNIQUE: Option<&str> = Some("23505");
    const FOREIGN_KEY: Option<&str> = Some("23503");
    const CHECK: Option<&str> = Some("23514");
    let db = TestDb::pooled().await;
    let pool = db.pool();
    for (sql, expected) in [
        // a fee is never 0: that is a missing row
        (
            "INSERT INTO content.upgrade_cost VALUES (379221000, 1, 10, NULL, 0)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_cost VALUES (379221000, 1, 11, NULL, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_cost VALUES (379221000, 1, 10, 11, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_cost VALUES (379221000, 1, 6, 1, 1)",
            UNIQUE,
        ),
        (
            "INSERT INTO content.upgrade_cost VALUES (379221000, 1, 10, NULL, 1)",
            None,
        ),
        (
            "INSERT INTO content.upgrade_enchant_scroll VALUES (5, 210, 379022000, -1)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_enchant_scroll VALUES (3, 210, 379022000, 1)",
            UNIQUE,
        ),
        (
            "INSERT INTO content.upgrade_material VALUES (1, 1, 6, 370014000, 0)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_material VALUES (3, 1, 6, 370014000, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_material VALUES (1, 1, 11, 370014000, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.upgrade_material VALUES (1, 2, 6, 370014000, 1)",
            UNIQUE,
        ),
        (
            "INSERT INTO content.jewelry_upgrade VALUES (2, 6, false, 379159000, 1, 370020000, 0)",
            CHECK,
        ),
        (
            "INSERT INTO content.jewelry_upgrade VALUES (2, 5, false, 379159000, 0, 370020000, 0)",
            CHECK,
        ),
        (
            "INSERT INTO content.jewelry_upgrade VALUES (2, 5, false, 379159000, 1, 370020000, -1)",
            CHECK,
        ),
        (
            "INSERT INTO content.jewelry_upgrade VALUES (2, 0, false, 379159000, 1, 370020000, 0)",
            UNIQUE,
        ),
        // the imported tables refer to the items and to their parent rows
        (
            "INSERT INTO content.rewindable_upgrade VALUES ('a', 1, true, 0, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1)",
            FOREIGN_KEY,
        ),
        (
            "INSERT INTO content.rewindable_upgrade_material VALUES ('a', 1, 1, 1, 1, 1)",
            FOREIGN_KEY,
        ),
        (
            "INSERT INTO content.rewindable_upgrade_material VALUES ('a', 1, 1, 10001, 1, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.rewindable_upgrade_material VALUES ('a', 1, 1, 1, -1, 1)",
            CHECK,
        ),
        (
            "INSERT INTO content.rewindable_upgrade_material VALUES ('a', 1, 1, 1, 1, -1)",
            CHECK,
        ),
        (
            "INSERT INTO content.item_cross_exchange VALUES ('a', 'g', 1, 1, 1)",
            None,
        ),
        (
            "INSERT INTO content.item_cross_exchange_item VALUES ('a', 0, 1)",
            FOREIGN_KEY,
        ),
        (
            "INSERT INTO content.item_recovery VALUES ('a', 1, 12, 1, 0, 1)",
            FOREIGN_KEY,
        ),
        (
            "INSERT INTO content.rune_stone VALUES ('t', 1, 'n', 10001)",
            CHECK,
        ),
        (
            "INSERT INTO content.rune_stone VALUES ('t', 1, 'n', 10000)",
            None,
        ),
        (
            "INSERT INTO content.rune_stone_type VALUES ('t', 1, 0, 1, 1, 1, 1, 0, 0, 0)",
            None,
        ),
        (
            "INSERT INTO content.rune_stone_type VALUES ('t', 2, 0, 1, 1, 1, 1, 0, 0, 0)",
            FOREIGN_KEY,
        ),
    ] {
        assert_eq!(refusal(pool, sql).await.as_deref(), expected, "{sql}");
    }
}
