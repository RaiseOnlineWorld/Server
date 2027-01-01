#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod bingo_card;
mod event_broken_item;
mod helper_time;
mod recoverable_item;
mod sign_in_place;

use std::sync::Arc;

use glam::Vec3;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterSnapshot, CreateAccountError,
    CreateCharacterError, DbError, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo, NewCharacter,
    PasswordHash, ReasonCode, StartGrant, StartItem, StartShortcut,
};
use ro_util::{AccountId, ManualClock};

fn hash() -> PasswordHash {
    PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
        .unwrap()
}

const START_MILLIS: i64 = 1_765_000_000_000;

fn repos() -> (Arc<MemAccountRepo>, MemCharacterRepo) {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = MemCharacterRepo::new(accounts.clone(), clock);
    (accounts, characters)
}

fn appearance() -> Appearance {
    Appearance {
        skin_color_index: 1,
        eye_index: 2,
        hair_index: 3,
        hair_color: -4,
        eye_color: 5,
        lip_edge_color: 6,
        lip_center_color: 7,
        eye_shadow_color: 8,
        eyelash_color: 9,
        head_tattoo_image_index: 255,
        tattoo_color: 10,
        mask_scalar: 11,
        fade_distance: 12,
        morph_array: vec![0; MORPH_ARRAY_LEN],
    }
}

fn new_character(account: AccountId, name: &str, nation: i32) -> NewCharacter {
    NewCharacter {
        account,
        name: name.to_owned(),
        nation,
        race: 12,
        class: 101,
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
        zone_id: 7000,
        position: Vec3::new(100.9, -200.9, 300.0),
        rotation_yaw: 90.0,
        appearance: appearance(),
        start: StartGrant::default(),
        guessed_fields: vec![],
    }
}

#[tokio::test]
async fn memory_repos_follow_the_same_uniqueness_rules() {
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    assert_eq!(ali.authority, 1, "a new account is a normal player");
    assert_eq!(
        ali.created_at.as_millisecond(),
        START_MILLIS,
        "time comes from the injected clock"
    );
    assert!(matches!(
        accounts.create("ali", &hash()).await,
        Err(CreateAccountError::NameTaken)
    ));
    assert!(matches!(
        accounts.create("a b", &hash()).await,
        Err(CreateAccountError::InvalidLogin)
    ));
    assert_eq!(
        accounts.find_by_login("ALI").await.unwrap(),
        Some(ali.clone())
    );
    let kaan = accounts.create("Kaan", &hash()).await.unwrap();
    assert_ne!(ali.id, kaan.id);

    let first = characters
        .create(&new_character(ali.id, "Dabrin", 1))
        .await
        .unwrap();
    assert_eq!(first.slot, 0, "the lowest free slot");
    // The first character sets the nation of the account, as in Postgres.
    assert_eq!(
        accounts.find_by_login("Ali").await.unwrap().unwrap().nation,
        Some(1)
    );
    // Position is stored as whole centimetres, truncated toward zero.
    assert_eq!(
        (first.position.x, first.position.y, first.position.z),
        (100, -200, 300)
    );
    assert!(matches!(
        characters
            .create(&new_character(kaan.id, "dABRIN", 1))
            .await,
        Err(CreateCharacterError::NameTaken)
    ));
    assert_eq!(
        accounts
            .find_by_login("Kaan")
            .await
            .unwrap()
            .unwrap()
            .nation,
        None
    );
    assert!(matches!(
        characters.create(&new_character(ali.id, "Other", 2)).await,
        Err(CreateCharacterError::NationMismatch)
    ));
    assert!(matches!(
        characters
            .create(&new_character(AccountId(99), "Other", 2))
            .await,
        Err(CreateCharacterError::AccountMissing)
    ));
    assert!(matches!(
        characters.create(&new_character(ali.id, "x", 1)).await,
        Err(CreateCharacterError::InvalidName)
    ));
    // Slots are handed out lowest first; a fifth character finds none.
    for (i, name) in ["Two", "Three", "Four"].into_iter().enumerate() {
        let row = characters
            .create(&new_character(ali.id, name, 1))
            .await
            .unwrap();
        assert_eq!(usize::try_from(row.slot).unwrap(), i + 1);
    }
    assert!(matches!(
        characters.create(&new_character(ali.id, "Five", 1)).await,
        Err(CreateCharacterError::SlotTaken)
    ));
    // A deleted character frees its name and its slot (K68), also for another account.
    assert!(characters.delete(first.id));
    assert!(!characters.delete(first.id));
    assert_eq!(characters.load(first.id).await.unwrap(), None);
    let again = characters
        .create(&new_character(kaan.id, "Dabrin", 1))
        .await
        .unwrap();
    assert_ne!(again.id, first.id, "an id is never reused");
    assert_eq!(characters.list(kaan.id).await.unwrap(), vec![again]);
    let reused_slot = characters
        .create(&new_character(ali.id, "Five", 1))
        .await
        .unwrap();
    assert_eq!(reused_slot.slot, 0);
}

#[tokio::test]
async fn memory_create_refuses_what_the_table_checks_refuse() {
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    type Edit = fn(&mut NewCharacter);
    let cases: [(&str, Edit); 7] = [
        ("strength", |c| c.strength = 256),
        ("hair_index", |c| c.appearance.hair_index = -1),
        ("mask_scalar", |c| c.appearance.mask_scalar = 256),
        ("morph_array", |c| {
            c.appearance.morph_array = vec![0; MORPH_ARRAY_LEN - 1]
        }),
        ("health", |c| c.health = -1),
        ("experience", |c| c.experience = -1),
        ("skill_points", |c| c.skill_points[10] = -1),
    ];
    for (field, edit) in cases {
        let mut c = new_character(ali.id, "Dabrin", 1);
        edit(&mut c);
        match characters.create(&c).await {
            Err(CreateCharacterError::InvalidValue(f)) => assert_eq!(f, field),
            other => panic!("{field}: {other:?}"),
        }
    }
    assert!(characters.list(ali.id).await.unwrap().is_empty());
    assert_eq!(
        accounts.find_by_login("Ali").await.unwrap().unwrap().nation,
        None
    );
}

#[tokio::test]
async fn memory_snapshot_roundtrips_and_unknown_character_is_an_error() {
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let mut app = appearance();
    app.hair_index = 7;
    let snap = CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(5.5, 6.5, 7.5),
        rotation_yaw: -106.0,
        level: 2,
        experience: 99,
        writes_level_and_experience: true,
        health: 10,
        mana: 11,
        appearance: app.clone(),
        game_total_seconds: 13,
        logged_out_at: Some(jiff::Timestamp::from_microsecond(1_000_000).unwrap()),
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
    characters.save_snapshot(&snap).await.unwrap();
    let loaded = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(loaded.zone_id, 2000);
    assert_eq!(
        (loaded.position.x, loaded.position.y, loaded.position.z),
        (5, 6, 7)
    );
    assert_eq!(loaded.appearance, app);
    // Gold is not part of a save: only item transactions write it (Phase 3 Task 15).
    assert_eq!(loaded.gold, row.gold);
    let missing = CharacterSnapshot {
        id: ro_util::CharacterId(999),
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        ..snap
    };
    assert!(matches!(
        characters.save_snapshot(&missing).await,
        Err(DbError::NoSuchRow(_))
    ));
}

/// `add_points` in the memory repository, the twin of the Postgres `the_points_of_a_detached_stay_are_added_alone`:
/// the battle points alone are added, a loss stops at 0, an empty difference writes nothing, and an unknown
/// character is an error.
#[tokio::test]
async fn memory_points_of_a_detached_stay_are_added_alone() {
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let day = jiff::civil::date(2026, 11, 5);
    let period =
        ro_db::PointPeriod::new(day, day.first_of_month(), jiff::civil::date(2026, 12, 1)).unwrap();
    let earned = |battle_points| ro_db::PointDelta {
        battle_points,
        ..ro_db::PointDelta::none(period)
    };
    characters.add_points(row.id, &earned(30)).await.unwrap();
    let loaded = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(loaded.loyalty, row.loyalty + 30);
    assert_eq!((loaded.level, loaded.zone_id), (row.level, row.zone_id));
    characters
        .add_points(row.id, &ro_db::PointDelta::none(period))
        .await
        .unwrap();
    characters
        .add_points(row.id, &earned(-1_000_000))
        .await
        .unwrap();
    assert_eq!(characters.load(row.id).await.unwrap().unwrap().loyalty, 0);
    assert!(matches!(
        characters
            .add_points(ro_util::CharacterId(999), &earned(1))
            .await,
        Err(DbError::NoSuchRow(_))
    ));
}

/// `end_detached_stay` in the memory repository (review r2-lifecycle-1): the points are added, and a stay that left
/// through a zone transfer writes its destination with them, so the login there finds its zone; without an exit the
/// place stays.
#[tokio::test]
async fn memory_a_detached_stay_ends_at_its_exit() {
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let day = jiff::civil::date(2026, 11, 5);
    let period =
        ro_db::PointPeriod::new(day, day.first_of_month(), jiff::civil::date(2026, 12, 1)).unwrap();
    let earned = ro_db::PointDelta {
        battle_points: 30,
        ..ro_db::PointDelta::none(period)
    };
    characters
        .end_detached_stay(row.id, &earned, None)
        .await
        .unwrap();
    let kept = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(
        (kept.loyalty, kept.zone_id, kept.position),
        (row.loyalty + 30, row.zone_id, row.position)
    );
    let exit = ro_db::StayExit {
        zone_id: row.zone_id + 1,
        channel: Some(2),
        position: Some(glam::Vec3::new(100.0, 200.0, 300.0)),
    };
    assert_ne!(exit.zone_id, row.zone_id, "vacuum guard");
    characters
        .end_detached_stay(row.id, &ro_db::PointDelta::none(period), Some(&exit))
        .await
        .unwrap();
    let moved = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(
        (moved.loyalty, moved.zone_id, moved.channel),
        (row.loyalty + 30, exit.zone_id, Some(2))
    );
    assert_eq!(moved.position, glam::IVec3::new(100, 200, 300));
}

/// `hides_equipment_info` (Phase 8 Task 35, K258 (3)) in the memory repository, the twin of the Postgres
/// `the_equipment_setting_survives_a_new_login`: shown at first; a save with the setting writes it, one without
/// leaves it; the entry and the character list read it.
#[tokio::test]
async fn memory_equipment_setting_survives_a_new_login() {
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    assert!(!row.hides_equipment_info, "shown at first");
    let snap = CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::ZERO,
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
    for (saved, expected) in [
        (Some(true), true),
        (None, true),
        (Some(false), false),
        (None, false),
    ] {
        characters
            .save_snapshot(&CharacterSnapshot {
                hides_equipment_info: saved,
                ..snap.clone()
            })
            .await
            .unwrap();
        let entry = characters.load_entry(row.id).await.unwrap().unwrap();
        assert_eq!(entry.row.hides_equipment_info, expected, "after {saved:?}");
        let listed = characters.list(acc.id).await.unwrap();
        assert_eq!(
            listed[0].hides_equipment_info, expected,
            "listed after {saved:?}"
        );
    }
}

/// A change that makes a start grant invalid.
type GrantChange = Box<dyn Fn(&mut StartGrant)>;

/// A start grant with every value set: 2 items (inventory and equipment) and one shortcut.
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
                item_id: 389_020_000,
                container: 2,
                slot_number: 0,
                amount: 30,
                duration: 0,
                item_flag: 5,
                expiration_hours: None,
            },
            StartItem {
                serial: first_serial + 1,
                item_id: 120_050_001,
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
            magic_id: 101_001,
        }],
        // Not logged here; `memory_create_logs_the_start_gift` tests the log (P9-306).
        gift_reason: None,
    }
}

#[tokio::test]
async fn memory_create_logs_the_start_gift() {
    // P9-306 (K284): as the Postgres repository, one gold row and one row per item, with the
    // grant's reason (`ServerEconomyReason::NewCharacterGift` 1009), at the creation time.
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    // Vacuum guard: nothing logged before.
    assert!(characters.all_economy_log().is_empty());
    let mut quiet = new_character(ali.id, "Quiet", 1);
    quiet.start = grant(10);
    let quiet_row = characters.create(&quiet).await.unwrap();
    assert_eq!(quiet_row.gold, 1000);
    assert!(
        characters.all_economy_log().is_empty(),
        "a grant without a reason is not logged"
    );
    let mut new = new_character(ali.id, "Dabrin", 1);
    new.start = grant(20);
    new.start.gift_reason = Some(ReasonCode::new(1009).unwrap());
    let row = characters.create(&new).await.unwrap();
    let rows = characters.economy_log(row.id);
    let logged: Vec<_> = rows
        .iter()
        .map(|r| {
            (
                r.kind,
                r.reason,
                r.item_serial,
                r.item_id,
                r.amount,
                r.gold_delta,
                r.currency_delta,
                r.counterpart_kind,
                r.counterpart_id,
            )
        })
        .collect();
    assert_eq!(
        logged,
        [
            (2, 1009, None, None, None, Some(1000), None, None, None),
            (
                1,
                1009,
                Some(20),
                Some(389_020_000),
                Some(30),
                None,
                None,
                None,
                None
            ),
            (
                1,
                1009,
                Some(21),
                Some(120_050_001),
                Some(1),
                None,
                None,
                None,
                None
            ),
        ]
    );
    assert!(rows.iter().all(|r| r.occurred_at == row.created_at));
    assert_eq!(characters.all_economy_log().len(), 3);

    // A refused creation (a serial in use) logs nothing.
    let mut taken = new_character(ali.id, "Taken", 1);
    taken.start = grant(21);
    taken.start.gift_reason = Some(ReasonCode::new(1009).unwrap());
    assert!(matches!(
        characters.create(&taken).await,
        Err(CreateCharacterError::InvalidValue("item_serial"))
    ));
    assert_eq!(characters.all_economy_log().len(), 3);
}

#[tokio::test]
async fn memory_create_applies_the_start_grant_and_bank_money_only_once_per_account() {
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    let mut new = new_character(ali.id, "Dabrin", 1);
    new.start = grant(10);
    let first = characters.create(&new).await.unwrap();
    assert_eq!(
        (
            first.gold,
            first.loyalty,
            first.loyalty_monthly,
            first.action_points
        ),
        (1000, 20, 5, 3)
    );
    assert_eq!(characters.items(first.id), new.start.items);
    assert_eq!(characters.shortcuts(first.id), new.start.shortcuts);
    let bank = |name: &'static str| {
        let accounts = accounts.clone();
        async move {
            accounts
                .find_by_login(name)
                .await
                .unwrap()
                .unwrap()
                .bank_money
        }
    };
    assert_eq!(bank("Ali").await, 700, "first character ever: bank money");

    // A second character gets the character values and items, not the account values again (K101).
    let mut second = new_character(ali.id, "Second", 1);
    second.start = grant(20);
    let second_row = characters.create(&second).await.unwrap();
    assert_eq!(second_row.gold, 1000);
    assert_eq!(characters.items(second_row.id).len(), 2);
    assert_eq!(bank("Ali").await, 700);

    // Deleted characters count: deleting both and creating again grants no bank money.
    assert!(characters.delete(first.id));
    assert!(characters.delete(second_row.id));
    let mut third = new_character(ali.id, "Third", 1);
    third.start = grant(30);
    characters.create(&third).await.unwrap();
    assert_eq!(bank("Ali").await, 700);
}

#[tokio::test]
async fn memory_create_refuses_a_bad_start_grant_before_any_change() {
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    let cases: Vec<(&str, GrantChange)> = vec![
        ("gold", Box::new(|g| g.gold = -1)),
        ("bank_money", Box::new(|g| g.bank_money = -1)),
        ("container", Box::new(|g| g.items[0].container = 5)),
        ("slot_number", Box::new(|g| g.items[1].slot_number = 40)),
        (
            "slot_number",
            Box::new(|g| {
                g.items[1].container = g.items[0].container;
                g.items[1].slot_number = g.items[0].slot_number;
            }),
        ),
        (
            "item_serial",
            Box::new(|g| g.items[1].serial = g.items[0].serial),
        ),
        ("item_serial", Box::new(|g| g.items[0].serial = 0)),
        ("amount", Box::new(|g| g.items[0].amount = 0)),
        (
            "expiration_hours",
            Box::new(|g| g.items[0].expiration_hours = Some(0)),
        ),
        ("item_flag", Box::new(|g| g.items[0].item_flag = 2)),
        ("item_flag", Box::new(|g| g.items[0].item_flag = 18)),
        ("item_flag", Box::new(|g| g.items[0].item_flag = 19)),
        ("skillbar", Box::new(|g| g.shortcuts[0].bar = 8)),
    ];
    let mut refused = 0;
    for (field, change) in &cases {
        let mut new = new_character(ali.id, "Dabrin", 1);
        new.start = grant(10);
        change(&mut new.start);
        match characters.create(&new).await {
            Err(CreateCharacterError::InvalidValue(f)) => assert_eq!(f, *field),
            other => panic!("{field}: {other:?}"),
        }
        refused += 1;
    }
    assert_eq!(refused, cases.len(), "vacuum guard");
    // Nothing changed: no character, no nation, no bank money.
    let account = accounts.find_by_login("Ali").await.unwrap().unwrap();
    assert_eq!((account.nation, account.bank_money), (None, 0));
    assert!(characters.list(ali.id).await.unwrap().is_empty());

    // A serial that another character already holds is refused like the primary key refuses it.
    let mut new = new_character(ali.id, "Dabrin", 1);
    new.start = grant(10);
    characters.create(&new).await.unwrap();
    let mut other = new_character(ali.id, "Other", 1);
    other.start = grant(11);
    assert!(matches!(
        characters.create(&other).await,
        Err(CreateCharacterError::InvalidValue("item_serial"))
    ));
}

#[tokio::test]
async fn memory_entry_load_carries_the_account_bank_money() {
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    let mut new = new_character(ali.id, "Dabrin", 1);
    new.start = grant(10);
    let row = characters.create(&new).await.unwrap();

    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    assert_eq!(entry.bank_money, 700, "the first character's bank grant");
    assert_eq!(Some(entry.row), characters.load(row.id).await.unwrap());

    assert_eq!(
        characters
            .load_entry(ro_util::CharacterId(999))
            .await
            .unwrap(),
        None
    );
    assert!(characters.delete(row.id));
    assert_eq!(characters.load_entry(row.id).await.unwrap(), None);
}

#[tokio::test]
async fn memory_entry_load_carries_the_skill_bar_ordered_by_bar_and_slot() {
    // Parity with the Postgres load_entry (G-P1-33): the start shortcuts come back, ordered.
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    let mut new = new_character(ali.id, "Dabrin", 1);
    new.start = grant(10);
    new.start.shortcuts = vec![
        StartShortcut {
            bar: 7,
            slot: 9,
            magic_id: 3,
        },
        StartShortcut {
            bar: 0,
            slot: 4,
            magic_id: 2,
        },
        StartShortcut {
            bar: 0,
            slot: 1,
            magic_id: 1,
        },
    ];
    let row = characters.create(&new).await.unwrap();
    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    let got: Vec<(i16, i16, i32)> = entry
        .shortcuts
        .iter()
        .map(|s| (s.bar, s.slot, s.magic_id))
        .collect();
    assert_eq!(got, [(0, 1, 1), (0, 4, 2), (7, 9, 3)]);
}

/// The items a character holds as (serial, slot, amount), by serial.
async fn held_items(
    characters: &MemCharacterRepo,
    id: ro_util::CharacterId,
) -> Vec<(i64, i32, i32)> {
    let mut items: Vec<(i64, i32, i32)> = characters
        .load_entry(id)
        .await
        .unwrap()
        .unwrap()
        .items
        .iter()
        .map(|i| (i.serial, i.slot_number, i.amount))
        .collect();
    items.sort_unstable();
    items
}

/// The in-memory item repository follows the Postgres one (`tests/item_repo.rs`): conditional
/// writes, whole or not at all, the slot key checked once per transaction, the log rows kept.
#[tokio::test]
async fn memory_item_transactions_follow_the_rules_of_the_postgres_repository() {
    use ro_db::{
        EconomyLogEntry, GoldChange, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune,
        ItemTxnRecord, LogCounterpart, NewItemRow, Place, ReasonCode,
    };
    use std::num::{NonZeroI32, NonZeroI64};

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let other = accounts.create("Kaan", &hash()).await.unwrap();
    let other = characters
        .create(&new_character(other.id, "Other", 1))
        .await
        .unwrap();
    let at = |slot_number| Place {
        container: 2,
        slot_number,
    };
    let item = |serial, amount| NewItemRow {
        serial,
        item_id: 389_010_000,
        amount,
        duration: 0,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    };
    let txn = |character, ops, gold: Option<i64>, log| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character,
        ops,
        gold: gold.map(|delta| GoldChange {
            delta: NonZeroI64::new(delta).unwrap(),
            cap: 100,
        }),
        log,
        counterpart: Some(LogCounterpart {
            kind: 1,
            id: Some(77),
        }),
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
    let conflict = |result: Result<(), ItemRepoError>| {
        assert!(
            matches!(result, Err(ItemRepoError::Conflict(_))),
            "expected a conflict, got {result:?}"
        );
    };

    // Two items, a gold gain and its log rows in one transaction.
    let created = txn(
        row.id,
        vec![
            ItemOpRecord::Create {
                at: at(0),
                item: item(11, 40),
            },
            ItemOpRecord::Create {
                at: at(1),
                item: item(12, 5),
            },
        ],
        Some(60),
        vec![
            EconomyLogEntry::Item {
                serial: 11,
                item_id: 389_010_000,
                amount: NonZeroI32::new(40).unwrap(),
                reason: ReasonCode::new(2).unwrap(),
            },
            EconomyLogEntry::Gold {
                delta: NonZeroI64::new(60).unwrap(),
                reason: ReasonCode::new(6).unwrap(),
            },
        ],
    );
    characters.apply_txn(&created).await.unwrap();
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 0, 40), (12, 1, 5)]
    );
    assert_eq!(characters.load(row.id).await.unwrap().unwrap().gold, 60);
    let log = characters.economy_log(row.id);
    assert_eq!(log.len(), 2);
    assert_eq!(
        (log[0].kind, log[0].amount, log[0].gold_delta),
        (1, Some(40), None)
    );
    assert_eq!(
        (log[1].kind, log[1].amount, log[1].gold_delta),
        (2, None, Some(60))
    );
    assert_eq!(
        (log[1].counterpart_kind, log[1].counterpart_id),
        (Some(1), Some(77))
    );

    // A swap, then the same swap again is stale.
    let swap = txn(
        row.id,
        vec![ItemOpRecord::Swap {
            a: (at(0), 11),
            b: (at(1), 12),
        }],
        None,
        Vec::new(),
    );
    characters.apply_txn(&swap).await.unwrap();
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 1, 40), (12, 0, 5)]
    );
    conflict(characters.apply_txn(&swap).await);

    // Refusals change nothing: a taken serial (also another character's), an occupied slot, a
    // decrement below zero, gold beyond the cap or below zero, another owner's item.
    let taken = characters
        .apply_txn(&txn(
            other.id,
            vec![ItemOpRecord::Create {
                at: at(5),
                item: item(11, 1),
            }],
            None,
            Vec::new(),
        ))
        .await;
    assert!(matches!(taken, Err(ItemRepoError::SerialTaken(11))));
    for (character, ops, gold) in [
        (
            row.id,
            vec![ItemOpRecord::Create {
                at: at(0),
                item: item(13, 1),
            }],
            None,
        ),
        (
            row.id,
            vec![ItemOpRecord::Decrement {
                at: at(0),
                serial: 12,
                by: 6,
            }],
            None,
        ),
        (
            row.id,
            vec![ItemOpRecord::Decrement {
                at: at(0),
                serial: 12,
                by: 1,
            }],
            Some(41),
        ),
        (row.id, Vec::new(), Some(-61)),
        (
            other.id,
            vec![ItemOpRecord::Delete {
                at: at(0),
                serial: 12,
                amount: 5,
            }],
            None,
        ),
    ] {
        conflict(
            characters
                .apply_txn(&txn(character, ops, gold, Vec::new()))
                .await,
        );
    }
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 1, 40), (12, 0, 5)]
    );
    assert_eq!(characters.load(row.id).await.unwrap().unwrap().gold, 60);
    assert_eq!(characters.economy_log(row.id).len(), 2);

    // A decrement takes pieces and removes the stack it empties.
    let take = |by| {
        txn(
            row.id,
            vec![ItemOpRecord::Decrement {
                at: at(0),
                serial: 12,
                by,
            }],
            None,
            Vec::new(),
        )
    };
    characters.apply_txn(&take(2)).await.unwrap();
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 1, 40), (12, 0, 3)]
    );
    characters.apply_txn(&take(3)).await.unwrap();
    assert_eq!(held_items(&characters, row.id).await, [(11, 1, 40)]);
}

/// Task 15 fix round 1, as in Postgres (`tests/item_repo.rs`): a delete names the pieces it
/// expects (review I3), and the carry cap holds back a gain only, so a balance stored above it can
/// still pay (review M2).
#[tokio::test]
async fn memory_deletes_name_their_amount_and_only_a_gain_is_held_to_the_cap() {
    use ro_db::{
        GoldChange, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemTxnRecord, NewItemRow,
        Place,
    };
    use std::num::NonZeroI64;

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let mut new = new_character(acc.id, "Dabrin", 1);
    new.start = StartGrant {
        gold: 3_000,
        ..StartGrant::default()
    };
    let row = characters.create(&new).await.unwrap();
    let at = Place {
        container: 2,
        slot_number: 0,
    };
    let txn = |ops, gold: Option<i64>| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops,
        gold: gold.map(|delta| GoldChange {
            delta: NonZeroI64::new(delta).unwrap(),
            cap: 2_000,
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
    characters
        .apply_txn(&txn(
            vec![ItemOpRecord::Create {
                at,
                item: NewItemRow {
                    serial: 11,
                    item_id: 389_010_000,
                    amount: 40,
                    duration: 0,
                    remaining_rental_time: 0,
                    expires_at: None,
                    item_flag: 0,
                    is_test_shop_item: false,
                    runes: [ItemRune::default(); 4],
                },
            }],
            None,
        ))
        .await
        .unwrap();
    let delete = |amount| {
        txn(
            vec![ItemOpRecord::Delete {
                at,
                serial: 11,
                amount,
            }],
            None,
        )
    };
    let stale = characters.apply_txn(&delete(30)).await;
    assert!(
        matches!(
            stale,
            Err(ItemRepoError::Conflict(
                "the item is not at the expected place or holds another amount"
            ))
        ),
        "{stale:?}"
    );
    assert_eq!(held_items(&characters, row.id).await, [(11, 0, 40)]);
    characters.apply_txn(&delete(40)).await.unwrap();
    assert!(held_items(&characters, row.id).await.is_empty());

    // 3,000 stored, the cap is 2,000: a payment passes, a gain does not.
    characters
        .apply_txn(&txn(Vec::new(), Some(-100)))
        .await
        .unwrap();
    assert_eq!(characters.load(row.id).await.unwrap().unwrap().gold, 2_900);
    let gain = characters.apply_txn(&txn(Vec::new(), Some(1))).await;
    assert!(
        matches!(
            gain,
            Err(ItemRepoError::Conflict(
                "the gold balance would fall below 0 or a gain pass the carry cap"
            ))
        ),
        "{gain:?}"
    );
    let below = characters.apply_txn(&txn(Vec::new(), Some(-2_901))).await;
    assert!(
        matches!(
            below,
            Err(ItemRepoError::Conflict(
                "the gold balance would fall below 0 or a gain pass the carry cap"
            ))
        ),
        "{below:?}"
    );
    assert_eq!(characters.load(row.id).await.unwrap().unwrap().gold, 2_900);
}

/// The fault injection of the anti-dupe proof suite (Phase 3 Task 33; spec 11.4, K145): a refusal
/// writes nothing and answers a conflict; a lost answer commits and answers that the outcome is
/// unknown. Each fault is taken by one transaction, oldest first; a transaction without a queued
/// fault runs as before. The read helpers show the stored items, gold and every log row.
#[tokio::test]
async fn memory_injected_faults_refuse_or_lose_the_answer_of_one_transaction() {
    use ro_db::{
        EconomyLogEntry, GoldChange, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune,
        ItemTxnRecord, NewItemRow, Place, ReasonCode, TxnFault,
    };
    use std::num::{NonZeroI32, NonZeroI64};

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let mut new = new_character(acc.id, "Dabrin", 1);
    new.start = StartGrant {
        gold: 500,
        ..StartGrant::default()
    };
    let row = characters.create(&new).await.unwrap();
    let create = |serial: i64, slot_number: i32| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: vec![ItemOpRecord::Create {
            at: Place {
                container: 2,
                slot_number,
            },
            item: NewItemRow {
                serial,
                item_id: 389_010_000,
                amount: 5,
                duration: 0,
                remaining_rental_time: 0,
                expires_at: None,
                item_flag: 0,
                is_test_shop_item: false,
                runes: [ItemRune::default(); 4],
            },
        }],
        gold: Some(GoldChange {
            delta: NonZeroI64::new(-100).unwrap(),
            cap: 2_100_000_000,
        }),
        log: vec![
            EconomyLogEntry::Item {
                serial,
                item_id: 389_010_000,
                amount: NonZeroI32::new(5).unwrap(),
                reason: ReasonCode::new(2).unwrap(),
            },
            EconomyLogEntry::Gold {
                delta: NonZeroI64::new(-100).unwrap(),
                reason: ReasonCode::new(5).unwrap(),
            },
        ],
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

    characters.inject_txn_fault(TxnFault::Refuse);
    characters.inject_txn_fault(TxnFault::LoseAnswer);
    // The refusal: nothing is written, the answer is a conflict.
    let refused = characters.apply_txn(&create(11, 0)).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert!(characters.held_items(row.id).is_empty());
    assert_eq!(characters.gold(row.id), Some(500));
    assert!(characters.all_economy_log().is_empty());
    // The lost answer: the transaction is written whole, the answer says the outcome is unknown.
    let lost = characters.apply_txn(&create(12, 1)).await;
    assert!(
        matches!(lost, Err(ItemRepoError::OutcomeUnknown(_))),
        "{lost:?}"
    );
    assert_eq!(
        characters
            .held_items(row.id)
            .iter()
            .map(|i| (i.serial, i.slot_number, i.amount))
            .collect::<Vec<_>>(),
        [(12, 1, 5)]
    );
    assert_eq!(characters.gold(row.id), Some(400));
    assert_eq!(characters.all_economy_log().len(), 2);
    // No fault is left: the next transaction runs as before.
    characters.apply_txn(&create(13, 2)).await.unwrap();
    assert_eq!(characters.gold(row.id), Some(300));
    assert_eq!(characters.held_items(row.id).len(), 2);
    assert_eq!(
        characters.all_held(),
        vec![(row.id, characters.held_items(row.id))]
    );
    assert_eq!(characters.all_economy_log().len(), 4);
    assert_eq!(characters.gold(ro_util::CharacterId(999)), None);
}

/// K173 (1): the pieces used in memory reach the in-memory database like the Postgres one
/// (`tests/item_repo.rs`): a transaction writes the decrements it carries before its own ops and
/// is refused whole when one does not fit; a save takes its decrements from the character's own
/// stacks at their places, removes an emptied stack, and skips a decrement that does not fit.
#[tokio::test]
async fn memory_carried_and_saved_decrements_follow_the_postgres_repository() {
    use ro_db::{
        ItemDecrement, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemTxnRecord, NewItemRow,
        Place,
    };

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let other_acc = accounts.create("Kaan", &hash()).await.unwrap();
    let other = characters
        .create(&new_character(other_acc.id, "Other", 1))
        .await
        .unwrap();
    let at = |slot_number| Place {
        container: 2,
        slot_number,
    };
    let create = |serial: i64, slot: i32, amount: i32| ItemOpRecord::Create {
        at: at(slot),
        item: NewItemRow {
            serial,
            item_id: 389_010_000,
            amount,
            duration: 0,
            remaining_rental_time: 0,
            expires_at: None,
            item_flag: 0,
            is_test_shop_item: false,
            runes: [ItemRune::default(); 4],
        },
    };
    let txn = |character, carried, ops| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        character,
        carried,
        ops,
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
    let take = |serial, slot, by| ItemDecrement {
        at: at(slot),
        serial,
        by,
    };
    characters
        .apply_txn(&txn(
            row.id,
            Vec::new(),
            vec![create(11, 0, 40), create(12, 1, 5), create(13, 2, 3)],
        ))
        .await
        .unwrap();
    characters
        .apply_txn(&txn(other.id, Vec::new(), vec![create(21, 0, 9)]))
        .await
        .unwrap();

    // Carried first: the sale's condition (30 pieces) meets the stack as memory holds it, an
    // emptied stack's slot takes a new item in the same transaction.
    characters
        .apply_txn(&txn(
            row.id,
            vec![take(11, 0, 10), take(13, 2, 3)],
            vec![
                ItemOpRecord::SetAmount {
                    at: at(0),
                    serial: 11,
                    from: 30,
                    to: 25,
                },
                create(14, 2, 1),
            ],
        ))
        .await
        .unwrap();
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 0, 25), (12, 1, 5), (14, 2, 1)]
    );
    // A carried decrement that does not fit refuses the whole transaction.
    let refused = characters
        .apply_txn(&txn(
            row.id,
            vec![take(12, 1, 2), take(11, 0, 26)],
            Vec::new(),
        ))
        .await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 0, 25), (12, 1, 5), (14, 2, 1)],
        "nothing of a refused transaction"
    );

    // The save: its own stacks at their places; a misfit (another character's item, a wrong
    // place, too many pieces, a serial nobody holds) is skipped, the save itself is written.
    let snapshot = CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(5.5, 6.5, 7.5),
        rotation_yaw: 0.0,
        level: 1,
        experience: 0,
        writes_level_and_experience: true,
        health: 10,
        mana: 11,
        appearance: appearance(),
        game_total_seconds: 4_242,
        logged_out_at: None,
        shortcuts: None,
        progress: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        settled_rewards: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: vec![
            take(11, 0, 5),
            take(12, 1, 5),
            take(21, 0, 1),
            take(14, 0, 1),
            take(14, 2, 2),
            take(999, 3, 1),
        ],
        points: None,
        quests: ro_db::QuestSave::default(),
    };
    characters.save_snapshot(&snapshot).await.unwrap();
    assert_eq!(
        characters
            .load(row.id)
            .await
            .unwrap()
            .unwrap()
            .game_total_seconds,
        4_242,
        "vacuum guard: the save was written"
    );
    assert_eq!(
        held_items(&characters, row.id).await,
        [(11, 0, 20), (14, 2, 1)],
        "its own stacks: taken, the emptied one removed; the misfits skipped"
    );
    assert_eq!(held_items(&characters, other.id).await, [(21, 0, 9)]);
}

/// An upgrade (Phase 4 Task 11b) in memory follows the Postgres repository: the number, the duration and
/// the flag change where the single item is the expected one; anything else is a conflict that changes
/// nothing.
#[tokio::test]
async fn memory_become_follows_the_postgres_repository() {
    use ro_db::{
        ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemTxnRecord, NewItemRow, Place,
    };

    const SWORD: i32 = 120_010_041;
    const BETTER: i32 = 120_010_042;

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let at = |slot_number| Place {
        container: 2,
        slot_number,
    };
    let txn = |ops| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops,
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
    let mut runes = [ItemRune::default(); 4];
    runes[1].value = 7;
    let create = |serial, slot, amount| ItemOpRecord::Create {
        at: at(slot),
        item: NewItemRow {
            serial,
            item_id: SWORD,
            amount,
            duration: 5,
            remaining_rental_time: 60,
            expires_at: None,
            item_flag: 13,
            is_test_shop_item: true,
            runes,
        },
    };
    characters
        .apply_txn(&txn(vec![create(41, 3, 1), create(42, 5, 2)]))
        .await
        .unwrap();
    let before = characters.held_items(row.id);
    assert_eq!(before.len(), 2, "vacuum guard");
    let become_better = |serial, slot, from| {
        txn(vec![ItemOpRecord::Become {
            at: at(slot),
            serial,
            from,
            to: BETTER,
            duration: 900,
            flag: 12,
        }])
    };
    // Another number, another slot, a stack.
    for stale in [
        become_better(41, 3, BETTER),
        become_better(41, 4, SWORD),
        become_better(42, 5, SWORD),
    ] {
        let result = characters.apply_txn(&stale).await;
        assert!(
            matches!(result, Err(ItemRepoError::Conflict(_))),
            "{result:?}"
        );
        assert_eq!(characters.held_items(row.id), before);
    }
    characters
        .apply_txn(&become_better(41, 3, SWORD))
        .await
        .unwrap();
    let mut expected = before;
    let upgraded = expected.iter_mut().find(|i| i.serial == 41).unwrap();
    upgraded.item_id = BETTER;
    upgraded.duration = 900;
    upgraded.item_flag = 12;
    assert_eq!(characters.held_items(row.id), expected);
}

/// Phase 4 Task 27: an awakening and the saved rune flags in memory follow the Postgres repository
/// (`tests/item_repo.rs`): the awakening only from the stored level and with points that cover it, the
/// flags only on the character's own items.
#[tokio::test]
async fn memory_awakening_and_rune_flags_follow_the_postgres_repository() {
    use ro_db::{
        AwakeChange, ItemOpRecord, ItemRepo, ItemRepoError, ItemRune, ItemRuneFlags, ItemTxnRecord,
        NewItemRow, Place,
    };

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&NewCharacter {
            start: StartGrant {
                action_points: 300,
                ..StartGrant::default()
            },
            ..new_character(acc.id, "Dabrin", 1)
        })
        .await
        .unwrap();
    let txn = |awake, ops| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake,
        animal: None,
        helper: None,
        character: row.id,
        carried: Vec::new(),
        ops,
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
    let awakening = |from, action_points| {
        Some(AwakeChange {
            from,
            to: from + 1,
            experience: 7,
            action_points,
        })
    };
    let stored = || async {
        let r = characters.load(row.id).await.unwrap().unwrap();
        (r.awake_level, r.experience, r.action_points)
    };
    assert_eq!(stored().await, (0, 0, 300), "vacuum guard");
    characters
        .apply_txn(&txn(awakening(0, 250), Vec::new()))
        .await
        .unwrap();
    assert_eq!(stored().await, (1, 7, 50));
    for (what, from, points) in [("a stale level", 0, 1), ("points short", 1, 51)] {
        let refused = characters
            .apply_txn(&txn(awakening(from, points), Vec::new()))
            .await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{what}: {refused:?}"
        );
        assert_eq!(stored().await, (1, 7, 50), "{what}: nothing written");
    }

    // The rune flags of a save.
    characters
        .apply_txn(&txn(
            None,
            vec![ItemOpRecord::Create {
                at: Place {
                    container: 2,
                    slot_number: 0,
                },
                item: NewItemRow {
                    serial: 31,
                    item_id: 120_050_000,
                    amount: 1,
                    duration: 0,
                    remaining_rental_time: 0,
                    expires_at: None,
                    item_flag: 0,
                    is_test_shop_item: false,
                    runes: [ItemRune::default(); 4],
                },
            }],
        ))
        .await
        .unwrap();
    let snapshot = CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(5.5, 6.5, 7.5),
        rotation_yaw: 0.0,
        level: 1,
        experience: 7,
        writes_level_and_experience: true,
        health: 10,
        mana: 11,
        appearance: appearance(),
        game_total_seconds: 4_242,
        logged_out_at: None,
        shortcuts: None,
        progress: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: vec![
            ItemRuneFlags {
                serial: 31,
                flags: [2, 0, 1, 2],
            },
            ItemRuneFlags {
                serial: 999,
                flags: [2, 2, 2, 2],
            },
        ],
        item_decrements: Vec::new(),
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    };
    characters.save_snapshot(&snapshot).await.unwrap();
    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    let flags: Vec<[i16; 4]> = entry
        .items
        .iter()
        .map(|item| item.runes.map(|rune| rune.flag))
        .collect();
    assert_eq!(flags, [[2, 0, 1, 2]]);
}

/// Phase 4 Task 27 review C1, as `tests/item_repo.rs`: a save built before an awakening leaves the
/// awakening's level and experience in the memory repository too.
#[tokio::test]
async fn memory_save_built_before_an_awakening_leaves_its_level_and_experience() {
    use ro_db::{AwakeChange, CharacterProgress, ItemRepo, ItemTxnRecord};

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let save = |awake_level, experience| CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(5.5, 6.5, 7.5),
        rotation_yaw: 0.0,
        level: 1,
        experience,
        writes_level_and_experience: true,
        health: 10,
        mana: 11,
        appearance: appearance(),
        game_total_seconds: 4_242,
        logged_out_at: None,
        shortcuts: None,
        progress: Some(CharacterProgress {
            strength: 100,
            stamina: 60,
            dexterity: 60,
            intelligence: 40,
            charisma: 40,
            stat_points: 0,
            skill_points: [0; 11],
            awake_level,
            class: row.class,
        }),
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
    let stored = || async {
        let r = characters.load(row.id).await.unwrap().unwrap();
        (r.awake_level, r.experience)
    };
    characters.save_snapshot(&save(0, 1_007)).await.unwrap();
    assert_eq!(stored().await, (0, 1_007), "vacuum guard: the save writes");
    characters
        .apply_txn(&ItemTxnRecord {
            bank_gold: None,
            seal_password: None,
            service: None,
            awake: Some(AwakeChange {
                from: 0,
                to: 1,
                experience: 7,
                action_points: 0,
            }),
            animal: None,
            helper: None,
            character: row.id,
            carried: Vec::new(),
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
        })
        .await
        .unwrap();
    characters.save_snapshot(&save(0, 1_007)).await.unwrap();
    assert_eq!(
        stored().await,
        (1, 7),
        "the stale save leaves the awakening"
    );
    characters.save_snapshot(&save(1, 50)).await.unwrap();
    assert_eq!(
        stored().await,
        (1, 50),
        "a save of the new level writes its counter"
    );
}

/// Phase 4 Task 34: the character services in memory follow the Postgres repository
/// (`tests/identity_change.rs`): with the payment or not at all.
#[tokio::test]
async fn memory_services_follow_the_postgres_repository() {
    use ro_db::{
        AccountPremium, AccountPremiumSave, GoldChange, IdentityChange, ItemRepo, ItemRepoError,
        ItemTxnRecord, RaceMapping, ServiceChange, StoredIdentity,
    };

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let other = characters
        .create(&new_character(acc.id, "Mirel", 1))
        .await
        .unwrap();
    let record = |delta, service| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(service)),
        awake: None,
        animal: None,
        character: row.id,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: std::num::NonZeroI64::new(delta).map(|delta| GoldChange { delta, cap: 1000 }),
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
    let name = |from: &str, to: &str| ServiceChange::Name {
        from: from.to_owned(),
        to: to.to_owned(),
    };
    let from = StoredIdentity {
        nation: row.nation,
        race: row.race,
        class: row.class,
    };
    let to_nation = |races| ServiceChange::Identity {
        from,
        change: IdentityChange::Nation {
            account: acc.id,
            nation: 2,
            races,
            trees: Vec::new(),
        },
    };
    let gold = characters.gold(row.id).unwrap();
    let taken = characters
        .apply_txn(&record(1, name("Dabrin", "MIREL")))
        .await;
    assert!(matches!(taken, Err(ItemRepoError::NameTaken)), "{taken:?}");
    for (what, service) in [
        ("a stale name", name("Other", "Newname")),
        (
            "a stale identity",
            ServiceChange::Identity {
                from: StoredIdentity {
                    class: from.class + 1,
                    ..from
                },
                change: IdentityChange::Character {
                    character: row.id,
                    race: 15,
                    class: 106,
                    points: None,
                },
            },
        ),
        ("no counterpart", to_nation(Vec::new())),
    ] {
        let refused = characters.apply_txn(&record(1, service)).await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{what}: {refused:?}"
        );
    }
    let broke = characters
        .apply_txn(&record(-gold - 1, name("Dabrin", "Newname")))
        .await;
    assert!(broke.is_err(), "a payment that fails");
    assert_eq!(characters.gold(row.id), Some(gold));
    assert_eq!(characters.load(row.id).await.unwrap().unwrap(), row);

    characters
        .apply_txn(&record(1, name("Dabrin", "Newname")))
        .await
        .unwrap();
    let mapping = RaceMapping {
        from: row.race,
        race: 10,
        class: 206,
    };
    characters
        .apply_txn(&record(1, to_nation(vec![mapping])))
        .await
        .unwrap();
    let stored = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(
        (&*stored.name, stored.nation, stored.race, stored.class),
        ("Newname", 2, 10, 206)
    );
    assert_eq!(stored.gold, gold + 2);
    let stored = characters.load(other.id).await.unwrap().unwrap();
    assert_eq!((stored.nation, stored.race), (2, 10), "the whole account");
    let premium = AccountPremium {
        premium_type: 1,
        active_server: 0,
        expires_at: jiff::Timestamp::from_second(1_900_000_000).unwrap(),
        is_active: true,
    };
    let save = AccountPremiumSave {
        rows: vec![premium],
        removed: Vec::new(),
    };
    characters
        .apply_txn(&record(0, ServiceChange::Premium(save)))
        .await
        .unwrap();
    assert_eq!(characters.premiums(acc.id), [premium]);
    // Battle points only for a character without any (K220 (1)).
    let points = || async { characters.load(row.id).await.unwrap().unwrap().loyalty };
    assert_eq!(points().await, 0, "vacuum guard");
    let purchase = || record(-1, ServiceChange::BattlePoints(100));
    let gold = characters.gold(row.id).unwrap();
    characters.apply_txn(&purchase()).await.unwrap();
    let twice = characters.apply_txn(&purchase()).await;
    assert!(
        matches!(twice, Err(ItemRepoError::Conflict(_))),
        "{twice:?}"
    );
    assert_eq!(points().await, 100);
    assert_eq!(characters.gold(row.id), Some(gold - 1), "paid once");
}

/// K252 (2), as in Postgres (`tests/identity_change.rs`): an unfinished quest of another character of the
/// account refuses the nation change with its payment.
#[tokio::test]
async fn memory_nation_change_waits_for_the_quests_of_the_other_characters() {
    use ro_db::{
        GoldChange, IdentityChange, ItemRepo, ItemRepoError, ItemTxnRecord, OwedPoints, QuestRow,
        RaceMapping, ServiceChange, StoredIdentity,
    };
    let (accounts, characters) = repos();
    let ali = accounts.create("Ali", &hash()).await.unwrap();
    let kaan = accounts.create("Kaan", &hash()).await.unwrap();
    let mut rows = Vec::new();
    for (account, name) in [(ali.id, "Dabrin"), (ali.id, "Mirel"), (kaan.id, "Stranger")] {
        let new = new_character(account, name, 1);
        rows.push(characters.create(&new).await.unwrap());
    }
    let [own, other, stranger] = rows.as_slice() else {
        panic!("three characters");
    };
    let at = |second: i64| jiff::Timestamp::from_second(1_800_000_000 + second).unwrap();
    let change = ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Identity {
            from: StoredIdentity {
                nation: own.nation,
                race: own.race,
                class: own.class,
            },
            change: IdentityChange::Nation {
                account: ali.id,
                nation: 2,
                races: vec![RaceMapping {
                    from: own.race,
                    race: 10,
                    class: 206,
                }],
                trees: Vec::new(),
            },
        })),
        awake: None,
        animal: None,
        character: own.id,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: std::num::NonZeroI64::new(1).map(|delta| GoldChange { delta, cap: 1000 }),
        log: Vec::new(),
        counterpart: None,
        occurred_at: at(0),
        shop_order: None,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
        reward: None,
        sign_in: None,
        bingo: None,
    };
    let open = QuestRow {
        quest: ro_util::QuestId(1),
        hash: ro_util::QuestHash(1),
        completed: false,
        tasks: [0; 5],
        accepted_at: at(-60),
        completed_at: None,
        count: 0,
        repeatable_at: None,
        expires_at: None,
        owed: OwedPoints::default(),
    };
    characters.set_quest(stranger.id, open.clone());
    let gold = characters.gold(own.id);
    let running = QuestRow {
        expires_at: Some(at(1)),
        ..open.clone()
    };
    for quest in [open.clone(), running] {
        characters.set_quest(other.id, quest);
        let refused = characters.apply_txn(&change).await;
        assert!(
            matches!(refused, Err(ItemRepoError::AccountQuests)),
            "{refused:?}"
        );
        assert_eq!(characters.gold(own.id), gold, "nothing is paid");
        for row in [own, other] {
            let stored = characters.load(row.id).await.unwrap().unwrap();
            assert_eq!(stored.nation, row.nation);
        }
    }
    // Its time is over: it ends at the next entry of that character, whatever happens.
    let over = QuestRow {
        expires_at: Some(at(0)),
        ..open
    };
    characters.set_quest(other.id, over);
    characters.apply_txn(&change).await.unwrap();
    let stored = characters.load(other.id).await.unwrap().unwrap();
    assert_eq!(stored.nation, 2, "the whole account");
}

/// Phase 4 Task 20: the skill bars follow a change of the class as in Postgres
/// (`tests/identity_change.rs`).
#[tokio::test]
async fn memory_skill_bars_follow_a_change_of_the_class() {
    use ro_db::{IdentityChange, RaceMapping, ResetPoints, SkillTreeMapping, StartShortcut};
    let (accounts, characters) = repos();
    let acc = accounts.create("Bars", &hash()).await.unwrap();
    let mut new = new_character(acc.id, "Dabrin", 1);
    new.start.shortcuts = vec![StartShortcut {
        bar: 0,
        slot: 0,
        magic_id: 106_001,
    }];
    let row = characters.create(&new).await.unwrap();
    let bar = || -> Vec<i32> {
        let slots = characters.shortcuts(row.id);
        slots.iter().map(|slot| slot.magic_id).collect()
    };
    let to = |nation, from, race, class, trees| IdentityChange::Nation {
        account: acc.id,
        nation,
        races: vec![RaceMapping { from, race, class }],
        trees,
    };
    let tree = SkillTreeMapping {
        class: row.class,
        skills: vec![(106_001, 206_001)],
    };
    characters
        .change_identity(&to(2, row.race, 10, 206, vec![tree]))
        .await
        .unwrap();
    assert_eq!(bar(), [206_001]);
    let points = ResetPoints {
        stats: [50, 40, 50, 80, 70],
        stat_points: 10,
        skill_points: 3,
    };
    characters
        .change_identity(&IdentityChange::Character {
            character: row.id,
            race: 5,
            class: 210,
            points: Some(Box::new(points)),
        })
        .await
        .unwrap();
    assert_eq!(bar(), [0_i32; 0]);
    let now = characters.load(row.id).await.unwrap().unwrap();
    assert_eq!(
        (now.strength, now.stat_points, now.skill_points[0]),
        (50, 10, 3)
    );
}

/// Phase 4 Task 33 (K211), as `tests/item_repo.rs`: the time of the player helper, bought by the item
/// transaction and used by the save, in the memory repository too.
#[tokio::test]
async fn memory_helper_time_is_bought_by_the_item_transaction_and_used_by_the_save() {
    use ro_db::ItemTxnRecord;
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let save = CharacterSnapshot {
        id: row.id,
        zone_id: 2000,
        channel: None,
        position: Vec3::new(5.5, 6.5, 7.5),
        rotation_yaw: 0.0,
        level: 1,
        experience: 7,
        writes_level_and_experience: true,
        health: 10,
        mana: 11,
        appearance: appearance(),
        game_total_seconds: 4_242,
        logged_out_at: None,
        shortcuts: None,
        progress: None,
        saved_skills: None,
        item_durations: Vec::new(),
        item_rune_flags: Vec::new(),
        item_decrements: Vec::new(),
        premiums: None,
        auto_loot: None,
        hides_equipment_info: None,
        settled_rewards: Vec::new(),
        professions: None,
        helper: None,
        points: None,
        quests: ro_db::QuestSave::default(),
    };
    let txn = ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character: row.id,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        sign_in: None,
        bingo: None,
        reward: None,
        occurred_at: jiff::Timestamp::UNIX_EPOCH,
        skill_unlock: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    helper_time::steps(&characters, &characters, save, txn).await;
}

/// K319: the items kept for a buy-back ([`recoverable_item::steps`]) in memory, a claim delivered into the My
/// Orders box of the market repository (F 31073), as on Postgres.
#[tokio::test]
async fn memory_kept_item_is_listed_by_its_source_and_claimed_once() {
    use ro_db::ItemTxnRecord;
    let (accounts, characters) = repos();
    let characters = Arc::new(characters);
    let market = ro_db::MemMarketRepo::new(Arc::clone(&characters));
    let account = accounts.create("Ali", &hash()).await.unwrap();
    let me = characters
        .create(&new_character(account.id, "Dabrin", 1))
        .await
        .unwrap();
    let other = characters
        .create(&new_character(account.id, "Velkar", 1))
        .await
        .unwrap();
    let txn = |character| ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
        skill_unlock: None,
        quest: None,
        occurred_at: jiff::Timestamp::UNIX_EPOCH,
    };
    recoverable_item::steps(
        characters.as_ref(),
        &market,
        txn(me.id),
        txn(other.id),
        120_010_041,
        389_010_000,
    )
    .await;
}

/// Phase 7 Task 29 (K309 (1)), as `tests/item_repo.rs`: the bingo card in the memory repository too.
#[tokio::test]
async fn memory_a_bingo_step_and_its_items_are_one_transaction() {
    use ro_db::ItemTxnRecord;
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let other = characters
        .create(&new_character(acc.id, "Other", 1))
        .await
        .unwrap();
    let txn = |character| ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        sign_in: None,
        bingo: None,
        occurred_at: jiff::Timestamp::UNIX_EPOCH,
        skill_unlock: None,
        quest: None,
        reward: None,
        recovery: None,
        broken_pool: None,
    };
    bingo_card::steps(&characters, &characters, txn(row.id), txn(other.id)).await;
}

/// Phase 7 Task 27 (K217), as `tests/item_repo.rs`: the daily sign-in in the memory repository too.
#[tokio::test]
async fn memory_a_sign_in_gift_and_its_place_are_one_transaction() {
    use ro_db::{ItemRepo, ItemTxnRecord};
    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let row = characters
        .create(&new_character(acc.id, "Dabrin", 1))
        .await
        .unwrap();
    let txn = |character| ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        sign_in: None,
        bingo: None,
        occurred_at: jiff::Timestamp::UNIX_EPOCH,
        skill_unlock: None,
        quest: None,
        reward: None,
        recovery: None,
        broken_pool: None,
    };
    sign_in_place::steps(&characters, &characters, txn(row.id), 7).await;
    let other = characters
        .create(&new_character(acc.id, "Other", 1))
        .await
        .unwrap();
    sign_in_place::one_place_for_the_account(
        &characters,
        &characters,
        txn(row.id),
        txn(other.id),
        7,
    )
    .await;
    let places = characters.sign_ins(acc.id);
    assert_eq!(places[0].claimed_count, 6, "vacuum guard");
    // A deleted character takes no gift.
    let gone = characters
        .create(&new_character(acc.id, "Gone", 1))
        .await
        .unwrap();
    assert!(characters.delete(gone.id));
    let gift = sign_in_place::gift(&txn(gone.id), 7, 9_950, sign_in_place::claim(6, 200));
    assert!(characters.apply_txn(&gift).await.is_err());
    assert_eq!(characters.sign_ins(acc.id), places);
}

/// K412 (3): the New Year pool of broken items ([`event_broken_item::steps`]) in memory, as on Postgres.
#[tokio::test]
async fn memory_a_broken_item_goes_into_the_pool_and_is_drawn_once() {
    use ro_db::{EventRunId, ItemTxnRecord};
    let (accounts, characters) = repos();
    let account = accounts.create("Ali", &hash()).await.unwrap();
    let me = characters
        .create(&new_character(account.id, "Dabrin", 1))
        .await
        .unwrap();
    let other = characters
        .create(&new_character(account.id, "Velkar", 1))
        .await
        .unwrap();
    let txn = |character| ItemTxnRecord {
        service: None,
        bank_gold: None,
        seal_password: None,
        awake: None,
        animal: None,
        helper: None,
        character,
        carried: Vec::new(),
        ops: Vec::new(),
        gold: None,
        log: Vec::new(),
        counterpart: None,
        shop_order: None,
        recovery: None,
        broken_pool: None,
        sign_in: None,
        bingo: None,
        reward: None,
        skill_unlock: None,
        quest: None,
        occurred_at: jiff::Timestamp::UNIX_EPOCH,
    };
    event_broken_item::steps(
        &characters,
        txn(me.id),
        txn(other.id),
        EventRunId(7),
        EventRunId(8),
        120_010_047,
        120_010_041,
    )
    .await;
    let rows = characters.broken_items();
    assert_eq!(rows.len(), 2, "vacuum guard: the two pooled rows");
    assert_eq!(
        rows.iter().map(|row| row.character).collect::<Vec<_>>(),
        [me.id, other.id],
        "who broke each"
    );
    assert_eq!(
        rows.iter()
            .map(|row| row.drawn.map(|(_, by)| by))
            .collect::<Vec<_>>(),
        [Some(other.id), Some(me.id)],
        "who drew each, once"
    );
}

/// K411 (12): a paid nation change in memory puts the account's characters on a map of the old nation at the exit, as
/// Postgres does (`tests/identity_change.rs`); its other characters and another account's stay.
#[tokio::test]
async fn a_memory_nation_change_moves_the_account_off_the_old_nations_maps() {
    use ro_db::{
        IdentityChange, ItemRepo, ItemRepoError, ItemTxnRecord, NationMapExit, RaceMapping,
        ServiceChange, StoredIdentity,
    };

    async fn place(characters: &MemCharacterRepo, id: ro_util::CharacterId) -> (i32, [i32; 3]) {
        let stored = characters.load(id).await.unwrap().unwrap();
        (stored.zone_id, stored.position.to_array())
    }

    let (accounts, characters) = repos();
    let acc = accounts.create("Ali", &hash()).await.unwrap();
    let stranger = accounts.create("Kaan", &hash()).await.unwrap();
    let at = |account, name: &str, zone| NewCharacter {
        zone_id: zone,
        ..new_character(account, name, 1)
    };
    let row = characters
        .create(&at(acc.id, "Dabrin", 2000))
        .await
        .unwrap();
    let castle = characters.create(&at(acc.id, "Mirel", 3000)).await.unwrap();
    let valley = characters.create(&at(acc.id, "Tarik", 6000)).await.unwrap();
    let other = characters
        .create(&at(stranger.id, "Yabanci", 2000))
        .await
        .unwrap();
    let exit = NationMapExit {
        zones: vec![2000, 3000],
        zone: 7000,
        position: [10, -20, 30],
    };
    let record = |change| ItemTxnRecord {
        helper: None,
        bank_gold: None,
        seal_password: None,
        service: Some(Box::new(ServiceChange::Nation {
            from: StoredIdentity {
                nation: row.nation,
                race: row.race,
                class: row.class,
            },
            change,
            exit: exit.clone(),
        })),
        awake: None,
        animal: None,
        character: row.id,
        carried: Vec::new(),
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
    let created = row.position.to_array();
    assert_eq!(
        place(&characters, row.id).await,
        (2000, created),
        "vacuum guard"
    );

    let refused = characters
        .apply_txn(&record(IdentityChange::Character {
            character: row.id,
            race: 15,
            class: 106,
            points: None,
        }))
        .await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(
        place(&characters, row.id).await,
        (2000, created),
        "nobody moves"
    );

    let mapping = RaceMapping {
        from: row.race,
        race: 10,
        class: 206,
    };
    characters
        .apply_txn(&record(IdentityChange::Nation {
            account: acc.id,
            nation: 2,
            races: vec![mapping],
            trees: Vec::new(),
        }))
        .await
        .unwrap();
    assert_eq!(place(&characters, row.id).await, (7000, [10, -20, 30]));
    assert_eq!(place(&characters, castle.id).await, (7000, [10, -20, 30]));
    assert_eq!(place(&characters, valley.id).await, (6000, created));
    assert_eq!(
        place(&characters, other.id).await,
        (2000, created),
        "another account's"
    );
}
