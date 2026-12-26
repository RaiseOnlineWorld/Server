//! The web shop's cart and gifts on Postgres (Phase 4 Task 36, K212): a purchase of several lines is
//! one transaction, all or nothing; a gift is paid by the buyer and waits in the box of the
//! recipient's account. The anti-dupe steps: two carts at once, two carts that name their products in
//! opposite order, a cart and a gift that race for the last piece, a recipient deleted in between, an
//! unknown commit outcome followed by the final saves, and a storm of all of them.

use ro_db::{
    AccountPremium, AccountPremiumSave, CashPurchase, CashShopError, CharacterRepo, GiftCandidate,
    GiftRecipient, ItemRepo, ItemRepoError, PgCashShop, PgPool, ShopGift, ShopOrderDelivery,
    ShopOrderWrite,
};
use ro_util::{AccountId, CharacterId};

use super::cash_shop::{
    PRICE, PRODUCT, at, buy, cash_rows, delivery, line, order_count, purchase, set_cash,
    xp_premium_kind,
};
use super::{Cast, pg, snapshot, txn};

/// Defense Scroll and Beast Armor, 200 and 1000 Rise Cash (content/0054).
const SCROLL: i32 = 162;
const SCROLL_PRICE: i64 = 200;
const ARMOR: i32 = 94;
const ARMOR_PRICE: i64 = 1_000;

async fn set_stock(pool: &PgPool, product: i32, stock: Option<i32>) {
    sqlx::query("UPDATE content.cash_shop_product SET stock = $2 WHERE cash_shop_product_id = $1")
        .bind(product)
        .bind(stock)
        .execute(pool)
        .await
        .unwrap();
}

async fn stock(pool: &PgPool, product: i32) -> Option<i32> {
    sqlx::query_scalar(
        "SELECT stock FROM content.cash_shop_product WHERE cash_shop_product_id = $1",
    )
    .bind(product)
    .fetch_one(pool)
    .await
    .unwrap()
}

async fn delete_character(pool: &PgPool, character: CharacterId) {
    sqlx::query("UPDATE game.character SET deleted_at = now() WHERE character_id = $1")
        .bind(character.0)
        .execute(pool)
        .await
        .unwrap();
}

/// A cart of two Kitty and one Defense Scroll, both with a stock: 1200 Cash.
fn cart(account: AccountId, character: CharacterId) -> CashPurchase {
    CashPurchase {
        lines: vec![
            line(SCROLL, SCROLL_PRICE, 1, true),
            line(PRODUCT, PRICE, 2, true),
        ],
        ..purchase(account, character, true)
    }
}
const CART_COST: i64 = 2 * PRICE + SCROLL_PRICE;

/// One Kitty of the first account for the stranger's character.
pub fn gift(c: &Cast, message: Option<&str>) -> CashPurchase {
    CashPurchase {
        recipient: Some(GiftRecipient {
            account: c.stranger.account,
            character: c.stranger.id,
            message: message.map(str::to_owned),
        }),
        ..purchase(c.first.account, c.first.id, true)
    }
}

#[tokio::test]
async fn a_cart_writes_one_order_and_one_cash_row_for_each_piece() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    set_cash(&pool, account, CART_COST).await;
    set_stock(&pool, PRODUCT, Some(5)).await;
    set_stock(&pool, SCROLL, Some(1)).await;
    let orders = shop
        .buy_with_cash(&cart(account, c.first.id))
        .await
        .unwrap();
    assert_eq!(orders.len(), 3);
    assert_eq!(shop.cash(account).await.unwrap(), Some(0));
    assert_eq!(stock(&pool, PRODUCT).await, Some(3));
    assert_eq!(stock(&pool, SCROLL).await, Some(0));
    let mut listed: Vec<(i32, i64)> = shop
        .orders(account)
        .await
        .unwrap()
        .iter()
        .map(|o| (o.product, o.price))
        .collect();
    listed.sort_unstable();
    assert_eq!(
        listed,
        [(PRODUCT, PRICE), (PRODUCT, PRICE), (SCROLL, SCROLL_PRICE)]
    );
    let deltas: Vec<i64> = cash_rows(&pool, c.first.id)
        .await
        .iter()
        .map(|row| row.2)
        .collect();
    assert_eq!(deltas, [-PRICE, -PRICE, -SCROLL_PRICE]);
}

#[tokio::test]
async fn one_line_that_cannot_be_bought_refuses_the_whole_cart() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let account = c.first.account;
    // The second line by number is sold out, after the first one's stock was lowered.
    set_cash(&pool, account, CART_COST).await;
    set_stock(&pool, PRODUCT, Some(5)).await;
    set_stock(&pool, SCROLL, Some(0)).await;
    let sold_out = shop.buy_with_cash(&cart(account, c.first.id)).await;
    assert!(
        matches!(sold_out, Err(CashShopError::SoldOut(SCROLL))),
        "{sold_out:?}"
    );
    // One piece short of a line's quantity is sold out too.
    set_stock(&pool, SCROLL, Some(1)).await;
    set_stock(&pool, PRODUCT, Some(1)).await;
    let short = shop.buy_with_cash(&cart(account, c.first.id)).await;
    assert!(
        matches!(short, Err(CashShopError::SoldOut(PRODUCT))),
        "{short:?}"
    );
    set_stock(&pool, PRODUCT, Some(5)).await;
    set_cash(&pool, account, CART_COST - 1).await;
    let poor = shop.buy_with_cash(&cart(account, c.first.id)).await;
    assert!(
        matches!(poor, Err(CashShopError::NotEnoughCash)),
        "{poor:?}"
    );
    let empty = CashPurchase {
        lines: Vec::new(),
        ..cart(account, c.first.id)
    };
    let nothing = shop.buy_with_cash(&empty).await;
    assert!(
        matches!(nothing, Err(CashShopError::NothingToBuy)),
        "{nothing:?}"
    );
    assert_eq!(shop.cash(account).await.unwrap(), Some(CART_COST - 1));
    assert_eq!(stock(&pool, PRODUCT).await, Some(5));
    assert_eq!(stock(&pool, SCROLL).await, Some(1));
    assert_eq!(order_count(&pool, account).await, 0);
    assert!(cash_rows(&pool, c.first.id).await.is_empty());
    // Vacuum guard: the same cart is bought once the Cash is there.
    set_cash(&pool, account, CART_COST).await;
    shop.buy_with_cash(&cart(account, c.first.id))
        .await
        .unwrap();
}

#[tokio::test]
async fn two_carts_at_once_cannot_both_spend_the_same_cash() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let account = c.first.account;
    set_stock(&pool, PRODUCT, None).await;
    set_stock(&pool, SCROLL, None).await;
    let unlimited = |character| {
        let mut cart = cart(account, character);
        for line in &mut cart.lines {
            line.limited_stock = false;
        }
        cart
    };
    let rounds = 8_u8;
    for round in 0..rounds {
        // Enough for one cart and all but one coin of a second.
        set_cash(&pool, account, 2 * CART_COST - 1).await;
        let (a, b) = (PgCashShop::new(pool.clone()), PgCashShop::new(pool.clone()));
        let (first, second) = (unlimited(c.first.id), unlimited(c.second.id));
        let (x, y) = tokio::join!(a.buy_with_cash(&first), b.buy_with_cash(&second));
        assert_eq!(
            usize::from(x.is_ok()) + usize::from(y.is_ok()),
            1,
            "{x:?} {y:?}"
        );
        assert_eq!(a.cash(account).await.unwrap(), Some(CART_COST - 1));
        assert_eq!(
            order_count(&pool, account).await,
            3 * (i64::from(round) + 1),
            "whole carts only"
        );
    }
}

/// The locks go by product number whatever the cart's order, so neither waits for the other in a
/// circle.
#[tokio::test]
async fn two_carts_that_name_their_products_in_opposite_order_both_go_through() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let rounds = 20;
    for product in [PRODUCT, SCROLL, ARMOR] {
        set_stock(&pool, product, Some(2 * rounds)).await;
    }
    for account in [c.first.account, c.stranger.account] {
        set_cash(&pool, account, 1_000_000).await;
    }
    let lines = vec![
        line(PRODUCT, PRICE, 1, true),
        line(ARMOR, ARMOR_PRICE, 1, true),
        line(SCROLL, SCROLL_PRICE, 1, true),
    ];
    let forward = CashPurchase {
        lines: lines.clone(),
        ..purchase(c.first.account, c.first.id, true)
    };
    let backward = CashPurchase {
        lines: lines.into_iter().rev().collect(),
        ..purchase(c.stranger.account, c.stranger.id, true)
    };
    for _ in 0..rounds {
        let (a, b) = (PgCashShop::new(pool.clone()), PgCashShop::new(pool.clone()));
        let (x, y) = tokio::join!(a.buy_with_cash(&forward), b.buy_with_cash(&backward));
        x.unwrap();
        y.unwrap();
    }
    for product in [PRODUCT, SCROLL, ARMOR] {
        assert_eq!(stock(&pool, product).await, Some(0), "{product}");
    }
}

#[tokio::test]
async fn a_gift_is_paid_by_the_buyer_and_waits_in_the_recipients_box_only() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    set_cash(&pool, c.first.account, PRICE).await;
    set_cash(&pool, c.stranger.account, 77).await;
    set_stock(&pool, PRODUCT, Some(1)).await;
    let order = buy(&shop, &gift(&c, Some("Happy birthday"))).await;
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(0));
    assert_eq!(shop.cash(c.stranger.account).await.unwrap(), Some(77));
    assert_eq!(cash_rows(&pool, c.first.id).await.len(), 1);
    assert!(cash_rows(&pool, c.stranger.id).await.is_empty());
    let seen = |sent, character: &str| {
        Some(ShopGift {
            sent,
            character: character.to_owned(),
            message: Some("Happy birthday".to_owned()),
            given_at: Some(at()),
        })
    };
    let received = shop.orders(c.stranger.account).await.unwrap();
    assert_eq!(received.len(), 1);
    assert_eq!(
        (received[0].order, &received[0].gift),
        (order, &seen(false, &c.first.name))
    );
    let sent = shop.orders(c.first.account).await.unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].gift, seen(true, &c.stranger.name));
    // The buyer cannot send it into the game, under its own account or the recipient's.
    for account in [c.first.account, c.stranger.account] {
        let mut record = txn(c.first.id, Vec::new());
        record.shop_order = Some(delivery(order, account));
        let refused = items.apply_txn(&record).await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "{refused:?}"
        );
    }
    let mut record = txn(c.stranger.id, Vec::new());
    record.shop_order = Some(delivery(order, c.stranger.account));
    items.apply_txn(&record).await.unwrap();
    let again = items.apply_txn(&record).await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(_))),
        "{again:?}"
    );
    let delivered = shop.orders(c.stranger.account).await.unwrap();
    assert!(delivered[0].delivered_at.is_some());
}

#[tokio::test]
async fn a_gift_goes_to_a_living_character_of_an_open_account() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let candidate = GiftCandidate {
        account: c.stranger.account,
        character: c.stranger.id,
        nation: c.stranger.nation,
        race: c.stranger.race,
        class: c.stranger.class,
        level: c.stranger.level,
    };
    for name in ["BankHeroC", "bankheroc"] {
        assert_eq!(shop.gift_candidate(name).await.unwrap(), Some(candidate));
    }
    for name in ["BankHero", "BankHero%", ""] {
        assert_eq!(shop.gift_candidate(name).await.unwrap(), None, "{name}");
    }
    let status = async |status: &str| {
        sqlx::query("UPDATE game.account SET status = $2 WHERE account_id = $1")
            .bind(c.stranger.account.0)
            .bind(status)
            .execute(&pool)
            .await
            .unwrap();
    };
    set_cash(&pool, c.first.account, PRICE).await;
    set_stock(&pool, PRODUCT, Some(3)).await;
    // The recipient was found, then its account closed, or the character was deleted.
    status("closed").await;
    assert_eq!(shop.gift_candidate("BankHeroC").await.unwrap(), None);
    let closed = shop.buy_with_cash(&gift(&c, None)).await;
    assert!(
        matches!(closed, Err(CashShopError::RecipientGone)),
        "{closed:?}"
    );
    status("active").await;
    delete_character(&pool, c.stranger.id).await;
    assert_eq!(shop.gift_candidate("BankHeroC").await.unwrap(), None);
    let deleted = shop.buy_with_cash(&gift(&c, None)).await;
    assert!(
        matches!(deleted, Err(CashShopError::RecipientGone)),
        "{deleted:?}"
    );
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(PRICE));
    assert_eq!(stock(&pool, PRODUCT).await, Some(3));
    assert_eq!(order_count(&pool, c.first.account).await, 0);
    assert!(cash_rows(&pool, c.first.id).await.is_empty());
}

/// The recipient's character is deleted while the gift waits: the gift is its account's and another
/// character of the account takes it.
#[tokio::test]
async fn a_gift_outlives_the_character_it_was_named_for() {
    let (db, items, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    set_cash(&pool, c.stranger.account, PRICE).await;
    let order = buy(
        &shop,
        &CashPurchase {
            recipient: Some(GiftRecipient {
                account: c.first.account,
                character: c.first.id,
                message: None,
            }),
            ..purchase(c.stranger.account, c.stranger.id, false)
        },
    )
    .await;
    delete_character(&pool, c.first.id).await;
    let waiting = shop.orders(c.first.account).await.unwrap();
    assert_eq!(waiting.len(), 1);
    assert!(waiting[0].delivered_at.is_none());
    let mut record = txn(c.second.id, Vec::new());
    record.shop_order = Some(delivery(order, c.first.account));
    items.apply_txn(&record).await.unwrap();
}

#[tokio::test]
async fn a_cart_and_a_gift_cannot_both_get_the_last_piece() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    let rounds = 8;
    let mut orders = 0;
    for _ in 0..rounds {
        set_stock(&pool, PRODUCT, Some(1)).await;
        set_cash(&pool, c.first.account, PRICE).await;
        set_cash(&pool, c.stranger.account, PRICE).await;
        let (a, b) = (PgCashShop::new(pool.clone()), PgCashShop::new(pool.clone()));
        let given = gift(&c, None);
        let own = purchase(c.stranger.account, c.stranger.id, true);
        let (x, y) = tokio::join!(a.buy_with_cash(&given), b.buy_with_cash(&own));
        let (won, lost) = if x.is_ok() { (x, y) } else { (y, x) };
        assert!(won.is_ok(), "{won:?}");
        assert!(
            matches!(lost, Err(CashShopError::SoldOut(PRODUCT))),
            "{lost:?}"
        );
        orders += 1;
        assert_eq!(stock(&pool, PRODUCT).await, Some(0));
        let left = shop.cash(c.first.account).await.unwrap().unwrap()
            + shop.cash(c.stranger.account).await.unwrap().unwrap();
        assert_eq!(left, PRICE, "the loser pays nothing");
    }
    let written: i64 = sqlx::query_scalar("SELECT count(*) FROM game.cash_shop_order")
        .fetch_one(&pool)
        .await
        .unwrap();
    assert_eq!(written, orders);
}

/// The answers of the gift's purchase and of its delivery are lost although both committed; the two
/// players' final saves follow. Nothing of the payment, the order or the delivered premium changes.
#[tokio::test]
async fn final_saves_after_a_lost_answer_change_nothing_of_a_gift() {
    let (db, items, characters, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    xp_premium_kind(&pool).await;
    set_cash(&pool, c.first.account, PRICE + 1).await;
    set_stock(&pool, PRODUCT, Some(1)).await;
    let order = buy(&shop, &gift(&c, None)).await;
    // The save of a player whose outcome is unknown carries no premiums (Task 28, R1-I-1).
    characters.save_snapshot(&snapshot(&c.first)).await.unwrap();
    assert_eq!(shop.cash(c.first.account).await.unwrap(), Some(1));
    let ends = at() + jiff::SignedDuration::from_hours(720);
    let mut record = txn(c.stranger.id, Vec::new());
    record.shop_order = Some(Box::new(ShopOrderWrite::Deliver(ShopOrderDelivery {
        order,
        account: c.stranger.account.0,
        product: PRODUCT,
        reward: None,
        premiums: Some(AccountPremiumSave {
            rows: vec![AccountPremium {
                premium_type: 4,
                active_server: 0,
                expires_at: ends,
                is_active: true,
            }],
            removed: Vec::new(),
        }),
    })));
    items.apply_txn(&record).await.unwrap();
    characters
        .save_snapshot(&snapshot(&c.stranger))
        .await
        .unwrap();
    let stored: Vec<(i64, i64)> = sqlx::query_as(
        "SELECT account_id, extract(epoch FROM expires_at)::bigint FROM game.account_premium",
    )
    .fetch_all(&pool)
    .await
    .unwrap();
    assert_eq!(stored, [(c.stranger.account.0, ends.as_second())]);
    // The player tries again after its return: the gift was delivered once.
    let again = items.apply_txn(&record).await;
    assert!(
        matches!(again, Err(ItemRepoError::Conflict(_))),
        "{again:?}"
    );
}

/// Carts, gifts both ways and single purchases of two accounts, all at once, on a stock and a balance
/// that cannot cover them all: Cash, stock, orders and economy rows agree afterwards.
#[tokio::test]
async fn a_storm_of_carts_and_gifts_keeps_the_books() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let (first, other) = (c.first.account, c.stranger.account);
    let (cash, pieces) = (6_000, 9);
    set_cash(&pool, first, cash).await;
    set_cash(&pool, other, cash).await;
    set_stock(&pool, PRODUCT, Some(pieces)).await;
    set_stock(&pool, SCROLL, Some(pieces)).await;
    let back = CashPurchase {
        recipient: Some(GiftRecipient {
            account: first,
            character: c.second.id,
            message: Some("back".to_owned()),
        }),
        ..purchase(other, c.stranger.id, true)
    };
    let mut running = tokio::task::JoinSet::new();
    let tried = 24;
    for step in 0..tried {
        let wanted = match step % 4 {
            0 => cart(first, c.first.id),
            1 => cart(other, c.stranger.id),
            2 => gift(&c, None),
            _ => back.clone(),
        };
        let shop = PgCashShop::new(pool.clone());
        running.spawn(async move { shop.buy_with_cash(&wanted).await });
    }
    let (mut bought, mut refused) = (0, 0);
    while let Some(done) = running.join_next().await {
        match done.unwrap() {
            Ok(orders) => bought += orders.len(),
            Err(CashShopError::SoldOut(_) | CashShopError::NotEnoughCash) => refused += 1,
            Err(other) => panic!("no deadlock and no other failure: {other:?}"),
        }
    }
    assert!(
        bought > 0 && refused > 0,
        "vacuum guard: {bought} {refused}"
    );
    let shop = PgCashShop::new(pool.clone());
    let left = shop.cash(first).await.unwrap().unwrap() + shop.cash(other).await.unwrap().unwrap();
    let (orders, paid): (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(price), 0)::bigint FROM game.cash_shop_order",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    let (rows, logged): (i64, i64) = sqlx::query_as(
        "SELECT count(*), coalesce(sum(currency_delta), 0)::bigint FROM game.economy_log WHERE kind = 3",
    )
    .fetch_one(&pool)
    .await
    .unwrap();
    assert_eq!(orders, i64::try_from(bought).unwrap());
    assert_eq!(rows, orders);
    assert_eq!(paid, 2 * cash - left);
    assert_eq!(logged, -paid);
    let gone =
        2 * pieces - stock(&pool, PRODUCT).await.unwrap() - stock(&pool, SCROLL).await.unwrap();
    assert_eq!(i64::from(gone), orders);
}

/// What waits comes first, however old: a gift received and an own order before the newer delivered
/// one and the gift sent.
#[tokio::test]
async fn the_box_lists_what_waits_first() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let shop = PgCashShop::new(pool.clone());
    set_cash(&pool, c.first.account, 10 * PRICE).await;
    set_cash(&pool, c.stranger.account, PRICE).await;
    set_stock(&pool, PRODUCT, Some(10)).await;
    let own = buy(&shop, &purchase(c.first.account, c.first.id, false)).await;
    let received = buy(
        &shop,
        &CashPurchase {
            recipient: Some(GiftRecipient {
                account: c.first.account,
                character: c.first.id,
                message: None,
            }),
            ..purchase(c.stranger.account, c.stranger.id, false)
        },
    )
    .await;
    let delivered = buy(&shop, &purchase(c.first.account, c.first.id, false)).await;
    let sent = buy(&shop, &gift(&c, None)).await;
    sqlx::query(
        "UPDATE game.cash_shop_order SET delivered_at = now(), delivered_character_id = character_id \
         WHERE cash_shop_order_id = $1",
    )
    .bind(delivered)
    .execute(&pool)
    .await
    .unwrap();
    let listed: Vec<i64> = shop
        .orders(c.first.account)
        .await
        .unwrap()
        .iter()
        .map(|o| o.order)
        .collect();
    assert_eq!(listed, [received, own, sent, delivered]);
}

/// Recipient account, recipient character, message, and the constraint that refuses them.
type GiftCase<'a> = (Option<i64>, Option<i64>, Option<&'a str>, Option<&'a str>);

#[tokio::test]
async fn the_gift_constraints_refuse_what_the_document_excludes() {
    let (db, _, _, c) = pg().await;
    let pool = db.pool().clone();
    let longest = "\u{15f}".repeat(200);
    let too_long = format!("{longest}x");
    let (own, other) = (c.first.account.0, c.stranger.account.0);
    let cases: [GiftCase<'_>; 7] = [
        (Some(other), Some(c.stranger.id.0), Some(&longest), None),
        (
            Some(own),
            Some(c.second.id.0),
            None,
            Some("cash_shop_order_recipient_check"),
        ),
        (
            Some(other),
            None,
            None,
            Some("cash_shop_order_recipient_check"),
        ),
        (
            None,
            Some(c.stranger.id.0),
            None,
            Some("cash_shop_order_recipient_check"),
        ),
        (
            None,
            None,
            Some("no recipient"),
            Some("cash_shop_order_gift_message_check"),
        ),
        (
            Some(other),
            Some(c.stranger.id.0),
            Some(&too_long),
            Some("cash_shop_order_gift_message_check"),
        ),
        (
            Some(i64::from(i32::MAX)),
            Some(c.stranger.id.0),
            None,
            Some("cash_shop_order_recipient_account_id_fkey"),
        ),
    ];
    for (account, character, message, expected) in cases {
        let written = sqlx::query(
            "INSERT INTO game.cash_shop_order (account_id, character_id, cash_shop_product_id, price, \
             currency, ordered_at, recipient_account_id, recipient_character_id, gift_message) \
             VALUES ($1, $2, $3, 1, 1, now(), $4, $5, $6)",
        )
        .bind(own)
        .bind(c.first.id.0)
        .bind(PRODUCT)
        .bind(account)
        .bind(character)
        .bind(message)
        .execute(&pool)
        .await;
        let refused = written.err().and_then(|e| {
            e.as_database_error()
                .and_then(|e| e.constraint().map(str::to_owned))
        });
        assert_eq!(refused.as_deref(), expected);
    }
}
