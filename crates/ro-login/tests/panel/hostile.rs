//! Strangers and odd browsers at the account web panel (Phase 8 Task 34, R-PROTO-7): queries, forms, bodies and
//! headers that no page of the panel sends, on every route of its surfaces (the account's pages and forms, the
//! registration and e-mail pages, the transfer page) and on its listener. Every request gets an answer that is no
//! server error and carries the panel's content policy; no text comes back unescaped; a stranger changes nothing;
//! and the next browser is served.

use std::collections::BTreeSet;
use std::net::SocketAddr;

use axum::http::{HeaderName, HeaderValue};
use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{RngAlgorithm, TestRng, TestRunner};
use ro_login::{LoginLimits, PanelConfig, PanelListener};
use tokio::io::{AsyncReadExt as _, AsyncWriteExt as _};
use tokio::net::TcpStream;

use super::*;

/// A text that would become an element if a page wrote it back unescaped.
const MARK: &str = "<x-hostile>";
/// The largest body the panel reads (`ro_login::config::BODY_LIMIT_BYTES`).
const BODY_LIMIT: usize = 16 * 1024;
/// Generated requests for each surface.
const GENERATED: usize = 300;
/// How long a raw connection may stay open before the listener ends it.
const WAIT: Duration = Duration::from_secs(30);

/// A route of the panel: a page (`GET`) with the query it reads, or a form (`POST`) with its fields.
struct Route {
    is_form: bool,
    path: &'static str,
    fields: &'static [&'static str],
}

const fn page(path: &'static str, fields: &'static [&'static str]) -> Route {
    Route {
        is_form: false,
        path,
        fields,
    }
}

const fn form(path: &'static str, fields: &'static [&'static str]) -> Route {
    Route {
        is_form: true,
        path,
        fields,
    }
}

/// The language route takes its code in the path: the first value goes there.
const LANGUAGE: &str = "/panel/language";

/// The account's pages and forms.
const ACCOUNT: [Route; 17] = [
    page("/", &[]),
    page("/panel.css", &[]),
    page("/panel/login", &["lang"]),
    page(LANGUAGE, &["code"]),
    page("/panel/overview", &[]),
    page("/panel/orders", &["page"]),
    page("/panel/gifts", &[]),
    page("/panel/security", &[]),
    page("/panel/history", &[]),
    form("/panel/login", &["name", "password"]),
    form("/panel/logout", &["csrf"]),
    form("/panel/password", &["csrf", "present", "new", "again"]),
    form("/panel/seal-password", &["csrf", "old", "new", "again"]),
    form("/panel/seal-reset/request", &["csrf", "present"]),
    form("/panel/seal-reset/stop", &["csrf"]),
    form(
        "/panel/seal-reset/finish",
        &["csrf", "present", "new", "again"],
    ),
    form("/panel/gifts/refuse", &["csrf", "order", "sure"]),
];

/// The registration, the forgotten password and the e-mail address (K308 (7), (8)).
const REGISTRATION: [Route; 9] = [
    page("/panel/register", &[]),
    form("/panel/register", &["name", "email", "password", "again"]),
    page("/panel/forgot", &[]),
    form("/panel/forgot", &["name", "email"]),
    page("/panel/reset", &["token"]),
    form("/panel/reset", &["token", "new", "again"]),
    form("/panel/email/add", &["csrf", "email", "present"]),
    page("/panel/email/confirm", &["token"]),
    form("/panel/email/confirm", &["token"]),
];

/// The transfer of a character (K245 (1), K251).
const TRANSFER: [Route; 4] = [
    page("/panel/transfer", &[]),
    form(
        "/panel/transfer/give",
        &["csrf", "character", "present", "sure"],
    ),
    form("/panel/transfer/take-back", &["csrf", "character"]),
    form("/panel/transfer/take", &["csrf", "code"]),
];

/// Values that break a field's or a parser's assumptions.
fn nasty_values() -> Vec<String> {
    let long = "9".repeat(12_000);
    [
        "",
        " ",
        "0",
        "-1",
        "99999999999999999999999999",
        "1e999",
        "NaN",
        "\u{0}",
        "\r\n",
        "%",
        "%zz",
        "../../.env",
        MARK,
        "\"'><x-hostile a=\"",
        "ABCDE-FGH12-ABCDE-FGH12",
        "abcde-fgh12-abcde-fgh12-",
        "\u{202e}1234",
        "\u{feff}1234",
        "\u{ff11}\u{ff12}\u{ff13}\u{ff14}",
        "1234\u{0}",
        "12345678901234567890",
        "+7",
        " 7 ",
        "ali@",
        "@example.org",
        "a@b@c.example",
        "\u{130}stanbul\u{131}",
    ]
    .into_iter()
    .map(str::to_owned)
    .chain([long])
    .collect()
}

/// Bodies that are no form of the panel.
fn nasty_bodies(fields: &[&str]) -> Vec<Vec<u8>> {
    let first = fields.first().copied().unwrap_or("x");
    vec![
        Vec::new(),
        b"&&&&=".to_vec(),
        b"=x".to_vec(),
        first.as_bytes().to_vec(),
        format!("{first}=a&{first}=b").into_bytes(),
        format!("{first}=%ff%fe&{first}%=%").into_bytes(),
        format!("{first}[]=1&{first}[0]=2").into_bytes(),
        vec![0xff, 0xfe, 0, b'=', 0x80],
        br#"{"name":"x","csrf":"y"}"#.to_vec(),
        format!("{first}={}", "a".repeat(BODY_LIMIT - first.len() - 2)).into_bytes(),
        vec![b'a'; BODY_LIMIT + 1],
    ]
}

/// Headers an odd browser sends with any request.
fn nasty_headers() -> Vec<(HeaderName, HeaderValue)> {
    let value = |bytes: &[u8]| HeaderValue::from_bytes(bytes).unwrap();
    vec![
        (header::ACCEPT_LANGUAGE, value(b"\xff\xfe")),
        (header::ACCEPT_LANGUAGE, value(&[b'a'; 4_000])),
        (header::COOKIE, value(b"panel_lang=\xff; __Host-panel=")),
        (header::COOKIE, value(b"__Host-panel=a; __Host-panel=b")),
        (header::COOKIE, value(&[b'c'; 8_000])),
        (header::CONTENT_TYPE, value(b"application/json")),
        (
            header::CONTENT_TYPE,
            value(b"multipart/form-data; boundary="),
        ),
        (
            header::CONTENT_TYPE,
            value(b"application/x-www-form-urlencoded; charset=\xff"),
        ),
        (HeaderName::from_static("sec-fetch-site"), value(b"\xff")),
    ]
}

/// `text` with everything but letters and digits escaped, as a query or form value.
fn escaped(text: &str) -> String {
    encoded(&[("", text)])
        .strip_prefix('=')
        .unwrap_or_default()
        .to_owned()
}

/// One request, ready to be built.
struct Case {
    route: usize,
    /// Names and values of the query or the form.
    pairs: Vec<(String, String)>,
    /// A body in place of the form.
    raw: Option<Vec<u8>>,
    /// A header beside the page's own.
    extra: Option<(HeaderName, HeaderValue)>,
}

impl Case {
    fn of(route: usize, pairs: Vec<(String, String)>) -> Self {
        Self {
            route,
            pairs,
            raw: None,
            extra: None,
        }
    }
}

/// What a surface came to.
#[derive(Default)]
struct Tally {
    sent: usize,
    routes: BTreeSet<(bool, &'static str)>,
    /// Answered by a page or a redirect: the request reached a handler.
    handled: usize,
    /// Refused as the client's fault.
    refused: usize,
}

/// Where each stranger comes from: an address of its own, so the login's per-address wait does not hide the
/// handlers behind a refusal.
fn stranger(n: usize) -> SocketAddr {
    let [_, a, b, c] = u32::try_from(n).unwrap().to_be_bytes();
    SocketAddr::from(([10, a, b, c], 4_000))
}

/// Builds `case` against `routes`, as `browser`; with a session's `csrf`, a form carries it first.
fn build(routes: &[Route], case: &Case, browser: &Browser, csrf: Option<&str>) -> Request<Body> {
    let route = &routes[case.route];
    let mut text: Vec<String> = csrf
        .filter(|_| route.is_form)
        .map(|token| format!("csrf={token}"))
        .into_iter()
        .collect();
    text.extend(
        case.pairs
            .iter()
            .map(|(name, value)| format!("{}={}", escaped(name), escaped(value))),
    );
    let text = text.join("&");
    let mut request = Request::builder()
        .header(header::HOST, HOST)
        .header(header::COOKIE, &browser.cookie);
    if route.is_form {
        request = request
            .method(Method::POST)
            .uri(route.path)
            .header(header::ORIGIN, ORIGIN)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
    } else if route.path == LANGUAGE {
        let code = case.pairs.first().map_or("", |(_, value)| value.as_str());
        request = request.uri(format!("{LANGUAGE}/{}", escaped(code)));
    } else if text.is_empty() {
        request = request.uri(route.path);
    } else {
        request = request.uri(format!("{}?{text}", route.path));
    }
    if let Some((name, value)) = &case.extra {
        request = request.header(name, value);
    }
    let body = match (&case.raw, route.is_form) {
        (Some(raw), _) => Body::from(raw.clone()),
        (None, true) => Body::from(text),
        (None, false) => Body::empty(),
    };
    request.body(body).unwrap()
}

/// Sends `case` and judges the answer.
async fn sent(
    f: &Fixture,
    routes: &[Route],
    case: &Case,
    browser: &Browser,
    csrf: Option<&str>,
    tally: &mut Tally,
) {
    let route = &routes[case.route];
    let answer = f
        .send(build(routes, case, browser, csrf), browser.peer)
        .await;
    let what = format!(
        "{} {} {:?}",
        if route.is_form { "POST" } else { "GET" },
        route.path,
        case.pairs
            .iter()
            .map(|(name, value)| (name.as_str(), value.chars().take(40).collect::<String>()))
            .collect::<Vec<_>>()
    );
    assert!(
        !answer.status.is_server_error(),
        "{what}: {} {}",
        answer.status,
        answer.body.chars().take(200).collect::<String>()
    );
    assert!(
        answer.headers.contains_key(header::CONTENT_SECURITY_POLICY),
        "{what}: {}",
        answer.status
    );
    assert!(
        !answer.body.contains("<x-hostile"),
        "{what}: {}",
        answer.body
    );
    tally.sent += 1;
    tally.routes.insert((route.is_form, route.path));
    if answer.status.is_success() || answer.status.is_redirection() {
        tally.handled += 1;
    } else {
        tally.refused += 1;
    }
}

/// The fixed cases of `routes`: each nasty value in every field, each nasty body, each nasty header.
fn fixed_cases(routes: &[Route]) -> Vec<Case> {
    let mut cases = Vec::new();
    for (index, route) in routes.iter().enumerate() {
        let fields: Vec<&str> = if route.fields.is_empty() {
            vec!["x"]
        } else {
            route.fields.to_vec()
        };
        for value in nasty_values() {
            let pairs = fields
                .iter()
                .map(|field| ((*field).to_owned(), value.clone()))
                .collect();
            cases.push(Case::of(index, pairs));
        }
        if route.is_form {
            for raw in nasty_bodies(&fields) {
                cases.push(Case {
                    raw: Some(raw),
                    ..Case::of(index, Vec::new())
                });
            }
        }
        for extra in nasty_headers() {
            cases.push(Case {
                extra: Some(extra),
                ..Case::of(index, Vec::new())
            });
        }
    }
    cases
}

/// Generated cases of `routes`, from proptest's fixed ChaCha seed: the route's own fields and a few others, with
/// any text, digits, numbers past every range, code- and address-like values; one in five a body of random bytes.
fn generated_cases(routes: &[Route]) -> Vec<Case> {
    let mut runner = TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let names: Vec<&'static str> = routes
        .iter()
        .flat_map(|route| route.fields.iter().copied())
        .chain(["csrf", "page", "token", "lang", "id", "x"])
        .collect::<BTreeSet<_>>()
        .into_iter()
        .collect();
    let value = prop_oneof![
        "\\PC{0,40}",
        "[0-9]{0,12}",
        "-?[0-9]{1,25}",
        "[A-Za-z0-9]{5}(-[A-Za-z0-9]{5}){0,4}",
        "[a-z0-9._%+-]{0,20}@[a-z0-9.-]{0,20}",
        Just(MARK.to_owned()),
    ];
    let case = (
        0..routes.len(),
        prop::collection::vec((prop::sample::select(names), value), 0..6),
        prop::option::weighted(0.2, prop::collection::vec(any::<u8>(), 0..300)),
    );
    (0..GENERATED)
        .map(|_| {
            let (route, pairs, raw) = case.new_tree(&mut runner).unwrap().current();
            Case {
                raw: raw.filter(|_| routes[route].is_form),
                ..Case::of(
                    route,
                    pairs
                        .into_iter()
                        .map(|(name, value)| (name.to_owned(), value))
                        .collect(),
                )
            }
        })
        .collect()
}

/// A browser of its own logs in with the right password and sees the overview: the panel still serves. The
/// clock first passes the waits the hostile attempts started (`ro_login::throttle`).
async fn still_serves(f: &Fixture) {
    f.clock.advance(Duration::from_secs(2 * 3_600));
    let honest = Browser {
        peer: "198.51.100.9:443".parse().unwrap(),
        ..Browser::new()
    };
    let answer = f.try_login(&honest, "ali", PASSWORD).await;
    assert_eq!(answer.location(), "/panel/overview", "{}", answer.body);
    let honest = Browser {
        cookie: cookie_of(&answer),
        ..honest
    };
    let overview = f.get(&honest, "/panel/overview").await;
    assert_eq!(overview.status, StatusCode::OK);
    assert!(overview.body.contains("Alp"), "{}", overview.body);
}

/// Every case of `routes`, fixed and generated, from strangers and from a logged-in session with its token.
/// `stranger_changes_nothing`: the strangers' requests ask the game for no change.
async fn survives(routes: &[Route], stranger_changes_nothing: bool) {
    let f = fixture().await;
    let session = f.logged_in().await;
    let csrf = f.csrf(&session).await;
    let mut cases = fixed_cases(routes);
    cases.extend(generated_cases(routes));
    let mut tally = Tally::default();
    for (n, case) in cases.iter().enumerate() {
        let browser = Browser {
            peer: stranger(n),
            ..Browser::new()
        };
        sent(&f, routes, case, &browser, None, &mut tally).await;
    }
    if stranger_changes_nothing {
        assert_eq!(f.gateway.changes(), [], "strangers changed something");
    }
    for case in &cases {
        // Logging out ends the session the other cases need; the strangers tried it.
        if routes[case.route].path == "/panel/logout" {
            continue;
        }
        sent(&f, routes, case, &session, Some(&csrf), &mut tally).await;
    }
    still_serves(&f).await;
    // Vacuum guard: every route was reached, both ways, and enough requests were handled and refused.
    let all: BTreeSet<(bool, &str)> = routes
        .iter()
        .map(|route| (route.is_form, route.path))
        .collect();
    assert_eq!(tally.routes, all);
    assert!(
        tally.sent >= 2 * (GENERATED + 20 * routes.len()),
        "{}",
        tally.sent
    );
    assert!(
        tally.handled >= tally.sent / 10,
        "handled {}",
        tally.handled
    );
    assert!(
        tally.refused >= tally.sent / 10,
        "refused {}",
        tally.refused
    );
}

#[tokio::test]
async fn the_account_pages_survive_hostile_input() {
    survives(&ACCOUNT, true).await;
}

#[tokio::test]
async fn registration_and_email_survive_hostile_input() {
    survives(&REGISTRATION, false).await;
}

#[tokio::test]
async fn the_transfer_page_survives_hostile_input() {
    survives(&TRANSFER, true).await;
}

/// The request heads and bytes a stranger sends to the panel's port instead of a request.
fn nasty_requests() -> Vec<Vec<u8>> {
    let many: String = (0..500).map(|n| format!("h{n}: x\r\n")).collect();
    let requests = vec![
        Vec::new(),
        b"\r\n\r\n".to_vec(),
        b"G".to_vec(),
        b"\x16\x03\x01\x02\x00\x01\x00\x01\xfc\x03\x03".to_vec(),
        vec![b'A'; 100 * 1024],
        vec![0; 1000],
        b"GET / HTTP/1.1\r\n\r\n".to_vec(),
        b"PRI * HTTP/2.0\r\n\r\nSM\r\n\r\n".to_vec(),
        b"CONNECT x:1 HTTP/1.1\r\nHost: x\r\n\r\n".to_vec(),
        format!("GET /panel/login HTTP/1.1\r\nHost: {HOST}\r\nHost: evil.example\r\n\r\n")
            .into_bytes(),
        b"GET /panel/login HTTP/1.1\r\nHost: \xff\xfe\r\n\r\n".to_vec(),
        format!(
            "POST /panel/login HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n\
             Content-Length: 99999999999999999999999\r\n\r\n"
        )
        .into_bytes(),
        format!(
            "POST /panel/login HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n\
             Content-Length: 5\r\nContent-Length: 6\r\n\r\nhello"
        )
        .into_bytes(),
        format!(
            "POST /panel/login HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n\
             Transfer-Encoding: chunked\r\n\r\nfffffffffffffffff\r\n"
        )
        .into_bytes(),
        // A body that ends before its length.
        format!(
            "POST /panel/login HTTP/1.1\r\nHost: {HOST}\r\nOrigin: {ORIGIN}\r\n\
             Content-Type: application/x-www-form-urlencoded\r\nContent-Length: 100\r\n\r\nname="
        )
        .into_bytes(),
        format!("GET /panel/login HTTP/1.1\r\nHost: {HOST}\r\n{many}\r\n").into_bytes(),
        format!(
            "GET /panel/{} HTTP/1.1\r\nHost: {HOST}\r\n\r\n",
            "a".repeat(60 * 1024)
        )
        .into_bytes(),
        format!(
            "GET /panel/overview HTTP/1.1\r\nHost: {HOST}\r\nCookie: __Host-panel={}\r\n\r\n",
            "a".repeat(100 * 1024)
        )
        .into_bytes(),
    ];
    requests
}

/// Odd paths a stranger asks for in whole, well-formed requests (a request line, the panel's `Host`, no
/// body): each reaches the panel's pages, as a browser's would.
const WELL_FORMED_PATHS: [&str; 12] = [
    "/panel/../../.env",
    "/panel/%2e%2e%2f%2e%2e%2f.env",
    "/panel.css/..%2f..%2f.env",
    "/panel/language/%00",
    "/panel/language/..%2f",
    "/panel/orders?page=-1",
    "/panel/orders?page=99999999999999999999",
    "/panel/orders?page=1&page=2",
    "/panel/reset?token=%ff%fe",
    "/panel/email/confirm?token=",
    "//panel/login",
    "/PANEL/LOGIN",
];

/// What the listener writes until it closes, after a client that sent `bytes` and nothing more. The client
/// closes its side at once (a half-close), so a whole request may end without an answer (HTTP/1 drops a
/// request whose client closed its side before the answer): only for bytes that are no whole request,
/// where what is answered is what the listener refuses itself. Whole requests go through [`asked`].
async fn answer_to(addr: SocketAddr, bytes: &[u8]) -> Vec<u8> {
    let mut stream = TcpStream::connect(addr).await.unwrap();
    // The listener may refuse and close before it has read everything.
    let _ = stream.write_all(bytes).await;
    let _ = stream.shutdown().await;
    let mut answer = Vec::new();
    let _ = tokio::time::timeout(WAIT, stream.read_to_end(&mut answer))
        .await
        .expect("the connection is held");
    answer
}

/// The answer to `GET path`, asked as a browser asks: the client keeps its side open and `Connection: close`
/// ends the exchange, so the listener answers and then closes; read until it does, within [`WAIT`].
async fn asked(addr: SocketAddr, path: &str) -> String {
    let mut browser = TcpStream::connect(addr).await.unwrap();
    browser
        .write_all(
            format!("GET {path} HTTP/1.1\r\nHost: {HOST}\r\nConnection: close\r\n\r\n").as_bytes(),
        )
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, browser.read_to_end(&mut answer))
        .await
        .expect("the listener closes after its answer")
        .unwrap();
    String::from_utf8_lossy(&answer).into_owned()
}

/// The panel's own listener, its accept loop and limits included, against bytes that are no request of a page.
#[tokio::test]
async fn the_panel_listener_survives_hostile_requests() {
    let f = fixture().await;
    let config = PanelConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        tls: None,
        limits: LoginLimits::default().for_panel(1_024),
        trusted_proxy: None,
    };
    let listener = PanelListener::bind(&config).await.unwrap();
    let addr = listener.local_addr().unwrap();
    let (stop, stopping) = tokio::sync::oneshot::channel::<()>();
    let serving = tokio::spawn(listener.serve(Arc::clone(&f.panel), async move {
        let _ = stopping.await;
    }));
    let mut requests = nasty_requests();
    let mut runner = TestRunner::new_with_rng(
        ProptestConfig {
            failure_persistence: None,
            ..ProptestConfig::default()
        },
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let random = prop::collection::vec(any::<u8>(), 0..400);
    requests.extend((0..100).map(|_| random.new_tree(&mut runner).unwrap().current()));
    let sent = requests.len() + WELL_FORMED_PATHS.len();
    assert!(sent >= 130, "vacuum: {sent}");
    let mut answered = 0;
    // The bytes that are no whole request: what the listener refuses by itself.
    for request in &requests {
        let answer = answer_to(addr, request).await;
        if !answer.is_empty() {
            answered += 1;
            let start = String::from_utf8_lossy(&answer[..answer.len().min(12)]).into_owned();
            assert!(!start.starts_with("HTTP/1.1 5"), "{start}");
        }
        assert!(!serving.is_finished(), "the listener ended");
    }
    // The whole requests, asked as a browser asks: each reaches the pages and is answered, with no server
    // error.
    let mut well_formed_answered = 0;
    for path in WELL_FORMED_PATHS {
        let answer = asked(addr, path).await;
        let status = answer
            .strip_prefix("HTTP/1.1 ")
            .and_then(|rest| rest.get(..3))
            .filter(|code| code.bytes().all(|b| b.is_ascii_digit()));
        let Some(status) = status else {
            panic!("GET {path}: no status line: {answer:?}");
        };
        assert!(
            !status.starts_with('5'),
            "GET {path}: {status} {}",
            answer.chars().take(200).collect::<String>()
        );
        answered += 1;
        well_formed_answered += 1;
        assert!(!serving.is_finished(), "the listener ended");
    }
    assert!(answered >= 20, "vacuum: {answered} answered");
    assert_eq!(
        well_formed_answered,
        WELL_FORMED_PATHS.len(),
        "vacuum: every well-formed request is answered"
    );
    // The share of the address is over by now; the next window serves the honest page.
    f.clock.advance(Duration::from_secs(60));
    // Sent like a browser: `Connection: close` ends it, not a client that closes its own side first
    // (the listener drops a request whose client closed its side before the answer, `answer_to`).
    let page = asked(addr, "/panel/login").await;
    assert!(page.starts_with("HTTP/1.1 200"), "{page}");
    let _ = stop.send(());
    serving.await.unwrap();
}

/// The status of `GET path` sent with `X-Forwarded-For: forwarded`, as a browser behind a proxy asks.
async fn status_forwarded(addr: SocketAddr, path: &str, forwarded: &str) -> String {
    let mut browser = TcpStream::connect(addr).await.unwrap();
    browser
        .write_all(
            format!(
                "GET {path} HTTP/1.1\r\nHost: {HOST}\r\nX-Forwarded-For: {forwarded}\r\nConnection: close\r\n\r\n"
            )
            .as_bytes(),
        )
        .await
        .unwrap();
    let mut answer = Vec::new();
    tokio::time::timeout(WAIT, browser.read_to_end(&mut answer))
        .await
        .expect("the listener closes after its answer")
        .unwrap();
    String::from_utf8_lossy(&answer)
        .get(9..12)
        .unwrap_or_default()
        .to_owned()
}

/// P9-618: behind a trusted proxy on this machine each visitor has the request share of its own address,
/// read from the proxy's header; without the setting (the default) the header is not read, and the
/// connections from this machine are not limited by address at all.
#[tokio::test]
async fn behind_a_trusted_proxy_each_visitor_has_its_own_share() {
    const SHARE: u32 = 3;
    let f = fixture().await;
    let limits = LoginLimits {
        requests: SHARE,
        ..LoginLimits::default()
    }
    .for_panel(1_024);
    let serve = async |trusted_proxy: Option<ro_login::TrustedProxy>| {
        let config = PanelConfig {
            bind: "127.0.0.1:0".parse().unwrap(),
            tls: None,
            limits: limits.clone(),
            trusted_proxy,
        };
        let listener = PanelListener::bind(&config).await.unwrap();
        let addr = listener.local_addr().unwrap();
        let (stop, stopping) = tokio::sync::oneshot::channel::<()>();
        let serving = tokio::spawn(listener.serve(Arc::clone(&f.panel), async move {
            let _ = stopping.await;
        }));
        (addr, stop, serving)
    };
    let (first, second) = ("203.0.113.7", "203.0.113.101, 203.0.113.8");
    // Behind the proxy.
    let proxy = ro_login::TrustedProxy {
        addresses: vec!["127.0.0.1".parse().unwrap()],
        header: ro_login::ForwardedHeader::XForwardedFor,
    };
    let (addr, stop, serving) = serve(Some(proxy)).await;
    for n in 0..SHARE {
        assert_eq!(
            status_forwarded(addr, "/panel/login", first).await,
            "200",
            "{n}"
        );
    }
    assert_eq!(
        status_forwarded(addr, "/panel/login", first).await,
        "503",
        "the first visitor's share is over"
    );
    // Another visitor: the entry its client invented in front does not count, the proxy's last one does.
    assert_eq!(status_forwarded(addr, "/panel/login", second).await, "200");
    let _ = stop.send(());
    serving.await.unwrap();
    // Without the setting: the header is not read, and this machine is never limited by address.
    let (addr, stop, serving) = serve(None).await;
    for n in 0..=SHARE {
        assert_eq!(
            status_forwarded(addr, "/panel/login", first).await,
            "200",
            "{n}"
        );
    }
    let _ = stop.send(());
    serving.await.unwrap();
}
