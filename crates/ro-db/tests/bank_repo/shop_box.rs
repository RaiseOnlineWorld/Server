//! The orders box side of the web shop on Postgres: the header's wallet, and a waiting order given
//! away. The anti-dupe steps: an order that is given away and sent into the game at the same moment,
//! given to two characters at once, and tried again after either.

use ro_db::{
    CashLine, CashPurchase, GiftRecipient, ItemRepo, ItemRepoError, ItemTxnRecord, OrderGiftError,
    OrderGiftRecord, PgCashShop, PgPool, ReasonCode, ShopGift, ShopOrderDelivery, ShopOrderWrite,
};
use ro_util::{AccountId, CharacterId};

use super::cash_shop::{PRICE, at, buy, cash_rows, delivery, purchase, set_cash, xp_premium_kind};
use super::{Cast, POTION, SWORD, pg, txn};

/// The stranger's character as the recipient.
fn stranger(c: &Cast, message: Option<&str>) -> GiftRecipient {
    GiftRecipient {
        account: c.stranger.account,
        character: c.stranger.id,
        message: message.map(str::to_owned),
    }
}

/// `EconomyCounterpartKind::CashShopOrder` and `ServerEconomyReason::CashShopGift`.
const ORDER_COUNTERPART: u8 = 8;
const GIFT_REASON: u16 = 1008;

/// The order `order` of `account` given to `recipient` by the account's character.
async fn give(
    shop: &PgCashShop,
    (account, character): (AccountId, CharacterId),
    order: i64,
    recipient: &GiftRecipient,
) -> Result<(), OrderGiftError> {
    shop.give_waiting_order(&OrderGiftRecord {
        account,
        character,
        order,
        recipient: recipient.clone(),
        reason: ReasonCode::new(GIFT_REASON).unwrap(),
        counterpart_kind: ORDER_COUNTERPART,
        at: at(),
    })
    .await
}

/// The waiting orders of `account` by number.
async fn waiting(shop: &PgCashShop, account: AccountId) -> Vec<i64> {
    let mut orders: Vec<i64> = shop
        .orders(account)
        .await
        .unwrap()
        .into_iter()
        .filter(|o| o.delivered_at.is_none() && o.gift.as_ref().is_none_or(|g| !g.sent))
        .map(|o| o.order)
        .collect();
    orders.sort_unstable();
    orders
}

async fn counted(shop: &PgCashShop, account: AccountId) -> i64 {
    shop.wallet(account).await.unwrap().unwrap().waiting
}

#[tokio::test]
async fn a_waiting_order_moves_to_the_recipients_box_and_nothing_is_paid_again() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (own, other) = (c.first.account, c.stranger.account);
    set_cash(&pool, own, 2 * PRICE + 7).await;
    let given = buy(&shop, &purchase(own, c.first.id, false)).await;
    let kept = buy(&shop, &purchase(own, c.first.id, false)).await;
    assert_eq!(
        (counted(&shop, own).await, counted(&shop, other).await),
        (2, 0)
    );
    give(
        &shop,
        (own, c.first.id),
        given,
        &stranger(&c, Some("For you")),
    )
    .await
    .unwrap();
    assert_eq!(waiting(&shop, own).await, [kept]);
    assert_eq!(waiting(&shop, other).await, [given]);
    assert_eq!(
        (counted(&shop, own).await, counted(&shop, other).await),
        (1, 1)
    );
    // Paid once, by the buyer.
    assert_eq!(shop.cash(own).await.unwrap(), Some(7));
    assert_eq!(shop.cash(other).await.unwrap(), Some(0));
    assert_eq!(cash_rows(&pool, c.first.id).await.len(), 2);
    let box_of = async |account| {
        let orders = shop.orders(account).await.unwrap();
        orders.into_iter().find(|o| o.order == given).unwrap().gift
    };
    let seen = |sent, character: &str| {
        Some(ShopGift {
            sent,
            character: character.to_owned(),
            message: Some("For you".to_owned()),
            given_at: Some(at()),
        })
    };
    assert_eq!(box_of(own).await, seen(true, &c.stranger.name));
    assert_eq!(box_of(other).await, seen(false, &c.first.name));
    // The giver's token still names the order: its send is refused, the recipient's delivers it.
    let mut giver = txn(c.first.id, Vec::new());
    giver.shop_order = Some(delivery(given, own));
    let refused = items.apply_txn(&giver).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    let mut recipient = txn(c.stranger.id, Vec::new());
    recipient.shop_order = Some(delivery(given, other));
    items.apply_txn(&recipient).await.unwrap();
    assert_eq!(counted(&shop, other).await, 0);
}

#[tokio::test]
async fn only_an_own_order_that_waits_is_given_away_and_only_to_a_living_character() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (own, other) = (c.first.account, c.stranger.account);
    set_cash(&pool, own, 3 * PRICE).await;
    let order = buy(&shop, &purchase(own, c.first.id, false)).await;
    let sent = buy(&shop, &purchase(own, c.first.id, false)).await;
    let mut record = txn(c.first.id, Vec::new());
    record.shop_order = Some(delivery(sent, own));
    items.apply_txn(&record).await.unwrap();
    let back = GiftRecipient {
        account: own,
        character: c.first.id,
        message: None,
    };
    let gift = stranger(&c, None);
    // Sent into the game; no such order; another account's; to the own account.
    for (account, number, to) in [
        (own, sent, &gift),
        (own, i64::MAX, &gift),
        (other, order, &back),
        (own, order, &back),
    ] {
        let refused = give(&shop, (account, c.first.id), number, to).await;
        assert!(
            matches!(refused, Err(OrderGiftError::NotWaiting)),
            "{number}: {refused:?}"
        );
    }
    let status = async |status: &str| {
        sqlx::query("UPDATE game.account SET status = $2 WHERE account_id = $1")
            .bind(other.0)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
    };
    status("closed").await;
    let closed = give(&shop, (own, c.first.id), order, &gift).await;
    assert!(
        matches!(closed, Err(OrderGiftError::RecipientGone)),
        "{closed:?}"
    );
    status("active").await;
    assert_eq!(waiting(&shop, own).await, [order], "nothing moved");
    give(&shop, (own, c.first.id), order, &gift).await.unwrap();
    // A gift is given once: neither by the giver again nor onward by the recipient.
    for (account, to) in [(own, &gift), (other, &back)] {
        let again = give(&shop, (account, c.first.id), order, to).await;
        assert!(
            matches!(again, Err(OrderGiftError::NotWaiting)),
            "{again:?}"
        );
    }
    assert_eq!(waiting(&shop, other).await, [order]);
}

/// Two tabs: one sends the order into the game, the other gives it away. Exactly one happens.
#[tokio::test]
async fn an_order_sent_and_given_at_once_goes_one_way_only() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let own = c.first.account;
    let rounds: i64 = 20;
    set_cash(&pool, own, rounds * PRICE).await;
    let (mut delivered, mut given) = (0_i64, 0_i64);
    for _ in 0..rounds {
        let order = buy(&shop, &purchase(own, c.first.id, false)).await;
        let mut record = txn(c.first.id, Vec::new());
        record.shop_order = Some(delivery(order, own));
        let gift = stranger(&c, None);
        let (sent, gone) = tokio::join!(
            items.apply_txn(&record),
            give(&shop, (own, c.first.id), order, &gift)
        );
        match (&sent, &gone) {
            (Ok(()), Err(OrderGiftError::NotWaiting)) => delivered += 1,
            (Err(ItemRepoError::Conflict(_)), Ok(())) => given += 1,
            other => panic!("one way only: {other:?}"),
        }
    }
    assert!(waiting(&shop, own).await.is_empty());
    assert_eq!(counted(&shop, c.stranger.account).await, given);
    assert_eq!(delivered + given, rounds);
}

/// Given to two characters at once: one of them gets it.
#[tokio::test]
async fn an_order_given_twice_at_once_has_one_recipient() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let own = c.first.account;
    set_cash(&pool, own, 8 * PRICE).await;
    for round in 1..=8 {
        let order = buy(&shop, &purchase(own, c.first.id, false)).await;
        let (a, b) = (stranger(&c, Some("a")), stranger(&c, Some("b")));
        let (x, y) = tokio::join!(
            give(&shop, (own, c.first.id), order, &a),
            give(&shop, (own, c.first.id), order, &b)
        );
        let wins = usize::from(x.is_ok()) + usize::from(y.is_ok());
        assert_eq!(wins, 1, "{x:?} {y:?}");
        assert_eq!(counted(&shop, c.stranger.account).await, round);
    }
}

async fn hold_premium(pool: &PgPool, account: AccountId, active: bool) {
    sqlx::query(
        "INSERT INTO game.account_premium (account_id, premium_type, active_server, expires_at, is_active) \
         VALUES ($1, 4, 0, to_timestamp(1800000000), $2) \
         ON CONFLICT (account_id, premium_type, active_server) DO UPDATE SET is_active = $2",
    )
    .bind(account.0)
    .bind(active)
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn the_wallet_names_the_end_of_the_active_premium_only() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, 42).await;
    let wallet = async || shop.wallet(account).await.unwrap().unwrap();
    assert_eq!((wallet().await.cash, wallet().await.waiting), (42, 0));
    assert_eq!(wallet().await.premium_ends, None);
    xp_premium_kind(&pool).await;
    hold_premium(&pool, account, false).await;
    assert_eq!(wallet().await.premium_ends, None, "held, not in use");
    hold_premium(&pool, account, true).await;
    let ends = wallet().await.premium_ends.unwrap();
    assert_eq!(ends.as_second(), 1_800_000_000);
    assert_eq!(shop.wallet(AccountId(i64::MAX)).await.unwrap(), None);
}

// ---------------------------------------------------------------- The bag piece by piece (K256 (3))

/// XP Premium (content/0054) with two free pieces, as the content names them.
const PREMIUM: i32 = 304;

fn premium(c: &Cast, pieces: u16) -> CashPurchase {
    let one = purchase(c.first.account, c.first.id, false);
    CashPurchase {
        lines: vec![CashLine {
            product: PREMIUM,
            pieces: std::num::NonZeroU16::new(pieces).unwrap(),
            rewards: vec![POTION, SWORD],
            ..one.lines[0].clone()
        }],
        ..one
    }
}

/// The delivery of the free piece `reward` of the premium (`None`: the premium) to `character`.
fn sent(order: i64, account: AccountId, by: CharacterId, reward: Option<i32>) -> ItemTxnRecord {
    let mut record = txn(by, Vec::new());
    record.shop_order = Some(Box::new(ShopOrderWrite::Deliver(ShopOrderDelivery {
        order,
        account: account.0,
        product: PREMIUM,
        reward,
        premiums: None,
    })));
    record
}

/// The orders of `account` as (number, price, item of a free piece, its premium), by number.
async fn bag(shop: &PgCashShop, account: AccountId) -> Vec<(i64, i64, Option<i32>, Option<i64>)> {
    let orders = shop.orders(account).await.unwrap();
    let mut rows: Vec<_> = orders
        .iter()
        .map(|o| (o.order, o.price, o.reward, o.premium))
        .collect();
    rows.sort_unstable();
    rows
}

/// The rows of orders given away, as (character, order).
async fn given_rows(pool: &PgPool) -> Vec<(i64, i64)> {
    sqlx::query_as(
        "SELECT character_id, counterpart_id FROM game.economy_log \
         WHERE kind = 5 AND reason = 1008 AND counterpart_kind = 8 ORDER BY log_id",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_premium_brings_each_free_piece_as_an_order_at_no_price() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let own = c.first.account;
    set_cash(&pool, own, 2 * PRICE).await;
    let bought = shop.buy_with_cash(&premium(&c, 2)).await.unwrap();
    assert_eq!(bought.len(), 2, "the premiums only");
    let rows = bag(&shop, own).await;
    assert_eq!(rows.len(), 6);
    for premium in &bought {
        let pieces: Vec<_> = rows.iter().filter(|r| r.3 == Some(*premium)).collect();
        assert_eq!(
            pieces.iter().map(|r| (r.1, r.2)).collect::<Vec<_>>(),
            [(0, Some(POTION)), (0, Some(SWORD))]
        );
        assert!(rows.contains(&(*premium, PRICE, None, None)));
    }
    assert_eq!(shop.cash(own).await.unwrap(), Some(0), "paid once each");
    assert_eq!(cash_rows(&pool, c.first.id).await.len(), 2);
    // One piece is sent: it alone leaves, once, and under no other name.
    let piece = rows.iter().find(|r| r.2 == Some(SWORD)).unwrap().0;
    for (reward, why) in [(None, "as the premium"), (Some(POTION), "as another piece")] {
        let wrong = items.apply_txn(&sent(piece, own, c.first.id, reward)).await;
        assert!(
            matches!(wrong, Err(ItemRepoError::Conflict(_))),
            "{why}: {wrong:?}"
        );
    }
    let right = sent(piece, own, c.first.id, Some(SWORD));
    items.apply_txn(&right).await.unwrap();
    let again = items.apply_txn(&right).await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(_))),
        "{again:?}"
    );
    assert_eq!(counted(&shop, own).await, 5);
}

#[tokio::test]
async fn a_premium_for_points_brings_its_free_pieces_too() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let mut record = txn(c.first.id, Vec::new());
    record.shop_order = Some(Box::new(ShopOrderWrite::Purchase(
        ro_db::ShopOrderPurchase {
            account: c.first.account.0,
            product: PREMIUM,
            price: PRICE,
            currency: 3,
            limited_stock: false,
            action_points: None,
            rewards: vec![POTION, SWORD],
        },
    )));
    items.apply_txn(&record).await.unwrap();
    let rows = bag(&PgCashShop::new(pool), c.first.account).await;
    let premium = rows[0].0;
    assert_eq!(
        rows.iter().map(|r| (r.1, r.2, r.3)).collect::<Vec<_>>(),
        [
            (PRICE, None, None),
            (0, Some(POTION), Some(premium)),
            (0, Some(SWORD), Some(premium))
        ]
    );
}

#[tokio::test]
async fn a_premium_is_given_with_its_free_pieces_or_not_at_all() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (own, other) = ((c.first.account, c.first.id), c.stranger.account);
    set_cash(&pool, own.0, 2 * PRICE).await;
    let premiums = shop.buy_with_cash(&premium(&c, 2)).await.unwrap();
    let [whole, begun] = premiums[..] else {
        panic!("two premiums: {premiums:?}");
    };
    let rows = bag(&shop, own.0).await;
    let piece_of = |premium: i64| rows.iter().find(|r| r.3 == Some(premium)).unwrap().0;
    let gift = stranger(&c, Some("For you"));
    // A free piece alone is not given.
    let alone = give(&shop, own, piece_of(whole), &gift).await;
    assert!(
        matches!(alone, Err(OrderGiftError::NotWaiting)),
        "{alone:?}"
    );
    let record = sent(piece_of(begun), own.0, own.1, Some(POTION));
    items.apply_txn(&record).await.unwrap();
    let partly = give(&shop, own, begun, &gift).await;
    assert!(
        matches!(partly, Err(OrderGiftError::PartlySent)),
        "{partly:?}"
    );
    assert_eq!(counted(&shop, own.0).await, 5, "nothing moved");
    assert!(given_rows(&pool).await.is_empty());
    give(&shop, own, whole, &gift).await.unwrap();
    assert_eq!(
        (counted(&shop, own.0).await, counted(&shop, other).await),
        (2, 3)
    );
    let received = shop.orders(other).await.unwrap();
    for order in &received {
        let gift = order.gift.as_ref().unwrap();
        assert_eq!(gift.given_at, Some(at()));
        assert_eq!(
            gift.message.is_some(),
            order.order == whole,
            "the note stands once"
        );
    }
    let mut moved: Vec<(i64, i64)> = received.iter().map(|o| (own.1.0, o.order)).collect();
    moved.sort_unstable();
    assert_eq!(given_rows(&pool).await, moved, "a log row for each order");
    // The recipient sends a piece; the giver cannot.
    let piece = piece_of(whole);
    let refused = items
        .apply_txn(&sent(piece, own.0, own.1, Some(POTION)))
        .await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    let taken = sent(piece, other, c.stranger.id, Some(POTION));
    items.apply_txn(&taken).await.unwrap();
}

/// A premium one of whose free pieces already belongs to another account is not given away: it counts as
/// begun, like one with a sent piece, and nothing moves.
#[tokio::test]
async fn a_premium_whose_piece_has_a_recipient_is_not_given() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let own = (c.first.account, c.first.id);
    set_cash(&pool, own.0, PRICE).await;
    let premium = shop.buy_with_cash(&premium(&c, 1)).await.unwrap()[0];
    let rows = bag(&shop, own.0).await;
    let piece = rows.iter().find(|r| r.3 == Some(premium)).unwrap().0;
    sqlx::query(
        "UPDATE game.cash_shop_order SET recipient_account_id = $2, recipient_character_id = $3 \
         WHERE cash_shop_order_id = $1",
    )
    .bind(piece)
    .bind(c.stranger.account.0)
    .bind(c.stranger.id.0)
    .execute(&pool)
    .await
    .unwrap();
    let refused = give(&shop, own, premium, &stranger(&c, None)).await;
    assert!(
        matches!(refused, Err(OrderGiftError::PartlySent)),
        "{refused:?}"
    );
    assert!(given_rows(&pool).await.is_empty(), "nothing moved");
}

/// A free piece is sent in one tab while its premium is given away in another: either the piece is in
/// the game and the premium stays, or everything is the recipient's.
#[tokio::test]
async fn a_piece_sent_while_its_premium_is_given_is_never_split_off() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let own = (c.first.account, c.first.id);
    let rounds: i64 = 20;
    set_cash(&pool, own.0, rounds * PRICE).await;
    let (mut kept, mut given) = (0_i64, 0_i64);
    for _ in 0..rounds {
        let order = shop.buy_with_cash(&premium(&c, 1)).await.unwrap()[0];
        let rows = bag(&shop, own.0).await;
        let piece = rows.iter().find(|r| r.3 == Some(order)).unwrap();
        let record = sent(piece.0, own.0, own.1, piece.2);
        let gift = stranger(&c, None);
        let (sent, gone) = tokio::join!(items.apply_txn(&record), give(&shop, own, order, &gift));
        match (&sent, &gone) {
            (Ok(()), Err(OrderGiftError::PartlySent)) => kept += 1,
            (Err(ItemRepoError::Conflict(_)), Ok(())) => given += 1,
            other => panic!("one way only: {other:?}"),
        }
    }
    assert_eq!(kept + given, rounds);
    assert_eq!(counted(&shop, own.0).await, 2 * kept);
    assert_eq!(counted(&shop, c.stranger.account).await, 3 * given);
}

/// Migration game/0094: a premium that waited since before gets its free pieces, once; sent ones and
/// products without a premium do not.
#[tokio::test]
async fn the_migration_splits_the_premiums_that_wait() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    // The premium's rows name items the test database does not hold: two it does take their place.
    for sql in [
        "DELETE FROM content.cash_shop_product_item WHERE cash_shop_product_id = 304".to_owned(),
        format!(
            "INSERT INTO content.cash_shop_product_item \
             (cash_shop_product_id, item_id, item_count, row_status, row_basis) \
             VALUES (304, {POTION}, 1, 'guessed', 'test'), (304, {SWORD}, 1, 'guessed', 'test')"
        ),
    ] {
        sqlx::query(sqlx::AssertSqlSafe(sql))
            .execute(&pool)
            .await
            .unwrap();
    }
    let order = async |product: i32, recipient: Option<&GiftRecipient>, is_sent: bool| -> i64 {
        sqlx::query_scalar(
            "INSERT INTO game.cash_shop_order (account_id, character_id, cash_shop_product_id, \
             price, currency, ordered_at, recipient_account_id, recipient_character_id, \
             delivered_at, delivered_character_id) \
             VALUES ($1, $2, $3, 500, 1, now(), $4, $5, \
             CASE WHEN $6 THEN now() END, CASE WHEN $6 THEN $2 END) RETURNING cash_shop_order_id",
        )
        .bind(c.first.account.0)
        .bind(c.first.id.0)
        .bind(product)
        .bind(recipient.map(|r| r.account.0))
        .bind(recipient.map(|r| r.character.0))
        .bind(is_sent)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let gift = stranger(&c, None);
    let own = order(PREMIUM, None, false).await;
    let given = order(PREMIUM, Some(&gift), false).await;
    order(PREMIUM, None, true).await;
    order(super::cash_shop::PRODUCT, None, false).await;
    let split = include_str!("../../../../migrations/game/0094_cash_shop_reward_split.sql");
    for _ in 0..2 {
        sqlx::raw_sql(split).execute(&pool).await.unwrap();
    }
    let pieces = async |account: AccountId| -> Vec<(i64, Option<i32>, Option<i64>)> {
        let rows = bag(&shop, account).await;
        let rows = rows.into_iter().filter(|r| r.2.is_some());
        let mut pieces: Vec<_> = rows.map(|r| (r.1, r.2, r.3)).collect();
        // The migration's INSERT … SELECT gives a premium's pieces their numbers in no fixed order.
        pieces.sort_unstable_by_key(|piece| (piece.2, piece.1));
        pieces
    };
    let two = |premium| {
        [
            (0, Some(POTION), Some(premium)),
            (0, Some(SWORD), Some(premium)),
        ]
    };
    assert_eq!(pieces(c.stranger.account).await, two(given));
    // The first account sees its own ones and, as the giver, the gift's.
    assert_eq!(
        pieces(c.first.account).await,
        [two(own), two(given)].concat()
    );
}

/// Price, premium order, item, and the constraint that refuses them.
type PieceCase = (i64, Option<i64>, Option<i32>, Option<&'static str>);

#[tokio::test]
async fn the_constraints_of_a_free_piece_refuse_what_the_document_excludes() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    set_cash(&pool, c.first.account, PRICE).await;
    let premium = buy(&shop, &purchase(c.first.account, c.first.id, false)).await;
    let cases: [PieceCase; 6] = [
        (0, Some(premium), Some(POTION), None),
        (0, None, None, Some("cash_shop_order_price_check")),
        (0, Some(premium), None, Some("cash_shop_order_reward_check")),
        (5, None, Some(SWORD), Some("cash_shop_order_reward_check")),
        (
            5,
            Some(premium),
            Some(SWORD),
            Some("cash_shop_order_reward_check"),
        ),
        (
            0,
            Some(premium),
            Some(POTION),
            Some("cash_shop_order_premium_order_id_reward_item_id_key"),
        ),
    ];
    for (price, of, item, expected) in cases {
        let written = sqlx::query(
            "INSERT INTO game.cash_shop_order (account_id, character_id, cash_shop_product_id, \
             price, currency, ordered_at, premium_order_id, reward_item_id) \
             VALUES ($1, $2, 304, $3, 1, now(), $4, $5)",
        )
        .bind(c.first.account.0)
        .bind(c.first.id.0)
        .bind(price)
        .bind(of)
        .bind(item)
        .execute(&pool)
        .await;
        let refused = written.err().and_then(|e| {
            e.as_database_error()
                .and_then(|e| e.constraint().map(str::to_owned))
        });
        assert_eq!(refused.as_deref(), expected, "{price} {of:?} {item:?}");
    }
}

#[tokio::test]
async fn a_favourite_is_the_accounts_and_marked_once() {
    let (db, _, _, c) = pg().await;
    let shop = PgCashShop::new(db.pool().clone());
    let (own, other) = (c.first.account, c.stranger.account);
    for product in [PREMIUM, 54, 54] {
        shop.set_favourite(own, product, true, at()).await.unwrap();
    }
    shop.set_favourite(other, 162, true, at()).await.unwrap();
    assert_eq!(shop.favourites(own).await.unwrap(), [54, PREMIUM]);
    for _ in 0..2 {
        shop.set_favourite(own, 54, false, at()).await.unwrap();
    }
    assert_eq!(shop.favourites(own).await.unwrap(), [PREMIUM]);
    assert_eq!(shop.favourites(other).await.unwrap(), [162]);
    assert!(shop.set_favourite(own, i32::MAX, true, at()).await.is_err());
}
