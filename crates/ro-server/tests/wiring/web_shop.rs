//! The web shop's real world and database side (`ShopBridge`, Phase 4 Task 28 fix round 1, I-3):
//! the session checks, the purchase checks before anything is paid, and the orders box's token
//! against the session key the game carries. World is a fake that names one live session.

use std::net::IpAddr;
use std::sync::{Arc, Mutex};

use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId, Nation};
use ro_db::test_support::TestDb;
use ro_db::{PgCashShop, PgCharacterRepo};
use ro_game::cash_shop::WaitingOrder;
use ro_game::cash_shop::token::{KEY_BYTES, ShopKey};
use ro_login::webshop::cart::CartLine;
use ro_login::webshop::{ShopFailure, ShopFuture, ShopGateway};
use ro_protocol::enums::{
    CashShopCategory, CashShopCurrency, EconomyCounterpartKind, ServerEconomyReason,
};
use ro_server::web_shop::{ShopBridge, ShopWorld};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, Clock, ManualClock};

use crate::common::{
    ACTION_POINT_PRICE, ACTION_POINT_PRODUCT, SHOP_ITEM, account_with_character, seed,
};

/// A test session key (the fake world's own, not a credential).
const KEY: &str = "0011223344556677aabb";
const PRICE: i64 = 500;

struct FakeWorld {
    account: AccountId,
    character: CharacterId,
    in_game: bool,
    purchases: Mutex<Vec<CashShopProductId>>,
    /// The session lookups with the address they named (K309 (6)).
    lookups: Mutex<Vec<(&'static str, Option<IpAddr>)>>,
}

impl ShopWorld for FakeWorld {
    fn session_character<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<(AccountId, CharacterId)>, ShopFailure>> {
        self.lookups.lock().unwrap().push(("character", from));
        let found = (key.as_str() == KEY).then_some((self.account, self.character));
        Box::pin(async move { Ok(found) })
    }
    fn session_account<'a>(
        &'a self,
        key: &'a SessionKey,
        from: Option<IpAddr>,
    ) -> ShopFuture<'a, Result<Option<AccountId>, ShopFailure>> {
        self.lookups.lock().unwrap().push(("account", from));
        let found = (key.as_str() == KEY).then_some(self.account);
        Box::pin(async move { Ok(found) })
    }
    fn in_game(&self, character: CharacterId) -> ShopFuture<'_, Result<bool, ShopFailure>> {
        let playing = self.in_game && character == self.character;
        Box::pin(async move { Ok(playing) })
    }
    fn purchase(
        &self,
        _character: CharacterId,
        product: CashShopProductId,
    ) -> ShopFuture<'_, Result<(), ShopFailure>> {
        self.purchases.lock().unwrap().push(product);
        Box::pin(async { Ok(()) })
    }
}

fn product(id: i32, edit: impl FnOnce(&mut CashShopProduct)) -> CashShopProduct {
    let mut p = CashShopProduct {
        id: CashShopProductId(id),
        name: format!("p{id}"),
        description: String::new(),
        price: PRICE,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::General, 0)],
        images: Vec::new(),
        items: vec![CashShopItem {
            item: SHOP_ITEM,
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    };
    edit(&mut p);
    p
}

/// Product numbers the database knows (content 0054): only 54 is ever paid.
const GOOD: i32 = 54;
const OFF_SALE: i32 = 10;
const SOLD_OUT: i32 = 11;
const ELMORAD: i32 = 12;
const LEVEL_70: i32 = 13;
const ACTION_POINTS: i32 = 14;
const NO_ITEM: i32 = 15;
/// Skill Recovery Scroll, which the shop marks as no gift.
const NO_GIFT: i32 = 315;
/// Limited to two pieces.
const LAST_TWO: i32 = 162;
/// XP Premium with one free piece.
const PREMIUM: i32 = 304;

fn content() -> ro_content::Content {
    crate::common::content_builder()
        .cash_shop_product(product(GOOD, |_| ()))
        .cash_shop_product(product(OFF_SALE, |p| p.is_on_sale = false))
        .cash_shop_product(product(SOLD_OUT, |p| p.stock = Some(0)))
        .cash_shop_product(product(ELMORAD, |p| {
            p.limits.nation = Some(Nation::Elmorad)
        }))
        .cash_shop_product(product(LEVEL_70, |p| p.limits.required_level = Some(70)))
        .cash_shop_product(product(ACTION_POINTS, |p| {
            p.currency = CashShopCurrency::ActionPoint
        }))
        .cash_shop_product(product(NO_ITEM, |p| p.items.clear()))
        .cash_shop_product(product(NO_GIFT, |p| p.is_giftable = false))
        .cash_shop_product(product(LAST_TWO, |p| p.stock = Some(2)))
        .cash_shop_product(product(PREMIUM, |p| {
            p.premiums = vec![ro_content::CashShopPremium {
                kind: ro_content::PremiumKind(4),
                hours: 720,
            }];
        }))
        .with_premiums()
        .build()
        .unwrap()
}

struct Setup {
    db: TestDb,
    bridge: ShopBridge<FakeWorld>,
    world: Arc<FakeWorld>,
    account: AccountId,
}

async fn setup(in_game: bool) -> Setup {
    let db = TestDb::pooled().await;
    seed(&db).await;
    let (account, character) = account_with_character(&db, "ShopBuyer").await;
    let world = Arc::new(FakeWorld {
        account: account.id,
        character,
        in_game,
        purchases: Mutex::new(Vec::new()),
        lookups: Mutex::new(Vec::new()),
    });
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(1_800_000_000_000));
    let bridge = ShopBridge::new(
        Arc::clone(&world),
        Arc::new(PgCharacterRepo::new(db.pool().clone())),
        Arc::new(PgCashShop::new(db.pool().clone())),
        Arc::new(content()),
        ShopKey::new([9; KEY_BYTES]),
        clock,
    );
    sqlx::query("UPDATE game.account SET cash = 10000 WHERE account_id = $1")
        .bind(account.id.0)
        .execute(db.pool())
        .await
        .unwrap();
    Setup {
        db,
        bridge,
        world,
        account: account.id,
    }
}

async fn written(db: &TestDb, account: AccountId) -> (i64, i64, i64) {
    let cash: i64 = sqlx::query_scalar("SELECT cash FROM game.account WHERE account_id = $1")
        .bind(account.0)
        .fetch_one(db.pool())
        .await
        .unwrap();
    let orders: i64 = sqlx::query_scalar("SELECT count(*) FROM game.cash_shop_order")
        .fetch_one(db.pool())
        .await
        .unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM game.economy_log")
        .fetch_one(db.pool())
        .await
        .unwrap();
    (cash, orders, rows)
}

#[tokio::test]
async fn the_session_must_be_the_accounts_and_its_character_in_the_game() {
    let s = setup(true).await;
    let key = SessionKey::new(KEY.to_owned());
    assert!(s.bridge.open(&key, s.account.0).await.is_ok());
    assert_eq!(
        s.bridge.open(&key, s.account.0 + 1).await,
        Err(ShopFailure::SessionRejected)
    );
    let other = SessionKey::new("ffffffffffffffffffff".to_owned());
    assert_eq!(
        s.bridge.open(&other, s.account.0).await,
        Err(ShopFailure::SessionRejected)
    );
    let away = setup(false).await;
    assert_eq!(
        away.bridge.open(&key, away.account.0).await,
        Err(ShopFailure::NotInGame)
    );
}

/// K309 (6): a shop request from an address asks World with it at both lookups, so the session of a GM
/// answers only at the address of the GM's login (World's side: `ro-game` `tests/transfer/gm_session.rs`).
#[tokio::test]
async fn the_shop_asks_world_with_the_requests_address() {
    let s = setup(true).await;
    let from = IpAddr::from([198, 51, 100, 7]);
    let key = SessionKey::new(KEY.to_owned());
    assert!(s.bridge.open_from(&key, s.account.0, from).await.is_ok());
    let other = SessionKey::new("ffffffffffffffffffff".to_owned());
    assert_eq!(
        s.bridge.open_from(&other, s.account.0, from).await,
        Err(ShopFailure::SessionRejected)
    );
    assert!(s.bridge.open(&key, s.account.0).await.is_ok());
    assert_eq!(
        *s.world.lookups.lock().unwrap(),
        [
            ("character", Some(from)),
            ("character", Some(from)),
            ("account", Some(from)),
            ("character", None),
        ]
    );
}

#[tokio::test]
async fn a_purchase_is_checked_before_anything_is_paid() {
    let s = setup(true).await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let refused = [OFF_SALE, SOLD_OUT, ELMORAD, LEVEL_70, NO_ITEM, 999];
    // Vacuum guard: every refusal kind is tried.
    assert_eq!(refused.len(), 6);
    for id in refused {
        let answer = s.bridge.buy(&session, CashShopProductId(id)).await;
        assert!(
            matches!(answer, Err(ShopFailure::Refused(_))),
            "{id}: {answer:?}"
        );
        assert_eq!(written(&s.db, s.account).await, (10_000, 0, 0), "{id}");
    }
    s.bridge
        .buy(&session, CashShopProductId(GOOD))
        .await
        .unwrap();
    assert_eq!(written(&s.db, s.account).await, (10_000 - PRICE, 1, 1));
    // An Action Point product goes to the character's instance; the account's Cash stays.
    s.bridge
        .buy(&session, CashShopProductId(ACTION_POINTS))
        .await
        .unwrap();
    assert_eq!(
        *s.world.purchases.lock().unwrap(),
        [CashShopProductId(ACTION_POINTS)]
    );
    assert_eq!(written(&s.db, s.account).await, (10_000 - PRICE, 1, 1));
}

/// The waiting order `order` of the product [`GOOD`].
fn waiting(order: i64) -> WaitingOrder {
    WaitingOrder {
        order,
        product: CashShopProductId(GOOD),
        reward: None,
    }
}

#[tokio::test]
async fn the_orders_box_token_fits_the_session_key_the_game_carries() {
    let s = setup(true).await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    s.bridge
        .buy(&session, CashShopProductId(GOOD))
        .await
        .unwrap();
    let orders = s.bridge.orders(&session).await.unwrap();
    assert_eq!(orders.len(), 1);
    let secret = orders[0]
        .secret
        .clone()
        .expect("a waiting order carries its token");
    // The instance checks it with its player's account and session key (`instance/web_shop.rs`), over
    // the whole `HASH`: the product and what the order keeps of it (Phase 8 Task 12).
    let hash = &orders[0].hash;
    assert!(hash.starts_with(&format!("{GOOD};")), "{hash}");
    let key = ShopKey::new([9; KEY_BYTES]);
    assert!(key.verify_of(&secret, orders[0].order, hash, s.account, KEY));
    assert!(!key.verify_of(&secret, orders[0].order, hash, s.account, "another"));
    assert!(!key.verify(&secret, &waiting(orders[0].order), s.account, KEY));
}

#[tokio::test]
async fn cash_give_answers_with_the_account_its_audit_line_names() {
    let s = setup(true).await;
    let handler = ro_server::web_shop::cash_give_handler(
        Arc::new(PgCashShop::new(s.db.pool().clone())),
        Arc::new(ManualClock::new(1_800_000_000_000)),
    );
    let args = vec![s.world.character.0.to_string(), "50000".to_owned()];
    let answer = handler(args).await.unwrap();
    assert_eq!(answer["account_id"], s.account.0);
    assert_eq!(answer["cash"], 60_000);
}

/// Re-review R1-M-4: the production World side. The session, the character in the game, and a
/// purchase that runs through World, the instance and persistence into the database.
#[tokio::test]
async fn the_world_handle_serves_the_shop_from_a_booted_server() {
    let db = TestDb::pooled().await;
    let server = crate::start(&db).await;
    let (account, character) = account_with_character(&db, "PointBuyer").await;
    sqlx::query("UPDATE game.character SET action_points = $2 WHERE character_id = $1")
        .bind(character.0)
        .bind(i32::try_from(ACTION_POINT_PRICE + 10).unwrap())
        .execute(db.pool())
        .await
        .unwrap();
    let world = server.running.world().clone();
    assert_eq!(world.in_game(character).await, Ok(false), "not joined yet");
    let product = CashShopProductId(ACTION_POINT_PRODUCT);
    assert_eq!(
        world.purchase(character, product).await,
        Err(ShopFailure::SessionRejected)
    );
    let (key, _client) = crate::enter(&server, &account, character).await;
    assert_eq!(
        ShopWorld::session_character(&world, &key, None).await,
        Ok(Some((account.id, character)))
    );
    let unknown = SessionKey::new("ffffffffffffffffffff".to_owned());
    assert_eq!(
        ShopWorld::session_character(&world, &unknown, None).await,
        Ok(None)
    );
    assert_eq!(world.in_game(character).await, Ok(true));
    let stored = async || -> (i32, i64) {
        let points =
            sqlx::query_scalar("SELECT action_points FROM game.character WHERE character_id = $1")
                .bind(character.0)
                .fetch_one(db.pool())
                .await
                .unwrap();
        let orders = sqlx::query_scalar("SELECT count(*) FROM game.cash_shop_order")
            .fetch_one(db.pool())
            .await
            .unwrap();
        (points, orders)
    };
    assert_eq!(world.purchase(character, product).await, Ok(()));
    assert_eq!(stored().await, (10, 1));
    assert_eq!(
        world.purchase(character, product).await,
        Err(ShopFailure::Refused(
            "You do not have enough Action Points."
        ))
    );
    assert_eq!(
        world.purchase(character, CashShopProductId(999)).await,
        Err(ShopFailure::Refused("This product is not on sale."))
    );
    assert_eq!(stored().await, (10, 1), "a refusal writes nothing");
    server
        .running
        .shutdown(ro_server::shutdown::StopCause::Requested)
        .await;
}

// ---------------------------------------------------------------- Task 36: cart and gifts (K212)

/// The total of `lines` when every product costs [`PRICE`]: what the page shows and the player confirms.
fn at_price(lines: &[(i32, u16)]) -> i64 {
    lines
        .iter()
        .map(|(_, quantity)| PRICE * i64::from(*quantity))
        .sum()
}

fn cart(lines: &[(i32, u16)]) -> Vec<CartLine> {
    lines
        .iter()
        .map(|(product, quantity)| CartLine {
            product: CashShopProductId(*product),
            quantity: *quantity,
        })
        .collect()
}

#[tokio::test]
async fn a_cart_is_checked_line_by_line_and_paid_as_one() {
    let s = setup(true).await;
    sqlx::query("UPDATE content.cash_shop_product SET stock = 2 WHERE cash_shop_product_id = $1")
        .bind(LAST_TWO)
        .execute(s.db.pool())
        .await
        .unwrap();
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    // Each refused line comes after a good one.
    for id in [
        OFF_SALE,
        SOLD_OUT,
        ELMORAD,
        LEVEL_70,
        ACTION_POINTS,
        NO_ITEM,
    ] {
        let refused = s
            .bridge
            .buy_cart(
                &session,
                &cart(&[(GOOD, 1), (id, 1)]),
                at_price(&[(GOOD, 1), (id, 1)]),
            )
            .await;
        assert!(
            matches!(&refused, Err(ShopFailure::RefusedLine { product, .. }) if product.0 == id),
            "{id}: {refused:?}"
        );
    }
    // More pieces than the stock holds: the database refuses and names the product.
    let refused = s
        .bridge
        .buy_cart(
            &session,
            &cart(&[(GOOD, 1), (LAST_TWO, 3)]),
            at_price(&[(GOOD, 1), (LAST_TWO, 3)]),
        )
        .await;
    assert_eq!(
        refused,
        Err(ShopFailure::RefusedLine {
            product: CashShopProductId(LAST_TWO),
            text: "This product is sold out.",
        })
    );
    // 21 pieces of 500 are beyond the 10000 Cash.
    let poor = s
        .bridge
        .buy_cart(
            &session,
            &cart(&[(GOOD, 20), (LAST_TWO, 1)]),
            at_price(&[(GOOD, 20), (LAST_TWO, 1)]),
        )
        .await;
    assert_eq!(
        poor,
        Err(ShopFailure::Refused("You do not have enough Rise Cash."))
    );
    assert_eq!(written(&s.db, s.account).await, (10_000, 0, 0));
    s.bridge
        .buy_cart(
            &session,
            &cart(&[(GOOD, 3), (LAST_TWO, 2)]),
            at_price(&[(GOOD, 3), (LAST_TWO, 2)]),
        )
        .await
        .unwrap();
    assert_eq!(written(&s.db, s.account).await, (10_000 - 5 * PRICE, 5, 5));
}

/// P9-583: the cart is charged only at the total the player confirmed. A total that the prices of the
/// payment's own content snapshot do not add up to (a GM's price edit between the page and the payment)
/// pays nothing and writes no order.
#[tokio::test]
async fn a_cart_is_charged_only_at_the_total_the_player_confirmed() {
    let s = setup(true).await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let lines = [(GOOD, 2)];
    for confirmed in [at_price(&lines) - 1, at_price(&lines) + PRICE, 0] {
        assert_eq!(
            s.bridge.buy_cart(&session, &cart(&lines), confirmed).await,
            Err(ShopFailure::Refused(ro_login::webshop::TOTAL_CHANGED_TEXT)),
            "{confirmed}"
        );
    }
    assert_eq!(written(&s.db, s.account).await, (10_000, 0, 0));
    s.bridge
        .buy_cart(&session, &cart(&lines), at_price(&lines))
        .await
        .unwrap();
    assert_eq!(
        written(&s.db, s.account).await,
        (10_000 - 2 * PRICE, 2, 2),
        "vacuum guard: the confirmed total pays"
    );
}

#[tokio::test]
async fn a_gift_is_checked_against_its_recipient_before_anything_is_paid() {
    let s = setup(true).await;
    let (friend, _) = account_with_character(&s.db, "Friend").await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let give = async |product: i32, name: &str| {
        s.bridge
            .gift(&session, CashShopProductId(product), name, Some("For you"))
            .await
    };
    let nobody = Err(ShopFailure::Refused(
        "This character cannot receive a gift.",
    ));
    // P9-613: a character that cannot use the product gets the answer of a name that does not exist,
    // so a free refusal tells neither that the name exists nor its nation, class or level.
    let useless = nobody.clone();
    let no_gift = Err(ShopFailure::Refused(
        "This product cannot be given as a gift.",
    ));
    assert_eq!(give(NO_GIFT, "Friend_hero").await, no_gift);
    assert_eq!(give(ACTION_POINTS, "Friend_hero").await, no_gift);
    assert_eq!(give(GOOD, "Nobody_hero").await, nobody);
    assert_eq!(give(GOOD, "no name'").await, nobody);
    // The limits are the recipient's: it is a Karus of level 1.
    assert_eq!(give(ELMORAD, "Friend_hero").await, useless);
    assert_eq!(give(LEVEL_70, "Friend_hero").await, useless);
    assert!(
        matches!(
            give(GOOD, "ShopBuyer_hero").await,
            Err(ShopFailure::Refused(text)) if text.contains("your own account")
        ),
        "an own character"
    );
    assert_eq!(written(&s.db, s.account).await, (10_000, 0, 0));
    assert_eq!(give(GOOD, "friend_HERO").await, Ok(()));
    assert_eq!(written(&s.db, s.account).await, (10_000 - PRICE, 1, 1));
    // The buyer sees the gift without a token.
    let sent = s.bridge.orders(&session).await.unwrap();
    assert_eq!(sent.len(), 1);
    assert_eq!(sent[0].secret, None);
    let gift = sent[0].gift.as_ref().unwrap();
    assert_eq!(
        (gift.sent, gift.character.as_str(), gift.message.as_deref()),
        (true, "Friend_hero", Some("For you"))
    );
    // The recipient's box carries the token of its own account and session.
    let theirs = ro_login::webshop::ShopSession {
        session: SessionKey::new("another-session".to_owned()),
        account: friend.id,
        character: s.world.character,
    };
    let received = s.bridge.orders(&theirs).await.unwrap();
    let secret = received[0].secret.clone().expect("a waiting gift");
    assert!(ShopKey::new([9; KEY_BYTES]).verify_of(
        &secret,
        received[0].order,
        &received[0].hash,
        friend.id,
        "another-session"
    ));
    assert!(!received[0].gift.as_ref().unwrap().sent);
}

/// Phase 6 Task 19: who may not trade gives nothing away, and still buys for itself.
#[tokio::test]
async fn a_player_under_a_trade_ban_gives_no_gift() {
    let s = setup(true).await;
    account_with_character(&s.db, "Friend").await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let give = async || {
        s.bridge
            .gift(&session, CashShopProductId(GOOD), "Friend_hero", None)
            .await
    };
    // Until a second after the clock of the bridge.
    sqlx::query(
        "INSERT INTO game.character_punishment (account_id, punishment_type, starts_at, ends_at)
         VALUES ($1, 7, to_timestamp(1799999000), to_timestamp(1800000001))",
    )
    .bind(s.account.0)
    .execute(s.db.pool())
    .await
    .unwrap();
    assert_eq!(
        give().await,
        Err(ShopFailure::Refused(
            "You may not trade while you are punished."
        ))
    );
    assert_eq!(written(&s.db, s.account).await, (10_000, 0, 0));
    s.bridge
        .buy_cart(&session, &cart(&[(GOOD, 1)]), at_price(&[(GOOD, 1)]))
        .await
        .unwrap();
    // One that has ended forbids nothing.
    sqlx::query("UPDATE game.character_punishment SET ends_at = to_timestamp(1800000000)")
        .execute(s.db.pool())
        .await
        .unwrap();
    assert_eq!(give().await, Ok(()));
}

/// The nation of the recipient is no limit by itself (K212), and one text and a bound on the tries
/// keep the form from serving to look for names.
#[tokio::test]
async fn a_gift_goes_to_the_other_nation_and_names_cannot_be_tried_without_end() {
    let s = setup(true).await;
    let (friend, _) = account_with_character(&s.db, "Friend").await;
    // An Elmorad human warrior (race 1; the account and its characters share one nation).
    let mut tx = s.db.pool().begin().await.unwrap();
    sqlx::raw_sql(
        "SET CONSTRAINTS ALL DEFERRED; \
         INSERT INTO content.class_start \
         SELECT (jsonb_populate_record(row, '{\"nation\": 2, \"race\": 1}')).* FROM content.class_start row \
         WHERE nation = 1 ON CONFLICT DO NOTHING",
    )
    .execute(&mut *tx)
    .await
    .unwrap();
    for sql in [
        "UPDATE game.account SET nation = 2 WHERE account_id = $1",
        "UPDATE game.character SET nation = 2, race = 1 WHERE account_id = $1",
    ] {
        sqlx::query(sql)
            .bind(friend.id.0)
            .execute(&mut *tx)
            .await
            .unwrap();
    }
    tx.commit().await.unwrap();
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let give = async |product: i32, name: &str| {
        s.bridge
            .gift(&session, CashShopProductId(product), name, None)
            .await
    };
    assert_eq!(give(GOOD, "Friend_hero").await, Ok(()));
    // The buyer is a Karus: the product is for the recipient's nation.
    assert_eq!(give(ELMORAD, "Friend_hero").await, Ok(()));
    for tried in 0..8 {
        assert_eq!(
            give(GOOD, "Nobody_hero").await,
            Err(ShopFailure::Refused(
                "This character cannot receive a gift."
            )),
            "{tried}"
        );
    }
    assert_eq!(
        give(GOOD, "Friend_hero").await,
        Err(ShopFailure::Refused(
            "Too many gifts at once. Try again in a minute."
        ))
    );
    assert_eq!(written(&s.db, s.account).await, (10_000 - 2 * PRICE, 2, 2));
}

// ---------------------------------------------------------------- Task 36 follow-up

/// Review M-1: an account that cannot pay learns nothing about another character, not even whether
/// it exists.
#[tokio::test]
async fn an_account_without_the_cash_learns_nothing_about_a_recipient() {
    let s = setup(true).await;
    account_with_character(&s.db, "Friend").await;
    let cash = async |cash: i64| {
        sqlx::query("UPDATE game.account SET cash = $2 WHERE account_id = $1")
            .bind(s.account.0)
            .bind(cash)
            .execute(s.db.pool())
            .await
            .unwrap();
    };
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let give = async |product: i32, name: &str| {
        s.bridge
            .gift(&session, CashShopProductId(product), name, None)
            .await
    };
    cash(PRICE - 1).await;
    for (product, name) in [
        (GOOD, "Friend_hero"),
        (ELMORAD, "Friend_hero"),
        (LEVEL_70, "Friend_hero"),
        (GOOD, "Nobody_hero"),
        (GOOD, "ShopBuyer_hero"),
    ] {
        assert_eq!(
            give(product, name).await,
            Err(ShopFailure::Refused("You do not have enough Rise Cash.")),
            "{product} {name}"
        );
    }
    // Vacuum guard: with the price in hand the recipient is looked at. A character that cannot use the
    // product and a name that does not exist get the same answer (P9-613); an own character its own.
    cash(PRICE).await;
    let nobody = Err(ShopFailure::Refused(
        "This character cannot receive a gift.",
    ));
    assert_eq!(give(ELMORAD, "Friend_hero").await, nobody);
    assert_eq!(give(GOOD, "Nobody_hero").await, nobody);
    assert!(
        matches!(
            give(GOOD, "ShopBuyer_hero").await,
            Err(ShopFailure::Refused(text)) if text.contains("your own account")
        ),
        "an own character"
    );
    assert_eq!(give(GOOD, "Friend_hero").await, Ok(()));
}

/// Review M-5: the economy row of a Cash purchase names its order, and a gift has a reason of its
/// own (`economy_log.md` section 8).
#[tokio::test]
async fn the_economy_log_names_the_order_and_tells_a_gift_from_a_purchase() {
    let s = setup(true).await;
    account_with_character(&s.db, "Friend").await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    s.bridge
        .buy_cart(&session, &cart(&[(GOOD, 2)]), at_price(&[(GOOD, 2)]))
        .await
        .unwrap();
    s.bridge
        .gift(&session, CashShopProductId(GOOD), "Friend_hero", None)
        .await
        .unwrap();
    let orders: Vec<i64> = sqlx::query_scalar(
        "SELECT cash_shop_order_id FROM game.cash_shop_order ORDER BY cash_shop_order_id",
    )
    .fetch_all(s.db.pool())
    .await
    .unwrap();
    assert_eq!(orders.len(), 3, "vacuum guard");
    let rows: Vec<(i16, Option<i16>, Option<i64>)> = sqlx::query_as(
        "SELECT reason, counterpart_kind, counterpart_id FROM game.economy_log ORDER BY log_id",
    )
    .fetch_all(s.db.pool())
    .await
    .unwrap();
    let row = |reason: ServerEconomyReason, order: i64| {
        (
            i16::try_from(u16::from(reason)).unwrap(),
            Some(i16::from(u8::from(EconomyCounterpartKind::CashShopOrder))),
            Some(order),
        )
    };
    assert_eq!(
        rows,
        [
            row(ServerEconomyReason::CashShopPurchase, orders[0]),
            row(ServerEconomyReason::CashShopPurchase, orders[1]),
            row(ServerEconomyReason::CashShopGift, orders[2]),
        ]
    );
}

// ---------------------------------------------------------------- A waiting order given away

/// The official shop's way: buy first, then give the waiting order away. The recipient is checked as
/// for a gift bought at once, and nothing more is paid.
#[tokio::test]
async fn a_waiting_order_is_given_away_under_the_rules_of_a_gift() {
    let s = setup(true).await;
    let (friend, _) = account_with_character(&s.db, "Friend").await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    // Orders of products the buyer itself could not buy, as if the product had changed since.
    let order_of = async |product: i32, currency: i16| -> i64 {
        sqlx::query_scalar(
            "INSERT INTO game.cash_shop_order (account_id, character_id, cash_shop_product_id, \
             price, currency, ordered_at) VALUES ($1, $2, $3, 500, $4, now()) \
             RETURNING cash_shop_order_id",
        )
        .bind(s.account.0)
        .bind(s.world.character.0)
        .bind(product)
        .bind(currency)
        .fetch_one(s.db.pool())
        .await
        .unwrap()
    };
    let give = async |order: i64, name: &str| {
        s.bridge
            .gift_order(&session, order, name, Some("For you"))
            .await
    };
    let refused = |text| Err(ShopFailure::Refused(text));
    let (good, elmorad) = (order_of(GOOD, 1).await, order_of(ELMORAD, 1).await);
    let (no_gift, points) = (order_of(NO_GIFT, 1).await, order_of(GOOD, 2).await);
    let taken = order_of(GOOD, 1).await;
    sqlx::query(
        "UPDATE game.cash_shop_order SET delivered_at = now(), delivered_character_id = character_id \
         WHERE cash_shop_order_id = $1",
    )
    .bind(taken)
    .execute(s.db.pool())
    .await
    .unwrap();
    // An order that does not wait tells nothing about the name.
    let gone = refused("This order does not wait in your orders box any more.");
    assert_eq!(give(i64::MAX, "Friend_hero").await, gone);
    assert_eq!(give(taken, "Nobody_hero").await, gone);
    for order in [no_gift, points] {
        let text = "This product cannot be given as a gift.";
        assert_eq!(give(order, "Friend_hero").await, refused(text), "{order}");
    }
    // P9-613: the same answer as a name that does not exist.
    let nobody = refused("This character cannot receive a gift.");
    assert_eq!(give(elmorad, "Friend_hero").await, nobody);
    assert_eq!(give(good, "Nobody_hero").await, nobody);
    assert!(
        matches!(give(good, "ShopBuyer_hero").await, Err(ShopFailure::Refused(t)) if t.contains("your own account"))
    );
    let wallet = s.bridge.wallet(&session).await.unwrap();
    assert_eq!(
        (wallet.cash, wallet.waiting, wallet.premium_days),
        (10_000, 4, 0)
    );
    assert_eq!(give(good, "friend_HERO").await, Ok(()));
    assert_eq!(give(good, "Friend_hero").await, gone, "given once");
    assert_eq!(s.bridge.wallet(&session).await.unwrap().waiting, 3);
    assert_eq!(
        written(&s.db, s.account).await,
        (10_000, 5, 1),
        "no payment, one row about the gift"
    );
    // The giver has no token of it any more; the recipient's box has.
    let sent = s.bridge.orders(&session).await.unwrap();
    let given = sent.iter().find(|o| o.order == good).unwrap();
    assert_eq!(given.secret, None);
    assert!(given.gift.as_ref().is_some_and(|gift| gift.sent));
    let theirs = ro_login::webshop::ShopSession {
        session: SessionKey::new("another-session".to_owned()),
        account: friend.id,
        character: s.world.character,
    };
    let received = s.bridge.orders(&theirs).await.unwrap();
    assert_eq!(received.len(), 1);
    assert!(received[0].secret.is_some());
    // A received gift is not given on: refused before the name is looked at.
    assert_eq!(
        s.bridge
            .gift_order(&theirs, good, "Nobody_hero", None)
            .await,
        gone
    );
    // The giver is not told that the gift was taken.
    sqlx::query(
        "UPDATE game.cash_shop_order SET delivered_at = now(), \
         delivered_character_id = recipient_character_id WHERE cash_shop_order_id = $1",
    )
    .bind(good)
    .execute(s.db.pool())
    .await
    .unwrap();
    let sent = s.bridge.orders(&session).await.unwrap();
    let given = sent.iter().find(|o| o.order == good).unwrap();
    assert_eq!(given.delivered_at, None);
    let own = sent.iter().find(|o| o.order == taken).unwrap();
    assert!(own.delivered_at.is_some(), "vacuum guard");
    // Nine tries are counted by now; the tenth is the last of the minute.
    assert_eq!(give(good, "Nobody_hero").await, gone);
    let too_many = refused("Too many gifts at once. Try again in a minute.");
    assert_eq!(give(elmorad, "Friend_hero").await, too_many);
}

/// K256 (3): a premium and its free piece are entries of their own with tokens of their own; the premium
/// is given with its piece, never the piece alone nor a premium whose piece was sent.
#[tokio::test]
async fn a_premium_and_its_free_piece_are_entries_of_their_own() {
    let s = setup(true).await;
    account_with_character(&s.db, "Friend").await;
    sqlx::raw_sql(sqlx::AssertSqlSafe(format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '{}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s) ON CONFLICT DO NOTHING', c, v); \
         END $$",
        SHOP_ITEM.0
    )))
    .execute(s.db.pool())
    .await
    .unwrap();
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    for _ in 0..2 {
        let premium = CashShopProductId(PREMIUM);
        s.bridge.buy(&session, premium).await.unwrap();
    }
    // Two premiums and two pieces, two payments.
    assert_eq!(written(&s.db, s.account).await, (10_000 - 2 * PRICE, 4, 2));
    let orders = s.bridge.orders(&session).await.unwrap();
    let (pieces, premiums): (Vec<_>, Vec<_>) = orders.iter().partition(|o| o.reward.is_some());
    assert_eq!((pieces.len(), premiums.len()), (2, 2));
    for piece in &pieces {
        assert_eq!((piece.price, piece.reward), (0, Some(SHOP_ITEM)));
        assert!(premiums.iter().any(|p| Some(p.order) == piece.premium));
        let order = WaitingOrder::parse(piece.order, &piece.hash).unwrap();
        assert_eq!(order.reward, Some(SHOP_ITEM));
        let secret = piece.secret.as_deref().unwrap();
        assert!(ShopKey::new([9; KEY_BYTES]).verify(secret, &order, s.account, KEY));
    }
    let give = async |order: i64| {
        s.bridge
            .gift_order(&session, order, "Friend_hero", None)
            .await
    };
    let refused = |text| Err(ShopFailure::Refused(text));
    assert_eq!(
        give(pieces[0].order).await,
        refused("A free piece of a premium cannot be given alone. Give the premium.")
    );
    sqlx::query(
        "UPDATE game.cash_shop_order SET delivered_at = now(), delivered_character_id = character_id \
         WHERE cash_shop_order_id = $1",
    )
    .bind(pieces[0].order)
    .execute(s.db.pool())
    .await
    .unwrap();
    assert_eq!(
        give(pieces[0].premium.unwrap()).await,
        refused(
            "A piece of this premium was sent into the game already, so it cannot be given away."
        )
    );
    assert_eq!(give(pieces[1].premium.unwrap()).await, Ok(()));
    assert_eq!(s.bridge.wallet(&session).await.unwrap().waiting, 1);
}

#[tokio::test]
async fn favourites_are_kept_for_the_account() {
    let s = setup(true).await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let mark = async |id: i32, marked: bool| {
        let product = CashShopProductId(id);
        s.bridge.set_favourite(&session, product, marked).await
    };
    for id in [GOOD, GOOD, LAST_TWO] {
        assert_eq!(mark(id, true).await, Ok(()));
    }
    assert_eq!(mark(GOOD, false).await, Ok(()));
    let unknown = mark(999, true).await;
    assert_eq!(
        unknown,
        Err(ShopFailure::Refused("This product is not on sale."))
    );
    let kept = s.bridge.favourites(&session).await.unwrap();
    assert_eq!(kept, [CashShopProductId(LAST_TWO)]);
}

// ---------------------------------------------------------------- Phase 4 area review (process)

#[derive(Clone, Default)]
struct Lines(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Lines {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// M-2: the player reads that the shop is unavailable; the operator reads why, with the account.
#[tokio::test]
async fn a_database_error_of_the_shop_is_logged_with_its_account() {
    let s = setup(true).await;
    account_with_character(&s.db, "Friend").await;
    let key = SessionKey::new(KEY.to_owned());
    let session = s.bridge.open(&key, s.account.0).await.unwrap();
    let logged = async |call: ShopFuture<'_, Result<(), ShopFailure>>| {
        let lines = Lines::default();
        let writer = lines.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_writer(move || writer.clone())
            .with_ansi(false)
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        assert_eq!(call.await, Err(ShopFailure::Unavailable));
        drop(guard);
        String::from_utf8(lines.0.lock().unwrap().clone()).unwrap()
    };
    let account = format!("account_id={}", s.account.0);
    s.db.pool().close().await;
    let good = CashShopProductId(GOOD);
    let calls: [(&str, ShopFuture<'_, Result<(), ShopFailure>>); 8] = [
        (
            "balance",
            Box::pin(async { s.bridge.balance(&session).await.map(|_| ()) }),
        ),
        (
            "orders",
            Box::pin(async { s.bridge.orders(&session).await.map(|_| ()) }),
        ),
        (
            "wallet",
            Box::pin(async { s.bridge.wallet(&session).await.map(|_| ()) }),
        ),
        (
            "favourites",
            Box::pin(async { s.bridge.favourites(&session).await.map(|_| ()) }),
        ),
        ("favourite", s.bridge.set_favourite(&session, good, true)),
        (
            "gift_order",
            s.bridge.gift_order(&session, 1, "Friend_hero", None),
        ),
        ("buy", s.bridge.buy(&session, good)),
        ("gift", s.bridge.gift(&session, good, "Friend_hero", None)),
    ];
    for (name, call) in calls {
        let log = logged(call).await;
        assert!(log.contains("WARN"), "{name}: {log}");
        assert!(log.contains(&account), "{name}: {log}");
        assert!(!log.contains(KEY), "{name}: the key is no log text");
    }
}
