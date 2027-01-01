//! The account bank in the item repository (plan Phase 4 Task 8; K57, K132 Q2; spec 11.4): the slots of
//! container 5 belong to the account, so every character of it loads them and any of them moves them,
//! each change in one database transaction conditional on what the server expects. The steps run on
//! Postgres and on the memory repository, which must agree.
//!
//! The races of two characters (`bank_repo/races.rs`) need real commits and several connections, so
//! they lease a pool database (`TestDb::pooled`), as do the steps, which provoke several refusals.
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "bank_repo/account_email.rs"]
mod account_email;
#[path = "bank_repo/cash_gift.rs"]
mod cash_gift;
#[path = "bank_repo/cash_shop.rs"]
mod cash_shop;
#[path = "bank_repo/panel.rs"]
mod panel;
#[path = "bank_repo/races.rs"]
mod races;
#[path = "bank_repo/refused_gift.rs"]
mod refused_gift;
#[path = "bank_repo/seal.rs"]
mod seal;
#[path = "bank_repo/shop_box.rs"]
mod shop_box;
#[path = "bank_repo/trade.rs"]
mod trade;
#[path = "bank_repo/two_factor.rs"]
mod two_factor;

use std::num::NonZeroI64;
use std::sync::Arc;

use glam::Vec3;
use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    AccountRepo, Appearance, BANK_CONTAINER, CharacterRepo, CharacterRow, CharacterSnapshot,
    EconomyLogEntry, GoldChange, ItemDecrement, ItemDuration, ItemOpRecord, ItemRepo,
    ItemRepoError, ItemRune, ItemTxnRecord, MORPH_ARRAY_LEN, MemAccountRepo, MemCharacterRepo,
    NewCharacter, NewItemRow, PasswordHash, PgAccountRepo, PgCharacterRepo, PgItemRepo, PgPool,
    Place, ReasonCode, StartGrant,
};
use ro_util::{AccountId, CharacterId, ManualClock};
use sqlx::AssertSqlSafe;

/// Test content rows (not the real tables).
const KARUS: i32 = 1;
const RACE: i32 = 12;
const CLASS: i32 = 101;
const ZONE: i32 = 7000;
const POTION: i32 = 930_001;
const SWORD: i32 = 930_002;

const INVENTORY: i16 = 2;
/// `EGoldLossType::Banka`.
const REASON_BANK_GOLD: u16 = 3;
/// The gold cap the tests pass.
const CAP: i64 = 1_000;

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
        item_row(pool, item).await;
    }
}

/// A row of `content.item` for `item`: every NOT NULL column with its zero value, the key set.
async fn item_row(pool: &PgPool, item: i32) {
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

fn new_character(account: AccountId, name: &str, gold: i64) -> NewCharacter {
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
        start: StartGrant {
            gold,
            ..StartGrant::default()
        },
        guessed_fields: vec![],
    }
}

/// Three characters that carry 100 gold: two of one account, one of another.
struct Cast {
    first: CharacterRow,
    second: CharacterRow,
    stranger: CharacterRow,
}

async fn cast(accounts: &impl AccountRepo, characters: &impl CharacterRepo) -> Cast {
    // A well-formed Argon2id string that hashes nothing (a fixture, not a credential).
    let hash =
        PasswordHash::new("$argon2id$v=19$m=19456,t=2,p=1$c2FsdHNhbHRzYWx0$Zml4dHVyZWZpeHR1cmU")
            .unwrap();
    let shared = accounts.create("BankOwner", &hash).await.unwrap().id;
    let other = accounts.create("BankStranger", &hash).await.unwrap().id;
    Cast {
        first: characters
            .create(&new_character(shared, "BankHeroA", 100))
            .await
            .unwrap(),
        second: characters
            .create(&new_character(shared, "BankHeroB", 100))
            .await
            .unwrap(),
        stranger: characters
            .create(&new_character(other, "BankHeroC", 100))
            .await
            .unwrap(),
    }
}

fn inventory(slot_number: i32) -> Place {
    Place {
        container: INVENTORY,
        slot_number,
    }
}

fn bank(slot_number: i32) -> Place {
    Place {
        container: BANK_CONTAINER.0,
        slot_number,
    }
}

fn item(serial: i64, item_id: i32, amount: i32) -> NewItemRow {
    NewItemRow {
        serial,
        item_id,
        amount,
        duration: 7,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 0,
        is_test_shop_item: false,
        runes: [ItemRune::default(); 4],
    }
}

fn txn(character: CharacterId, ops: Vec<ItemOpRecord>) -> ItemTxnRecord {
    ItemTxnRecord {
        bank_gold: None,
        seal_password: None,
        service: None,
        awake: None,
        animal: None,
        helper: None,
        carried: Vec::new(),
        character,
        ops,
        gold: None,
        log: Vec::new(),
        counterpart: None,
        occurred_at: Timestamp::from_second(1_800_000_000).unwrap(),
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

fn change(delta: i64) -> Option<GoldChange> {
    Some(GoldChange {
        delta: NonZeroI64::new(delta).unwrap(),
        cap: CAP,
    })
}

/// `delta` gold of the bank into (above 0) or out of (below 0) the hands of `character`.
fn bank_gold(character: CharacterId, delta: i64) -> ItemTxnRecord {
    ItemTxnRecord {
        gold: change(delta),
        bank_gold: change(-delta),
        log: vec![EconomyLogEntry::Gold {
            delta: NonZeroI64::new(delta).unwrap(),
            reason: ReasonCode::new(REASON_BANK_GOLD).unwrap(),
        }],
        ..txn(character, Vec::new())
    }
}

fn moved(serial: i64, from: Place, to: Place) -> ItemOpRecord {
    ItemOpRecord::Move { serial, from, to }
}

/// What an entry of `character` loads: its gold, the bank's gold, and the items as (serial,
/// container, slot, amount).
async fn entry(
    characters: &impl CharacterRepo,
    character: CharacterId,
) -> (i64, i64, Vec<(i64, i16, i32, i32)>) {
    let entry = characters.load_entry(character).await.unwrap().unwrap();
    (
        entry.row.gold,
        entry.bank_money,
        entry
            .items
            .iter()
            .map(|i| (i.serial, i.container, i.slot_number, i.amount))
            .collect(),
    )
}

#[track_caller]
fn conflict(result: Result<(), ItemRepoError>) {
    assert!(
        matches!(result, Err(ItemRepoError::Conflict(_))),
        "expected a conflict, got {result:?}"
    );
}

/// The bank's life in one account: deposited by the first character, seen and taken by the second,
/// split, merged, swapped, never reached by another account.
async fn item_steps(items: &impl ItemRepo, repo: &impl CharacterRepo, c: &Cast) {
    let (a, b, stranger) = (c.first.id, c.second.id, c.stranger.id);
    items
        .apply_txn(&txn(
            a,
            vec![
                ItemOpRecord::Create {
                    at: inventory(0),
                    item: item(11, POTION, 40),
                },
                ItemOpRecord::Create {
                    at: inventory(1),
                    item: item(12, SWORD, 1),
                },
            ],
        ))
        .await
        .unwrap();

    // Deposits: the sword whole into the last slot, 15 of the potions as a new stack. The three
    // potions used in memory are carried first.
    items
        .apply_txn(&txn(a, vec![moved(12, inventory(1), bank(159))]))
        .await
        .unwrap();
    items
        .apply_txn(&ItemTxnRecord {
            carried: vec![ItemDecrement {
                at: inventory(0),
                serial: 11,
                by: 3,
            }],
            ..txn(
                a,
                vec![
                    ItemOpRecord::SetAmount {
                        at: inventory(0),
                        serial: 11,
                        from: 37,
                        to: 22,
                    },
                    ItemOpRecord::Create {
                        at: bank(4),
                        item: item(13, POTION, 15),
                    },
                ],
            )
        })
        .await
        .unwrap();
    assert_eq!(
        entry(repo, a).await.2,
        [(11, 2, 0, 22), (13, 5, 4, 15), (12, 5, 159, 1)]
    );
    // The account's other character sees the bank, not the inventory; a stranger sees neither.
    assert_eq!(entry(repo, b).await.2, [(13, 5, 4, 15), (12, 5, 159, 1)]);
    assert!(entry(repo, stranger).await.2.is_empty());

    // Another account reaches nothing of it, whatever it names.
    conflict(
        items
            .apply_txn(&txn(stranger, vec![moved(12, bank(159), inventory(0))]))
            .await,
    );
    conflict(
        items
            .apply_txn(&txn(
                stranger,
                vec![ItemOpRecord::Delete {
                    at: bank(4),
                    serial: 13,
                    amount: 15,
                }],
            ))
            .await,
    );
    conflict(
        items
            .apply_txn(&txn(
                stranger,
                vec![ItemOpRecord::SetAmount {
                    at: bank(4),
                    serial: 13,
                    from: 15,
                    to: 16,
                }],
            ))
            .await,
    );

    // The second character takes the sword; the first one's stale withdrawal is refused.
    items
        .apply_txn(&txn(b, vec![moved(12, bank(159), inventory(6))]))
        .await
        .unwrap();
    conflict(
        items
            .apply_txn(&txn(a, vec![moved(12, bank(159), inventory(6))]))
            .await,
    );
    // Nor does the bank take an item of the other character's inventory.
    conflict(
        items
            .apply_txn(&txn(a, vec![moved(12, inventory(6), bank(0))]))
            .await,
    );
    // A slot of the bank holds one item.
    conflict(
        items
            .apply_txn(&txn(b, vec![moved(12, inventory(6), bank(4))]))
            .await,
    );

    // Two bank slots change places; then the whole bank stack joins the inventory's.
    items
        .apply_txn(&txn(b, vec![moved(12, inventory(6), bank(5))]))
        .await
        .unwrap();
    items
        .apply_txn(&txn(
            a,
            vec![ItemOpRecord::Swap {
                a: (bank(4), 13),
                b: (bank(5), 12),
            }],
        ))
        .await
        .unwrap();
    assert_eq!(entry(repo, b).await.2, [(12, 5, 4, 1), (13, 5, 5, 15)]);
    items
        .apply_txn(&txn(
            a,
            vec![
                ItemOpRecord::SetAmount {
                    at: inventory(0),
                    serial: 11,
                    from: 22,
                    to: 37,
                },
                ItemOpRecord::Delete {
                    at: bank(5),
                    serial: 13,
                    amount: 15,
                },
            ],
        ))
        .await
        .unwrap();
    assert_eq!(entry(repo, a).await.2, [(11, 2, 0, 37), (12, 5, 4, 1)]);

    // A serial in the bank is taken for everybody.
    let taken = items
        .apply_txn(&txn(
            stranger,
            vec![ItemOpRecord::Create {
                at: inventory(0),
                item: item(12, SWORD, 1),
            }],
        ))
        .await;
    assert!(
        matches!(taken, Err(ItemRepoError::SerialTaken(12))),
        "{taken:?}"
    );
    // A character save writes nothing in the bank.
    repo.save_snapshot(&snapshot(&c.first)).await.unwrap();
    assert_eq!(entry(repo, a).await.2, [(11, 2, 0, 37), (12, 5, 4, 1)]);
    let loaded = repo.load_entry(a).await.unwrap().unwrap();
    assert_eq!(
        loaded.items.iter().map(|i| i.duration).collect::<Vec<_>>(),
        [7, 7],
        "the save's duration of the banked sword was skipped"
    );
}

/// A save that names the banked sword (slot 4): a duration and a decrement.
fn snapshot(row: &CharacterRow) -> CharacterSnapshot {
    CharacterSnapshot {
        id: row.id,
        zone_id: row.zone_id,
        channel: row.channel,
        position: row.position.as_vec3(),
        rotation_yaw: row.rotation_yaw,
        level: row.level,
        experience: row.experience,
        writes_level_and_experience: true,
        health: row.health,
        mana: row.mana,
        appearance: row.appearance.clone(),
        game_total_seconds: 1,
        logged_out_at: None,
        shortcuts: None,
        saved_skills: None,
        professions: None,
        progress: None,
        item_durations: vec![ItemDuration {
            serial: 12,
            duration: 99,
        }],
        item_rune_flags: Vec::new(),
        item_decrements: vec![ItemDecrement {
            at: bank(4),
            serial: 12,
            by: 1,
        }],
        premiums: None,
        helper: None,
        auto_loot: None,
        hides_equipment_info: None,
        points: None,
        quests: ro_db::QuestSave::default(),
        settled_rewards: Vec::new(),
    }
}

/// Gold between the hands and the bank: both balances in one transaction, inside 0 ..= cap.
async fn gold_steps(items: &impl ItemRepo, repo: &impl CharacterRepo, c: &Cast) {
    let (a, b, stranger) = (c.first.id, c.second.id, c.stranger.id);
    let balances = async |id| {
        let (gold, bank, _) = entry(repo, id).await;
        (gold, bank)
    };
    items.apply_txn(&bank_gold(a, -60)).await.unwrap();
    assert_eq!(balances(a).await, (40, 60));
    assert_eq!(balances(b).await, (100, 60), "the bank is the account's");
    assert_eq!(balances(stranger).await, (100, 0));
    items.apply_txn(&bank_gold(b, 25)).await.unwrap();
    assert_eq!(balances(b).await, (125, 35));
    // More than the hands or the bank hold: nothing moves on either side.
    conflict(items.apply_txn(&bank_gold(a, -41)).await);
    conflict(items.apply_txn(&bank_gold(a, 36)).await);
    conflict(items.apply_txn(&bank_gold(stranger, 1)).await);
    assert_eq!(balances(a).await, (40, 35));
    // Neither side passes the cap: a bank of 35 takes 965 and not one more.
    let over = ItemTxnRecord {
        bank_gold: change(CAP - 34),
        ..txn(a, Vec::new())
    };
    conflict(items.apply_txn(&over).await);
    let full = ItemTxnRecord {
        bank_gold: change(CAP - 35),
        ..txn(a, Vec::new())
    };
    items.apply_txn(&full).await.unwrap();
    assert_eq!(balances(a).await, (40, CAP));
    // A failing item change takes the gold with it.
    conflict(
        items
            .apply_txn(&ItemTxnRecord {
                ops: vec![moved(999, bank(0), inventory(9))],
                ..bank_gold(a, 10)
            })
            .await,
    );
    assert_eq!(balances(a).await, (40, CAP));
}

async fn pg() -> (TestDb, PgItemRepo, PgCharacterRepo, Cast) {
    let db = TestDb::pooled().await;
    let pool = db.pool().clone();
    seed(&pool).await;
    let characters = PgCharacterRepo::new(pool.clone());
    let cast = cast(&PgAccountRepo::new(pool.clone()), &characters).await;
    (db, PgItemRepo::new(pool), characters, cast)
}

async fn memory() -> (MemCharacterRepo, Cast) {
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let characters = MemCharacterRepo::new(accounts.clone(), clock);
    let cast = cast(accounts.as_ref(), &characters).await;
    (characters, cast)
}

#[tokio::test]
async fn every_character_of_the_account_moves_the_bank_items_and_nobody_else() {
    let (_db, items, characters, cast) = pg().await;
    item_steps(&items, &characters, &cast).await;
}

#[tokio::test]
async fn the_memory_repository_keeps_the_same_bank_items() {
    let (repo, cast) = memory().await;
    item_steps(&repo, &repo, &cast).await;
}

#[tokio::test]
async fn bank_gold_moves_between_both_balances_in_one_transaction() {
    let (db, items, characters, cast) = pg().await;
    gold_steps(&items, &characters, &cast).await;
    // One gold row per committed move, with the change of the carried gold (economy_log.md).
    let rows: Vec<(i64, i16, i64)> = sqlx::query_as(
        "SELECT character_id, reason, gold_delta FROM game.economy_log ORDER BY log_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(rows, [(cast.first.id.0, 3, -60), (cast.second.id.0, 3, 25)]);
}

#[tokio::test]
async fn the_memory_repository_moves_bank_gold_the_same_way() {
    let (repo, cast) = memory().await;
    gold_steps(&repo, &repo, &cast).await;
    assert_eq!(repo.all_economy_log().len(), 2);
}

/// A bank change of a deleted or unknown character is a conflict: no account, no bank.
#[tokio::test]
async fn a_character_without_an_account_row_reaches_no_bank() {
    let (_db, items, _, _) = pg().await;
    conflict(
        items
            .apply_txn(&ItemTxnRecord {
                gold: None,
                ..bank_gold(CharacterId(987_654), 1)
            })
            .await,
    );
}
