//! The orders box of the shop through its router with the fake gateway of [`super::webshop`]: what
//! waits, the history and the gifts sent as the page draws them, and a waiting order given away.

use std::sync::Arc;

use axum::Router;
use axum::http::{Method, StatusCode};
use jiff::Timestamp;
use ro_content::{CashShopProduct, CashShopProductId};
use ro_login::webshop::{OrderGift, ShopFailure, ShopOrder};
use ro_protocol::enums::CashShopCurrency;
use serde_json::{Value, json};

use super::webshop::{Fake, KEY, USER, call, page_token, product, shop_of};

const KITTY: i32 = 54;
const POINTS: i32 = 510;
const NO_GIFT: i32 = 315;

/// An own waiting order of `product`, bought at second 1000.
fn order(number: i64, product: i32) -> ShopOrder {
    ShopOrder {
        order: number,
        product: CashShopProductId(product),
        reward: None,
        premium: None,
        hash: product.to_string(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        ordered_at: Timestamp::from_second(1_000).unwrap(),
        delivered_at: None,
        refused: false,
        secret: Some("ab".repeat(32)),
        gift: None,
    }
}

fn gift(sent: bool) -> Option<OrderGift> {
    Some(OrderGift {
        sent,
        character: "Kaan".to_owned(),
        message: None,
        given_at: Some(Timestamp::from_second(3_000).unwrap()),
    })
}

async fn open(orders: Vec<ShopOrder>) -> (Router, Arc<Fake>, String, String) {
    let more = |id: i32, edit: fn(&mut CashShopProduct)| {
        let mut p = CashShopProduct {
            id: CashShopProductId(id),
            ..product()
        };
        edit(&mut p);
        p
    };
    let (state, fake) = shop_of(
        700,
        vec![
            product(),
            more(POINTS, |p| p.currency = CashShopCurrency::ActionPoint),
            more(NO_GIFT, |p| p.is_giftable = false),
        ],
    );
    *fake.orders.lock().unwrap() = orders;
    let app = ro_login::webshop::router(state);
    let uri = format!("/?session_key={KEY}&user_id={USER}");
    let (status, page) = call(&app, Method::GET, &uri, None, "").await;
    assert_eq!(status, StatusCode::OK);
    let token = page_token(&page);
    (app, fake, token, page)
}

#[tokio::test]
async fn the_box_tells_the_times_the_picture_and_what_can_be_given_away() {
    let sent_into_game = ShopOrder {
        delivered_at: Some(Timestamp::from_second(2_000).unwrap()),
        secret: None,
        ..order(2, KITTY)
    };
    let received = ShopOrder {
        gift: gift(false),
        ..order(3, KITTY)
    };
    let given = ShopOrder {
        gift: gift(true),
        secret: None,
        ..order(4, KITTY)
    };
    let points = ShopOrder {
        currency: CashShopCurrency::ActionPoint,
        ..order(5, KITTY)
    };
    let (app, _, token, page) = open(vec![
        order(1, KITTY),
        sent_into_game,
        received,
        given,
        points,
        order(6, NO_GIFT),
        order(7, POINTS),
        ShopOrder {
            reward: Some(ro_util::ItemId(1)),
            premium: Some(1),
            hash: "54/1".to_owned(),
            price: 0,
            ..order(8, KITTY)
        },
    ])
    .await;
    // The header: 1, 3, 5, 6, 7 and 8 wait, and the premium runs.
    assert!(page.contains(r#"<span class="badge badge-gold" data-type="total-order">6</span>"#));
    assert!(page.contains(r#"<span data-type="premium">12</span>"#));
    let (_, body) = call(&app, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["balance"], 700);
    assert_eq!(answer["premium_days"], 12);
    let orders = answer["orders"].as_array().unwrap();
    let giftable: Vec<bool> = orders
        .iter()
        .map(|o| o["giftable"].as_bool().unwrap())
        .collect();
    assert_eq!(
        giftable,
        [true, false, false, false, false, false, false, false]
    );
    assert_eq!(orders[0]["ordered_at"], 1_000);
    assert_eq!(orders[0]["delivered_at"], Value::Null);
    assert_eq!(orders[0]["delivered"], false);
    assert_eq!(orders[0]["image"], "a7-6-min.png");
    assert_eq!(orders[0]["name"], "Kitty &lt;Siamese&gt;");
    assert_eq!(orders[1]["delivered_at"], 2_000);
    assert_eq!(orders[1]["delivered"], true);
    assert_eq!(orders[0]["icon"], "cash-icon");
    assert_eq!(orders[4]["icon"], "acp-icon");
    assert_eq!(orders[0]["hash"], "54");
    assert_eq!(orders[3]["gift"]["given_at"], 3_000);
    // The free piece of a premium: its own name and hash, no price. The content of this test does not
    // name the item, so the name is the prefix alone.
    let piece = &orders[7];
    assert_eq!(
        (&piece["hash"], &piece["price"]),
        (&json!("54/1"), &json!(0))
    );
    assert_eq!(piece["name"], "Premium Rewards");
    assert_eq!(piece["premium"], 1);
    assert_eq!(piece["image"], "a7-6-min.png");
}

#[tokio::test]
async fn a_waiting_order_is_given_away_with_a_checked_message() {
    let (app, fake, token, _) = open(vec![order(1, KITTY)]).await;
    let ask = async |body: Value| {
        let (status, answer) = call(
            &app,
            Method::POST,
            "/ajax/orders/gift",
            Some(&token),
            &body.to_string(),
        )
        .await;
        (status, serde_json::from_str::<Value>(&answer).unwrap())
    };
    let (status, given) = ask(json!({"order": 1, "name": " Kaan ", "message": "a\n b"})).await;
    assert_eq!(
        (status, &given["type"]),
        (StatusCode::OK, &json!("success"))
    );
    let expected = [(1, "Kaan".to_owned(), Some("a b".to_owned()))];
    assert_eq!(*fake.given.lock().unwrap(), expected);
    // Refused for their form: the gateway is not asked.
    for body in [
        json!({"order": 1, "name": "Kaan", "message": "x".repeat(201)}),
        json!({"order": 1}),
        json!({"order": "1", "name": "Kaan"}),
        json!({"name": "Kaan"}),
    ] {
        assert_eq!(ask(body.clone()).await.1["type"], "error", "{body}");
    }
    assert_eq!(fake.given.lock().unwrap().len(), 1);
    // The gateway's refusal, and an outcome nobody knows, which is no refusal.
    let body = json!({"order": 1, "name": "Kaan"});
    *fake.given_answer.lock().unwrap() = Some(ShopFailure::Refused("Not this one."));
    let (status, refused) = ask(body.clone()).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(refused["message"], "Not this one.");
    *fake.given_answer.lock().unwrap() = Some(ShopFailure::OutcomeUnknown);
    let (status, unknown) = ask(body).await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        unknown["message"],
        "Your gift was not confirmed. Look in your orders box before you try again."
    );
    // Without a live session nothing is given.
    let (status, _) = call(
        &app,
        Method::POST,
        "/ajax/orders/gift",
        Some("no"),
        r#"{"order":1,"name":"Kaan"}"#,
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(fake.given.lock().unwrap().len(), 3);
}

/// The answers come in the language the call names; Turkish without one.
#[tokio::test]
async fn an_answer_is_in_the_language_of_the_call() {
    use axum::body::Body;
    use axum::http::Request;
    use tower::ServiceExt as _;
    let (app, _, token, page) = open(Vec::new()).await;
    assert!(page.contains(r#"<html lang="tr">"#), "the first page");
    for (lang, text) in [
        (Some("en"), "This product is not on sale."),
        (Some("tr"), "Bu ürün satışta değil."),
        (None, "Bu ürün satışta değil."),
    ] {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/ajax/cart/add")
            .header("content-type", "application/json")
            .header("token", &token);
        if let Some(lang) = lang {
            request = request.header("lang", lang);
        }
        let request = request.body(Body::from(r#"{"id":999}"#)).unwrap();
        let response = app.clone().oneshot(request).await.unwrap();
        let body = axum::body::to_bytes(response.into_body(), 10_000)
            .await
            .unwrap();
        let answer: Value = serde_json::from_slice(&body).unwrap();
        assert_eq!(answer["message"], text, "{lang:?}");
    }
}

#[tokio::test]
async fn a_heart_marks_a_product_until_it_is_taken_away() {
    let (app, fake, token, _) = open(Vec::new()).await;
    let ask = async |body: &str| {
        let uri = "/ajax/favourite";
        let (status, answer) = call(&app, Method::POST, uri, Some(&token), body).await;
        assert_eq!(status, StatusCode::OK);
        serde_json::from_str::<Value>(&answer).unwrap()
    };
    let listed = async || {
        let uri = format!("/favourites?token={token}");
        let (status, page) = call(&app, Method::GET, &uri, None, "").await;
        assert_eq!(status, StatusCode::OK);
        [KITTY, NO_GIFT].map(|id| page.contains(&format!("product-item product-{id}\"")))
    };
    assert_eq!(listed().await, [false, false]);
    // A second click asks for the same state, so it changes nothing.
    for _ in 0..2 {
        let marked = ask(r#"{"id":54,"marked":true}"#).await;
        assert_eq!(marked, json!({"type": "success", "id": 54, "marked": true}));
    }
    assert_eq!(*fake.hearts.lock().unwrap(), [KITTY]);
    assert_eq!(listed().await, [true, false]);
    for body in [r#"{"id":999,"marked":true}"#, r#"{"id":54}"#, "{"] {
        assert_eq!(ask(body).await["type"], "error", "{body}");
    }
    ask(r#"{"id":54,"marked":false}"#).await;
    assert_eq!(listed().await, [false, false]);
}
