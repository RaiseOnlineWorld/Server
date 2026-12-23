//! Our web shop (Phase 4 Task 28, K203, K204; `docs/phase-4/web-shop.md`), served on the login
//! listener for the client's hard-coded host `shop.riseonlineworld.com` (`re-premium.md` B9: the
//! type 4 URL of `GetURLToBrowserByType` is a literal of the client image; the hosts file sends the
//! name to this server, port 443 like the login).
//!
//! **Session.** The client opens `/?session_key=…&user_id=…`. Nothing in the URL is trusted: the key
//! must name a live login session ([`ShopGateway::open`]) whose account is `user_id` and whose
//! character is in the game. The page then gets a page token of its own (random, in memory only),
//! which every later request carries in the `token` header; each request checks the session again.
//! No session key, page token or order token ever reaches a log line (R-SEC-1).
//!
//! **Design.** The page is our own template ([`page`]) with the official shop's class names; the
//! official styles, scripts' pictures and product pictures are read at run time from a configured
//! local folder ([`assets`]: by default the git-ignored copy `docs/research/shop`), never from the
//! repository. The products come from `content.cash_shop_*`.
//!
//! **Orders.** A purchase lands in the orders box (K204 (4)); the box lists the account's orders
//! with, for a waiting one, the order token the page hands the game: the page posts
//! `OnInterfaceEvent("gameinventory", {ID, HASH, SECRET})` and the client calls
//! `ServerSendWebShop(ID, HASH, SECRET)`. The page learns the outcome by reading the box again. Several
//! chosen orders are sent one after the other: the next only once the box shows the one before as
//! delivered, since the game carries out one exchange of a character at a time.
//!
//! **Cart and gifts** (Phase 4 Task 36, K212): the cart is server memory ([`cart`]); a gift is an order
//! the buyer pays and the recipient's account gets in its box, bought as one or given away while it
//! waits in the buyer's own ([`order_routes`]). `docs/phase-4/shop-reference.md` compares the windows
//! with the official shop's.

mod answer;
pub mod assets;
pub mod calls;
pub mod cart;
mod cart_routes;
mod gateway;
mod handlers;
mod icons;
mod order_routes;
pub mod page;
mod pages;
mod script;
pub mod texts;
mod windows;

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use axum::Router;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rand::CryptoRng;
use ro_content::Content;
use ro_util::Clock;
use ro_util::credential::SessionKey;
use tower::ServiceExt as _;

use crate::places::ConnectionSlot;

pub use assets::ShopAssets;
pub use cart_routes::GIFT_MESSAGE_CHARS;
pub use gateway::{
    OrderGift, ShopFailure, ShopFuture, ShopGateway, ShopOrder, ShopSession, ShopWallet,
};
pub use pages::MAX_PAGE_TOKENS;

/// The host name the client's shop URL names (`re-premium.md` B9).
pub const DEFAULT_SHOP_HOST: &str = "shop.riseonlineworld.com";

/// Random bytes of a page token.
const PAGE_TOKEN_BYTES: usize = 16;

/// The shop's shared state.
pub struct ShopState {
    host: String,
    gateway: Arc<dyn ShopGateway>,
    content: Arc<Content>,
    assets: ShopAssets,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    pages: Mutex<pages::Pages>,
    carts: Mutex<cart::Carts>,
    calls: Arc<calls::CallLimit>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for ShopState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ShopState")
            .field("host", &self.host)
            .field("assets", &self.assets)
            .finish_non_exhaustive()
    }
}

fn locked<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl ShopState {
    /// The shop of `host`, its world side `gateway`, the content (a snapshot: a content reload needs a
    /// restart of the shop), the local design folder, the injected RNG of the page tokens and the
    /// injected clock of the call limit (R-ARCH-8).
    pub fn new(
        host: String,
        gateway: Arc<dyn ShopGateway>,
        content: Arc<Content>,
        assets: ShopAssets,
        rng: Box<dyn CryptoRng + Send>,
        clock: Arc<dyn Clock>,
    ) -> Self {
        Self {
            host,
            gateway,
            content,
            assets,
            rng: Mutex::new(rng),
            pages: Mutex::new(pages::Pages::default()),
            carts: Mutex::new(cart::Carts::default()),
            calls: Arc::new(calls::CallLimit::default()),
            clock,
        }
    }

    /// Whether a request's `Host` header names the shop (a port is ignored, case too).
    pub fn serves(&self, host: Option<&str>) -> bool {
        host.and_then(|h| h.split(':').next())
            .is_some_and(|name| name.eq_ignore_ascii_case(&self.host))
    }

    /// The page token of `session`: the one it has (one per session, so no session can push out
    /// another's, review M-7), else a new one.
    fn issue_page(&self, session: SessionKey, user_id: i64) -> String {
        // Drawn before the lookup, so that the lookup and the insert are one step: two first opens of a
        // session at once get the same token (re-review N-5).
        let mut bytes = [0u8; PAGE_TOKEN_BYTES];
        locked(&self.rng).fill_bytes(&mut bytes);
        let drawn: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        locked(&self.pages).token_for(session, user_id, drawn)
    }

    /// Counts a call of the account `user_id`, which runs until the answer is dropped.
    fn begin_call(&self, user_id: i64) -> Result<calls::RunningCall, ShopFailure> {
        self.calls
            .begin(user_id, self.clock.now())
            .ok_or(ShopFailure::TooManyCalls)
    }
}

/// The shop's router (its own paths; [`by_host`] sends it the requests of the shop's host).
///
/// The same bounds as the login's own routes (review I-1): bodies over the body limit are refused,
/// and a request not answered within the request timeout (a stalled body, a slow World) gets 408
/// and its connection closed. The connections themselves have places apart from the login's
/// ([`by_host`]) and end when the client does not read (`serve.rs`).
/// Every answer carries [`protective_headers`].
pub fn router(state: Arc<ShopState>) -> Router {
    handlers::routes()
        .merge(cart_routes::routes())
        .merge(order_routes::routes())
        .layer(axum::extract::DefaultBodyLimit::max(
            crate::config::BODY_LIMIT_BYTES,
        ))
        .layer(axum::middleware::from_fn(crate::router::request_timeout))
        .layer(axum::middleware::from_fn(protective_headers))
        .with_state(state)
}

/// The headers of every shop answer (review M-2): the page holds a page token, so it is never
/// cached (only a design file that is served says otherwise itself, area review C-1) and never
/// named in a `Referer`; a design file is never sniffed into another type; no
/// page frames the shop.
async fn protective_headers(request: Request, next: Next) -> Response {
    let mut response = next.run(request).await;
    let headers = response.headers_mut();
    headers
        .entry(header::CACHE_CONTROL)
        .or_insert(HeaderValue::from_static("no-store"));
    headers.insert(
        header::REFERRER_POLICY,
        HeaderValue::from_static("no-referrer"),
    );
    headers.insert(
        header::X_CONTENT_TYPE_OPTIONS,
        HeaderValue::from_static("nosniff"),
    );
    headers.insert(header::X_FRAME_OPTIONS, HeaderValue::from_static("DENY"));
    response
}

/// The answer of a call the shop has no place for (our own text, `guessed`).
const BUSY_TEXT: &str = "The shop is busy. Nothing was bought. Try again in a moment.";

/// Middleware of the login router: a request whose `Host` names the shop goes to `shop`. Its
/// connection first moves to the shop's own places; without a free one the answer is 503 and the
/// connection ends (area review C-1).
pub async fn by_host(
    State((state, shop)): State<(Arc<ShopState>, Router)>,
    request: Request,
    next: Next,
) -> Response {
    let host = request
        .headers()
        .get(header::HOST)
        .and_then(|value| value.to_str().ok());
    if state.serves(host) {
        let slot = request.extensions().get::<Arc<ConnectionSlot>>();
        if slot.is_some_and(|slot| !slot.move_to_shop()) {
            tracing::warn!("web shop connection limit reached, request refused");
            let mut busy = if request.uri().path().starts_with("/ajax/") {
                // Refused before anything was asked: the page's script must read that (N-3).
                let mut refusal =
                    handlers::refusal_json(texts::Lang::of_call(request.headers()), BUSY_TEXT);
                *refusal.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
                refusal
            } else {
                refuse(StatusCode::SERVICE_UNAVAILABLE, "the shop is busy")
            };
            busy.headers_mut()
                .insert(header::CONNECTION, HeaderValue::from_static("close"));
            return busy;
        }
        match shop.oneshot(request).await {
            Ok(response) => response,
            Err(never) => match never {},
        }
    } else {
        next.run(request).await
    }
}

/// A response that refuses with `status` and a short static text.
pub(crate) fn refuse(status: StatusCode, text: &'static str) -> Response {
    (status, text).into_response()
}
