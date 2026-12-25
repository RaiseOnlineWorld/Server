//! The progression in the character save (plan Phase 3 Task 27; G-P3-94): a snapshot carries the
//! level and the experience, and with its progression the base stats, the free stat and skill
//! points, the awake level and the loyalty; a load returns what was saved, and a snapshot without a
//! progression leaves those columns. Rollback-mode database (`TestDb::tx`), so the rows the test
//! seeds are never committed. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterProgress, CharacterRepo, CharacterRow, CharacterSnapshot,
    MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, StartGrant,
    StartShortcut,
};

/// Test content rows (not the real tables): a class, its start row, a level, a zone, three magic ids.
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
const MAGIC: [i32; 3] = [101_001, 101_002, 101_003];

/// The content rows the character's and the skill bar's foreign keys need.
async fn seed(db: &TestDb) {
    let pool = db.pool();
    let statements = [
        format!(
            "INSERT INTO content.class_coefficient VALUES ({CLASS}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ),
        format!(
            "INSERT INTO content.class_start VALUES ({RACE}, {KARUS}, 0, {CLASS}, 100, 60, 60, 40, 40, \
             0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) ON CONFLICT DO NOTHING"
        ),
        "INSERT INTO content.level_exp VALUES (1, 1000), (2, 2000) ON CONFLICT DO NOTHING"
            .to_owned(),
        format!(
            "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
             100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING"
        ),
    ];
    for sql in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for magic in MAGIC {
        // Every NOT NULL column of content.magic with its zero value, the key set.
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'magic_id' THEN '{magic}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'magic' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.magic (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        )))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("magic {magic}: {e}"));
    }
}

/// A seeded database, its repository and a new level-1 character.
async fn character() -> (TestDb, PgCharacterRepo, CharacterRow) {
    let db = TestDb::tx().await;
    seed(&db).await;
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("Progress", &hash)
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&NewCharacter {
            account: account.id,
            name: "ProgressHero".to_owned(),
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
            start: StartGrant {
                shortcuts: vec![StartShortcut {
                    bar: 7,
                    slot: 9,
                    magic_id: MAGIC[2],
                }],
                ..StartGrant::default()
            },
            guessed_fields: vec![],
        })
        .await
        .unwrap();
    (db, repo, row)
}

/// The save of `row` at level 2 with `experience` and `progress`.
fn snapshot(
    row: &CharacterRow,
    experience: i64,
    progress: Option<CharacterProgress>,
) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::new(1.0, 2.0, 3.0),
        rotation_yaw: row.rotation_yaw,
        level: 2,
        experience,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: row.game_total_seconds,
        logged_out_at: None,
        shortcuts: None,
        progress,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        quests: ro_db::QuestSave::default(),
    }
}

async fn stored(repo: &PgCharacterRepo, row: &CharacterRow) -> CharacterRow {
    repo.load_entry(row.id).await.unwrap().unwrap().row
}

fn progress_of(row: &CharacterRow) -> CharacterProgress {
    CharacterProgress {
        strength: row.strength,
        stamina: row.stamina,
        dexterity: row.dexterity,
        intelligence: row.intelligence,
        charisma: row.charisma,
        stat_points: row.stat_points,
        skill_points: row.skill_points,
        awake_level: row.awake_level,
        class: row.class,
        loyalty: Some(row.loyalty),
        loyalty_monthly: row.loyalty_monthly,
    }
}

#[tokio::test]
async fn level_experience_and_points_survive_save_and_load() {
    let (_db, repo, row) = character().await;
    // Vacuum guard: the stored values are the creation's before the save.
    let created = stored(&repo, &row).await;
    assert_eq!(
        (created.level, created.experience, created.stat_points),
        (1, 0, 0)
    );
    let mut skill_points = [0; 11];
    skill_points[0] = 4;
    skill_points[5] = 3;
    skill_points[8] = 1;
    let progress = CharacterProgress {
        strength: 104,
        stamina: 61,
        dexterity: 60,
        intelligence: 40,
        charisma: 41,
        stat_points: 7,
        skill_points,
        awake_level: 0,
        class: row.class,
        loyalty: Some(1250),
        loyalty_monthly: 75,
    };
    repo.save_snapshot(&snapshot(&row, 1234, Some(progress)))
        .await
        .unwrap();
    let loaded = stored(&repo, &row).await;
    assert_eq!((loaded.level, loaded.experience), (2, 1234));
    assert_eq!(progress_of(&loaded), progress);
    // A save without a progression leaves the progression columns (a level and experience change).
    repo.save_snapshot(&snapshot(&row, 1500, None))
        .await
        .unwrap();
    let loaded = stored(&repo, &row).await;
    assert_eq!(loaded.experience, 1500);
    assert_eq!(progress_of(&loaded), progress);
}

#[tokio::test]
async fn a_refused_progression_rolls_the_whole_save_back() {
    let (_db, repo, row) = character().await;
    let progress = CharacterProgress {
        stat_points: -1,
        ..progress_of(&row)
    };
    // The table's CHECK refuses it: the save fails inside its own transaction (a savepoint of the
    // test's), so its first UPDATE (level 2, experience 999) is rolled back with it (review m-5).
    assert!(
        repo.save_snapshot(&snapshot(&row, 999, Some(progress)))
            .await
            .is_err()
    );
    let stored = stored(&repo, &row).await;
    assert_eq!(
        (stored.level, stored.experience, stored.stat_points),
        (1, 0, 0)
    );
}
