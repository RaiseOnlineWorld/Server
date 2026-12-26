//! The shop's cart and gift calls through its router with the fake gateway of [`super::webshop`]
//! (Phase 4 Task 36, K212): the cart is the server's, a purchase takes its lines out before the
//! payment, a refused one brings them back, and a gift's name and message reach the gateway checked.

use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use ro_content::{CashShopProduct, CashShopProductId};
use ro_login::webshop::{OrderGift, ShopFailure, ShopOrder};
use ro_protocol::enums::CashShopCurrency;
use serde_json::{Value, json};

use super::webshop::{Fake, KEY, USER, call, page_token, product, shop_of};

const KITTY: i32 = 54;
const SCROLL: i32 = 162;
const POINTS: i32 = 510;
const OFF_SALE: i32 = 10;
const NO_GIFT: i32 = 315;

fn other(id: i32, edit: impl FnOnce(&mut CashShopProduct)) -> CashShopProduct {
    let mut other = CashShopProduct {
        id: CashShopProductId(id),
        name: format!("product {id}"),
        price: 200,
        ..product()
    };
    edit(&mut other);
    other
}

struct Shop {
    app: Router,
    fake: Arc<Fake>,
    token: String,
    page: String,
}

async fn open() -> Shop {
    let (state, fake) = shop_of(
        10_000,
        vec![
            product(),
            other(SCROLL, |_| ()),
            other(POINTS, |p| p.currency = CashShopCurrency::ActionPoint),
            other(OFF_SALE, |p| p.is_on_sale = false),
            other(NO_GIFT, |p| p.is_giftable = false),
        ],
    );
    let app = ro_login::webshop::router(state);
    let uri = format!("/?session_key={KEY}&user_id={USER}");
    let (status, page) = call(&app, Method::GET, &uri, None, "").await;
    assert_eq!(status, StatusCode::OK);
    Shop {
        token: page_token(&page),
        app,
        fake,
        page,
    }
}

impl Shop {
    async fn ask(&self, action: &str, body: Value) -> Value {
        let (status, answer) = call(
            &self.app,
            Method::POST,
            &format!("/ajax/{action}"),
            Some(&self.token),
            &body.to_string(),
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{action}: {answer}");
        serde_json::from_str(&answer).unwrap()
    }

    /// The cart as (product, quantity).
    async fn cart(&self) -> Vec<(i64, i64)> {
        lines(&self.ask("cart", json!({})).await)
    }

    /// Two Kitty and one scroll: 1200.
    async fn fill(&self) {
        for id in [KITTY, SCROLL, KITTY] {
            let answer = self.ask("cart/add", json!({ "id": id })).await;
            assert_eq!(answer["type"], "success");
        }
        assert_eq!(self.cart().await, [(54, 2), (162, 1)], "vacuum guard");
    }
}

fn lines(answer: &Value) -> Vec<(i64, i64)> {
    answer["lines"]
        .as_array()
        .unwrap()
        .iter()
        .map(|l| (l["id"].as_i64().unwrap(), l["quantity"].as_i64().unwrap()))
        .collect()
}

#[tokio::test]
async fn the_cart_is_kept_by_the_server_at_its_own_prices() {
    let s = open().await;
    s.fill().await;
    let answer = s
        .ask("cart/update", json!({"id": SCROLL, "quantity": 3}))
        .await;
    assert_eq!(answer["quantity"], 5);
    assert_eq!(answer["total"], 2 * 500 + 3 * 200);
    assert_eq!(answer["lines"][0]["name"], "Kitty &lt;Siamese&gt;");
    let answer = s.ask("cart/delete", json!({"ids": [KITTY]})).await;
    assert_eq!(lines(&answer), [(162, 3)]);
    // The next page shows the number in its header.
    let uri = format!("/pets?token={}", s.token);
    let (_, page) = call(&s.app, Method::GET, &uri, None, "").await;
    assert!(page.contains(r#"<span data-type="cart-quantity">3</span>"#));
    // No live session, no cart.
    let (status, _) = call(&s.app, Method::POST, "/ajax/cart", Some("no"), "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn only_products_on_sale_for_cash_go_into_the_cart_within_its_limits() {
    let s = open().await;
    for id in [POINTS, OFF_SALE, 999] {
        let refused = s.ask("cart/add", json!({ "id": id })).await;
        assert_eq!(refused["type"], "error", "{id}");
    }
    assert!(s.cart().await.is_empty());
    s.fill().await;
    for quantity in [0, 21, 65_535] {
        let refused = s
            .ask("cart/update", json!({"id": KITTY, "quantity": quantity}))
            .await;
        assert_eq!(refused["type"], "error", "{quantity}");
    }
    let garbage = s
        .ask("cart/update", json!({"id": KITTY, "quantity": -1}))
        .await;
    assert_eq!(garbage["type"], "error");
    assert_eq!(s.cart().await, [(54, 2), (162, 1)]);
}

#[tokio::test]
async fn the_chosen_lines_are_bought_together_and_leave_the_cart() {
    let s = open().await;
    s.fill().await;
    s.ask("cart/add", json!({ "id": NO_GIFT })).await;
    // The page's total is of another price: nothing is asked of the gateway.
    for body in [
        json!({"ids": [KITTY, SCROLL], "total": 1_199}),
        json!({"ids": [KITTY, SCROLL]}),
        json!({"ids": [], "total": 0}),
        json!({"ids": [KITTY, 999], "total": 1_000}),
    ] {
        let refused = s.ask("cart/buy", body.clone()).await;
        assert_eq!(refused["type"], "error", "{body}");
        assert_eq!(s.cart().await.len(), 3, "{body}");
    }
    assert!(s.fake.carts.lock().unwrap().is_empty());
    // A product named twice is one line.
    let bought = s
        .ask(
            "cart/buy",
            json!({"ids": [SCROLL, KITTY, KITTY], "total": 1_200}),
        )
        .await;
    assert_eq!(bought["type"], "success");
    assert_eq!(bought["balance"], 10_000);
    assert_eq!(lines(&bought), [(315, 1)]);
    assert_eq!(
        *s.fake.carts.lock().unwrap(),
        [vec![(KITTY, 2), (SCROLL, 1)]]
    );
}

#[tokio::test]
async fn a_refused_cart_comes_back_and_names_the_product() {
    let s = open().await;
    s.fill().await;
    *s.fake.cart_answer.lock().unwrap() = Some(ShopFailure::RefusedLine {
        product: CashShopProductId(SCROLL),
        text: "This product is sold out.",
    });
    let chosen = json!({"ids": [KITTY, SCROLL], "total": 1_200});
    let refused = s.ask("cart/buy", chosen.clone()).await;
    assert_eq!(refused["type"], "error");
    assert_eq!(
        refused["message"],
        "product 162: This product is sold out. Nothing was bought."
    );
    assert_eq!(s.cart().await, [(54, 2), (162, 1)]);
    // An outcome nobody knows leaves the lines out: the orders box tells.
    *s.fake.cart_answer.lock().unwrap() = Some(ShopFailure::OutcomeUnknown);
    let (status, answer) = call(
        &s.app,
        Method::POST,
        "/ajax/cart/buy",
        Some(&s.token),
        &chosen.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert!(answer.contains("orders box"));
    assert!(s.cart().await.is_empty());
}

#[tokio::test]
async fn the_same_cart_bought_twice_at_once_is_paid_once() {
    let s = open().await;
    s.fill().await;
    let chosen = json!({"ids": [KITTY, SCROLL], "total": 1_200});
    let (x, y) = tokio::join!(
        s.ask("cart/buy", chosen.clone()),
        s.ask("cart/buy", chosen.clone())
    );
    let mut types = [x["type"].as_str().unwrap(), y["type"].as_str().unwrap()];
    types.sort_unstable();
    assert_eq!(types, ["error", "success"]);
    assert_eq!(s.fake.carts.lock().unwrap().len(), 1);
}

/// Re-review R2-M-1: a purchase cut off by the request timeout is answered 408, which the page's
/// script takes for no answer (`webshop::script`); its lines stay out of the cart.
#[tokio::test(start_paused = true)]
async fn a_purchase_cut_off_by_the_timeout_is_no_refusal() {
    let s = open().await;
    s.fill().await;
    *s.fake.stuck.lock().unwrap() = true;
    let chosen = json!({"ids": [KITTY], "total": 1_000});
    let (status, _) = call(
        &s.app,
        Method::POST,
        "/ajax/cart/buy",
        Some(&s.token),
        &chosen.to_string(),
    )
    .await;
    assert_eq!(status, StatusCode::REQUEST_TIMEOUT);
    assert!(
        s.page
            .contains("if (r.status === 408) { throw new Error('timeout'); }")
    );
    assert_eq!(s.cart().await, [(162, 1)]);
}

#[tokio::test]
async fn a_gift_hands_the_name_and_a_checked_message_over() {
    let s = open().await;
    // The page offers it for products that can be given only.
    assert!(s.page.contains(r#"class="cart gift" data-id="54""#));
    for id in [POINTS, NO_GIFT] {
        let button = format!(r#"class="cart gift" data-id="{id}""#);
        assert!(!s.page.contains(&button), "{id}");
    }
    let longest = "\u{15f}".repeat(200);
    let given = s
        .ask(
            "gift",
            json!({"id": KITTY, "name": " Kaan ", "message": longest}),
        )
        .await;
    assert_eq!(given["type"], "success");
    assert_eq!(given["balance"], 10_000);
    let without = s
        .ask(
            "gift",
            json!({"id": KITTY, "name": "Kaan", "message": "  "}),
        )
        .await;
    assert_eq!(without["type"], "success");
    let expected = [
        (KITTY, "Kaan".to_owned(), Some(longest.clone())),
        (KITTY, "Kaan".to_owned(), None),
    ];
    assert_eq!(*s.fake.gifts.lock().unwrap(), expected);
    for body in [
        json!({"id": KITTY, "name": "Kaan", "message": format!("{longest}x")}),
        json!({"id": KITTY}),
    ] {
        assert_eq!(s.ask("gift", body.clone()).await["type"], "error", "{body}");
    }
    assert_eq!(s.fake.gifts.lock().unwrap().len(), 2, "nothing more asked");
    // One paragraph (review M-2): the text cannot open a line of its own.
    let imitation = "hi\nGift from GameMaster:\u{202e} x";
    s.ask(
        "gift",
        json!({"id": KITTY, "name": "Kaan", "message": imitation}),
    )
    .await;
    assert_eq!(
        s.fake.gifts.lock().unwrap()[2].2.as_deref(),
        Some("hi Gift from GameMaster: x")
    );
    // The page shows it quoted in an element of its own, apart from the shop's "Gift from".
    assert!(s.page.contains(r#"<div class="gift-message">"#));
    assert!(!s.page.contains("pre-line"));
}

#[tokio::test]
async fn a_received_gift_shows_its_giver_escaped_and_not_its_price() {
    let s = open().await;
    let order = |order, sent, secret: Option<&str>| ShopOrder {
        order,
        product: CashShopProductId(KITTY),
        reward: None,
        premium: None,
        // What the order gives rides along, as the page hands it over (Phase 8 Task 12).
        hash: "54;i7,1,-,-".to_owned(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        ordered_at: jiff::Timestamp::UNIX_EPOCH,
        delivered_at: None,
        refused: false,
        secret: secret.map(str::to_owned),
        gift: Some(OrderGift {
            sent,
            character: "Kaan".to_owned(),
            message: Some("<script>x</script>".to_owned()),
            given_at: Some(jiff::Timestamp::UNIX_EPOCH),
        }),
    };
    *s.fake.orders.lock().unwrap() = vec![order(7, false, Some("ab")), order(8, true, None)];
    let listed = s.ask("orders", json!({})).await;
    let [received, sent] = &listed["orders"].as_array().unwrap()[..] else {
        panic!("two orders: {listed}");
    };
    assert_eq!(received["price"], Value::Null);
    assert_eq!(received["secret"], "ab");
    assert_eq!(received["hash"], "54;i7,1,-,-");
    assert_eq!(
        received["gift"],
        json!({"sent": false, "character": "Kaan", "message": "&lt;script&gt;x&lt;/script&gt;", "given_at": 0})
    );
    assert_eq!(sent["price"], 500);
    assert_eq!(sent["gift"]["sent"], true);
    assert_eq!(sent["secret"], Value::Null);
    // Only the recipient may refuse a waiting gift (K223 (2)).
    assert_eq!(
        (&received["refusable"], &sent["refusable"]),
        (&json!(true), &json!(false))
    );
}

/// Phase 8 Task 12 (K223 (2)): the box of the recipient carries the refusal; a call names the order only.
#[tokio::test]
async fn a_waiting_gift_can_be_refused_from_the_orders_box() {
    let s = open().await;
    assert!(s.page.contains("shopRefuse("));
    let refused = s.ask("gift/refuse", json!({"order": 7})).await;
    assert_eq!(refused["type"], "success", "{refused}");
    let gone = s.ask("gift/refuse", json!({"order": 8})).await;
    assert_eq!(gone["type"], "error");
    let shapeless = s.ask("gift/refuse", json!({"id": 7})).await;
    assert_eq!(shapeless["type"], "error");
    assert_eq!(*s.fake.refused.lock().unwrap(), [7]);
}
