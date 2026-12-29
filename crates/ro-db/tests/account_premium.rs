//! The premiums of an account in the character save (plan Phase 4 Task 14; `game.account_premium`,
//! `docs/data/tables/account_premium.md`): a save that carries them writes the held rows and deletes
//! the removed ones in its transaction, the entry reads them back, a save without them leaves the
//! rows, a row bought meanwhile stays, and the memory repository does the same. Rollback-mode database
//! (`TestDb::tx`). `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::sync::Arc;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountPremium, AccountPremiumSave, AccountRepo, Appearance, CharacterRepo, CharacterRow,
    CharacterSnapshot, DbError, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter,
    PasswordHash, PgAccountRepo, PgCharacterRepo, StartGrant,
};
use ro_util::{AccountId, ManualClock};

/// Test content rows (not the real tables): a class, its start row, a level, a zone, four premiums.
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;

/// The content rows the character's and the premiums' foreign keys need.
async fn seed(db: &TestDb) {
    let mut statements = vec![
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
    for kind in 1..=4 {
        let zeros = ", 0".repeat(31);
        statements.push(format!(
            "INSERT INTO content.premium_type VALUES ({kind}{zeros}) ON CONFLICT DO NOTHING"
        ));
    }
    for sql in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(db.pool())
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

fn new_character(account: AccountId, name: &str) -> NewCharacter {
    NewCharacter {
        account,
        name: name.to_owned(),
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
    }
}

/// A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

/// The save of `row`'s current values with `premiums`.
fn snapshot(row: &CharacterRow, premiums: Option<AccountPremiumSave>) -> CharacterSnapshot {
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
        logged_out_at: row.logged_out_at,
        shortcuts: None,
        progress: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    }
}

fn premium(kind: i16, server: i16, ends_at_s: i64, is_active: bool) -> AccountPremium {
    AccountPremium {
        premium_type: kind,
        active_server: server,
        expires_at: Timestamp::from_second(ends_at_s).unwrap(),
        is_active,
    }
}

fn save(rows: &[AccountPremium], removed: &[(i16, i16)]) -> AccountPremiumSave {
    AccountPremiumSave {
        rows: rows.to_vec(),
        removed: removed.to_vec(),
    }
}

async fn stored<R: CharacterRepo>(repo: &R, row: &CharacterRow) -> Vec<AccountPremium> {
    repo.load_entry(row.id).await.unwrap().unwrap().premiums
}

/// The same steps on either repository; `buy` writes a row as a purchase outside the game does.
async fn steps<R: CharacterRepo>(repo: &R, row: &CharacterRow, other: &CharacterRow) {
    assert!(
        stored(repo, row).await.is_empty(),
        "vacuum guard: none at the start"
    );
    let (farm, battle) = (premium(3, 0, 2_000, true), premium(2, 1, 9_000, false));
    repo.save_snapshot(&snapshot(row, Some(save(&[farm, battle], &[]))))
        .await
        .unwrap();
    assert_eq!(
        stored(repo, row).await,
        [battle, farm],
        "by kind and server"
    );
    // The account's, not the character's: its other character enters with them.
    assert_eq!(stored(repo, other).await, [battle, farm]);
    // A save without them (nothing changed in the game) leaves the rows.
    repo.save_snapshot(&snapshot(row, None)).await.unwrap();
    assert_eq!(stored(repo, row).await, [battle, farm]);
    // The active mark moves and an end grows in one save.
    let farm = premium(3, 0, 5_000, false);
    let battle = premium(2, 1, 9_000, true);
    repo.save_snapshot(&snapshot(row, Some(save(&[farm, battle], &[]))))
        .await
        .unwrap();
    assert_eq!(stored(repo, row).await, [battle, farm]);
    // A save that knows nothing of the Battle row (as one bought meanwhile) keeps it, without its
    // mark; the removed Farm row goes, the one of the same kind on another server stays.
    let elsewhere = premium(3, 2, 7_000, false);
    let xp = premium(4, 0, 8_000, true);
    repo.save_snapshot(&snapshot(row, Some(save(&[elsewhere, xp], &[(3, 0)]))))
        .await
        .unwrap();
    assert_eq!(
        stored(repo, row).await,
        [premium(2, 1, 9_000, false), elsewhere, xp]
    );
    // Everything removed.
    repo.save_snapshot(&snapshot(row, Some(save(&[], &[(2, 1), (3, 2), (4, 0)]))))
        .await
        .unwrap();
    assert!(stored(repo, row).await.is_empty());
}

async fn postgres() -> (TestDb, PgCharacterRepo, CharacterRow, CharacterRow) {
    let db = TestDb::tx().await;
    seed(&db).await;
    let account = PgAccountRepo::new(db.pool().clone())
        .create("PremiumOwner", &hash())
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&new_character(account.id, "PremiumHero"))
        .await
        .unwrap();
    let other = repo
        .create(&new_character(account.id, "PremiumTwin"))
        .await
        .unwrap();
    (db, repo, row, other)
}

#[tokio::test]
async fn premiums_are_written_by_the_save_and_read_at_the_entry() {
    let (_db, repo, row, other) = postgres().await;
    steps(&repo, &row, &other).await;
}

#[tokio::test]
async fn the_memory_repository_stores_premiums_the_same_way() {
    let clock = Arc::new(ManualClock::new(0));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let account = accounts.create("PremiumOwner", &hash()).await.unwrap();
    let repo = MemCharacterRepo::new(accounts, clock);
    let row = repo
        .create(&new_character(account.id, "PremiumHero"))
        .await
        .unwrap();
    let other = repo
        .create(&new_character(account.id, "PremiumTwin"))
        .await
        .unwrap();
    steps(&repo, &row, &other).await;
}

/// A premium the table refuses (an unknown kind, an end the wire cannot carry) refuses the whole
/// save: nothing of it is written.
#[tokio::test]
async fn a_premium_outside_the_table_refuses_the_save() {
    for bad in [
        premium(9, 0, 5_000, false),
        premium(3, 0, i64::from(i32::MAX) + 1, false),
        premium(3, 256, 5_000, false),
    ] {
        let (_db, repo, row, _) = postgres().await;
        let mut wrong = snapshot(&row, Some(save(&[bad], &[])));
        wrong.level = row.level + 1;
        assert!(
            matches!(repo.save_snapshot(&wrong).await, Err(DbError::Query(_))),
            "{bad:?}"
        );
        assert_eq!(
            repo.load(row.id).await.unwrap().unwrap().level,
            row.level,
            "the save's transaction rolled back"
        );
        assert!(stored(&repo, &row).await.is_empty());
    }
    // The last second the wire carries is allowed.
    let (_db, repo, row, _) = postgres().await;
    let last = premium(3, 255, i64::from(i32::MAX), true);
    repo.save_snapshot(&snapshot(&row, Some(save(&[last], &[]))))
        .await
        .unwrap();
    assert_eq!(stored(&repo, &row).await, [last]);
}
