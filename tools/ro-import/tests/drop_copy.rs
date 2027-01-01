//! The drop copy (`ro-import copy-drops`, K61, K79) and the report `drop_coverage` against the real
//! snapshot of build 2026-12-04 (`monster_drop_slot.md` 2d/2e, `exchange_reward.md` 2c): the counts
//! of the documents, sample rows, a full row-by-row comparison with the display lists (the K172
//! placeholder chances and weights included), a second copy that writes nothing, operator values that
//! survive every copy (the placeholder never replaces one), refusal of differing rows without
//! `--overwrite`, what `--overwrite` replaces and blocks, and that the copy takes the chance file of
//! the build its lists were imported from (Phase 5 Task 1c).
//!
//! The scenario is one test on one import (the import of `content.item` takes minutes): each step
//! builds on the database the previous one left. `RO_TEST_DB_URL` is mandatory.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::print_stdout,
    reason = "test helpers; the reports are printed for a failing run"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use common::shared::{ImportedGroup, check};
use common::{BUILD, build, exec, texts, wait_until_blocked};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::drops::{
    ChestWeights, CopyOptions, CopyReport, DropError, run_drop_copy, run_drop_coverage,
};
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_import::{IMPORT_LOCK_KEY, ImportOptions};
use tempfile::TempDir;

/// The display lists, the item table their lots refer to and the monster table of
/// `monster_drop_info_npc_id_fkey` (cross-group migration content 0011, ruling P64).
const IMPORTED: [&str; 6] = [
    "item",
    "npc_template",
    "monster_drop_info",
    "monster_drop_pool_item",
    "exchange_reward_info",
    "exchange_pool_item",
];

/// The seven tables the copy writes, in write order.
const OPERATOR: [&str; 7] = [
    "content.monster_drop_group",
    "content.monster_drop_group_item",
    "content.monster_drop_table",
    "content.monster_drop_slot",
    "content.exchange_reward_group",
    "content.exchange_reward_group_item",
    "content.exchange_reward",
];

/// Rows per operator table after the first copy (`monster_drop_slot.md` 2d, `exchange_reward.md` 2c,
/// K61), in build 2026-12-23 (P9-460): 185 monster pools + 3 missing pools (11008, 11011, 55006) = 188
/// groups, 49 chest groups (237 groups); 2,937 + 936 = 3,873 members; 753 monsters with a list; 3,187 slots;
/// 1,695 chest candidates (12-04: 191, 240, 3,885, 754, 3,706).
const FIRST_COPY: [(&str, usize); 7] = [
    ("content.monster_drop_group", 188),
    ("content.monster_drop_group_item", 2937),
    ("content.monster_drop_table", 753),
    ("content.monster_drop_slot", 3187),
    ("content.exchange_reward_group", 49),
    ("content.exchange_reward_group_item", 936),
    ("content.exchange_reward", 1695),
];

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn options() -> (TempDir, ImportOptions) {
    options_of(BUILD)
}

/// The import of [`IMPORTED`] from the snapshot of `build_id`.
fn options_of(build_id: &str) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in IMPORTED {
        let file = format!("{name}.toml");
        fs::copy(
            repository().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap();
    }
    let options = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build(build_id),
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

/// One digest per operator table, so a step can prove it changed nothing.
async fn fingerprints(pool: &PgPool) -> Vec<String> {
    let mut all = Vec::new();
    for table in OPERATOR {
        all.extend(
            texts(
                pool,
                &format!(
                    "SELECT count(*) || ':' || coalesce(md5(string_agg(t::text, '|' ORDER BY t::text)), '') FROM {table} t"
                ),
            )
            .await,
        );
    }
    all
}

/// (table, seed rows, unchanged, inserted, replaced, different left, missing left, blocked, kept).
type Outcome = (
    &'static str,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
    usize,
);

fn outcomes(report: &CopyReport) -> Vec<Outcome> {
    report
        .tables
        .iter()
        .map(|t| {
            (
                t.table,
                t.seed_rows,
                t.same,
                t.inserted,
                t.replaced,
                t.left_different.len(),
                t.left_missing.len(),
                t.blocked.len(),
                t.kept_extra.len(),
            )
        })
        .collect()
}

async fn copy(pool: &PgPool, overwrite: bool) -> CopyReport {
    let report = run_drop_copy(pool, &CopyOptions { overwrite })
        .await
        .unwrap();
    println!("{report}");
    report
}

#[tokio::test]
async fn the_copy_fills_the_operator_tables_once_and_never_clobbers_operator_edits() {
    let (_dir, options) = options();
    let group = ImportedGroup::import(&options).await;
    assert!(group.parity.is_parity(), "{}", group.parity);
    let pool = group.db.pool();
    check("coverage before the copy", coverage_before_the_copy(pool)).await;
    check("first copy", first_copy(pool)).await;
    check("copied sample rows", copied_sample_rows(pool)).await;
    check(
        "every copied row equals its display row",
        every_copied_row_equals_its_display_row(pool),
    )
    .await;
    check(
        "every slot holds its official chance",
        every_slot_holds_its_official_chance_or_never_fires(pool),
    )
    .await;
    check("coverage after the copy", coverage_after_the_copy(pool)).await;
    check(
        "second copy writes nothing",
        second_copy_writes_nothing(pool),
    )
    .await;
    check(
        "operator values and additions survive a copy",
        operator_values_and_additions_survive_a_copy(pool),
    )
    .await;
    check(
        "differing rows are refused without overwrite",
        differing_rows_are_refused_without_overwrite(pool),
    )
    .await;
    check(
        "overwrite replaces copied columns and keeps operator values",
        overwrite_replaces_copied_columns_and_keeps_operator_values(pool),
    )
    .await;
    check(
        "a monster linked to another table is the operator's",
        a_monster_linked_to_another_table_is_the_operators(pool),
    )
    .await;
    check(
        "the copy takes the chances of its lists' build",
        the_copy_takes_the_chances_of_its_lists_build(pool),
    )
    .await;
    check(
        "the report reads after a running import",
        the_report_reads_after_a_running_import(pool),
    )
    .await;
}

async fn coverage_before_the_copy(pool: &PgPool) {
    let report = run_drop_coverage(pool).await.unwrap();
    let (m, c) = (&report.monsters, &report.chests);
    // the 753 monsters with a list in build 2026-12-23 (12-04: 754; 90025 and 90026 lost theirs, 70037 has one)
    assert_eq!((m.listed, m.no_drop_table.len()), (753, 753));
    assert_eq!((c.listed, c.no_drop_table.len()), (48, 48));
    assert!(m.without_chance.is_empty() && c.without_chance.is_empty());
    assert!(m.unnamed_groups.is_empty() && m.empty_groups.is_empty());
    assert_eq!(
        m.missing_pools,
        BTreeMap::from([(11008, 2), (11011, 2), (55006, 1)])
    );
    assert!(c.missing_pools.is_empty());
}

async fn first_copy(pool: &PgPool) {
    for table in OPERATOR {
        assert_eq!(
            number(pool, &format!("SELECT count(*) FROM {table}")).await,
            0
        );
    }
    let report = copy(pool, false).await;
    let expected: Vec<Outcome> = FIRST_COPY
        .iter()
        .map(|(t, n)| (*t, *n, 0, *n, 0, 0, 0, 0, 0))
        .collect();
    assert_eq!(outcomes(&report), expected);
    assert!(report.matches());
    for (table, rows) in FIRST_COPY {
        let rows = i64::try_from(rows).unwrap();
        assert_eq!(
            number(pool, &format!("SELECT count(*) FROM {table}")).await,
            rows,
            "{table}"
        );
    }
    // K61: 237 groups with 3,873 members (build 2026-12-23)
    assert_eq!(
        number(pool, "SELECT (SELECT count(*) FROM content.monster_drop_group) + (SELECT count(*) FROM content.exchange_reward_group)").await,
        237
    );
    assert_eq!(
        number(pool, "SELECT (SELECT count(*) FROM content.monster_drop_group_item) + (SELECT count(*) FROM content.exchange_reward_group_item)").await,
        3873
    );
}

async fn copied_sample_rows(pool: &PgPool) {
    let cases: [(&str, &[&str]); 9] = [
        (
            "SELECT drop_table_id::text FROM content.monster_drop_table WHERE npc_id = 55001",
            &["55001"],
        ),
        // monster_drop_info 2275..2281 (sample row 2276 is slot 2); nobody measured them: each holds the guessed
        // chance of the K400 calibration (fitted-chances.csv; the values: every_slot_holds_its_official_chance_or_never_fires)
        (
            "SELECT slot_number || ' ' || coalesce(item_id::text, '-') || ' ' || coalesce(drop_group_id::text, '-') || ' ' \
             || coalesce((drop_rate > 0)::text, 'NULL') || ' ' || rune_type FROM content.monster_drop_slot WHERE drop_table_id = 55001 ORDER BY slot_number",
            &[
                "1 - 55001 true 0",
                "2 650008070 - true 0",
                "3 650008070 - true 0",
                "4 650008070 - true 0",
                "5 650008010 - true 0",
                "6 650008010 - true 0",
                "7 - 55501 true 0",
            ],
        ),
        // the 5 slots naming the 3 pools the client lacks
        (
            "SELECT drop_table_id || ' ' || slot_number || ' ' || drop_group_id FROM content.monster_drop_slot \
             WHERE drop_group_id IN (11008, 11011, 55006) ORDER BY drop_table_id",
            // build 2026-12-23 drops one earlier row from each of the four lists (12-04: slots 8, 8, 10, 9)
            &[
                "40051 7 11011",
                "40053 7 11011",
                "55006 1 55006",
                "60006 9 11008",
                "60007 8 11008",
            ],
        ),
        (
            "SELECT g.drop_group_id || ' ' || (g.description LIKE 'Rise pool ' || g.drop_group_id || ' is named by content.monster_drop_info but has no member%') \
             FROM content.monster_drop_group g WHERE g.description IS NOT NULL ORDER BY g.drop_group_id",
            &["11008 true", "11011 true", "55006 true"],
        ),
        // monster_drop_pool_item 0, 1, 2 (sample row 1 is member 2); pool 1 has 160 members, so the
        // K172 placeholder weights are 63 for members 1..80 and 62 for members 81..160
        (
            "SELECT member_number || ' ' || item_id || ' ' || amount || ' ' || duration || ' ' || expiration_time || ' ' || weight \
             FROM content.monster_drop_group_item WHERE drop_group_id = 1 AND member_number IN (1, 2, 3, 80, 81, 160) ORDER BY member_number",
            &[
                "1 170110501 1 0 0 63",
                "2 140450041 1 0 0 63",
                "3 140450042 1 0 0 63",
                "80 330150073 1 0 0 63",
                "81 241005512 1 0 0 62",
                "160 180150513 1 0 0 62",
            ],
        ),
        // exchange_reward_info 2: an item candidate with its attributes, the neutral conditions and the
        // K294 equal weight (weight 1, no chance)
        (
            "SELECT required_item_id || ' ' || slot_number || ' ' || item_id || ' ' || coalesce(drop_group_id::text, '-') || ' ' \
             || item_count || ' ' || item_duration || ' ' || item_expiration || ' [' || group_description || '] ' || zone_id || ' ' \
             || nation || ' ' || level_minimum || ' ' || level_maximum || ' ' || rune_type || ' ' || item_flag || ' ' \
             || coalesce(weight::text, 'NULL') || ' ' || coalesce(chance_basis_points::text, 'NULL') || ' ' || is_active \
             FROM content.exchange_reward WHERE exchange_reward_id = 2",
            &["379101000 2 391010000 - 50 0 0 [] 0 0 0 255 0 0 1 NULL true"],
        ),
        // exchange_reward_info 779: a group row with Amount 0, attributes not carried (K33, K76)
        (
            "SELECT required_item_id || ' ' || slot_number || ' ' || coalesce(item_id::text, '-') || ' ' || drop_group_id || ' ' \
             || coalesce(item_count::text, 'NULL') || ' ' || coalesce(item_duration::text, 'NULL') || ' ' || coalesce(item_expiration::text, 'NULL') \
             FROM content.exchange_reward WHERE exchange_reward_id = 779",
            &["385053000 1 - 1001 NULL NULL NULL"],
        ),
        // exchange_reward_info 1147: an item with an expiry in minutes
        (
            "SELECT item_id || ' ' || item_count || ' ' || item_duration || ' ' || item_expiration FROM content.exchange_reward WHERE exchange_reward_id = 1147",
            &["810431000 1 1 4320"],
        ),
        // exchange_pool_item 1 (sample row)
        (
            "SELECT member_number || ' ' || item_id || ' ' || weight FROM content.exchange_reward_group_item WHERE drop_group_id = 1 AND member_number = 1",
            &["1 379016000 1"],
        ),
    ];
    let mut compared = 0;
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
        compared += expected.len();
    }
    // vacuum guard
    assert_eq!(compared, 26);
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.monster_drop_group WHERE description IS NULL"
        )
        .await,
        // the 185 pools of build 2026-12-23 (the three missing pools' groups carry their note)
        185
    );
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.exchange_reward_group WHERE description IS NULL"
        )
        .await,
        49
    );
}

async fn every_copied_row_equals_its_display_row(pool: &PgPool) {
    let cases = [
        (
            "SELECT count(*) FROM content.monster_drop_table WHERE drop_table_id = npc_id \
             AND npc_id IN (SELECT npc_id FROM content.monster_drop_info)",
            753,
        ),
        (
            "SELECT count(*) FROM (SELECT npc_id, item_or_pool_id, \
                 row_number() OVER (PARTITION BY npc_id ORDER BY monster_drop_info_id) AS n FROM content.monster_drop_info) d \
             JOIN content.monster_drop_slot s ON s.drop_table_id = d.npc_id AND s.slot_number = d.n \
             WHERE CASE WHEN d.item_or_pool_id > 100000000 THEN s.item_id = d.item_or_pool_id AND s.drop_group_id IS NULL \
                        ELSE s.drop_group_id = d.item_or_pool_id AND s.item_id IS NULL END \
               AND s.drop_rate IS NOT NULL AND s.rune_type = 0",
            3187,
        ),
        // the K172 placeholder weights: the pool's 10,000 cells split over its members (at most 160
        // here, so every member is one the lottery reads), the first 10,000 mod n one cell more
        (
            "SELECT count(*) FROM (SELECT p.*, row_number() OVER (PARTITION BY monster_drop_pool_id ORDER BY monster_drop_pool_item_id) AS n, \
                     count(*) OVER (PARTITION BY monster_drop_pool_id) AS members \
                 FROM content.monster_drop_pool_item p) p \
             JOIN content.monster_drop_group_item g ON g.drop_group_id = p.monster_drop_pool_id AND g.member_number = p.n \
             WHERE (g.item_id, g.amount, g.duration, g.expiration_time, g.weight) \
                 = (p.item_id, p.amount, p.duration, p.expiration_time, \
                    (10000 / p.members + CASE WHEN p.n <= 10000 % p.members THEN 1 ELSE 0 END)::integer)",
            2937,
        ),
        // so every one of the 185 groups with members fills exactly the lottery's 10,000 cells
        (
            "SELECT count(*) FROM (SELECT drop_group_id FROM content.monster_drop_group_item \
                 GROUP BY drop_group_id HAVING sum(weight) = 10000) g",
            185,
        ),
        // the condition columns of content 0022 carry their defaults, "no condition" (K144): the copy
        // names its columns, so the defaults fill them (monster_drop_group_item.md 2)
        (
            "SELECT count(*) FROM content.monster_drop_group_item \
             WHERE (zone_id, nation, level_minimum, level_maximum, minimum_party_size, minimum_gear_score, \
                    minimum_action_points, item_flag, rune_type, is_active) = (0, 0, 0, 0, 0, 0, 0, 0, 0, true)",
            2937,
        ),
        (
            "SELECT count(*) FROM (SELECT p.*, row_number() OVER (PARTITION BY exchange_pool_id ORDER BY exchange_pool_item_id) AS n \
                 FROM content.exchange_pool_item p) p \
             JOIN content.exchange_reward_group_item g ON g.drop_group_id = p.exchange_pool_id AND g.member_number = p.n \
             WHERE (g.item_id, g.amount, g.duration, g.expiration_time, g.weight) = (p.item_id, p.amount, p.duration, p.expiration_time, 1)",
            936,
        ),
        (
            "SELECT count(*) FROM (SELECT d.*, row_number() OVER (PARTITION BY exchange_item_id ORDER BY exchange_reward_info_id) AS n \
                 FROM content.exchange_reward_info d) d \
             JOIN content.exchange_reward r ON r.exchange_reward_id = d.exchange_reward_info_id \
             WHERE r.required_item_id = d.exchange_item_id AND r.slot_number = d.n \
               AND CASE WHEN d.item_or_pool_id > 100000000 \
                        THEN (r.item_id, r.item_count, r.item_duration, r.item_expiration) = (d.item_or_pool_id, d.amount, d.duration, d.expiration_time) \
                             AND r.drop_group_id IS NULL \
                        ELSE r.drop_group_id = d.item_or_pool_id AND num_nonnulls(r.item_id, r.item_count, r.item_duration, r.item_expiration) = 0 END \
               AND (r.group_description, r.zone_id, r.nation, r.level_minimum, r.level_maximum, r.rune_type, r.item_flag, r.is_active) \
                   = ('', 0, 0, 0, 255, 0, 0, true) \
               AND r.weight = 1 AND r.chance_basis_points IS NULL AND r.verified_on IS NULL",
            1690,
        ),
        // the Christmas wing box: one of five by the published chances (K243 (4))
        (
            "SELECT count(*) FROM content.exchange_reward r \
             JOIN (VALUES (1293, 35), (1294, 30), (1295, 20), (1296, 10), (1297, 5)) AS v(id, weight) ON v.id = r.exchange_reward_id \
             WHERE r.required_item_id = 385159000 AND r.weight = v.weight AND r.chance_basis_points IS NULL AND r.verified_on IS NULL",
            5,
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(number(pool, sql).await, expected, "{sql}");
    }
}

/// K238, K239: a copied slot holds the chance and the day of the chance file of its lists' build
/// (`data/official-values/build-2026-12-17/drop-chances.csv` for 2026-12-23: the measured, decided and placeholder
/// chances and the K400 calibration's fits), every other slot 0 and no day; and every chance of the older file
/// (`data/official-values/drop-chances.csv`, slots of 2026-12-04) stands on the slot its item or group moved to.
async fn every_slot_holds_its_official_chance_or_never_fires(pool: &PgPool) {
    let cells = |line: &str| line.split(',').take(6).collect::<Vec<_>>().join(",");
    let file = |name: &str| fs::read_to_string(repository().join(name)).unwrap();
    let mut expected: Vec<String> = file("data/official-values/build-2026-12-17/drop-chances.csv")
        .lines()
        .skip(1)
        .map(cells)
        .filter(|row| !row.ends_with(",0,"))
        .collect();
    let mut stored: Vec<String> = texts(
        pool,
        "SELECT concat_ws(',', drop_table_id, slot_number, coalesce(item_id::text, ''), \
             coalesce(drop_group_id::text, ''), drop_rate, coalesce(verified_on::text, '')) \
         FROM content.monster_drop_slot WHERE drop_rate <> 0 OR verified_on IS NOT NULL",
    )
    .await;
    expected.sort_unstable();
    stored.sort_unstable();
    // vacuum guard: the K400 fits alone are more than 1000
    assert!(expected.len() > 1000, "{}", expected.len());
    assert_eq!(stored, expected);
    // The older file names its slots by the lists of build 2026-12-04; the copy puts each chance on the slot that holds
    // its item or group in the lists of 2026-12-23 (Narun's 379101000 of 30001 is slot 3, not 4), and content 9002
    // re-keys the chip of 62002 (800653000 of 2026-12-04 is 800655000 from 2026-12-17 on).
    let without_slot = |row: &str| {
        let fields: Vec<&str> = row.split(',').collect();
        let mut kept: Vec<&str> = fields.iter().take(6).copied().collect();
        kept.remove(1);
        if kept[..2] == ["62002", "800653000"] {
            kept[1] = "800655000";
        }
        kept.join(",")
    };
    let moved: BTreeSet<String> = stored.iter().map(|row| without_slot(row)).collect();
    let older: Vec<String> = file("data/official-values/drop-chances.csv")
        .lines()
        .skip(1)
        .map(cells)
        .filter(|row| !row.ends_with(",0,"))
        .map(|row| without_slot(&row))
        .collect();
    assert!(older.len() > 100, "vacuum guard: {}", older.len());
    let lost: Vec<&String> = older.iter().filter(|row| !moved.contains(*row)).collect();
    assert!(
        lost.is_empty(),
        "chances of the older file on no slot: {lost:?}"
    );
}

async fn coverage_after_the_copy(pool: &PgPool) {
    let report = run_drop_coverage(pool).await.unwrap();
    println!("{report}");
    let m = &report.monsters;
    // the 753 monsters with a list in build 2026-12-23
    assert_eq!(m.listed, 753);
    assert!(m.shown_cannot_drop.is_empty(), "{:?}", m.shown_cannot_drop);
    assert!(m.drops_not_shown.is_empty(), "{:?}", m.drops_not_shown);
    assert!(m.attribute_differences.is_empty());
    assert!(m.no_drop_table.is_empty());
    // every copied slot holds a chance (0 = never, K238), so none waits for one (NULL)
    assert!(m.without_chance.is_empty(), "{:?}", m.without_chance);
    assert_eq!(
        m.missing_pools,
        BTreeMap::from([(11008, 2), (11011, 2), (55006, 1)])
    );
    assert!(m.unused_drop_tables.is_empty());
    // 185 pools in build 2026-12-23, 136 of them named by a slot (`monster_drop_slot.md` 2e; 12-04: 188, 139)
    assert_eq!(m.unnamed_groups.len(), 49);
    assert_eq!(
        m.empty_groups.iter().copied().collect::<Vec<_>>(),
        [11008, 11011, 55006]
    );
    assert!(m.weights.is_empty());
    let c = &report.chests;
    assert_eq!(c.listed, 48);
    assert!(c.shown_cannot_drop.is_empty() && c.drops_not_shown.is_empty());
    assert!(c.attribute_differences.is_empty());
    assert!(c.no_drop_table.is_empty() && c.unused_drop_tables.is_empty());
    // K294: every copied candidate is one equal-weight outcome (weight 1)
    assert!(c.without_chance.is_empty(), "{:?}", c.without_chance);
    assert!(c.missing_pools.is_empty());
    assert_eq!(c.unnamed_groups.len(), 18);
    assert!(c.empty_groups.is_empty());
    assert_eq!(c.weights.len(), 48);
    assert_eq!(
        c.weights.values().map(|w| w.candidates).sum::<usize>(),
        1695
    );
    assert!(
        c.weights
            .iter()
            .filter(|(chest, _)| **chest != 385_159_000)
            .all(|(_, w)| (w.weighted, w.weight_sum, w.percent)
                == (w.candidates, i64::try_from(w.candidates).unwrap(), 0))
    );
    let wing_box = &c.weights[&385_159_000];
    assert_eq!(
        (wing_box.weighted, wing_box.weight_sum, wing_box.percent),
        (5, 100, 0)
    );
    let text = report.to_string();
    for line in [
        "drop_coverage monsters: 753 with a display list",
        "  without chance: 0 monster(s), 0 slot(s)",
        "  orphans: 0 drop table(s) used by no monster, 49 group(s) named by no slot, 3 group(s) without members",
        "drop_coverage chests: 48 with a display list",
        "  without chance: 0 chest(s), 0 candidate(s)",
        "    chest 379101000: 92 weighted (sum 92), 0 percent, 92 candidate(s)",
    ] {
        assert!(text.lines().any(|l| l == line), "missing `{line}`");
    }
}

async fn second_copy_writes_nothing(pool: &PgPool) {
    let before = fingerprints(pool).await;
    let report = copy(pool, false).await;
    let expected: Vec<Outcome> = FIRST_COPY
        .iter()
        .map(|(t, n)| (*t, *n, *n, 0, 0, 0, 0, 0, 0))
        .collect();
    assert_eq!(outcomes(&report), expected);
    assert!(report.matches());
    assert_eq!(fingerprints(pool).await, before);
}

/// The database a copy before K238 and K294 made holds the lists of 2026-12-04 (both decisions came before the
/// switch to 2026-12-17; content 9004 moves its chances to the later lists' slots), so the drill below runs on an
/// import of that build, whatever build the other tests read (P9-460).
#[tokio::test]
async fn an_old_copy_of_the_2026_12_04_lists_brought_up_by_the_migrations_equals_a_fresh_one() {
    let (_dir, options) = options_of("2026-12-04");
    let group = ImportedGroup::import(&options).await;
    let pool = group.db.pool();
    copy(pool, false).await;
    an_old_copy_brought_up_by_the_migrations_equals_a_fresh_one(pool).await;
}

/// A database copied before K238 and K294 (every chance the 50 % of K172) and one copied today hold the
/// same chances once the migrations ran; a chest reward an operator rated stays (K243 (4)).
async fn an_old_copy_brought_up_by_the_migrations_equals_a_fresh_one(pool: &PgPool) {
    let fresh = fingerprints(pool).await;
    exec(
        pool,
        "UPDATE content.monster_drop_slot SET drop_rate = 5000, verified_on = NULL; \
         UPDATE content.exchange_reward SET weight = NULL, chance_basis_points = 5000 \
             WHERE required_item_id = 385159000 OR (weight = 1 AND chance_basis_points IS NULL AND verified_on IS NULL);",
    )
    .await;
    assert_ne!(fingerprints(pool).await, fresh, "vacuum guard");
    let folder = repository().join("migrations/content");
    let mut names: Vec<String> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .filter(|name| {
            name.starts_with("0161_")
                || name.starts_with("0183_")
                || name.ends_with("_official_values.sql")
        })
        .collect();
    names.sort_unstable();
    assert!(names.len() >= 3, "vacuum guard: {names:?}");
    let run = async || {
        for name in &names {
            let text = fs::read_to_string(folder.join(name)).unwrap();
            exec(pool, &format!("BEGIN; {text} COMMIT;")).await;
        }
    };
    run().await;
    assert_eq!(fingerprints(pool).await, fresh);
    // an operator's own chance of one wing survives them
    let wing = "SELECT coalesce(weight::text, 'NULL') || ' ' || coalesce(chance_basis_points::text, 'NULL') \
         FROM content.exchange_reward WHERE exchange_reward_id = 1297";
    exec(
        pool,
        "UPDATE content.exchange_reward SET weight = NULL, chance_basis_points = 700 WHERE exchange_reward_id = 1297;",
    )
    .await;
    run().await;
    assert_eq!(texts(pool, wing).await, ["NULL 700"]);
    exec(
        pool,
        "UPDATE content.exchange_reward SET weight = 5, chance_basis_points = NULL WHERE exchange_reward_id = 1297;",
    )
    .await;
    assert_eq!(fingerprints(pool).await, fresh);
}

/// Operator values entered after the first copy (over the K172 placeholders, and a slot switched off),
/// and the operator's own rows.
const OPERATOR_EDITS: &str = "
    UPDATE content.monster_drop_slot SET drop_rate = 500, verified_on = '2026-12-22' WHERE drop_table_id = 55001;
    UPDATE content.monster_drop_slot SET rune_type = 2 WHERE drop_table_id = 55001 AND slot_number = 2;
    UPDATE content.monster_drop_slot SET drop_rate = NULL WHERE drop_table_id = 40051 AND slot_number = 7;
    UPDATE content.monster_drop_group SET description = 'operator text' WHERE drop_group_id = 1;
    UPDATE content.monster_drop_group_item SET weight = 7 WHERE drop_group_id = 1 AND member_number = 1;
    UPDATE content.exchange_reward SET weight = 70, chance_basis_points = NULL, zone_id = 21, level_maximum = 60
        WHERE exchange_reward_id = 2;
    UPDATE content.exchange_reward SET verified_on = '2026-12-22' WHERE exchange_reward_id = 2;
    UPDATE content.exchange_reward SET weight = NULL, chance_basis_points = 10000 WHERE exchange_reward_id = 1;
    UPDATE content.exchange_reward_group_item SET weight = 3 WHERE drop_group_id = 1 AND member_number = 1;
    INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type)
        VALUES (55001, 8, 389043000, NULL, 100, 0);
    INSERT INTO content.monster_drop_group (drop_group_id, description) VALUES (900001, 'operator group');
    INSERT INTO content.monster_drop_group_item VALUES (900001, 1, 389043000, 1, 0, 0, 1);
    INSERT INTO content.exchange_reward (exchange_reward_id, required_item_id, slot_number, group_description, zone_id,
        nation, level_minimum, level_maximum, item_id, drop_group_id, item_duration, item_count, rune_type, item_flag,
        item_expiration, weight, chance_basis_points, is_active)
        VALUES (900001, 379101000, 500, 'operator lot', 0, 0, 0, 255, 389043000, NULL, 0, 1, 0, 0, 0, NULL, NULL, true);
";

async fn operator_values_and_additions_survive_a_copy(pool: &PgPool) {
    exec(pool, OPERATOR_EDITS).await;
    let before = fingerprints(pool).await;
    for overwrite in [false, true] {
        let report = copy(pool, overwrite).await;
        assert!(report.matches());
        let expected: Vec<Outcome> = FIRST_COPY
            .iter()
            .map(|(t, n)| {
                let kept = usize::from(matches!(
                    *t,
                    "content.monster_drop_slot"
                        | "content.monster_drop_group"
                        | "content.monster_drop_group_item"
                        | "content.exchange_reward"
                ));
                (*t, *n, *n, 0, 0, 0, 0, 0, kept)
            })
            .collect();
        assert_eq!(outcomes(&report), expected);
        let kept: Vec<&str> = report
            .tables
            .iter()
            .flat_map(|t| t.kept_extra.iter().map(String::as_str))
            .collect();
        assert_eq!(
            kept,
            [
                "group 900001",
                "group 900001 member 1: item 389043000 x1 duration 0 expiration 0",
                "drop table 55001 slot 8: item 389043000",
                "candidate 900001: chest 379101000 slot 500: item 389043000 x1 duration 0 expiration 0",
            ]
        );
        assert_eq!(fingerprints(pool).await, before, "overwrite {overwrite}");
    }
    // the seed's chance never replaces the operator's chances, rated or switched off (NULL),
    // with or without `--overwrite`; the other rows keep the seed's (the K400 calibration's fit, fitted-chances.csv)
    let seeded = format!("40051 1 {}", fitted_chance(40051, 1));
    let cases: [(&str, &[&str]); 4] = [
        (
            "SELECT drop_table_id || ' ' || slot_number || ' ' || coalesce(drop_rate::text, 'NULL') FROM content.monster_drop_slot \
             WHERE (drop_table_id = 55001 AND slot_number IN (1, 7, 8)) OR (drop_table_id = 40051 AND slot_number IN (1, 7)) \
             ORDER BY drop_table_id, slot_number",
            &[
                seeded.as_str(),
                // the switched-off slot: 40051's pool 11011, slot 7 in the lists of build 2026-12-23 (8 in 12-04)
                "40051 7 NULL",
                "55001 1 500",
                "55001 7 500",
                "55001 8 100",
            ],
        ),
        (
            "SELECT member_number || ' ' || weight FROM content.monster_drop_group_item \
             WHERE drop_group_id = 1 AND member_number <= 2 ORDER BY member_number",
            &["1 7", "2 63"],
        ),
        (
            "SELECT exchange_reward_id || ' ' || coalesce(weight::text, 'NULL') || ' ' || coalesce(chance_basis_points::text, 'NULL') \
             FROM content.exchange_reward WHERE exchange_reward_id IN (1, 2, 3, 900001) ORDER BY exchange_reward_id",
            &["1 NULL 10000", "2 70 NULL", "3 1 NULL", "900001 NULL NULL"],
        ),
        (
            "SELECT member_number || ' ' || weight FROM content.exchange_reward_group_item \
             WHERE drop_group_id = 1 AND member_number <= 2 ORDER BY member_number",
            &["1 3", "2 1"],
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
    }
    let coverage = run_drop_coverage(pool).await.unwrap();
    let m = &coverage.monsters;
    assert!(!m.without_chance.contains_key(&55001));
    // the one slot the operator switched off
    assert_eq!(
        m.without_chance
            .iter()
            .map(|(n, u)| (*n, u.unrated))
            .collect::<Vec<_>>(),
        [(40051, 1)]
    );
    assert_eq!(
        m.drops_not_shown,
        BTreeMap::from([(55001, [389_043_000].into_iter().collect())])
    );
    assert_eq!(m.unnamed_groups.len(), 50);
    let c = &coverage.chests;
    assert_eq!(
        c.weights[&379_101_000],
        ChestWeights {
            weighted: 91,
            weight_sum: 70 + 90,
            percent: 1,
            candidates: 93
        }
    );
    // the operator's own lot 900001 has no chance
    assert_eq!(c.without_chance[&379_101_000].unrated, 1);
}

/// Changes of copied columns, removed rows, and an operator row on the slot of a removed candidate.
const CONFLICTING_EDITS: &str = "
    UPDATE content.monster_drop_slot SET item_id = 650008010 WHERE drop_table_id = 55001 AND slot_number = 2;
    UPDATE content.monster_drop_group_item SET amount = 4 WHERE drop_group_id = 1 AND member_number = 1;
    UPDATE content.exchange_reward SET item_count = 49 WHERE exchange_reward_id = 2;
    DELETE FROM content.monster_drop_group_item WHERE drop_group_id = 1 AND member_number = 2;
    DELETE FROM content.monster_drop_slot WHERE drop_table_id = 55001 AND slot_number = 7;
    DELETE FROM content.exchange_reward WHERE exchange_reward_id = 3;
    INSERT INTO content.exchange_reward (exchange_reward_id, required_item_id, slot_number, group_description, zone_id,
        nation, level_minimum, level_maximum, item_id, drop_group_id, item_duration, item_count, rune_type, item_flag,
        item_expiration, weight, chance_basis_points, is_active)
        VALUES (900002, 379101000, 3, 'operator lot on slot 3', 0, 0, 0, 255, 389043000, NULL, 0, 1, 0, 0, 0, NULL, NULL, true);
";

fn lines<'a>(
    report: &'a CopyReport,
    table: &str,
    pick: fn(&ro_import::drops::TableOutcome) -> &Vec<String>,
) -> Vec<&'a str> {
    pick(report.table(table).unwrap())
        .iter()
        .map(String::as_str)
        .collect()
}

async fn differing_rows_are_refused_without_overwrite(pool: &PgPool) {
    exec(pool, CONFLICTING_EDITS).await;
    let before = fingerprints(pool).await;
    let report = copy(pool, false).await;
    assert!(!report.matches());
    assert_eq!(fingerprints(pool).await, before, "the refused copy wrote");
    assert_eq!(
        lines(&report, "content.monster_drop_slot", |t| &t.left_different),
        ["drop table 55001 slot 2: table item 650008010, client lists item 650008070"]
    );
    assert_eq!(
        lines(&report, "content.monster_drop_slot", |t| &t.left_missing),
        ["drop table 55001 slot 7: group 55501"]
    );
    assert_eq!(
        lines(&report, "content.monster_drop_group_item", |t| &t
            .left_different),
        [
            "group 1 member 1: table item 170110501 x4 duration 0 expiration 0, client lists item 170110501 x1 duration 0 expiration 0"
        ]
    );
    assert_eq!(
        lines(&report, "content.monster_drop_group_item", |t| &t
            .left_missing),
        ["group 1 member 2: item 140450041 x1 duration 0 expiration 0"]
    );
    assert_eq!(
        lines(&report, "content.exchange_reward", |t| &t.left_different),
        [
            "candidate 2: table chest 379101000 slot 2: item 391010000 x49 duration 0 expiration 0, client lists chest 379101000 slot 2: item 391010000 x50 duration 0 expiration 0"
        ]
    );
    assert_eq!(
        lines(&report, "content.exchange_reward", |t| &t.left_missing),
        ["candidate 3: chest 379101000 slot 3: item 389026000 x1 duration 0 expiration 0"]
    );
    let refused: usize = report
        .tables
        .iter()
        .map(|t| {
            t.left_different.len()
                + t.left_missing.len()
                + t.blocked.len()
                + t.inserted
                + t.replaced
        })
        .sum();
    assert_eq!(refused, 6);
    assert!(
        report
            .to_string()
            .contains("rows differ from the client lists and were left unchanged")
    );
}

async fn overwrite_replaces_copied_columns_and_keeps_operator_values(pool: &PgPool) {
    let report = copy(pool, true).await;
    assert!(!report.matches(), "candidate 3 is blocked");
    let slot = report.table("content.monster_drop_slot").unwrap();
    assert_eq!((slot.inserted, slot.replaced), (1, 1));
    let member = report.table("content.monster_drop_group_item").unwrap();
    assert_eq!((member.inserted, member.replaced), (1, 1));
    let candidate = report.table("content.exchange_reward").unwrap();
    assert_eq!((candidate.inserted, candidate.replaced), (0, 1));
    assert_eq!(
        candidate.blocked,
        ["candidate 3: chest 379101000 slot 3 is held by another row"]
    );
    let back = format!("7 - 55501 {} 0", fitted_chance(55001, 7));
    let cases: [(&str, &[&str]); 6] = [
        // copied column back, operator values (rate 500, rune 2) kept; the removed slot 7 back with the
        // chance of a slot nobody measured (a row the table lacked: the K400 calibration's fit); the operator's slot 8
        // untouched
        (
            "SELECT slot_number || ' ' || coalesce(item_id::text, '-') || ' ' || coalesce(drop_group_id::text, '-') || ' ' \
             || coalesce(drop_rate::text, 'NULL') || ' ' || rune_type FROM content.monster_drop_slot \
             WHERE drop_table_id = 55001 AND slot_number IN (2, 7, 8) ORDER BY slot_number",
            &["2 650008070 - 500 2", back.as_str(), "8 389043000 - 100 0"],
        ),
        // member 1's amount back with the operator's weight 7; the removed member 2 back with its
        // placeholder weight
        (
            "SELECT member_number || ' ' || item_id || ' ' || amount || ' ' || weight FROM content.monster_drop_group_item \
             WHERE drop_group_id = 1 AND member_number <= 2 ORDER BY member_number",
            &["1 170110501 1 7", "2 140450041 1 63"],
        ),
        // the day of a measurement stays with its chance; the row that was removed has none (K239)
        (
            "SELECT slot_number || ' ' || coalesce(verified_on::text, 'NULL') FROM content.monster_drop_slot \
             WHERE drop_table_id = 55001 AND slot_number IN (2, 7) ORDER BY slot_number",
            &["2 2026-12-22", "7 NULL"],
        ),
        // the count back; the operator's weight (and no chance) and conditions kept
        (
            "SELECT item_count || ' ' || weight || ' ' || coalesce(chance_basis_points::text, 'NULL') || ' ' || zone_id || ' ' || level_maximum \
             || ' ' || verified_on FROM content.exchange_reward WHERE exchange_reward_id = 2",
            &["50 70 NULL 21 60 2026-12-22"],
        ),
        (
            "SELECT exchange_reward_id::text FROM content.exchange_reward WHERE required_item_id = 379101000 AND slot_number = 3",
            &["900002"],
        ),
        (
            "SELECT description FROM content.monster_drop_group WHERE drop_group_id IN (1, 900001) ORDER BY drop_group_id",
            &["operator text", "operator group"],
        ),
    ];
    for (sql, expected) in cases {
        assert_eq!(texts(pool, sql).await, expected, "{sql}");
    }
    // the operator clears the slot by hand; then the copy completes and stays idempotent
    exec(
        pool,
        "DELETE FROM content.exchange_reward WHERE exchange_reward_id = 900002",
    )
    .await;
    let report = copy(pool, true).await;
    assert!(report.matches());
    assert_eq!(report.table("content.exchange_reward").unwrap().inserted, 1);
    // the candidate written back is one equal-weight outcome (K294)
    assert_eq!(
        texts(
            pool,
            "SELECT slot_number || ' ' || coalesce(weight::text, 'NULL') || ' ' || coalesce(chance_basis_points::text, 'NULL') \
             FROM content.exchange_reward WHERE exchange_reward_id = 3"
        )
        .await,
        ["3 1 NULL"]
    );
    let before = fingerprints(pool).await;
    let report = copy(pool, false).await;
    assert!(report.matches());
    assert!(report.tables.iter().all(|t| t.inserted + t.replaced == 0));
    assert_eq!(fingerprints(pool).await, before);
}

#[tokio::test]
async fn the_copy_and_the_report_refuse_a_database_without_imported_display_lists() {
    let db = TestDb::pooled().await;
    let expected = [
        "content.monster_drop_info",
        "content.monster_drop_pool_item",
        "content.exchange_reward_info",
        "content.exchange_pool_item",
    ];
    match run_drop_copy(db.pool(), &CopyOptions::default()).await {
        Err(DropError::NotImported(tables)) => assert_eq!(tables, expected),
        other => panic!("{other:?}"),
    }
    match run_drop_coverage(db.pool()).await {
        Err(DropError::NotImported(tables)) => assert_eq!(tables, expected),
        other => panic!("{other:?}"),
    }
    for table in OPERATOR {
        assert_eq!(
            number(db.pool(), &format!("SELECT count(*) FROM {table}")).await,
            0
        );
    }
}

async fn a_monster_linked_to_another_table_is_the_operators(pool: &PgPool) {
    // the operator lets monster 90024 share the drop table of 55001 and removes table 90024 (90025 of the
    // 12-04 lists has none in build 2026-12-23)
    exec(
        pool,
        "UPDATE content.monster_drop_table SET drop_table_id = 55001 WHERE npc_id = 90024;          DELETE FROM content.monster_drop_slot WHERE drop_table_id = 90024;",
    )
    .await;
    let before = fingerprints(pool).await;
    for overwrite in [false, true] {
        let report = copy(pool, overwrite).await;
        assert!(report.matches(), "an operator link is not a difference");
        assert_eq!(
            report.operator_links,
            ["npc 90024 uses drop table 55001 (operator link); not compared"]
        );
        assert!(report.tables.iter().all(|t| t.inserted + t.replaced == 0));
        assert_eq!(fingerprints(pool).await, before, "overwrite {overwrite}");
    }
    // the report follows the same link
    let coverage = run_drop_coverage(pool).await.unwrap();
    assert!(!coverage.monsters.no_drop_table.contains(&90024));
    assert!(!coverage.monsters.unused_drop_tables.contains(&90024));
    assert!(coverage.monsters.drops_not_shown.contains_key(&90024));
}

/// Phase 5 Task 1c: a chance names a slot by its number in the display list of one client build, so the
/// copy reads the chance file of the build its lists were imported from (`content.import_meta`). Lists
/// of two builds, or of a build without a file, are refused before anything is written.
async fn the_copy_takes_the_chances_of_its_lists_build(pool: &PgPool) {
    const OTHER: &str = "2026-12-05";
    let lists = "'content.monster_drop_info', 'content.monster_drop_pool_item', \
         'content.exchange_reward_info', 'content.exchange_pool_item'";
    let mark = |build: &str, tables: &str| {
        format!(
            "UPDATE content.import_meta SET client_build = '{build}' WHERE table_name IN ({tables});"
        )
    };
    let before = fingerprints(pool).await;
    exec(pool, &mark(OTHER, "'content.monster_drop_info'")).await;
    match run_drop_copy(pool, &CopyOptions::default()).await {
        // in build order: the made-up 2026-12-05 comes before the build of the tests (2026-12-23)
        Err(DropError::MixedBuilds(builds)) => assert_eq!(builds, [OTHER, BUILD]),
        other => panic!("{other:?}"),
    }
    exec(pool, &mark(OTHER, lists)).await;
    match run_drop_copy(pool, &CopyOptions::default()).await {
        Err(DropError::NoChances(build)) => assert_eq!(build, OTHER),
        other => panic!("{other:?}"),
    }
    exec(pool, &mark(BUILD, lists)).await;
    assert_eq!(fingerprints(pool).await, before, "nothing was written");
    // vacuum guard: the lists are of this build again, and the copy runs
    let report = copy(pool, false).await;
    assert!(report.tables.iter().all(|t| t.inserted + t.replaced == 0));
}

async fn the_report_reads_after_a_running_import(pool: &PgPool) {
    // a monster of content.npc_template without a display list and without a drop table (the display list
    // may name only such monsters: monster_drop_info_npc_id_fkey)
    let monster = i32::try_from(
        number(
            pool,
        "SELECT min(npc_id) FROM content.npc_template n WHERE NOT EXISTS          (SELECT FROM content.monster_drop_info d WHERE d.npc_id = n.npc_id) AND NOT EXISTS          (SELECT FROM content.monster_drop_table t WHERE t.npc_id = n.npc_id)",
        )
        .await,
    )
    .unwrap();
    // a session holds the import lock, as an import does, and changes a display list meanwhile
    let mut import = pool.acquire().await.unwrap().detach();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut import)
        .await
        .unwrap();
    let report = tokio::spawn({
        let pool = pool.clone();
        async move { run_drop_coverage(&pool).await }
    });
    wait_until_blocked(pool).await;
    sqlx::query(
        "INSERT INTO content.monster_drop_info VALUES (99999999, $1, 389043000, 1, 1, 0, '0')",
    )
    .bind(monster)
    .execute(&mut import)
    .await
    .unwrap();
    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(IMPORT_LOCK_KEY)
        .execute(&mut import)
        .await
        .unwrap();
    let coverage = report.await.unwrap().unwrap();
    assert!(
        coverage.monsters.no_drop_table.contains(&monster),
        "the report read a snapshot taken before the import finished"
    );
}

// ------------------------------------------------------------------------------------------------
// The real chain onto the lists of client build 2026-12-17 (audit of play row 24, 2026-12-23)
// ------------------------------------------------------------------------------------------------

/// The build whose lists the chain copies.
const BUILD_17: &str = "2026-12-17";
/// `Aarvad Essence`: 15 % wherever it drops (K243 (3)).
const AARVAD_ESSENCE: i32 = 614_200_000;
const AARVAD_CHANCE: i32 = 1_500;
/// The placeholder chance of a quest item (K172), until a recording measures it.
const QUEST_ITEM_CHANCE: i32 = 5_000;
/// The quest items of the monster lists (`drop-chances.csv`: "quest item ... needed by <quest>"), the
/// only items that may drop at the K172 placeholder without a recording.
const QUEST_ITEMS: [i32; 66] = [
    379_101_000,
    379_301_000,
    379_302_000,
    379_303_000,
    379_305_000,
    601_900_000,
    604_400_000,
    604_500_000,
    604_600_000,
    604_700_000,
    605_100_000,
    605_200_000,
    605_300_000,
    605_400_000,
    605_500_000,
    605_600_000,
    605_900_000,
    606_100_000,
    606_200_000,
    606_300_000,
    606_700_000,
    606_900_000,
    607_000_000,
    607_100_000,
    607_200_000,
    607_400_000,
    607_500_000,
    607_600_000,
    607_900_000,
    608_000_000,
    608_200_000,
    608_400_000,
    608_500_000,
    608_700_000,
    608_800_000,
    608_900_000,
    609_000_000,
    609_100_000,
    609_200_000,
    609_300_000,
    609_400_000,
    609_500_000,
    609_700_000,
    609_800_000,
    609_900_000,
    610_000_000,
    610_100_000,
    610_200_000,
    610_400_000,
    610_500_000,
    610_600_000,
    610_700_000,
    610_800_000,
    610_900_000,
    611_000_000,
    611_100_000,
    611_200_000,
    611_300_000,
    611_400_000,
    611_500_000,
    613_700_000,
    613_800_000,
    613_900_000,
    614_000_000,
    614_100_000,
    // Raw Chicken of Chicken 55006: Ramazan's ChickenwithVegetables has no other source (K239 (2), content 9006)
    650_006_320,
];
/// The groups of the Narun quest items (Narun Dust, Stone, Crystal, Cube), at the quest placeholder.
const QUEST_GROUPS: [i32; 3] = [9002, 9003, 9004];
/// The other chances that hold without a recording day, each with its source: (`'i'` item or `'g'`
/// group, id, chance).
const SOURCED_UNDATED: [(char, i32, i32); 18] = [
    // K243 (3): the decision, not a recording
    ('i', AARVAD_ESSENCE, AARVAD_CHANCE),
    // K236: official patch notes 9.0.4, the mini bosses' Skill Book at 15 %
    ('i', 389_044_000, 1_500),
    // the publisher's Christmas chances (forum topic 31190): the boxes, the Candy Cane, the Present
    ('g', 301, 1_500),
    ('g', 302, 2_000),
    ('g', 303, 1_500),
    ('g', 304, 1_500),
    ('g', 305, 1_250),
    ('i', 385_155_000, 5_000),
    // the publisher's 17.0.0 event chances (patch notes, forum topic 31191)
    ('i', 650_005_040, 50),
    ('i', 650_005_220, 2_000),
    ('i', 650_005_220, 5_000),
    ('i', 650_008_270, 100),
    ('i', 650_012_040, 100),
    // the Bingo Chips: the publisher's 10 % of the bingo number, guessed for the chip (drop-chances.csv);
    // 2026-12-17 names the chip 800655000 where 2026-12-04 named 800653000 (9002 re-keys it)
    ('i', 800_653_000, 1_000),
    ('i', 800_655_000, 1_000),
    // K410 (14): the three lists of Titan's Arena boss Balrog 21005 at the publisher's 50 % without Farm Premium
    // (official forum thread 20957; decided-chances.csv, content 9015 and 9016)
    ('g', 501, 5_000),
    ('g', 56_000, 5_000),
    ('g', 56_002, 5_000),
];

/// The chances the K400 calibration fitted (`data/official-values/build-2026-12-17/fitted-chances.csv`, written by
/// `tools/monster-calibration`): (table, slot, item, group, chance); item and group as the file writes them.
fn fitted_chances() -> Vec<(i32, i32, String, String, i32)> {
    let file = repository().join("data/official-values/build-2026-12-17/fitted-chances.csv");
    fs::read_to_string(file)
        .unwrap()
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<&str> = line.splitn(7, ',').collect();
            (
                cells[0].parse().unwrap(),
                cells[1].parse().unwrap(),
                cells[2].to_owned(),
                cells[3].to_owned(),
                cells[5].parse().unwrap(),
            )
        })
        .collect()
}

/// The chance the K400 calibration fitted for one slot ([`fitted_chances`]).
fn fitted_chance(table: i32, slot: i32) -> i32 {
    fitted_chances()
        .into_iter()
        .find(|(t, s, ..)| (*t, *s) == (table, slot))
        .map(|(.., chance)| chance)
        .unwrap_or_else(|| panic!("drop table {table} slot {slot} has no fitted chance"))
}

/// The slots of `AARVAD_ESSENCE` in a monster list of the snapshot of `build_id`, read from the source file
/// itself (independent of the import and the copy): rows of every server (`ServerID` "0").
fn aarvad_rows_in_the_list(build_id: &str) -> usize {
    let path = repository()
        .join("data/builds")
        .join(build_id)
        .join("dump_ram_RATE_INFO_MONSTER.jsonl");
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .lines()
        .map(|line| serde_json::from_str::<serde_json::Value>(line).unwrap())
        .filter(|row| {
            row["ItemID"].as_i64() == Some(i64::from(AARVAD_ESSENCE))
                && row["ServerID"].as_str() == Some("0")
        })
        .count()
}

/// The rows of the `measured_list_chance` block of content 9002, cell by cell (generated text: one row per
/// line, cells separated by ", ", text cells quoted).
fn measured_list_rows(sql: &str) -> Vec<Vec<String>> {
    let head = "INSERT INTO measured_list_chance VALUES\n";
    let (_, rest) = sql.split_once(head).unwrap();
    let (block, _) = rest.split_once(";\n").unwrap();
    block
        .lines()
        .map(|line| {
            let line = line.trim().trim_end_matches(',');
            let inner = line
                .strip_prefix('(')
                .and_then(|l| l.strip_suffix(')'))
                .unwrap();
            inner
                .split(", ")
                .map(|c| c.trim_matches('\'').to_owned())
                .collect()
        })
        .collect()
}

/// The chain a database goes through at the switch to client build 2026-12-17 (audit of play row 24): every
/// content migration (9001 included), the import of the 2026-12-17 lists, the copy (which starts each slot
/// with the chance of `drop-chances.csv`, keyed by the 2026-12-04 slot numbers, K238), then content 9002
/// of `migrations/build-2026-12-17` (the measured chances and the 20 re-keyed hand-set ones, K266 (3)).
/// Afterwards (a) every slot of `Aarvad Essence` holds 1500 (K243 (3)): an Aarvad slot whose number moved
/// would keep the copy's 0, since 9002 re-keys only the 20; (b) no slot drops without a source: a chance
/// above 0 without a recording day is a quest item's placeholder, one of [`SOURCED_UNDATED`] or the K400
/// calibration's fit of that slot (`fitted-chances.csv`); (c) every row
/// of 9002 lands (no `WARNING` of 9002), and the re-keyed ones did not hold their chance before it.
#[tokio::test]
async fn the_chances_hold_over_the_real_chain_onto_the_lists_of_build_2026_12_17() {
    let (_dir, options) = options_of(BUILD_17);
    let group = ImportedGroup::import(&options).await;
    println!("{}", group.parity);
    let pool = group.db.pool();
    let report = copy(pool, false).await;
    assert!(report.matches(), "a fresh copy writes every row");

    let sql =
        fs::read_to_string(repository().join("migrations/content/9004_measured_list_chances.sql"))
            .unwrap();
    let rows = measured_list_rows(&sql);
    let slot = |row: &[String]| {
        format!(
            "SELECT coalesce(drop_rate::text, 'NULL') || ' ' || coalesce(verified_on::text, 'NULL') \
             FROM content.monster_drop_slot WHERE drop_table_id = {} AND slot_number = {}",
            row[0], row[1]
        )
    };
    // before 9004 (9002 on Phase 4's branches): every listed slot holds the copy's chance (its own precondition);
    // the copy reads the chance file of the lists' build (Phase 5 Task 1c), where the re-keyed ones stand on their
    // new slots already
    let mut moved = 0;
    for row in &rows {
        let [_, _, _, _, _, old, new, ..] = &row[..] else {
            panic!("{row:?}");
        };
        let held = texts(pool, &slot(row.as_slice())).await;
        let rate = held[0].split(' ').next().unwrap().to_owned();
        assert!(&rate == old || &rate == new, "{row:?}: holds {held:?}");
        if row.iter().any(|c| c.starts_with("moved from slot")) {
            assert_eq!(&rate, new, "{row:?}");
            assert_ne!(old, new, "{row:?}");
            moved += 1;
        }
    }
    assert_eq!(
        moved, 20,
        "K266 (3): the hand-set chances whose slots moved"
    );
    exec(pool, &format!("BEGIN; {sql} COMMIT;")).await;
    for row in &rows {
        assert_eq!(
            texts(pool, &slot(row.as_slice())).await,
            [format!("{} {}", row[6], row[7])],
            "{row:?}"
        );
    }

    // (a) Aarvad Essence: every slot of the 2026-12-17 lists, each at 1500
    let listed = aarvad_rows_in_the_list(BUILD_17);
    assert!(listed > 0, "vacuum guard");
    let aarvad =
        format!("SELECT count(*) FROM content.monster_drop_slot WHERE item_id = {AARVAD_ESSENCE}");
    assert_eq!(number(pool, &aarvad).await, i64::try_from(listed).unwrap());
    assert_eq!(
        texts(
            pool,
            &format!(
                "SELECT drop_table_id || ' ' || slot_number || ' ' || coalesce(drop_rate::text, 'NULL') \
                 FROM content.monster_drop_slot WHERE item_id = {AARVAD_ESSENCE} \
                 AND drop_rate IS DISTINCT FROM {AARVAD_CHANCE} ORDER BY 1"
            ),
        )
        .await,
        Vec::<String>::new(),
        "an Aarvad slot without its 15 %"
    );

    // (b) no chance above 0 without a source: a slot the K400 calibration fitted (fitted-chances.csv) holds its fit
    let fitted: BTreeSet<String> = fitted_chances()
        .iter()
        .map(|(table, slot, _, _, chance)| format!("{table} {slot} {chance}"))
        .collect();
    assert!(fitted.len() > 1000, "vacuum guard: {}", fitted.len());
    let mut undated: Vec<String> = texts(
        pool,
        "SELECT drop_table_id || ' ' || slot_number || ' ' || drop_rate || ' ' \
             || CASE WHEN item_id IS NULL THEN 'g' ELSE 'i' END || ' ' \
             || coalesce(item_id, drop_group_id) || ' ' || drop_rate \
         FROM content.monster_drop_slot WHERE drop_rate > 0 AND verified_on IS NULL",
    )
    .await
    .into_iter()
    .filter_map(|row| {
        let cells: Vec<&str> = row.splitn(4, ' ').collect();
        (!fitted.contains(&cells[..3].join(" "))).then(|| cells[3].to_owned())
    })
    .collect();
    undated.sort_unstable();
    undated.dedup();
    assert!(undated.len() > 10, "vacuum guard: {undated:?}");
    let allowed: Vec<String> = QUEST_ITEMS
        .iter()
        .map(|item| format!("i {item} {QUEST_ITEM_CHANCE}"))
        .chain(
            QUEST_GROUPS
                .iter()
                .map(|group| format!("g {group} {QUEST_ITEM_CHANCE}")),
        )
        .chain(
            SOURCED_UNDATED
                .iter()
                .map(|(kind, id, chance)| format!("{kind} {id} {chance}")),
        )
        .collect();
    let unsourced: Vec<&String> = undated.iter().filter(|u| !allowed.contains(u)).collect();
    assert!(
        unsourced.is_empty(),
        "chances without a source: {unsourced:?}"
    );
    // and the measured ones carry their day
    assert!(
        number(
            pool,
            "SELECT count(*) FROM content.monster_drop_slot WHERE drop_rate > 0 AND verified_on IS NOT NULL"
        )
        .await
            > 0,
        "vacuum guard"
    );
}

/// The switch to client build 2026-12-17 on a database that held the lists of 2026-12-04, as the development
/// database does (it is migrated, not made again; Phase 4 audit): the import of the new lists, the copy with
/// `--overwrite` and content 9004 of the build folder (`docs/tools/switch-build.md` section 3, step 6). The
/// chances that moved to another slot of the new lists (K266 (3)) stand there once, and no slot of the older lists
/// beyond the new ones is left (K308 (2)): the copy keeps them as extra rows and 9004 deletes those that still name
/// the older list's entry; an operator's own slot beyond a list stays, and a second run of 9004 changes nothing.
#[tokio::test]
async fn a_switched_database_holds_each_moved_chance_on_one_slot() {
    // the database before the switch holds the lists of 2026-12-04, whatever build the other tests read
    let (dir, options) = options_of("2026-12-04");
    let group = ImportedGroup::import(&options).await;
    let pool = group.db.pool();
    copy(pool, false).await;
    let slots = |table: i32| {
        format!("SELECT count(*) FROM content.monster_drop_slot WHERE drop_table_id = {table}")
    };
    // vacuum guard: on the older list Narun's 30001 has 4 slots and Spider 50036 4
    assert_eq!(number(pool, &slots(30001)).await, 4);
    assert_eq!(number(pool, &slots(50036)).await, 4);
    let newer = ImportOptions {
        builds_dir: repository().join("data/builds"),
        build: build("2026-12-17"),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository(),
    };
    ro_import::run_import(pool, &newer).await.unwrap();
    copy(pool, true).await;
    // the copy keeps the old slot 4 beside the new list's 3: the double roll
    assert_eq!(number(pool, &slots(30001)).await, 4);
    // K308 (2): the slots beyond a monster's list of this build (the imported list rows of the monster)
    let beyond = "SELECT count(*) FROM content.monster_drop_slot AS s \
                  WHERE s.slot_number > (SELECT count(*) FROM content.monster_drop_info AS i \
                                         WHERE i.npc_id = s.drop_table_id)";
    // vacuum guard: the older copy's slots beyond the shorter lists (about 500, Narun's group 11001 among them)
    let before = number(pool, beyond).await;
    assert!(
        before >= 400,
        "vacuum guard: {before} slots beyond the lists"
    );
    assert_eq!(
        number(
            pool,
            "SELECT count(*) FROM content.monster_drop_slot WHERE drop_table_id = 30013 AND drop_group_id = 11001"
        )
        .await,
        1
    );
    // an operator's own slot beyond the list (a slot the older list never had, and an older slot the operator
    // filled with another item) is not the copy's and stays
    sqlx::raw_sql(
        "INSERT INTO content.monster_drop_slot (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type) \
             VALUES (30001, 9, 379101000, NULL, 100, 0); \
         UPDATE content.monster_drop_slot SET item_id = 379101000, drop_group_id = NULL \
             WHERE drop_table_id = 30013 AND drop_group_id = 11001;",
    )
    .execute(pool)
    .await
    .unwrap();
    let operator = "SELECT count(*) FROM content.monster_drop_slot \
                    WHERE (drop_table_id, slot_number) IN ((30001, 9), (30013, 8)) AND item_id = 379101000";
    assert_eq!(number(pool, operator).await, 2);
    let sql =
        fs::read_to_string(repository().join("migrations/content/9004_measured_list_chances.sql"))
            .unwrap();
    let mut after = Vec::new();
    for run in 0..2 {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("run {run}: {e}"));
        // no slot beyond any monster's list but the operator's two
        assert_eq!(number(pool, beyond).await, 2, "run {run}");
        assert_eq!(number(pool, operator).await, 2, "run {run}");
        after.push(fingerprints(pool).await);
    }
    // a second run changes nothing
    assert_eq!(after[0], after[1]);
    assert_eq!(number(pool, &slots(30001)).await, 4);
    assert_eq!(number(pool, &slots(50036)).await, 3);
    // what moved stands once: Narun Dust of 30001 (slot 4 to 3, besides the operator's slot 9) and group 8001 of
    // Spider 50036 (slot 4 to 3)
    for (table, column, target, count) in [
        (30001, "item_id", 379_101_000, 2),
        (50036, "drop_group_id", 8001, 1),
    ] {
        let named = number(
            pool,
            &format!(
                "SELECT count(*) FROM content.monster_drop_slot WHERE drop_table_id = {table} AND {column} = {target}"
            ),
        )
        .await;
        assert_eq!(named, count, "{table}");
    }
}
