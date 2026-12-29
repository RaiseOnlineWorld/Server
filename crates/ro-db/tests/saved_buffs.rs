//! The saved buffs in the character save (plan Phase 3 Task 28; `game.character_saved_skill`,
//! `docs/data/tables/character_saved_skill.md`): a final save that carries the kept buffs replaces
//! every row of the character in the save's transaction, the entry reads them back with their end
//! instant, a save without them leaves the rows. Rollback-mode database (`TestDb::tx`), so the rows
//! the test seeds are never committed. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use jiff::{SignedDuration, Timestamp};
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, CharacterSnapshot, DbError,
    MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, SavedSkill,
    StartGrant, StartShortcut,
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
        "INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned(),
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

/// A seeded database, its repository and a new character.
async fn character() -> (TestDb, PgCharacterRepo, CharacterRow) {
    let db = TestDb::tx().await;
    seed(&db).await;
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("SavedBuffs", &hash)
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&NewCharacter {
            account: account.id,
            name: "SavedBuffHero".to_owned(),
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

/// The save of `row`'s current values with `saved`, at the logout instant `out`.
fn snapshot(
    row: &CharacterRow,
    out: Timestamp,
    saved: Option<Vec<SavedSkill>>,
) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::new(1.0, 2.0, 3.0),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience: row.experience,
        writes_level_and_experience: true,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: row.game_total_seconds,
        logged_out_at: Some(out),
        shortcuts: None,
        progress: None,
        saved_skills: saved,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    }
}

async fn stored(repo: &PgCharacterRepo, row: &CharacterRow) -> Vec<SavedSkill> {
    repo.load_entry(row.id).await.unwrap().unwrap().saved_skills
}

/// The logout instant of the tests (whole microseconds: `timestamptz`'s precision).
fn out() -> Timestamp {
    Timestamp::from_microsecond(1_800_000_000_123_456).unwrap()
}

/// `magst` §4.4 and the table's reading of `m_savedMagicMapDb`: the final save keeps each running
/// buff with the instant it ends, and the next entry reads them back exactly (ordered by skill), so
/// the time a buff has left runs on while the character is away.
#[tokio::test]
async fn saved_buffs_survive_logout_per_the_observed_rule() {
    let (_db, repo, row) = character().await;
    assert!(
        stored(&repo, &row).await.is_empty(),
        "vacuum guard: none at the start"
    );
    let kept = vec![
        SavedSkill {
            magic_id: MAGIC[1],
            expires_at: out() + SignedDuration::from_secs(600),
        },
        SavedSkill {
            magic_id: MAGIC[0],
            expires_at: out() + SignedDuration::from_millis(30_250),
        },
    ];
    repo.save_snapshot(&snapshot(&row, out(), Some(kept.clone())))
        .await
        .unwrap();
    let mut by_skill = kept.clone();
    by_skill.sort_by_key(|s| s.magic_id);
    assert_eq!(stored(&repo, &row).await, by_skill);
    // A save without them (a periodic snapshot) leaves the rows.
    repo.save_snapshot(&snapshot(&row, out(), None))
        .await
        .unwrap();
    assert_eq!(stored(&repo, &row).await, by_skill);
}

/// The next final save replaces every row: a buff that ended is gone, an empty list clears them.
#[tokio::test]
async fn saved_buffs_are_replaced_by_the_next_final_save() {
    let (_db, repo, row) = character().await;
    let first = vec![
        SavedSkill {
            magic_id: MAGIC[0],
            expires_at: out() + SignedDuration::from_secs(60),
        },
        SavedSkill {
            magic_id: MAGIC[1],
            expires_at: out() + SignedDuration::from_secs(60),
        },
    ];
    repo.save_snapshot(&snapshot(&row, out(), Some(first)))
        .await
        .unwrap();
    let second = vec![SavedSkill {
        magic_id: MAGIC[2],
        expires_at: out() + SignedDuration::from_secs(5),
    }];
    repo.save_snapshot(&snapshot(&row, out(), Some(second.clone())))
        .await
        .unwrap();
    assert_eq!(stored(&repo, &row).await, second);
    repo.save_snapshot(&snapshot(&row, out(), Some(Vec::new())))
        .await
        .unwrap();
    assert!(stored(&repo, &row).await.is_empty());
}

/// A kept buff of a skill the content does not hold breaks the magic foreign key: the whole save is
/// refused and nothing of it is written.
#[tokio::test]
async fn a_saved_buff_of_an_unknown_skill_refuses_the_save() {
    let (_db, repo, row) = character().await;
    let bad = vec![SavedSkill {
        magic_id: 999_999_999,
        expires_at: out() + SignedDuration::from_secs(60),
    }];
    let mut save = snapshot(&row, out(), Some(bad));
    save.level = row.level + 1;
    assert!(matches!(
        repo.save_snapshot(&save).await,
        Err(DbError::Query(_))
    ));
    let loaded = repo.load(row.id).await.unwrap().unwrap();
    assert_eq!(
        loaded.level, row.level,
        "the save's transaction rolled back"
    );
    assert!(stored(&repo, &row).await.is_empty());
}

/// The professions of a character (Phase 4 Task 32, K207 (5)): a save that carries them replaces every
/// row, experience and cooldown together; one without them leaves the rows.
#[tokio::test]
async fn professions_are_replaced_by_a_save_that_carries_them() {
    use ro_db::CharacterProfession;
    let (_db, repo, row) = character().await;
    let read = async || repo.load_entry(row.id).await.unwrap().unwrap().professions;
    assert!(read().await.is_empty(), "vacuum guard: none at the start");
    let profession = |crafting_type, experience, cooldown_ends_at| CharacterProfession {
        crafting_type,
        experience,
        cooldown_ends_at,
    };
    let save = async |professions| {
        let save = CharacterSnapshot {
            professions,
            ..snapshot(&row, out(), None)
        };
        repo.save_snapshot(&save).await.unwrap();
    };
    let first = vec![
        profession(8, 1_250, Some(out() + SignedDuration::from_mins(60))),
        profession(12, i64::MAX, None),
    ];
    save(Some(first.clone())).await;
    assert_eq!(read().await, first);
    save(None).await;
    assert_eq!(read().await, first, "a save without them");
    let second = vec![profession(8, 1_300, None)];
    save(Some(second.clone())).await;
    assert_eq!(read().await, second);
}
