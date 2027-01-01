//! The skill bar in the character save (Phase 2 Task 11, G-P1-34): a snapshot that carries a bar
//! replaces every `game.character_skillbar` row of the character in the save's transaction; one
//! without a bar leaves the rows. Rollback-mode database (`TestDb::tx`), so the rows the test seeds
//! are never committed. `RO_TEST_DB_URL` is mandatory (db category, never skipped). The saved skill bar profiles
//! (game 1010) and stat presets (game 1011) of the H menu's Save/Load window live here too.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterAutoLoot, CharacterRepo, CharacterRow, CharacterShortcut,
    CharacterSnapshot, MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo,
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

/// A seeded database, its repository and a new character whose start bar holds one shortcut.
async fn character() -> (TestDb, PgCharacterRepo, CharacterRow) {
    let db = TestDb::tx().await;
    seed(&db).await;
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(db.pool().clone())
        .create("SkillBar", &hash)
        .await
        .unwrap();
    let repo = PgCharacterRepo::new(db.pool().clone());
    let row = repo
        .create(&NewCharacter {
            account: account.id,
            name: "SkillBarHero".to_owned(),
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

/// The save of `row`'s current values with `shortcuts`.
fn snapshot(row: &CharacterRow, shortcuts: Option<Vec<CharacterShortcut>>) -> CharacterSnapshot {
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
        logged_out_at: None,
        shortcuts,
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
    }
}

async fn stored_bar(repo: &PgCharacterRepo, row: &CharacterRow) -> Vec<CharacterShortcut> {
    repo.load_entry(row.id).await.unwrap().unwrap().shortcuts
}

fn entry(bar: i16, slot: i16, magic_id: i32) -> CharacterShortcut {
    CharacterShortcut {
        bar,
        slot,
        magic_id,
    }
}

// covers: rpc:ModularPlayerCharacter_C.ServerSaveShortCut
#[tokio::test]
async fn skill_bar_survives_save_and_load() {
    let (_db, repo, row) = character().await;
    // Vacuum guard: the start bar is there before the save.
    assert_eq!(stored_bar(&repo, &row).await, [entry(7, 9, MAGIC[2])]);
    let bar = vec![
        entry(0, 0, MAGIC[0]),
        entry(0, 9, MAGIC[1]),
        entry(7, 0, MAGIC[0]),
    ];
    repo.save_snapshot(&snapshot(&row, Some(bar.clone())))
        .await
        .unwrap();
    assert_eq!(stored_bar(&repo, &row).await, bar);
    // A save without a bar leaves the rows.
    repo.save_snapshot(&snapshot(&row, None)).await.unwrap();
    assert_eq!(stored_bar(&repo, &row).await, bar);
}

#[tokio::test]
async fn save_replaces_previous_rows() {
    let (_db, repo, row) = character().await;
    repo.save_snapshot(&snapshot(
        &row,
        Some(vec![entry(1, 1, MAGIC[0]), entry(2, 2, MAGIC[1])]),
    ))
    .await
    .unwrap();
    // The next bar replaces every row: the start shortcut and (1, 1) are gone, (2, 2) changes.
    repo.save_snapshot(&snapshot(&row, Some(vec![entry(2, 2, MAGIC[0])])))
        .await
        .unwrap();
    assert_eq!(stored_bar(&repo, &row).await, [entry(2, 2, MAGIC[0])]);
    // An empty bar clears it.
    repo.save_snapshot(&snapshot(&row, Some(Vec::new())))
        .await
        .unwrap();
    assert_eq!(stored_bar(&repo, &row).await, []);
}

/// The auto-loot filter (`game.character_auto_loot`, Phase 4 Task 35): no row until one is set, the last
/// one saved wins, and a save without one leaves it.
// covers: rpc:MMOPlayerController_C.Server_SetAutoLootingOptions
#[tokio::test]
async fn auto_loot_filter_survives_save_and_load() {
    let (_db, repo, row) = character().await;
    let stored = async || repo.load_entry(row.id).await.unwrap().unwrap().auto_loot;
    assert_eq!(stored().await, None);
    let filter = |groups: &[i16], price| CharacterAutoLoot {
        item_groups: groups.to_vec(),
        item_classes: vec![1, 42],
        takes_countable: false,
        minimum_sell_price: price,
    };
    let save = |auto_loot| CharacterSnapshot {
        auto_loot,
        hides_equipment_info: None,
        ..snapshot(&row, None)
    };
    for wanted in [filter(&[1, 13], 5), filter(&[], 0)] {
        repo.save_snapshot(&save(Some(wanted.clone())))
            .await
            .unwrap();
        assert_eq!(stored().await, Some(wanted.clone()));
        repo.save_snapshot(&save(None)).await.unwrap();
        assert_eq!(stored().await, Some(wanted));
    }
    // The table refuses a negative price, and the whole save with it.
    assert!(
        repo.save_snapshot(&save(Some(filter(&[], -1))))
            .await
            .is_err()
    );
    assert_eq!(stored().await, Some(filter(&[], 0)));
}

/// P11 forum WP-3.3 (RE-3.1, F 20690): the window's skill bar profiles. A save replaces the whole profile and leaves
/// the others; an empty save leaves the profile unsaved; a delete removes one; the load lists the saved ones by
/// profile; a skill the build does not have refuses the save, which then changes nothing.
#[tokio::test]
async fn skill_bar_profiles_save_load_and_remove() {
    use ro_db::skillbar_profile::{PgSkillBarProfiles, ProfileError, StoredProfile};

    let (db, _repo, row) = character().await;
    let profiles = PgSkillBarProfiles::new(db.pool().clone());
    assert!(
        profiles.load(row.id).await.unwrap().is_empty(),
        "vacuum guard: none yet"
    );

    let first = vec![entry(0, 0, MAGIC[0]), entry(4, 9, MAGIC[1])];
    profiles.save(row.id, 1, &first).await.unwrap();
    profiles
        .save(row.id, 3, &[entry(7, 2, MAGIC[2])])
        .await
        .unwrap();
    let replaced = vec![entry(1, 1, MAGIC[1])];
    profiles.save(row.id, 1, &replaced).await.unwrap();
    assert_eq!(
        profiles.load(row.id).await.unwrap(),
        [
            StoredProfile {
                profile: 1,
                shortcuts: replaced.clone(),
            },
            StoredProfile {
                profile: 3,
                shortcuts: vec![entry(7, 2, MAGIC[2])],
            },
        ]
    );

    let unknown = profiles.save(row.id, 1, &[entry(2, 2, 999_999_999)]).await;
    assert!(
        matches!(unknown, Err(ProfileError::UnknownSkill)),
        "{unknown:?}"
    );
    assert_eq!(profiles.load(row.id).await.unwrap()[0].shortcuts, replaced);

    profiles.remove(row.id, 3).await.unwrap();
    profiles.remove(row.id, 4).await.unwrap();
    profiles.save(row.id, 1, &[]).await.unwrap();
    assert!(profiles.load(row.id).await.unwrap().is_empty());
}

/// The stat presets of the H menu's Save/Load window (game 1011, K415 (3)): a save stores or replaces a preset, a load
/// lists them by profile, a remove takes one away (also one never saved). The ranges are the desk's to check before
/// (`ro_server::stat_preset_desk`): a statement the table refuses would end this test's rollback transaction.
#[tokio::test]
async fn stat_presets_save_load_and_remove() {
    use ro_db::stat_preset::{PgStatPresets, StoredPreset};

    let (db, _repo, row) = character().await;
    let presets = PgStatPresets::new(db.pool().clone());
    assert!(
        presets.load(row.id).await.unwrap().is_empty(),
        "vacuum guard: none yet"
    );
    let preset = |profile, strength| StoredPreset {
        profile,
        strength,
        stamina: 60,
        dexterity: 45,
        charisma: 10,
        intelligence: 20,
    };
    presets.save(row.id, preset(2, 150)).await.unwrap();
    presets.save(row.id, preset(4, 90)).await.unwrap();
    presets.save(row.id, preset(2, 155)).await.unwrap();
    assert_eq!(
        presets.load(row.id).await.unwrap(),
        [preset(2, 155), preset(4, 90)]
    );

    presets.remove(row.id, 4).await.unwrap();
    presets.remove(row.id, 3).await.unwrap();
    assert_eq!(presets.load(row.id).await.unwrap(), [preset(2, 155)]);
}
