//! The content of a server that was set up as the operator does it: the whole import of one client build, the
//! migrations that come with that build, the spawns of the level export, the drop lists and the decided quest
//! rows.

use std::path::PathBuf;

use ro_content::{Content, load_content};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::drops::{CopyOptions, run_drop_copy};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::quest_decisions::seed_quest_decisions;
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_util::{ClientBuild, NpcId};
use sqlx::AssertSqlSafe;

/// One client build: its snapshot, its script folder and what its data holds.
pub struct Build {
    /// The snapshot folder below `data/builds`.
    pub name: &'static str,
    /// The script folder, from the repository root.
    pub scripts: &'static str,
    /// The quests of its quest packages.
    pub quests: usize,
    /// The quests that end at another NPC (`is_other_npc`): each gets a test row for its end too.
    pub deliveries: usize,
    /// The content migrations that come with the build and are not in `migrations/content` yet (content 0171 and
    /// on for 2026-12-17), from the repository root; they run in name order after the import, before the spawns.
    pub migrations: Option<&'static str>,
    /// Whether the nation zones open the older levels again (`serve_levels_of_2026_12_04`): only the snapshot of
    /// 2026-12-04, which lacks two of the renewed levels content 0171 binds. Client build 2026-12-17 has them all
    /// and serves the renewed castles, where its Hexcaller stands.
    pub serves_older_levels: bool,
}

/// The NPC that offers every quest in [`with_every_quest_offered`], and the one that ends the deliveries.
/// Both have a seed (`content.npc_stat`), as every NPC of Dorion has.
pub const GIVER: NpcId = NpcId(7114);
pub const RECEIVER: NpcId = NpcId(7111);

pub fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The migrations of the build, in name order.
fn build_migrations(build: &Build) -> Vec<(String, String)> {
    let Some(folder) = build.migrations else {
        return Vec::new();
    };
    let folder = repository_root().join(folder);
    let mut files: Vec<PathBuf> = std::fs::read_dir(&folder)
        .unwrap_or_else(|error| panic!("{}: {error}", folder.display()))
        .map(|entry| entry.unwrap().path())
        .filter(|path| path.extension().is_some_and(|extension| extension == "sql"))
        .collect();
    files.sort();
    assert!(
        !files.is_empty(),
        "vacuum guard: no migration in {}",
        folder.display()
    );
    files
        .into_iter()
        .map(|path| {
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, std::fs::read_to_string(&path).unwrap())
        })
        .collect()
}

async fn database(build: &Build) -> TestDb {
    let serves_older_levels = build.serves_older_levels;
    let migrations = build_migrations(build);
    let build = ClientBuild::new(build.name).unwrap();
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build.clone(),
        mapping_dir: repository_root().join("docs/data/mapping"),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    let spawner = SpawnerOptions {
        builds_dir: repository_root().join("data/builds"),
        build,
    };
    let mut key = KeyHasher::new();
    key.feed(ro_import::test_support::snapshot_key(&options).as_bytes());
    for (name, text) in &migrations {
        key.feed(name.as_bytes());
        key.feed(text.as_bytes());
    }
    key.feed(b"build migrations, level_spawner, copy_drops, quest_decisions");
    let (db, _) = TestDb::from_template(&key.finish(), |pool| async move {
        run_import(&pool, &options)
            .await
            .map_err(|e| e.to_string())?;
        // The zone levels of the build bind the spawn groups the spawner writes next (content 0171).
        for (name, text) in migrations {
            sqlx::raw_sql(AssertSqlSafe(text))
                .execute(&pool)
                .await
                .map_err(|e| format!("{name}: {e}"))?;
        }
        run_level_spawner(&pool, &spawner)
            .await
            .map_err(|e| e.to_string())?;
        run_drop_copy(&pool, &CopyOptions { overwrite: false })
            .await
            .map_err(|e| e.to_string())?;
        seed_quest_decisions(&pool)
            .await
            .map_err(|e| e.to_string())?;
        Ok(String::new())
    })
    .await;
    // The snapshot of 2026-12-04 lacks two of the renewed levels content 0171 binds (K248).
    if serves_older_levels {
        ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
    }
    db
}

/// The quests as the server offers them.
pub async fn official(build: &Build) -> (TestDb, Content) {
    let db = database(build).await;
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

/// The same, but [`GIVER`] offers every quest in every zone and [`RECEIVER`] ends every delivery: the
/// test-only registration of the quests that have none.
pub async fn with_every_quest_offered(build: &Build) -> (TestDb, Content) {
    let db = database(build).await;
    let rows = sqlx::query(
        "INSERT INTO content.quest_offer_switch (quest_id, quest_type, npc_id, zone_base_id, is_offered) \
         SELECT quest_id, 1, $1, 0, true FROM content.quest \
         UNION ALL SELECT quest_id, 2, $2, 0, true FROM content.quest WHERE is_other_npc",
    )
    .bind(GIVER.0)
    .bind(RECEIVER.0)
    .execute(db.pool())
    .await
    .unwrap();
    let rows = usize::try_from(rows.rows_affected()).unwrap();
    assert_eq!(rows, build.quests + build.deliveries, "vacuum guard");
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}
