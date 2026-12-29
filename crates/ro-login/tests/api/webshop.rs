//! The web shop's HTTP side (Phase 4 Task 28): the session checks, the page token, the purchase and
//! the orders box answers, the host dispatch, and no session key or token in a log line.

use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{Method, Request, StatusCode, header};
use axum::{Extension, Router};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::test_support::ContentBuilder;
use ro_content::{CashShopItem, CashShopLimits, CashShopProduct, CashShopProductId};
use ro_login::webshop::cart::CartLine;
use ro_login::webshop::{
    ShopAssets, ShopFailure, ShopFuture, ShopGateway, ShopOrder, ShopSession, ShopState, ShopWallet,
};
use ro_protocol::enums::{CashShopCategory, CashShopCurrency};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ItemId, ManualClock};
use serde_json::Value;
use tower::ServiceExt as _;

/// A test session key (not a credential: the fake gateway's own).
pub const KEY: &str = "00aa11bb22cc33dd44ee";
pub const USER: i64 = 7;
/// The product whose purchase the fake gateway answers with an unknown outcome.
const LOST: i32 = 55;

pub struct Fake {
    /// The shop's clock.
    pub clock: Arc<ManualClock>,
    /// What World says of the session [`KEY`]; `None`: it is live and its character is in the game.
    pub session: Mutex<Option<ShopFailure>>,
    pub cash: Mutex<i64>,
    /// The products of every single purchase asked for (P9-614).
    pub buys: Mutex<Vec<i32>>,
    pub orders: Mutex<Vec<ShopOrder>>,
    /// The carts asked for, as (product, quantity).
    pub carts: Mutex<Vec<Vec<(i32, u16)>>>,
    /// What the next cart purchase answers, after its tasks yielded once.
    pub cart_answer: Mutex<Option<ShopFailure>>,
    /// The next cart purchase gets no answer from the database.
    pub stuck: Mutex<bool>,
    /// The gifts asked for: product, recipient, message.
    pub gifts: Mutex<Vec<(i32, String, Option<String>)>>,
    /// The gifts refused, by order.
    pub refused: Mutex<Vec<i64>>,
    /// The waiting orders given away: order, recipient, message.
    pub given: Mutex<Vec<(i64, String, Option<String>)>>,
    /// The hearts, in the order they were set.
    pub hearts: Mutex<Vec<i32>>,
    /// What the next order given away answers.
    pub given_answer: Mutex<Option<ShopFailure>>,
    /// The addresses the shop named with its session checks (K309 (6)).
    pub froms: Mutex<Vec<IpAddr>>,
    /// The address of a GM's login: a check from another ends the session, as World does (K309 (6)).
    pub home: Mutex<Option<IpAddr>>,
    /// The address of a player's login: a check from another is refused and the session goes on, as World
    /// does at the web shop (K407 (3)).
    pub player_home: Mutex<Option<IpAddr>>,
}

impl Default for Fake {
    fn default() -> Self {
        Self {
            clock: Arc::new(ManualClock::new(0)),
            session: Mutex::default(),
            cash: Mutex::default(),
            buys: Mutex::default(),
            orders: Mutex::default(),
            carts: Mutex::default(),
            cart_answer: Mutex::default(),
            stuck: Mutex::default(),
            gifts: Mutex::default(),
            refused: Mutex::default(),
            given: Mutex::default(),
            given_answer: Mutex::default(),
            hearts: Mutex::default(),
            froms: Mutex::default(),
            home: Mutex::default(),
            player_home: Mutex::default(),
        }
    }
}

impl ShopGateway for Fake {
    fn open<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>> {
        let failure = self.session.lock().unwrap().clone();
        Box::pin(async move {
            if let Some(failure) = failure {
                return Err(failure);
            }
            if session.as_str() == KEY && user_id == USER {
                Ok(ShopSession {
                    session: session.clone(),
                    account: AccountId(USER),
                    character: CharacterId(70),
                })
            } else {
                Err(ShopFailure::SessionRejected)
            }
        })
    }
    fn open_from<'a>(
        &'a self,
        session: &'a SessionKey,
        user_id: i64,
        from: IpAddr,
    ) -> ShopFuture<'a, Result<ShopSession, ShopFailure>> {
        self.froms.lock().unwrap().push(from);
        if self.home.lock().unwrap().is_some_and(|home| home != from) {
            *self.session.lock().unwrap() = Some(ShopFailure::SessionRejected);
            return Box::pin(async { Err(ShopFailure::SessionRejected) });
        }
        if self
            .player_home
            .lock()
            .unwrap()
            .is_some_and(|home| home != from)
        {
            return Box::pin(async { Err(ShopFailure::SessionRejected) });
        }
        self.open(session, user_id)
    }
    fn balance<'a>(&'a self, _: &'a ShopSession) -> ShopFuture<'a, Result<i64, ShopFailure>> {
        let cash = *self.cash.lock().unwrap();
        Box::pin(async move { Ok(cash) })
    }
    fn wallet<'a>(&'a self, _: &'a ShopSession) -> ShopFuture<'a, Result<ShopWallet, ShopFailure>> {
        let orders = self.orders.lock().unwrap();
        let waiting = orders.iter().filter(|o| o.secret.is_some()).count();
        let wallet = ShopWallet {
            cash: *self.cash.lock().unwrap(),
            waiting: i64::try_from(waiting).unwrap(),
            premium_days: 12,
        };
        Box::pin(async move { Ok(wallet) })
    }
    fn orders<'a>(
        &'a self,
        _: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<ShopOrder>, ShopFailure>> {
        let orders = self.orders.lock().unwrap().clone();
        Box::pin(async move { Ok(orders) })
    }
    fn buy<'a>(
        &'a self,
        _: &'a ShopSession,
        product: CashShopProductId,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        self.buys.lock().unwrap().push(product.0);
        Box::pin(async move {
            let mut cash = self.cash.lock().unwrap();
            if product.0 == LOST {
                return Err(ShopFailure::OutcomeUnknown);
            }
            if product.0 != 54 {
                return Err(ShopFailure::Refused("This product is not on sale."));
            }
            if *cash < 500 {
                return Err(ShopFailure::Refused("You do not have enough Rise Cash."));
            }
            *cash -= 500;
            self.orders.lock().unwrap().push(ShopOrder {
                order: 1,
                product,
                reward: None,
                premium: None,
                hash: product.0.to_string(),
                price: 500,
                currency: CashShopCurrency::RiseCash,
                ordered_at: jiff::Timestamp::UNIX_EPOCH,
                delivered_at: None,
                refused: false,
                secret: Some("ab".repeat(32)),
                gift: None,
            });
            Ok(())
        })
    }
    fn buy_cart<'a>(
        &'a self,
        _: &'a ShopSession,
        lines: &'a [CartLine],
        _confirmed: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        let asked = lines.iter().map(|l| (l.product.0, l.quantity)).collect();
        self.carts.lock().unwrap().push(asked);
        Box::pin(async move {
            // Another request may run while this one waits for the database.
            tokio::task::yield_now().await;
            if *self.stuck.lock().unwrap() {
                std::future::pending::<()>().await;
            }
            match self.cart_answer.lock().unwrap().take() {
                Some(failure) => Err(failure),
                None => Ok(()),
            }
        })
    }
    fn gift<'a>(
        &'a self,
        _: &'a ShopSession,
        product: CashShopProductId,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        self.gifts.lock().unwrap().push((
            product.0,
            recipient.to_owned(),
            message.map(str::to_owned),
        ));
        Box::pin(async { Ok(()) })
    }
    fn refuse_gift<'a>(
        &'a self,
        _: &'a ShopSession,
        order: i64,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        let is_known = order == 7;
        if is_known {
            self.refused.lock().unwrap().push(order);
        }
        Box::pin(async move {
            is_known
                .then_some(())
                .ok_or(ShopFailure::Refused("This gift does not wait any more."))
        })
    }
    fn favourites<'a>(
        &'a self,
        _: &'a ShopSession,
    ) -> ShopFuture<'a, Result<Vec<CashShopProductId>, ShopFailure>> {
        let hearts = self.hearts.lock().unwrap().clone();
        Box::pin(async move { Ok(hearts.into_iter().map(CashShopProductId).collect()) })
    }
    fn set_favourite<'a>(
        &'a self,
        _: &'a ShopSession,
        product: CashShopProductId,
        marked: bool,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        let mut hearts = self.hearts.lock().unwrap();
        hearts.retain(|id| *id != product.0);
        if marked {
            hearts.push(product.0);
        }
        Box::pin(async { Ok(()) })
    }
    fn gift_order<'a>(
        &'a self,
        _: &'a ShopSession,
        order: i64,
        recipient: &'a str,
        message: Option<&'a str>,
    ) -> ShopFuture<'a, Result<(), ShopFailure>> {
        self.given
            .lock()
            .unwrap()
            .push((order, recipient.to_owned(), message.map(str::to_owned)));
        let answer = self.given_answer.lock().unwrap().take();
        Box::pin(async move { answer.map_or(Ok(()), Err) })
    }
}

pub fn product() -> CashShopProduct {
    CashShopProduct {
        id: CashShopProductId(54),
        name: "Kitty <Siamese>".to_owned(),
        description: "Cute".to_owned(),
        price: 500,
        currency: CashShopCurrency::RiseCash,
        old_price: None,
        stock: None,
        limits: CashShopLimits::default(),
        is_on_sale: true,
        is_giftable: true,
        sort_order: 0,
        categories: vec![(CashShopCategory::Pets, 0)],
        images: vec!["a7-6-min.png".to_owned()],
        items: vec![CashShopItem {
            item: ItemId(1),
            count: 1,
            use_count: None,
            duration_hours: None,
            bound_hours: 0,
            is_tradable: true,
            is_sellable: true,
            is_bankable: true,
        }],
        premiums: Vec::new(),
    }
}

pub fn shop(cash: i64) -> (Arc<ShopState>, Arc<Fake>) {
    shop_of(cash, vec![product()])
}

pub fn shop_of(cash: i64, products: Vec<CashShopProduct>) -> (Arc<ShopState>, Arc<Fake>) {
    let content = products
        .into_iter()
        .fold(
            ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap()),
            ContentBuilder::cash_shop_product,
        )
        .build()
        .unwrap();
    let fake = Arc::new(Fake {
        cash: Mutex::new(cash),
        ..Fake::default()
    });
    let state = Arc::new(ShopState::new(
        "shop.riseonlineworld.com".to_owned(),
        Arc::clone(&fake) as Arc<dyn ShopGateway>,
        Arc::new(content),
        ShopAssets::none(),
        Box::new(StdRng::seed_from_u64(5)),
        Arc::clone(&fake.clock) as Arc<dyn Clock>,
    ));
    (state, fake)
}

pub async fn call(
    app: &Router,
    method: Method,
    uri: &str,
    token: Option<&str>,
    body: &str,
) -> (StatusCode, String) {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::HOST, "shop.riseonlineworld.com")
        .header("lang", "en")
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(token) = token {
        request = request.header("token", token);
    }
    let response = app
        .clone()
        .oneshot(request.body(Body::from(body.to_owned())).unwrap())
        .await
        .unwrap();
    let status = response.status();
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    (status, String::from_utf8(bytes.to_vec()).unwrap())
}

pub fn page_token(html: &str) -> String {
    let start = html.find(r#"<meta name="token" content=""#).unwrap() + 28;
    html[start..start + 32].to_owned()
}

#[tokio::test]
async fn nothing_in_the_url_is_trusted() {
    let (state, _) = shop(0);
    let app = ro_login::webshop::router(state);
    let cases = [
        "/",
        "/?user_id=7",
        &format!("/?session_key={KEY}"),
        &format!("/?session_key={KEY}&user_id=8"),
        "/?session_key=ffffffffffffffffffff&user_id=7",
        &format!("/?session_key={KEY}x&user_id=7"),
        "/?session_key=a%20b&user_id=7",
        "/?token=0123456789abcdef0123456789abcdef",
    ];
    // Vacuum guard: every forged form is tried.
    assert_eq!(cases.len(), 8);
    for uri in cases {
        let (status, _) = call(&app, Method::GET, uri, None, "").await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{uri}");
    }
    let (status, _) = call(
        &app,
        Method::POST,
        "/ajax/orders",
        Some("0123456789abcdef0123456789abcdef"),
        "{}",
    )
    .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = call(&app, Method::POST, "/ajax/orders", None, "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
}

/// Phase 8 Task 4: invented session keys stop asking World after a hundred in ten seconds; a player at
/// another address still gets the page, and the first address again when its window is over.
#[tokio::test]
async fn invented_sessions_of_one_address_stop_asking_world() {
    let (state, fake) = shop(700);
    let router = ro_login::webshop::router(state);
    let from = |last: u8| {
        let peer = SocketAddr::from(([203, 0, 113, last], 40_000));
        router.clone().layer(Extension(ConnectInfo(peer)))
    };
    let (stranger, player) = (from(7), from(8));
    let forged = "/?session_key=ffffffffffffffffffff&user_id=7";
    let live = format!("/?session_key={KEY}&user_id={USER}");
    let allowed = ro_login::LoginLimits::default().forged_sessions;
    for _ in 0..allowed {
        let (status, _) = call(&stranger, Method::GET, forged, None, "").await;
        assert_eq!(status, StatusCode::FORBIDDEN);
    }
    for uri in [forged, &live] {
        let (status, _) = call(&stranger, Method::GET, uri, None, "").await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "World is not asked");
    }
    let (status, _) = call(&player, Method::GET, &live, None, "").await;
    assert_eq!(status, StatusCode::OK);
    fake.clock.advance(Duration::from_secs(10));
    let (status, _) = call(&stranger, Method::GET, &live, None, "").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn a_live_session_gets_the_page_and_buys_into_the_orders_box() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let (status, html) = call(
        &app,
        Method::GET,
        &format!("/?session_key={KEY}&user_id={USER}"),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(
        html.contains("Kitty &lt;Siamese&gt;"),
        "the name is escaped"
    );
    assert!(html.contains("/images/a7-6-min.png"));
    assert!(
        !html.contains(KEY),
        "the session key never reaches the page"
    );
    let token = page_token(&html);
    // The page token opens the other pages.
    let (status, pets) = call(&app, Method::GET, &format!("/pets?token={token}"), None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(pets.contains("product-54"));
    let (status, costumes) = call(
        &app,
        Method::GET,
        &format!("/costumes?token={token}"),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert!(!costumes.contains("product-54"));
    // A purchase.
    let (status, body) = call(
        &app,
        Method::POST,
        "/ajax/buy",
        Some(&token),
        r#"{"id":54}"#,
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["type"], "success");
    assert_eq!(answer["balance"], 200);
    // The last coin is short now: refused with the gateway's text.
    let (_, body) = call(
        &app,
        Method::POST,
        "/ajax/buy",
        Some(&token),
        r#"{"id":54}"#,
    )
    .await;
    let refused: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(refused["type"], "error");
    assert_eq!(refused["message"], "You do not have enough Rise Cash.");
    assert_eq!(*fake.cash.lock().unwrap(), 200);
    // The box lists the order with its token.
    let (_, body) = call(&app, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    let orders: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(orders["orders"].as_array().map(Vec::len), Some(1));
    assert_eq!(orders["orders"][0]["order"], 1);
    assert_eq!(orders["orders"][0]["delivered"], false);
    assert_eq!(
        orders["orders"][0]["secret"].as_str().map(str::len),
        Some(64)
    );
}

#[tokio::test]
async fn only_the_shop_host_reaches_the_shop_and_paths_cannot_leave_the_design_folder() {
    let (state, _) = shop(0);
    let shop_router = ro_login::webshop::router(Arc::clone(&state));
    let login = Router::new()
        .fallback(|| async { (StatusCode::IM_A_TEAPOT, "login") })
        .layer(axum::middleware::from_fn_with_state(
            (Arc::clone(&state), shop_router.clone()),
            ro_login::webshop::by_host,
        ));
    for (host, expected) in [
        ("shop.riseonlineworld.com", StatusCode::FORBIDDEN),
        ("SHOP.riseonlineworld.com:443", StatusCode::FORBIDDEN),
        ("login.riseonlineworld.com", StatusCode::IM_A_TEAPOT),
        ("shop.riseonlineworld.com.evil", StatusCode::IM_A_TEAPOT),
    ] {
        let response = login
            .clone()
            .oneshot(
                Request::builder()
                    .uri("/")
                    .header(header::HOST, host)
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        assert_eq!(response.status(), expected, "{host}");
    }
    for uri in [
        "/images/..%2F..%2Fsecret",
        "/assets/../x",
        "/images/a7-6-min.png",
    ] {
        let (status, _) = call(&shop_router, Method::GET, uri, None, "").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
    }
}

// ---------------------------------------------------------------- Task 28 fix round 1

/// A log writer that keeps every byte.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[tokio::test(start_paused = true)]
async fn a_stalled_body_on_the_shop_host_is_answered_408_within_the_request_timeout() {
    use futures::StreamExt as _;
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    let body = futures::stream::once(async {
        Ok::<_, std::io::Error>(axum::body::Bytes::from_static(b"{"))
    })
    .chain(futures::stream::pending());
    let request = Request::builder()
        .method(Method::POST)
        .uri("/ajax/buy")
        .header(header::HOST, "shop.riseonlineworld.com")
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::CONTENT_LENGTH, "16000")
        .body(Body::from_stream(body))
        .unwrap();
    let started = tokio::time::Instant::now();
    let response = app.oneshot(request).await.unwrap();
    assert_eq!(started.elapsed(), ro_login::config::REQUEST_TIMEOUT);
    assert_eq!(response.status(), StatusCode::REQUEST_TIMEOUT);
    assert_eq!(response.headers().get(header::CONNECTION).unwrap(), "close");
}

#[tokio::test]
async fn every_shop_answer_carries_the_protective_headers() {
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    for uri in [
        "/",
        &format!("/?session_key={KEY}&user_id={USER}"),
        "/images/x.png",
    ] {
        let response = app
            .clone()
            .oneshot(
                Request::builder()
                    .uri(uri)
                    .header(header::HOST, "shop.riseonlineworld.com")
                    .body(Body::empty())
                    .unwrap(),
            )
            .await
            .unwrap();
        let h = response.headers();
        assert_eq!(h.get(header::CACHE_CONTROL).unwrap(), "no-store", "{uri}");
        assert_eq!(
            h.get(header::REFERRER_POLICY).unwrap(),
            "no-referrer",
            "{uri}"
        );
        assert_eq!(
            h.get(header::X_CONTENT_TYPE_OPTIONS).unwrap(),
            "nosniff",
            "{uri}"
        );
        assert_eq!(h.get(header::X_FRAME_OPTIONS).unwrap(), "DENY", "{uri}");
        // P9-611: the shop's content policy on every answer.
        assert_eq!(
            h.get(header::CONTENT_SECURITY_POLICY).unwrap(),
            ro_login::webshop::SHOP_CONTENT_POLICY,
            "{uri}"
        );
    }
    // Nothing from another host, no frame, no base; and no nonce or hash, which would switch off the
    // `'unsafe-inline'` the page's `onclick` attributes need.
    let policy = ro_login::webshop::SHOP_CONTENT_POLICY;
    for part in [
        "default-src 'none'",
        "connect-src 'self'",
        "frame-ancestors 'none'",
        "base-uri 'none'",
        "object-src 'none'",
        "form-action 'self'",
    ] {
        assert!(policy.contains(part), "vacuum guard: {part}");
    }
    assert!(!policy.contains("'nonce-") && !policy.contains("'sha") && !policy.contains('*'));
}

#[tokio::test]
async fn the_design_folder_serves_its_own_files_and_nothing_outside_it() {
    let root = tempfile::tempdir().unwrap();
    let base = root.path().join("shop");
    std::fs::create_dir_all(base.join("images/products")).unwrap();
    std::fs::create_dir_all(base.join("design/site/imgs")).unwrap();
    std::fs::write(base.join("images/products/a.png"), b"product picture").unwrap();
    std::fs::write(base.join("design/site/imgs/b.png"), b"site picture").unwrap();
    std::fs::write(root.path().join("secret.txt"), b"outside").unwrap();
    std::fs::write(base.join("secret.txt"), b"beside").unwrap();
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .build()
        .unwrap();
    let state = Arc::new(ShopState::new(
        "shop.riseonlineworld.com".to_owned(),
        Arc::new(Fake::default()) as Arc<dyn ShopGateway>,
        Arc::new(content),
        ShopAssets::load(base),
        Box::new(StdRng::seed_from_u64(5)),
        Arc::new(ManualClock::new(0)),
    ));
    let app = ro_login::webshop::router(state);
    let (status, body) = call(&app, Method::GET, "/images/a.png", None, "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "product picture"));
    let (status, body) = call(&app, Method::GET, "/imgs/b.png", None, "").await;
    assert_eq!((status, body.as_str()), (StatusCode::OK, "site picture"));
    // G-P4-99: the styles are one file, not a part of every page.
    let (status, body) = call(&app, Method::GET, "/shop.css", None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(body.contains(".imodal-container,"), "our own styles");
    let escapes = [
        "/images/..%2F..%2Fsecret.txt",
        "/images/..%2F..%2F..%2Fsecret.txt",
        "/imgs/..%2F..%2F..%2Fsecret.txt",
        "/assets/..%2F..%2F..%2Fsecret.txt",
        "/images/%2E%2E/%2E%2E/secret.txt",
        "/images/..%5C..%5Csecret.txt",
    ];
    // Vacuum guard: every escape is tried.
    assert_eq!(escapes.len(), 6);
    for uri in escapes {
        let (status, body) = call(&app, Method::GET, uri, None, "").await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}: {body}");
    }
}

#[tokio::test]
async fn no_session_key_page_token_or_order_token_reaches_a_log_line() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let (_, html) = call(
        &app,
        Method::GET,
        &format!("/?session_key={KEY}&user_id={USER}"),
        None,
        "",
    )
    .await;
    let token = page_token(&html);
    call(
        &app,
        Method::POST,
        "/ajax/buy",
        Some(&token),
        r#"{"id":54}"#,
    )
    .await;
    // A gift (Task 36 review M-4): neither the names nor the message is logged.
    let (recipient, message) = ("Gizli_Alici", "a private birthday wish");
    let gift = format!(r#"{{"id":54,"name":"{recipient}","message":"{message}"}}"#);
    call(&app, Method::POST, "/ajax/gift", Some(&token), &gift).await;
    assert_eq!(
        *fake.gifts.lock().unwrap(),
        [(54, recipient.to_owned(), Some(message.to_owned()))],
        "vacuum guard: the gift was bought"
    );
    let given = format!(r#"{{"order":1,"name":"{recipient}","message":"{message}"}}"#);
    call(
        &app,
        Method::POST,
        "/ajax/orders/gift",
        Some(&token),
        &given,
    )
    .await;
    assert_eq!(fake.given.lock().unwrap().len(), 1, "vacuum guard");
    let (_, orders) = call(&app, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    let secret = "ab".repeat(32);
    assert!(
        orders.contains(&secret),
        "vacuum guard: the order token was served"
    );
    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    // Vacuum guard: the purchase was logged.
    assert!(log.contains("web shop purchase"), "{log}");
    assert!(log.contains("web shop gift bought"), "{log}");
    assert!(log.contains("web shop order given away"), "{log}");
    for needle in [KEY, token.as_str(), secret.as_str(), recipient, message] {
        assert!(!log.contains(needle), "a secret reached the log");
    }
}

#[tokio::test]
async fn a_session_keeps_one_page_token_so_it_cannot_push_out_another_sessions() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let open = format!("/?session_key={KEY}&user_id={USER}");
    let (_, first) = call(&app, Method::GET, &open, None, "").await;
    let token = page_token(&first);
    for _ in 0..(ro_login::webshop::MAX_PAGE_TOKENS + 10) {
        // One page a second stays below the call limit.
        fake.clock.advance(std::time::Duration::from_secs(1));
        let (_, again) = call(&app, Method::GET, &open, None, "").await;
        assert_eq!(page_token(&again), token);
    }
    let (status, _) = call(&app, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn the_page_posts_no_ready_event_with_data() {
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    let (status, html) = call(
        &app,
        Method::GET,
        &format!("/?session_key={KEY}&user_id={USER}"),
        None,
        "",
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    // Vacuum guard: the bridge is there.
    assert!(html.contains("ue.interface.broadcast"));
    assert_eq!(html.matches(".broadcast(").count(), 1);
    assert!(html.contains(".broadcast('gameinventory', "));
}

/// Review M-7: the page has the function the client hands the game's answer to
/// (`ue.interface.withdrawStatus("{ID}|{text}|{code}")`), with a text for every code the server sends.
#[tokio::test]
async fn the_page_reads_the_games_answer_to_a_send() {
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    let uri = format!("/?session_key={KEY}&user_id={USER}");
    let (status, html) = call(&app, Method::GET, &uri, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(html.matches("ue.interface.withdrawStatus=").count(), 1);
    use ro_protocol::facts;
    for code in [
        facts::UDP_WEB_SHOP_SEND_RESULT_SENT,
        facts::UDP_WEB_SHOP_SEND_RESULT_NOT_IN_GAME,
        facts::UDP_WEB_SHOP_SEND_RESULT_NO_ROOM,
        facts::UDP_WEB_SHOP_SEND_RESULT_TOO_HEAVY,
    ] {
        assert_eq!(html.matches(&format!("'{code}':'")).count(), 1, "{code}");
    }
}

/// Re-review R1-M-1: a purchase whose outcome is not known is not told as refused; the page names
/// the orders box.
#[tokio::test]
async fn an_unknown_purchase_outcome_points_to_the_orders_box() {
    let (state, _) = shop(700);
    let app = ro_login::webshop::router(state);
    let (_, html) = call(
        &app,
        Method::GET,
        &format!("/?session_key={KEY}&user_id={USER}&lang=en"),
        None,
        "",
    )
    .await;
    let token = page_token(&html);
    let (status, body) = call(
        &app,
        Method::POST,
        "/ajax/buy",
        Some(&token),
        &format!(r#"{{"id":{LOST}}}"#),
    )
    .await;
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let answer: Value = serde_json::from_str(&body).unwrap();
    assert_eq!(answer["type"], "error");
    let text = "Your purchase was not confirmed. Look in your orders box before you buy again.";
    assert_eq!(answer["message"], text);
    // The page says the same when no answer arrives (the request timeout, a lost connection).
    assert!(html.contains(": T.unconfirmed);"));
    assert!(html.contains(&format!(r#""unconfirmed":"{text}""#)));
}

// ---------------------------------------------------------------- Phase 4 area review (process)

/// A design folder with the picture `a.png` and what `more` writes into the picture folder.
fn picture_shop(more: impl FnOnce(&std::path::Path)) -> (Router, tempfile::TempDir) {
    let root = tempfile::tempdir().unwrap();
    let pictures = root.path().join("images/products");
    std::fs::create_dir_all(&pictures).unwrap();
    std::fs::write(pictures.join("a.png"), b"original").unwrap();
    more(&pictures);
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .build()
        .unwrap();
    let state = Arc::new(ShopState::new(
        "shop.riseonlineworld.com".to_owned(),
        Arc::new(Fake::default()) as Arc<dyn ShopGateway>,
        Arc::new(content),
        ShopAssets::load(root.path().to_owned()),
        Box::new(StdRng::seed_from_u64(5)),
        Arc::new(ManualClock::new(0)),
    ));
    (ro_login::webshop::router(state), root)
}

async fn picture(app: &Router, uri: &str) -> axum::response::Response {
    app.clone()
        .oneshot(Request::builder().uri(uri).body(Body::empty()).unwrap())
        .await
        .unwrap()
}

/// C-1: a picture is a public file and may be cached; a missing one is not.
#[tokio::test]
async fn a_picture_may_be_cached_and_a_refusal_may_not() {
    let (app, _root) = picture_shop(|_| ());
    let found = picture(&app, "/images/a.png").await;
    assert_eq!(found.status(), StatusCode::OK);
    let cached = found.headers().get(header::CACHE_CONTROL).unwrap();
    assert_eq!(cached, "public, max-age=86400");
    assert_eq!(found.headers().get(header::CONTENT_LENGTH).unwrap(), "8");
    let missing = picture(&app, "/images/b.png").await;
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let not_cached = missing.headers().get(header::CACHE_CONTROL).unwrap();
    assert_eq!(not_cached, "no-store");
}

/// C-1: a large picture leaves in chunks, never as one buffer, and one above the cap is not served.
#[tokio::test]
async fn a_picture_is_streamed_in_chunks_up_to_the_size_cap() {
    use futures::StreamExt as _;
    use ro_login::webshop::assets::{CHUNK_BYTES, MAX_FILE_BYTES};
    let sized = |path: std::path::PathBuf, bytes: u64| {
        std::fs::File::create(path).unwrap().set_len(bytes).unwrap();
    };
    let (app, _root) = picture_shop(|dir| {
        sized(dir.join("largest.png"), MAX_FILE_BYTES);
        sized(dir.join("too-large.png"), MAX_FILE_BYTES + 1);
    });
    let refused = picture(&app, "/images/too-large.png").await;
    assert_eq!(refused.status(), StatusCode::NOT_FOUND);
    let largest = picture(&app, "/images/largest.png").await;
    assert_eq!(largest.status(), StatusCode::OK);
    let (mut bytes, mut chunks) = (0_u64, 0_u64);
    let mut body = largest.into_body().into_data_stream();
    while let Some(chunk) = body.next().await {
        let chunk = chunk.unwrap();
        assert!(chunk.len() <= CHUNK_BYTES, "{}", chunk.len());
        bytes += u64::try_from(chunk.len()).unwrap();
        chunks += 1;
    }
    assert_eq!(bytes, MAX_FILE_BYTES);
    assert!(chunks > 1, "vacuum guard: {chunks}");
}

/// C-1: the reduced copy `small/<name>.webp` is served in place of the original.
#[tokio::test]
async fn a_reduced_picture_is_served_when_there_is_one() {
    let (app, _root) = picture_shop(|dir| {
        std::fs::write(dir.join("b.png"), b"original").unwrap();
        std::fs::create_dir(dir.join("small")).unwrap();
        std::fs::write(dir.join("small/b.png.webp"), b"reduced").unwrap();
    });
    for (uri, kind, content) in [
        ("/images/a.png", "image/png", &b"original"[..]),
        ("/images/b.png", "image/webp", b"reduced"),
    ] {
        let answer = picture(&app, uri).await;
        let served = answer.headers().get(header::CONTENT_TYPE).unwrap();
        assert_eq!(served, kind, "{uri}");
        let body = axum::body::to_bytes(answer.into_body(), 100).await.unwrap();
        assert_eq!(&body[..], content, "{uri}");
    }
}

/// I-2: one limit for every shop call of an account; pictures are no calls.
#[tokio::test]
async fn an_account_has_one_limit_for_all_shop_calls() {
    use ro_login::webshop::calls::{CALL_WINDOW, CALLS_PER_WINDOW};
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let open = format!("/?session_key={KEY}&user_id={USER}&lang=en");
    let (_, html) = call(&app, Method::GET, &open, None, "").await;
    let token = page_token(&html);
    let page = format!("/pets?token={token}&lang=en");
    let calls = [
        (Method::POST, "/ajax/orders"),
        (Method::POST, "/ajax/cart"),
        (Method::GET, page.as_str()),
        (Method::GET, open.as_str()),
    ];
    let one = async |at: usize| {
        let (method, uri) = calls[at % calls.len()].clone();
        call(&app, method, uri, Some(&token), "{}").await
    };
    // The first page was the first call.
    for at in 1..usize::try_from(CALLS_PER_WINDOW).unwrap() {
        assert_eq!(one(at).await.0, StatusCode::OK, "{at}");
    }
    for at in 0..calls.len() {
        let (status, body) = one(at).await;
        assert_eq!(status, StatusCode::TOO_MANY_REQUESTS, "{at}");
        assert!(body.contains("Too many requests"), "{body}");
    }
    // Refused before anything is asked or paid.
    let gift = r#"{"id":54,"name":"Friend"}"#;
    let (status, _) = call(&app, Method::POST, "/ajax/gift", Some(&token), gift).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    assert!(fake.gifts.lock().unwrap().is_empty());
    let (status, _) = call(&app, Method::GET, "/images/x.png", None, "").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    fake.clock.advance(CALL_WINDOW);
    assert_eq!(one(0).await.0, StatusCode::OK, "a new window");
}

/// M-7: the page of an ended session is forgotten; one whose character is only away for a moment
/// is not.
#[tokio::test]
async fn a_page_token_ends_with_its_session() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let open = format!("/?session_key={KEY}&user_id={USER}");
    let (_, html) = call(&app, Method::GET, &open, None, "").await;
    let token = page_token(&html);
    let orders = async || {
        call(&app, Method::POST, "/ajax/orders", Some(&token), "{}")
            .await
            .0
    };
    let says = |failure: Option<ShopFailure>| *fake.session.lock().unwrap() = failure;
    says(Some(ShopFailure::NotInGame));
    assert_eq!(orders().await, StatusCode::FORBIDDEN);
    says(None);
    assert_eq!(orders().await, StatusCode::OK, "back in the game");
    says(Some(ShopFailure::Unavailable));
    assert_eq!(orders().await, StatusCode::SERVICE_UNAVAILABLE);
    says(None);
    assert_eq!(orders().await, StatusCode::OK, "World answers again");
    says(Some(ShopFailure::SessionRejected));
    assert_eq!(orders().await, StatusCode::FORBIDDEN);
    says(None);
    assert_eq!(orders().await, StatusCode::FORBIDDEN, "the token is gone");
}

/// K309 (6): every page and call of the shop names its address to World, which answers the session of a GM
/// only at the address of the GM's login. A page token used from elsewhere is refused and ends the session.
#[tokio::test]
async fn every_shop_request_names_its_address_and_a_gms_session_ends_elsewhere() {
    let (state, fake) = shop(700);
    let router = ro_login::webshop::router(state);
    let at = |ip: IpAddr| {
        let peer = SocketAddr::new(ip, 40_000);
        router.clone().layer(Extension(ConnectInfo(peer)))
    };
    let home_ip = IpAddr::from([198, 51, 100, 7]);
    let elsewhere_ip = IpAddr::from([203, 0, 113, 9]);
    let (home, elsewhere) = (at(home_ip), at(elsewhere_ip));
    *fake.home.lock().unwrap() = Some(home_ip);
    let open = format!("/?session_key={KEY}&user_id={USER}");

    let (status, html) = call(&home, Method::GET, &open, None, "").await;
    assert_eq!(status, StatusCode::OK);
    let token = page_token(&html);
    let pets = format!("/pets?token={token}");
    assert_eq!(
        call(&home, Method::GET, &pets, None, "").await.0,
        StatusCode::OK
    );
    for path in ["/ajax/cart", "/ajax/orders"] {
        let (status, _) = call(&home, Method::POST, path, Some(&token), "{}").await;
        assert_eq!(status, StatusCode::OK, "{path}");
    }
    assert_eq!(*fake.froms.lock().unwrap(), [home_ip; 4], "vacuum guard");

    let (status, _) = call(&elsewhere, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the stolen token");
    // The refusal elsewhere kept the token (K407 (3)); its next use from home finds the session ended and
    // forgets it.
    let (status, _) = call(&home, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(
        status,
        StatusCode::FORBIDDEN,
        "the page token ended with the session"
    );
    assert_eq!(
        call(&home, Method::GET, &open, None, "").await.0,
        StatusCode::FORBIDDEN
    );
    let (status, _) = call(&home, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    assert_eq!(
        *fake.froms.lock().unwrap(),
        [
            home_ip,
            home_ip,
            home_ip,
            home_ip,
            elsewhere_ip,
            home_ip,
            home_ip
        ],
        "the forgotten token asks nobody"
    );
}

/// K407 (3): a player's shop session and its page token answer only at the address of the login. A page
/// token used from elsewhere is refused there, and nothing ends: the page at home goes on with its token.
#[tokio::test]
async fn a_players_page_token_from_elsewhere_is_refused_and_the_page_at_home_goes_on() {
    let (state, fake) = shop(700);
    let router = ro_login::webshop::router(state);
    let at = |ip: IpAddr| {
        let peer = SocketAddr::new(ip, 40_000);
        router.clone().layer(Extension(ConnectInfo(peer)))
    };
    let home_ip = IpAddr::from([198, 51, 100, 7]);
    let elsewhere_ip = IpAddr::from([203, 0, 113, 9]);
    let (home, elsewhere) = (at(home_ip), at(elsewhere_ip));
    *fake.player_home.lock().unwrap() = Some(home_ip);
    let open = format!("/?session_key={KEY}&user_id={USER}");

    let (status, html) = call(&home, Method::GET, &open, None, "").await;
    assert_eq!(
        status,
        StatusCode::OK,
        "vacuum guard: the page opens at home"
    );
    let token = page_token(&html);
    let (status, _) = call(&elsewhere, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the token elsewhere");
    let (status, _) = call(&elsewhere, Method::GET, &open, None, "").await;
    assert_eq!(status, StatusCode::FORBIDDEN, "the session key elsewhere");
    let (status, _) = call(&home, Method::POST, "/ajax/orders", Some(&token), "{}").await;
    assert_eq!(status, StatusCode::OK, "the page at home goes on");
    let pets = format!("/pets?token={token}");
    assert_eq!(
        call(&home, Method::GET, &pets, None, "").await.0,
        StatusCode::OK
    );
    assert_eq!(
        *fake.froms.lock().unwrap(),
        [home_ip, elsewhere_ip, elsewhere_ip, home_ip, home_ip],
        "every request named its address"
    );
}

/// Re-review N-3: a purchase refused for its form is refused in JSON, like every other.
#[tokio::test]
async fn a_malformed_purchase_is_refused_in_json() {
    let (state, fake) = shop(700);
    let app = ro_login::webshop::router(state);
    let open = format!("/?session_key={KEY}&user_id={USER}");
    let (_, html) = call(&app, Method::GET, &open, None, "").await;
    let token = page_token(&html);
    for body in ["{", "{}", r#"{"id":"54"}"#] {
        let (_, answer) = call(&app, Method::POST, "/ajax/buy", Some(&token), body).await;
        let answer: Value = serde_json::from_str(&answer).unwrap_or_else(|_| panic!("{answer}"));
        assert_eq!(answer["type"], "error", "{body}");
    }
    assert_eq!(*fake.cash.lock().unwrap(), 700);
}

/// The user (2026-12-23): the home page like the official one. Twelve cards a page, the page and the
/// search in the query, and the "popular" column from its own category, not from the page Popular.
#[tokio::test]
async fn the_home_page_is_paged_and_searched_and_its_column_lists_its_own_products() {
    let products = (1..=13)
        .map(|id| CashShopProduct {
            id: CashShopProductId(id),
            name: format!("Thing {id}"),
            sort_order: id,
            categories: match id {
                1 => vec![(CashShopCategory::PopularColumn, 1)],
                2 => vec![(CashShopCategory::PopularColumn, 0)],
                _ => vec![(CashShopCategory::Popular, 0)],
            },
            ..product()
        })
        .collect();
    let (state, _) = shop_of(700, products);
    let app = ro_login::webshop::router(state);
    let open = format!("/?session_key={KEY}&user_id={USER}");
    let (status, html) = call(&app, Method::GET, &open, None, "").await;
    assert_eq!(status, StatusCode::OK);
    let token = page_token(&html);
    let page = async |query: &str| {
        let (status, html) = call(
            &app,
            Method::GET,
            &format!("/?token={token}{query}"),
            None,
            "",
        )
        .await;
        assert_eq!(status, StatusCode::OK, "{query}");
        html
    };
    let cards = |html: &str| -> Vec<i32> {
        html.split(r#"<li class="product-item product-"#)
            .skip(1)
            .map(|card| card.split('"').next().unwrap().parse().unwrap())
            .collect()
    };
    assert_eq!(cards(&page("").await), (1..=12).collect::<Vec<_>>());
    assert_eq!(cards(&page("&page=2").await), [13]);
    // A malformed page is the first, one beyond the last the last.
    assert_eq!(cards(&page("&page=x").await).len(), 12);
    assert_eq!(cards(&page("&page=-1").await).len(), 12);
    assert_eq!(cards(&page("&page=9").await), [13]);
    assert_eq!(cards(&page("&q=thing%201").await), [1, 10, 11, 12, 13]);
    assert_eq!(cards(&page("&q=THING+13").await), [13]);
    // The column: its own two products in their order, not the page Popular's.
    let column: Vec<String> = page("")
        .await
        .split(r#"<span class="rn-popular-name">"#)
        .skip(1)
        .map(|name| name.split('<').next().unwrap().to_owned())
        .collect();
    assert_eq!(column, ["Thing 2", "Thing 1"]);
}

/// P9-527 (G-P8-41): a shop that follows the server's content shows a product as the last reload left it: a GM's
/// edit of its name and price reaches the next page without a restart. The page before the reload shows the old
/// row, which is the vacuum guard.
#[tokio::test]
async fn a_reloaded_product_reaches_the_shop_at_its_next_request() {
    use ro_content::ContentHandle;
    let content_of = |product: CashShopProduct| {
        ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
            .cash_shop_product(product)
            .build()
            .unwrap()
    };
    let current = ContentHandle::new(content_of(product()));
    let fake = Arc::new(Fake {
        cash: Mutex::new(700),
        ..Fake::default()
    });
    let state = ShopState::new(
        "shop.riseonlineworld.com".to_owned(),
        Arc::clone(&fake) as Arc<dyn ShopGateway>,
        current.snapshot(),
        ShopAssets::none(),
        Box::new(StdRng::seed_from_u64(5)),
        Arc::clone(&fake.clock) as Arc<dyn Clock>,
    )
    .following(current.clone());
    let app = ro_login::webshop::router(Arc::new(state));
    let page = format!("/?session_key={KEY}&user_id={USER}");
    let (status, before) = call(&app, Method::GET, &page, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(before.contains("Kitty &lt;Siamese&gt;"), "vacuum guard");
    let edited = CashShopProduct {
        name: "Kitty Persian".to_owned(),
        price: 600,
        ..product()
    };
    current.replace(content_of(edited)).unwrap();
    let (status, after) = call(&app, Method::GET, &page, None, "").await;
    assert_eq!(status, StatusCode::OK);
    assert!(after.contains("Kitty Persian"), "the edited name");
    assert!(!after.contains("Kitty &lt;Siamese&gt;"), "not the old one");
}

/// P9-614: a purchase or a gift that names the request key of one before is not asked for again: the
/// first one's success is told again, a purchase not confirmed stays not confirmed, and a refused one may
/// ask again. A new key buys again; a request without a key is served as before; a key no page of ours
/// draws is refused before World is asked.
#[tokio::test]
async fn a_purchase_with_the_key_of_one_before_is_not_paid_twice() {
    let (state, fake) = shop(1_200);
    let app = ro_login::webshop::router(state);
    let page = format!("/?session_key={KEY}&user_id={USER}");
    let (_, html) = call(&app, Method::GET, &page, None, "").await;
    let token = page_token(&html);
    let ask = async |uri: &str, body: String| {
        let (status, text) = call(&app, Method::POST, uri, Some(&token), &body).await;
        (status, serde_json::from_str::<Value>(&text).unwrap())
    };
    let first = "0123456789abcdef0123456789abcdef";
    let buy = |id: i32, key: &str| format!(r#"{{"id":{id},"request":"{key}"}}"#);
    // Bought once; the same key again is the same success, at the balance after the one payment.
    for round in 0..2 {
        let (status, answer) = ask("/ajax/buy", buy(54, first)).await;
        assert_eq!(status, StatusCode::OK, "{round}");
        assert_eq!(answer["type"], "success", "{round}");
        assert_eq!(
            answer["message"],
            "Bought. Your order waits in your orders box."
        );
        assert_eq!(answer["balance"], 700, "{round}");
    }
    assert_eq!(*fake.buys.lock().unwrap(), [54], "asked for once");
    // A new key is a new purchase.
    let (_, answer) = ask("/ajax/buy", buy(54, "fedcba9876543210fedcba9876543210")).await;
    assert_eq!(answer["balance"], 200);
    assert_eq!(*fake.buys.lock().unwrap(), [54, 54]);
    // A purchase not confirmed stays so for its key: nothing is asked for again.
    let lost = "aaaaaaaaaaaaaaaabbbbbbbbbbbbbbbb";
    for round in 0..2 {
        let (status, answer) = ask("/ajax/buy", buy(LOST, lost)).await;
        assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE, "{round}");
        assert_eq!(
            answer["message"],
            "Your purchase was not confirmed. Look in your orders box before you buy again.",
            "{round}"
        );
    }
    assert_eq!(*fake.buys.lock().unwrap(), [54, 54, LOST]);
    // A refused purchase paid nothing: its key may ask again.
    let short = "cccccccccccccccc";
    for _ in 0..2 {
        let (_, answer) = ask("/ajax/buy", buy(54, short)).await;
        assert_eq!(answer["message"], "You do not have enough Rise Cash.");
    }
    assert_eq!(*fake.buys.lock().unwrap(), [54, 54, LOST, 54, 54]);
    // Without a key, as before.
    let (_, answer) = ask("/ajax/buy", r#"{"id":54}"#.to_owned()).await;
    assert_eq!(answer["message"], "You do not have enough Rise Cash.");
    // A key no page of ours draws: too short, too long, not hex-like.
    let long = "a".repeat(65);
    for key in ["abc", long.as_str(), "0123456789abcdef 0123456789abcdef"] {
        let (_, answer) = ask("/ajax/buy", buy(54, key)).await;
        assert_eq!(answer["message"], "The purchase was refused.", "{key}");
    }
    assert_eq!(fake.buys.lock().unwrap().len(), 6, "none of them asked");
    // A gift: sent once for its key.
    *fake.cash.lock().unwrap() = 700;
    let gift = r#"{"id":54,"name":"Friend_hero","message":"","request":"dddddddddddddddddddddddddddddddd"}"#;
    for round in 0..2 {
        let (_, answer) = ask("/ajax/gift", gift.to_owned()).await;
        assert_eq!(answer["type"], "success", "{round}");
        assert_eq!(
            answer["message"],
            "Your gift was sent. It waits in the recipient's orders box."
        );
    }
    assert_eq!(fake.gifts.lock().unwrap().len(), 1, "sent once");
}
