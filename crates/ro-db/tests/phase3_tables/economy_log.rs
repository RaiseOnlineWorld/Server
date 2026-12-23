//! `game.economy_log`: the checks and foreign keys on an inserted row.

use super::*;

async fn log_insert(
    pool: &PgPool,
    character: i64,
    kind: i16,
    reason: i16,
    item: Option<i32>,
    amount: Option<i32>,
    gold: Option<i64>,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "INSERT INTO game.economy_log (occurred_at, character_id, kind, reason, item_id, amount, \
         gold_delta) VALUES (now(), $1, $2, $3, $4, $5, $6)",
    )
    .bind(character)
    .bind(kind)
    .bind(reason)
    .bind(item)
    .bind(amount)
    .bind(gold)
    .execute(pool)
    .await
    .map(|_| ())
}

#[tokio::test]
async fn economy_log_refuses_a_row_without_character() {
    let (db, row) = character().await;
    log_insert(db.pool(), row.id.0, GOLD, 5, None, None, Some(-10))
        .await
        .unwrap();
    drop(db);
    let db = TestDb::tx().await;
    assert_refused(
        log_insert(db.pool(), 987_654_321, GOLD, 5, None, None, Some(-10)).await,
        FOREIGN_KEY_VIOLATION,
        "economy_log_character_id_fkey",
        "unknown character",
    );
}

#[tokio::test]
async fn economy_log_refuses_an_unknown_item() {
    let (db, row) = character().await;
    assert_refused(
        log_insert(
            db.pool(),
            row.id.0,
            ITEM,
            2,
            Some(UNKNOWN_ITEM_ID),
            Some(1),
            None,
        )
        .await,
        FOREIGN_KEY_VIOLATION,
        "economy_log_item_id_fkey",
        "unknown item",
    );
}

#[tokio::test]
async fn economy_log_kind_and_reason_are_stored() {
    let (db, row) = character().await;
    seed_item(db.pool()).await;
    let pool = db.pool();
    log_insert(pool, row.id.0, ITEM, 2, Some(ITEM_ID), Some(3), None)
        .await
        .unwrap();
    log_insert(pool, row.id.0, GOLD, 5, None, None, Some(-300))
        .await
        .unwrap();
    log_insert(pool, row.id.0, ITEM, 1001, Some(ITEM_ID), Some(1), None)
        .await
        .unwrap();
    let rows: Vec<(i16, i16, Option<i32>, Option<i64>)> = sqlx::query_as(
        "SELECT kind, reason, amount, gold_delta FROM game.economy_log \
         WHERE character_id = $1 ORDER BY log_id",
    )
    .bind(row.id.0)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        rows,
        vec![
            (1, 2, Some(3), None),
            (2, 5, None, Some(-300)),
            (1, 1001, Some(1), None)
        ]
    );
    drop(db);
    // A kind outside 1 to 5 (3 Cash and 4 Action Points since game 0051, 5 an order given away since
    // game 0093).
    // Postgres applies the CHECKs in name order, so the kind check answers before the payload
    // check, which this row breaks too.
    let (db, row) = character().await;
    assert_refused(
        log_insert(db.pool(), row.id.0, 6, 5, None, None, Some(1)).await,
        CHECK_VIOLATION,
        "economy_log_kind_check",
        "kind 6",
    );
    drop(db);
    // A row about an order names it and no value.
    for (what, gold) in [
        ("kind 5 with gold", Some(1)),
        ("kind 5 without an order", None),
    ] {
        let (db, row) = character().await;
        assert_refused(
            log_insert(db.pool(), row.id.0, 5, 1008, None, None, gold).await,
            CHECK_VIOLATION,
            "economy_log_payload_check",
            what,
        );
    }
    // A Cash row carries `currency_delta`, never a gold change.
    let (db, row) = character().await;
    assert_refused(
        log_insert(db.pool(), row.id.0, 3, 1006, None, None, Some(-500)).await,
        CHECK_VIOLATION,
        "economy_log_payload_check",
        "kind 3 with gold",
    );
}

#[tokio::test]
async fn economy_log_item_row_needs_a_non_zero_signed_amount() {
    let (db, row) = character().await;
    seed_item(db.pool()).await;
    // gained and removed rows are accepted
    log_insert(db.pool(), row.id.0, ITEM, 2, Some(ITEM_ID), Some(2), None)
        .await
        .unwrap();
    log_insert(db.pool(), row.id.0, ITEM, 4, Some(ITEM_ID), Some(-2), None)
        .await
        .unwrap();
    drop(db);
    for (what, kind, item, amount, gold) in [
        ("zero amount", ITEM, Some(ITEM_ID), Some(0), None),
        ("no amount", ITEM, Some(ITEM_ID), None, None),
        ("no item", ITEM, None, Some(1), None),
        ("gold row without a gold delta", GOLD, None, None, None),
    ] {
        let (db, row) = character().await;
        seed_item(db.pool()).await;
        assert_refused(
            log_insert(db.pool(), row.id.0, kind, 5, item, amount, gold).await,
            CHECK_VIOLATION,
            "economy_log_payload_check",
            what,
        );
    }
}

#[tokio::test]
async fn economy_log_counterpart_is_kind_and_id() {
    let (db, row) = character().await;
    let pool = db.pool();
    sqlx::query(
        "INSERT INTO game.economy_log (occurred_at, character_id, kind, reason, gold_delta, \
         counterpart_kind, counterpart_id) VALUES (now(), $1, 2, 5, -5, 1, 4242), \
         (now(), $1, 2, 7, 5, 3, NULL)",
    )
    .bind(row.id.0)
    .execute(pool)
    .await
    .unwrap();
    let rows: Vec<(Option<i16>, Option<i64>)> = sqlx::query_as(
        "SELECT counterpart_kind, counterpart_id FROM game.economy_log WHERE character_id = $1 \
         ORDER BY log_id",
    )
    .bind(row.id.0)
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(rows, vec![(Some(1), Some(4242)), (Some(3), None)]);
    // no text column named counterpart remains
    let n: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM information_schema.columns WHERE table_schema = 'game' \
         AND table_name = 'economy_log' AND column_name = 'counterpart'",
    )
    .fetch_one(pool)
    .await
    .unwrap();
    assert_eq!(n, 0);
}

/// G-P3-25 (game 0048): the rows the typed writer cannot build are refused by the table as well. Each
/// differs in one value from a row that is accepted.
#[tokio::test]
async fn economy_log_refuses_the_malformed_rows_its_writer_cannot_build() {
    /// The columns after `occurred_at` and `character_id`.
    #[derive(Clone, Copy, Debug)]
    struct Row {
        kind: i16,
        reason: i16,
        serial: Option<i64>,
        item: Option<i32>,
        amount: Option<i32>,
        gold: Option<i64>,
        counterpart: (Option<i16>, Option<i64>),
    }
    async fn insert(pool: &PgPool, character: i64, row: Row) -> Result<(), sqlx::Error> {
        sqlx::query(
            "INSERT INTO game.economy_log (occurred_at, character_id, kind, reason, item_serial, \
             item_id, amount, gold_delta, counterpart_kind, counterpart_id) \
             VALUES (now(), $1, $2, $3, $4, $5, $6, $7, $8, $9)",
        )
        .bind(character)
        .bind(row.kind)
        .bind(row.reason)
        .bind(row.serial)
        .bind(row.item)
        .bind(row.amount)
        .bind(row.gold)
        .bind(row.counterpart.0)
        .bind(row.counterpart.1)
        .execute(pool)
        .await
        .map(|_| ())
    }
    let item = Row {
        kind: ITEM,
        reason: 3,
        serial: Some(77),
        item: Some(ITEM_ID),
        amount: Some(2),
        gold: None,
        counterpart: (Some(5), Some(4242)),
    };
    let gold = Row {
        kind: GOLD,
        reason: 1,
        serial: None,
        item: None,
        amount: None,
        gold: Some(-5),
        counterpart: (Some(5), Some(4242)),
    };
    let (db, row) = character().await;
    seed_item(db.pool()).await;
    for accepted in [
        item,
        gold,
        Row { reason: 0, ..gold },
        Row {
            counterpart: (Some(3), None),
            ..item
        },
        Row {
            counterpart: (None, None),
            ..gold
        },
        Row {
            serial: None,
            ..item
        },
    ] {
        insert(db.pool(), row.id.0, accepted)
            .await
            .unwrap_or_else(|e| panic!("{accepted:?}: {e}"));
    }
    drop(db);
    for (what, malformed) in [
        (
            "an item row that changes gold",
            Row {
                gold: Some(5),
                ..item
            },
        ),
        (
            "a gold row with an amount",
            Row {
                amount: Some(1),
                ..gold
            },
        ),
        (
            "a gold row with an item",
            Row {
                item: Some(ITEM_ID),
                ..gold
            },
        ),
        (
            "a gold row with a serial",
            Row {
                serial: Some(77),
                ..gold
            },
        ),
        (
            "an item row with a counterpart id alone",
            Row {
                counterpart: (None, Some(4242)),
                ..item
            },
        ),
        (
            "a gold row with a counterpart id alone",
            Row {
                counterpart: (None, Some(4242)),
                ..gold
            },
        ),
        (
            "an item row with a negative reason",
            Row { reason: -1, ..item },
        ),
        (
            "a gold row with a negative reason",
            Row { reason: -1, ..gold },
        ),
    ] {
        let (db, row) = character().await;
        seed_item(db.pool()).await;
        assert_refused(
            insert(db.pool(), row.id.0, malformed).await,
            CHECK_VIOLATION,
            "economy_log_payload_check",
            what,
        );
    }
}
