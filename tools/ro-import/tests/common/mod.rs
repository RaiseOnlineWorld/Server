//! Fixtures built by the tests: a snapshot directory with its manifest and a mapping directory.
#![allow(dead_code, reason = "each test binary uses a part of it")]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::time::Duration;

use ro_db::PgPool;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::registry::RegistrySteps;
use ro_import::snapshot::Snapshot;
use ro_util::ClientBuild;
use sha2::{Digest, Sha256};
use sqlx::AssertSqlSafe;
use tempfile::TempDir;

pub mod shared;

pub const BUILD: &str = "2026-12-23";

pub fn build(id: &str) -> ClientBuild {
    ClientBuild::new(id).unwrap()
}

/// A snapshot of one build (or several) and mappings, in a temporary directory.
pub struct Fixture {
    dir: TempDir,
    files: BTreeMap<(String, String), Vec<u8>>,
}

impl Fixture {
    pub fn new() -> Self {
        let dir = tempfile::tempdir().unwrap();
        fs::create_dir(dir.path().join("mapping")).unwrap();
        fs::create_dir(dir.path().join("builds")).unwrap();
        Self {
            dir,
            files: BTreeMap::new(),
        }
    }

    pub fn builds_dir(&self) -> PathBuf {
        self.dir.path().join("builds")
    }

    pub fn mapping_dir(&self) -> PathBuf {
        self.dir.path().join("mapping")
    }

    /// Writes (or replaces) a file of the snapshot of `BUILD` and updates the manifest.
    pub fn file(&mut self, path: &str, content: impl AsRef<[u8]>) -> &mut Self {
        self.file_of(BUILD, path, content)
    }

    /// The same for another build.
    pub fn file_of(&mut self, build: &str, path: &str, content: impl AsRef<[u8]>) -> &mut Self {
        let full = self.builds_dir().join(build).join(path);
        fs::create_dir_all(full.parent().unwrap()).unwrap();
        fs::write(full, content.as_ref()).unwrap();
        self.files.insert(
            (build.to_owned(), path.to_owned()),
            content.as_ref().to_vec(),
        );
        self.write_manifest(build);
        self
    }

    fn write_manifest(&self, build: &str) {
        let mut text = format!(
            "client_build = \"{build}\"\ncreated_at = \"2026-12-07T00:00:00Z\"\nsource_root = {{ test = \"fixture\" }}\ngenerated_by = \"test\"\n"
        );
        for ((_, path), content) in self.files.iter().filter(|((b, _), _)| b == build) {
            let sha = hex::encode(Sha256::digest(content));
            text.push_str(&format!(
                "\n[[file]]\npath = \"{path}\"\norigin = \"test\"\nsha256 = \"{sha}\"\n"
            ));
            if path.ends_with(".jsonl") {
                let rows = content.split_inclusive(|&b| b == b'\n').count();
                text.push_str(&format!("rows = {rows}\n"));
            }
        }
        fs::write(self.builds_dir().join(build).join("manifest.toml"), text).unwrap();
    }

    /// Writes a mapping file.
    pub fn mapping(&mut self, table: &str, text: &str) -> &mut Self {
        fs::write(self.mapping_dir().join(format!("{table}.toml")), text).unwrap();
        self
    }

    pub fn options(&self) -> ImportOptions {
        self.options_of(BUILD)
    }

    pub fn options_of(&self, id: &str) -> ImportOptions {
        ImportOptions {
            builds_dir: self.builds_dir(),
            build: build(id),
            mapping_dir: self.mapping_dir(),
            only: None,
            registry: ExtractorRegistry::builtin(),
            registries: RegistrySteps::builtin(),
            repository_root: self.dir.path().to_owned(),
        }
    }

    pub fn snapshot(&self) -> Snapshot {
        Snapshot::open(&self.builds_dir().join(BUILD), &build(BUILD)).unwrap()
    }
}

/// Parses a mapping whose file name is its table name.
pub fn parse(text: &str, registry: &ExtractorRegistry) -> Mapping {
    let stem = text
        .split('"')
        .nth(1)
        .and_then(|t| t.split('.').nth(1))
        .unwrap();
    parse_mapping(stem, text, registry).unwrap_or_else(|e| panic!("{e:?}"))
}

/// The committed fixture `tests/fixtures/snap-mini`.
pub fn snap_mini() -> (ImportOptions, String) {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/snap-mini");
    let options = ImportOptions {
        builds_dir: dir.join("builds"),
        build: build(BUILD),
        mapping_dir: dir.join("mapping"),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: dir.clone(),
    };
    (options, fs::read_to_string(dir.join("schema.sql")).unwrap())
}

/// Runs SQL text of a test, several statements if needed.
pub async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// A query whose single text column is returned, one entry per row.
pub async fn texts(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

/// Waits until a session of this database waits for a lock; fails after 30 seconds.
pub async fn wait_until_blocked(pool: &PgPool) {
    for _ in 0..600 {
        let waiting: i64 = sqlx::query_scalar(
            "SELECT count(*) FROM pg_stat_activity WHERE datname = current_database() AND wait_event_type = 'Lock'",
        )
        .fetch_one(pool)
        .await
        .unwrap();
        if waiting > 0 {
            return;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    panic!("no session waits for a lock");
}

pub async fn count(pool: &PgPool, table: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!("SELECT count(*) FROM {table}")))
        .fetch_one(pool)
        .await
        .unwrap_or_else(|e| panic!("{table}: {e}"))
}

/// Mapping of `content.<table>`: `id` (key) and `val`, from `<table>.jsonl`.
pub fn simple_mapping(table: &str) -> String {
    format!(
        r#"target = "content.{table}"
kind = "imported"
status = "verified"
basis = "test"
key = ["id"]

[[source]]
file = "{table}.jsonl"
table = "X"

[[column]]
target = "id"
source = "Id"
ty = "integer"

[[column]]
target = "val"
source = "Val"
ty = "integer"
nullable = true
"#
    )
}

/// DDL that fits [`simple_mapping`].
pub fn simple_table(table: &str) -> String {
    format!("CREATE TABLE content.{table} (id integer PRIMARY KEY, val integer);")
}

/// Rows for [`simple_mapping`].
pub fn simple_rows(rows: &[(i32, i32)]) -> String {
    rows.iter()
        .map(|(id, val)| format!("{{\"Id\":{id},\"Val\":{val}}}\n"))
        .collect()
}

// --- real mappings and owners of game rows (cross-group keys, ruling P64) -----------------------------

/// The repository root.
pub fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// Options that import the named mappings of `docs/data/mapping` (copied into a directory of their own)
/// from the real snapshot of `BUILD`.
pub fn real_mapping_options(names: &[&str]) -> (TempDir, ImportOptions) {
    let dir = tempfile::tempdir().unwrap();
    for name in names {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build(BUILD),
        mapping_dir: dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    (dir, options)
}

/// The 14a content tables a `game.character` row refers to (level, race/nation/class combination).
pub const CHARACTER_CONTENT: [&str; 3] = ["level_exp", "class_coefficient", "class_start"];

/// A placeholder in the form of an argon2id PHC string; not the hash of any password.
pub const PLACEHOLDER_HASH: &str = "$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHQ$aGFzaGhhc2hoYXNo";

/// SQL for account `account_id` (nation 1, login `owner<account_id>`) and its characters (id, name) in
/// slots 0.., each a level-1 warrior of nation 1 in Dorion (race 8, class 106, zone 7000; class_start.md
/// section 6). The ids are chosen (`OVERRIDING SYSTEM VALUE`). Needs [`CHARACTER_CONTENT`] imported.
pub fn owners_sql(account_id: i64, characters: &[(i64, &str)]) -> String {
    let mut sql = format!(
        "INSERT INTO game.account (account_id, login_name, password_hash, nation) OVERRIDING SYSTEM VALUE \
         VALUES ({account_id}, 'owner{account_id}', '{PLACEHOLDER_HASH}', 1);"
    );
    for (slot, (character_id, name)) in characters.iter().enumerate() {
        sql.push_str(&format!(
            " INSERT INTO game.character (character_id, account_id, slot, name, nation, race, class, health, mana, \
             strength, stamina, dexterity, intelligence, charisma, stat_points, skill_point0, zone_id, position_x, \
             position_y, position_z, rotation_yaw, skin_color_index, eye_index, hair_index, hair_color, eye_color, \
             lip_edge_color, lip_center_color, eye_shadow_color, eyelash_color, head_tattoo_image_index, tattoo_color, \
             mask_scalar, fade_distance, morph_array) OVERRIDING SYSTEM VALUE VALUES ({character_id}, {account_id}, \
             {slot}, '{name}', 1, 8, 106, 41, 21, 70, 70, 60, 50, 40, 10, 0, 7000, -103610, -2891, -57, 0, 0, 0, 0, \
             -1, 0, 0, 0, 0, 0, 255, 0, 16, 1, decode(repeat('00', 123), 'hex'));"
        ));
    }
    sql
}

/// Imports [`CHARACTER_CONTENT`] from the real snapshot and writes [`owners_sql`] for each account.
pub async fn add_owners(pool: &PgPool, accounts: &[(i64, &[(i64, &str)])]) {
    let (_dir, options) = real_mapping_options(&CHARACTER_CONTENT);
    ro_import::run_import(pool, &options).await.unwrap();
    for (account_id, characters) in accounts {
        exec(pool, &owners_sql(*account_id, characters)).await;
    }
}

/// The constraint a statement violates: `None` if it succeeds, the constraint name of the database error
/// otherwise (its SQLSTATE if the error names no constraint). Panics on any other error.
pub async fn violated(pool: &PgPool, sql: &str) -> Option<String> {
    match sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
    {
        Ok(_) => None,
        Err(sqlx::Error::Database(e)) => Some(e.constraint().map_or_else(
            || e.code().map_or_else(String::new, |c| c.into_owned()),
            ToOwned::to_owned,
        )),
        Err(other) => panic!("{sql}: {other}"),
    }
}

/// [`owners_sql`] with the key checks off, for a test whose database must not hold an import of the real
/// 14a content (a fixture import of its own): the account and characters exist, their own keys to
/// `content.level_exp` and `content.class_start` are not checked. Keys that refer to them are checked
/// as usual afterwards.
pub async fn add_owners_without_their_content(
    pool: &PgPool,
    account_id: i64,
    characters: &[(i64, &str)],
) {
    exec(
        pool,
        &format!(
            "BEGIN; SET LOCAL session_replication_role = replica; {} COMMIT;",
            owners_sql(account_id, characters)
        ),
    )
    .await;
}
