#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

#[path = "repo_character/economy_purge.rs"]
mod economy_purge;
#[path = "repo_character/export.rs"]
mod export;
#[path = "repo_character/jail.rs"]
mod jail;
#[path = "repo_character/quest_log.rs"]
mod quest_log;
#[path = "repo_character/start_gift.rs"]
mod start_gift;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, AccountRow, Appearance, CharacterEntry, CharacterRepo, CharacterSnapshot,
    CreateCharacterError, DbError, MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo,
    PgCharacterRepo, StartGrant, StartItem, StartShortcut,
};
use ro_util::{AccountId, CharacterId};

const KARUS: i32 = 1;
const ELMORAD: i32 = 2;
/// A race of each nation with a class_start row (the combinations are test data, not the real table).
const KARUS_RACE: i32 = 12;
const ELMORAD_RACE: i32 = 13;
const CLASS: i32 = 101;
const ZONES: [i32; 2] = [7000, 2000];
const LEVELS: [i32; 2] = [1, 82];

/// A migrated database with the minimal content rows the character's foreign keys need: one
/// class coefficient, a class_start row per nation, two levels and two zones.
async fn seeded_db() -> TestDb {
    let db = TestDb::pooled().await;
    seed(&db).await;
    db
}

/// The content rows of [`seeded_db`] in `db`.
async fn seed(db: &TestDb) {
    let pool = db.pool();
    sqlx::query("INSERT INTO content.class_coefficient VALUES ($1, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) ON CONFLICT DO NOTHING")
        .bind(CLASS)
        .execute(pool)
        .await
        .unwrap();
    for (race, nation) in [(KARUS_RACE, KARUS), (ELMORAD_RACE, ELMORAD)] {
        sqlx::query(
            "INSERT INTO content.class_start VALUES
             ($1, $2, 0, $3, 100, 60, 60, 40, 40, 0, 'guessed', 41, 21, 'guessed', 7000, 0, 0, 0, 0, 0)
             ON CONFLICT DO NOTHING",
        )
        .bind(race)
        .bind(nation)
        .bind(CLASS)
        .execute(pool)
        .await
        .unwrap();
    }
    for level in LEVELS {
        sqlx::query("INSERT INTO content.level_exp VALUES ($1, 1000) ON CONFLICT DO NOTHING")
            .bind(level)
            .execute(pool)
            .await
            .unwrap();
    }
    for zone in ZONES {
        sqlx::query(
            "INSERT INTO content.zone_definition VALUES
             ($1, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, 100, 0, 0, 0, 0,
              false, false, false, false, 0, false, false, false, false, false, false, false,
              false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', 'test')
             ON CONFLICT DO NOTHING",
        )
        .bind(zone)
        .execute(pool)
        .await
        .unwrap();
    }
}

async fn account(db: &TestDb, login: &str) -> AccountRow {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    PgAccountRepo::new(db.pool().clone())
        .create(login, &hash)
        .await
        .unwrap()
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 17,
        eye_index: 9,
        hair_index: 8,
        hair_color: -16_711_936,
        eye_color: 1,
        lip_edge_color: 2,
        lip_center_color: 3,
        eye_shadow_color: 4,
        eyelash_color: 5,
        head_tattoo_image_index: 255,
        tattoo_color: 6,
        mask_scalar: 10,
        fade_distance: 100,
        morph_array: (0..MORPH_ARRAY_LEN)
            .map(|i| u8::try_from(i).unwrap())
            .collect(),
    }
}

fn new_character(account: AccountId, name: &str, nation: i32) -> NewCharacter {
    NewCharacter {
        account,
        name: name.to_owned(),
        nation,
        race: if nation == ELMORAD {
            ELMORAD_RACE
        } else {
            KARUS_RACE
        },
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
        skill_points: [3, 0, 0, 0, 0, 5, 6, 7, 8, 0, 1],
        zone_id: 7000,
        position: Vec3::new(1000.9, -2000.9, 300.0),
        rotation_yaw: 167.34,
        appearance: appearance(),
        start: StartGrant::default(),
        guessed_fields: vec![],
    }
}

#[tokio::test]
async fn created_character_reads_back_with_defaults_and_the_account_gets_its_nation() {
    let db = seeded_db().await;
    let acc = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let new = new_character(acc.id, "Dabrin", KARUS);
    let row = repo.create(&new).await.unwrap();
    assert_eq!(row.name, "Dabrin");
    assert_eq!(row.account, acc.id);
    assert_eq!(row.slot, 0);
    assert_eq!(row.skill_points, new.skill_points);
    assert_eq!(row.appearance, new.appearance);
    // whole centimetres, truncated toward zero
    assert_eq!(
        (row.position.x, row.position.y, row.position.z),
        (1000, -2000, 300)
    );
    assert_eq!(row.rotation_yaw, 167.34);
    assert_eq!(
        (
            row.gold,
            row.loyalty,
            row.awake_level,
            row.game_total_seconds
        ),
        (0, 0, 0, 0)
    );
    assert_eq!(row.logged_out_at, None);
    assert_eq!(repo.load(row.id).await.unwrap(), Some(row.clone()));
    assert_eq!(repo.list(acc.id).await.unwrap(), vec![row]);
    let stored = PgAccountRepo::new(db.pool().clone())
        .find_by_login("Ali")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(stored.nation, Some(KARUS));
}

#[tokio::test]
async fn character_name_taken_is_reported_not_a_db_error() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let b = account(&db, "Kaan").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    repo.create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    assert!(matches!(
        repo.create(&new_character(b.id, "dABRIN", KARUS)).await,
        Err(CreateCharacterError::NameTaken)
    ));
    // The failed insert left nothing behind (the nation of the second account stays unset).
    let kaan = PgAccountRepo::new(db.pool().clone())
        .find_by_login("Kaan")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(kaan.nation, None);
    assert!(repo.list(b.id).await.unwrap().is_empty());
}

#[tokio::test]
async fn nation_name_slot_and_account_rules_have_their_own_errors() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    repo.create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    assert!(matches!(
        repo.create(&new_character(a.id, "Other", ELMORAD)).await,
        Err(CreateCharacterError::NationMismatch)
    ));
    // K97: ASCII letters, digits and underscore, 3 to 20.
    for bad in ["ab", "with space", "Türkçe", &"n".repeat(21)] {
        assert!(
            matches!(
                repo.create(&new_character(a.id, bad, KARUS)).await,
                Err(CreateCharacterError::InvalidName)
            ),
            "{bad}"
        );
    }
    for good in ["abc", "a_c", &"n".repeat(20)] {
        repo.create(&new_character(a.id, good, KARUS))
            .await
            .unwrap();
    }
    assert!(matches!(
        repo.create(&new_character(a.id, "Fifth", KARUS)).await,
        Err(CreateCharacterError::SlotTaken)
    ));
    assert!(matches!(
        repo.create(&new_character(AccountId(a.id.0 + 1000), "Other", KARUS))
            .await,
        Err(CreateCharacterError::AccountMissing)
    ));
    let mut bad = new_character(a.id, "Sixth", KARUS);
    bad.strength = 256;
    assert!(matches!(
        repo.create(&bad).await,
        Err(CreateCharacterError::InvalidValue("strength"))
    ));
    // Everything refused above left the four characters.
    assert_eq!(repo.list(a.id).await.unwrap().len(), 4);
}

#[tokio::test]
async fn a_combination_without_class_start_row_is_a_db_error_and_leaves_no_trace() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.race = 99; // no class_start row: character_race_nation_class_fkey
    assert!(matches!(
        repo.create(&new).await,
        Err(CreateCharacterError::Db(_))
    ));
    assert!(repo.list(a.id).await.unwrap().is_empty());
    let stored = PgAccountRepo::new(db.pool().clone())
        .find_by_login("Ali")
        .await
        .unwrap()
        .unwrap();
    assert_eq!(
        stored.nation, None,
        "the nation was not set by the failed creation"
    );
}

#[tokio::test]
async fn a_failed_creation_draws_no_identity_value() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let b = account(&db, "Kaan").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let first = repo
        .create(&new_character(a.id, "First", KARUS))
        .await
        .unwrap();
    // NameTaken, NationMismatch, InvalidName: none reaches the insert.
    assert!(matches!(
        repo.create(&new_character(b.id, "first", KARUS)).await,
        Err(CreateCharacterError::NameTaken)
    ));
    assert!(matches!(
        repo.create(&new_character(a.id, "Other", ELMORAD)).await,
        Err(CreateCharacterError::NationMismatch)
    ));
    assert!(matches!(
        repo.create(&new_character(a.id, "x", KARUS)).await,
        Err(CreateCharacterError::InvalidName)
    ));
    let second = repo
        .create(&new_character(a.id, "Second", KARUS))
        .await
        .unwrap();
    assert_eq!(second.id.0, first.id.0 + 1);
    // SlotTaken: fill the account, fail, and the next creation (of another account) follows on.
    repo.create(&new_character(a.id, "Third", KARUS))
        .await
        .unwrap();
    let fourth = repo
        .create(&new_character(a.id, "Fourth", KARUS))
        .await
        .unwrap();
    assert!(matches!(
        repo.create(&new_character(a.id, "Fifth", KARUS)).await,
        Err(CreateCharacterError::SlotTaken)
    ));
    let other = repo
        .create(&new_character(b.id, "Other", KARUS))
        .await
        .unwrap();
    assert_eq!(other.id.0, fourth.id.0 + 1);
}

#[tokio::test]
async fn concurrent_creations_get_distinct_slots_and_one_name_wins() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let b = account(&db, "Kaan").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    // Four creations of one account at once (a pool of four connections).
    let tasks: Vec<_> = ["One", "Two", "Three", "Four"]
        .into_iter()
        .map(|name| {
            let (repo, new) = (repo.clone(), new_character(a.id, name, KARUS));
            tokio::spawn(async move { repo.create(&new).await })
        })
        .collect();
    let mut slots = Vec::new();
    for task in tasks {
        slots.push(task.await.unwrap().unwrap().slot);
    }
    slots.sort_unstable();
    assert_eq!(slots, [0, 1, 2, 3]);
    // The same name on two accounts at once: exactly one wins, the other gets NameTaken.
    let c = account(&db, "Cemal").await;
    let tasks: Vec<_> = [b.id, c.id]
        .into_iter()
        .map(|account| {
            let (repo, new) = (repo.clone(), new_character(account, "Samename", KARUS));
            tokio::spawn(async move { repo.create(&new).await })
        })
        .collect();
    let mut won = 0;
    let mut taken = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(_) => won += 1,
            Err(CreateCharacterError::NameTaken) => taken += 1,
            Err(other) => panic!("{other:?}"),
        }
    }
    assert_eq!((won, taken), (1, 1));
}

#[tokio::test]
async fn snapshot_roundtrips_zone_position_and_appearance() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    let mut app = appearance();
    app.hair_index = 3;
    app.hair_color = i32::MIN;
    app.morph_array = vec![255; MORPH_ARRAY_LEN];
    let out = Timestamp::from_microsecond(1_765_000_000_654_321).unwrap();
    let snap = CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(-5.5, 6.5, 123_456.75),
        rotation_yaw: -106.0,
        level: 82,
        experience: 4_133_225_673,
        writes_level_and_experience: true,
        health: 6231,
        mana: 1774,
        appearance: app.clone(),
        game_total_seconds: 3600,
        logged_out_at: Some(out),
        shortcuts: None,
        progress: None,
        saved_skills: None,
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
    };
    repo.save_snapshot(&snap).await.unwrap();
    let loaded = repo.load(row.id).await.unwrap().unwrap();
    assert_eq!(loaded.zone_id, 2000);
    assert_eq!(
        (loaded.position.x, loaded.position.y, loaded.position.z),
        (-5, 6, 123_456)
    );
    assert_eq!(loaded.rotation_yaw, -106.0);
    assert_eq!(loaded.level, 82);
    assert_eq!(loaded.experience, 4_133_225_673);
    assert_eq!((loaded.health, loaded.mana), (6231, 1774));
    // Gold is not part of a save: only item transactions write it (Phase 3 Task 15).
    assert_eq!(loaded.gold, row.gold);
    assert_eq!(loaded.appearance, app);
    assert_eq!(loaded.game_total_seconds, 3600);
    assert_eq!(loaded.logged_out_at, Some(out));
    // Untouched columns stay.
    assert_eq!(loaded.name, "Dabrin");
    assert_eq!(loaded.skill_points, row.skill_points);

    // Clearing the logout instant works too, and an unknown id is an error, not a silent no-op.
    repo.save_snapshot(&CharacterSnapshot {
        logged_out_at: None,
        shortcuts: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        ..snap.clone()
    })
    .await
    .unwrap();
    assert_eq!(
        repo.load(row.id).await.unwrap().unwrap().logged_out_at,
        None
    );
    assert!(matches!(
        repo.save_snapshot(&CharacterSnapshot {
            id: CharacterId(row.id.0 + 1000),
            item_durations: Vec::new(),
            item_rune_flags: Vec::new(),
            item_decrements: Vec::new(),
            premiums: None,
            helper: None,
            auto_loot: None,
            hides_equipment_info: None,
            ..snap
        })
        .await,
        Err(DbError::NoSuchRow(_))
    ));
}

#[tokio::test]
async fn deleted_character_frees_its_name() {
    // K68
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let b = account(&db, "Kaan").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let first = repo
        .create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(first.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(repo.load(first.id).await.unwrap(), None);
    assert!(repo.list(a.id).await.unwrap().is_empty());
    assert!(matches!(
        repo.save_snapshot(&CharacterSnapshot {
            id: first.id,
            zone_id: 1,
            channel: None,
            position: Vec3::ZERO,
            rotation_yaw: 0.0,
            level: 1,
            experience: 0,
            writes_level_and_experience: true,
            health: 1,
            mana: 1,
            appearance: appearance(),
            game_total_seconds: 0,
            logged_out_at: None,
            shortcuts: None,
            progress: None,
            saved_skills: None,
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
        })
        .await,
        Err(DbError::NoSuchRow(_))
    ));
    // The name is free at once for another account (in another spelling of case), and the slot is
    // free for the owner.
    let reused = repo
        .create(&new_character(b.id, "dABRIN", KARUS))
        .await
        .unwrap();
    assert_eq!(reused.name, "dABRIN");
    assert_ne!(reused.id, first.id);
    let again = repo
        .create(&new_character(a.id, "Another", KARUS))
        .await
        .unwrap();
    assert_eq!(again.slot, 0);
}

#[tokio::test]
async fn list_returns_living_characters_by_slot_of_that_account_only() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let b = account(&db, "Kaan").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    repo.create(&new_character(a.id, "Zero", KARUS))
        .await
        .unwrap();
    let middle = repo
        .create(&new_character(a.id, "One", KARUS))
        .await
        .unwrap();
    repo.create(&new_character(a.id, "Two", KARUS))
        .await
        .unwrap();
    repo.create(&new_character(b.id, "Other", ELMORAD))
        .await
        .unwrap();
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(middle.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    // The freed slot 1 is taken again by the next creation, which lists between the others.
    repo.create(&new_character(a.id, "Again", KARUS))
        .await
        .unwrap();
    let listed: Vec<(i16, String)> = repo
        .list(a.id)
        .await
        .unwrap()
        .into_iter()
        .map(|r| (r.slot, r.name))
        .collect();
    assert_eq!(
        listed,
        [
            (0, "Zero".to_owned()),
            (1, "Again".to_owned()),
            (2, "Two".to_owned())
        ]
    );
    assert_eq!(repo.load(CharacterId(0)).await.unwrap(), None);
}

/// Inserts a row into `content.<table>` whose key column `key` is `value` and whose other NOT NULL
/// columns are 0, false or empty text (the target of a foreign key; the import is not needed here).
async fn insert_content_row(db: &TestDb, table: &str, key: &str, value: i64) {
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = '{key}' THEN '{value}' WHEN data_type = 'text' THEN '''''' \
                WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' AND table_name = '{table}' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.{table} (%s) VALUES (%s)', c, v); END $$"
    )))
    .execute(db.pool())
    .await
    .unwrap_or_else(|e| panic!("{table}: {e}"));
}

/// serial, item, amount, duration, flag, container, slot, expires within 23..=24 hours
type StoredItem = (i64, i32, i32, i32, i16, i16, i32, bool);

const POTION: i32 = 389_020_000;
const ARMOR: i32 = 120_050_001;
const SKILL: i32 = 101_001;

fn grant(first_serial: i64) -> StartGrant {
    StartGrant {
        gold: 1000,
        loyalty: 20,
        loyalty_monthly: 5,
        action_points: 3,
        bank_money: 700,
        items: vec![
            StartItem {
                serial: first_serial,
                item_id: POTION,
                container: 2,
                slot_number: 0,
                amount: 30,
                duration: 0,
                item_flag: 5,
                expiration_hours: None,
            },
            StartItem {
                serial: first_serial + 1,
                item_id: ARMOR,
                container: 3,
                slot_number: 39,
                amount: 1,
                duration: 5000,
                item_flag: 0,
                expiration_hours: Some(24),
            },
        ],
        shortcuts: vec![StartShortcut {
            bar: 7,
            slot: 9,
            magic_id: SKILL,
        }],
        // Not logged here; `start_gift.rs` tests the log of the grant (P9-306).
        gift_reason: None,
    }
}

async fn bank_money(db: &TestDb, account: AccountId) -> i64 {
    sqlx::query_scalar("SELECT bank_money FROM game.account WHERE account_id = $1")
        .bind(account.0)
        .fetch_one(db.pool())
        .await
        .unwrap()
}

#[tokio::test]
async fn the_start_grant_is_written_in_the_creation_transaction() {
    // K98 O-2, K101: character values on every character, bank money on the first character ever.
    let db = seeded_db().await;
    insert_content_row(&db, "item", "item_id", i64::from(POTION)).await;
    insert_content_row(&db, "item", "item_id", i64::from(ARMOR)).await;
    insert_content_row(&db, "magic", "magic_id", i64::from(SKILL)).await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.start = grant(10);
    let first = repo.create(&new).await.unwrap();
    assert_eq!(
        (
            first.gold,
            first.loyalty,
            first.loyalty_monthly,
            first.action_points
        ),
        (1000, 20, 5, 3)
    );
    assert_eq!(bank_money(&db, a.id).await, 700);
    let items: Vec<StoredItem> = sqlx::query_as(
        "SELECT i.item_serial, i.item_id, i.amount, i.duration, i.item_flag, s.container, s.slot_number,
                i.expires_at IS NOT NULL AND i.expires_at > now() + interval '23 hours'
                    AND i.expires_at <= now() + interval '24 hours'
         FROM game.item_instance i JOIN game.inventory_slot s USING (item_serial)
         WHERE s.character_id = $1 ORDER BY i.item_serial",
    )
    .bind(first.id.0)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(
        items,
        [
            (10, POTION, 30, 0, 5, 2, 0, false),
            (11, ARMOR, 1, 5000, 0, 3, 39, true),
        ]
    );
    let never: bool = sqlx::query_scalar(
        "SELECT expires_at IS NULL FROM game.item_instance WHERE item_serial = 10",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert!(never, "no lifetime: never expires");
    let shortcuts: Vec<(i16, i16, i32)> = sqlx::query_as(
        "SELECT bar, slot, magic_id FROM game.character_skillbar WHERE character_id = $1",
    )
    .bind(first.id.0)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(shortcuts, [(7, 9, SKILL)]);

    // Deleted characters count (K101): no second bank grant after deleting the first character.
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(first.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    let mut second = new_character(a.id, "Second", KARUS);
    second.start = grant(20);
    let second_row = repo.create(&second).await.unwrap();
    assert_eq!(second_row.gold, 1000);
    assert_eq!(bank_money(&db, a.id).await, 700);

    // A serial already in use is refused and leaves nothing behind.
    let mut third = new_character(a.id, "Third", KARUS);
    third.start = grant(21);
    assert!(matches!(
        repo.create(&third).await,
        Err(CreateCharacterError::InvalidValue("item_serial"))
    ));
    let names: Vec<String> =
        sqlx::query_scalar("SELECT name FROM game.character WHERE account_id = $1 ORDER BY name")
            .bind(a.id.0)
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(names, ["Dabrin", "Second"]);
}

/// Phase 4 closing audit A-14 (P9-326): a start item's end is the repository's injected clock at the
/// creation plus the item's hours, not the database's own time (R-ARCH-8); an item without hours never
/// ends.
#[tokio::test]
async fn a_start_items_end_comes_from_the_injected_clock() {
    use std::sync::Arc;
    // Far from the database's time: an end from it would be years off.
    const CREATED: i64 = 1_000_000_000;
    const HOUR: i64 = 3600;
    let db = seeded_db().await;
    insert_content_row(&db, "item", "item_id", i64::from(POTION)).await;
    insert_content_row(&db, "item", "item_id", i64::from(ARMOR)).await;
    insert_content_row(&db, "magic", "magic_id", i64::from(SKILL)).await;
    let a = account(&db, "Ali").await;
    let clock = Arc::new(ro_util::ManualClock::new(CREATED * 1000));
    let repo = PgCharacterRepo::with_clock(db.pool().clone(), clock);
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.start = grant(10);
    let created = repo.create(&new).await.unwrap();
    let ends: Vec<(i64, Option<i64>)> = sqlx::query_as(
        "SELECT i.item_serial, extract(epoch FROM i.expires_at)::int8
         FROM game.item_instance i JOIN game.inventory_slot s USING (item_serial)
         WHERE s.character_id = $1 ORDER BY i.item_serial",
    )
    .bind(created.id.0)
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(ends, [(10, None), (11, Some(CREATED + 24 * HOUR))]);
}

#[tokio::test]
async fn entry_load_carries_the_start_skill_bar_ordered_by_bar_and_slot() {
    // G-P1-33: the K101 start shortcuts written at creation come back with the entry.
    let db = seeded_db().await;
    insert_content_row(&db, "item", "item_id", i64::from(POTION)).await;
    insert_content_row(&db, "item", "item_id", i64::from(ARMOR)).await;
    insert_content_row(&db, "magic", "magic_id", i64::from(SKILL)).await;
    insert_content_row(&db, "magic", "magic_id", i64::from(SKILL + 1)).await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.start = grant(10);
    new.start.shortcuts = vec![
        StartShortcut {
            bar: 7,
            slot: 9,
            magic_id: SKILL + 1,
        },
        StartShortcut {
            bar: 0,
            slot: 2,
            magic_id: SKILL,
        },
    ];
    let row = repo.create(&new).await.unwrap();
    let other = repo
        .create(&new_character(a.id, "Other", KARUS))
        .await
        .unwrap();

    let entry = repo.load_entry(row.id).await.unwrap().unwrap();
    let got: Vec<(i16, i16, i32)> = entry
        .shortcuts
        .iter()
        .map(|s| (s.bar, s.slot, s.magic_id))
        .collect();
    assert_eq!(got, [(0, 2, SKILL), (7, 9, SKILL + 1)]);
    let none = repo.load_entry(other.id).await.unwrap().unwrap();
    assert!(
        none.shortcuts.is_empty(),
        "another character's bar is not mixed in"
    );
}

/// K295: the skills a character has unlocked (`game.character_skill_quest`, K228) come back with the
/// entry, ascending, and only its own.
#[tokio::test]
async fn entry_load_carries_the_characters_unlocked_skills() {
    // `Slide` of both nations and `Explosive Bolt`, each with its skill quest row (the key the unlock
    // names; the asset paths are test values).
    const SLIDE_KARUS: i32 = 30_160_988;
    const SLIDE_ELMORAD: i32 = 30_326_780;
    const EXPLOSIVE_BOLT: i32 = 30_161_146;
    let db = seeded_db().await;
    for (n, magic) in [SLIDE_KARUS, SLIDE_ELMORAD, EXPLOSIVE_BOLT]
        .into_iter()
        .enumerate()
    {
        insert_content_row(&db, "magic", "magic_id", i64::from(magic)).await;
        sqlx::query("INSERT INTO content.skill_quest VALUES ($1, $2, 1, $3, 75, 0, 0)")
            .bind(magic)
            .bind(format!("/Game/Test/SkillQuest_{n}.SkillQuest_{n}"))
            .bind(CLASS)
            .execute(db.pool())
            .await
            .unwrap();
    }
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    let other = repo
        .create(&new_character(a.id, "Other", KARUS))
        .await
        .unwrap();
    let fresh = repo.load_entry(row.id).await.unwrap().unwrap();
    assert!(fresh.unlocked_skills.is_empty(), "nothing unlocked yet");
    for (character, magic) in [
        (row.id, EXPLOSIVE_BOLT),
        (row.id, SLIDE_KARUS),
        (other.id, SLIDE_ELMORAD),
    ] {
        sqlx::query(
            "INSERT INTO game.character_skill_quest (character_id, magic_id, unlock_source) VALUES ($1, $2, 1)",
        )
        .bind(character.0)
        .bind(magic)
        .execute(db.pool())
        .await
        .unwrap();
    }

    let entry = repo.load_entry(row.id).await.unwrap().unwrap();
    let magics = |e: &CharacterEntry| {
        e.unlocked_skills
            .iter()
            .map(|u| u.magic)
            .collect::<Vec<_>>()
    };
    assert_eq!(magics(&entry), [SLIDE_KARUS, EXPLOSIVE_BOLT]);
    let theirs = repo.load_entry(other.id).await.unwrap().unwrap();
    assert_eq!(
        magics(&theirs),
        [SLIDE_ELMORAD],
        "another character's unlocks are not mixed in"
    );
}

#[tokio::test]
async fn an_unknown_start_item_rolls_the_whole_creation_back() {
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    // No content.item row for the items: item_instance_item_id_fkey refuses them.
    new.start = grant(10);
    new.start.shortcuts.clear();
    assert!(matches!(
        repo.create(&new).await,
        Err(CreateCharacterError::Db(_))
    ));
    assert!(repo.list(a.id).await.unwrap().is_empty());
    assert_eq!(bank_money(&db, a.id).await, 0);
    let nation: Option<i32> =
        sqlx::query_scalar("SELECT nation FROM game.account WHERE account_id = $1")
            .bind(a.id.0)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(nation, None, "the nation claim is rolled back too");
}

#[tokio::test]
async fn bank_money_that_would_overflow_refuses_the_creation_and_changes_nothing() {
    // R-RUST-3: the first character's bank money is added with checked arithmetic.
    let db = seeded_db().await;
    let a = account(&db, "Ali").await;
    sqlx::query("UPDATE game.account SET bank_money = $2 WHERE account_id = $1")
        .bind(a.id.0)
        .bind(i64::MAX)
        .execute(db.pool())
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.start.bank_money = 1;
    assert!(matches!(
        repo.create(&new).await,
        Err(CreateCharacterError::InvalidValue("bank_money"))
    ));
    assert!(repo.list(a.id).await.unwrap().is_empty());
    assert_eq!(bank_money(&db, a.id).await, i64::MAX);
    let nation: Option<i32> =
        sqlx::query_scalar("SELECT nation FROM game.account WHERE account_id = $1")
            .bind(a.id.0)
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(nation, None, "nothing changed");
    // Without bank money in the template the same account creates its character.
    new.start.bank_money = 0;
    repo.create(&new).await.unwrap();
    assert_eq!(bank_money(&db, a.id).await, i64::MAX);
}

#[tokio::test]
async fn entry_load_carries_the_account_bank_money() {
    // Task 32: the player's bank money is read with the character, from its account.
    let db = seeded_db().await;
    let a = account(&db, "Banker").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&new_character(a.id, "Dabrin", KARUS))
        .await
        .unwrap();
    sqlx::query("UPDATE game.account SET bank_money = 4321 WHERE account_id = $1")
        .bind(a.id.0)
        .execute(db.pool())
        .await
        .unwrap();

    let entry = repo.load_entry(row.id).await.unwrap().unwrap();
    assert_eq!(entry.bank_money, 4321);
    assert_eq!(Some(entry.row), repo.load(row.id).await.unwrap());

    assert_eq!(repo.load_entry(CharacterId(0)).await.unwrap(), None);
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(row.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(repo.load_entry(row.id).await.unwrap(), None);
}

#[tokio::test]
async fn the_world_route_is_kept_per_instance() {
    // K123: the `world_route` claim is drawn for the character's instance (its zone) and kept.
    let db = seeded_db().await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let ali = account(&db, "Ali").await;
    let hero = repo
        .create(&new_character(ali.id, "Hero", KARUS))
        .await
        .unwrap();
    let (a, b) = ("a".repeat(64), "b".repeat(64));
    assert_eq!(repo.world_route(hero.id, &a).await.unwrap(), a, "drawn");
    assert_eq!(repo.world_route(hero.id, &b).await.unwrap(), a, "kept");
    // Another instance: a new route.
    sqlx::query("UPDATE game.character SET zone_id = 2000 WHERE character_id = $1")
        .bind(hero.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    assert_eq!(repo.world_route(hero.id, &b).await.unwrap(), b, "new zone");
    let stored: (Option<String>, Option<i32>) = sqlx::query_as(
        "SELECT world_route, world_route_zone_id FROM game.character WHERE character_id = $1",
    )
    .bind(hero.id.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(stored, (Some(b.clone()), Some(2000)));
    // Not 64 lower-case hexadecimal characters: refused by the table.
    sqlx::query("UPDATE game.character SET zone_id = 7000 WHERE character_id = $1")
        .bind(hero.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    assert!(matches!(
        repo.world_route(hero.id, &"A".repeat(64)).await,
        Err(DbError::StoredValue("world_route"))
    ));
    // An unknown character.
    assert!(matches!(
        repo.world_route(CharacterId(hero.id.0 + 1000), &a).await,
        Err(DbError::NoSuchRow("character"))
    ));
}

#[tokio::test]
async fn the_channel_is_stored_and_loaded() {
    // K127: the main zone stays in zone_id, the channel of the last save in its own column.
    let db = seeded_db().await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let ali = account(&db, "Ali").await;
    let hero = repo
        .create(&new_character(ali.id, "Hero", KARUS))
        .await
        .unwrap();
    assert_eq!(
        hero.channel, None,
        "a new character was never saved on a channel"
    );
    repo.save_snapshot(&CharacterSnapshot {
        id: hero.id,
        zone_id: 7000,
        channel: Some(2),
        position: Vec3::new(1.0, 2.0, 3.0),
        rotation_yaw: 0.0,
        level: hero.level,
        experience: hero.experience,
        writes_level_and_experience: true,
        health: hero.health,
        mana: hero.mana,
        appearance: hero.appearance.clone(),
        game_total_seconds: 0,
        logged_out_at: None,
        shortcuts: None,
        progress: None,
        saved_skills: None,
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
    })
    .await
    .unwrap();
    let loaded = repo.load(hero.id).await.unwrap().unwrap();
    assert_eq!((loaded.zone_id, loaded.channel), (7000, Some(2)));
    let listed = repo.list(ali.id).await.unwrap();
    assert_eq!(listed[0].channel, Some(2));
    // channels count from 1
    let err = sqlx::query("UPDATE game.character SET channel = 0 WHERE character_id = $1")
        .bind(hero.id.0)
        .execute(db.pool())
        .await
        .unwrap_err();
    assert_eq!(
        err.as_database_error().and_then(|e| e.constraint()),
        Some("character_channel_check")
    );
}
