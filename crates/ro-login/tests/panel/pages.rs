//! What the pages show, and their headers.

use super::*;

const PAGES: [&str; 6] = [
    "/panel/overview",
    "/panel/orders",
    "/panel/gifts",
    "/panel/security",
    "/panel/history",
    "/panel/transfer",
];

#[tokio::test]
async fn the_overview_shows_the_account_and_its_characters() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let page = f.get(&ali, "/panel/overview").await.body;
    for shown in ["1\u{202f}234\u{202f}567", "Alp", "61", "9\u{202f}000", "77"] {
        assert!(page.contains(shown), "{shown}: {page}");
    }
}

/// K300 (3): the history shows a login with the first two parts of its address, never the whole address.
#[tokio::test]
async fn the_history_shows_a_login_with_its_shortened_address() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let page = f.get(&ali, "/panel/history").await.body;
    assert!(page.contains("(192.0.*.*)"), "{page}");
    // Vacuum guard: the line is the login's.
    assert!(
        page.contains("Login in the game") || page.contains("Oyuna giriş"),
        "{page}"
    );
}

/// Every text from outside is escaped wherever it stands, and no page holds a script or a style.
#[tokio::test]
async fn every_text_from_outside_is_escaped() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    if let Ok(account) = &mut *f.gateway.account.lock().unwrap() {
        account.characters[0].name = HOSTILE.to_owned();
    }
    *f.gateway.orders.lock().unwrap() = vec![gift(1, false, HOSTILE), gift(2, true, HOSTILE)];
    for (path, times) in [
        ("/panel/overview", 1),
        ("/panel/orders", 6),
        ("/panel/gifts", 6),
    ] {
        let page = f.get(&ali, path).await.body;
        assert_eq!(page.matches(ESCAPED).count(), times, "{path}: {page}");
    }
    for path in PAGES {
        let page = f.get(&ali, path).await.body;
        for forbidden in ["<script", "<style", "style=", "onclick", "javascript:"] {
            assert!(!page.contains(forbidden), "{path}: {forbidden}");
        }
    }
}

#[tokio::test]
async fn every_answer_carries_the_strict_headers() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let mut paths = PAGES.to_vec();
    paths.extend(["/panel/login", "/panel.css", "/", "/nothing"]);
    for path in paths {
        let answer = f.get(&ali, path).await;
        let value = |name: &str| {
            answer
                .headers
                .get(name)
                .map_or("", |v| v.to_str().unwrap())
                .to_owned()
        };
        let policy = value("content-security-policy");
        assert!(
            policy.starts_with("default-src 'none'; style-src 'self';"),
            "{path}"
        );
        assert!(policy.contains("frame-ancestors 'none'"), "{path}");
        assert!(!policy.contains("unsafe"), "{path}");
        assert_eq!(value("x-frame-options"), "DENY", "{path}");
        assert_eq!(value("x-content-type-options"), "nosniff", "{path}");
        assert_eq!(value("referrer-policy"), "same-origin", "{path}");
        assert!(!value("strict-transport-security").is_empty(), "{path}");
        let cache = if path == "/panel.css" {
            "public, max-age=3600"
        } else {
            "no-store"
        };
        assert_eq!(value("cache-control"), cache, "{path}");
    }
}

/// K212: the recipient sees no price; the giver is not told whether a gift was taken, but that it came
/// back.
#[tokio::test]
async fn a_gift_shows_each_side_what_it_may_know() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let shown = async |order: PanelOrder| {
        *f.gateway.orders.lock().unwrap() = vec![order];
        f.get(&ali, "/panel/orders").await.body
    };
    let price = "4\u{202f}321";
    let received = shown(gift(1, false, "Kaan")).await;
    assert!(received.contains("Gift from") && !received.contains(price));
    for state in [OrderState::Waiting, OrderState::Delivered] {
        let given = PanelOrder {
            state,
            ..gift(1, true, "Kaan")
        };
        let page = shown(given).await;
        assert!(page.contains("Given") && page.contains(price), "{state:?}");
        assert!(!page.contains("Sent into the game"), "{state:?}");
    }
    let refused = PanelOrder {
        state: OrderState::Refused,
        ..gift(1, true, "Kaan")
    };
    assert!(shown(refused).await.contains("Rise Cash returned"));
}

#[tokio::test]
async fn a_gift_is_refused_only_with_the_ticked_box() {
    let f = fixture().await;
    let ali = f.logged_in().await;
    let path = "/panel/gifts/refuse";
    let page = f.submit(&ali, path, &[("order", "41")]).await;
    assert!(page.body.contains("Tick the box"), "{}", page.body);
    assert_eq!(f.gateway.changes(), []);
    let page = f
        .submit(&ali, path, &[("order", "41"), ("sure", "1")])
        .await;
    assert!(page.body.contains("You refused the gift"));
    assert_eq!(f.gateway.changes(), [Asked::RefuseGift(f.ali.id, 41)]);
    *f.gateway.answer.lock().unwrap() = Err(PanelFailure::GiftGone);
    let page = f
        .submit(&ali, path, &[("order", "41"), ("sure", "1")])
        .await;
    assert!(page.body.contains("does not wait any more"));
    // Told once.
    let again = f.get(&ali, "/panel/gifts").await;
    assert!(!again.body.contains("does not wait any more"));
}

#[tokio::test]
async fn the_panel_speaks_turkish_and_english() {
    let f = fixture().await;
    let mut browser = Browser::new();
    let english = f.get(&browser, "/panel/login").await.body;
    assert!(english.contains(r#"<html lang="en">"#) && english.contains("Log in"));
    let chosen = f.get(&browser, "/panel/language/tr").await;
    assert_eq!(chosen.location(), "/panel/overview");
    browser.cookie = cookie_of(&chosen);
    let turkish = f.get(&browser, "/panel/login").await.body;
    assert!(turkish.contains(r#"<html lang="tr">"#) && turkish.contains("Giriş yap"));
    let unknown = f.get(&browser, "/panel/language/xx").await;
    assert_eq!(unknown.cookie(), "");
}
