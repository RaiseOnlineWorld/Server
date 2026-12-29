//! The JSON calls of the orders box ("my purchases", K204 (4)): `/ajax/orders` lists what waits, what
//! was sent into the game and the gifts the account sent; `/ajax/orders/gift` gives a waiting order
//! away. The send itself is the game's: the page hands a waiting order's token to the client.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ro_protocol::enums::CashShopCurrency;
use serde::Deserialize;
use serde_json::{Value, json};

use super::cart_routes::{GIFT_SENT_TEXT, NO_NAME_TEXT, gift_message, shaped};
use super::handlers::{Peer, address, call_session, failure_json, refusal_json};
use super::page::{currency_icon, escape};
use super::texts::Lang;
use super::{ShopFailure, ShopOrder, ShopState};

type Shared = Arc<ShopState>;

/// What the official shop writes before the name of a premium's free piece.
const REWARD_PREFIX: &str = "Premium Rewards - ";

/// The answer to a gift whose outcome is not known (our own text, `guessed`).
const GIFT_UNKNOWN_TEXT: &str =
    "Your gift was not confirmed. Look in your orders box before you try again.";

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/ajax/orders", post(orders))
        .route("/ajax/orders/gift", post(gift))
}

/// One order as the page draws it. Names and the message are escaped here; the times are Unix seconds.
fn order_json(state: &ShopState, order: &ShopOrder) -> Value {
    let content = state.content();
    let shop = &content.cash_shop;
    let product = shop.get(order.product);
    let piece = order.reward.and_then(|item| content.items.get(item));
    let name = match (order.reward, piece) {
        (Some(_), Some(piece)) => format!("{REWARD_PREFIX}{}", escape(&piece.item.name)),
        (Some(_), None) => REWARD_PREFIX.trim_end_matches(" - ").to_owned(),
        (None, _) => product.map(|p| escape(&p.name)).unwrap_or_default(),
    };
    // A free piece has no picture of its own: that of the product that sells the item, else the
    // premium's.
    let image = order
        .reward
        .and_then(|item| shop.image_of_item(item))
        .or_else(|| product.and_then(|p| p.first_image()));
    let gift = order.gift.as_ref().map(|gift| {
        json!({
            "sent": gift.sent,
            "character": escape(&gift.character),
            "message": gift.message.as_deref().map(escape),
            "given_at": gift.given_at.map(|at| at.as_second()),
        })
    });
    // The recipient of a gift is not told what it cost.
    let received = order.gift.as_ref().is_some_and(|gift| !gift.sent);
    // The buttons only: the gift's own checks are the gateway's.
    let giftable = order.gift.is_none()
        && order.reward.is_none()
        && order.delivered_at.is_none()
        && order.currency == CashShopCurrency::RiseCash
        && product.is_some_and(|p| p.is_giftable && p.currency == CashShopCurrency::RiseCash);
    json!({
        "order": order.order,
        "premium": order.premium,
        "hash": escape(&order.hash),
        "name": name,
        "image": image.map(escape),
        "price": (!received).then_some(order.price),
        "icon": currency_icon(order.currency),
        "ordered_at": order.ordered_at.as_second(),
        "delivered_at": order.delivered_at.map(|at| at.as_second()),
        "delivered": order.delivered_at.is_some(),
        "secret": order.secret,
        "giftable": giftable,
        "refused": order.refused,
        // K223 (2): the recipient may refuse a gift that waits; a premium goes back with its pieces, so a
        // piece alone has no button.
        "refusable": received && order.premium.is_none() && order.delivered_at.is_none() && !order.refused,
        "gift": gift,
    })
}

async fn orders(State(state): State<Shared>, headers: HeaderMap, peer: Peer) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let (orders, wallet) = match (
        state.gateway.orders(&session).await,
        state.gateway.wallet(&session).await,
    ) {
        (Ok(orders), Ok(wallet)) => (orders, wallet),
        (Err(failure), _) | (_, Err(failure)) => return failure_json(lang, &failure),
    };
    let rows: Vec<Value> = orders.iter().map(|o| order_json(&state, o)).collect();
    Json(json!({
        "type": "success",
        "orders": rows,
        "balance": wallet.cash,
        "premium_days": wallet.premium_days,
    }))
    .into_response()
}

/// The body of `/ajax/orders/gift`.
#[derive(Debug, Deserialize)]
struct OrderGiftBody {
    order: i64,
    name: String,
    #[serde(default)]
    message: String,
}

async fn gift(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<OrderGiftBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let Some(body) = shaped(body) else {
        return refusal_json(lang, NO_NAME_TEXT);
    };
    let message = match gift_message(&body.message) {
        Ok(message) => message,
        Err(text) => return refusal_json(lang, text),
    };
    let given = state
        .gateway
        .gift_order(&session, body.order, body.name.trim(), message.as_deref())
        .await;
    match given {
        Ok(()) => {
            // Neither the recipient nor the message: the order row holds them.
            tracing::info!(
                account_id = session.account.0,
                order = body.order,
                "web shop order given away"
            );
            Json(json!({"type": "success", "message": lang.say(GIFT_SENT_TEXT)})).into_response()
        }
        Err(ShopFailure::OutcomeUnknown) => {
            let mut answer = refusal_json(lang, GIFT_UNKNOWN_TEXT);
            *answer.status_mut() = axum::http::StatusCode::SERVICE_UNAVAILABLE;
            answer
        }
        Err(failure) => failure_json(lang, &failure),
    }
}
