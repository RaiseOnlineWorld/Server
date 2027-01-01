//! A GM's change of the identity of characters in the database (plan Phase 3 Task 32 fix round 1;
//! K163, review I-1 and I-2): the change is one transaction that a load reads back; a nation change
//! moves the account and every one of its characters, each race to its counterpart; a character
//! without a counterpart refuses the whole change; and the foreign keys of `game.character` (a
//! `content.class_start` row, the account's nation) still refuse a combination creation would
//! refuse. Rollback-mode database (`TestDb::tx`), so the rows the test seeds are never committed.
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use glam::Vec3;
use ro_db::skillbar_profile::PgSkillBarProfiles;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountPremium, AccountPremiumSave, AccountRepo, Appearance, CharacterIdentity,
    CharacterProgress, CharacterRepo, CharacterRow, CharacterSnapshot, EconomyLogEntry, GoldChange,
    IdentityChange, IdentityError, ItemRepo, ItemRepoError, ItemTxnRecord, KingdomRepo,
    MORPH_ARRAY_LEN, NationMapExit, NewCharacter, PasswordHash, PgAccountRepo, PgCharacterRepo,
    PgItemRepo, PointDelta, PointPeriod, RaceMapping, ReasonCode, ResetPoints, ServiceChange,
    SkillTreeMapping, StartGrant, StoredIdentity,
};
use ro_util::AccountId;

fn december() -> PointPeriod {
    let day = jiff::civil::date(2026, 12, 22);
    let (starts, ends) = (day.first_of_month(), jiff::civil::date(2027, 1, 1));
    PointPeriod::new(day, starts, ends).unwrap()
}

const KARUS: i32 = 1;
const ELMORAD: i32 = 2;
const ZONE: i32 = 7000;

/// The `content.class_start` rows of the test (the real table's values for these races): race,
/// nation, class family, class. The Karus priest (race 12) has no Elmorad row here, so it has no
/// counterpart.
const STARTS: [(i32, i32, i32, i32); 6] = [
    (8, KARUS, 0, 106),
    (15, KARUS, 0, 106),
    (16, KARUS, 2, 110),
    (12, KARUS, 3, 112),
    (10, ELMORAD, 0, 206),
    (5, ELMORAD, 2, 210),
];

/// Karus to Elmorad for the races that have a counterpart here.
fn to_elmorad() -> Vec<RaceMapping> {
    vec![
        RaceMapping {
            from: 8,
            race: 10,
            class: 206,
        },
        RaceMapping {
            from: 16,
            race: 5,
            class: 210,
        },
    ]
}

async fn seed(db: &TestDb) {
    let pool = db.pool();
    let mut statements = Vec::new();
    for class in [106, 110, 112, 206, 210] {
        statements.push(format!(
            "INSERT INTO content.class_coefficient VALUES ({class}, 1,1,1,1,1,1,1,1,1,1,1,1,1,1,1) \
             ON CONFLICT DO NOTHING"
        ));
    }
    for (race, nation, family, class) in STARTS {
        statements.push(format!(
            "INSERT INTO content.class_start VALUES ({race}, {nation}, {family}, {class}, 100, 60, \
             60, 40, 40, 0, 'guessed', 41, 21, 'guessed', {ZONE}, 0, 0, 0, 0, 0) \
             ON CONFLICT DO NOTHING"
        ));
    }
    statements
        .push("INSERT INTO content.level_exp VALUES (1, 1000) ON CONFLICT DO NOTHING".to_owned());
    statements.push(format!(
        "INSERT INTO content.zone_definition VALUES ({ZONE}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
         100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
         false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
         'test') ON CONFLICT DO NOTHING"
    ));
    for sql in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
}

/// A seeded database, its repositories and an account `login`.
async fn account(login: &str) -> (TestDb, PgAccountRepo, PgCharacterRepo, AccountId) {
    let db = TestDb::tx().await;
    seed(&db).await;
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let accounts = PgAccountRepo::new(db.pool().clone());
    let account = accounts.create(login, &hash).await.unwrap().id;
    let characters = PgCharacterRepo::new(db.pool().clone());
    (db, accounts, characters, account)
}

/// A level-1 Karus character `name` of `account` with `race` and `class`.
async fn karus(
    repo: &PgCharacterRepo,
    account: AccountId,
    name: &str,
    race: i32,
    class: i32,
) -> CharacterRow {
    repo.create(&NewCharacter {
        account,
        name: name.to_owned(),
        nation: KARUS,
        race,
        class,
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
    .unwrap()
}

/// `(nation, race, class)` of the stored character.
async fn identity_of(repo: &PgCharacterRepo, row: &CharacterRow) -> (i32, i32, i32) {
    let stored = repo.load(row.id).await.unwrap().unwrap();
    (stored.nation, stored.race, stored.class)
}

async fn account_nation(accounts: &PgAccountRepo, login: &str) -> Option<i32> {
    accounts.find_by_login(login).await.unwrap().unwrap().nation
}

/// K163: a nation change moves the account and every one of its characters, each race and class to
/// its counterpart in the new nation, in one transaction a load reads back.
#[tokio::test]
async fn a_nation_change_moves_every_character_of_the_account() {
    let (_db, accounts, repo, account) = account("Nations").await;
    let warrior = karus(&repo, account, "IdWarrior", 8, 106).await;
    let mage = karus(&repo, account, "IdMage", 16, 110).await;
    let changed = repo
        .change_identity(&IdentityChange::Nation {
            account,
            nation: ELMORAD,
            races: to_elmorad(),
            trees: Vec::new(),
        })
        .await
        .unwrap();
    assert_eq!(
        changed,
        vec![
            CharacterIdentity {
                character: warrior.id,
                nation: ELMORAD,
                race: 10,
                class: 206,
                left_clan: None,
            },
            CharacterIdentity {
                character: mage.id,
                nation: ELMORAD,
                race: 5,
                class: 210,
                left_clan: None,
            },
        ]
    );
    assert_eq!(identity_of(&repo, &warrior).await, (ELMORAD, 10, 206));
    assert_eq!(identity_of(&repo, &mage).await, (ELMORAD, 5, 210));
    assert_eq!(account_nation(&accounts, "Nations").await, Some(ELMORAD));
}

/// K412 (5), R-ARCH-8 (review r2-persistence-5): the nation change stamps `game.account.nation_changed_at` with
/// the repository's injected clock, the clock the 72-hour election ban and the 5-day season prize rule read it
/// against, not with the database's own time.
#[tokio::test]
async fn a_nation_change_is_stamped_with_the_injected_clock() {
    let (db, accounts, _, account) = account("Stamped").await;
    // 2020-09-13: far from the database's own time, so only the injected clock can have written it.
    const CHANGED_MS: i64 = 1_600_000_000_000;
    let repo = PgCharacterRepo::with_clock(
        db.pool().clone(),
        std::sync::Arc::new(ro_util::ManualClock::new(CHANGED_MS)),
    );
    karus(&repo, account, "StWarrior", 8, 106).await;
    let kingdoms = KingdomRepo::new(db.pool().clone());
    assert_eq!(
        kingdoms.account_changed_at(account.0).await.unwrap(),
        None,
        "vacuum guard: never changed"
    );
    repo.change_identity(&IdentityChange::Nation {
        account,
        nation: ELMORAD,
        races: to_elmorad(),
        trees: Vec::new(),
    })
    .await
    .unwrap();
    assert_eq!(account_nation(&accounts, "Stamped").await, Some(ELMORAD));
    assert_eq!(
        kingdoms.account_changed_at(account.0).await.unwrap(),
        Some(jiff::Timestamp::from_millisecond(CHANGED_MS).unwrap())
    );
}

/// K163: a character whose race has no counterpart in the new nation refuses the whole change:
/// neither the account nor any character moves.
#[tokio::test]
async fn a_character_without_a_counterpart_refuses_the_whole_nation_change() {
    let (_db, accounts, repo, account) = account("NoMatch").await;
    let warrior = karus(&repo, account, "NmWarrior", 8, 106).await;
    let priest = karus(&repo, account, "NmPriest", 12, 112).await;
    let refused = repo
        .change_identity(&IdentityChange::Nation {
            account,
            nation: ELMORAD,
            races: to_elmorad(),
            trees: Vec::new(),
        })
        .await;
    assert!(
        matches!(refused, Err(IdentityError::NoCounterpart(id)) if id == priest.id),
        "{refused:?}"
    );
    assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 8, 106));
    assert_eq!(identity_of(&repo, &priest).await, (KARUS, 12, 112));
    assert_eq!(account_nation(&accounts, "NoMatch").await, Some(KARUS));
}

/// The foreign keys hold: a race and class that are no `content.class_start` row of the
/// character's nation, and a nation change that maps a race outside the table, are refused and
/// change nothing; a race change inside the table is written and read back.
#[tokio::test]
async fn the_foreign_keys_refuse_a_combination_creation_would_refuse() {
    let (_db, accounts, repo, account) = account("Keys").await;
    let warrior = karus(&repo, account, "KeyWarrior", 8, 106).await;
    for (race, class) in [(16, 106), (10, 206), (8, 110)] {
        let refused = repo
            .change_identity(&IdentityChange::Character {
                character: warrior.id,
                race,
                class,
                points: None,
            })
            .await;
        assert!(
            matches!(refused, Err(IdentityError::NotCreatable)),
            "({race}, {class}): {refused:?}"
        );
        assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 8, 106));
    }
    let outside = repo
        .change_identity(&IdentityChange::Nation {
            account,
            nation: ELMORAD,
            races: vec![RaceMapping {
                from: 8,
                race: 10,
                class: 210,
            }],
            trees: Vec::new(),
        })
        .await;
    assert!(
        matches!(outside, Err(IdentityError::NotCreatable)),
        "{outside:?}"
    );
    assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 8, 106));
    assert_eq!(account_nation(&accounts, "Keys").await, Some(KARUS));

    let sex = repo
        .change_identity(&IdentityChange::Character {
            character: warrior.id,
            race: 15,
            class: 106,
            points: None,
        })
        .await
        .unwrap();
    assert_eq!(
        sex,
        vec![CharacterIdentity {
            character: warrior.id,
            nation: KARUS,
            race: 15,
            class: 106,
            left_clan: None,
        }]
    );
    assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 15, 106));
}

/// Phase 4 Task 34: a character service is written with the transaction that pays for it, or not at
/// all. The payment here is 60 of the character's 100 gold.
#[tokio::test]
async fn a_service_is_written_with_its_payment_or_not_at_all() {
    let (db, accounts, repo, account_id) = account("services").await;
    let warrior = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account_id, "Mirel", 16, 110).await;
    sqlx::query("UPDATE game.character SET gold = 100")
        .execute(db.pool())
        .await
        .unwrap();
    let items = PgItemRepo::new(db.pool().clone());
    let paid = |service| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(service)),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: warrior.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: std::num::NonZeroI64::new(-60).unwrap(),
            cap: 1000,
        }),
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    let refill = || async {
        sqlx::query("UPDATE game.character SET gold = 100")
            .execute(db.pool())
            .await
            .unwrap();
    };
    let gold = || async { repo.load(warrior.id).await.unwrap().unwrap().gold };
    let name = |from: &str, to: &str| ServiceChange::Name {
        from: from.to_owned(),
        to: to.to_owned(),
    };
    let identity = |from: (i32, i32, i32), change| ServiceChange::Identity {
        from: StoredIdentity {
            nation: from.0,
            race: from.1,
            class: from.2,
        },
        change,
    };
    let own = |race, class| IdentityChange::Character {
        character: warrior.id,
        race,
        class,
        points: None,
    };

    // Refusals: nothing is written, the payment neither.
    let taken = items.apply_txn(&paid(name("Dabrin", "MIREL"))).await;
    assert!(matches!(taken, Err(ItemRepoError::NameTaken)), "{taken:?}");
    let short_mapping = vec![to_elmorad()[0]];
    for (what, service) in [
        ("a stale name", name("Other", "Newname")),
        ("a stale identity", identity((1, 15, 106), own(15, 106))),
        ("no class_start row", identity((1, 8, 106), own(8, 110))),
        (
            "a character of the account without a counterpart",
            identity(
                (1, 8, 106),
                IdentityChange::Nation {
                    account: account_id,
                    nation: ELMORAD,
                    races: short_mapping,
                    trees: Vec::new(),
                },
            ),
        ),
    ] {
        let refused = items.apply_txn(&paid(service)).await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{what}: {refused:?}"
        );
        assert_eq!(gold().await, 100, "{what}");
    }
    assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 8, 106));
    assert_eq!(repo.load(warrior.id).await.unwrap().unwrap().name, "Dabrin");

    // Each service, paid. A name may change its case only.
    for (from, to) in [("Dabrin", "DABRIN"), ("DABRIN", "Newname")] {
        refill().await;
        items.apply_txn(&paid(name(from, to))).await.unwrap();
        assert_eq!(repo.load(warrior.id).await.unwrap().unwrap().name, to);
        assert_eq!(gold().await, 40);
    }
    refill().await;
    items
        .apply_txn(&paid(identity((1, 8, 106), own(15, 106))))
        .await
        .unwrap();
    assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 15, 106));
    assert_eq!(gold().await, 40);
    items
        .apply_txn(&ItemTxnRecord {
            gold: None,
            ..paid(identity((1, 15, 106), own(8, 106)))
        })
        .await
        .expect("a free service");
    refill().await;
    items
        .apply_txn(&paid(identity(
            (1, 8, 106),
            IdentityChange::Nation {
                account: account_id,
                nation: ELMORAD,
                races: to_elmorad(),
                trees: Vec::new(),
            },
        )))
        .await
        .unwrap();
    assert_eq!(identity_of(&repo, &warrior).await, (ELMORAD, 10, 206));
    assert_eq!(identity_of(&repo, &mage).await, (ELMORAD, 5, 210));
    assert_eq!(account_nation(&accounts, "services").await, Some(ELMORAD));
    assert_eq!(gold().await, 40);
}

/// K252 (2): an unfinished quest of another character of the account refuses the nation change with its
/// payment, judged in the transaction. Another account's quest, a finished one, one whose time is over and
/// one of a deleted character do not.
#[tokio::test]
async fn a_nation_change_waits_for_the_quests_of_the_other_characters() {
    let (db, accounts, repo, account_id) = account("quests").await;
    let warrior = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account_id, "Mirel", 16, 110).await;
    let gone = karus(&repo, account_id, "Gone", 16, 110).await;
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let stranger = accounts.create("stranger", &hash).await.unwrap().id;
    let stranger = karus(&repo, stranger, "Stranger", 8, 106).await;
    let exec = |sql: String| {
        let pool = db.pool().clone();
        async move {
            sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
                .execute(&pool)
                .await
                .unwrap_or_else(|e| panic!("{sql}: {e}"));
        }
    };
    exec(
        "INSERT INTO content.quest_map (quest_id, quest_path, quest_hash, first_build, \
         last_seen_build) VALUES (1, '/Game/Test/Quest1.Quest1', 10, 'test', 'test') \
         ON CONFLICT DO NOTHING; UPDATE game.character SET gold = 100"
            .to_owned(),
    )
    .await;
    // The transaction below happens at second 1,800,000,000.
    let quest = |of: &CharacterRow, completed: i32, expires: &str| {
        format!(
            "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, \
             task2, task3, task4, task5, accepted_at, completed_at, count, expires_at) VALUES ({}, \
             1, 10, {completed}, 0, 0, 0, 0, 0, to_timestamp(1799999000), \
             CASE WHEN {completed} = 1 THEN to_timestamp(1799999500) END, {completed}, {expires}) \
             ON CONFLICT (character_id, quest_id) DO UPDATE SET completed = EXCLUDED.completed, \
             completed_at = EXCLUDED.completed_at, count = EXCLUDED.count, \
             expires_at = EXCLUDED.expires_at",
            of.id.0
        )
    };
    exec(quest(&stranger, 0, "NULL")).await;
    exec(quest(&gone, 0, "NULL")).await;
    exec(format!(
        "UPDATE game.character SET deleted_at = now() WHERE character_id = {}",
        gone.id.0
    ))
    .await;
    let items = PgItemRepo::new(db.pool().clone());
    let change = |from: StoredIdentity, nation, races| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Identity {
            from,
            change: IdentityChange::Nation {
                account: account_id,
                nation,
                races,
                trees: Vec::new(),
            },
        })),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: warrior.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: std::num::NonZeroI64::new(-60).unwrap(),
            cap: 1000,
        }),
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
        reward: None,
        sign_in: None,
        bingo: None,
    };
    let of = |nation, race, class| StoredIdentity {
        nation,
        race,
        class,
    };
    let to_the_others = change(of(KARUS, 8, 106), ELMORAD, to_elmorad());
    let gold = || async { repo.load(warrior.id).await.unwrap().unwrap().gold };
    for expires in ["NULL", "to_timestamp(1800000001)"] {
        exec(quest(&mage, 0, expires)).await;
        let refused = items.apply_txn(&to_the_others).await;
        assert!(
            matches!(refused, Err(ItemRepoError::AccountQuests)),
            "{expires}: {refused:?}"
        );
        assert_eq!(gold().await, 100, "{expires}: nothing is paid");
        assert_eq!(identity_of(&repo, &warrior).await, (KARUS, 8, 106));
        assert_eq!(identity_of(&repo, &mage).await, (KARUS, 16, 110));
        assert_eq!(account_nation(&accounts, "quests").await, Some(KARUS));
    }
    exec(quest(&mage, 0, "to_timestamp(1800000000)")).await;
    items
        .apply_txn(&to_the_others)
        .await
        .expect("its time is over");
    assert_eq!(identity_of(&repo, &mage).await, (ELMORAD, 5, 210));
    assert_eq!(gold().await, 40);

    exec(quest(&mage, 1, "NULL")).await;
    exec("UPDATE game.character SET gold = 100".to_owned()).await;
    let back = [(10, 8, 106), (5, 16, 110)];
    let back = back.map(|(from, race, class)| RaceMapping { from, race, class });
    let home = change(of(ELMORAD, 10, 206), KARUS, back.to_vec());
    items.apply_txn(&home).await.expect("a finished quest");
    assert_eq!(identity_of(&repo, &mage).await, (KARUS, 16, 110));
}

/// K411 (12): a paid nation change puts every living character of the account that stands on a map of the nation it
/// leaves at the exit, in its transaction; its other characters, a deleted one and another account's stay. A nation
/// change that carries another change is refused and moves nobody.
#[tokio::test]
async fn a_nation_change_moves_the_account_off_the_old_nations_maps() {
    let (db, accounts, repo, account_id) = account("maps").await;
    let warrior = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account_id, "Mirel", 16, 110).await;
    let traveller = karus(&repo, account_id, "Tarik", 8, 106).await;
    let gone = karus(&repo, account_id, "Gone", 16, 110).await;
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let stranger = accounts.create("stranger", &hash).await.unwrap().id;
    let stranger = karus(&repo, stranger, "Stranger", 8, 106).await;
    let place = |row: &CharacterRow, zone: i32| {
        let pool = db.pool().clone();
        let id = row.id.0;
        async move {
            sqlx::query(
                "UPDATE game.character SET zone_id = $2, channel = 3 WHERE character_id = $1",
            )
            .bind(id)
            .bind(zone)
            .execute(&pool)
            .await
            .unwrap();
        }
    };
    // The warrior in the kingdom, the mage in the castle, the traveller in Death Valley.
    for (row, zone) in [
        (&warrior, 2000),
        (&mage, 3000),
        (&traveller, 6000),
        (&gone, 2000),
        (&stranger, 2000),
    ] {
        place(row, zone).await;
    }
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(gone.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    let exit = NationMapExit {
        zones: vec![2000, 3000],
        zone: ZONE,
        position: [10, -20, 30],
    };
    let items = PgItemRepo::new(db.pool().clone());
    let record = |change| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Nation {
            from: StoredIdentity {
                nation: KARUS,
                race: 8,
                class: 106,
            },
            change,
            exit: exit.clone(),
        })),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: warrior.id,
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
        reward: None,
        sign_in: None,
        bingo: None,
    };
    let stored = |row: &CharacterRow| {
        let id = row.id;
        let pool = db.pool().clone();
        async move {
            let row = sqlx::query_as::<_, (i32, Option<i16>, i32, i32, i32)>(
                "SELECT zone_id, channel, position_x, position_y, position_z FROM game.character \
                 WHERE character_id = $1",
            )
            .bind(id.0)
            .fetch_one(&pool)
            .await
            .unwrap();
            (row.0, row.1, [row.2, row.3, row.4])
        }
    };
    let before = (2000, Some(3), [1, 2, 3]);
    assert_eq!(stored(&warrior).await, before, "vacuum guard");

    let other_change = IdentityChange::Character {
        character: warrior.id,
        race: 15,
        class: 106,
        points: None,
    };
    let refused = items.apply_txn(&record(other_change)).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(stored(&warrior).await, before, "nobody moves");

    let to_elmorad = IdentityChange::Nation {
        account: account_id,
        nation: ELMORAD,
        races: to_elmorad(),
        trees: Vec::new(),
    };
    items.apply_txn(&record(to_elmorad)).await.unwrap();
    let moved = (ZONE, None, [10, -20, 30]);
    assert_eq!(stored(&warrior).await, moved);
    assert_eq!(stored(&mage).await, moved);
    assert_eq!(stored(&traveller).await, (6000, Some(3), [1, 2, 3]));
    assert_eq!(stored(&gone).await, before, "a deleted character stays");
    assert_eq!(stored(&stranger).await, before, "another account's stays");
    assert_eq!(identity_of(&repo, &mage).await, (ELMORAD, 5, 210));
}

/// K220 (1): battle points and their gold are written together, only for a character that has none. A
/// purchase written twice pays once, and a save without points leaves them.
#[tokio::test]
async fn battle_points_are_written_with_their_gold_or_not_at_all() {
    let (db, _, repo, account_id) = account("points").await;
    let warrior = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account_id, "Mirel", 16, 110).await;
    sqlx::query("UPDATE game.character SET gold = 250000, loyalty = 0")
        .execute(db.pool())
        .await
        .unwrap();
    let items = PgItemRepo::new(db.pool().clone());
    let purchase = |delta| ItemTxnRecord {
        helper: None,
        skill_unlock: None,
        quest: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::BattlePoints(100))),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: warrior.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: std::num::NonZeroI64::new(delta).unwrap(),
            cap: 1_000_000,
        }),
        log: vec![EconomyLogEntry::Gold {
            delta: std::num::NonZeroI64::new(delta).unwrap(),
            reason: ReasonCode::new(1007).unwrap(),
        }],
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
    };
    let stored = |id| {
        let repo = &repo;
        async move {
            let row = repo.load(id).await.unwrap().unwrap();
            (row.gold, row.loyalty, row.loyalty_monthly)
        }
    };
    let logged = || async {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM game.economy_log")
            .fetch_one(db.pool())
            .await
            .unwrap()
    };
    let monthly = stored(warrior.id).await.2;

    let poor = items.apply_txn(&purchase(-300_000)).await;
    assert!(matches!(poor, Err(ItemRepoError::Conflict(_))), "{poor:?}");
    assert_eq!(stored(warrior.id).await, (250_000, 0, monthly));
    assert_eq!(logged().await, 0);

    items.apply_txn(&purchase(-100_000)).await.unwrap();
    assert_eq!(stored(warrior.id).await, (150_000, 100, monthly));
    let twice = items.apply_txn(&purchase(-100_000)).await;
    assert!(
        matches!(twice, Err(ItemRepoError::Conflict(_))),
        "{twice:?}"
    );
    assert_eq!(stored(warrior.id).await, (150_000, 100, monthly));
    assert_eq!(logged().await, 1, "one row for one purchase");
    assert_eq!(stored(mage.id).await.1, 0, "nobody else");
}

/// Phase 4 Task 34: a coupon's premium rows are the account's and go with the payment.
#[tokio::test]
async fn a_coupons_premium_is_written_with_its_payment_or_not_at_all() {
    let (db, _, repo, account_id) = account("coupons").await;
    let warrior = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let zeros = ", 0".repeat(31);
    let sql = format!("INSERT INTO content.premium_type VALUES (1{zeros}) ON CONFLICT DO NOTHING");
    sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
        .execute(db.pool())
        .await
        .unwrap();
    let items = PgItemRepo::new(db.pool().clone());
    let premium = AccountPremium {
        premium_type: 1,
        active_server: 0,
        expires_at: jiff::Timestamp::from_second(1_900_000_000).unwrap(),
        is_active: true,
    };
    let paid = |delta| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Premium(AccountPremiumSave {
            rows: vec![premium],
            removed: Vec::new(),
        }))),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: warrior.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: std::num::NonZeroI64::new(delta).unwrap(),
            cap: 1000,
        }),
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    let stored = || async { repo.load_entry(warrior.id).await.unwrap().unwrap().premiums };
    assert!(items.apply_txn(&paid(-1)).await.is_err(), "no gold to pay");
    assert_eq!(stored().await, []);
    items.apply_txn(&paid(1)).await.unwrap();
    assert_eq!(stored().await, [premium]);
}

/// Phase 4 Task 34: a job change writes its point reset in its transaction, and a save built before it
/// (another class) never writes the old stats and points over it; everything else of the save lands.
#[tokio::test]
async fn a_save_built_before_a_job_change_leaves_its_points() {
    let (db, _, repo, account_id) = account("saves").await;
    let row = karus(&repo, account_id, "Dabrin", 8, 106).await;
    let mut skill_points = row.skill_points;
    skill_points[5] = 7;
    let save = |class, earned: Option<i64>| CharacterSnapshot {
        helper: None,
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
        shortcuts: None,
        progress: Some(CharacterProgress {
            strength: 123,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: 4,
            skill_points,
            awake_level: row.awake_level,
            class,
        }),
        saved_skills: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        professions: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: earned.map(|earned| PointDelta {
            battle_points: earned,
            battle_points_monthly: earned,
            ..PointDelta::none(december())
        }),
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    };
    let stored = || async {
        let r = repo.load(row.id).await.unwrap().unwrap();
        (
            (r.class, r.strength, r.stat_points),
            (r.skill_points[0], r.skill_points[5]),
            (r.loyalty, r.loyalty_monthly),
        )
    };
    repo.save_snapshot(&save(106, Some(5))).await.unwrap();
    assert_eq!(
        stored().await,
        ((106, 123, 4), (0, 7), (5, 5)),
        "vacuum guard"
    );
    let change = ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Identity {
            from: StoredIdentity {
                nation: KARUS,
                race: 8,
                class: 106,
            },
            change: IdentityChange::Character {
                character: row.id,
                race: 16,
                class: 110,
                points: Some(Box::new(ResetPoints {
                    stats: [50, 40, 50, 80, 70],
                    stat_points: 10,
                    skill_points: 3,
                })),
            },
        })),
        awake: None,
        animal: None,
        carried: Vec::new(),
        character: row.id,
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: jiff::Timestamp::from_second(1_800_000_000).unwrap(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    PgItemRepo::new(db.pool().clone())
        .apply_txn(&change)
        .await
        .unwrap();
    let reset = ((110, 50, 10), (3, 0));
    let now = stored().await;
    assert_eq!((now.0, now.1), reset);
    repo.save_snapshot(&save(106, Some(9))).await.unwrap();
    // Its battle points are a difference: they do not depend on the class.
    assert_eq!(stored().await, (reset.0, reset.1, (14, 14)));
    repo.save_snapshot(&save(106, None)).await.unwrap();
    assert_eq!(stored().await.2, (14, 14));
}

/// Two skills of class 106 with their counterparts of 206, one of 110 and one of no class.
const SKILLS: [i32; 6] = [106_001, 106_002, 206_001, 206_002, 110_001, 500_001];

/// Writes the skill bar `skills` of `character`, from slot 0 on.
async fn set_bar(db: &TestDb, character: ro_util::CharacterId, skills: &[i32]) {
    for magic in SKILLS {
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
        .execute(db.pool())
        .await
        .unwrap_or_else(|e| panic!("magic {magic}: {e}"));
    }
    for (slot, magic) in (0_i16..).zip(skills) {
        sqlx::query("INSERT INTO game.character_skillbar VALUES ($1, 0, $2, $3)")
            .bind(character.0)
            .bind(slot)
            .bind(magic)
            .execute(db.pool())
            .await
            .unwrap();
    }
}

async fn bar(repo: &PgCharacterRepo, character: ro_util::CharacterId) -> Vec<i32> {
    let entry = repo.load_entry(character).await.unwrap().unwrap();
    entry.shortcuts.iter().map(|s| s.magic_id).collect()
}

/// Phase 4 Task 20 I-3: with the nation go the old class's skills of every character of the account, in the
/// change's transaction: translated where the counterpart class has the same tree, else emptied. The points
/// stay. A refused change leaves the bars.
#[tokio::test]
async fn a_nation_change_takes_every_skill_bar_of_the_account_along() {
    let (db, _, repo, account) = account("bars").await;
    let warrior = karus(&repo, account, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account, "Mirel", 16, 110).await;
    set_bar(&db, warrior.id, &[106_002, 500_001, 106_001]).await;
    set_bar(&db, mage.id, &[110_001, 500_001]).await;
    sqlx::query("UPDATE game.character SET skill_point0 = 1, skill_point5 = 7")
        .execute(db.pool())
        .await
        .unwrap();
    let change = |races| IdentityChange::Nation {
        account,
        nation: ELMORAD,
        races,
        trees: vec![SkillTreeMapping {
            class: 106,
            skills: vec![(106_001, 206_001), (106_002, 206_002)],
        }],
    };
    let refused = repo.change_identity(&change(vec![to_elmorad()[0]])).await;
    assert!(matches!(refused, Err(IdentityError::NoCounterpart(_))));
    assert_eq!(bar(&repo, warrior.id).await, [106_002, 500_001, 106_001]);
    assert_eq!(bar(&repo, mage.id).await, [110_001, 500_001]);
    repo.change_identity(&change(to_elmorad())).await.unwrap();
    assert_eq!(bar(&repo, warrior.id).await, [206_002, 500_001, 206_001]);
    assert_eq!(bar(&repo, mage.id).await, [0_i32; 0]);
    for id in [warrior.id, mage.id] {
        let points = repo.load(id).await.unwrap().unwrap().skill_points;
        assert_eq!((points[0], points[5]), (1, 7), "no point is lost or gained");
    }
}

/// Another class inside the nation empties the bar, a new race of the same class keeps it; a save built
/// before the change does not bring the old bar back.
#[tokio::test]
async fn a_class_change_empties_the_skill_bar() {
    let (db, _, repo, account) = account("classbar").await;
    let row = karus(&repo, account, "Dabrin", 8, 106).await;
    set_bar(&db, row.id, &[106_001]).await;
    let to = |race, class, points| IdentityChange::Character {
        character: row.id,
        race,
        class,
        points,
    };
    repo.change_identity(&to(15, 106, None)).await.unwrap();
    assert_eq!(bar(&repo, row.id).await, [106_001], "the same class");
    let points = ResetPoints {
        stats: [50, 40, 50, 80, 70],
        stat_points: 10,
        skill_points: 3,
    };
    repo.change_identity(&to(16, 110, Some(Box::new(points))))
        .await
        .unwrap();
    assert_eq!(bar(&repo, row.id).await, [0_i32; 0]);
    let now = repo.load(row.id).await.unwrap().unwrap();
    assert_eq!((now.strength, now.intelligence), (50, 80));
    assert_eq!((now.stat_points, now.skill_points[0]), (10, 3));
    let save = |class, magic_id| CharacterSnapshot {
        shortcuts: Some(vec![ro_db::CharacterShortcut {
            bar: 0,
            slot: 0,
            magic_id,
        }]),
        ..snapshot(&row, class)
    };
    repo.save_snapshot(&save(106, 106_001)).await.unwrap();
    assert_eq!(
        bar(&repo, row.id).await,
        [0_i32; 0],
        "a save of the old class"
    );
    repo.save_snapshot(&save(110, 110_001)).await.unwrap();
    assert_eq!(bar(&repo, row.id).await, [110_001], "vacuum guard");
}

/// Saves the profile `profile` of `character` as the skills `skills` of bar 0, from slot 0 on. The skills
/// exist once `set_bar` ran.
async fn save_profile(db: &TestDb, character: ro_util::CharacterId, profile: i16, skills: &[i32]) {
    let shortcuts: Vec<ro_db::CharacterShortcut> = (0_i16..)
        .zip(skills)
        .map(|(slot, magic_id)| ro_db::CharacterShortcut {
            bar: 0,
            slot,
            magic_id: *magic_id,
        })
        .collect();
    PgSkillBarProfiles::new(db.pool().clone())
        .save(character, profile, &shortcuts)
        .await
        .unwrap();
}

/// Every saved profile of `character`: the profile and its skills by bar and slot.
async fn profiles(db: &TestDb, character: ro_util::CharacterId) -> Vec<(i16, Vec<i32>)> {
    PgSkillBarProfiles::new(db.pool().clone())
        .load(character)
        .await
        .unwrap()
        .into_iter()
        .map(|p| (p.profile, p.shortcuts.iter().map(|s| s.magic_id).collect()))
        .collect()
}

/// K424 (6): the saved profiles 1# to 4# follow the live bar through a nation change, in its transaction: the
/// old class's skills turn into their counterparts where the counterpart class has the same tree, every profile
/// of a class without one is emptied. A refused change leaves them.
#[tokio::test]
async fn a_nation_change_takes_the_saved_skill_bar_profiles_along() {
    let (db, _, repo, account) = account("profiles").await;
    let warrior = karus(&repo, account, "Dabrin", 8, 106).await;
    let mage = karus(&repo, account, "Mirel", 16, 110).await;
    set_bar(&db, warrior.id, &[106_001]).await;
    save_profile(&db, warrior.id, 1, &[106_002, 500_001, 106_001]).await;
    save_profile(&db, warrior.id, 3, &[106_001]).await;
    save_profile(&db, mage.id, 2, &[110_001, 500_001]).await;
    let change = |races| IdentityChange::Nation {
        account,
        nation: ELMORAD,
        races,
        trees: vec![SkillTreeMapping {
            class: 106,
            skills: vec![(106_001, 206_001), (106_002, 206_002)],
        }],
    };
    let refused = repo.change_identity(&change(vec![to_elmorad()[0]])).await;
    assert!(matches!(refused, Err(IdentityError::NoCounterpart(_))));
    let warrior_before = vec![(1, vec![106_002, 500_001, 106_001]), (3, vec![106_001])];
    assert_eq!(
        profiles(&db, warrior.id).await,
        warrior_before,
        "vacuum guard"
    );
    assert_eq!(
        profiles(&db, mage.id).await,
        [(2, vec![110_001, 500_001])],
        "vacuum guard"
    );
    repo.change_identity(&change(to_elmorad())).await.unwrap();
    assert_eq!(
        profiles(&db, warrior.id).await,
        [(1, vec![206_002, 500_001, 206_001]), (3, vec![206_001])]
    );
    assert_eq!(profiles(&db, mage.id).await, Vec::<(i16, Vec<i32>)>::new());
}

/// K424 (6): another class inside the nation empties every saved profile of the character with its bar; a new
/// race of the same class keeps them, and another character's profiles stay.
#[tokio::test]
async fn a_class_change_empties_the_saved_skill_bar_profiles() {
    let (db, _, repo, account) = account("classprofiles").await;
    let row = karus(&repo, account, "Dabrin", 8, 106).await;
    let other = karus(&repo, account, "Tarik", 8, 106).await;
    set_bar(&db, row.id, &[106_001]).await;
    save_profile(&db, row.id, 1, &[106_001]).await;
    save_profile(&db, row.id, 4, &[106_002, 500_001]).await;
    save_profile(&db, other.id, 2, &[106_001]).await;
    let to = |race, class, points| IdentityChange::Character {
        character: row.id,
        race,
        class,
        points,
    };
    repo.change_identity(&to(15, 106, None)).await.unwrap();
    assert_eq!(
        profiles(&db, row.id).await,
        [(1, vec![106_001]), (4, vec![106_002, 500_001])],
        "the same class keeps them"
    );
    let points = ResetPoints {
        stats: [50, 40, 50, 80, 70],
        stat_points: 10,
        skill_points: 3,
    };
    repo.change_identity(&to(16, 110, Some(Box::new(points))))
        .await
        .unwrap();
    assert_eq!(profiles(&db, row.id).await, Vec::<(i16, Vec<i32>)>::new());
    assert_eq!(
        profiles(&db, other.id).await,
        [(2, vec![106_001])],
        "another character's stay"
    );
}

/// A save of `row` as `class`, everything else as stored.
fn snapshot(row: &CharacterRow, class: i32) -> CharacterSnapshot {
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
        shortcuts: None,
        progress: Some(CharacterProgress {
            strength: row.strength,
            stamina: row.stamina,
            dexterity: row.dexterity,
            intelligence: row.intelligence,
            charisma: row.charisma,
            stat_points: row.stat_points,
            skill_points: row.skill_points,
            awake_level: row.awake_level,
            class,
        }),
        points: None,
        settled_rewards: Vec::new(),
        quests: ro_db::QuestSave::default(),
        item_durations: Vec::new(),
        item_decrements: Vec::new(),
        item_rune_flags: Vec::new(),
        premiums: None,
        saved_skills: None,
        professions: None,
        auto_loot: None,
        hides_equipment_info: None,
        helper: None,
    }
}
