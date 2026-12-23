//! Phase 3 Task 9 (K133): the server-owned tables `content.mechanic_setting` and `game.economy_log`.
//! Rollback-mode database (`TestDb::tx`): nothing a test seeds is committed. A refused statement
//! aborts the test's transaction, so every refusal is the last database statement of its own
//! `TestDb::tx()` and is asserted by SQLSTATE and constraint name ([`assert_refused`]): an aborted
//! transaction (25P02) never counts as a refusal. `RO_TEST_DB_URL` is mandatory (db category, never
//! skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, MORPH_ARRAY_LEN, NewCharacter,
    PasswordHash, PgAccountRepo, PgCharacterRepo, StartGrant,
};
use sqlx::{AssertSqlSafe, PgPool};

#[path = "phase3_tables/economy_log.rs"]
mod economy_log;
#[path = "phase3_tables/mechanic_setting.rs"]
mod mechanic_setting;
#[path = "phase3_tables/mechanic_setting_rows.rs"]
mod mechanic_setting_rows;
#[path = "phase3_tables/schema.rs"]
mod schema;

/// SQLSTATE of a violated CHECK constraint.
const CHECK_VIOLATION: &str = "23514";
/// SQLSTATE of a violated foreign key.
const FOREIGN_KEY_VIOLATION: &str = "23503";

/// The statement was refused by `constraint` with `sqlstate`. An accepted statement and every
/// other error fail the test.
#[track_caller]
fn assert_refused(result: Result<(), sqlx::Error>, sqlstate: &str, constraint: &str, what: &str) {
    match result {
        Ok(()) => panic!("{what}: accepted"),
        Err(sqlx::Error::Database(e)) => assert_eq!(
            (e.code().as_deref(), e.constraint()),
            (Some(sqlstate), Some(constraint)),
            "{what}: {e}"
        ),
        Err(other) => panic!("{what}: {other}"),
    }
}

async fn texts(pool: &PgPool, sql: &str) -> Vec<String> {
    sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_all(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"))
}

/// Test content rows (not the real tables): a class, its start row, a level and a zone.
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;

/// The content rows the character's foreign keys need.
async fn seed(db: &TestDb) {
    let statements = [
        format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 100, 60, 60, 40, 40, \
             0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned(),
        format!(
            "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
             100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        ),
    ];
    for sql in statements {
        sqlx::raw_sql(AssertSqlSafe(sql.clone()))
            .execute(db.pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

/// A seeded database and a new character, the owner of the log rows.
async fn character() -> (TestDb, CharacterRow) {
    let db = TestDb::tx().await;
    seed(&db).await;
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("EconomyLog", &hash)
        .await
        .unwrap();
    let row = PgCharacterRepo::new(db.pool().clone())
        .create(&NewCharacter {
            account: account.id,
            name: "EconomyLogHero".to_owned(),
            nation: KARUS,
            race: RACE,
            class: CLASS,
            level: 1,
            experience: 0,
            health: 41,
            mana: 21,
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            zone_id: ZONE,
            position: Vec3::new(1.0, 2.0, 3.0),
            rotation_yaw: 0.0,
            appearance: Appearance {
                skin_color_index: 0,
                eye_index: 0,
                hair_index: 0,
                hair_color: 0,
                eye_color: 0,
                lip_edge_color: 0,
                lip_center_color: 0,
                eye_shadow_color: 0,
                eyelash_color: 0,
                head_tattoo_image_index: 0,
                tattoo_color: 0,
                mask_scalar: 0,
                fade_distance: 0,
                morph_array: vec![0; MORPH_ARRAY_LEN],
            },
            start: StartGrant::default(),
            guessed_fields: vec![],
        })
        .await
        .unwrap();
    (db, row)
}

const ITEM: i16 = 1;
const GOLD: i16 = 2;
const ITEM_ID: i32 = 910_001;
/// An item id no test seeds.
const UNKNOWN_ITEM_ID: i32 = 910_002;

/// A `content.item` row with every NOT NULL column at its zero value (the key set).
async fn seed_item(pool: &PgPool) {
    sqlx::raw_sql(AssertSqlSafe(format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '{ITEM_ID}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$"
    )))
    .execute(pool)
    .await
    .unwrap();
}
