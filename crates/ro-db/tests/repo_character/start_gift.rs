//! P9-306 (K284): the gift of a new character (its start gold and its start items) is logged in
//! `game.economy_log` in the creation transaction: one gold row and one row per created item, all
//! with the reason the grant names, at the character's `created_at`, without a counterpart.

use super::*;
use ro_db::{EconomyLogRow, PgEconomyLog, ReasonCode};

/// `ServerEconomyReason::NewCharacterGift` (catalog/enums/server/economy.toml).
const NEW_CHARACTER_GIFT: u16 = 1009;

/// `economy_log.kind` of an item row and of a gold row (`economy_log.md` section 2).
const KIND_ITEM: i16 = 1;
const KIND_GOLD: i16 = 2;

fn gift_reason() -> ReasonCode {
    ReasonCode::new(NEW_CHARACTER_GIFT).unwrap()
}

/// kind, reason, serial, item, amount, gold change, currency change, counterpart kind and id
type Logged = (
    i16,
    i16,
    Option<i64>,
    Option<i32>,
    Option<i32>,
    Option<i64>,
    Option<i64>,
    Option<i16>,
    Option<i64>,
);

fn logged(row: &EconomyLogRow) -> Logged {
    (
        row.kind,
        row.reason,
        row.item_serial,
        row.item_id,
        row.amount,
        row.gold_delta,
        row.currency_delta,
        row.counterpart_kind,
        row.counterpart_id,
    )
}

async fn every_row_count(db: &TestDb) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game.economy_log")
        .fetch_one(db.pool())
        .await
        .unwrap()
}

/// A seeded database with the content rows of [`grant`]'s items and shortcut.
async fn gift_db() -> TestDb {
    let db = seeded_db().await;
    insert_content_row(&db, "item", "item_id", i64::from(POTION)).await;
    insert_content_row(&db, "item", "item_id", i64::from(ARMOR)).await;
    insert_content_row(&db, "magic", "magic_id", i64::from(SKILL)).await;
    db
}

#[tokio::test]
async fn the_start_gift_is_logged_as_one_gold_row_and_one_row_per_item() {
    let db = gift_db().await;
    // Vacuum guard: the database starts without a log row.
    assert_eq!(every_row_count(&db).await, 0);
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut new = new_character(a.id, "Dabrin", KARUS);
    new.start = grant(10);
    new.start.gift_reason = Some(gift_reason());
    let row = repo.create(&new).await.unwrap();
    let rows = PgEconomyLog::new(db.pool().clone())
        .rows_of(row.id)
        .await
        .unwrap();
    let reason = i16::try_from(NEW_CHARACTER_GIFT).unwrap();
    assert_eq!(
        rows.iter().map(logged).collect::<Vec<_>>(),
        [
            (
                KIND_GOLD,
                reason,
                None,
                None,
                None,
                Some(1000),
                None,
                None,
                None
            ),
            (
                KIND_ITEM,
                reason,
                Some(10),
                Some(POTION),
                Some(30),
                None,
                None,
                None,
                None
            ),
            (
                KIND_ITEM,
                reason,
                Some(11),
                Some(ARMOR),
                Some(1),
                None,
                None,
                None,
                None
            ),
        ]
    );
    assert!(
        rows.iter().all(|r| r.character == row.id),
        "every row is the new character's"
    );
    assert!(
        rows.iter().all(|r| r.occurred_at == row.created_at),
        "the rows carry the character's creation time"
    );
    // The account's bank money of the first character is no carried gold: no row names it.
    assert_eq!(bank_money(&db, a.id).await, 700);
    assert_eq!(every_row_count(&db).await, 3);
}

#[tokio::test]
async fn a_failed_creation_leaves_no_gift_row() {
    let db = gift_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    let mut first = new_character(a.id, "Dabrin", KARUS);
    first.start = grant(10);
    first.start.gift_reason = Some(gift_reason());
    repo.create(&first).await.unwrap();
    // Vacuum guard: the logged creation wrote its three rows.
    assert_eq!(every_row_count(&db).await, 3);

    // The shortcut is written after the gift's rows: a skill without a content row fails the
    // creation there, and the rows go with it.
    let mut late = new_character(a.id, "Late", KARUS);
    late.start = grant(20);
    late.start.gift_reason = Some(gift_reason());
    late.start.shortcuts[0].magic_id = SKILL + 1;
    assert!(matches!(
        repo.create(&late).await,
        Err(CreateCharacterError::Db(_))
    ));
    // A serial in use fails it before them.
    let mut taken = new_character(a.id, "Taken", KARUS);
    taken.start = grant(11);
    taken.start.gift_reason = Some(gift_reason());
    assert!(matches!(
        repo.create(&taken).await,
        Err(CreateCharacterError::InvalidValue("item_serial"))
    ));

    assert_eq!(every_row_count(&db).await, 3);
    let serials: Vec<Option<i64>> =
        sqlx::query_scalar("SELECT item_serial FROM game.economy_log ORDER BY log_id")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(serials, [None, Some(10), Some(11)]);
    let names: Vec<String> = sqlx::query_scalar("SELECT name FROM game.character ORDER BY name")
        .fetch_all(db.pool())
        .await
        .unwrap();
    assert_eq!(names, ["Dabrin"]);
}

#[tokio::test]
async fn a_gift_of_nothing_and_an_unlogged_grant_write_no_row() {
    let db = gift_db().await;
    let a = account(&db, "Ali").await;
    let repo = PgCharacterRepo::new(db.pool().clone());
    // A reason, but no gold and no item: nothing moved, so no row (the log never holds a 0).
    let mut empty = new_character(a.id, "Empty", KARUS);
    empty.start.gift_reason = Some(gift_reason());
    let empty_row = repo.create(&empty).await.unwrap();
    // A grant without a reason is not logged (the test characters of other tests).
    let mut quiet = new_character(a.id, "Quiet", KARUS);
    quiet.start = grant(10);
    let quiet_row = repo.create(&quiet).await.unwrap();
    // Vacuum guard: both were created, the second with its gold.
    assert_eq!(quiet_row.gold, 1000);
    let log = PgEconomyLog::new(db.pool().clone());
    assert!(log.rows_of(empty_row.id).await.unwrap().is_empty());
    assert!(log.rows_of(quiet_row.id).await.unwrap().is_empty());
    assert_eq!(every_row_count(&db).await, 0);
}
