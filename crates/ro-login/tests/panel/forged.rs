//! Requests that do not come from the panel's own pages.

use super::*;

const FORMS: [&str; 11] = [
    "/panel/logout",
    "/panel/password",
    "/panel/seal-password",
    "/panel/seal-reset/request",
    "/panel/seal-reset/stop",
    "/panel/seal-reset/finish",
    "/panel/gifts/refuse",
    "/panel/transfer/give",
    "/panel/transfer/take-back",
    "/panel/transfer/take",
    "/panel/email/add",
];

/// The fields every form can read; each form ignores the others'.
const FIELDS: [(&str, &str); 9] = [
    ("present", PASSWORD),
    ("old", "1234"),
    ("new", "567890"),
    ("again", "567890"),
    ("order", "41"),
    ("sure", "1"),
    ("character", "7"),
    ("code", "ABCDE-FGH12-ABCDE-FGH12"),
    ("email", "ali@example.org"),
];

#[tokio::test]
async fn a_post_without_its_token_is_refused() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let other = f.logged_in().await;
    let of_other = f.csrf(&other).await;
    for path in FORMS {
        let without = f.post(&ali, path, &FIELDS).await;
        assert_eq!(without.status, StatusCode::FORBIDDEN, "{path}");
        for token in ["", "0", of_other.as_str()] {
            let mut fields = vec![("csrf", token)];
            fields.extend_from_slice(&FIELDS);
            let wrong = f.post(&ali, path, &fields).await;
            assert_eq!(wrong.status, StatusCode::FORBIDDEN, "{path} {token:?}");
        }
    }
    assert_eq!(f.gateway.changes(), []);
    // Vacuum guard: the session is alive and its own token passes.
    let stopped = f.submit(&ali, "/panel/seal-reset/stop", &[]).await;
    assert_eq!(stopped.status, StatusCode::OK);
    assert_eq!(f.gateway.changes(), [Asked::StopReset(f.ali.id)]);
}

/// The first lock is the origin: the token does not help another site.
#[tokio::test]
async fn a_form_of_another_site_is_refused() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let csrf = f.csrf(&ali).await;
    let send = async |origin: Option<&str>, site: Option<&str>| {
        let mut request = Request::builder()
            .method(Method::POST)
            .uri("/panel/seal-reset/stop")
            .header(header::HOST, HOST)
            .header(header::COOKIE, &ali.cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded");
        if let Some(origin) = origin {
            request = request.header(header::ORIGIN, origin);
        }
        if let Some(site) = site {
            request = request.header("sec-fetch-site", site);
        }
        let body = Body::from(encoded(&[("csrf", csrf.as_str())]));
        f.send(request.body(body).unwrap(), ali.peer).await.status
    };
    for (origin, site) in [
        (None, None),
        (Some("null"), None),
        (Some("https://evil.example"), None),
        (Some("http://account.example.org"), None),
        (Some("https://account.example.org.evil.example"), None),
        (Some(ORIGIN), Some("cross-site")),
        (Some(ORIGIN), Some("same-site")),
    ] {
        assert_eq!(
            send(origin, site).await,
            StatusCode::FORBIDDEN,
            "{origin:?} {site:?}"
        );
    }
    assert_eq!(f.gateway.changes(), []);
    assert_eq!(
        send(Some(ORIGIN), Some("same-origin")).await,
        StatusCode::SEE_OTHER
    );
    assert_eq!(f.gateway.changes().len(), 1);
}

/// A login that another site sends would log the player in to a stranger's account.
#[tokio::test]
async fn a_login_from_another_site_opens_nothing() {
    let f = fixture().await;
    let request = Request::builder()
        .method(Method::POST)
        .uri("/panel/login")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, "https://evil.example")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(encoded(&[
            ("name", "Ali"),
            ("password", PASSWORD),
        ])))
        .unwrap();
    let answer = f.send(request, PEER.parse().unwrap()).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(answer.cookie(), "");
    assert_eq!(f.passwords.runs(), 0);
}

/// A foreign name that points at this address (DNS rebinding) reads and changes nothing.
#[tokio::test]
async fn another_host_is_refused() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    for host in [Some("evil.example"), Some("account.example.org:81"), None] {
        let mut request = Request::builder()
            .uri("/panel/overview")
            .header(header::COOKIE, &ali.cookie);
        if let Some(host) = host {
            request = request.header(header::HOST, host);
        }
        let answer = f.send(request.body(Body::empty()).unwrap(), ali.peer).await;
        assert_eq!(answer.status, StatusCode::MISDIRECTED_REQUEST, "{host:?}");
        assert!(!answer.body.contains("Alp"));
    }
}
