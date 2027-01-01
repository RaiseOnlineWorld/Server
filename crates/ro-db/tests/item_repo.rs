//! The item repository (Phase 3 Task 15; spec 11.4, R-ARCH-7): one item transaction is one
//! database transaction, every write is conditional on what the server expects, and the economy
//! log rows commit with the change they record (D-8).
//!
//! Every test but the concurrent one runs in the rollback-mode database (`TestDb::tx`); a test
//! provokes at most one refusal. `two_writers_of_one_stack_never_exceed_the_total` needs real
//! commits and several connections, so it leases a pool database (`TestDb::pooled`).
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod bingo_card;
mod event_broken_item;
mod helper_time;
mod recoverable_item;
mod sign_in_place;

use std::num::{NonZeroI32, NonZeroI64};

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, CharacterRepo, CharacterRow, CharacterSnapshot, EconomyLogEntry,
    EconomyLogRow, GoldChange, ItemDecrement, ItemDuration, ItemOpRecord, ItemRepo, ItemRepoError,
    ItemRune, ItemTxnRecord, LogCounterpart, MORPH_ARRAY_LEN, NewCharacter, NewItemRow,
    PasswordHash, PgAccountRepo, PgCharacterRepo, PgEconomyLog, PgItemRepo, PgPool, Place,
    ReasonCode, StartGrant,
};
use sqlx::AssertSqlSafe;

/// Test content rows (not the real tables).
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
/// A stackable item and a single item (the repository does not read `content.item`; the rows only
/// satisfy the foreign keys).
const POTION: i32 = 930_001;
const SWORD: i32 = 930_002;

/// `ELogTimingProcessSourceType`: the inventory and the equipment.
const INVENTORY: i16 = 2;
const EQUIPMENT: i16 = 3;

/// `economy_log.kind`.
const KIND_ITEM: i16 = 1;
const KIND_GOLD: i16 = 2;
/// Reason codes of the client enums the sample rows of `economy_log.md` section 6 name:
/// `EGiveItemType::NPCShop`, `EGoldLossType::NpcBuy`.
const REASON_NPC_SHOP: u16 = 2;
const REASON_NPC_BUY: u16 = 5;
/// `ServerEconomyReason::TradeGiven`.
const REASON_TRADE_GIVEN: u16 = 1005;
/// `EconomyCounterpartKind`: npc and ground.
const COUNTERPART_NPC: u8 = 1;
const COUNTERPART_GROUND: u8 = 2;

/// The carried-gold cap the tests pass (`GoldCarryCap`).
const CAP: i64 = 2_100_000_000;

async fn seed(pool: &PgPool) {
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
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    for item in [POTION, SWORD] {
        // Every NOT NULL column of content.item with its zero value, the key set.
        sqlx::raw_sql(AssertSqlSafe(format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item}' \
                    WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                    ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' \
             AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
             END $$"
        )))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("item {item}: {e}"));
    }
}

/// A new character named `name` that carries `gold`.
async fn character(pool: &PgPool, name: &str, gold: i64) -> CharacterRow {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let account = PgAccountRepo::new(pool.clone())
        .create(name, &hash)
        .await
        .unwrap();
    character_of(pool, account.id, name, gold).await
}

/// Another character of `account`.
async fn character_of(
    pool: &PgPool,
    account: ro_util::AccountId,
    name: &str,
    gold: i64,
) -> CharacterRow {
    PgCharacterRepo::new(pool.clone())
        .create(&NewCharacter {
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
            start: StartGrant {
                gold,
                ..StartGrant::default()
            },
            guessed_fields: vec![],
        })
        .await
        .unwrap()
}

/// A rollback-mode database with the content rows, its item repository and a character with 100
/// gold.
async fn setup() -> (TestDb, PgItemRepo, CharacterRow) {
    setup_in(TestDb::tx().await).await
}

/// [`setup`] in `db`: a pooled database for a test that reads a My Orders box, which `PgMarketRepo::claims` reads
/// in a snapshot transaction of its own (`BEGIN ISOLATION LEVEL ...`) that a rollback-mode connection cannot open
/// inside its outer transaction (sqlx refuses a custom `BEGIN` there).
async fn setup_in(db: TestDb) -> (TestDb, PgItemRepo, CharacterRow) {
    seed(db.pool()).await;
    let row = character(db.pool(), "ItemRepoHero", 100).await;
    let repo = PgItemRepo::new(db.pool().clone());
    (db, repo, row)
}

fn inventory(slot_number: i32) -> Place {
    Place {
        container: INVENTORY,
        slot_number,
    }
}

fn item(serial: i64, item_id: i32, amount: i32) -> NewItemRow {
    NewItemRow {
        serial,
        item_id,
        amount,
        duration: 0,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    }
}

fn at_time() -> Timestamp {
    Timestamp::from_second(1_800_000_000).unwrap()
}

/// A transaction of `row` with only item changes: no gold, no log row.
fn txn(row: &CharacterRow, ops: Vec<ItemOpRecord>) -> ItemTxnRecord {
    ItemTxnRecord {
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
        occurred_at: at_time(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    }
}

fn gold(delta: i64) -> Option<GoldChange> {
    Some(GoldChange {
        delta: NonZeroI64::new(delta).unwrap(),
        cap: CAP,
    })
}

fn reason(code: u16) -> ReasonCode {
    ReasonCode::new(code).unwrap()
}

fn item_entry(serial: i64, item_id: i32, amount: i32, code: u16) -> EconomyLogEntry {
    EconomyLogEntry::Item {
        serial,
        item_id,
        amount: NonZeroI32::new(amount).unwrap(),
        reason: reason(code),
    }
}

fn gold_entry(delta: i64, code: u16) -> EconomyLogEntry {
    EconomyLogEntry::Gold {
        delta: NonZeroI64::new(delta).unwrap(),
        reason: reason(code),
    }
}

/// The purchase of `amount` potions with serial `serial` into inventory slot `slot` for `price`
/// gold from npc 77: the sample row of `economy_log.md` section 6.
fn purchase(row: &CharacterRow, serial: i64, slot: i32, amount: i32, price: i64) -> ItemTxnRecord {
    ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: vec![ItemOpRecord::Create {
            at: inventory(slot),
            item: item(serial, POTION, amount),
        }],
        gold: gold(-price),
        log: vec![
            item_entry(serial, POTION, amount, REASON_NPC_SHOP),
            gold_entry(-price, REASON_NPC_BUY),
        ],
        counterpart: Some(LogCounterpart {
            kind: COUNTERPART_NPC,
            id: Some(77),
        }),
        occurred_at: at_time(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    }
}

/// The character's items as (serial, container, slot, amount), by container and slot.
async fn stored_items(pool: &PgPool, row: &CharacterRow) -> Vec<(i64, i16, i32, i32)> {
    sqlx::query_as(
        "SELECT s.item_serial, s.container, s.slot_number, i.amount
         FROM game.inventory_slot s JOIN game.item_instance i ON i.item_serial = s.item_serial
         WHERE s.character_id = $1 ORDER BY s.container, s.slot_number",
    )
    .bind(row.id.0)
    .fetch_all(pool)
    .await
    .unwrap()
}

async fn stored_gold(pool: &PgPool, row: &CharacterRow) -> i64 {
    sqlx::query_scalar("SELECT gold FROM game.character WHERE character_id = $1")
        .bind(row.id.0)
        .fetch_one(pool)
        .await
        .unwrap()
}

async fn log_rows(pool: &PgPool, row: &CharacterRow) -> Vec<EconomyLogRow> {
    PgEconomyLog::new(pool.clone())
        .rows_of(row.id)
        .await
        .unwrap()
}

/// Number of `game.item_instance` rows with this serial (an item without a place would still be
/// counted here).
async fn instances(pool: &PgPool, serial: i64) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game.item_instance WHERE item_serial = $1")
        .bind(serial)
        .fetch_one(pool)
        .await
        .unwrap()
}

fn conflict(result: Result<(), ItemRepoError>) {
    assert!(
        matches!(result, Err(ItemRepoError::Conflict(_))),
        "expected a conflict, got {result:?}"
    );
}

#[tokio::test]
async fn create_move_swap_and_delete_change_exactly_the_named_rows() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![
            ItemOpRecord::Create {
                at: inventory(0),
                item: item(11, SWORD, 1),
            },
            ItemOpRecord::Create {
                at: inventory(1),
                item: item(12, POTION, 40),
            },
        ],
    ))
    .await
    .unwrap();
    assert_eq!(
        stored_items(pool, &row).await,
        [(11, INVENTORY, 0, 1), (12, INVENTORY, 1, 40)]
    );

    // Two items change places in one transaction (the deferred slot key).
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Swap {
            a: (inventory(0), 11),
            b: (inventory(1), 12),
        }],
    ))
    .await
    .unwrap();
    assert_eq!(
        stored_items(pool, &row).await,
        [(12, INVENTORY, 0, 40), (11, INVENTORY, 1, 1)]
    );

    // A move into another container, a split of the stack and a durability write.
    repo.apply_txn(&txn(
        &row,
        vec![
            ItemOpRecord::Move {
                serial: 11,
                from: inventory(1),
                to: Place {
                    container: EQUIPMENT,
                    slot_number: 6,
                },
            },
            ItemOpRecord::SetAmount {
                at: inventory(0),
                serial: 12,
                from: 40,
                to: 30,
            },
            ItemOpRecord::Create {
                at: inventory(5),
                item: item(13, POTION, 10),
            },
            ItemOpRecord::SetDuration {
                at: Place {
                    container: EQUIPMENT,
                    slot_number: 6,
                },
                serial: 11,
                to: 77,
            },
        ],
    ))
    .await
    .unwrap();
    assert_eq!(
        stored_items(pool, &row).await,
        [
            (12, INVENTORY, 0, 30),
            (13, INVENTORY, 5, 10),
            (11, EQUIPMENT, 6, 1)
        ]
    );
    let duration: i32 =
        sqlx::query_scalar("SELECT duration FROM game.item_instance WHERE item_serial = 11")
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(duration, 77);

    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Delete {
            at: inventory(5),
            serial: 13,
            amount: 10,
        }],
    ))
    .await
    .unwrap();
    assert_eq!(
        stored_items(pool, &row).await,
        [(12, INVENTORY, 0, 30), (11, EQUIPMENT, 6, 1)]
    );
    assert_eq!(instances(pool, 13).await, 0, "slot and item are both gone");
    // None of these wrote a log row: a Rearrange is not logged (D-8).
    assert!(log_rows(pool, &row).await.is_empty());
}

#[tokio::test]
async fn stale_conditional_move_changes_nothing() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(21, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    let moved = txn(
        &row,
        vec![ItemOpRecord::Move {
            serial: 21,
            from: inventory(0),
            to: inventory(3),
        }],
    );
    repo.apply_txn(&moved).await.unwrap();
    assert_eq!(stored_items(pool, &row).await, [(21, INVENTORY, 3, 1)]);

    // The same write again is stale: the item is no longer at slot 0.
    conflict(repo.apply_txn(&moved).await);
    assert_eq!(
        stored_items(pool, &row).await,
        [(21, INVENTORY, 3, 1)],
        "a stale write moves nothing"
    );
}

/// Phase 4 Task 7: a bag expansion worn by `ServerBagProcess` operation 3 gets an expiry, written
/// conditional on the item's place; `None` clears it; a stale place writes nothing.
#[tokio::test]
async fn set_expiry_writes_the_expiry_where_the_item_is() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let worn = Place {
        container: EQUIPMENT,
        slot_number: 19,
    };
    let expiry = |pool: &PgPool| {
        let pool = pool.clone();
        async move {
            sqlx::query_scalar::<_, Option<i64>>(
                "SELECT (EXTRACT(EPOCH FROM expires_at))::bigint FROM game.item_instance
                 WHERE item_serial = 31",
            )
            .fetch_one(&pool)
            .await
            .unwrap()
        }
    };
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: worn,
            item: item(31, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    assert_eq!(expiry(pool).await, None, "vacuum guard: no expiry yet");
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::SetExpiry {
            at: worn,
            serial: 31,
            to: Some(at_time()),
        }],
    ))
    .await
    .unwrap();
    assert_eq!(expiry(pool).await, Some(at_time().as_second()));

    conflict(
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::SetExpiry {
                at: inventory(0),
                serial: 31,
                to: None,
            }],
        ))
        .await,
    );
    assert_eq!(
        expiry(pool).await,
        Some(at_time().as_second()),
        "a stale place writes nothing"
    );
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::SetExpiry {
            at: worn,
            serial: 31,
            to: None,
        }],
    ))
    .await
    .unwrap();
    assert_eq!(expiry(pool).await, None);
}

/// What an upgrade changes and what it keeps of the item 41: (item, duration, flag, rune value, expiry,
/// rental time, test-shop mark).
type UpgradedRow = (i32, i32, i16, i32, Option<i64>, i32, bool);

async fn upgraded_row(pool: &PgPool) -> UpgradedRow {
    sqlx::query_as(
        "SELECT item_id, duration, item_flag, rune2_value,
                (EXTRACT(EPOCH FROM expires_at))::bigint, remaining_rental_time, is_test_shop_item
         FROM game.item_instance WHERE item_serial = 41",
    )
    .fetch_one(pool)
    .await
    .unwrap()
}

fn become_potion(at: Place, from: i32) -> ItemOpRecord {
    ItemOpRecord::Become {
        at,
        serial: 41,
        from,
        to: POTION,
        duration: 900,
        flag: 12,
    }
}

/// Phase 4 Task 11b: an upgraded item keeps its serial, its place, its runes, its expiry, its rental
/// time and its test-shop mark; its number, duration and flag change.
#[tokio::test]
async fn become_changes_the_number_the_duration_and_the_flag_alone() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let mut sword = item(41, SWORD, 1);
    sword.duration = 5;
    sword.item_flag = 13;
    sword.expires_at = Some(at_time());
    sword.remaining_rental_time = 60;
    sword.is_test_shop_item = true;
    sword.runes[1].value = 7;
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(3),
            item: sword,
        }],
    ))
    .await
    .unwrap();
    let expiry = Some(at_time().as_second());
    assert_eq!(
        upgraded_row(pool).await,
        (SWORD, 5, 13, 7, expiry, 60, true),
        "vacuum guard"
    );
    repo.apply_txn(&txn(&row, vec![become_potion(inventory(3), SWORD)]))
        .await
        .unwrap();
    assert_eq!(
        upgraded_row(pool).await,
        (POTION, 900, 12, 7, expiry, 60, true)
    );
    assert_eq!(stored_items(pool, &row).await, [(41, INVENTORY, 3, 1)]);
}

/// An upgrade is conditional on the item, its number, its place, its owner and on being one piece; a
/// refused one changes nothing.
#[tokio::test]
async fn become_is_refused_where_the_database_holds_something_else() {
    for (case, amount, at, from, owner) in [
        ("another number", 1, inventory(3), POTION, true),
        ("another slot", 1, inventory(4), SWORD, true),
        ("a stack", 2, inventory(3), SWORD, true),
        ("another owner", 1, inventory(3), SWORD, false),
    ] {
        let (db, repo, row) = setup().await;
        let pool = db.pool();
        let other = character(pool, "ItemRepoOther", 0).await;
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::Create {
                at: inventory(3),
                item: item(41, SWORD, amount),
            }],
        ))
        .await
        .unwrap();
        let who = if owner { &row } else { &other };
        let result = repo
            .apply_txn(&txn(who, vec![become_potion(at, from)]))
            .await;
        assert!(
            matches!(result, Err(ItemRepoError::Conflict(_))),
            "{case}: {result:?}"
        );
        assert_eq!(upgraded_row(pool).await.0, SWORD, "{case}");
    }
}

#[tokio::test]
async fn a_stale_write_of_another_owner_changes_nothing() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let other = character(pool, "ItemRepoOther", 0).await;
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(22, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    // The other character names the item and its slot, but it is not the owner.
    conflict(
        repo.apply_txn(&txn(
            &other,
            vec![ItemOpRecord::Delete {
                at: inventory(0),
                serial: 22,
                amount: 1,
            }],
        ))
        .await,
    );
    assert_eq!(stored_items(pool, &row).await, [(22, INVENTORY, 0, 1)]);
    assert_eq!(instances(pool, 22).await, 1);
}

#[tokio::test]
async fn create_into_an_occupied_slot_is_a_conflict() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(31, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    conflict(
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::Create {
                at: inventory(0),
                item: item(32, SWORD, 1),
            }],
        ))
        .await,
    );
    assert_eq!(stored_items(pool, &row).await, [(31, INVENTORY, 0, 1)]);
    assert_eq!(instances(pool, 32).await, 0, "no item without a place");
}

#[tokio::test]
async fn set_amount_is_conditional_on_the_amount_read() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(41, POTION, 20),
        }],
    ))
    .await
    .unwrap();
    // The writer read 15, the database holds 20.
    conflict(
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::SetAmount {
                at: inventory(0),
                serial: 41,
                from: 15,
                to: 25,
            }],
        ))
        .await,
    );
    assert_eq!(stored_items(pool, &row).await, [(41, INVENTORY, 0, 20)]);
}

#[tokio::test]
async fn exchange_writes_items_gold_and_log_in_one_transaction() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&purchase(&row, 51, 0, 5, 60)).await.unwrap();

    assert_eq!(stored_items(pool, &row).await, [(51, INVENTORY, 0, 5)]);
    assert_eq!(stored_gold(pool, &row).await, 40);
    let rows = log_rows(pool, &row).await;
    assert_eq!(rows.len(), 2, "one item row and one gold row");
    let (bought, paid) = (&rows[0], &rows[1]);
    assert_eq!(
        (
            bought.kind,
            bought.reason,
            bought.item_serial,
            bought.item_id,
            bought.amount,
            bought.gold_delta
        ),
        (
            KIND_ITEM,
            i16::try_from(REASON_NPC_SHOP).unwrap(),
            Some(51),
            Some(POTION),
            Some(5),
            None
        )
    );
    assert_eq!(
        (
            paid.kind,
            paid.reason,
            paid.item_serial,
            paid.item_id,
            paid.amount,
            paid.gold_delta
        ),
        (
            KIND_GOLD,
            i16::try_from(REASON_NPC_BUY).unwrap(),
            None,
            None,
            None,
            Some(-60)
        )
    );
    // The same commit time and character on both rows (economy_log.md section 6).
    assert_eq!(bought.occurred_at, at_time());
    assert_eq!(paid.occurred_at, at_time());
    assert_eq!((bought.character, paid.character), (row.id, row.id));
}

#[tokio::test]
async fn a_refused_exchange_writes_no_item_no_gold_and_no_log_row() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    // 100 gold cannot pay 101: the gold statement refuses, after the item was inserted.
    conflict(repo.apply_txn(&purchase(&row, 61, 0, 5, 101)).await);
    assert!(stored_items(pool, &row).await.is_empty());
    assert_eq!(instances(pool, 61).await, 0);
    assert_eq!(stored_gold(pool, &row).await, 100);
    assert!(log_rows(pool, &row).await.is_empty());
}

#[tokio::test]
async fn log_row_carries_counterpart_kind_and_id() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    // An npc: kind and id.
    repo.apply_txn(&purchase(&row, 71, 0, 2, 10)).await.unwrap();
    // The ground: a kind without an id.
    repo.apply_txn(&ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: vec![ItemOpRecord::Delete {
            at: inventory(0),
            serial: 71,
            amount: 2,
        }],
        gold: None,
        log: vec![item_entry(71, POTION, -2, REASON_TRADE_GIVEN)],
        counterpart: Some(LogCounterpart {
            kind: COUNTERPART_GROUND,
            id: None,
        }),
        occurred_at: at_time(),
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
    // No other side: neither.
    repo.apply_txn(&ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: Vec::new(),
        gold: gold(-5),
        log: vec![gold_entry(-5, 15)],
        counterpart: None,
        occurred_at: at_time(),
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

    let rows = log_rows(pool, &row).await;
    let counterparts: Vec<(i16, Option<i16>, Option<i64>)> = rows
        .iter()
        .map(|r| (r.kind, r.counterpart_kind, r.counterpart_id))
        .collect();
    assert_eq!(
        counterparts,
        [
            (KIND_ITEM, Some(i16::from(COUNTERPART_NPC)), Some(77)),
            (KIND_GOLD, Some(i16::from(COUNTERPART_NPC)), Some(77)),
            (KIND_ITEM, Some(i16::from(COUNTERPART_GROUND)), None),
            (KIND_GOLD, None, None),
        ]
    );
    assert_eq!(rows[2].amount, Some(-2), "a removal is a negative amount");
    assert_eq!(rows[2].reason, i16::try_from(REASON_TRADE_GIVEN).unwrap());
}

/// Rows of every shape the writer has: an item gain and its payment with an npc, a removal to the
/// ground, a gold change without another side, and the highest reason code.
async fn rows_of_every_shape(repo: &PgItemRepo, row: &CharacterRow) {
    repo.apply_txn(&purchase(row, 81, 0, 3, 10)).await.unwrap();
    repo.apply_txn(&ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: vec![ItemOpRecord::Delete {
            at: inventory(0),
            serial: 81,
            amount: 3,
        }],
        gold: None,
        log: vec![item_entry(81, POTION, -3, REASON_TRADE_GIVEN)],
        counterpart: Some(LogCounterpart {
            kind: COUNTERPART_GROUND,
            id: None,
        }),
        occurred_at: at_time(),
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
    repo.apply_txn(&ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: Vec::new(),
        gold: gold(7),
        log: vec![gold_entry(7, 32767)],
        counterpart: None,
        occurred_at: at_time(),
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
}

/// Rows of `game.economy_log` of the character that match `condition` (an SQL condition).
async fn count_log(pool: &PgPool, row: &CharacterRow, condition: &str) -> i64 {
    sqlx::query_scalar(AssertSqlSafe(format!(
        "SELECT count(*) FROM game.economy_log WHERE character_id = $1 AND ({condition})"
    )))
    .bind(row.id.0)
    .fetch_one(pool)
    .await
    .unwrap()
}

// Task 9 review M9: the table's payload check lets these four malformed rows through, so the
// writer's types must make them impossible. Each test writes rows of every shape and then looks
// for the malformed form in the stored rows.

#[tokio::test]
async fn an_item_row_never_carries_a_gold_delta() {
    let (db, repo, row) = setup().await;
    rows_of_every_shape(&repo, &row).await;
    let pool = db.pool();
    assert_eq!(count_log(pool, &row, "kind = 1").await, 2, "vacuum guard");
    assert_eq!(
        count_log(pool, &row, "kind = 1 AND gold_delta IS NOT NULL").await,
        0
    );
    assert_eq!(
        count_log(
            pool,
            &row,
            "kind = 1 AND (item_id IS NULL OR item_serial IS NULL OR amount IS NULL OR amount = 0)"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn a_gold_row_never_carries_an_amount_or_an_item() {
    let (db, repo, row) = setup().await;
    rows_of_every_shape(&repo, &row).await;
    let pool = db.pool();
    assert_eq!(count_log(pool, &row, "kind = 2").await, 2, "vacuum guard");
    assert_eq!(
        count_log(
            pool,
            &row,
            "kind = 2 AND (amount IS NOT NULL OR item_id IS NOT NULL OR item_serial IS NOT NULL)"
        )
        .await,
        0
    );
    assert_eq!(
        count_log(
            pool,
            &row,
            "kind = 2 AND (gold_delta IS NULL OR gold_delta = 0)"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn a_counterpart_id_is_never_written_without_a_kind() {
    let (db, repo, row) = setup().await;
    rows_of_every_shape(&repo, &row).await;
    let pool = db.pool();
    assert_eq!(count_log(pool, &row, "true").await, 4, "vacuum guard");
    assert_eq!(
        count_log(pool, &row, "counterpart_id IS NOT NULL").await,
        2,
        "vacuum guard: the npc rows carry an id"
    );
    assert_eq!(
        count_log(
            pool,
            &row,
            "counterpart_id IS NOT NULL AND counterpart_kind IS NULL"
        )
        .await,
        0
    );
}

#[tokio::test]
async fn a_reason_is_never_negative() {
    let (db, repo, row) = setup().await;
    rows_of_every_shape(&repo, &row).await;
    let pool = db.pool();
    assert_eq!(count_log(pool, &row, "true").await, 4, "vacuum guard");
    assert_eq!(count_log(pool, &row, "reason < 0").await, 0);
    // The highest code the type can hold is stored as it is, and nothing above it can be built.
    assert_eq!(count_log(pool, &row, "reason = 32767").await, 1);
    assert!(ReasonCode::new(32768).is_none());
}

#[tokio::test]
async fn decrement_takes_pieces_and_removes_an_emptied_stack() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(91, POTION, 3),
        }],
    ))
    .await
    .unwrap();
    let take = |by| {
        txn(
            &row,
            vec![ItemOpRecord::Decrement {
                at: inventory(0),
                serial: 91,
                by,
            }],
        )
    };
    repo.apply_txn(&take(2)).await.unwrap();
    assert_eq!(stored_items(pool, &row).await, [(91, INVENTORY, 0, 1)]);
    // The last piece: the stack is removed, never kept with amount 0.
    repo.apply_txn(&take(1)).await.unwrap();
    assert!(stored_items(pool, &row).await.is_empty());
    assert_eq!(instances(pool, 91).await, 0);
}

#[tokio::test]
async fn decrement_below_zero_is_a_conflict() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(92, POTION, 3),
        }],
    ))
    .await
    .unwrap();
    conflict(
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::Decrement {
                at: inventory(0),
                serial: 92,
                by: 5,
            }],
        ))
        .await,
    );
    assert_eq!(
        stored_items(pool, &row).await,
        [(92, INVENTORY, 0, 3)],
        "the stack is unchanged"
    );
}

#[tokio::test]
async fn gold_update_refuses_beyond_the_cap() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let pay = |delta: i64, cap: i64| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: NonZeroI64::new(delta).unwrap(),
            cap,
        }),
        log: vec![gold_entry(delta, 6)],
        counterpart: None,
        occurred_at: at_time(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    // Exactly the cap is allowed.
    repo.apply_txn(&pay(50, 150)).await.unwrap();
    assert_eq!(stored_gold(pool, &row).await, 150);
    // One more is refused, never clamped to the cap.
    conflict(repo.apply_txn(&pay(1, 150)).await);
    assert_eq!(stored_gold(pool, &row).await, 150);
    assert_eq!(
        log_rows(pool, &row).await.len(),
        1,
        "no row for the refusal"
    );
}

#[tokio::test]
async fn gold_update_refuses_below_zero() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    conflict(
        repo.apply_txn(&ItemTxnRecord {
            bank_gold: None,
            seal_password: None,
            service: None,
            awake: None,
            animal: None,
            helper: None,
            carried: Vec::new(),
            character: row.id,
            ops: Vec::new(),
            gold: gold(-101),
            log: vec![gold_entry(-101, 15)],
            counterpart: None,
            occurred_at: at_time(),
            shop_order: None,
            skill_unlock: None,
            sign_in: None,
            bingo: None,
            reward: None,
            quest: None,
            recovery: None,
            broken_pool: None,
        })
        .await,
    );
    assert_eq!(stored_gold(pool, &row).await, 100);
    assert!(log_rows(pool, &row).await.is_empty());
}

#[tokio::test]
async fn serial_collision_is_reported_as_serial_taken() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(101, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    let again = repo
        .apply_txn(&txn(
            &row,
            vec![ItemOpRecord::Create {
                at: inventory(1),
                item: item(101, SWORD, 1),
            }],
        ))
        .await;
    assert!(
        matches!(again, Err(ItemRepoError::SerialTaken(101))),
        "expected SerialTaken(101), got {again:?}"
    );
    assert_eq!(
        stored_items(pool, &row).await,
        [(101, INVENTORY, 0, 1)],
        "the first item keeps its place"
    );
}

#[tokio::test]
async fn snapshot_save_never_touches_item_rows() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    // The save is built from the character as loaded: 100 gold, no items.
    let stale = CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::new(9.0, 9.0, 9.0),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience: row.experience,
        writes_level_and_experience: true,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: 777,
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
    // Then an exchange commits: 5 potions for 60 gold.
    repo.apply_txn(&purchase(&row, 111, 0, 5, 60))
        .await
        .unwrap();
    let items_before = stored_items(pool, &row).await;
    assert_eq!(items_before, [(111, INVENTORY, 0, 5)], "vacuum guard");

    PgCharacterRepo::new(pool.clone())
        .save_snapshot(&stale)
        .await
        .unwrap();

    // The save wrote its own values...
    let played: i32 =
        sqlx::query_scalar("SELECT game_total_seconds FROM game.character WHERE character_id = $1")
            .bind(row.id.0)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(played, 777, "vacuum guard: the save was written");
    // ...and neither moved an item back nor wrote the stale balance over the committed one.
    assert_eq!(stored_items(pool, &row).await, items_before);
    assert_eq!(instances(pool, 111).await, 1);
    assert_eq!(
        stored_gold(pool, &row).await,
        40,
        "a save never writes gold: only item transactions do"
    );
}

/// K171 (1), final review B I-2: a save writes the durations it carries (the in-memory wear) in its
/// transaction, only where the character still holds the item: another character's item and a
/// serial nobody holds are skipped.
#[tokio::test]
async fn a_save_writes_the_item_durations_of_its_own_items_only() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let other = character(pool, "ItemRepoOther", 100).await;
    repo.apply_txn(&purchase(&row, 121, 0, 1, 10))
        .await
        .unwrap();
    repo.apply_txn(&purchase(&other, 122, 0, 1, 10))
        .await
        .unwrap();
    let duration = |serial: i64| async move {
        sqlx::query_scalar::<_, i32>(
            "SELECT duration FROM game.item_instance WHERE item_serial = $1",
        )
        .bind(serial)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(duration(121).await, 0, "vacuum guard: stored at 0");
    let snapshot = CharacterSnapshot {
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
        progress: None,
        saved_skills: None,
        professions: None,
        item_durations: vec![
            ItemDuration {
                serial: 121,
                duration: 77,
            },
            ItemDuration {
                serial: 122,
                duration: 55,
            },
            ItemDuration {
                serial: 999_999,
                duration: 11,
            },
        ],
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
    PgCharacterRepo::new(pool.clone())
        .save_snapshot(&snapshot)
        .await
        .unwrap();
    assert_eq!(duration(121).await, 77, "its own item: written");
    assert_eq!(duration(122).await, 0, "another character's item: skipped");
}

/// The decrement of `by` pieces of `serial` in inventory slot `slot` (K173 (1)).
fn take(serial: i64, slot: i32, by: i32) -> ItemDecrement {
    ItemDecrement {
        at: inventory(slot),
        serial,
        by,
    }
}

/// K173 (1): a transaction writes the pieces used in memory that it carries before its own ops,
/// so its conditions meet the stacks as memory holds them and an emptied stack's row is gone before
/// a new item takes its slot; one that does not fit refuses the whole transaction.
#[tokio::test]
async fn a_transaction_writes_its_carried_decrements_first() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![
            ItemOpRecord::Create {
                at: inventory(0),
                item: item(131, POTION, 40),
            },
            ItemOpRecord::Create {
                at: inventory(1),
                item: item(132, POTION, 5),
            },
            ItemOpRecord::Create {
                at: inventory(2),
                item: item(133, POTION, 3),
            },
        ],
    ))
    .await
    .unwrap();
    let mut sale = txn(
        &row,
        vec![
            ItemOpRecord::SetAmount {
                at: inventory(0),
                serial: 131,
                from: 30,
                to: 25,
            },
            ItemOpRecord::Create {
                at: inventory(2),
                item: item(134, SWORD, 1),
            },
        ],
    );
    sale.carried = vec![take(131, 0, 10), take(133, 2, 3)];
    repo.apply_txn(&sale).await.unwrap();
    assert_eq!(
        stored_items(pool, &row).await,
        [
            (131, INVENTORY, 0, 25),
            (132, INVENTORY, 1, 5),
            (134, INVENTORY, 2, 1)
        ]
    );
    assert_eq!(instances(pool, 133).await, 0, "the emptied stack is gone");

    let mut too_many = txn(&row, Vec::new());
    too_many.carried = vec![take(132, 1, 2), take(131, 0, 26)];
    conflict(repo.apply_txn(&too_many).await);
    assert_eq!(
        stored_items(pool, &row).await,
        [
            (131, INVENTORY, 0, 25),
            (132, INVENTORY, 1, 5),
            (134, INVENTORY, 2, 1)
        ],
        "nothing of a refused transaction"
    );
}

/// K173 (1): a save takes the pieces it carries from the character's own stacks at their places in
/// its transaction (an emptied stack's rows are removed); a decrement that does not fit (another
/// character's item, a wrong place, too many pieces, a serial nobody holds) is skipped and the save
/// is written.
#[tokio::test]
async fn a_save_writes_its_decrements_and_skips_one_that_does_not_fit() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let other = character(pool, "ItemRepoOther", 100).await;
    repo.apply_txn(&txn(
        &row,
        vec![
            ItemOpRecord::Create {
                at: inventory(0),
                item: item(141, POTION, 20),
            },
            ItemOpRecord::Create {
                at: inventory(1),
                item: item(142, POTION, 4),
            },
        ],
    ))
    .await
    .unwrap();
    repo.apply_txn(&txn(
        &other,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(143, POTION, 9),
        }],
    ))
    .await
    .unwrap();
    let snapshot = CharacterSnapshot {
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
            take(141, 0, 5),
            take(142, 1, 4),
            take(143, 0, 1),
            take(141, 1, 1),
            take(141, 0, 99),
            take(999_999, 3, 1),
        ],
        points: None,
        quests: ro_db::QuestSave::default(),
    };
    PgCharacterRepo::new(pool.clone())
        .save_snapshot(&snapshot)
        .await
        .unwrap();
    let played: i32 =
        sqlx::query_scalar("SELECT game_total_seconds FROM game.character WHERE character_id = $1")
            .bind(row.id.0)
            .fetch_one(pool)
            .await
            .unwrap();
    assert_eq!(played, 4_242, "vacuum guard: the save was written");
    assert_eq!(stored_items(pool, &row).await, [(141, INVENTORY, 0, 15)]);
    assert_eq!(instances(pool, 142).await, 0, "the emptied stack is gone");
    assert_eq!(stored_items(pool, &other).await, [(143, INVENTORY, 0, 9)]);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_writers_of_one_stack_never_exceed_the_total() {
    let db = TestDb::pooled().await;
    let pool = db.pool().clone();
    seed(&pool).await;
    let row = character(&pool, "ItemRepoRacer", 0).await;
    let repo = PgItemRepo::new(pool.clone());
    const TOTAL: i32 = 10;
    const PIECES: i32 = 3;
    const WRITERS: usize = 8;
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(121, POTION, TOTAL),
        }],
    ))
    .await
    .unwrap();

    let mut writers = Vec::with_capacity(WRITERS);
    for _ in 0..WRITERS {
        let repo = PgItemRepo::new(pool.clone());
        let take = txn(
            &row,
            vec![ItemOpRecord::Decrement {
                at: inventory(0),
                serial: 121,
                by: PIECES,
            }],
        );
        writers.push(tokio::spawn(async move { repo.apply_txn(&take).await }));
    }
    let mut taken = 0;
    let mut refused = 0;
    for writer in writers {
        match writer.await.unwrap() {
            Ok(()) => taken += 1,
            Err(ItemRepoError::Conflict(_)) => refused += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    let left = stored_items(&pool, &row)
        .await
        .first()
        .map_or(0, |(_, _, _, amount)| *amount);
    // Three writers fit into ten pieces; the others are refused and nothing goes below zero.
    assert_eq!(taken, 3);
    assert_eq!(refused, WRITERS - 3);
    assert_eq!(left, TOTAL - PIECES * 3);
    assert_eq!(
        taken * PIECES + left,
        TOTAL,
        "the pieces taken and the pieces left are exactly the stack"
    );
}

/// Task 15 review I3: a delete names the pieces the server read. A sale or a drop of a whole
/// stack is priced and logged for them, so a stack that holds another amount is not deleted.
#[tokio::test]
async fn a_delete_of_a_stack_that_holds_another_amount_is_a_conflict() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(131, POTION, 40),
        }],
    ))
    .await
    .unwrap();
    let delete = |amount| {
        txn(
            &row,
            vec![ItemOpRecord::Delete {
                at: inventory(0),
                serial: 131,
                amount,
            }],
        )
    };
    let stale = repo.apply_txn(&delete(30)).await;
    assert!(
        matches!(
            stale,
            Err(ItemRepoError::Conflict(
                "the item is not at the expected place or holds another amount"
            ))
        ),
        "{stale:?}"
    );
    assert_eq!(stored_items(pool, &row).await, [(131, INVENTORY, 0, 40)]);
    repo.apply_txn(&delete(40)).await.unwrap();
    assert!(stored_items(pool, &row).await.is_empty());
    assert_eq!(instances(pool, 131).await, 0);
}

/// Task 15 review M2: the carry cap holds back a gain only. A balance stored above the cap (a cap
/// lowered after the balance was earned) can still pay; it cannot gain.
#[tokio::test]
async fn a_balance_above_the_cap_can_still_pay_but_not_gain() {
    let (db, repo, _) = setup().await;
    let pool = db.pool();
    let rich = character(pool, "ItemRepoRich", 3_000).await;
    let change = |delta: i64, code: u16| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: rich.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: NonZeroI64::new(delta).unwrap(),
            cap: 2_000,
        }),
        log: vec![gold_entry(delta, code)],
        counterpart: None,
        occurred_at: at_time(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    repo.apply_txn(&change(-100, 15)).await.unwrap();
    assert_eq!(stored_gold(pool, &rich).await, 2_900);
    let gain = repo.apply_txn(&change(1, 6)).await;
    assert!(
        matches!(
            gain,
            Err(ItemRepoError::Conflict(
                "the gold balance would fall below 0 or a gain pass the carry cap"
            ))
        ),
        "{gain:?}"
    );
    assert_eq!(stored_gold(pool, &rich).await, 2_900);
}

/// Task 15 review M11: gold is a `bigint` end to end. A balance above 2^31 is written by an item
/// transaction and read back whole (the guard the character save test held before saves stopped
/// writing gold).
#[tokio::test]
async fn gold_above_two_to_the_thirty_one_is_written_and_read_whole() {
    const NINE_BILLION: i64 = 9_000_000_000;
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let change = |delta: i64, code: u16| ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character: row.id,
        ops: Vec::new(),
        gold: Some(GoldChange {
            delta: NonZeroI64::new(delta).unwrap(),
            cap: 10_000_000_000,
        }),
        log: vec![gold_entry(delta, code)],
        counterpart: None,
        occurred_at: at_time(),
        shop_order: None,
        skill_unlock: None,
        sign_in: None,
        bingo: None,
        reward: None,
        quest: None,
        recovery: None,
        broken_pool: None,
    };
    repo.apply_txn(&change(NINE_BILLION, 6)).await.unwrap();
    assert_eq!(stored_gold(pool, &row).await, 100 + NINE_BILLION);
    let loaded = PgCharacterRepo::new(pool.clone())
        .load(row.id)
        .await
        .unwrap()
        .unwrap();
    assert_eq!(loaded.gold, 100 + NINE_BILLION);
    repo.apply_txn(&change(-NINE_BILLION - 1, 15))
        .await
        .unwrap();
    assert_eq!(stored_gold(pool, &row).await, 99);
    let rows = log_rows(pool, &row).await;
    assert_eq!(
        rows.iter().map(|r| r.gold_delta).collect::<Vec<_>>(),
        [Some(NINE_BILLION), Some(-NINE_BILLION - 1)]
    );
}

/// Phase 4 Task 27: an awakening is written with its exchange (the gold here), conditional on the stored
/// awake level and on action points that cover it; a refusal writes nothing of the transaction.
#[tokio::test]
async fn an_awakening_is_written_with_its_exchange_and_refused_when_stale() {
    use ro_db::AwakeChange;
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    sqlx::query("UPDATE game.character SET action_points = 300 WHERE character_id = $1")
        .bind(row.id.0)
        .execute(pool)
        .await
        .unwrap();
    let stored = || async {
        sqlx::query_as::<_, (i32, i64, i32, i64)>(
            "SELECT awake_level, experience, action_points, gold FROM game.character
             WHERE character_id = $1",
        )
        .bind(row.id.0)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let awakening = |from, action_points| ItemTxnRecord {
        awake: Some(AwakeChange {
            from,
            to: from + 1,
            experience: 7,
            action_points,
        }),
        gold: gold(-60),
        ..txn(&row, Vec::new())
    };
    assert_eq!(stored().await, (0, 0, 300, 100), "vacuum guard");
    repo.apply_txn(&awakening(0, 250)).await.unwrap();
    assert_eq!(stored().await, (1, 7, 50, 40));
    for (what, from, points) in [("a stale level", 0, 1), ("points short", 1, 51)] {
        let refused = repo.apply_txn(&awakening(from, points)).await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{what}: {refused:?}"
        );
        assert_eq!(stored().await, (1, 7, 50, 40), "{what}: nothing written");
    }
}

/// Phase 4 Task 27 review C1: a save never undoes a committed awakening. The save writes no awake level
/// (the awakening is its only writer), and its experience only where the stored awake level is still
/// the one its snapshot holds: a save built before the commit (awake level 0, the full bar) runs after
/// it and leaves the awakening's level and counter.
#[tokio::test]
async fn a_save_built_before_an_awakening_leaves_its_level_and_experience() {
    use ro_db::{AwakeChange, CharacterProgress};
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let stored = || async {
        sqlx::query_as::<_, (i32, i64)>(
            "SELECT awake_level, experience FROM game.character WHERE character_id = $1",
        )
        .bind(row.id.0)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    let save = |awake_level, experience| CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: None,
        position: Vec3::new(1.0, 2.0, 3.0),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience,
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
    let characters = PgCharacterRepo::new(pool.clone());
    characters.save_snapshot(&save(0, 1_007)).await.unwrap();
    assert_eq!(stored().await, (0, 1_007), "vacuum guard: the save writes");
    repo.apply_txn(&ItemTxnRecord {
        awake: Some(AwakeChange {
            from: 0,
            to: 1,
            experience: 7,
            action_points: 0,
        }),
        ..txn(&row, Vec::new())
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

/// Phase 4 Task 33 (K211): the time of the player helper ([`helper_time::steps`]) on Postgres, and what the
/// table refuses. A refused transaction adds no time.
#[tokio::test]
async fn helper_time_is_bought_by_the_item_transaction_and_used_by_the_save() {
    let (db, repo, row) = setup().await;
    let characters = PgCharacterRepo::new(db.pool().clone());
    let save = CharacterSnapshot {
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
    let empty = txn(&row, Vec::new());
    let refused = ItemTxnRecord {
        helper: Some(ro_db::HelperCharge {
            magic_puppet_s: 1,
            power_up_s: 0,
        }),
        gold: gold(-1_000_000),
        ..empty.clone()
    };
    assert!(repo.apply_txn(&refused).await.is_err());
    helper_time::steps(&characters, &repo, save, empty).await;
    for wrong in [
        "magic_puppet_used_seconds = magic_puppet_bought_seconds + 1",
        "power_up_used_seconds = power_up_bought_seconds + 1",
        "magic_puppet_used_seconds = -1",
        "free_left_seconds = -1",
        "used_today_seconds = -1",
    ] {
        let sql = format!("UPDATE game.character_helper SET {wrong}");
        let mut savepoint = db.pool().begin().await.unwrap();
        let error = sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *savepoint)
            .await
            .unwrap_err();
        savepoint.rollback().await.unwrap();
        let code = error.as_database_error().and_then(|e| e.code());
        assert_eq!(code.as_deref(), Some("23514"), "{wrong}");
    }
}

/// Phase 4 Task 27: a save writes the rune flags it carries where the character still holds the item.
#[tokio::test]
async fn a_save_writes_the_rune_flags_of_its_own_items_only() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    let other = character(pool, "ItemRepoRunes", 100).await;
    repo.apply_txn(&purchase(&row, 131, 0, 1, 10))
        .await
        .unwrap();
    repo.apply_txn(&purchase(&other, 132, 0, 1, 10))
        .await
        .unwrap();
    let flags = |serial: i64| async move {
        sqlx::query_as::<_, (i16, i16, i16, i16)>(
            "SELECT rune1_flag, rune2_flag, rune3_flag, rune4_flag FROM game.item_instance
             WHERE item_serial = $1",
        )
        .bind(serial)
        .fetch_one(pool)
        .await
        .unwrap()
    };
    assert_eq!(flags(131).await, (0, 0, 0, 0), "vacuum guard");
    let snapshot = CharacterSnapshot {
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
        progress: None,
        saved_skills: None,
        professions: None,
        item_durations: Vec::new(),
        item_rune_flags: vec![
            ro_db::ItemRuneFlags {
                serial: 131,
                flags: [2, 0, 1, 2],
            },
            ro_db::ItemRuneFlags {
                serial: 132,
                flags: [2, 2, 2, 2],
            },
            ro_db::ItemRuneFlags {
                serial: 999_999,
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
    PgCharacterRepo::new(pool.clone())
        .save_snapshot(&snapshot)
        .await
        .unwrap();
    assert_eq!(flags(131).await, (2, 0, 1, 2), "its own item: written");
    assert_eq!(
        flags(132).await,
        (0, 0, 0, 0),
        "another character's item: skipped"
    );
}

/// `EItemDeleteOperationType::DeleteOperationShopAnimal`: a mount or pet item used up for its entry.
const REASON_SHOP_ANIMAL: u16 = 5;

/// The registration of the sword with serial `serial` at inventory slot 0 as a mount entry (Phase 4
/// Task 13): the item's delete, its log row and the entry's row in one transaction.
fn registration(row: &CharacterRow, serial: i64) -> ItemTxnRecord {
    ItemTxnRecord {
        animal: Some(ro_db::CharacterAnimal {
            serial,
            item_id: SWORD,
            expires_at: Some(Timestamp::from_second(1_900_000_000).unwrap()),
            item_flag: 1,
        }),
        log: vec![item_entry(serial, SWORD, -1, REASON_SHOP_ANIMAL)],
        ..txn(
            row,
            vec![ItemOpRecord::Delete {
                at: inventory(0),
                serial,
                amount: 1,
            }],
        )
    }
}

async fn animals(pool: &PgPool, row: &CharacterRow) -> Vec<(i64, i32, i64, i16)> {
    sqlx::query_as(
        "SELECT animal_serial, item_id, extract(epoch FROM expires_at)::int8, item_flag \
         FROM game.character_animal WHERE character_id = $1 ORDER BY animal_serial",
    )
    .bind(row.id.0)
    .fetch_all(pool)
    .await
    .unwrap()
}

/// K202: a registration uses the item up and inserts its entry in one transaction, with the item's
/// serial; the entry is read with the character; a refused registration (the item is not there)
/// writes neither; a second registration of the serial is refused by the key.
#[tokio::test]
async fn a_registration_uses_the_item_up_and_inserts_its_entry_in_one_transaction() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(81, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    assert_eq!(
        instances(pool, 81).await,
        1,
        "vacuum guard: the item is there"
    );
    // Refused: the item is not at slot 0 under serial 82: nothing is written.
    conflict(repo.apply_txn(&registration(&row, 82)).await);
    assert!(animals(pool, &row).await.is_empty());
    assert_eq!(instances(pool, 81).await, 1);

    repo.apply_txn(&registration(&row, 81)).await.unwrap();
    assert_eq!(instances(pool, 81).await, 0, "the item is used up");
    assert!(stored_items(pool, &row).await.is_empty());
    assert_eq!(animals(pool, &row).await, [(81, SWORD, 1_900_000_000, 1)]);
    let rows = log_rows(pool, &row).await;
    let removed = rows.last().unwrap();
    assert_eq!(
        (removed.reason, removed.item_serial, removed.amount),
        (
            i16::try_from(REASON_SHOP_ANIMAL).unwrap(),
            Some(81),
            Some(-1)
        )
    );
    // The entry comes with the character.
    let characters = PgCharacterRepo::new(pool.clone());
    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    assert_eq!(entry.animals.len(), 1);
    assert_eq!(
        (entry.animals[0].serial, entry.animals[0].item_id),
        (81, SWORD)
    );
    // The same serial registered again (an item made again under it, a forged repeat): the key
    // refuses the whole transaction, the item stays.
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(81, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    repo.apply_txn(&registration(&row, 81)).await.unwrap_err();
    assert_eq!(animals(pool, &row).await.len(), 1);
    assert_eq!(instances(pool, 81).await, 1, "the item stays");
}

/// K191: an entry whose end has passed is deleted by the next entry and not read.
#[tokio::test]
async fn an_ended_entry_is_deleted_at_the_next_entry() {
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    repo.apply_txn(&txn(
        &row,
        vec![ItemOpRecord::Create {
            at: inventory(0),
            item: item(91, SWORD, 1),
        }],
    ))
    .await
    .unwrap();
    let mut ended = registration(&row, 91);
    if let Some(animal) = ended.animal.as_mut() {
        animal.expires_at = Some(Timestamp::from_second(1_000_000_000).unwrap());
    }
    repo.apply_txn(&ended).await.unwrap();
    assert_eq!(animals(pool, &row).await.len(), 1, "vacuum guard: stored");
    let characters = PgCharacterRepo::new(pool.clone());
    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    assert!(entry.animals.is_empty());
    assert!(animals(pool, &row).await.is_empty(), "deleted");
}

/// Phase 7 Task 29 (K309 (1)): the bingo card ([`bingo_card::steps`]) on Postgres.
#[tokio::test]
async fn a_bingo_step_and_its_items_are_one_transaction() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    seed(pool).await;
    let row = character(pool, "BingoHero", 0).await;
    let other = character_of(pool, row.account, "BingoOther", 0).await;
    let repo = PgItemRepo::new(pool.clone());
    let characters = PgCharacterRepo::new(pool.clone());
    bingo_card::steps(
        &characters,
        &repo,
        txn(&row, Vec::new()),
        txn(&other, Vec::new()),
    )
    .await;
}

/// Phase 7 Task 27 (K217): the daily sign-in ([`sign_in_place::steps`]) on Postgres with real commits, and
/// what the table refuses.
#[tokio::test]
async fn a_sign_in_gift_and_its_place_are_one_transaction() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    seed(pool).await;
    let row = character(pool, "SignInHero", 0).await;
    let repo = PgItemRepo::new(pool.clone());
    let characters = PgCharacterRepo::new(pool.clone());
    sign_in_place::steps(&characters, &repo, txn(&row, Vec::new()), SWORD).await;
    let other = character_of(pool, row.account, "SignInOther", 0).await;
    let (first, second) = (txn(&row, Vec::new()), txn(&other, Vec::new()));
    sign_in_place::one_place_for_the_account(&characters, &repo, first, second, SWORD).await;
    for (wrong, code) in [
        ("claimed_count = 0", "23514"),
        ("sign_in_event_id = 77", "23503"),
        ("last_claimed_day = NULL", "23502"),
    ] {
        let sql = format!("UPDATE game.account_sign_in SET {wrong}");
        let error = sqlx::query(AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap_err();
        let found = error.as_database_error().and_then(|e| e.code());
        assert_eq!(found.as_deref(), Some(code), "{wrong}");
    }
}

/// Two characters of one account (K250), a double click and a repeated request at one moment: one gift, for the first of the list
/// (no row yet) and for a later one.
#[tokio::test]
async fn sign_in_claims_at_one_moment_give_one_gift() {
    const CLAIMS: usize = 8;
    let db = TestDb::pooled().await;
    let pool = db.pool().clone();
    seed(&pool).await;
    let row = character(&pool, "SignInRacer", 0).await;
    let other = character_of(&pool, row.account, "SignInRival", 0).await;
    let characters = PgCharacterRepo::new(pool.clone());
    for (index, day) in [(0i16, 100), (1, 101)] {
        let mut claims = Vec::with_capacity(CLAIMS);
        for n in 0..CLAIMS {
            let repo = PgItemRepo::new(pool.clone());
            let serial = i64::from(day) * 100 + i64::try_from(n).unwrap();
            let by = if n % 2 == 0 { &row } else { &other };
            let mut gift = sign_in_place::gift(
                &txn(by, Vec::new()),
                SWORD,
                serial,
                sign_in_place::claim(index, day),
            );
            // Each into a slot of its own, so that only the place can refuse it.
            if let Some(ItemOpRecord::Create { at, .. }) = gift.ops.first_mut() {
                at.slot_number = i32::from(index) * 10 + i32::try_from(n).unwrap();
            }
            claims.push(tokio::spawn(async move { repo.apply_txn(&gift).await }));
        }
        let mut given = 0;
        for claim in claims {
            match claim.await.unwrap() {
                Ok(()) => given += 1,
                Err(ItemRepoError::Conflict(_)) => {}
                Err(other) => panic!("unexpected error: {other:?}"),
            }
        }
        assert_eq!(given, 1, "gift {index}");
        let (places, items) = sign_in_place::stored(&characters, row.id).await;
        let (same, others) = sign_in_place::stored(&characters, other.id).await;
        assert_eq!(places, same, "one place for both characters");
        let items = items + others;
        assert_eq!(places.len(), 1);
        assert_eq!(places[0].claimed_count, index + 1);
        assert_eq!(items, usize::try_from(index + 1).unwrap());
    }
}

/// A deleted character takes no gift, before its first one and after it.
#[tokio::test]
async fn a_deleted_character_takes_no_sign_in_gift() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    seed(pool).await;
    let repo = PgItemRepo::new(pool.clone());
    for (name, first) in [("SignInGone", 0i16), ("SignInGoneLater", 1)] {
        let row = character(pool, name, 0).await;
        let empty = txn(&row, Vec::new());
        let gift = |index: i16| {
            sign_in_place::gift(
                &empty,
                SWORD,
                row.id.0 * 100 + i64::from(index),
                sign_in_place::claim(index, 100 + i32::from(index)),
            )
        };
        for index in 0..first {
            repo.apply_txn(&gift(index)).await.unwrap();
        }
        sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
            .bind(row.id.0)
            .execute(pool)
            .await
            .unwrap();
        let refused = repo.apply_txn(&gift(first)).await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{refused:?}"
        );
        let held = stored_items(pool, &row).await.len();
        assert_eq!(held, usize::try_from(first).unwrap());
    }
}

/// Phase 4 closing audit A-14 (P9-326): an entry's end is judged by the repository's injected clock, not
/// the database's own time (R-ARCH-8). With the clock past an end that the database's time has not
/// reached, the entry is deleted at the entry; one whose end the clock has not reached stays.
#[tokio::test]
async fn an_entry_ends_by_the_injected_clock() {
    use ro_util::ManualClock;
    use std::sync::Arc;
    // Ends after the database's time of today (2026), before the clock's.
    const PASSED: i64 = 1_900_000_000;
    const CLOCK: i64 = 2_000_000_000;
    const LATER: i64 = 2_100_000_000;
    let (db, repo, row) = setup().await;
    let pool = db.pool();
    for (serial, end) in [(93, PASSED), (94, LATER)] {
        repo.apply_txn(&txn(
            &row,
            vec![ItemOpRecord::Create {
                at: inventory(0),
                item: item(serial, SWORD, 1),
            }],
        ))
        .await
        .unwrap();
        let mut registered = registration(&row, serial);
        if let Some(animal) = registered.animal.as_mut() {
            animal.expires_at = Some(Timestamp::from_second(end).unwrap());
        }
        repo.apply_txn(&registered).await.unwrap();
    }
    assert_eq!(animals(pool, &row).await.len(), 2, "vacuum guard: stored");
    let clock = Arc::new(ManualClock::new(CLOCK * 1000));
    let characters = PgCharacterRepo::with_clock(pool.clone(), clock);
    let entry = characters.load_entry(row.id).await.unwrap().unwrap();
    let read: Vec<i64> = entry.animals.iter().map(|animal| animal.serial).collect();
    assert_eq!(read, [94], "the clock passed the first end");
    let stored: Vec<i64> = animals(pool, &row)
        .await
        .into_iter()
        .map(|(serial, ..)| serial)
        .collect();
    assert_eq!(stored, [94], "deleted by the clock's time");
}

/// K319: the items kept for a buy-back ([`recoverable_item::steps`]) on Postgres, a claim delivered into the My
/// Orders box (F 31073), and what the table refuses: a loss or a deletion that paid gold, no piece, a source
/// outside 1 to 3 (K412 (1), migration game/1001).
#[tokio::test]
async fn a_kept_item_is_listed_by_its_source_and_claimed_once() {
    let (db, repo, row) = setup_in(TestDb::pooled().await).await;
    let other = character(db.pool(), "ItemRepoOther", 0).await;
    let market = ro_db::PgMarketRepo::new(db.pool().clone());
    recoverable_item::steps(
        &repo,
        &market,
        txn(&row, Vec::new()),
        txn(&other, Vec::new()),
        SWORD,
        POTION,
    )
    .await;
    // Migration game/1001 (K412 (1)): 3 is a thrown-away item, which paid nothing; 4 is no source.
    for wrong in [
        "sale_price = 5 WHERE source = 2",
        "sale_price = 5 WHERE source = 3",
        "amount = 0",
        "source = 4",
        "source = 0",
        "price = -1",
    ] {
        let sql = format!("UPDATE game.recoverable_item SET {wrong}");
        let mut savepoint = db.pool().begin().await.unwrap();
        let error = sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&mut *savepoint)
            .await
            .unwrap_err();
        savepoint.rollback().await.unwrap();
        let code = error.as_database_error().and_then(|e| e.code());
        assert_eq!(code.as_deref(), Some("23514"), "{wrong}");
    }
}

/// The SQLSTATE of `sql` run in a savepoint that is rolled back.
async fn refused_with(pool: &PgPool, sql: String) -> Option<String> {
    let mut savepoint = pool.begin().await.unwrap();
    let error = sqlx::query(AssertSqlSafe(sql.clone()))
        .execute(&mut *savepoint)
        .await
        .expect_err(&sql);
    savepoint.rollback().await.unwrap();
    error
        .as_database_error()
        .and_then(|e| e.code())
        .map(|code| code.into_owned())
}

/// K412 (3): the New Year pool of broken items ([`event_broken_item::steps`]) on Postgres, and what the table refuses:
/// a draw without its time or its character, a +1 form that is the broken item, a draw before the break, an
/// occurrence or an item that does not exist, and the deletion of an occurrence that holds a pool (R-DATA-2).
#[tokio::test]
async fn a_broken_item_goes_into_the_pool_and_is_drawn_once() {
    use ro_db::{EventRunRepo, NewEventRun, RunStart};
    let (db, repo, row) = setup().await;
    let other = character(db.pool(), "ItemRepoOther", 0).await;
    // runtime: test support (K81)
    sqlx::raw_sql(AssertSqlSafe(
        "INSERT INTO content.event_definition (event_id, code, name, module, run_mode, priority, \
         rule_override, configuration, configuration_version, row_status, row_basis) \
         VALUES (-9412, 'test_new_year', 'Test', 'seasonal', 'attach', 0, '{}', '{}', 1, 'guessed', 'test')"
            .to_owned(),
    ))
    .execute(db.pool())
    .await
    .unwrap();
    let runs = EventRunRepo::new(db.pool().clone());
    let open = || NewEventRun {
        event: ro_util::EventId(-9412),
        start: RunStart::Admin {
            user: "test".to_owned(),
        },
        zone: None,
        channel: None,
        exclusive_group: None,
        state: 1,
        ends_at: None,
        at: at_time(),
    };
    let run = runs.open(&open()).await.unwrap();
    let other_run = runs.open(&open()).await.unwrap();
    event_broken_item::steps(
        &repo,
        txn(&row, Vec::new()),
        txn(&other, Vec::new()),
        run,
        other_run,
        SWORD,
        POTION,
    )
    .await;
    let count: i64 = sqlx::query_scalar("SELECT count(*) FROM game.event_broken_item")
        .fetch_one(db.pool())
        .await
        .unwrap();
    assert_eq!(count, 2, "vacuum guard: the two drawn rows");
    for wrong in [
        "drawn_at = NULL",
        "drawn_by_character_id = NULL",
        "pool_item_id = broken_item_id",
        "drawn_at = broken_at - INTERVAL '1 second'",
    ] {
        let sql = format!("UPDATE game.event_broken_item SET {wrong}");
        assert_eq!(
            refused_with(db.pool(), sql).await.as_deref(),
            Some("23514"),
            "{wrong}"
        );
    }
    for wrong in [
        "event_run_id = event_run_id + 1000000".to_owned(),
        "pool_item_id = -1".to_owned(),
        "broken_item_id = -1".to_owned(),
        "drawn_by_character_id = -1".to_owned(),
    ] {
        let sql = format!("UPDATE game.event_broken_item SET {wrong}");
        assert_eq!(
            refused_with(db.pool(), sql).await.as_deref(),
            Some("23503"),
            "{wrong}"
        );
    }
    // The key is `ON DELETE RESTRICT` (migration game/1004): Postgres refuses with restrict_violation.
    let delete = format!("DELETE FROM game.event_run WHERE event_run_id = {}", run.0);
    assert_eq!(
        refused_with(db.pool(), delete).await.as_deref(),
        Some("23001"),
        "an occurrence with a pool is never deleted"
    );
}
