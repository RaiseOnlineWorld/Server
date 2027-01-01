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
//!
//! **Support tickets** (K301 (3), K308 (6)): the client's ticket window is a page like this one, with the same
//! session; its pages are served beside the shop at a configured place ([`tickets`], [`ShopState::with_tickets`]).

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
mod requests;
mod script;
mod showroom;
pub mod texts;
mod tickets;
mod windows;

use std::net::IpAddr;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use rand::CryptoRng;
use ro_content::{Content, ContentHandle};
use ro_util::Clock;
use ro_util::credential::SessionKey;
use ro_util::source_limit::SourceRate;
use tower::ServiceExt as _;

use crate::config::LoginLimits;
use crate::places::{ConnectionSlot, count_refused};

pub use assets::ShopAssets;
pub use cart_routes::GIFT_MESSAGE_CHARS;
pub use gateway::{
    OrderGift, ShopFailure, ShopFuture, ShopGateway, ShopOrder, ShopSession, ShopWallet,
    TOTAL_CHANGED_TEXT,
};
pub use pages::MAX_PAGE_TOKENS;
pub use tickets::{DEFAULT_TICKET_PATH, TICKET_BODY_LIMIT_BYTES, TicketPlace, TicketPlaceError};

/// The host name the client's shop URL names (`re-premium.md` B9).
pub const DEFAULT_SHOP_HOST: &str = "shop.riseonlineworld.com";

/// The page's styles, the official ones and ours: a file of their own, so that a page costs a slow
/// reader's connection only what differs from page to page (G-P4-99).
const STYLESHEET_PATH: &str = "/shop.css";

/// Random bytes of a page token.
const PAGE_TOKEN_BYTES: usize = 16;

/// The window of [`LoginLimits::forged_sessions`]. Ten seconds, guessed.
const FORGED_WINDOW: Duration = Duration::from_secs(10);

/// The shop's shared state.
pub struct ShopState {
    host: String,
    gateway: Arc<dyn ShopGateway>,
    /// The content of the start, or the server's current content once [`ShopState::following`] is set.
    content: Arc<Content>,
    /// The server's current content (P9-527): every request reads its products from it, so a GM's edit of a
    /// product reaches the shop with the reload.
    current: Option<ContentHandle>,
    assets: ShopAssets,
    /// [`STYLESHEET_PATH`].
    stylesheet: Bytes,
    rng: Mutex<Box<dyn CryptoRng + Send>>,
    pages: Mutex<pages::Pages>,
    carts: Mutex<cart::Carts>,
    /// The request keys of purchases and gifts (P9-614).
    requests: Mutex<requests::RequestKeys>,
    calls: Arc<calls::CallLimit>,
    /// The pages of each address that named no live session ([`ShopState::open_for`]).
    forged: Mutex<SourceRate>,
    clock: Arc<dyn Clock>,
    /// The support ticket pages, when they are served ([`ShopState::with_tickets`]).
    tickets: Option<tickets::ShopTickets>,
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

fn forged_sessions(limits: &LoginLimits, now: Instant) -> SourceRate {
    let sources = limits.sources.clone();
    SourceRate::new(limits.forged_sessions, FORGED_WINDOW, sources, now)
}

impl ShopState {
    /// The shop of `host`, its world side `gateway`, the content (a snapshot, until [`ShopState::following`]
    /// names the server's current content), the local design folder, the injected RNG of the page tokens and the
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
            current: None,
            stylesheet: Bytes::from(format!(
                "{}\n{}",
                if assets.styles().is_empty() {
                    script::FALLBACK_STYLES
                } else {
                    assets.styles()
                },
                script::OWN_STYLES
            )),
            assets,
            rng: Mutex::new(rng),
            pages: Mutex::new(pages::Pages::default()),
            carts: Mutex::new(cart::Carts::default()),
            requests: Mutex::new(requests::RequestKeys::default()),
            calls: Arc::new(calls::CallLimit::default()),
            forged: Mutex::new(forged_sessions(&LoginLimits::default(), clock.now())),
            clock,
            tickets: None,
        }
    }

    /// The shop that reads its products from the server's current content (P9-527): a reload, a GM's edit of a
    /// product among them, reaches its next request.
    #[must_use]
    pub fn following(mut self, current: ContentHandle) -> Self {
        self.current = Some(current);
        self
    }

    /// The content a request works with: one snapshot, taken once per request (P9-527).
    pub(crate) fn content(&self) -> Arc<Content> {
        self.current
            .as_ref()
            .map_or_else(|| Arc::clone(&self.content), ContentHandle::snapshot)
    }

    /// The shop that also serves the support ticket pages at `place`, on `store` (K308 (6)).
    #[must_use]
    pub fn with_tickets(
        mut self,
        place: TicketPlace,
        store: Arc<dyn crate::support::TicketStore>,
    ) -> Self {
        self.tickets = Some(tickets::ShopTickets::new(place, store));
        self
    }

    /// The shop with the limits per address of `limits` instead of the default ones.
    #[must_use]
    pub fn with_limits(mut self, limits: &LoginLimits) -> Self {
        self.forged = Mutex::new(forged_sessions(limits, self.clock.now()));
        self
    }

    /// The live session a page names. World is asked through a queue it shares with every login, and
    /// anybody can invent a key: an address that named too many sessions that do not exist is not asked
    /// for any more until its window ends.
    async fn open_for(
        &self,
        peer: Option<IpAddr>,
        key: &SessionKey,
        user_id: i64,
    ) -> Result<ShopSession, ShopFailure> {
        let is_held_back =
            peer.is_some_and(|peer| !locked(&self.forged).is_within(peer, self.clock.now()));
        if is_held_back {
            count_refused("shop_sessions");
            return Err(ShopFailure::TooManyCalls);
        }
        let opened = self.open_session(key, user_id, peer).await;
        if let (Err(ShopFailure::SessionRejected), Some(peer)) = (&opened, peer) {
            locked(&self.forged).admit(peer, self.clock.now());
        }
        opened
    }

    /// The gateway's check of a session, with the request's address when the listener gave it: World
    /// answers the session of a GM only at the address of the GM's login, and a request from elsewhere ends
    /// it (K309 (6), [`ShopGateway::open_from`]).
    async fn open_session(
        &self,
        key: &SessionKey,
        user_id: i64,
        peer: Option<IpAddr>,
    ) -> Result<ShopSession, ShopFailure> {
        match peer {
            Some(from) => self.gateway.open_from(key, user_id, from).await,
            None => self.gateway.open(key, user_id).await,
        }
    }

    /// Whether a request's `Host` header names the shop, or the host of its support ticket pages (a port
    /// is ignored, case too).
    pub fn serves(&self, host: Option<&str>) -> bool {
        self.is_shop_host(host)
            || self
                .tickets
                .as_ref()
                .is_some_and(|tickets| tickets.place.is_host(host))
    }

    /// Whether `host` is the shop's own (a port is ignored, case too).
    fn is_shop_host(&self, host: Option<&str>) -> bool {
        host.and_then(|h| h.split(':').next())
            .is_some_and(|name| name.eq_ignore_ascii_case(&self.host))
    }

    /// Whether a request for `path` on `host` goes to the support ticket pages: one for their place, and on
    /// a host of their own every one, so that the shop is not served there.
    fn is_ticket_request(&self, host: Option<&str>, path: &str) -> bool {
        self.tickets.as_ref().is_some_and(|tickets| {
            tickets.place.serves(host, path)
                || (tickets.place.is_host(host) && !self.is_shop_host(host))
        })
    }

    /// The page token of `session`, opened from `from`: the one it has (one per session, so no session can
    /// push out another's, review M-7), else a new one, which keeps `from` (K407 (3), module `pages`).
    fn issue_page(&self, session: SessionKey, user_id: i64, from: Option<IpAddr>) -> String {
        // Drawn before the lookup, so that the lookup and the insert are one step: two first opens of a
        // session at once get the same token (re-review N-5).
        let mut bytes = [0u8; PAGE_TOKEN_BYTES];
        locked(&self.rng).fill_bytes(&mut bytes);
        let drawn: String = bytes.iter().map(|b| format!("{b:02x}")).collect();
        locked(&self.pages).token_for(session, user_id, from, drawn)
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
/// With support ticket pages ([`ShopState::with_tickets`]) a request for their place goes to them instead.
pub fn router(state: Arc<ShopState>) -> Router {
    let shop = handlers::routes()
        .merge(cart_routes::routes())
        .merge(order_routes::routes())
        .merge(showroom::routes())
        .layer(axum::extract::DefaultBodyLimit::max(
            crate::config::BODY_LIMIT_BYTES,
        ))
        .layer(axum::middleware::from_fn(crate::router::request_timeout))
        .layer(axum::middleware::from_fn(protective_headers))
        .with_state(Arc::clone(&state));
    let Some(ticket_pages) = tickets::router(&state) else {
        return shop;
    };
    // A fallback runs for every request, whatever routes the two routers have.
    Router::new().fallback(move |request: Request| {
        let host = request
            .headers()
            .get(header::HOST)
            .and_then(|value| value.to_str().ok());
        let is_ticket = state.is_ticket_request(host, request.uri().path());
        let target = if is_ticket {
            ticket_pages.clone()
        } else {
            shop.clone()
        };
        async move {
            match target.oneshot(request).await {
                Ok(response) => response,
                Err(never) => match never {},
            }
        }
    })
}

/// The Content-Security-Policy of the shop (P9-611): scripts, styles, pictures, fonts and calls from the
/// shop itself only, no plugin, no `<base>`, no frame around it, forms to the shop only. Scripts and styles
/// keep `'unsafe-inline'`: the official page's markup, which the shop copies, calls its script from
/// `onclick` attributes built per product (`shopCartSet(5)`) and hides parts with `style` attributes. A
/// nonce or hash covers no such attribute, and a hash beside `'unsafe-inline'` would switch
/// `'unsafe-inline'` off in a browser of CSP 2 and later, so neither is used. What the policy still stops is
/// any script, picture or call from another host (no outside text leaves through a request) and every
/// other kind of embed; every outside text is escaped as before.
pub const SHOP_CONTENT_POLICY: &str = "default-src 'none'; script-src 'self' 'unsafe-inline'; \
     style-src 'self' 'unsafe-inline'; img-src 'self' data:; font-src 'self' data:; connect-src 'self'; \
     form-action 'self'; frame-ancestors 'none'; base-uri 'none'; object-src 'none'";

/// The headers of every shop answer (review M-2): the page holds a page token, so it is never
/// cached (only a design file that is served says otherwise itself, area review C-1) and never
/// named in a `Referer`; a design file is never sniffed into another type; no
/// page frames the shop; the content policy [`SHOP_CONTENT_POLICY`] (P9-611).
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
    headers.insert(
        header::CONTENT_SECURITY_POLICY,
        HeaderValue::from_static(SHOP_CONTENT_POLICY),
    );
    response
}

/// The answer of a call the shop has no place for (our own text, `guessed`).
const BUSY_TEXT: &str = "The shop is busy. Nothing was bought. Try again in a moment.";

/// The answer to a request for `path` the shop has no place for: 503, and the connection ends. Nothing
/// was asked, and a call of the page's script can read that (N-3, G-P4-98).
pub(crate) fn busy(lang: texts::Lang, path: &str) -> Response {
    let mut busy = if path.starts_with("/ajax/") {
        // Refused before anything was asked: the page's script must read that (N-3).
        let mut refusal = handlers::refusal_json(lang, BUSY_TEXT);
        *refusal.status_mut() = StatusCode::SERVICE_UNAVAILABLE;
        refusal
    } else {
        refuse(StatusCode::SERVICE_UNAVAILABLE, "the shop is busy")
    };
    busy.headers_mut()
        .insert(header::CONNECTION, HeaderValue::from_static("close"));
    busy
}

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
        if let Some(Err(no_place)) = slot.map(|slot| slot.move_to_shop(state.clock.now())) {
            if let Some(refused_since_last_line) = no_place.log {
                tracing::warn!(
                    limit = no_place.limit,
                    refused_since_last_line,
                    "web shop connection limit reached, request refused"
                );
            }
            return busy(
                texts::Lang::of_call(request.headers()),
                request.uri().path(),
            );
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
