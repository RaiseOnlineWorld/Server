//! The progression in the character save (plan Phase 3 Task 27; G-P3-94): a snapshot carries the
//! level and the experience, and with its progression the base stats, the free stat and skill
//! points; a load returns what was saved, and a snapshot without a progression leaves those columns. The
//! battle points are saved as differences (Phase 6 Task 12). Rollback-mode database (`TestDb::tx`), so the rows the test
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
    MORPH_ARRAY_LEN, NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo, PointDelta,
    PointPeriod, StartGrant, StartShortcut,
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
        writes_level_and_experience: true,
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
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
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

/// `hides_equipment_info` (Phase 8 Task 35): shown at first; a save without the setting leaves it.
#[tokio::test]
async fn the_equipment_setting_survives_a_new_login() {
    let (_db, repo, row) = character().await;
    assert!(!row.hides_equipment_info);
    for (saved, expected) in [
        (Some(true), true),
        (None, true),
        (Some(false), false),
        (None, false),
    ] {
        repo.save_snapshot(&CharacterSnapshot {
            hides_equipment_info: saved,
            ..snapshot(&row, 0, None)
        })
        .await
        .unwrap();
        let entry = stored(&repo, &row).await;
        assert_eq!(entry.hides_equipment_info, expected, "after {saved:?}");
        let listed = repo.list(row.account).await.unwrap();
        assert_eq!(listed[0].hides_equipment_info, expected);
    }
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

fn day(month: i8, day: i8) -> PointPeriod {
    let day = jiff::civil::date(2026, month, day);
    PointPeriod::new(
        day,
        day.first_of_month(),
        jiff::civil::date(2026, month + 1, 1),
    )
    .unwrap()
}

/// `two_saves_add_up`, `a_pvp_loss_stops_at_zero`, `stats_are_saved_without_the_points`: a save adds what
/// was earned to what is stored, whatever wrote it, and an old value never comes back.
#[tokio::test]
async fn points_are_saved_as_differences() {
    let (db, repo, row) = character().await;
    let earned = |battle_points, battle_points_monthly| CharacterSnapshot {
        points: Some(PointDelta {
            battle_points,
            battle_points_monthly,
            ..PointDelta::none(day(11, 5))
        }),
        ..snapshot(&row, 0, Some(progress_of(&row)))
    };
    let points = || async {
        let row = stored(&repo, &row).await;
        (row.loyalty, row.loyalty_monthly, row.action_points)
    };
    let before = points().await;
    repo.save_snapshot(&earned(50, 20)).await.unwrap();
    // Another writer, a refund for example, between two saves.
    sqlx::query("UPDATE game.character SET loyalty = loyalty + 1000 WHERE character_id = $1")
        .bind(row.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    repo.save_snapshot(&earned(5, 0)).await.unwrap();
    assert_eq!(
        points().await,
        (before.0 + 1_055, before.1 + 20, before.2),
        "nothing is overwritten"
    );
    repo.save_snapshot(&snapshot(&row, 0, Some(progress_of(&row))))
        .await
        .unwrap();
    assert_eq!(points().await.0, before.0 + 1_055, "a save without points");
    repo.save_snapshot(&earned(-100_000, -100_000))
        .await
        .unwrap();
    assert_eq!(points().await, (0, 0, before.2));
}

/// The battle points a stay detached from the stored character keeps (a death match room, official guide F 20151,
/// PN 11.0.4): added to the stored values alone, nothing else of the row changes; an empty difference writes nothing,
/// and a character that is not there is an error.
#[tokio::test]
async fn the_points_of_a_detached_stay_are_added_alone() {
    let (_db, repo, row) = character().await;
    let before = stored(&repo, &row).await;
    let earned = PointDelta {
        battle_points: 30,
        battle_points_monthly: 30,
        ..PointDelta::none(day(11, 5))
    };
    repo.add_points(row.id, &earned).await.unwrap();
    let after = stored(&repo, &row).await;
    assert_eq!(
        (after.loyalty, after.loyalty_monthly),
        (before.loyalty + 30, before.loyalty_monthly + 30)
    );
    assert_eq!(
        (
            after.level,
            after.experience,
            after.zone_id,
            after.action_points
        ),
        (
            before.level,
            before.experience,
            before.zone_id,
            before.action_points
        ),
        "nothing else is written"
    );
    repo.add_points(row.id, &PointDelta::none(day(11, 5)))
        .await
        .unwrap();
    assert_eq!(stored(&repo, &row).await.loyalty, before.loyalty + 30);
    assert!(matches!(
        repo.add_points(ro_util::CharacterId(i64::MAX), &earned)
            .await,
        Err(ro_db::DbError::NoSuchRow(_))
    ));
}

/// Review r2-lifecycle-1: a detached stay that left through a zone transfer writes its destination with its points,
/// in one transaction, so World admits the login there; without an exit the place stays.
#[tokio::test]
async fn a_detached_stay_ends_at_its_exit() {
    let (_db, repo, row) = character().await;
    let before = stored(&repo, &row).await;
    let earned = PointDelta {
        battle_points: 30,
        ..PointDelta::none(day(11, 5))
    };
    repo.end_detached_stay(row.id, &earned, None).await.unwrap();
    let kept = stored(&repo, &row).await;
    assert_eq!(
        (kept.loyalty, kept.zone_id, kept.position),
        (before.loyalty + 30, before.zone_id, before.position)
    );
    // The one zone of the test's content: the destination's channel and spot show the write.
    let exit = ro_db::StayExit {
        zone_id: before.zone_id,
        channel: Some(2),
        position: Some(glam::Vec3::new(100.0, 200.0, 300.0)),
    };
    assert_ne!(
        (before.channel, before.position),
        (Some(2), glam::IVec3::new(100, 200, 300)),
        "vacuum guard"
    );
    repo.end_detached_stay(row.id, &PointDelta::none(day(11, 5)), Some(&exit))
        .await
        .unwrap();
    let moved = stored(&repo, &row).await;
    assert_eq!(
        (moved.loyalty, moved.zone_id, moved.channel),
        (before.loyalty + 30, exit.zone_id, Some(2))
    );
    assert_eq!(moved.position, glam::IVec3::new(100, 200, 300));
    assert_eq!(moved.level, before.level, "nothing else is written");
}

/// Action points belong to a month; a delta without any does not touch them unless it brings the month
/// (`a_late_save_does_not_bring_back_last_months_points`).
#[tokio::test]
async fn saved_action_points_belong_to_their_month() {
    let (_db, repo, row) = character().await;
    let earned = |action_points, period| CharacterSnapshot {
        points: Some(PointDelta {
            action_points,
            battle_points: 1,
            ..PointDelta::none(period)
        }),
        ..snapshot(&row, 0, None)
    };
    let points = || async { stored(&repo, &row).await.action_points };
    let before = points().await;
    repo.save_snapshot(&earned(8, day(10, 5))).await.unwrap();
    assert_eq!(points().await, before + 8);
    repo.save_snapshot(&earned(0, day(11, 1))).await.unwrap();
    assert_eq!(points().await, before + 8, "no action points, no reset");
    repo.save_snapshot(&earned(3, day(11, 1))).await.unwrap();
    assert_eq!(points().await, 3, "last month's are gone");
    repo.save_snapshot(&earned(50, day(10, 31))).await.unwrap();
    assert_eq!(points().await, 3, "a late save brings none back");
    let began = CharacterSnapshot {
        points: Some(PointDelta {
            brings_month: true,
            ..PointDelta::none(day(11, 20))
        }),
        ..snapshot(&row, 0, None)
    };
    repo.save_snapshot(&began).await.unwrap();
    let kept = stored(&repo, &row).await;
    let of_day = (kept.action_points, kept.action_points_reset_day);
    assert_eq!(
        of_day,
        (3, Some(jiff::civil::date(2026, 11, 20))),
        "the same month"
    );
    let next = CharacterSnapshot {
        points: Some(PointDelta {
            brings_month: true,
            ..PointDelta::none(december_first())
        }),
        ..snapshot(&row, 0, None)
    };
    repo.save_snapshot(&next).await.unwrap();
    assert_eq!(points().await, 0, "the month ended without a kill");
}

fn december_first() -> ro_db::PointPeriod {
    let starts = jiff::civil::date(2026, 12, 1);
    ro_db::PointPeriod::new(starts, starts, jiff::civil::date(2027, 1, 1)).unwrap()
}
