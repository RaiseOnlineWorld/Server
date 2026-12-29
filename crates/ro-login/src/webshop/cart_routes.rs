//! The JSON calls of the cart and of a gift (Phase 4 Task 36, K212): `/ajax/cart` and its `add`,
//! `update`, `delete`, `buy`, `/ajax/gift` and its `refuse`. The cart is the server's ([`super::cart`]): the page
//! names products and, for a purchase, the total it showed, never a price.

use std::sync::Arc;

use axum::Json;
use axum::Router;
use axum::extract::State;
use axum::extract::rejection::JsonRejection;
use axum::http::HeaderMap;
use axum::response::{IntoResponse, Response};
use axum::routing::post;
use ro_content::CashShopProductId;
use ro_protocol::enums::CashShopCurrency;
use serde::Deserialize;
use serde_json::{Value, json};

use super::cart::{CART_LIMIT, CartLine, CartRefusal, pieces};
use super::handlers::{
    Peer, address, bought_json, call_session, error_json, failure_json, refusal_json, repeat_json,
};
use super::page::escape;
use super::texts::Lang;
use super::{ShopFailure, ShopState, TOTAL_CHANGED_TEXT, locked};

type Shared = Arc<ShopState>;

/// The longest message of a gift, in characters (K212; the table's check).
pub const GIFT_MESSAGE_CHARS: usize = 200;

pub(super) fn routes() -> Router<Shared> {
    Router::new()
        .route("/ajax/cart", post(show))
        .route("/ajax/cart/add", post(add))
        .route("/ajax/cart/update", post(update))
        .route("/ajax/cart/delete", post(delete))
        .route("/ajax/cart/buy", post(buy))
        .route("/ajax/gift", post(gift))
        .route("/ajax/gift/refuse", post(refuse_gift))
}

/// The refusal of a gift without a recipient (our own text, `guessed`).
pub(super) const NO_NAME_TEXT: &str = "Write the name of a character.";

/// The answer to a gift that was sent (our own text, `guessed`).
pub(super) const GIFT_SENT_TEXT: &str =
    "Your gift was sent. It waits in the recipient's orders box.";

/// The body of a call; `None` for one of another shape, which is refused in JSON like the rest.
pub(super) fn shaped<T>(body: Result<Json<T>, JsonRejection>) -> Option<T> {
    body.ok().map(|Json(body)| body)
}

/// The price of `lines` at the server's prices; `None` beyond an `i64` or for an unknown product.
fn total(state: &ShopState, lines: &[CartLine]) -> Option<i64> {
    let content = state.content();
    lines.iter().try_fold(0_i64, |sum, line| {
        let price = content.cash_shop.get(line.product)?.price;
        sum.checked_add(price.checked_mul(i64::from(line.quantity))?)
    })
}

/// The cart as the page draws it, with `message` for a change.
fn cart_json(state: &ShopState, lines: &[CartLine], message: Option<&'static str>) -> Value {
    let content = state.content();
    let rows: Vec<Value> = lines
        .iter()
        .filter_map(|line| {
            let product = content.cash_shop.get(line.product)?;
            Some(json!({
                "id": line.product.0,
                "name": escape(&product.name),
                "image": product.first_image().map(escape),
                "price": product.price,
                "quantity": line.quantity,
                "total": product.price.checked_mul(i64::from(line.quantity)),
            }))
        })
        .collect();
    json!({
        "type": "success",
        "message": message,
        "lines": rows,
        "quantity": pieces(lines),
        "total": total(state, lines),
    })
}

/// The page's text of a refused change (our own text, `guessed`).
fn cart_text(refusal: CartRefusal) -> &'static str {
    match refusal {
        CartRefusal::LineLimit => "You can put 1 to 20 of a product into the cart.",
        CartRefusal::CartLimit => "Your cart is full (50 pieces).",
        CartRefusal::NoLine => "Your cart changed. Look at it again.",
    }
}

async fn show(State(state): State<Shared>, headers: HeaderMap, peer: Peer) -> Response {
    let lang = Lang::of_call(&headers);
    match call_session(&state, &headers, address(peer)).await {
        Ok(session) => {
            let carts = locked(&state.carts);
            Json(cart_json(&state, carts.lines(session.account), None)).into_response()
        }
        Err(failure) => failure_json(lang, &failure),
    }
}

/// The body of `add`.
#[derive(Debug, Deserialize)]
struct ProductBody {
    id: i32,
}

async fn add(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<ProductBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let content = state.content();
    let product = shaped(body)
        .and_then(|body| content.cash_shop.get(CashShopProductId(body.id)))
        .filter(|product| product.is_on_sale);
    let Some(product) = product else {
        return refusal_json(lang, "This product is not on sale.");
    };
    if product.currency != CashShopCurrency::RiseCash {
        return refusal_json(lang, "Only products for Rise Cash go into the cart.");
    }
    let mut carts = locked(&state.carts);
    match carts.add(session.account, product.id) {
        Ok(()) => Json(cart_json(
            &state,
            carts.lines(session.account),
            Some(lang.say("Added to your cart.")),
        ))
        .into_response(),
        Err(refusal) => refusal_json(lang, cart_text(refusal)),
    }
}

/// The body of `update`.
#[derive(Debug, Deserialize)]
struct QuantityBody {
    id: i32,
    quantity: u16,
}

async fn update(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<QuantityBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let Some(body) = shaped(body) else {
        return refusal_json(lang, cart_text(CartRefusal::LineLimit));
    };
    let mut carts = locked(&state.carts);
    match carts.set(session.account, CashShopProductId(body.id), body.quantity) {
        Ok(()) => Json(cart_json(&state, carts.lines(session.account), None)).into_response(),
        Err(refusal) => refusal_json(lang, cart_text(refusal)),
    }
}

/// The body of `delete`, and with `total` of `buy`: the ticked lines' products.
#[derive(Debug, Deserialize)]
struct LinesBody {
    ids: Vec<i32>,
    #[serde(default)]
    total: Option<i64>,
}

/// The products a body names, each once; `None` for none, or more than a cart can hold.
fn named(body: Option<&LinesBody>) -> Option<Vec<CashShopProductId>> {
    let mut ids = body?.ids.clone();
    if ids.is_empty() || ids.len() > usize::from(CART_LIMIT) {
        return None;
    }
    ids.sort_unstable();
    ids.dedup();
    Some(ids.into_iter().map(CashShopProductId).collect())
}

async fn delete(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<LinesBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let Some(ids) = named(shaped(body).as_ref()) else {
        return refusal_json(lang, cart_text(CartRefusal::NoLine));
    };
    let mut carts = locked(&state.carts);
    let _ = carts.take(session.account, &ids);
    Json(cart_json(&state, carts.lines(session.account), None)).into_response()
}

async fn buy(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<LinesBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let account = session.account;
    let body = shaped(body);
    let Some(ids) = named(body.as_ref()) else {
        return refusal_json(lang, "Choose what you want to buy.");
    };
    let asked = body.and_then(|body| body.total);
    // Out of the cart before the payment: a second request at once finds nothing to pay. A request
    // cut off later (its timeout) leaves them out, like an unknown outcome.
    let (lines, cost) = {
        let mut carts = locked(&state.carts);
        let chosen: Vec<CartLine> = carts
            .lines(account)
            .iter()
            .copied()
            .filter(|line| ids.contains(&line.product))
            .collect();
        if chosen.len() != ids.len() {
            return refusal_json(lang, cart_text(CartRefusal::NoLine));
        }
        let Some(cost) = total(&state, &chosen).filter(|cost| Some(*cost) == asked) else {
            return refusal_json(lang, TOTAL_CHANGED_TEXT);
        };
        (carts.take(account, &ids), cost)
    };
    match state.gateway.buy_cart(&session, &lines, cost).await {
        Ok(()) => {
            tracing::info!(
                account_id = account.0,
                products = lines.len(),
                pieces = pieces(&lines),
                total = cost,
                "web shop cart bought"
            );
            let balance = state.gateway.balance(&session).await.ok();
            let mut answer = cart_json(
                &state,
                locked(&state.carts).lines(account),
                Some(lang.say("Bought. Your orders wait in your orders box.")),
            );
            if let Some(fields) = answer.as_object_mut() {
                fields.insert("balance".to_owned(), json!(balance));
            }
            Json(answer).into_response()
        }
        Err(failure) => {
            if failure != ShopFailure::OutcomeUnknown {
                locked(&state.carts).put_back(account, &lines);
            }
            match &failure {
                ShopFailure::RefusedLine { product, text } => {
                    let content = state.content();
                    let name = content
                        .cash_shop
                        .get(*product)
                        .map(|p| p.name.as_str())
                        .unwrap_or_default();
                    error_json(&format!(
                        "{name}: {} {}",
                        lang.say(text),
                        lang.say("Nothing was bought.")
                    ))
                }
                _ => failure_json(lang, &failure),
            }
        }
    }
}

/// The body of `/ajax/gift`; `request` is the page's key of this gift (P9-614, [`super::requests`]).
#[derive(Debug, Deserialize)]
struct GiftBody {
    id: i32,
    name: String,
    #[serde(default)]
    message: String,
    #[serde(default)]
    request: Option<String>,
}

/// Whether `c` steers the direction of the text around it (Unicode bidirectional controls).
fn is_direction_mark(c: char) -> bool {
    matches!(
        c,
        '\u{61c}' | '\u{200e}' | '\u{200f}' | '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}'
    )
}

/// The message of a gift as one paragraph of plain text (our rule, `guessed`; review M-2): each run of
/// white space, control characters and direction marks becomes one space, so a message cannot
/// imitate a line of the shop. `Ok(None)` for none.
///
/// # Errors
/// Longer than [`GIFT_MESSAGE_CHARS`] after that.
pub(super) fn gift_message(text: &str) -> Result<Option<String>, &'static str> {
    let text = text
        .split(|c: char| c.is_whitespace() || c.is_control() || is_direction_mark(c))
        .filter(|word| !word.is_empty())
        .collect::<Vec<_>>()
        .join(" ");
    if text.chars().count() > GIFT_MESSAGE_CHARS {
        return Err("Your message is longer than 200 characters.");
    }
    Ok((!text.is_empty()).then_some(text))
}

async fn gift(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<GiftBody>, JsonRejection>,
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
    let pending = match state.begin_request(session.account.0, body.request.as_deref()) {
        Ok(pending) => pending,
        Err(repeat) => return repeat_json(&state, &session, lang, repeat, GIFT_SENT_TEXT).await,
    };
    let answer = state
        .gateway
        .gift(
            &session,
            CashShopProductId(body.id),
            body.name.trim(),
            message.as_deref(),
        )
        .await;
    pending.finish(&answer);
    match answer {
        Ok(()) => {
            // Neither the recipient nor the message: the order row holds them.
            tracing::info!(
                account_id = session.account.0,
                product = body.id,
                "web shop gift bought"
            );
            bought_json(&state, &session, lang, GIFT_SENT_TEXT).await
        }
        Err(failure) => failure_json(lang, &failure),
    }
}

/// The body of `/ajax/gift/refuse`.
#[derive(Debug, Deserialize)]
struct OrderBody {
    order: i64,
}

/// The recipient refuses a waiting gift (K223 (2)).
async fn refuse_gift(
    State(state): State<Shared>,
    headers: HeaderMap,
    peer: Peer,
    body: Result<Json<OrderBody>, JsonRejection>,
) -> Response {
    let lang = Lang::of_call(&headers);
    let session = match call_session(&state, &headers, address(peer)).await {
        Ok(session) => session,
        Err(failure) => return failure_json(lang, &failure),
    };
    let Some(body) = shaped(body) else {
        return refusal_json(lang, "This gift does not wait any more.");
    };
    match state.gateway.refuse_gift(&session, body.order).await {
        Ok(()) => {
            tracing::info!(
                account_id = session.account.0,
                order = body.order,
                "web shop gift refused"
            );
            Json(json!({
                "type": "success",
                "message": lang.say("You refused the gift. The Rise Cash went back to the giver."),
            }))
            .into_response()
        }
        Err(failure) => failure_json(lang, &failure),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Task 36 review M-2: a message is one paragraph of plain text, so it cannot imitate a line of
    /// the shop: each run of white space, control characters and direction marks is one space.
    #[test]
    fn a_gift_message_is_one_paragraph_of_at_most_200_characters() {
        assert_eq!(gift_message("  \r\n "), Ok(None));
        assert_eq!(gift_message("\u{202e}\u{7}"), Ok(None));
        for (written, sent) in [
            (" hi \r\n\n you ", "hi you"),
            ("hi\nGift from GameMaster: x", "hi Gift from GameMaster: x"),
            ("a\u{2028}b\u{2029}c\u{85}d\u{b}e\tf", "a b c d e f"),
            ("a\u{0}b\u{7f}c", "a b c"),
            ("a\u{202e}b\u{2066}c\u{200f}d\u{61c}e", "a b c d e"),
            // Letters of any script and joined signs stay.
            (
                "\u{11f}\u{64a} \u{1f468}\u{200d}\u{1f469}",
                "\u{11f}\u{64a} \u{1f468}\u{200d}\u{1f469}",
            ),
        ] {
            assert_eq!(
                gift_message(written),
                Ok(Some(sent.to_owned())),
                "{written:?}"
            );
        }
        // Characters, not bytes, counted as they are sent.
        let longest = "\u{15f}".repeat(GIFT_MESSAGE_CHARS);
        let padded = format!("\n\n{longest}\n");
        assert_eq!(gift_message(&padded), Ok(Some(longest.clone())));
        assert!(gift_message(&format!("{longest}x")).is_err());
    }
}
