//! The web shop's account side (Phase 4 Task 28, K203, K204): a purchase paid with Cash, the admin's
//! give, and the delivery of an order by an item transaction. The anti-dupe steps: the last coin,
//! two purchases at once, the last piece of a stock, an order delivered twice.

use std::num::{NonZeroI64, NonZeroU16};

use jiff::Timestamp;
use ro_db::{
    CashLine, CashPurchase, CashShopError, ItemOpRecord, ItemRepo, ItemRepoError, LogCounterpart,
    PgCashShop, PgItemRepo, PgPool, ReasonCode, ShopOrderDelivery, ShopOrderWrite,
};
use ro_util::{AccountId, CharacterId};

use super::{inventory, item, pg, txn};

/// Kitty (Siamese), 500 Rise Cash (content/0054).
pub const PRODUCT: i32 = 54;
pub const PRICE: i64 = 500;
const PURCHASE_REASON: u16 = 1006;
const GM_REASON: u16 = 12;
/// `EconomyCounterpartKind::CashShopOrder`.
const ORDER_COUNTERPART: u8 = 8;
const GM_COUNTERPART: u8 = 3;

pub fn at() -> Timestamp {
    Timestamp::from_second(1_800_000_000).unwrap()
}

pub fn line(product: i32, price: i64, pieces: u16, limited_stock: bool) -> CashLine {
    CashLine {
        product,
        price: NonZeroI64::new(price).unwrap(),
        pieces: NonZeroU16::new(pieces).unwrap(),
        limited_stock,
        rewards: Vec::new(),
    }
}

pub fn purchase(account: AccountId, character: CharacterId, limited_stock: bool) -> CashPurchase {
    CashPurchase {
        account,
        character,
        lines: vec![line(PRODUCT, PRICE, 1, limited_stock)],
        recipient: None,
        currency: 1,
        reason: ReasonCode::new(PURCHASE_REASON).unwrap(),
        counterpart_kind: ORDER_COUNTERPART,
        at: at(),
    }
}

/// The number of the one order a purchase of one piece writes.
pub async fn buy(shop: &PgCashShop, purchase: &CashPurchase) -> i64 {
    let orders = shop.buy_with_cash(purchase).await.unwrap();
    assert_eq!(orders.len(), 1, "one piece, one order");
    orders[0]
}

pub async fn set_cash(pool: &PgPool, account: AccountId, cash: i64) {
    sqlx::query("UPDATE game.account SET cash = $2 WHERE account_id = $1")
        .bind(account.0)
        .bind(cash)
        .execute(pool)
        .await
        .unwrap();
}

pub async fn order_count(pool: &PgPool, account: AccountId) -> i64 {
    sqlx::query_scalar("SELECT count(*) FROM game.cash_shop_order WHERE account_id = $1")
        .bind(account.0)
        .fetch_one(pool)
        .await
        .unwrap()
}

pub async fn cash_rows(pool: &PgPool, character: CharacterId) -> Vec<(i16, i16, i64, Option<i16>)> {
    sqlx::query_as(
        "SELECT kind, reason, currency_delta, counterpart_kind FROM game.economy_log \
         WHERE character_id = $1 AND kind = 3 ORDER BY log_id",
    )
    .bind(character.0)
    .fetch_all(pool)
    .await
    .unwrap()
}

#[tokio::test]
async fn a_purchase_spends_the_price_and_writes_the_order_and_its_cash_row() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (account, character) = (c.first.account, c.first.id);
    set_cash(&pool, account, 1_200).await;
    let order = buy(&shop, &purchase(account, character, false)).await;
    assert_eq!(shop.cash(account).await.unwrap(), Some(700));
    let orders = shop.orders(account).await.unwrap();
    assert_eq!(orders.len(), 1);
    assert_eq!(
        (
            orders[0].order,
            orders[0].product,
            orders[0].price,
            orders[0].currency
        ),
        (order, PRODUCT, PRICE, 1)
    );
    assert!(orders[0].delivered_at.is_none());
    assert_eq!(
        cash_rows(&pool, character).await,
        [(3, 1006, -PRICE, Some(8))]
    );
    // Another account sees none of it.
    assert!(shop.orders(c.stranger.account).await.unwrap().is_empty());
}

#[tokio::test]
async fn the_last_coin_buys_once_and_a_purchase_beyond_it_writes_nothing() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (account, character) = (c.first.account, c.first.id);
    set_cash(&pool, account, PRICE).await;
    shop.buy_with_cash(&purchase(account, character, false))
        .await
        .unwrap();
    assert_eq!(shop.cash(account).await.unwrap(), Some(0));
    let refused = shop
        .buy_with_cash(&purchase(account, character, false))
        .await;
    assert!(
        matches!(refused, Err(CashShopError::NotEnoughCash)),
        "{refused:?}"
    );
    assert_eq!(shop.cash(account).await.unwrap(), Some(0));
    assert_eq!(order_count(&pool, account).await, 1);
    assert_eq!(cash_rows(&pool, character).await.len(), 1);
    // One coin short is refused too.
    set_cash(&pool, account, PRICE - 1).await;
    let short = shop
        .buy_with_cash(&purchase(account, character, false))
        .await;
    assert!(
        matches!(short, Err(CashShopError::NotEnoughCash)),
        "{short:?}"
    );
    assert_eq!(shop.cash(account).await.unwrap(), Some(PRICE - 1));
}

#[tokio::test]
async fn two_purchases_at_once_cannot_both_spend_the_last_coin() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (account, character) = (c.first.account, c.second.id);
    set_cash(&pool, account, PRICE).await;
    let rounds = 8;
    let mut won = 0;
    for _ in 0..rounds {
        set_cash(&pool, account, PRICE).await;
        let (a, b) = (PgCashShop::new(pool.clone()), PgCashShop::new(pool.clone()));
        let first = purchase(account, c.first.id, false);
        let second = purchase(account, character, false);
        let (x, y) = tokio::join!(a.buy_with_cash(&first), b.buy_with_cash(&second));
        assert_eq!(
            usize::from(x.is_ok()) + usize::from(y.is_ok()),
            1,
            "{x:?} {y:?}"
        );
        won += 1;
        assert_eq!(
            PgCashShop::new(pool.clone()).cash(account).await.unwrap(),
            Some(0)
        );
    }
    // Vacuum guard: every round ran.
    assert_eq!(won, rounds);
    assert_eq!(order_count(&pool, account).await, i64::from(rounds));
}

#[tokio::test]
async fn the_last_piece_of_a_stock_sells_once_and_nothing_is_paid_when_sold_out() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let (account, character) = (c.first.account, c.first.id);
    set_cash(&pool, account, 10_000).await;
    sqlx::query("UPDATE content.cash_shop_product SET stock = 1 WHERE cash_shop_product_id = $1")
        .bind(PRODUCT)
        .execute(&pool)
        .await
        .unwrap();
    shop.buy_with_cash(&purchase(account, character, true))
        .await
        .unwrap();
    let refused = shop
        .buy_with_cash(&purchase(account, character, true))
        .await;
    assert!(
        matches!(refused, Err(CashShopError::SoldOut(PRODUCT))),
        "{refused:?}"
    );
    assert_eq!(shop.cash(account).await.unwrap(), Some(10_000 - PRICE));
    assert_eq!(order_count(&pool, account).await, 1);
    let stock: Option<i32> = sqlx::query_scalar(
        "SELECT stock FROM content.cash_shop_product WHERE cash_shop_product_id = $1",
    )
    .bind(PRODUCT)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(stock, Some(0));
}

#[tokio::test]
async fn a_gm_gives_and_takes_cash_never_below_zero() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let gm = LogCounterpart {
        kind: GM_COUNTERPART,
        id: None,
    };
    let reason = ReasonCode::new(GM_REASON).unwrap();
    let give = |delta: i64| NonZeroI64::new(delta).unwrap();
    assert_eq!(
        shop.give_cash(c.first.id, give(50_000), reason, gm, at())
            .await
            .unwrap(),
        (c.first.account, 50_000)
    );
    // The account's other character sees the same balance.
    assert_eq!(
        shop.give_cash(c.second.id, give(-49_000), reason, gm, at())
            .await
            .unwrap(),
        (c.second.account, 1_000)
    );
    let refused = shop
        .give_cash(c.first.id, give(-1_001), reason, gm, at())
        .await;
    assert!(
        matches!(refused, Err(CashShopError::NotEnoughCash)),
        "{refused:?}"
    );
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(1_000));
    let unknown = shop
        .give_cash(CharacterId(i64::MAX), give(5), reason, gm, at())
        .await;
    assert!(
        matches!(unknown, Err(CashShopError::NoCharacter)),
        "{unknown:?}"
    );
    assert_eq!(
        cash_rows(&pool, c.first.id).await,
        [(3, 12, 50_000, Some(3))]
    );
    // The account's Cash is never negative, whoever writes it.
    let raw = sqlx::query("UPDATE game.account SET cash = -1 WHERE account_id = $1")
        .bind(c.first.account.0)
        .execute(&pool)
        .await;
    assert!(raw.is_err());
}

pub fn delivery(order: i64, account: AccountId) -> Box<ShopOrderWrite> {
    Box::new(ShopOrderWrite::Deliver(ShopOrderDelivery {
        order,
        account: account.0,
        product: PRODUCT,
        reward: None,
        premiums: None,
    }))
}

#[tokio::test]
async fn an_order_is_delivered_once_and_only_to_its_account() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, PRICE).await;
    let order = buy(&shop, &purchase(account, c.first.id, false)).await;
    let give = |serial: i64, slot: i32, order: i64, account: AccountId, character: CharacterId| {
        let mut record = txn(
            character,
            vec![ItemOpRecord::Create {
                at: inventory(slot),
                item: item(serial, super::POTION, 1),
            }],
        );
        record.shop_order = Some(delivery(order, account));
        record
    };
    let items: &PgItemRepo = &items;
    // Another account's character cannot take it.
    let stolen = items
        .apply_txn(&give(9_001, 0, order, c.stranger.account, c.stranger.id))
        .await;
    assert!(
        matches!(stolen, Err(ItemRepoError::Conflict(_))),
        "{stolen:?}"
    );
    // The account's second character sends it.
    items
        .apply_txn(&give(9_002, 0, order, account, c.second.id))
        .await
        .unwrap();
    let sent = shop.orders(account).await.unwrap();
    assert!(sent[0].delivered_at.is_some());
    // A second send gives nothing.
    let again = items
        .apply_txn(&give(9_003, 1, order, account, c.first.id))
        .await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(_))),
        "{again:?}"
    );
    let serials: Vec<i64> = sqlx::query_scalar(
        "SELECT item_serial FROM game.item_instance WHERE item_serial IN (9001, 9002, 9003) ORDER BY 1",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(serials, [9_002]);
    let delivered_to: Option<i64> = sqlx::query_scalar(
        "SELECT delivered_character_id FROM game.cash_shop_order WHERE cash_shop_order_id = $1",
    )
    .bind(order)
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(delivered_to, Some(c.second.id.0));
}

// ---------------------------------------------------------------- Task 28 fix round 1

async fn waiting_order(pool: &PgPool, account: AccountId, character: CharacterId) -> i64 {
    set_cash(pool, account, PRICE).await;
    buy(
        &PgCashShop::new(pool.clone()),
        &purchase(account, character, false),
    )
    .await
}

#[tokio::test]
async fn an_order_is_delivered_only_to_a_character_of_its_own_account() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let order = waiting_order(&pool, c.first.account, c.first.id).await;
    // The record names the order's account, the transaction's character is another account's.
    let mut record = txn(c.stranger.id, Vec::new());
    record.shop_order = Some(delivery(order, c.first.account));
    let stolen = items.apply_txn(&record).await;
    assert!(
        matches!(stolen, Err(ItemRepoError::Conflict(_))),
        "{stolen:?}"
    );
    assert!(
        PgCashShop::new(pool).orders(c.first.account).await.unwrap()[0]
            .delivered_at
            .is_none()
    );
}

/// The XP premium kind (an imported table: the test database has no rows).
pub async fn xp_premium_kind(pool: &PgPool) {
    sqlx::raw_sql(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'premium_type' THEN '4' \
                WHEN data_type = 'text' THEN 'x' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'premium_type' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.premium_type (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$",
    )
    .execute(pool)
    .await
    .unwrap();
}

#[tokio::test]
async fn a_delivery_writes_the_premiums_it_gives_in_its_own_transaction() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let order = waiting_order(&pool, c.first.account, c.first.id).await;
    xp_premium_kind(&pool).await;
    let ends = Timestamp::from_second(1_800_000_000 + 720 * 3600).unwrap();
    let premiums = ro_db::AccountPremiumSave {
        rows: vec![ro_db::AccountPremium {
            premium_type: 4,
            active_server: 0,
            expires_at: ends,
            is_active: true,
        }],
        removed: Vec::new(),
    };
    let mut record = txn(c.first.id, Vec::new());
    record.shop_order = Some(Box::new(ShopOrderWrite::Deliver(ShopOrderDelivery {
        order,
        account: c.first.account.0,
        product: PRODUCT,
        reward: None,
        premiums: Some(premiums.clone()),
    })));
    items.apply_txn(&record).await.unwrap();
    let rows: Vec<(i16, i64, bool)> = sqlx::query_as(
        "SELECT premium_type, extract(epoch FROM expires_at)::bigint, is_active \
         FROM game.account_premium WHERE account_id = $1 ORDER BY premium_type",
    )
    .bind(c.first.account.0)
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(rows, [(4, ends.as_second(), true)]);
    // A second delivery of the order writes no premium either.
    sqlx::query("DELETE FROM game.account_premium")
        .execute(&pool)
        .await
        .unwrap();
    let again = items.apply_txn(&record).await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(_))),
        "{again:?}"
    );
    let left: i64 = sqlx::query_scalar("SELECT count(*) FROM game.account_premium")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(left, 0);
}

#[tokio::test]
async fn a_delivered_mount_enters_the_p_list_once_with_the_order() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let order = waiting_order(&pool, c.first.account, c.first.id).await;
    let mut record = txn(c.first.id, Vec::new());
    record.shop_order = Some(delivery(order, c.first.account));
    record.animal = Some(ro_db::CharacterAnimal {
        serial: 777_001,
        item_id: super::POTION,
        expires_at: Some(Timestamp::from_second(1_800_000_000 + 720 * 3600).unwrap()),
        item_flag: 0,
    });
    items.apply_txn(&record).await.unwrap();
    let count = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i64>("SELECT count(*) FROM game.character_animal")
            .fetch_one(&pool)
            .await
            .unwrap()
    };
    assert_eq!(count(pool.clone()).await, 1);
    let mut again = record.clone();
    again.animal.as_mut().unwrap().serial = 777_002;
    let refused = items.apply_txn(&again).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(count(pool).await, 1, "the second send registers nothing");
}

fn paid(account: AccountId, currency: i16, action_points: Option<i64>) -> Box<ShopOrderWrite> {
    Box::new(ShopOrderWrite::Purchase(ro_db::ShopOrderPurchase {
        account: account.0,
        product: PRODUCT,
        price: PRICE,
        currency,
        limited_stock: false,
        action_points: action_points.and_then(NonZeroI64::new),
        rewards: Vec::new(),
    }))
}

async fn set_action_points(pool: &PgPool, character: CharacterId, points: i32) {
    sqlx::query("UPDATE game.character SET action_points = $2 WHERE character_id = $1")
        .bind(character.0)
        .bind(points)
        .execute(pool)
        .await
        .unwrap();
}

#[tokio::test]
async fn action_points_pay_an_order_down_to_the_last_point_and_never_below() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let character = c.first.id;
    set_action_points(&pool, character, i32::try_from(PRICE).unwrap()).await;
    let mut record = txn(character, Vec::new());
    record.shop_order = Some(paid(c.first.account, 2, Some(-PRICE)));
    record.log = vec![ro_db::EconomyLogEntry::Currency {
        currency: ro_db::LoggedCurrency::ActionPoints,
        delta: NonZeroI64::new(-PRICE).unwrap(),
        reason: ReasonCode::new(PURCHASE_REASON).unwrap(),
    }];
    items.apply_txn(&record).await.unwrap();
    let points: i32 =
        sqlx::query_scalar("SELECT action_points FROM game.character WHERE character_id = $1")
            .bind(character.0)
            .fetch_one(&pool)
            .await
            .unwrap();
    assert_eq!(points, 0);
    assert_eq!(order_count(&pool, c.first.account).await, 1);
    let shop = PgCashShop::new(pool.clone());
    assert_eq!(shop.orders(c.first.account).await.unwrap()[0].currency, 2);
    let refused = items.apply_txn(&record).await;
    assert!(
        matches!(refused, Err(ItemRepoError::Conflict(_))),
        "{refused:?}"
    );
    assert_eq!(
        order_count(&pool, c.first.account).await,
        1,
        "nothing written"
    );
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM game.economy_log WHERE kind = 4")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(rows, 1);
}

/// P9-324 (audit A-12): a purchase paid with Action Points or gold lowers a limited stock in the
/// same transaction; the last piece sells once, and the next is refused as sold out (its own error,
/// not a conflict) with nothing paid or written.
#[tokio::test]
async fn the_last_piece_of_a_stock_bought_with_points_sells_once_and_the_next_is_sold_out() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let character = c.first.id;
    let points = |pool: PgPool| async move {
        sqlx::query_scalar::<_, i32>(
            "SELECT action_points FROM game.character WHERE character_id = $1",
        )
        .bind(character.0)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    let stock = |pool: PgPool| async move {
        sqlx::query_scalar::<_, Option<i32>>(
            "SELECT stock FROM content.cash_shop_product WHERE cash_shop_product_id = $1",
        )
        .bind(PRODUCT)
        .fetch_one(&pool)
        .await
        .unwrap()
    };
    set_action_points(&pool, character, i32::try_from(PRICE * 2).unwrap()).await;
    sqlx::query("UPDATE content.cash_shop_product SET stock = 1 WHERE cash_shop_product_id = $1")
        .bind(PRODUCT)
        .execute(&pool)
        .await
        .unwrap();
    let mut order = paid(c.first.account, 2, Some(-PRICE));
    if let ShopOrderWrite::Purchase(purchase) = order.as_mut() {
        purchase.limited_stock = true;
    }
    let mut record = txn(character, Vec::new());
    record.shop_order = Some(order);
    items.apply_txn(&record).await.unwrap();
    // Vacuum guard: the first purchase paid and took the last piece.
    assert_eq!(points(pool.clone()).await, i32::try_from(PRICE).unwrap());
    assert_eq!(stock(pool.clone()).await, Some(0));
    assert_eq!(order_count(&pool, c.first.account).await, 1);
    let refused = items.apply_txn(&record).await;
    assert!(
        matches!(refused, Err(ItemRepoError::SoldOut)),
        "{refused:?}"
    );
    assert_eq!(
        points(pool.clone()).await,
        i32::try_from(PRICE).unwrap(),
        "nothing paid"
    );
    assert_eq!(stock(pool.clone()).await, Some(0));
    assert_eq!(
        order_count(&pool, c.first.account).await,
        1,
        "nothing written"
    );
}

#[tokio::test]
async fn a_coin_order_is_paid_by_the_gold_change_of_its_transaction() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    // The cast carries 100 gold.
    let mut record = txn(c.first.id, Vec::new());
    record.gold = Some(ro_db::GoldChange {
        delta: NonZeroI64::new(-60).unwrap(),
        cap: 2_100_000_000,
    });
    record.shop_order = Some(paid(c.first.account, 3, None));
    items.apply_txn(&record).await.unwrap();
    items.apply_txn(&record).await.expect_err("40 gold left");
    assert_eq!(order_count(&pool, c.first.account).await, 1);
}

#[tokio::test]
async fn every_waiting_order_stays_in_the_box_however_many_are_newer() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let account = c.first.account;
    let shop = PgCashShop::new(pool.clone());
    let total = ro_db::ORDER_PAGE_LIMIT + 5;
    set_cash(&pool, account, PRICE * total).await;
    let mut first = None;
    for _ in 0..total {
        let order = buy(&shop, &purchase(account, c.first.id, false)).await;
        first.get_or_insert(order);
    }
    // Every order but the oldest is delivered.
    sqlx::query(
        "UPDATE game.cash_shop_order SET delivered_at = now(), delivered_character_id = character_id \
         WHERE cash_shop_order_id <> $1",
    )
    .bind(first.unwrap())
    .execute(&pool)
    .await
    .unwrap();
    let listed = shop.orders(account).await.unwrap();
    assert!(
        listed
            .iter()
            .any(|o| Some(o.order) == first && o.delivered_at.is_none())
    );
    assert!(listed.len() <= usize::try_from(ro_db::ORDER_PAGE_LIMIT + 1).unwrap());
}

/// K212 and the official Turkish list of 2023-01 (forum F 16524, K411 (17); content/1015): the premiums, Magic
/// Puppet, Power Up, Redemption Scroll and the two Skill Recovery Scrolls cannot be given as gifts.
#[tokio::test]
async fn the_official_gift_ban_list_is_not_giftable() {
    let (db, _, _, _) = pg().await;
    let refused: Vec<i32> = sqlx::query_scalar(
        "SELECT cash_shop_product_id FROM content.cash_shop_product WHERE NOT is_giftable \
         ORDER BY cash_shop_product_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(
        refused,
        [265, 285, 304, 305, 306, 307, 315, 321, 329, 334, 486]
    );
    let giftable: bool = sqlx::query_scalar(
        "SELECT is_giftable FROM content.cash_shop_product WHERE cash_shop_product_id = $1",
    )
    .bind(PRODUCT)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert!(giftable, "vacuum guard: an ordinary product stays giftable");
}
