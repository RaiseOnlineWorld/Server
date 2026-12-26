//! The registration page (K300 (4), K308 (8)).

use super::*;

const KAAN: [(&str, &str); 4] = [
    ("name", "Kaan"),
    ("email", "kaan@example.org"),
    ("password", "kaan-password"),
    ("again", "kaan-password"),
];

/// The account is made with the checked fields and a hash of the password; the browser is logged in.
#[tokio::test]
async fn a_registration_makes_the_account_and_logs_in() {
    let f = fixture().await;
    let page = f.get(&Browser::new(), "/panel/register").await;
    assert_eq!(page.status, StatusCode::OK);
    assert!(
        page.body.contains(r#"action="/panel/register""#),
        "{}",
        page.body
    );

    let fields = [
        ("name", " Kaan "),
        ("email", " kaan@example.org "),
        ("password", "kaan-password"),
        ("again", "kaan-password"),
    ];
    let made = f.post(&Browser::new(), "/panel/register", &fields).await;
    assert_eq!(made.status, StatusCode::SEE_OTHER, "{}", made.body);
    assert_eq!(made.location(), "/panel/overview");
    let changes = f.gateway.changes();
    let [Asked::Register(name, hash, email)] = &changes[..] else {
        panic!("{changes:?}");
    };
    assert_eq!(
        (name.as_str(), email.as_str()),
        ("Kaan", "kaan@example.org")
    );
    assert!(
        PasswordHasher::for_tests(1)
            .verify("kaan-password", hash)
            .await
            .unwrap()
    );
    assert!(
        f.gateway
            .asked
            .lock()
            .unwrap()
            .contains(&Asked::LoggedIn(REGISTERED)),
        "a line of the new account's history"
    );
    let browser = Browser {
        cookie: cookie_of(&made),
        ..Browser::new()
    };
    let overview = f.get(&browser, "/panel/overview").await;
    assert_eq!(overview.status, StatusCode::OK);
    assert!(
        overview.body.contains("Your account was created"),
        "{}",
        overview.body
    );
}

#[tokio::test]
async fn a_bad_registration_form_makes_nothing() {
    let f = fixture().await;
    for (field, value, told) in [
        ("name", "ab", "3 to 32"),
        ("name", "bad name", "3 to 32"),
        ("email", "kaan", "not an e-mail address"),
        ("email", "kaan@localhost", "not an e-mail address"),
        ("again", "kaan-passwork", "not the same"),
        ("password", "12345", "not the same"),
    ] {
        let mut fields = KAAN.to_vec();
        for pair in &mut fields {
            if pair.0 == field {
                pair.1 = value;
            }
        }
        let page = f.post(&Browser::new(), "/panel/register", &fields).await;
        assert_eq!(page.status, StatusCode::BAD_REQUEST, "{field} {value}");
        assert!(page.body.contains(told), "{field} {value}: {}", page.body);
        assert_eq!(page.cookie(), "", "{field} {value}");
    }
    let short = [
        ("name", "Kaan"),
        ("email", "kaan@example.org"),
        ("password", "12345"),
        ("again", "12345"),
    ];
    let page = f.post(&Browser::new(), "/panel/register", &short).await;
    assert!(page.body.contains("6 to 64"), "{}", page.body);
    assert_eq!(f.gateway.changes(), []);
}

#[tokio::test]
async fn a_taken_name_is_told() {
    let f = fixture().await;
    *f.gateway.registration.lock().unwrap() = Ok(Registration::NameTaken);
    let page = f.post(&Browser::new(), "/panel/register", &KAAN).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    assert!(
        page.body.contains("This account name is taken"),
        "{}",
        page.body
    );
    assert_eq!(page.cookie(), "");
    *f.gateway.registration.lock().unwrap() = Err(PanelFailure::Unavailable);
    let page = f.post(&Browser::new(), "/panel/register", &KAAN).await;
    assert_eq!(page.status, StatusCode::SERVICE_UNAVAILABLE);
    assert_eq!(
        f.gateway.changes().len(),
        2,
        "vacuum guard: both were asked"
    );
}

/// K309 (2): an address of another account is refused, told as such; no session is opened.
#[tokio::test]
async fn a_taken_address_is_told() {
    let f = fixture().await;
    *f.gateway.registration.lock().unwrap() = Ok(Registration::EmailTaken);
    let page = f.post(&Browser::new(), "/panel/register", &KAAN).await;
    assert_eq!(page.status, StatusCode::CONFLICT);
    assert!(
        page.body
            .contains("This e-mail address belongs to another account"),
        "{}",
        page.body
    );
    assert!(
        !page.body.contains("This account name is taken"),
        "{}",
        page.body
    );
    assert_eq!(page.cookie(), "");
    assert_eq!(
        f.gateway.changes().len(),
        1,
        "vacuum guard: the registration was asked"
    );
    let turkish = f
        .post(
            &Browser {
                cookie: "panel_lang=tr".to_owned(),
                ..Browser::new()
            },
            "/panel/register",
            &KAAN,
        )
        .await;
    assert!(
        turkish
            .body
            .contains("Bu e-posta adresi başka bir hesaba ait"),
        "{}",
        turkish.body
    );
}

/// K300 (4): the configuration closes the page.
#[tokio::test]
async fn a_closed_registration_makes_nothing() {
    let f = fixture_of(ro_util::source_limit::AllowedNetworks::EVERYWHERE, false).await;
    let page = f.get(&Browser::new(), "/panel/register").await;
    assert_eq!(page.status, StatusCode::NOT_FOUND);
    assert!(
        page.body.contains("Registration is closed"),
        "{}",
        page.body
    );
    let posted = f.post(&Browser::new(), "/panel/register", &KAAN).await;
    assert_eq!(posted.status, StatusCode::NOT_FOUND);
    assert_eq!(f.gateway.changes(), []);
}

/// One count of new accounts per address with the game's automatic registration (`[limits] new_accounts`).
#[tokio::test]
async fn an_address_makes_only_so_many_accounts() {
    let f = fixture().await;
    let most = ro_login::LoginLimits::default().new_accounts;
    assert!(most > 1, "vacuum guard");
    for n in 0..most {
        let name = format!("Kaan{n}");
        let fields = [
            ("name", name.as_str()),
            ("email", "kaan@example.org"),
            ("password", "kaan-password"),
            ("again", "kaan-password"),
        ];
        let made = f.post(&Browser::new(), "/panel/register", &fields).await;
        assert_eq!(made.status, StatusCode::SEE_OTHER, "{n}: {}", made.body);
    }
    let refused = f.post(&Browser::new(), "/panel/register", &KAAN).await;
    assert_eq!(refused.status, StatusCode::TOO_MANY_REQUESTS);
    assert!(
        refused.body.contains("Too many new accounts"),
        "{}",
        refused.body
    );
    let elsewhere = Browser {
        peer: "198.51.100.9:40000".parse().unwrap(),
        ..Browser::new()
    };
    let other = f.post(&elsewhere, "/panel/register", &KAAN).await;
    assert_eq!(other.status, StatusCode::SEE_OTHER, "another address");
    assert_eq!(
        f.gateway.changes().len(),
        usize::try_from(most).unwrap() + 1
    );
}

/// A registration form of another site is refused like every form.
#[tokio::test]
async fn a_registration_from_another_site_is_refused() {
    let f = fixture().await;
    let request = Request::builder()
        .method(Method::POST)
        .uri("/panel/register")
        .header(header::HOST, HOST)
        .header(header::ORIGIN, "https://evil.example.net")
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body(Body::from(encoded(&KAAN)))
        .unwrap();
    let answer = f.send(request, PEER.parse().unwrap()).await;
    assert_eq!(answer.status, StatusCode::FORBIDDEN);
    assert_eq!(f.gateway.changes(), []);
}
