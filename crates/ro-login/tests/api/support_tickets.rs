//! The support ticket window beside the web shop (K301 (3), K308 (6)): the shop's session, the page token as
//! the forms' guard, own tickets only, the limits shown, every text escaped, the place the pages answer at, and
//! no ticket text in a log line.

use std::sync::{Arc, Mutex};

use axum::Router;
use axum::body::Body;
use axum::http::{Method, Request, StatusCode, header};
use ro_db::support_ticket::TicketStatus;
use ro_login::support::TicketStore;
use ro_login::webshop::{TicketPlace, TicketPlaceError};
use ro_util::AccountId;
use tower::ServiceExt as _;

use super::webshop::{Fake, KEY, USER, shop};

#[path = "../support/fake_store.rs"]
mod fake_store;

use fake_store::FakeTickets;

const SHOP: &str = "shop.riseonlineworld.com";
/// A text a careless page would run.
const HOSTILE: &str = "\"><script>alert(1)</script>";

struct Window {
    app: Router,
    fake: Arc<Fake>,
    store: Arc<FakeTickets>,
}

fn window_at(place: TicketPlace) -> Window {
    let (state, fake) = shop(0);
    let store = Arc::new(FakeTickets::default());
    let state = Arc::try_unwrap(state)
        .ok()
        .unwrap()
        .with_tickets(place, Arc::clone(&store) as Arc<dyn TicketStore>);
    Window {
        app: ro_login::webshop::router(Arc::new(state)),
        fake,
        store,
    }
}

fn window() -> Window {
    window_at(TicketPlace::new(SHOP, "/support", SHOP).unwrap())
}

struct Answer {
    status: StatusCode,
    location: String,
    csp: String,
    body: String,
}

async fn send(app: &Router, request: Request<Body>) -> Answer {
    let response = app.clone().oneshot(request).await.unwrap();
    let header_text = |name| {
        response
            .headers()
            .get(name)
            .map(|v: &header::HeaderValue| v.to_str().unwrap().to_owned())
            .unwrap_or_default()
    };
    let (status, location, csp) = (
        response.status(),
        header_text(header::LOCATION),
        header_text(header::CONTENT_SECURITY_POLICY),
    );
    let bytes = axum::body::to_bytes(response.into_body(), 1 << 20)
        .await
        .unwrap();
    Answer {
        status,
        location,
        csp,
        body: String::from_utf8(bytes.to_vec()).unwrap(),
    }
}

async fn get_at(app: &Router, host: &str, uri: &str) -> Answer {
    let request = Request::builder()
        .uri(uri)
        .header(header::HOST, host)
        .body(Body::empty())
        .unwrap();
    send(app, request).await
}

async fn get(app: &Router, uri: &str) -> Answer {
    get_at(app, SHOP, uri).await
}

fn encoded(fields: &[(&str, &str)]) -> String {
    let mut out = String::new();
    for (name, value) in fields {
        if !out.is_empty() {
            out.push('&');
        }
        for (i, part) in [name, value].into_iter().enumerate() {
            if i == 1 {
                out.push('=');
            }
            for byte in part.bytes() {
                if byte.is_ascii_alphanumeric() {
                    out.push(char::from(byte));
                } else {
                    out.push_str(&format!("%{byte:02X}"));
                }
            }
        }
    }
    out
}

async fn post(app: &Router, uri: &str, fields: &[(&str, &str)]) -> Answer {
    let request = Request::builder()
        .method(Method::POST)
        .uri(uri)
        .header(header::HOST, SHOP)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(encoded(fields)))
        .unwrap();
    send(app, request).await
}

/// The page token in a page's links.
fn token_of(html: &str) -> String {
    let (_, rest) = html.split_once("token=").unwrap();
    rest.chars().take_while(char::is_ascii_hexdigit).collect()
}

/// The window opened from the game, and its page token.
async fn opened(w: &Window) -> String {
    let first = get(
        &w.app,
        &format!("/support?sessionKey={KEY}&user_id={USER}&lang=en"),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    let token = token_of(&first.body);
    assert_eq!(token.len(), 32, "vacuum guard: {}", first.body);
    token
}

#[tokio::test]
async fn the_window_opens_only_with_a_live_session_of_its_account() {
    let w = window();
    for uri in [
        "/support".to_owned(),
        format!("/support?sessionKey={KEY}&user_id=8"),
        format!("/support?sessionKey=00ff00ff00ff00ff00ff&user_id={USER}"),
        format!("/support?sessionKey={KEY}&user_id=x"),
        "/support/view?token=00112233445566778899aabbccddeeff&id=1".to_owned(),
    ] {
        let refused = get(&w.app, &uri).await;
        assert_eq!(
            refused.status,
            StatusCode::FORBIDDEN,
            "{uri}: {}",
            refused.body
        );
        assert!(!refused.body.contains("token="), "{uri}");
    }
    // The shop's own name of the key opens it too, and both give the session's one token.
    let token = opened(&w).await;
    let shop_named = get(
        &w.app,
        &format!("/support/?session_key={KEY}&user_id={USER}"),
    )
    .await;
    assert_eq!(token_of(&shop_named.body), token);
    // World says the character is away: the page tells so and changes nothing.
    *w.fake.session.lock().unwrap() = Some(ro_login::webshop::ShopFailure::NotInGame);
    let away = get(&w.app, &format!("/support?token={token}&lang=en")).await;
    assert_eq!(away.status, StatusCode::FORBIDDEN);
    assert!(away.body.contains("not in the game"), "{}", away.body);
}

#[tokio::test]
async fn a_ticket_is_opened_answered_and_read_with_every_text_escaped() {
    let w = window();
    let token = opened(&w).await;
    let sent = post(
        &w.app,
        "/support/new",
        &[
            ("token", &token),
            ("lang", "en"),
            ("category", "2"),
            ("body", HOSTILE),
        ],
    )
    .await;
    assert_eq!(sent.status, StatusCode::SEE_OTHER, "{}", sent.body);
    assert_eq!(
        sent.location,
        format!("/support/view?token={token}&lang=en&id=1")
    );
    assert_eq!(w.store.messages(1), [(false, HOSTILE.to_owned())]);

    // A GM answers (the store's side); the list marks it new, the page shows both, escaped.
    w.store
        .gm_answer(
            AccountId(1),
            1,
            ro_db::support_ticket::TicketBody::new(HOSTILE).unwrap(),
            jiff::Timestamp::UNIX_EPOCH,
        )
        .await
        .unwrap();
    let list = get(&w.app, &format!("/support/?token={token}&lang=en")).await;
    assert!(
        list.body.contains(r#"<span class="new">New</span>"#),
        "{}",
        list.body
    );
    let page = get(&w.app, &format!("/support/view?token={token}&lang=en&id=1")).await;
    assert_eq!(page.status, StatusCode::OK, "{}", page.body);
    assert_eq!(
        page.body
            .matches("&lt;script&gt;alert(1)&lt;/script&gt;")
            .count(),
        2
    );
    assert!(!page.body.contains("<script"), "{}", page.body);
    assert!(page.csp.contains("default-src 'none'"), "{}", page.csp);
    assert!(page.csp.contains("form-action 'self'"));
    let list = get(&w.app, &format!("/support/?token={token}&lang=en")).await;
    assert!(!list.body.contains(r#"class="new""#), "read: {}", list.body);

    let again = post(
        &w.app,
        "/support/reply",
        &[
            ("token", &token),
            ("lang", "en"),
            ("id", "1"),
            ("body", "thanks"),
        ],
    )
    .await;
    assert_eq!(again.status, StatusCode::SEE_OTHER, "{}", again.body);
    assert_eq!(w.store.status(1), TicketStatus::Open);
    let closed = post(&w.app, "/support/close", &[("token", &token), ("id", "1")]).await;
    assert_eq!(closed.status, StatusCode::SEE_OTHER);
    assert_eq!(w.store.status(1), TicketStatus::Closed);
    let late = post(
        &w.app,
        "/support/reply",
        &[
            ("token", &token),
            ("lang", "en"),
            ("id", "1"),
            ("body", "one more"),
        ],
    )
    .await;
    assert!(
        late.body.contains("This ticket is closed."),
        "{}",
        late.body
    );
    assert_eq!(w.store.messages(1).len(), 3);
}

#[tokio::test]
async fn a_form_without_the_token_of_a_live_session_changes_nothing() {
    let w = window();
    let token = opened(&w).await;
    for fields in [
        vec![("category", "1"), ("body", "forged")],
        vec![
            ("token", "00112233445566778899aabbccddeeff"),
            ("category", "1"),
            ("body", "forged"),
        ],
        vec![("token", "x\"><"), ("category", "1"), ("body", "forged")],
        // The token twice is no token.
        vec![
            ("token", token.as_str()),
            ("token", token.as_str()),
            ("category", "1"),
            ("body", "forged"),
        ],
    ] {
        let refused = post(&w.app, "/support/new", &fields).await;
        assert_eq!(refused.status, StatusCode::FORBIDDEN, "{fields:?}");
    }
    assert_eq!(w.store.count(), 0);
    // A message that is empty or without a subject is refused beside the form, and kept for the player.
    for fields in [
        [("category", "1"), ("body", "  ")],
        [("category", "9"), ("body", "kept text")],
    ] {
        let mut all = vec![("token", token.as_str()), ("lang", "en")];
        all.extend_from_slice(&fields);
        let refused = post(&w.app, "/support/new", &all).await;
        assert_eq!(refused.status, StatusCode::OK);
        assert!(
            refused.body.contains("Write 1 to 2000 characters"),
            "{}",
            refused.body
        );
    }
    assert_eq!(w.store.count(), 0);
}

#[tokio::test]
async fn another_accounts_ticket_is_neither_shown_nor_written() {
    let w = window();
    let theirs = w.store.insert(AccountId(USER + 1), "private words");
    let token = opened(&w).await;
    let page = get(
        &w.app,
        &format!("/support/view?token={token}&lang=en&id={theirs}"),
    )
    .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(!page.body.contains("private words"));
    let list = get(&w.app, &format!("/support/?token={token}&lang=en")).await;
    assert!(list.body.contains("You have no ticket."), "{}", list.body);
    for path in ["/support/reply", "/support/close"] {
        let id = theirs.to_string();
        let refused = post(
            &w.app,
            path,
            &[
                ("token", &token),
                ("lang", "en"),
                ("id", &id),
                ("body", "mine now"),
            ],
        )
        .await;
        assert_eq!(refused.status, StatusCode::NOT_FOUND, "{path}");
    }
    assert_eq!(
        w.store.messages(theirs),
        [(false, "private words".to_owned())]
    );
    assert_eq!(w.store.status(theirs), TicketStatus::Open);
}

#[tokio::test]
async fn the_fourth_open_ticket_is_refused_beside_the_form() {
    let w = window();
    let token = opened(&w).await;
    for n in 0..3 {
        let body = format!("bug {n}");
        let sent = post(
            &w.app,
            "/support/new",
            &[("token", &token), ("category", "3"), ("body", &body)],
        )
        .await;
        assert_eq!(sent.status, StatusCode::SEE_OTHER);
    }
    let fourth = post(
        &w.app,
        "/support/new",
        &[
            ("token", &token),
            ("lang", "en"),
            ("category", "3"),
            ("body", "bug 3"),
        ],
    )
    .await;
    assert_eq!(fourth.status, StatusCode::OK);
    assert!(
        fourth
            .body
            .contains("You have 3 tickets that are not closed."),
        "{}",
        fourth.body
    );
    assert!(
        fourth.body.contains(">bug 3</textarea>"),
        "the text is kept"
    );
    assert_eq!(w.store.count(), 3);
    // In Turkish, the default.
    let turkish = post(
        &w.app,
        "/support/new",
        &[("token", &token), ("category", "3"), ("body", "bug 3")],
    )
    .await;
    assert!(
        turkish.body.contains("Kapanmamış 3 talebin var."),
        "{}",
        turkish.body
    );
}

#[tokio::test]
async fn the_pages_answer_at_their_place_only() {
    assert_eq!(
        TicketPlace::new(SHOP, "/", SHOP),
        Err(TicketPlaceError::ShopRoot)
    );
    for path in ["support", "/sup port", "/a//b", "/<x>"] {
        assert_eq!(
            TicketPlace::new(SHOP, path, SHOP),
            Err(TicketPlaceError::Path),
            "{path}"
        );
    }
    for host in ["", "a b", "evil.com/x", "x:1"] {
        assert_eq!(
            TicketPlace::new(host, "/support", SHOP),
            Err(TicketPlaceError::Host),
            "{host}"
        );
    }
    let place = TicketPlace::new("Support.Example.org", "/help/", SHOP).unwrap();
    assert!(place.serves(Some("support.example.org:443"), "/help"));
    assert!(place.serves(Some("support.example.org"), "/help/view"));
    assert!(!place.serves(Some("support.example.org"), "/helpdesk"));
    assert!(!place.serves(Some(SHOP), "/help"));

    // On the shop's host a path beside theirs is the shop's.
    let w = window();
    // The shop's answers carry the shop's content policy (P9-611), the ticket pages' their own.
    let shop_page = get(&w.app, "/supportx").await;
    assert_eq!(
        (shop_page.status, shop_page.csp.as_str()),
        (
            StatusCode::NOT_FOUND,
            ro_login::webshop::SHOP_CONTENT_POLICY
        )
    );
    let ticket_page = get(&w.app, "/support/nothing").await;
    assert_eq!(ticket_page.status, StatusCode::NOT_FOUND);
    assert!(ticket_page.csp.contains("default-src 'none'"));
    assert_ne!(
        ticket_page.csp,
        ro_login::webshop::SHOP_CONTENT_POLICY,
        "the ticket pages answered, not the shop"
    );

    // On a host of their own every path is theirs, the root included; the shop is not served there.
    let own = window_at(TicketPlace::new("help.example.org", "/", SHOP).unwrap());
    let first = get_at(
        &own.app,
        "help.example.org",
        &format!("/?sessionKey={KEY}&user_id={USER}"),
    )
    .await;
    assert_eq!(first.status, StatusCode::OK, "{}", first.body);
    assert!(first.body.contains("/new?token="), "{}", first.body);
    let not_shop = get_at(&own.app, "help.example.org", "/shop.css").await;
    assert_eq!(not_shop.status, StatusCode::NOT_FOUND);
}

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

#[tokio::test]
async fn no_ticket_text_session_key_or_page_token_reaches_a_log_line() {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);
    let w = window();
    let token = opened(&w).await;
    let secret = "my secret ticket words";
    post(
        &w.app,
        "/support/new",
        &[("token", &token), ("category", "1"), ("body", secret)],
    )
    .await;
    post(
        &w.app,
        "/support/reply",
        &[("token", &token), ("id", "1"), ("body", secret)],
    )
    .await;
    assert_eq!(w.store.messages(1).len(), 2, "vacuum guard");
    let log = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    assert!(log.contains("support ticket opened"), "vacuum guard: {log}");
    for needle in [secret, KEY, token.as_str()] {
        assert!(!log.contains(needle), "a secret reached the log");
    }
}

/// The shop without ticket pages has none.
#[tokio::test]
async fn without_tickets_the_shop_serves_no_ticket_page() {
    let (state, _) = shop(0);
    let app: Router = ro_login::webshop::router(state);
    let page = get(
        &app,
        &format!("/support/new?sessionKey={KEY}&user_id={USER}"),
    )
    .await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert_eq!(
        page.csp,
        ro_login::webshop::SHOP_CONTENT_POLICY,
        "the shop answered"
    );
}

/// Phase 8 Task 34 (R-PROTO-7): queries, forms and bodies that no page of the window sends, fixed and generated
/// (proptest's fixed ChaCha seed), from a stranger and with the page token of a live session. No server error,
/// nothing written back unescaped, a stranger writes no ticket, and the window opens again afterwards.
#[tokio::test]
async fn the_ticket_window_survives_hostile_input() {
    use proptest::prelude::*;
    use proptest::strategy::ValueTree;
    use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
    use ro_login::webshop::calls::CALL_WINDOW;

    const MARK: &str = "<x-hostile>";
    const GENERATED: usize = 300;
    const ROUTES: [(bool, &str, &[&str]); 6] = [
        (
            false,
            "/support",
            &["sessionKey", "session_key", "user_id", "lang"],
        ),
        (false, "/support/", &["token", "lang"]),
        (false, "/support/view", &["token", "lang", "id"]),
        (true, "/support/new", &["token", "lang", "category", "body"]),
        (true, "/support/reply", &["token", "lang", "id", "body"]),
        (true, "/support/close", &["token", "id"]),
    ];
    let long = "9".repeat(12_000);
    let values: Vec<&str> = vec![
        "",
        " ",
        "0",
        "-1",
        "99999999999999999999999999",
        "1e999",
        "\u{0}",
        "\r\n",
        "%zz",
        "../../.env",
        MARK,
        "\"'><x-hostile a=\"",
        "\u{202e}1",
        "\u{ff11}",
        "tr",
        "xx-XX",
        long.as_str(),
    ];
    let raw_bodies: Vec<Vec<u8>> = vec![
        Vec::new(),
        b"&&&&=".to_vec(),
        b"token".to_vec(),
        b"body=%ff%fe&id%=%".to_vec(),
        vec![0xff, 0xfe, 0, b'=', 0x80],
        br#"{"token":"x","body":"y"}"#.to_vec(),
        vec![b'a'; 64 * 1024],
    ];
    struct Case {
        route: usize,
        pairs: Vec<(String, String)>,
        raw: Option<Vec<u8>>,
    }
    let mut cases = Vec::new();
    for (route, (is_form, _, fields)) in ROUTES.iter().enumerate() {
        for value in &values {
            let pairs = fields
                .iter()
                .map(|field| ((*field).to_owned(), (*value).to_owned()))
                .collect();
            cases.push(Case {
                route,
                pairs,
                raw: None,
            });
        }
        if *is_form {
            for raw in &raw_bodies {
                cases.push(Case {
                    route,
                    pairs: Vec::new(),
                    raw: Some(raw.clone()),
                });
            }
        }
    }
    let mut runner = TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let names = prop::sample::select(vec![
        "token",
        "lang",
        "id",
        "category",
        "body",
        "sessionKey",
        "user_id",
        "x",
    ]);
    let value = prop_oneof![
        "\\PC{0,60}",
        "-?[0-9]{1,25}",
        "[0-9a-f]{0,40}",
        Just(MARK.to_owned()),
    ];
    let case = (
        0..ROUTES.len(),
        prop::collection::vec((names, value), 0..6),
        prop::option::weighted(0.2, prop::collection::vec(any::<u8>(), 0..300)),
    );
    for _ in 0..GENERATED {
        let (route, pairs, raw) = case.new_tree(&mut runner).unwrap().current();
        cases.push(Case {
            route,
            pairs: pairs
                .into_iter()
                .map(|(name, value)| (name.to_owned(), value))
                .collect(),
            raw: raw.filter(|_| ROUTES[route].0),
        });
    }

    let w = window();
    let token = opened(&w).await;
    let (mut sent, mut handled) = (0_usize, 0_usize);
    let mut reached = std::collections::BTreeSet::new();
    for with_token in [false, true] {
        for case in &cases {
            let (is_form, path, _) = ROUTES[case.route];
            let mut pairs: Vec<(&str, &str)> = Vec::new();
            if with_token {
                pairs.push(("token", token.as_str()));
            }
            pairs.extend(
                case.pairs
                    .iter()
                    .map(|(name, value)| (name.as_str(), value.as_str())),
            );
            let text = encoded(&pairs);
            let request = if is_form {
                Request::builder()
                    .method(Method::POST)
                    .uri(path)
                    .header(header::HOST, SHOP)
                    .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
                    .body(Body::from(
                        case.raw.clone().unwrap_or_else(|| text.into_bytes()),
                    ))
                    .unwrap()
            } else {
                Request::builder()
                    .uri(format!("{path}?{text}"))
                    .header(header::HOST, SHOP)
                    .body(Body::empty())
                    .unwrap()
            };
            // Each request in a call window of its own: past `CALLS_PER_WINDOW` calls of the session the
            // account's call limit (`webshop::an_account_has_one_limit_for_all_shop_calls`) would answer
            // 429 in place of the pages, and the hostile input would reach none of them.
            w.fake.clock.advance(CALL_WINDOW);
            let answer = send(&w.app, request).await;
            if with_token {
                assert_ne!(
                    answer.status,
                    StatusCode::TOO_MANY_REQUESTS,
                    "vacuum guard: the call limit answered in place of {path}"
                );
            }
            let what = format!(
                "{path} {:?}",
                case.pairs
                    .iter()
                    .map(|(name, value)| (
                        name.as_str(),
                        value.chars().take(40).collect::<String>()
                    ))
                    .collect::<Vec<_>>()
            );
            assert!(
                !answer.status.is_server_error(),
                "{what}: {} {}",
                answer.status,
                answer.body.chars().take(200).collect::<String>()
            );
            assert!(
                !answer.body.contains("<x-hostile"),
                "{what}: {}",
                answer.body
            );
            sent += 1;
            reached.insert((with_token, path));
            if answer.status.is_success() || answer.status.is_redirection() {
                handled += 1;
            }
        }
        if !with_token {
            assert_eq!(w.store.count(), 0, "a stranger wrote a ticket");
        }
    }
    // The window opens again for its player.
    let again = opened(&w).await;
    let list = get(&w.app, &format!("/support/?token={again}&lang=en")).await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.body);
    // Vacuum guard: every route both ways, and the session's requests reached the pages.
    assert_eq!(reached.len(), 2 * ROUTES.len());
    assert!(sent >= 2 * (GENERATED + 100), "{sent}");
    assert!(handled >= 40, "handled {handled}");
}
