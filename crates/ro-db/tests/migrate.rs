#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

use ro_db::test_support::TestDb;
use ro_db::{
    BASELINE_VERSION, PoolSettings, SchemaStatus, apply_all_but, apply_archived_chain,
    apply_archived_chain_partly, connect_with, migrate_all, schema_versions_match,
};
use sqlx::PgPool;

async fn table_exists(p: &PgPool, qualified: &str) -> bool {
    sqlx::query_scalar("SELECT to_regclass($1) IS NOT NULL")
        .bind(qualified)
        .fetch_one(p)
        .await
        .unwrap()
}

/// The versions a migrated `schema` tracks: the baseline and every migration after it in
/// `migrations/<schema>/` (file names `<version>_<description>.sql`).
fn expected_versions(schema: &str) -> Vec<i64> {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../migrations")
        .join(schema);
    let mut versions: Vec<i64> = std::fs::read_dir(&dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .filter(|name| name.ends_with(".sql"))
        .map(|name| name.split('_').next().unwrap().parse().unwrap())
        .collect();
    versions.sort_unstable();
    // vacuum guard: the folder holds its baseline
    assert_eq!(versions.first(), Some(&BASELINE_VERSION), "{schema}");
    versions
}

/// Whether a migration follows the baseline in either schema (a database on the whole archived
/// chain is then behind until `migrate_all` applies it).
fn has_later_migrations() -> bool {
    ["content", "game"]
        .iter()
        .any(|schema| expected_versions(schema).len() > 1)
}

async fn versions(p: &PgPool, tracking: &'static str) -> Vec<i64> {
    let sql = format!("SELECT version FROM {tracking} ORDER BY version");
    sqlx::query_scalar(sqlx::AssertSqlSafe(sql))
        .fetch_all(p)
        .await
        .unwrap()
}

async fn exec(p: &PgPool, sql: &'static str) {
    sqlx::query(sql).execute(p).await.unwrap();
}

/// Every foreign key of the `content` and `game` schemas as `<child table> <constraint> (<child
/// columns>)`, and those of them that no index covers: no valid, non-partial btree index of the child
/// table whose leading key columns are exactly the foreign key's columns (decision K109). Without
/// one, every check of a parent row (a `DELETE` of `ro-import` sync, `ON DELETE` actions) scans the
/// whole child table.
async fn foreign_keys_and_uncovered(p: &PgPool) -> (Vec<String>, Vec<String>) {
    let keys: Vec<(String, bool)> = sqlx::query_as(
        "SELECT c.conrelid::regclass::text || ' ' || c.conname || ' (' \
             || (SELECT string_agg(a.attname, ', ' ORDER BY k.ord) \
                 FROM unnest(c.conkey) WITH ORDINALITY AS k(attnum, ord) \
                 JOIN pg_attribute a ON a.attrelid = c.conrelid AND a.attnum = k.attnum) || ')', \
             EXISTS (SELECT 1 FROM pg_index i \
                     JOIN pg_class ic ON ic.oid = i.indexrelid \
                     JOIN pg_am am ON am.oid = ic.relam \
                     WHERE i.indrelid = c.conrelid AND i.indpred IS NULL \
                       AND i.indisvalid AND am.amname = 'btree' \
                       AND i.indnkeyatts >= cardinality(c.conkey) \
                       AND (SELECT array_agg(x ORDER BY x) \
                            FROM unnest(i.indkey::int2[]) WITH ORDINALITY AS u(x, o) \
                            WHERE o <= cardinality(c.conkey)) \
                         = (SELECT array_agg(x ORDER BY x) FROM unnest(c.conkey) AS x)) \
         FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace \
         WHERE c.contype = 'f' AND n.nspname IN ('content', 'game') \
         ORDER BY 1",
    )
    .fetch_all(p)
    .await
    .unwrap();
    let uncovered = keys
        .iter()
        .filter(|(_, covered)| !covered)
        .map(|(key, _)| key.clone())
        .collect();
    (keys.into_iter().map(|(key, _)| key).collect(), uncovered)
}

#[tokio::test]
async fn every_foreign_key_has_a_covering_index() {
    let db = TestDb::tx().await;
    let (keys, uncovered) = foreign_keys_and_uncovered(db.pool()).await;
    // vacuum guard: the schemas hold many foreign keys (content.item alone is referenced by 29),
    // and both schemas have some
    assert!(
        keys.len() >= 29,
        "only {} foreign keys: {keys:?}",
        keys.len()
    );
    for schema in ["content.", "game."] {
        assert!(
            keys.iter().any(|k| k.starts_with(schema)),
            "no foreign key in {schema}: {keys:?}"
        );
    }
    assert!(
        uncovered.is_empty(),
        "{} of {} foreign keys have no covering index:\n{}",
        uncovered.len(),
        keys.len(),
        uncovered.join("\n")
    );
}

#[tokio::test]
async fn migrations_apply_and_are_idempotent() {
    let db = TestDb::pooled_empty().await;
    migrate_all(db.pool()).await.unwrap();
    migrate_all(db.pool()).await.unwrap();
    assert!(table_exists(db.pool(), "content._sqlx_migrations").await);
    assert!(table_exists(db.pool(), "game._sqlx_migrations").await);
    assert!(table_exists(db.pool(), "game.server_settings").await);
    assert!(table_exists(db.pool(), "content.import_meta").await);
    assert!(table_exists(db.pool(), "content.build_info").await);
}

#[tokio::test]
async fn each_schema_tracks_only_its_own_migrations() {
    let db = TestDb::tx().await;
    let content = versions(db.pool(), "content._sqlx_migrations").await;
    let game = versions(db.pool(), "game._sqlx_migrations").await;
    // vacuum guard: both folders contribute their baseline (K100)
    assert_eq!(content.first(), Some(&BASELINE_VERSION));
    assert_eq!(game.first(), Some(&BASELINE_VERSION));
    // nothing leaked into the default schema
    assert!(!table_exists(db.pool(), "public._sqlx_migrations").await);
}

#[tokio::test]
async fn build_info_accepts_only_row_one() {
    let db = TestDb::tx().await;
    exec(
        db.pool(),
        "INSERT INTO content.build_info (id, client_build) VALUES (1, 'b')",
    )
    .await;
    let second = sqlx::query("INSERT INTO content.build_info (id, client_build) VALUES (2, 'b')")
        .execute(db.pool())
        .await;
    assert!(second.is_err());
}

#[tokio::test]
async fn migrate_all_leaves_pooled_connections_clean() {
    // One-connection pool: a leaked search_path would be seen by the very next acquire.
    let settings = PoolSettings {
        max_connections: 1,
        ..PoolSettings::default()
    };
    let db = TestDb::pooled_empty_with(&settings).await;
    let before: String = sqlx::query_scalar("SHOW search_path")
        .fetch_one(db.pool())
        .await
        .unwrap();
    migrate_all(db.pool()).await.unwrap();
    let after: String = sqlx::query_scalar("SHOW search_path")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(before, after);
    assert!(
        !after.contains("game") && !after.contains("content"),
        "{after}"
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn concurrent_migrate_all_is_safe() {
    // Opts out of the small TestDb pool: four concurrent calls on this pool need their own connections.
    let db = TestDb::pooled_empty_with(&PoolSettings::default()).await;
    // Two "servers" with their own pools plus several concurrent calls on each.
    let other = connect_with(db.url(), &PoolSettings::default())
        .await
        .unwrap();
    let mut tasks = Vec::new();
    for i in 0..8 {
        let pool = if i % 2 == 0 {
            db.pool().clone()
        } else {
            other.clone()
        };
        tasks.push(tokio::spawn(async move { migrate_all(&pool).await }));
    }
    for t in tasks {
        t.await.unwrap().unwrap();
    }
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
    assert_eq!(
        versions(db.pool(), "game._sqlx_migrations").await.first(),
        Some(&BASELINE_VERSION)
    );
}

#[tokio::test]
async fn migrated_database_is_up_to_date() {
    let db = TestDb::tx().await;
    let status = schema_versions_match(db.pool()).await.unwrap();
    assert_eq!(status, SchemaStatus::UpToDate);
    assert!(status.is_match());
}

#[tokio::test]
async fn empty_database_without_schemas_is_behind_and_stays_untouched() {
    let db = TestDb::pooled_empty().await;
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::Behind
    );
    let schemas: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_namespace WHERE nspname IN ('content', 'game')",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(schemas, 0, "schema_versions_match must never write");
}

#[tokio::test]
async fn behind_schema_is_detected() {
    // Only `content` applied: the game schema has nothing.
    let db = TestDb::pooled().await;
    exec(db.pool(), "DROP TABLE game._sqlx_migrations").await;
    let status = schema_versions_match(db.pool()).await.unwrap();
    assert_eq!(status, SchemaStatus::Behind);
    assert!(!status.is_match());
    // A pending migration inside a schema that has a tracking table is Behind too.
    exec(db.pool(), "CREATE TABLE game._sqlx_migrations (version bigint PRIMARY KEY, description text NOT NULL, installed_on timestamptz NOT NULL DEFAULT now(), success boolean NOT NULL, checksum bytea NOT NULL, execution_time bigint NOT NULL)").await;
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::Behind
    );
}

#[tokio::test]
async fn database_newer_than_the_binary_is_ahead_and_not_a_match() {
    let db = TestDb::pooled().await;
    exec(db.pool(), "INSERT INTO game._sqlx_migrations (version, description, success, checksum, execution_time) VALUES (999999, 'from a newer server', true, '\\x00', 0)").await;
    let status = schema_versions_match(db.pool()).await.unwrap();
    assert_eq!(status, SchemaStatus::Ahead);
    assert!(!status.is_match());
    // migrate_all refuses it too instead of running an older binary against a newer schema.
    assert!(migrate_all(db.pool()).await.is_err());
}

#[tokio::test]
async fn changed_checksum_is_reported_and_not_a_match() {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        "UPDATE content._sqlx_migrations SET checksum = '\\x00' WHERE version = 0",
    )
    .await;
    let status = schema_versions_match(db.pool()).await.unwrap();
    assert_eq!(status, SchemaStatus::ChecksumMismatch);
    assert!(!status.is_match());
    assert!(migrate_all(db.pool()).await.is_err());
}

#[tokio::test]
async fn failed_migration_is_dirty_and_not_a_match() {
    let db = TestDb::tx().await;
    exec(
        db.pool(),
        "UPDATE game._sqlx_migrations SET success = false WHERE version = 0",
    )
    .await;
    let status = schema_versions_match(db.pool()).await.unwrap();
    assert_eq!(status, SchemaStatus::Dirty);
    assert!(!status.is_match());
}

#[tokio::test]
async fn migrate_all_waits_for_the_migration_lock() {
    let db = TestDb::pooled_empty().await;
    // A separate connection plays "another server in the middle of migrating".
    let mut holder = db.pool().acquire().await.unwrap();
    sqlx::query("SELECT pg_advisory_lock($1)")
        .bind(ro_db::MIGRATE_LOCK_KEY)
        .execute(&mut *holder)
        .await
        .unwrap();

    let pool = db.pool().clone();
    let migrating = tokio::spawn(async move { migrate_all(&pool).await });
    tokio::time::sleep(std::time::Duration::from_millis(500)).await;
    assert!(
        !migrating.is_finished(),
        "migrate_all must wait for the lock"
    );
    let schemas: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM pg_namespace WHERE nspname IN ('content', 'game')",
    )
    .fetch_one(&mut *holder)
    .await
    .unwrap();
    assert_eq!(schemas, 0, "nothing may be created while the lock is held");

    sqlx::query("SELECT pg_advisory_unlock($1)")
        .bind(ro_db::MIGRATE_LOCK_KEY)
        .execute(&mut *holder)
        .await
        .unwrap();
    tokio::time::timeout(std::time::Duration::from_secs(30), migrating)
        .await
        .unwrap()
        .unwrap()
        .unwrap();
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
}

// ---------------------------------------------------------------- baseline (K100)

/// Columns (with comments), constraints, indexes, relation comments and every row of every table of
/// the `content` and `game` schemas, without the tracking tables: enough to tell two differently
/// built schemas apart, seed rows included.
async fn schema_shape(p: &PgPool) -> Vec<String> {
    let queries = [
        "SELECT c.table_schema || '.' || c.table_name || '.' || c.column_name || ' ' || c.data_type || ' ' || c.is_nullable || ' ' || coalesce(c.column_default, '') || ' ' || coalesce(col_description((quote_ident(c.table_schema) || '.' || quote_ident(c.table_name))::regclass, c.ordinal_position::int), '') FROM information_schema.columns c WHERE c.table_schema IN ('content', 'game') AND c.table_name <> '_sqlx_migrations'",
        "SELECT n.nspname || '.' || c.conname || ' ' || pg_get_constraintdef(c.oid) FROM pg_constraint c JOIN pg_namespace n ON n.oid = c.connamespace WHERE n.nspname IN ('content', 'game') AND c.conrelid <> 'content._sqlx_migrations'::regclass AND c.conrelid <> 'game._sqlx_migrations'::regclass",
        "SELECT schemaname || ' ' || indexdef FROM pg_indexes WHERE schemaname IN ('content', 'game') AND tablename <> '_sqlx_migrations'",
        "SELECT n.nspname || '.' || c.relname || ' ' || coalesce(obj_description(c.oid, 'pg_class'), '') FROM pg_class c JOIN pg_namespace n ON n.oid = c.relnamespace WHERE n.nspname IN ('content', 'game') AND c.relkind IN ('r', 'v', 'S', 'i', 'p')",
    ];
    let mut shape = Vec::new();
    for q in queries {
        let rows: Vec<String> = sqlx::query_scalar(q).fetch_all(p).await.unwrap();
        shape.extend(rows);
    }
    let tables: Vec<String> = sqlx::query_scalar(
        "SELECT quote_ident(schemaname) || '.' || quote_ident(tablename) FROM pg_tables WHERE schemaname IN ('content', 'game') AND tablename <> '_sqlx_migrations' ORDER BY 1",
    )
    .fetch_all(p)
    .await
    .unwrap();
    for table in tables {
        // Columns filled by `now()` hold the time the row was built, not schema content.
        let build_time: Vec<String> = sqlx::query_scalar(
            "SELECT attname::text FROM pg_attribute a JOIN pg_attrdef d ON d.adrelid = a.attrelid AND d.adnum = a.attnum              WHERE a.attrelid = $1::regclass AND pg_get_expr(d.adbin, d.adrelid) ILIKE '%now()%'",
        )
        .bind(&table)
        .fetch_all(p)
        .await
        .unwrap();
        let left_out = build_time
            .iter()
            .map(|c| format!("'{}'", c.replace('\'', "''")))
            .collect::<Vec<_>>()
            .join(", ");
        let rows: Vec<String> = sqlx::query_scalar(sqlx::AssertSqlSafe(format!(
            "SELECT 'row {table} ' || (to_jsonb(t) - ARRAY[{left_out}]::text[])::text FROM {table} t"
        )))
        .fetch_all(p)
        .await
        .unwrap();
        shape.extend(rows);
    }
    shape.sort();
    shape
}

/// The shape of a database built from the baselines: the rollback-mode database (`migrate_all` on
/// a new database), read before the test takes a `pooled_empty` lease (one heavy slot per process).
async fn baseline_shape() -> Vec<String> {
    let built = TestDb::tx().await;
    let shape = schema_shape(built.pool()).await;
    assert!(
        shape.len() > 500,
        "vacuum guard: the shape must cover the real schema, got {} lines",
        shape.len()
    );
    // vacuum guard: seed rows of both schemas are part of it
    assert!(
        shape
            .iter()
            .any(|l| l.starts_with("row game.server_settings ")),
        "game seed rows"
    );
    assert!(
        shape.iter().any(|l| l.starts_with("row content.")),
        "content seed rows"
    );
    shape
}

#[tokio::test]
async fn a_database_on_the_whole_archived_chain_gets_the_baseline_marked_applied() {
    let built = baseline_shape().await;
    let old = TestDb::pooled_empty().await;
    apply_archived_chain(old.pool()).await.unwrap();
    let archived_content = versions(old.pool(), "content._sqlx_migrations").await;
    // vacuum guard: the old database really holds the archived chain
    assert_eq!(archived_content.first(), Some(&1));
    assert!(archived_content.len() >= 12, "{archived_content:?}");
    // Read-only check: the whole archived chain counts as the baseline; migrations that follow the
    // baseline (content 0013 ...) are still to be applied.
    let expected_status = if has_later_migrations() {
        SchemaStatus::Behind
    } else {
        SchemaStatus::UpToDate
    };
    assert_eq!(
        schema_versions_match(old.pool()).await.unwrap(),
        expected_status
    );
    let before = schema_shape(old.pool()).await;

    migrate_all(old.pool()).await.unwrap();
    assert_eq!(
        versions(old.pool(), "content._sqlx_migrations").await,
        expected_versions("content")
    );
    assert_eq!(
        versions(old.pool(), "game._sqlx_migrations").await,
        expected_versions("game")
    );
    assert_eq!(
        schema_versions_match(old.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
    let after = schema_shape(old.pool()).await;
    // Nothing was rebuilt: without later migrations the schema is the one the archived chain made ...
    if !has_later_migrations() {
        assert_eq!(after, before);
    }
    // ... and the baseline (plus the later migrations) builds exactly that schema, seed rows included.
    // That the baseline alone equals the archived chain is the unit test
    // `each_baseline_is_its_header_and_the_archive_concatenated`.
    assert_eq!(built, after);
}

#[tokio::test]
async fn a_database_on_part_of_the_archived_chain_is_finished_and_gets_the_baseline() {
    let built = baseline_shape().await;
    let db = TestDb::pooled_empty().await;
    apply_archived_chain_partly(db.pool(), 1).await.unwrap();
    let partial = versions(db.pool(), "content._sqlx_migrations").await;
    // vacuum guard: one archived content migration is missing
    assert_eq!(partial.first(), Some(&1));
    assert!(partial.len() >= 11, "{partial:?}");
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::Behind
    );
    migrate_all(db.pool()).await.unwrap();
    assert_eq!(
        versions(db.pool(), "content._sqlx_migrations").await,
        expected_versions("content")
    );
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
    assert_eq!(schema_shape(db.pool()).await, built);
}

// ---------------------------------------------------------------- the order at a join (P9-343)

/// The migrations Phase 5 brought into Phase 8 at their join (K317, merge 8afd0ded4), numbered below the Phase 8
/// set (game 0440 to 0460, content 0400 and 0401) and later ones: a database that ran the other branch first gets
/// them after the higher versions.
const JOINED_LATE: [(&str, i64); 32] = [
    ("content", 110),
    ("content", 111),
    ("content", 175),
    ("content", 176),
    ("content", 177),
    ("content", 182),
    ("content", 200),
    ("content", 201),
    ("content", 230),
    ("content", 240),
    ("content", 250),
    ("content", 280),
    ("content", 290),
    ("content", 291),
    ("content", 300),
    ("content", 301),
    ("content", 302),
    ("content", 303),
    ("content", 304),
    ("content", 310),
    ("content", 311),
    ("content", 312),
    ("content", 319),
    ("content", 330),
    ("content", 331),
    ("content", 332),
    ("content", 9005),
    ("content", 9006),
    ("content", 9007),
    ("content", 9008),
    ("game", 220),
    ("game", 221),
];

/// The migrations of the Phase 8 branch when Phase 5 joined it (the first parent of merge 8afd0ded4): the database
/// of that branch. Every later migration (the Phase 6 and 7 joins, Phase 9) may build on the joined-late ones
/// (content 0550 and 0553 read `zone_map.landing_level_number` of 0300), so it comes after them, as on a server.
const PHASE_EIGHT_AT_THE_JOIN: [(&str, &[i64]); 2] = [
    (
        "content",
        &[
            0, 13, 14, 15, 16, 18, 20, 22, 23, 24, 25, 26, 27, 28, 29, 30, 31, 32, 33, 34, 35, 36,
            37, 38, 39, 41, 42, 43, 44, 45, 46, 50, 51, 54, 55, 56, 57, 80, 90, 91, 95, 96, 100,
            101, 102, 103, 104, 105, 106, 130, 131, 132, 133, 134, 140, 150, 160, 161, 170, 172,
            173, 174, 178, 179, 180, 181, 183, 184, 400, 401, 9001, 9002, 9003,
        ],
    ),
    (
        "game",
        &[
            0, 11, 12, 17, 19, 21, 45, 47, 48, 49, 51, 52, 70, 80, 90, 91, 92, 93, 94, 440, 441,
            442, 443, 444, 451, 452, 453, 454, 455, 456, 457, 458, 459,
        ],
    ),
];

/// P9-343, the drill of the migration order at a join: a database that ran the Phase 8 branch's migrations, and
/// then gets the branch joined late below its higher versions (and every migration after the join), ends with the
/// versions, the schema and the seed rows of a fresh database built in version order.
#[tokio::test]
async fn a_branch_joined_late_gives_the_database_of_a_fresh_build() {
    let built = baseline_shape().await;
    let db = TestDb::pooled_empty().await;
    let mut held_back: Vec<(&str, i64)> = Vec::new();
    for (schema, at_join) in PHASE_EIGHT_AT_THE_JOIN {
        held_back.extend(
            expected_versions(schema)
                .into_iter()
                .filter(|v| !at_join.contains(v))
                .map(|v| (schema, v)),
        );
    }
    // vacuum guard: the joined-late branch is held back with the migrations after the join
    assert!(JOINED_LATE.iter().all(|m| held_back.contains(m)));
    apply_all_but(db.pool(), &held_back).await.unwrap();
    for schema in ["content", "game"] {
        let tracking = if schema == "content" {
            "content._sqlx_migrations"
        } else {
            "game._sqlx_migrations"
        };
        let applied = versions(db.pool(), tracking).await;
        let late: Vec<i64> = JOINED_LATE
            .iter()
            .filter(|(of, _)| *of == schema)
            .map(|(_, version)| *version)
            .collect();
        // vacuum guard: every held-back migration exists, none was applied, and a higher one was.
        let all = expected_versions(schema);
        assert!(late.iter().all(|v| all.contains(v)), "{schema}: {late:?}");
        assert!(late.iter().all(|v| !applied.contains(v)), "{schema}");
        let lowest = late.iter().min().copied().unwrap();
        assert!(
            applied.iter().any(|v| *v > lowest),
            "{schema}: nothing above the late branch was applied first"
        );
    }
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::Behind
    );
    migrate_all(db.pool()).await.unwrap();
    assert_eq!(
        versions(db.pool(), "content._sqlx_migrations").await,
        expected_versions("content")
    );
    assert_eq!(
        versions(db.pool(), "game._sqlx_migrations").await,
        expected_versions("game")
    );
    assert_eq!(
        schema_versions_match(db.pool()).await.unwrap(),
        SchemaStatus::UpToDate
    );
    assert_eq!(schema_shape(db.pool()).await, built);
}
