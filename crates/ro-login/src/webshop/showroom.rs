//! The showroom's shop calls (H > Trade > View, F 31203; the client's `WBP_WingPreview`; RE-1.1
//! `docs/phase-11/re-p11-re11-showroom-purchase-call.md`, RE 1444b32a6 `docs/phase-11/re-p11-batch17-seven-statics.md`
//! Q1, RE 704dec615 `docs/phase-11/re-p11-batch17-showroom-fetch-url.md`, RE 9be702e4f
//! `docs/phase-11/re-p11-batch17-showroom-catof-fields.md`).
//!
//! **The calls.** The client's `ShopUrl()` builds `<base>/<n>/api.php?session_key=<the login's session
//! key>&user_id=<the account>&do=<action>` (GET, no body, no own header). Three actions:
//! - `do=products&limit=<n>&page=<n>&category_id=<id>` (`ShopFetchPage`): the list, answered `{type, success,
//!   results: [{item_id, item_id_1, id, formatted_price, price_type, category_id, stock}], page_count}`. Every field of
//!   a result is an integer but `formatted_price`, a text the client shows as it is; `stock` -1 is unlimited;
//!   `item_id` and `item_id_1` are the first and the second item the product gives, 0 for none (RE 9be702e4f). The
//!   client walks the pages up to `page_count`.
//! - `do=info` (`ShopFetchInfo`): `{type, success, balance}`, the account's Rise Cash.
//! - `do=order&id=<product id>&quantity=1` (`BuyConfirm`): `OnShopOrder` reads `type`, `message`, `success` (the pass
//!   flag) and `balance` (the Rise Cash, a number). `id` is the product (listing) id of `content.cash_shop_product`,
//!   not an item id; the HP-or-defence choice of a wing or a costume is which product is ordered, and our shop has the
//!   two variants as two products already.
//!
//! **The session** is checked as the shop page's ([`ShopState::open_for`]): the key must name a live session of
//! `user_id` whose character is in the game, the request's address is named (K309 (6), K407 (3)), and an address
//! that names too many sessions that do not exist stops asking World. The key never reaches a log line (R-SEC-1).
//!
//! **Guessed** (registered in `docs/phase-8/guessed-values.md`, section "Web shop showroom"): the base is the shop's
//! host (the client takes it from its browser URL table, `GetURLToBrowserByType`, whose value is not read); the
//! number `<n>` between the host and `api.php` is not known, so any number is taken and none is checked; `success` is
//! a JSON boolean (the RE names a pass flag, not its primitive); a refusal answers 200 with its text, a call without
//! a live session or beyond the limits the shop's own statuses; an order of another quantity than the client's
//! literal 1, another `do`, a repeated or a missing key is refused unread. Of the list: the pages count from 1;
//! `limit` is at most the client's own 200; `category_id` is read by the server (the client sends `ShopCatOf`'s value
//! as it is, RE 9be702e4f) and of its values only -1 (all) and 17 (the official web shop's own page number of
//! cosmetics) name products of ours, every other value of the client's set lists nothing (P11-114 keeps that open);
//! `price_type` is our own currency number ([`CashShopCurrency`]: 1 Rise Cash, 2 Action Point (the Glory shop's), 3
//! Coin), whose official set a recording has to confirm; `formatted_price` is the price in plain digits as the
//! official shop's pages show it.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::{Path as UrlPath, RawQuery, State};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use axum::routing::get;
use ro_content::{CashShopProduct, CashShopProductId};
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};
use ro_util::credential::SessionKey;
use serde_json::{Map, Value, json};

use super::handlers::{BOUGHT_TEXT, Peer, address, bounded, failure_status};
use super::page::listed;
use super::texts::Lang;
use super::{ShopFailure, ShopSession, ShopState};

type Shared = Arc<ShopState>;

/// The path of the client's shop calls: a number, then `api.php` (RE 704dec615).
pub const API_PATH: &str = "/{number}/api.php";

/// The action of an order (`do`).
const ORDER: &str = "order";

/// The action of the product list (`do`, RE 704dec615).
const PRODUCTS: &str = "products";

/// The action of the account's balance (`do`, RE 9be702e4f).
const INFO: &str = "info";

/// The only quantity the client orders (its literal `&quantity=1`).
const QUANTITY: &str = "1";

/// The most products a page of the list holds: the client's own `limit=200` (RE 704dec615); a larger one is refused
/// (`guessed`).
const MAX_LIMIT: usize = 200;

/// The `category_id` of every product (RE 704dec615).
const ALL_CATEGORIES: i32 = -1;

/// The official web shop's own number of its page "cosmetics" (`data-cat="17"` of the saved pages of 2026-12-20): the
/// one value of the client's set besides -1 that names a page of ours (`guessed`: that `api.php` reads it so is not
/// known).
const OFFICIAL_COSMETICS: i32 = 17;

/// Every value the client's `ShopCatOf` sends as `category_id` (RE 9be702e4f); any other is refused.
const CLIENT_CATEGORIES: [i32; 15] = [
    ALL_CATEGORIES,
    0,
    1,
    2,
    3,
    4,
    5,
    OFFICIAL_COSMETICS,
    100,
    105,
    110,
    112,
    221,
    222,
    252,
];

/// `stock` of a product without a limit (RE 9be702e4f).
const UNLIMITED_STOCK: i32 = -1;

/// `item_id` / `item_id_1` of a product that gives no such item (RE 9be702e4f).
const NO_ITEM: i32 = 0;

/// The text of a call whose form is not the client's (our own, `guessed`).
const MALFORMED_TEXT: &str = "This order is not valid.";

/// The text of an action this server does not serve (our own, `guessed`).
const NOT_SERVED_TEXT: &str = "This is not available yet.";

pub(super) fn routes() -> Router<Shared> {
    Router::new().route(API_PATH, get(api))
}

/// A page of the product list as the client's query asks for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ListQuery {
    /// Products a page holds, 1 to [`MAX_LIMIT`].
    limit: usize,
    /// The page, from 1.
    page: usize,
    /// One of [`CLIENT_CATEGORIES`].
    category: i32,
}

/// The action of a call (`do`) with its keys, when their form is the client's.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Action {
    /// `do=order&id=<product>&quantity=1`.
    Order(CashShopProductId),
    /// `do=products&limit=&page=&category_id=`.
    Products(ListQuery),
    /// `do=info`.
    Info,
    /// One of the three actions whose keys are not the client's form, or a key that came twice: refused unread.
    Malformed,
    /// No action, or one this server does not serve.
    NotServed,
}

/// The query of a call: the session's two keys and the action.
#[derive(Debug, PartialEq, Eq)]
struct Call {
    key: Option<SessionKey>,
    user_id: Option<i64>,
    action: Action,
}

/// Reads a query; a key that comes twice makes the whole call invalid, and a key with a value outside the client's
/// forms is no key.
fn read(query: Option<&str>) -> Call {
    let mut seen: Map<String, Value> = Map::new();
    let mut is_repeated = false;
    for pair in query
        .unwrap_or_default()
        .split('&')
        .filter(|p| !p.is_empty())
    {
        let (name, value) = pair
            .split_once('=')
            .map_or((pair, None), |(n, v)| (n, Some(v)));
        let value = value.map_or(Value::Null, |v| Value::String(v.to_owned()));
        if seen.insert(name.to_owned(), value).is_some() {
            is_repeated = true;
        }
    }
    let text = |name| text_of(&seen, name);
    let key = text("session_key")
        .filter(|key| bounded(key))
        .map(|key| SessionKey::new(key.to_owned()));
    let user_id = text("user_id").and_then(digits::<i64>);
    let action = match text("do") {
        Some(ORDER | PRODUCTS | INFO) if is_repeated => Action::Malformed,
        Some(ORDER) => {
            let product = text("id").and_then(digits::<i32>).map(CashShopProductId);
            match (product, text("quantity")) {
                (Some(product), Some(QUANTITY)) => Action::Order(product),
                _ => Action::Malformed,
            }
        }
        Some(PRODUCTS) => list_query(&seen).map_or(Action::Malformed, Action::Products),
        Some(INFO) => Action::Info,
        _ => Action::NotServed,
    };
    Call {
        key,
        user_id,
        action,
    }
}

/// The list's three keys, when each is in the client's form.
fn list_query(seen: &Map<String, Value>) -> Option<ListQuery> {
    let limit = text_of(seen, "limit")
        .and_then(digits::<usize>)
        .filter(|limit| (1..=MAX_LIMIT).contains(limit))?;
    let page = text_of(seen, "page")
        .and_then(digits::<usize>)
        .filter(|page| *page >= 1)?;
    let category = text_of(seen, "category_id")
        .and_then(|id| match id.strip_prefix('-') {
            Some(rest) => digits::<i32>(rest).and_then(i32::checked_neg),
            None => digits::<i32>(id),
        })
        .filter(|id| CLIENT_CATEGORIES.contains(id))?;
    Some(ListQuery {
        limit,
        page,
        category,
    })
}

/// A text of decimal digits only, as a number that fits `T`.
fn digits<T: std::str::FromStr>(text: &str) -> Option<T> {
    if text.is_empty() || !text.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    text.parse().ok()
}

/// The text of `name` in a read query; `None` without one or for a bare key.
fn text_of<'a>(seen: &'a Map<String, Value>, name: &str) -> Option<&'a str> {
    seen.get(name).and_then(Value::as_str)
}

async fn api(
    State(state): State<Shared>,
    peer: Peer,
    UrlPath(number): UrlPath<String>,
    RawQuery(query): RawQuery,
) -> Response {
    // Any number (guessed: its value is not known); anything else there is no shop call.
    if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
        return super::refuse(StatusCode::NOT_FOUND, "no such page");
    }
    let lang = Lang::of(None);
    let call = read(query.as_deref());
    let (Some(key), Some(user_id)) = (call.key, call.user_id) else {
        return failed(lang, &ShopFailure::SessionRejected, None);
    };
    let session = match state.open_for(address(peer), &key, user_id).await {
        Ok(session) => session,
        Err(failure) => return failed(lang, &failure, None),
    };
    // Counted once World knows the account, as a page's call: a forged `user_id` uses up nobody's calls.
    let _running = match state.begin_call(session.account.0) {
        Ok(running) => running,
        Err(failure) => return failed(lang, &failure, None),
    };
    match call.action {
        Action::Order(product) => order(&state, &session, lang, product).await,
        Action::Products(query) => {
            let content = state.content();
            let products = shelf(&content.cash_shop, query.category);
            Json(listing(&products, query)).into_response()
        }
        Action::Info => match state.gateway.balance(&session).await {
            Ok(balance) => Json(json!({
                "type": "success",
                "success": flag(true),
                "balance": balance.to_string(),
            }))
            .into_response(),
            Err(failure) => failed(lang, &failure, None),
        },
        Action::Malformed => {
            let balance = balance(&state, &session).await;
            failed(lang, &ShopFailure::Refused(MALFORMED_TEXT), balance)
        }
        Action::NotServed => {
            let balance = balance(&state, &session).await;
            failed(lang, &ShopFailure::Refused(NOT_SERVED_TEXT), balance)
        }
    }
}

/// The order of one `product`: the page's purchase, which waits in the orders box.
async fn order(
    state: &ShopState,
    session: &ShopSession,
    lang: Lang,
    product: CashShopProductId,
) -> Response {
    let answer = state.gateway.buy(session, product).await;
    let balance = balance(state, session).await;
    match answer {
        Ok(()) => {
            tracing::info!(
                account_id = session.account.0,
                product = product.0,
                "showroom purchase"
            );
            Json(json!({
                "type": "success",
                "message": lang.say(BOUGHT_TEXT),
                "success": flag(true),
                "balance": balance.map(|cash| cash.to_string()),
            }))
            .into_response()
        }
        Err(failure) => failed(lang, &failure, balance),
    }
}

/// The products on sale that `category` (one of [`CLIENT_CATEGORIES`]) names, in the order of our shop's pages: -1
/// every product, 17 the page "cosmetics", every other value none (`guessed`, P11-114).
fn shelf(table: &ro_content::CashShopTable, category: i32) -> Vec<&CashShopProduct> {
    match category {
        ALL_CATEGORIES => listed(table, None),
        OFFICIAL_COSMETICS => listed(table, Some(CashShopCategory::Cosmetics)),
        _ => Vec::new(),
    }
}

/// The client's `category_id` of `product`: 17 for a product of the page "cosmetics", else -1 (`guessed`: no other
/// value of the client's set is known to name a page of ours).
fn client_category(product: &CashShopProduct) -> i32 {
    if product.is_in(CashShopCategory::Cosmetics) {
        OFFICIAL_COSMETICS
    } else {
        ALL_CATEGORIES
    }
}

/// The client's `price_type` of a currency: our own number (`guessed`; a recording has to confirm the official set).
fn price_type(currency: CashShopCurrency) -> u8 {
    u8::from(currency)
}

/// The answer of a list call: the page `query.page` of `products` and the number of pages they fill (0 for none).
/// A page beyond the last holds no product.
fn listing(products: &[&CashShopProduct], query: ListQuery) -> Value {
    let page_count = products.len().div_ceil(query.limit);
    let skipped = query.page.saturating_sub(1).saturating_mul(query.limit);
    let results: Vec<Value> = products
        .iter()
        .skip(skipped)
        .take(query.limit)
        .map(|product| result(product))
        .collect();
    json!({
        "type": "success",
        "success": flag(true),
        "results": results,
        "page_count": page_count,
    })
}

/// One product of the list (RE 9be702e4f): integers but `formatted_price`.
fn result(product: &CashShopProduct) -> Value {
    let item = |at: usize| product.items.get(at).map_or(NO_ITEM, |given| given.item.0);
    json!({
        "item_id": item(0),
        "item_id_1": item(1),
        "id": product.id.0,
        "formatted_price": product.price.to_string(),
        "price_type": price_type(product.currency),
        "category_id": client_category(product),
        "stock": product.stock.unwrap_or(UNLIMITED_STOCK),
    })
}

/// The pass flag of an answer as the text the client's VaRest parse reads: every key of the answer is a JSON string
/// (RE 58bec2b50; `type == "success"` decides, `success` itself is not read). Its words are `guessed`.
fn flag(passed: bool) -> &'static str {
    if passed { "true" } else { "false" }
}

/// The account's Rise Cash after the call; `None` when the database does not answer.
async fn balance(state: &ShopState, session: &ShopSession) -> Option<i64> {
    state.gateway.balance(session).await.ok()
}

/// A failed call: the shop's status and text, `success` false, and the balance when the session is known.
fn failed(lang: Lang, failure: &ShopFailure, balance: Option<i64>) -> Response {
    let (status, text) = failure_status(failure);
    let mut answer = Map::new();
    answer.insert("type".to_owned(), json!("error"));
    answer.insert("message".to_owned(), json!(lang.say(text)));
    answer.insert("success".to_owned(), json!(flag(false)));
    if let Some(balance) = balance {
        answer.insert("balance".to_owned(), json!(balance.to_string()));
    }
    (status, Json(Value::Object(answer))).into_response()
}

#[cfg(test)]
mod tests {
    use ro_content::{CashShopItem, CashShopLimits};
    use ro_util::ItemId;

    use super::*;

    const KEY: &str = "00aa11bb22cc33dd44ee";

    /// RE 1444b32a6, RE 704dec615: the client's order, read; the order's form is the client's or nothing.
    #[test]
    fn the_clients_query_is_read_and_every_other_form_orders_nothing() {
        let spine = format!("session_key={KEY}&user_id=7");
        let client = read(Some(format!("{spine}&do=order&id=54&quantity=1").as_str()));
        assert_eq!(client.key, Some(SessionKey::new(KEY.to_owned())));
        assert_eq!(client.user_id, Some(7));
        assert_eq!(client.action, Action::Order(CashShopProductId(54)));
        let others = [
            format!("{spine}&do=order&id=54"),
            format!("{spine}&do=order&id=54&quantity=2"),
            format!("{spine}&do=products&id=54&quantity=1"),
            format!("{spine}&order&id=54&quantity=1"),
            format!("{spine}&do=order&id=-54&quantity=1"),
            format!("{spine}&do=order&id=99999999999&quantity=1"),
            format!("{spine}&do=order&do=order&id=54&quantity=1"),
            format!("{spine}&id=54&quantity=1"),
        ];
        for query in &others {
            let action = read(Some(query.as_str())).action;
            assert!(
                matches!(action, Action::Malformed | Action::NotServed),
                "{query}: {action:?}"
            );
        }
        assert_eq!(others.len(), 8, "vacuum guard");
        let empty = read(None);
        assert_eq!(
            (empty.key, empty.user_id, empty.action),
            (None, None, Action::NotServed)
        );
        let odd = read(Some(
            "session_key=a%20b&user_id=-7&do=order&id=1&quantity=1",
        ));
        assert_eq!((odd.key, odd.user_id), (None, None));
    }

    /// RE 704dec615, RE 9be702e4f: the list's query and the balance's, read; `category_id` only from the client's set.
    #[test]
    fn the_list_and_the_balance_are_read_in_the_clients_form() {
        let spine = format!("session_key={KEY}&user_id=7");
        let list = |rest: &str| read(Some(format!("{spine}&do=products&{rest}").as_str())).action;
        assert_eq!(
            list("limit=200&page=1&category_id=-1"),
            Action::Products(ListQuery {
                limit: 200,
                page: 1,
                category: ALL_CATEGORIES
            })
        );
        assert_eq!(
            list("limit=200&page=3&category_id=252"),
            Action::Products(ListQuery {
                limit: 200,
                page: 3,
                category: 252
            })
        );
        let wrong = [
            "limit=200&page=1",
            "limit=200&category_id=-1",
            "page=1&category_id=-1",
            "limit=0&page=1&category_id=-1",
            "limit=201&page=1&category_id=-1",
            "limit=200&page=0&category_id=-1",
            "limit=200&page=-1&category_id=-1",
            "limit=200&page=1&category_id=6",
            "limit=200&page=1&category_id=--1",
            "limit=200&page=1&category_id=-",
            "limit=200&page=1&category_id=-1&page=2",
        ];
        for rest in wrong {
            assert_eq!(list(rest), Action::Malformed, "{rest}");
        }
        assert_eq!(wrong.len(), 11, "vacuum guard");
        for category in CLIENT_CATEGORIES {
            let rest = format!("limit=1&page=1&category_id={category}");
            assert!(matches!(list(&rest), Action::Products(_)), "{rest}");
        }
        assert_eq!(CLIENT_CATEGORIES.len(), 15, "vacuum guard");
        assert_eq!(
            read(Some(format!("{spine}&do=info").as_str())).action,
            Action::Info
        );
        assert_eq!(
            read(Some(format!("{spine}&do=info&do=info").as_str())).action,
            Action::Malformed
        );
    }

    fn piece(item: i32) -> CashShopItem {
        CashShopItem {
            item: ItemId(item),
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }
    }

    fn product(id: i32, items: &[i32]) -> CashShopProduct {
        CashShopProduct {
            id: CashShopProductId(id),
            name: format!("Thing {id}"),
            description: String::new(),
            price: 4_900,
            currency: CashShopCurrency::RiseCash,
            old_price: None,
            stock: None,
            limits: CashShopLimits::default(),
            is_on_sale: true,
            is_giftable: true,
            sort_order: id,
            categories: Vec::new(),
            images: Vec::new(),
            items: items.iter().copied().map(piece).collect(),
            premiums: Vec::new(),
        }
    }

    /// RE 9be702e4f: a result's fields and their JSON types; the second item or 0, -1 for an unlimited stock, the
    /// price a text.
    #[test]
    fn a_result_carries_the_clients_fields_and_types() {
        let wing = CashShopProduct {
            stock: Some(3),
            currency: CashShopCurrency::ActionPoint,
            categories: vec![(CashShopCategory::Cosmetics, 0)],
            ..product(252, &[190_510_001, 190_510_002])
        };
        let one = result(&wing);
        assert_eq!(
            one,
            json!({
                "item_id": 190_510_001,
                "item_id_1": 190_510_002,
                "id": 252,
                "formatted_price": "4900",
                "price_type": 2,
                "category_id": 17,
                "stock": 3,
            })
        );
        let plain = result(&product(54, &[1]));
        assert_eq!(plain["item_id_1"], 0);
        assert_eq!(plain["stock"], -1);
        assert_eq!(plain["price_type"], 1);
        assert_eq!(plain["category_id"], -1);
        assert!(plain["formatted_price"].is_string());
        let premium = result(&product(9, &[]));
        assert_eq!(
            (premium["item_id"].clone(), premium["item_id_1"].clone()),
            (json!(0), json!(0))
        );
        let Value::Object(fields) = one else {
            panic!("a result is an object");
        };
        assert_eq!(
            fields.len(),
            7,
            "vacuum guard: the seven fields of RE 704dec615"
        );
    }

    /// RE 704dec615: the list is paged by `limit` and counted by `page_count`; a page beyond the last is empty.
    #[test]
    fn the_list_is_paged_by_the_clients_limit() {
        let all: Vec<CashShopProduct> = (1..=5).map(|id| product(id, &[id])).collect();
        let products: Vec<&CashShopProduct> = all.iter().collect();
        let page = |page| {
            listing(
                &products,
                ListQuery {
                    limit: 2,
                    page,
                    category: ALL_CATEGORIES,
                },
            )
        };
        let ids = |answer: &Value| -> Vec<i64> {
            answer["results"]
                .as_array()
                .map(|r| r.iter().filter_map(|p| p["id"].as_i64()).collect())
                .unwrap_or_default()
        };
        let first = page(1);
        assert_eq!(first["type"], "success");
        assert_eq!(first["success"], "true");
        assert_eq!(first["page_count"], 3);
        assert_eq!(ids(&first), [1, 2]);
        assert_eq!(ids(&page(3)), [5]);
        assert!(ids(&page(4)).is_empty());
        assert_eq!(ids(&page(usize::MAX)), Vec::<i64>::new());
        let none = listing(
            &[],
            ListQuery {
                limit: 200,
                page: 1,
                category: ALL_CATEGORIES,
            },
        );
        assert_eq!(none["page_count"], 0);
        assert_eq!(none["results"], json!([]));
    }

    /// The user (BATCH18-D) and RE 9be702e4f: -1 lists every product on sale, 17 the page "cosmetics", every other
    /// value of the client's set nothing (guessed, P11-114).
    #[test]
    fn only_all_and_cosmetics_name_products_of_ours() {
        let cosmetic = CashShopProduct {
            categories: vec![(CashShopCategory::Cosmetics, 0)],
            ..product(2, &[2])
        };
        let off_sale = CashShopProduct {
            is_on_sale: false,
            ..product(3, &[3])
        };
        let table = ro_content::CashShopTable::new([product(1, &[1]), cosmetic, off_sale]);
        let ids =
            |category| -> Vec<i32> { shelf(&table, category).iter().map(|p| p.id.0).collect() };
        assert_eq!(ids(ALL_CATEGORIES), [1, 2]);
        assert_eq!(ids(OFFICIAL_COSMETICS), [2]);
        let others: Vec<i32> = CLIENT_CATEGORIES
            .into_iter()
            .filter(|c| ![ALL_CATEGORIES, OFFICIAL_COSMETICS].contains(c))
            .collect();
        for category in &others {
            assert!(ids(*category).is_empty(), "{category}");
        }
        assert_eq!(others.len(), 13, "vacuum guard");
    }
}
