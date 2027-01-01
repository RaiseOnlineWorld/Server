//! Group 14h (events, schedules, spawns), plan Task 14 Steps 5-6 (`docs/data/tables/` spawn_*, event_*,
//! zone_spawn_group, character_event_room, event_room_run (K226), character_event_ban, character_dungeon_entry; approved
//! 2026-12-07, K64, K69). No table of the group is imported: ten are `server_owned` (filled by the seed
//! command `level_spawner` and by operators, both outside this task), five are `dynamic`. So there is no
//! parity and no sample row; instead the migrations (`archive/content/0008_events_spawns.sql`,
//! `archive/game/0007_events.sql`) are compared with the mappings and the table documents, the one seed row the
//! decisions name (`game.server_settings.event_time_zone`, decision 5) is checked, and every constraint
//! is shown to refuse what the documents forbid. The read-only checks share ONE migrated database; the
//! constraint tests keep their own (`RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;
#[path = "group_14h/content.rs"]
mod content;
#[path = "group_14h/game.rs"]
mod game;
#[path = "group_14h/schema.rs"]
mod schema;

use std::borrow::Cow;
use std::fs;
use std::path::PathBuf;

use common::shared::check;
use common::{BUILD, build, count, texts};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Kind, Mapping, parse_mapping};
use ro_import::registry::RegistrySteps;
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

/// The mappings of the group, in approval order (`_approvals.md`, group 14h).
const GROUP: [&str; 16] = [
    "spawn_group",
    "spawn_point",
    "spawn_point_entry",
    "spawn_point_location",
    "zone_spawn_group",
    "event_definition",
    "event_schedule",
    "event_stage",
    "event_spawn",
    "event_completion_reward",
    "event_run",
    "event_room_run",
    "character_event_room",
    "event_state",
    "character_event_ban",
    "character_dungeon_entry",
];

/// The `server_owned` tables (content schema) and the `dynamic` ones (game schema).
const SERVER_OWNED: usize = 10;

const CHECK: &str = "23514";
const FOREIGN_KEY: &str = "23503";
const UNIQUE: &str = "23505";
const NOT_NULL: &str = "23502";
/// `ON DELETE RESTRICT`
const RESTRICT: &str = "23001";
/// A value for a `GENERATED ALWAYS` identity column.
const GENERATED_ALWAYS: &str = "428C9";

fn repository() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The mapping `docs/data/mapping/<name>.toml`.
fn mapping(name: &str) -> Mapping {
    let text =
        fs::read_to_string(repository().join(format!("docs/data/mapping/{name}.toml"))).unwrap();
    parse_mapping(name, &text, &ExtractorRegistry::builtin()).unwrap_or_else(|e| panic!("{e:?}"))
}

/// Import options for the mappings `names` of other groups (the tables the 14h keys point to), in a
/// directory of their own; the snapshot is real.
fn referred_options(names: &[&str]) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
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

/// The SQL of an insert into `table` with `columns` (column, value), where `changes` replace or add.
fn insert<'a>(
    table: &str,
    mut columns: Vec<(&'a str, String)>,
    changes: &[(&'a str, &str)],
) -> String {
    for (column, value) in changes {
        match columns.iter_mut().find(|(c, _)| c == column) {
            Some(entry) => entry.1 = (*value).to_owned(),
            None => columns.push((column, (*value).to_owned())),
        }
    }
    let names: Vec<&str> = columns.iter().map(|(c, _)| *c).collect();
    let values: Vec<&str> = columns.iter().map(|(_, v)| v.as_str()).collect();
    format!(
        "INSERT INTO {table} ({}) VALUES ({})",
        names.join(", "),
        values.join(", ")
    )
}

/// Runs `sql` (one or more statements) in its own transaction; the SQLSTATE of the error, `None` if
/// it succeeded and was committed.
async fn refusal(pool: &PgPool, sql: &str) -> Option<String> {
    fn code(sql: &str, error: sqlx::Error) -> String {
        match error {
            sqlx::Error::Database(e) => e.code().map_or_else(String::new, Cow::into_owned),
            other => panic!("{sql}: {other}"),
        }
    }
    let mut tx = pool.begin().await.unwrap();
    if let Err(e) = sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(&mut *tx)
        .await
    {
        // dropping the transaction rolls it back
        return Some(code(sql, e));
    }
    tx.commit().await.err().map(|e| code(sql, e))
}

/// Asserts that `sql` is refused with `code` (`Some`) or accepted (`None`).
async fn expect(pool: &PgPool, sql: &str, code: Option<&str>) {
    assert_eq!(refusal(pool, sql).await.as_deref(), code, "{sql}");
}

// --- read-only checks of the migrated group ---------------------------------------------------------

/// Every mapping of the group is `server_owned` (content) or `dynamic` (game), names no source and no
/// key of its own, and promises no checked reference (no table document says "the import report lists").
async fn the_mappings_are_not_imported_and_promise_no_checked_reference() {
    let mut kinds = Vec::new();
    for (i, name) in GROUP.iter().enumerate() {
        let m = mapping(name);
        let expected = if i < SERVER_OWNED {
            (Kind::ServerOwned, "content")
        } else {
            (Kind::Dynamic, "game")
        };
        assert_eq!((m.kind, m.target.schema().as_str()), expected, "{name}");
        assert_eq!(m.target.table(), *name);
        assert!(m.sources.is_empty() && m.key.is_empty(), "{name}");
        assert!(m.references.is_empty(), "{name}: {:?}", m.references);
        kinds.push(m.kind);
    }
    // vacuum guard: the 15 tables of K64 and event_room_run (K226), game.spawn_state not among them (decision 4 A)
    assert_eq!(kinds.len(), 16);
    assert!(
        !repository()
            .join("docs/data/mapping/spawn_state.toml")
            .exists()
    );
}

/// No table of the group holds rows after the migrations, except the two rows content 0037 writes
/// (K161): Death Valley's level group (switched on by content 0111, K219) and its zone 6000 link,
/// which the seed then finds "same", and the rows of Dorion's two event NPCs that content 0240 writes
/// (Phase 5 Task 15a: their group, its zone 7000 link, two server points and their entries), and Phase 7's events
/// with their schedules and the New Year's group link. The seed
/// command and the operators fill the content tables, the server the game tables.
/// `game.spawn_state` is not created (decision 4 A).
async fn the_group_tables_are_created_empty(pool: &PgPool) {
    for name in GROUP {
        let table = mapping(name).target.to_string();
        let migrated = match name {
            // Death Valley's level group of content 0037, the event NPCs' group of 0240, the New Year's of 0542
            // (no zone link: only its event brings it), the skill book bosses' of 0547 (K302 (4)) and Narungard's
            // 23:00 group of 0552 (K331; no zone link either), and Titan's Arena boss group of 0985 (P11-101; no zone
            // link: only the fight brings it)
            "spawn_group" => 1 + 1 + 1 + 1 + 1 + 1,
            "zone_spawn_group" => 1 + 1 + 1,
            // the two event NPCs of 0240 (Ayaz Ata has no point of 0542, K308 (3))
            "spawn_point" | "spawn_point_entry" => 2,
            // Phase 7's events written by migrations: the five bonus events of 0360, the seven of the New Year (0542),
            // the weekly hunting race (0544), the first Collection Race Plus, -104 `dorion_collection_race` (0910), and
            // the Five Clan crystal, -105 `five_clan_crystal` (0912, K394); the Death Match's row of 0542 waits for the
            // seed's event
            "event_definition" => 5 + 7 + 1 + 1 + 1,
            // the two Santa hours of 0542, the hunting race's week of 0544, the collection race's week of 0910 and the
            // Five Clan crystal's Sunday of 0912 (switched off)
            "event_schedule" => 2 + 1 + 1 + 1,
            // the New Year's group of 0542 and Narungard's 23:00 group of 0552
            "event_spawn" => 1 + 1,
            _ => 0,
        };
        assert_eq!(count(pool, &table).await, migrated, "{table}");
    }
    assert_eq!(
        texts(
            pool,
            "SELECT coalesce(to_regclass('game.spawn_state')::text, 'absent')"
        )
        .await,
        ["absent"]
    );
}

/// Decision 5 A (K64): one server-wide schedule time zone, fixed UTC+3 (`Etc/GMT-3`).
async fn the_event_time_zone_is_seeded_as_fixed_utc_plus_3(pool: &PgPool) {
    assert_eq!(
        texts(
            pool,
            "SELECT value FROM game.server_settings WHERE key = 'event_time_zone'"
        )
        .await,
        ["Etc/GMT-3"]
    );
    // the name is a time zone Postgres knows, three hours east of UTC in winter and in summer
    assert_eq!(
        texts(
            pool,
            "SELECT to_char(t AT TIME ZONE (SELECT value FROM game.server_settings WHERE key = 'event_time_zone'), 'HH24:MI') \
             FROM unnest(ARRAY[timestamptz '2026-01-15 21:00:00+00', timestamptz '2026-07-15 21:00:00+00']) AS t"
        )
        .await,
        ["00:00", "00:00"]
    );
}

#[tokio::test]
async fn read_only_checks_of_the_migrated_group() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    check(
        "the_mappings_are_not_imported_and_promise_no_checked_reference",
        the_mappings_are_not_imported_and_promise_no_checked_reference(),
    )
    .await;
    check(
        "every_table_and_column_is_as_its_mapping_says_with_its_rise_name",
        schema::every_table_and_column_is_as_its_mapping_says_with_its_rise_name(pool),
    )
    .await;
    check(
        "keys_checks_and_indexes_are_as_the_table_documents_say",
        schema::keys_checks_and_indexes_are_as_the_table_documents_say(pool),
    )
    .await;
    check(
        "the_group_tables_are_created_empty",
        the_group_tables_are_created_empty(pool),
    )
    .await;
    check(
        "the_event_time_zone_is_seeded_as_fixed_utc_plus_3",
        the_event_time_zone_is_seeded_as_fixed_utc_plus_3(pool),
    )
    .await;
}
