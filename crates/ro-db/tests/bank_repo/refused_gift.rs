//! A gift its recipient refuses, the limit on waiting gifts (K223 (2)), and what an order keeps of the
//! product it was bought as (G-P4-182); Phase 8 Task 12.

use ro_db::{
    AccountEventKind, AccountEventSource, CashLine, CashPurchase, CashShopError, GiftRefusal,
    ItemRepo, ItemRepoError, OrderState, PgAccountEvents, PgAccountPanel, PgCashShop, PgItemRepo,
    PgPool, ReasonCode, ShopOrderLine, WAITING_GIFTS_LIMIT,
};
use ro_util::AccountId;

use super::cash_gift::gift;
use super::cash_shop::{
    PRICE, PRODUCT, at, buy, cash_rows, delivery, line, order_count, purchase, set_cash,
};
use super::{Cast, POTION, SWORD, item_row, pg, txn};

/// `ServerEconomyReason::CashShopGift` and `EconomyCounterpartKind::CashShopOrder`.
const GIFT_REASON: u16 = 1008;
const ORDER_COUNTERPART: u8 = 8;

fn refusal(account: AccountId, order: i64) -> GiftRefusal {
    GiftRefusal {
        account,
        order,
        currency: 1,
        reason: ReasonCode::new(GIFT_REASON).unwrap(),
        counterpart_kind: ORDER_COUNTERPART,
        source: AccountEventSource::Panel,
        at: at(),
    }
}

/// A gift of the first account that waits for the stranger; the giver has 0 Cash left.
async fn given(pool: &PgPool, c: &Cast) -> i64 {
    set_cash(pool, c.first.account, PRICE).await;
    let one = CashPurchase {
        lines: vec![line(PRODUCT, PRICE, 1, false)],
        ..gift(c, None)
    };
    buy(&PgCashShop::new(pool.clone()), &one).await
}

#[tokio::test]
async fn a_refused_gift_pays_the_giver_once() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (giver, recipient) = (c.first.account, c.stranger.account);
    let order = given(&pool, &c).await;
    // Neither the giver nor an unknown order: only the recipient refuses.
    for (account, order) in [(giver, order), (recipient, order + 1)] {
        let refused = shop.refuse_gift(&refusal(account, order)).await;
        assert!(
            matches!(refused, Err(CashShopError::NotWaiting)),
            "{refused:?}"
        );
    }
    assert_eq!(shop.cash(giver).await.unwrap(), Some(0));

    shop.refuse_gift(&refusal(recipient, order)).await.unwrap();
    let again = shop.refuse_gift(&refusal(recipient, order)).await;
    assert!(matches!(again, Err(CashShopError::NotWaiting)), "{again:?}");
    assert_eq!(shop.cash(giver).await.unwrap(), Some(PRICE));
    assert_eq!(shop.cash(recipient).await.unwrap(), Some(0));
    let deltas: Vec<i64> = cash_rows(&pool, c.first.id)
        .await
        .iter()
        .map(|row| row.2)
        .collect();
    assert_eq!(deltas, [-PRICE, PRICE], "paid and returned");

    // Both sides see it; it waits nowhere any more.
    let panel = PgAccountPanel::new(pool.clone());
    for account in [giver, recipient] {
        let (orders, is_more) = panel.orders(account, 0).await.unwrap();
        assert_eq!((orders.len(), is_more), (1, false));
        assert_eq!(orders[0].state, OrderState::Refused);
        assert!(shop.orders(account).await.unwrap()[0].is_refused);
    }
    assert!(panel.waiting_gifts(recipient).await.unwrap().0.is_empty());
    let events = PgAccountEvents::new(pool.clone())
        .for_owner(recipient, 10)
        .await
        .unwrap();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].kind, AccountEventKind::GiftRefused);
}

/// P9-586: a closed or banned recipient refuses nothing (its panel session may outlive the ban): the giver
/// is not paid back and the gift still waits.
#[tokio::test]
async fn a_closed_recipient_refuses_nothing() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (giver, recipient) = (c.first.account, c.stranger.account);
    let order = given(&pool, &c).await;
    sqlx::query("UPDATE game.account SET status = 'closed' WHERE account_id = $1")
        .bind(recipient.0)
        .execute(&pool)
        .await
        .unwrap();
    let refused = shop.refuse_gift(&refusal(recipient, order)).await;
    assert!(
        matches!(refused, Err(CashShopError::AccountClosed)),
        "{refused:?}"
    );
    assert_eq!(shop.cash(giver).await.unwrap(), Some(0));
    sqlx::query("UPDATE game.account SET status = 'active' WHERE account_id = $1")
        .bind(recipient.0)
        .execute(&pool)
        .await
        .unwrap();
    shop.refuse_gift(&refusal(recipient, order)).await.unwrap();
    assert_eq!(
        shop.cash(giver).await.unwrap(),
        Some(PRICE),
        "vacuum guard: the open recipient refuses"
    );
}

#[tokio::test]
async fn an_own_order_cannot_be_refused_for_cash() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, PRICE).await;
    let order = buy(&shop, &purchase(account, c.first.id, false)).await;
    let refused = shop.refuse_gift(&refusal(account, order)).await;
    assert!(
        matches!(refused, Err(CashShopError::NotWaiting)),
        "{refused:?}"
    );
    assert_eq!(shop.cash(account).await.unwrap(), Some(0));
}

/// Refusing and sending the same gift at once: the gift is in the game, or the Cash is back, never both
/// and never neither.
#[tokio::test]
async fn refuse_and_send_at_once_have_one_winner() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let rounds = 12;
    let mut returned = 0;
    for _ in 0..rounds {
        let order = given(&pool, &c).await;
        let (shop, items) = (PgCashShop::new(pool.clone()), PgItemRepo::new(pool.clone()));
        let mut record = txn(c.stranger.id, Vec::new());
        record.shop_order = Some(delivery(order, c.stranger.account));
        let refusing = refusal(c.stranger.account, order);
        let (refused, sent) = tokio::join!(shop.refuse_gift(&refusing), items.apply_txn(&record));
        let cash = shop.cash(c.first.account).await.unwrap();
        match (refused, sent) {
            (Ok(()), Err(ItemRepoError::Conflict(_))) => {
                assert_eq!(cash, Some(PRICE));
                returned += 1;
            }
            (Err(CashShopError::NotWaiting), Ok(())) => assert_eq!(cash, Some(0)),
            other => panic!("{other:?}"),
        }
    }
    let written: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM game.cash_shop_order WHERE refused_at IS NOT NULL",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(written, returned);
    assert_eq!(order_count(&pool, c.first.account).await, rounds);
}

/// Gifts both ways and their refusals, all at once: no deadlock, and the Cash of both accounts and what
/// waits add up.
#[tokio::test]
async fn gifts_and_refusals_that_cross_keep_the_books() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (first, other) = (c.first.account, c.stranger.account);
    let back = CashPurchase {
        recipient: Some(ro_db::GiftRecipient {
            account: first,
            character: c.first.id,
            message: None,
        }),
        ..purchase(other, c.stranger.id, false)
    };
    let there = CashPurchase {
        lines: vec![line(PRODUCT, PRICE, 1, false)],
        ..gift(&c, None)
    };
    let rounds = 6;
    let cash = 2 * i64::from(rounds) * PRICE;
    set_cash(&pool, first, cash).await;
    set_cash(&pool, other, cash).await;
    let mut running = tokio::task::JoinSet::new();
    for _ in 0..rounds {
        for (gift, recipient) in [(there.clone(), other), (back.clone(), first)] {
            let shop = PgCashShop::new(pool.clone());
            running.spawn(async move {
                let order = buy(&shop, &gift).await;
                shop.refuse_gift(&refusal(recipient, order)).await.unwrap();
                buy(&shop, &gift).await;
            });
        }
    }
    let mut done = 0;
    while let Some(ended) = running.join_next().await {
        ended.unwrap();
        done += 1;
    }
    assert_eq!(done, 2 * rounds, "vacuum guard");
    let shop = PgCashShop::new(pool.clone());
    for account in [first, other] {
        assert_eq!(shop.cash(account).await.unwrap(), Some(cash / 2));
    }
}

#[tokio::test]
async fn the_twenty_first_waiting_gift_is_refused_and_free() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let limit = u16::try_from(WAITING_GIFTS_LIMIT).unwrap();
    assert_eq!(limit, 20, "K223 (2)");
    let of = |pieces: u16| CashPurchase {
        lines: vec![line(PRODUCT, PRICE, pieces, false)],
        ..gift(&c, None)
    };
    let cash = 100 * PRICE;
    set_cash(&pool, c.first.account, cash).await;
    let too_many = shop.buy_with_cash(&of(limit + 1)).await;
    assert!(
        matches!(too_many, Err(CashShopError::GiftLimit)),
        "{too_many:?}"
    );
    let orders = shop.buy_with_cash(&of(limit)).await.unwrap();
    let one_more = shop.buy_with_cash(&of(1)).await;
    assert!(
        matches!(one_more, Err(CashShopError::GiftLimit)),
        "{one_more:?}"
    );
    let left = cash - i64::from(limit) * PRICE;
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(left));
    // Own purchases do not count, and a refused gift makes room.
    buy(&shop, &purchase(c.first.account, c.first.id, false)).await;
    shop.refuse_gift(&refusal(c.stranger.account, orders[0]))
        .await
        .unwrap();
    buy(&shop, &of(1)).await;
}

/// G-P4-182: the box hands out what was sold, the rules of each item included (K374 (2)): a purchase copies the
/// product's `bound_hours`, `is_tradable`, `is_sellable` and `is_bankable`, and a later change of them reaches
/// only the orders bought after it. A premium: below.
#[tokio::test]
async fn a_changed_product_does_not_change_a_paid_order() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, 4 * PRICE).await;
    let rewrite = async |items: &str| {
        sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
            "DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id = {PRODUCT}; \
             DELETE FROM content.cash_shop_product_premium WHERE cash_shop_product_id = {PRODUCT}; {items}"
        )))
        .execute(&pool)
        .await
        .unwrap();
    };
    // The two rows with the rules given (bound hours, traded, sold, banked).
    let rows = |sword: (i32, bool, bool, bool), potion: (i32, bool, bool, bool)| {
        format!(
            "INSERT INTO content.cash_shop_product_item \
             (cash_shop_product_id, item_id, item_count, use_count, duration_hours, row_status, row_basis, \
              bound_hours, is_tradable, is_sellable, is_bankable) VALUES \
             ({PRODUCT}, 900, 2, 30, NULL, 'guessed', 'test', {}, {}, {}, {}), \
             ({PRODUCT}, 800, 1, NULL, 720, 'guessed', 'test', {}, {}, {}, {})",
            sword.0, sword.1, sword.2, sword.3, potion.0, potion.1, potion.2, potion.3
        )
    };
    let lines_of = |sword: (i32, bool, bool, bool), potion: (i32, bool, bool, bool)| {
        [
            ShopOrderLine::Item {
                item_id: 800,
                count: 1,
                uses: None,
                hours: Some(720),
                bound_hours: potion.0,
                is_tradable: potion.1,
                is_sellable: potion.2,
                is_bankable: potion.3,
            },
            ShopOrderLine::Item {
                item_id: 900,
                count: 2,
                uses: Some(30),
                hours: None,
                bound_hours: sword.0,
                is_tradable: sword.1,
                is_sellable: sword.2,
                is_bankable: sword.3,
            },
        ]
    };
    // Bound for a week and never traded; never traded, sold nor banked (like product 287).
    let (sword, potion) = ((168, false, true, true), (0, false, false, false));
    rewrite(&rows(sword, potion)).await;
    let first = buy(&shop, &purchase(account, c.first.id, false)).await;
    // The same items, every rule changed.
    let (open, two_days) = ((0, true, true, true), (48, true, true, true));
    rewrite(&rows(open, two_days)).await;
    let second = buy(&shop, &purchase(account, c.first.id, false)).await;
    rewrite("").await;
    let third = buy(&shop, &purchase(account, c.first.id, false)).await;
    let orders = shop.orders(account).await.unwrap();
    let lines = |order: i64| {
        let found = orders.iter().find(|o| o.order == order).unwrap();
        found.lines.clone()
    };
    assert_eq!(lines(first), lines_of(sword, potion), "as it was sold");
    assert_eq!(
        lines(second),
        lines_of(open, two_days),
        "the rules of the second purchase"
    );
    assert_eq!(lines(third), [], "bought after the change");
}

/// Migration game/0560 (K374 (2)): the item lines of an order that waits get the rules their product's row has
/// as the migration runs; a line whose item has left the product, a premium's line and every line of a
/// delivered order keep the defaults (not bound, every limit open).
#[tokio::test]
async fn the_migration_gives_waiting_orders_the_rules_of_their_product() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    let run = async |sql: String| {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap();
    };
    run(format!(
        "DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id = {PRODUCT}; \
         DELETE FROM content.cash_shop_product_premium WHERE cash_shop_product_id = {PRODUCT}; \
         INSERT INTO content.cash_shop_product_item \
         (cash_shop_product_id, item_id, item_count, row_status, row_basis) \
         VALUES ({PRODUCT}, 800, 1, 'guessed', 'test'), ({PRODUCT}, 900, 1, 'guessed', 'test')"
    ))
    .await;
    set_cash(&pool, account, 2 * PRICE).await;
    let waiting = buy(&shop, &purchase(account, c.first.id, false)).await;
    let delivered = buy(&shop, &purchase(account, c.first.id, false)).await;
    // The table as it stood before the migration, a premium's line beside the items, one order delivered.
    run(format!(
        "ALTER TABLE game.cash_shop_order_item DROP COLUMN bound_hours, DROP COLUMN is_tradable, \
         DROP COLUMN is_sellable, DROP COLUMN is_bankable; \
         INSERT INTO game.cash_shop_order_item \
         (cash_shop_order_id, line, premium_type, duration_hours) VALUES ({waiting}, 3, 4, 24); \
         UPDATE game.cash_shop_order SET delivered_at = now(), delivered_character_id = character_id \
         WHERE cash_shop_order_id = {delivered}; \
         UPDATE content.cash_shop_product_item \
         SET bound_hours = 168, is_tradable = false, is_sellable = true, is_bankable = true \
         WHERE cash_shop_product_id = {PRODUCT} AND item_id = 800; \
         DELETE FROM content.cash_shop_product_item \
         WHERE cash_shop_product_id = {PRODUCT} AND item_id = 900"
    ))
    .await;
    run(include_str!("../../../../migrations/game/0560_cash_shop_order_item_rules.sql").to_owned())
        .await;
    let rows: Vec<(i64, i16, i32, bool, bool, bool)> = sqlx::query_as(
        "SELECT cash_shop_order_id, line, bound_hours, is_tradable, is_sellable, is_bankable \
         FROM game.cash_shop_order_item WHERE cash_shop_order_id = ANY($1) \
         ORDER BY cash_shop_order_id, line",
    )
    .bind(vec![waiting, delivered])
    .fetch_all(&pool)
    .await
    .unwrap();
    let open = (0, true, true, true);
    let expected: Vec<(i64, i16, i32, bool, bool, bool)> = [
        (waiting, 1, (168, false, true, true)),
        (waiting, 2, open),
        (waiting, 3, open),
        (delivered, 1, open),
        (delivered, 2, open),
    ]
    .into_iter()
    .map(|(order, line, r)| (order, line, r.0, r.1, r.2, r.3))
    .collect();
    assert!(waiting < delivered, "vacuum guard: the rows' order");
    assert_eq!(rows, expected);
    // The box reads the filled rules.
    let orders = shop.orders(account).await.unwrap();
    let own = orders.iter().find(|o| o.order == waiting).unwrap();
    assert_eq!(
        own.lines.first(),
        Some(&ShopOrderLine::Item {
            item_id: 800,
            count: 1,
            uses: None,
            hours: None,
            bound_hours: 168,
            is_tradable: false,
            is_sellable: true,
            is_bankable: true,
        })
    );
}

/// The join of Phase 4 batch 4-B with Phase 8 Task 12 (K256 (3), G-P4-182): a premium with four free
/// pieces is five orders, and each keeps its own lines only. The premium's order gives the premium, each
/// piece's order its item, so all five sent give every item once.
#[tokio::test]
async fn a_premium_and_its_four_free_pieces_each_keep_their_own_lines() {
    const PIECES: [i32; 4] = [POTION, SWORD, 930_003, 930_004];
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    for item in &PIECES[2..] {
        item_row(&pool, *item).await;
    }
    let rows: Vec<String> = PIECES
        .iter()
        .zip(1..)
        .map(|(item, count)| format!("({PRODUCT}, {item}, {count}, 'guessed', 'test')"))
        .collect();
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id = {PRODUCT}; \
         DELETE FROM content.cash_shop_product_premium WHERE cash_shop_product_id = {PRODUCT}; \
         INSERT INTO content.cash_shop_product_item \
         (cash_shop_product_id, item_id, item_count, row_status, row_basis) VALUES {}; \
         INSERT INTO content.cash_shop_product_premium VALUES ({PRODUCT}, 4, 24, 'guessed', 'test')",
        rows.join(", ")
    )))
    .execute(&pool)
    .await
    .unwrap();
    set_cash(&pool, account, PRICE).await;
    let one = purchase(account, c.first.id, false);
    let premium = CashPurchase {
        lines: vec![CashLine {
            rewards: PIECES.to_vec(),
            ..one.lines[0].clone()
        }],
        ..one
    };
    let bought = buy(&shop, &premium).await;
    let orders = shop.orders(account).await.unwrap();
    assert_eq!(
        orders.len(),
        5,
        "the premium and its four pieces: {orders:?}"
    );
    let own = orders.iter().find(|o| o.order == bought).unwrap();
    assert_eq!(own.lines, [ShopOrderLine::Premium { kind: 4, hours: 24 }]);
    let mut given = Vec::new();
    for piece in orders.iter().filter(|o| o.order != bought) {
        assert_eq!((piece.premium, piece.price), (Some(bought), 0));
        let item = piece.reward.unwrap();
        let count = PIECES.iter().zip(1..).find(|(i, _)| **i == item).unwrap().1;
        assert_eq!(
            piece.lines,
            [ShopOrderLine::Item {
                item_id: item,
                count,
                uses: None,
                hours: None,
                bound_hours: 0,
                is_tradable: true,
                is_sellable: true,
                is_bankable: true,
            }],
            "the piece of {item} alone"
        );
        given.push(item);
    }
    given.sort_unstable();
    assert_eq!(given, PIECES, "every item once");
}

/// The recipient of a premium refuses it with its free pieces: one Cash row, the price of the premium.
#[tokio::test]
async fn a_refused_premium_takes_its_free_pieces_along() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    set_cash(&pool, c.first.account, PRICE).await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id = {PRODUCT}; \
         DELETE FROM content.cash_shop_product_premium WHERE cash_shop_product_id = {PRODUCT}; \
         INSERT INTO content.cash_shop_product_item \
         (cash_shop_product_id, item_id, item_count, row_status, row_basis) \
         VALUES ({PRODUCT}, {POTION}, 1, 'guessed', 'test'); \
         INSERT INTO content.cash_shop_product_premium VALUES ({PRODUCT}, 4, 24, 'guessed', 'test')"
    )))
    .execute(&pool)
    .await
    .unwrap();
    let one = CashPurchase {
        lines: vec![CashLine {
            rewards: vec![POTION],
            ..line(PRODUCT, PRICE, 1, false)
        }],
        ..gift(&c, None)
    };
    let bought = buy(&shop, &one).await;
    let received = shop.orders(c.stranger.account).await.unwrap();
    let piece = received
        .iter()
        .find(|o| o.premium == Some(bought))
        .unwrap()
        .order;
    let alone = shop.refuse_gift(&refusal(c.stranger.account, piece)).await;
    assert!(matches!(alone, Err(CashShopError::NotWaiting)), "{alone:?}");
    shop.refuse_gift(&refusal(c.stranger.account, bought))
        .await
        .unwrap();
    let left = shop.orders(c.stranger.account).await.unwrap();
    assert!(left.iter().all(|o| o.is_refused), "{left:?}");
    assert_eq!(left.len(), 2, "both shown as refused");
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(PRICE));
    assert_eq!(
        cash_rows(&pool, c.first.id).await.len(),
        2,
        "paid once, back once"
    );
}
