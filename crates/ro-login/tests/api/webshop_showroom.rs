//! The showroom's shop calls (H > Trade > View; RE-1.1, RE 1444b32a6, RE 704dec615) through the shop's router with
//! the fake gateway of [`super::webshop`]: `GET /<n>/api.php?session_key=<key>&user_id=<id>&do=<action>...`, the
//! order `do=order&id=<product>&quantity=1` answered `{type, message, success, balance}`, the list
//! `do=products&limit=&page=&category_id=` answered `{type, success, results, page_count}` and the balance `do=info`
//! answered `{type, success, balance}` (RE 9be702e4f).

use std::net::SocketAddr;

use axum::extract::ConnectInfo;
use axum::http::{Method, StatusCode};
use axum::{Extension, Router};
use serde_json::Value;

use ro_content::{CashShopProduct, CashShopProductId};
use ro_protocol::enums::CashShopCategory;

use super::webshop::{KEY, USER, call, product, shop, shop_of};

const KITTY: i32 = 54;

fn order(key: &str, user: i64, id: i32) -> String {
    format!("/1/api.php?session_key={key}&user_id={user}&do=order&id={id}&quantity=1")
}

async fn answer(app: &Router, uri: &str) -> (StatusCode, Value) {
    let (status, body) = call(app, Method::GET, uri, None, "").await;
    let json = serde_json::from_str(&body).unwrap_or_else(|_| panic!("{uri}: {body}"));
    (status, json)
}

/// RE 1444b32a6, RE 704dec615: the showroom orders the product (listing) id with the login's session key and its
/// account; the order waits in the orders box like a purchase of the shop's page, and the answer carries the pass
/// flag and the Rise Cash left.
#[tokio::test]
async fn the_showroom_orders_one_product_with_the_session() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let (status, bought) = answer(&app, &order(KEY, USER, KITTY)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(bought["type"], "success");
    assert_eq!(bought["success"], "true");
    assert_eq!(bought["balance"], "200");
    assert!(bought["message"].as_str().is_some_and(|m| !m.is_empty()));
    assert_eq!(*fake.buys.lock().unwrap(), [KITTY]);
    assert_eq!(
        fake.orders.lock().unwrap().len(),
        1,
        "the orders box holds it"
    );
    // Short of Cash now: failed, with the gateway's text and the balance as it is. The client's call names no language,
    // so the text is the shop's default Turkish (`showroom.rs`, `Lang::of(None)`).
    let (status, refused) = answer(&app, &order(KEY, USER, KITTY)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(refused["type"], "error");
    assert_eq!(refused["success"], "false");
    assert_eq!(refused["message"], "Yeterli Rise Cash bakiyeniz yok.");
    assert_eq!(refused["balance"], "200");
    assert_eq!(*fake.cash.lock().unwrap(), 200);
}

/// R-PROTO-7: nothing but a live session of the named account and a well-formed order of one piece buys; every
/// other form is refused in the same JSON and asks for no purchase.
#[tokio::test]
async fn nothing_but_a_live_session_and_an_order_of_one_buys() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let forged = [
        format!("/1/api.php?user_id={USER}&do=order&id=54&quantity=1"),
        format!("/1/api.php?session_key={KEY}&do=order&id=54&quantity=1"),
        order("ffffffffffffffffffff", USER, KITTY),
        order(KEY, USER + 1, KITTY),
        order(&format!("{KEY}x"), USER, KITTY),
        format!("/1/api.php?session_key=a%20b&user_id={USER}&do=order&id=54&quantity=1"),
    ];
    for uri in &forged {
        let (status, refused) = answer(&app, uri).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
        assert_eq!(refused["success"], "false", "{uri}");
        assert!(
            refused.get("balance").is_none(),
            "no session, no balance: {uri}"
        );
    }
    let spine = format!("/1/api.php?session_key={KEY}&user_id={USER}");
    let malformed = [
        format!("{spine}&id=54&quantity=1"),
        format!("{spine}&do=order&quantity=1"),
        format!("{spine}&do=order&id=x&quantity=1"),
        format!("{spine}&do=order&id=54"),
        format!("{spine}&do=order&id=54&quantity=2"),
        format!("{spine}&do=order&id=54&id=55&quantity=1"),
        format!("{spine}&do=buy&id=54&quantity=1"),
        format!("{spine}&order&id=54&quantity=1"),
        format!("{spine}&do=products&limit=200&page=0&category_id=-1"),
        format!("{spine}&do=products&limit=200&page=1&category_id=6"),
    ];
    for uri in &malformed {
        let (status, refused) = answer(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert_eq!(refused["type"], "error", "{uri}");
        assert_eq!(refused["success"], "false", "{uri}");
        assert_eq!(refused["balance"], "700", "{uri}");
    }
    // Vacuum guard: every form was tried, and none asked for a purchase.
    assert_eq!(forged.len() + malformed.len(), 16);
    assert!(fake.buys.lock().unwrap().is_empty());
    assert_eq!(*fake.cash.lock().unwrap(), 700);
}

/// RE 704dec615: a number stands between the host and `api.php` (its value is not known, any number is taken); a
/// path without it, or with something else there, is no shop call.
#[tokio::test]
async fn the_call_goes_to_a_numbered_api_path() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let query = format!("session_key={KEY}&user_id={USER}&do=order&id=54&quantity=1");
    for path in ["/api.php", "/x/api.php", "/1/2/api.php"] {
        let (status, _) = call(&app, Method::GET, &format!("{path}?{query}"), None, "").await;
        assert_ne!(status, StatusCode::OK, "{path}");
    }
    assert!(fake.buys.lock().unwrap().is_empty(), "nothing bought");
    let (status, _) = answer(&app, &format!("/27/api.php?{query}")).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*fake.buys.lock().unwrap(), [KITTY]);
}

/// K407 (3), K309 (6): the showroom's call names its address, as every shop request does, so a session answers only
/// at its login's address.
#[tokio::test]
async fn the_showroom_names_the_requests_address() {
    let (state, fake) = shop(700);
    let peer = SocketAddr::from(([203, 0, 113, 9], 40_000));
    let app = ro_login::webshop::router(state).layer(Extension(ConnectInfo(peer)));
    let (status, _) = answer(&app, &order(KEY, USER, KITTY)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(*fake.froms.lock().unwrap(), [peer.ip()]);
}

fn list(page: usize, category: i32) -> String {
    format!(
        "/1/api.php?session_key={KEY}&user_id={USER}&do=products&limit=200&page={page}&category_id={category}"
    )
}

/// RE 704dec615, RE 9be702e4f: the showroom lists the products on sale with `category_id` -1, a page of at most
/// `limit`, counted by `page_count`; every result carries the client's seven fields, the price as a text.
#[tokio::test]
async fn the_showroom_lists_the_products_on_sale() {
    let products: Vec<CashShopProduct> = (1..=3)
        .map(|id| CashShopProduct {
            id: CashShopProductId(id),
            sort_order: id,
            is_on_sale: id != 2,
            stock: (id == 3).then_some(4),
            categories: if id == 3 {
                vec![(CashShopCategory::Cosmetics, 0)]
            } else {
                Vec::new()
            },
            ..product()
        })
        .collect();
    let (state, fake) = shop_of(700, products);
    let app = ro_login::webshop::router(state);
    let (status, all) = answer(&app, &list(1, -1)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(all["type"], "success");
    assert_eq!(all["success"], "true");
    assert_eq!(all["page_count"], 1);
    let results = all["results"].as_array().cloned().unwrap_or_default();
    let ids: Vec<i64> = results.iter().filter_map(|p| p["id"].as_i64()).collect();
    assert_eq!(ids, [1, 3], "the product off sale is not listed");
    let first = &results[0];
    assert_eq!(first["item_id"], 1);
    assert_eq!(first["item_id_1"], 0);
    assert_eq!(first["formatted_price"], "500");
    assert_eq!(first["price_type"], 1);
    assert_eq!(first["stock"], -1);
    assert_eq!(results[1]["stock"], 4);
    assert_eq!(results[1]["category_id"], 17);
    // A page beyond the last is empty; 17 is the page "cosmetics", another value of the client's set nothing.
    let (_, beyond) = answer(&app, &list(2, -1)).await;
    assert_eq!(beyond["results"], serde_json::json!([]));
    let (_, cosmetics) = answer(&app, &list(1, 17)).await;
    assert_eq!(cosmetics["results"].as_array().map(Vec::len), Some(1));
    let (status, other) = answer(&app, &list(1, 252)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(other["success"], "true");
    assert_eq!(other["page_count"], 0);
    assert!(fake.buys.lock().unwrap().is_empty(), "a list buys nothing");
}

/// RE 9be702e4f: `do=info` answers the account's Rise Cash; without a live session nothing.
#[tokio::test]
async fn the_showroom_reads_the_rise_cash_balance() {
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    let (status, info) = answer(
        &app,
        &format!("/1/api.php?session_key={KEY}&user_id={USER}&do=info"),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        info,
        serde_json::json!({"type": "success", "success": "true", "balance": "700"})
    );
    let (status, refused) = answer(
        &app,
        &format!("/1/api.php?session_key={KEY}&user_id={}&do=info", USER + 1),
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(refused["success"], "false");
    assert!(refused.get("balance").is_none());
}
