//! The account web panel (Phase 8 Task 12) through its router, without a socket or a database: a fake
//! gateway, in-memory accounts, a `ManualClock` and a seeded RNG (R-ARCH-8). The changes on Postgres are
//! `ro-db::account_panel`'s, the bridge to the game `ro-server::account_panel`'s.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::Extension;
use axum::body::Body;
use axum::extract::ConnectInfo;
use axum::http::{HeaderMap, Method, Request, StatusCode, header};
use jiff::{SignedDuration, Timestamp};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::ContentHandle;
use ro_content::test_support::ContentBuilder;
use ro_db::account_email::EmailAdding;
use ro_db::character_export::{ExportCode, OpenExport, OwnCharacter};
use ro_db::{
    AccountEventKind, AccountEventRow, AccountRepo, AccountRow, AddressPrefix, MemAccountRepo,
    MemCharacterRepo, MemServerSettings, OrderState, PanelAccount, PanelCharacter, PanelGift,
    PanelOrder, PasswordHash, PasswordHasher, SealReset, TwoFactor,
};
use ro_login::panel::{
    Mail, MailFuture, MailSender, OrderPage, PanelDeps, PanelFailure, PanelFuture, PanelGateway,
    PanelOrigin, PanelState, Registration, router, session,
};
use ro_login::{
    GatewayError, LoginConfig, LoginDeps, LoginState, TlsConfig, WorldGateway, ZoneTicket,
};
use ro_util::credential::SessionKey;
use ro_util::{AccountId, CharacterId, ClientBuild, Clock, ManualClock, ZoneId};
use tower::ServiceExt as _;

#[path = "panel/editor.rs"]
mod editor;
#[path = "panel/email.rs"]
mod email;
#[path = "panel/forged.rs"]
mod forged;
#[path = "panel/gm_networks.rs"]
mod gm_networks;
#[path = "panel/hostile.rs"]
mod hostile;
#[path = "panel/pages.rs"]
mod pages;
#[path = "panel/passwords.rs"]
mod passwords;
#[path = "panel/recovery.rs"]
mod recovery;
#[path = "panel/register.rs"]
mod register;
#[path = "panel/sessions.rs"]
mod sessions;
#[path = "panel/transfer.rs"]
mod transfer;
#[path = "panel/two_factor.rs"]
mod two_factor;

const START_MILLIS: i64 = 1_800_000_000_000;
const HOST: &str = "account.example.org";
const ORIGIN: &str = "https://account.example.org";
const PEER: &str = "203.0.113.7:54321";
const PASSWORD: &str = "right-password";
/// The panel's TOTP key in the tests (K412 (2)): 32 bytes that protect nothing.
const TEST_TOTP_KEY: &str = "tttttttttttttttttttttttttttttttt";
/// A name, message and product that would run as a script or end an attribute.
const HOSTILE: &str = r#"<script>alert("x")</script>'&"#;
const ESCAPED: &str = "&lt;script&gt;alert(&quot;x&quot;)&lt;/script&gt;&#39;&amp;";

/// World is not asked by these tests.
struct NoWorld;

impl WorldGateway for NoWorld {
    async fn open_session(&self, _: &AccountRow) -> Result<SessionKey, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn session(&self, _: &SessionKey) -> Result<AccountId, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn select(
        &self,
        _: AccountId,
        _: &SessionKey,
        _: CharacterId,
    ) -> Result<ZoneTicket, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn open_channels(&self) -> Result<Vec<(ZoneId, u16)>, GatewayError> {
        Err(GatewayError::Unavailable)
    }
    async fn logout(&self, _: &SessionKey) -> Result<(), GatewayError> {
        Ok(())
    }
}

/// What the panel asked the server side to change.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Asked {
    LoggedIn(AccountId),
    /// Name, password, e-mail address.
    Register(String, PasswordHash, String),
    StorePassword(AccountId, PasswordHash, PasswordHash),
    EndGameSessions(AccountId),
    ChangeSeal(AccountId, String, PasswordHash),
    RequestReset(AccountId),
    StopReset(AccountId),
    FinishReset(AccountId, PasswordHash),
    RefuseGift(AccountId, i64),
    GiveCharacter(AccountId, CharacterId),
    TakeBack(AccountId, CharacterId),
    TakeCharacter(AccountId, ExportCode),
    /// K309 (4): a confirmed address.
    AddEmail(AccountId, String),
    /// K412 (2): a new pending 2FA secret (its bytes are random).
    StartTwoFactor(AccountId),
    /// The verified pending secret switched on.
    EnableTwoFactor(AccountId, Vec<u8>),
    /// Switching off with the typed code.
    DisableTwoFactor(AccountId, String),
}

struct FakeGateway {
    asked: Mutex<Vec<Asked>>,
    reset: Mutex<SealReset>,
    /// The answer of every change.
    answer: Mutex<Result<(), PanelFailure>>,
    account: Mutex<Result<PanelAccount, PanelFailure>>,
    orders: Mutex<Vec<PanelOrder>>,
    transfers: Mutex<(Vec<OwnCharacter>, Vec<OpenExport>)>,
    /// The code of the last character given away.
    given: Mutex<Option<ExportCode>>,
    /// The answer of a registration.
    registration: Mutex<Result<Registration, PanelFailure>>,
    /// The addresses other accounts have, as the database would compare them (K309 (2)).
    emails_in_use: Mutex<Vec<String>>,
    /// The answer of an address added (K309 (4)).
    adding: Mutex<Result<EmailAdding, PanelFailure>>,
    /// The account's 2FA as the database would keep it (K412 (2)).
    two_factor: Mutex<TwoFactor>,
}

/// The account a registration makes in the fake.
const REGISTERED: AccountId = AccountId(77);

/// The mails the panel sent.
#[derive(Default)]
struct FakeMail {
    sent: Mutex<Vec<Mail>>,
}

impl MailSender for FakeMail {
    fn send(&self, mail: Mail) -> MailFuture<'_> {
        self.sent.lock().unwrap().push(mail);
        Box::pin(std::future::ready(Ok(())))
    }
}

impl FakeGateway {
    fn change(&self, asked: Asked) -> PanelFuture<'_, ()> {
        self.asked.lock().unwrap().push(asked);
        let answer = *self.answer.lock().unwrap();
        Box::pin(std::future::ready(answer))
    }

    /// What was asked, without the logins.
    fn changes(&self) -> Vec<Asked> {
        self.asked
            .lock()
            .unwrap()
            .iter()
            .filter(|asked| !matches!(asked, Asked::LoggedIn(_)))
            .cloned()
            .collect()
    }
}

impl PanelGateway for FakeGateway {
    fn account(&self, _: AccountId) -> PanelFuture<'_, PanelAccount> {
        Box::pin(std::future::ready(self.account.lock().unwrap().clone()))
    }
    fn reset(&self, _: AccountId) -> PanelFuture<'_, SealReset> {
        Box::pin(std::future::ready(Ok(*self.reset.lock().unwrap())))
    }
    fn orders(&self, _: AccountId, page: u16) -> PanelFuture<'_, OrderPage> {
        let orders = self.orders.lock().unwrap().clone();
        Box::pin(std::future::ready(Ok((orders, page == 0))))
    }
    fn gifts(&self, _: AccountId) -> PanelFuture<'_, OrderPage> {
        let orders = self.orders.lock().unwrap().clone();
        Box::pin(std::future::ready(Ok((orders, false))))
    }
    fn history(&self, _: AccountId) -> PanelFuture<'_, Vec<AccountEventRow>> {
        let event = AccountEventRow {
            kind: AccountEventKind::GameLogin,
            at: now(),
            from: Some(AddressPrefix::V4([192, 0])),
        };
        Box::pin(std::future::ready(Ok(vec![event])))
    }
    fn logged_in(&self, account: AccountId, _: std::net::IpAddr) -> PanelFuture<'_, ()> {
        self.asked.lock().unwrap().push(Asked::LoggedIn(account));
        Box::pin(std::future::ready(Ok(())))
    }
    fn register(
        &self,
        login_name: String,
        password: PasswordHash,
        email: String,
    ) -> PanelFuture<'_, Registration> {
        self.asked
            .lock()
            .unwrap()
            .push(Asked::Register(login_name, password, email));
        Box::pin(std::future::ready(*self.registration.lock().unwrap()))
    }
    fn email_in_use(&self, email: String) -> PanelFuture<'_, bool> {
        let used = self
            .emails_in_use
            .lock()
            .unwrap()
            .iter()
            .any(|used| used.eq_ignore_ascii_case(&email));
        Box::pin(std::future::ready(Ok(used)))
    }
    fn add_email(&self, account: AccountId, email: String) -> PanelFuture<'_, EmailAdding> {
        self.asked
            .lock()
            .unwrap()
            .push(Asked::AddEmail(account, email));
        Box::pin(std::future::ready(*self.adding.lock().unwrap()))
    }
    fn store_password(
        &self,
        account: AccountId,
        old: PasswordHash,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()> {
        self.change(Asked::StorePassword(account, old, new))
    }
    fn end_game_sessions(&self, account: AccountId) -> PanelFuture<'_, ()> {
        self.asked
            .lock()
            .unwrap()
            .push(Asked::EndGameSessions(account));
        Box::pin(std::future::ready(Ok(())))
    }
    fn change_seal_password(
        &self,
        account: AccountId,
        old: String,
        new: PasswordHash,
    ) -> PanelFuture<'_, ()> {
        self.change(Asked::ChangeSeal(account, old, new))
    }
    fn request_reset(&self, account: AccountId) -> PanelFuture<'_, ()> {
        self.change(Asked::RequestReset(account))
    }
    fn stop_reset(&self, account: AccountId) -> PanelFuture<'_, ()> {
        self.change(Asked::StopReset(account))
    }
    fn finish_reset(&self, account: AccountId, new: PasswordHash) -> PanelFuture<'_, ()> {
        self.change(Asked::FinishReset(account, new))
    }
    fn refuse_gift(&self, account: AccountId, order: i64) -> PanelFuture<'_, ()> {
        self.change(Asked::RefuseGift(account, order))
    }
    fn transfers(&self, _: AccountId) -> PanelFuture<'_, (Vec<OwnCharacter>, Vec<OpenExport>)> {
        Box::pin(std::future::ready(Ok(self
            .transfers
            .lock()
            .unwrap()
            .clone())))
    }
    fn give_character(
        &self,
        account: AccountId,
        character: CharacterId,
        code: ExportCode,
    ) -> PanelFuture<'_, ()> {
        *self.given.lock().unwrap() = Some(code);
        self.change(Asked::GiveCharacter(account, character))
    }
    fn take_back_character(
        &self,
        account: AccountId,
        character: CharacterId,
    ) -> PanelFuture<'_, ()> {
        self.change(Asked::TakeBack(account, character))
    }
    fn take_character(&self, account: AccountId, code: ExportCode) -> PanelFuture<'_, ()> {
        self.change(Asked::TakeCharacter(account, code))
    }
    fn two_factor(&self, _: AccountId) -> PanelFuture<'_, TwoFactor> {
        Box::pin(std::future::ready(Ok(self
            .two_factor
            .lock()
            .unwrap()
            .clone())))
    }
    fn start_two_factor(&self, account: AccountId, sealed: Vec<u8>) -> PanelFuture<'_, ()> {
        if self.answer.lock().unwrap().is_ok() {
            *self.two_factor.lock().unwrap() = TwoFactor::Pending(sealed);
        }
        self.change(Asked::StartTwoFactor(account))
    }
    fn enable_two_factor(&self, account: AccountId, verified: Vec<u8>) -> PanelFuture<'_, ()> {
        if self.answer.lock().unwrap().is_ok() {
            *self.two_factor.lock().unwrap() = TwoFactor::Enabled(verified.clone());
        }
        self.change(Asked::EnableTwoFactor(account, verified))
    }
    fn disable_two_factor(&self, account: AccountId, code: String) -> PanelFuture<'_, ()> {
        if self.answer.lock().unwrap().is_ok() {
            *self.two_factor.lock().unwrap() = TwoFactor::Off;
        }
        self.change(Asked::DisableTwoFactor(account, code))
    }
}

fn now() -> Timestamp {
    Timestamp::from_millisecond(START_MILLIS).unwrap()
}

fn in_hours(hours: i64) -> Timestamp {
    now()
        .checked_add(SignedDuration::from_hours(hours))
        .unwrap()
}

struct Fixture {
    panel: Arc<PanelState>,
    gateway: Arc<FakeGateway>,
    accounts: Arc<MemAccountRepo>,
    clock: Arc<ManualClock>,
    /// The login API's state, which the editor shares.
    login: LoginState,
    /// The panel's hasher: its runs are counted.
    passwords: PasswordHasher,
    /// The mails the panel sent.
    mail: Arc<FakeMail>,
    ali: AccountRow,
}

async fn fixture() -> Fixture {
    fixture_with(ro_util::source_limit::AllowedNetworks::EVERYWHERE).await
}

async fn fixture_with(gm_networks: ro_util::source_limit::AllowedNetworks) -> Fixture {
    fixture_of(gm_networks, true).await
}

/// The fixture with `registration` open or closed by the configuration.
async fn fixture_of(
    gm_networks: ro_util::source_limit::AllowedNetworks,
    registration: bool,
) -> Fixture {
    build(
        gm_networks,
        registration,
        ro_db::totp::TotpKey::new(TEST_TOTP_KEY),
    )
    .await
}

/// The fixture whose panel has the TOTP key `totp` (K412 (2)); `None`: the server has none.
async fn fixture_with_totp(totp: Option<ro_db::totp::TotpKey>) -> Fixture {
    build(
        ro_util::source_limit::AllowedNetworks::EVERYWHERE,
        true,
        totp,
    )
    .await
}

async fn build(
    gm_networks: ro_util::source_limit::AllowedNetworks,
    registration: bool,
    totp: Option<ro_db::totp::TotpKey>,
) -> Fixture {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    let hash = PasswordHasher::for_tests(1).hash(PASSWORD).await.unwrap();
    let ali = accounts.create("Ali", &hash).await.unwrap();
    let cfg = LoginConfig {
        bind: "127.0.0.1:0".parse().unwrap(),
        dev_bind: None,
        tls: TlsConfig {
            cert_path: "none".into(),
            key_path: "none".into(),
            ca_path: None,
        },
        server_id: 1,
        servers: Vec::new(),
        session_ttl_s: 7_200,
        lan_public_ip: None,
        limits: ro_login::LoginLimits::default(),
        gm_networks,
        pre_login_salt: None,
    };
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .build()
        .unwrap();
    let login = LoginState::new(
        &cfg,
        LoginDeps {
            accounts: accounts.clone(),
            characters: Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone())),
            settings: Arc::new(MemServerSettings::new()),
            gateway: Arc::new(NoWorld),
            passwords: PasswordHasher::for_tests(2),
            content: ContentHandle::new(content),
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(1)),
        },
    )
    .unwrap();
    let gateway = Arc::new(FakeGateway {
        asked: Mutex::default(),
        reset: Mutex::new(SealReset::None),
        answer: Mutex::new(Ok(())),
        account: Mutex::new(Ok(PanelAccount {
            is_active: true,
            cash: 1_234_567,
            has_seal_password: true,
            has_email: false,
            characters: vec![PanelCharacter {
                name: "Alp".to_owned(),
                level: 61,
                gold: 9_000,
                action_points: 77,
            }],
            premiums: Vec::new(),
        })),
        orders: Mutex::default(),
        transfers: Mutex::default(),
        given: Mutex::default(),
        registration: Mutex::new(Ok(Registration::Created(REGISTERED))),
        emails_in_use: Mutex::default(),
        adding: Mutex::new(Ok(EmailAdding::Added)),
        two_factor: Mutex::new(TwoFactor::Off),
    });
    let passwords = PasswordHasher::for_tests(2);
    let mail = Arc::new(FakeMail::default());
    let panel = Arc::new(PanelState::new(PanelDeps {
        login: login.clone(),
        gateway: gateway.clone(),
        passwords: passwords.clone(),
        rng: Box::new(StdRng::seed_from_u64(2)),
        origin: PanelOrigin::parse(ORIGIN).unwrap(),
        registration,
        mail: mail.clone(),
        totp,
    }));
    Fixture {
        panel,
        gateway,
        accounts,
        clock,
        login,
        passwords,
        mail,
        ali,
    }
}

struct Answer {
    status: StatusCode,
    headers: HeaderMap,
    body: String,
}

impl Answer {
    fn location(&self) -> &str {
        self.headers
            .get(header::LOCATION)
            .map_or("", |v| v.to_str().unwrap())
    }

    /// The `Set-Cookie` header.
    fn cookie(&self) -> &str {
        self.headers
            .get(header::SET_COOKIE)
            .map_or("", |v| v.to_str().unwrap())
    }
}

/// A browser: its cookie and address.
#[derive(Clone)]
struct Browser {
    cookie: String,
    peer: SocketAddr,
}

impl Browser {
    fn new() -> Self {
        Self {
            cookie: String::new(),
            peer: PEER.parse().unwrap(),
        }
    }
}

impl Fixture {
    async fn send(&self, request: Request<Body>, peer: SocketAddr) -> Answer {
        let response = router(self.panel.clone())
            .layer(Extension(ConnectInfo(peer)))
            .oneshot(request)
            .await
            .unwrap();
        let (status, headers) = (response.status(), response.headers().clone());
        let bytes = axum::body::to_bytes(response.into_body(), usize::MAX)
            .await
            .unwrap();
        Answer {
            status,
            headers,
            body: String::from_utf8(bytes.to_vec()).unwrap(),
        }
    }

    async fn get(&self, browser: &Browser, path: &str) -> Answer {
        let request = Request::builder()
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::COOKIE, &browser.cookie)
            .body(Body::empty())
            .unwrap();
        self.send(request, browser.peer).await
    }

    async fn post(&self, browser: &Browser, path: &str, fields: &[(&str, &str)]) -> Answer {
        let request = Request::builder()
            .method(Method::POST)
            .uri(path)
            .header(header::HOST, HOST)
            .header(header::ORIGIN, ORIGIN)
            .header(header::COOKIE, &browser.cookie)
            .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
            .body(Body::from(encoded(fields)))
            .unwrap();
        self.send(request, browser.peer).await
    }

    async fn try_login(&self, browser: &Browser, name: &str, password: &str) -> Answer {
        self.post(
            browser,
            "/panel/login",
            &[("name", name), ("password", password)],
        )
        .await
    }

    /// A browser that logged in as Ali.
    async fn logged_in(&self) -> Browser {
        let answer = self.try_login(&Browser::new(), "ali", PASSWORD).await;
        assert_eq!(answer.location(), "/panel/overview", "{}", answer.body);
        Browser {
            cookie: cookie_of(&answer),
            ..Browser::new()
        }
    }

    /// The mails sent so far. A mail goes out in a task of its own: the test's runtime has one thread,
    /// so a few turns let every waiting task run.
    async fn mails(&self) -> Vec<Mail> {
        for _ in 0..8 {
            tokio::task::yield_now().await;
        }
        self.mail.sent.lock().unwrap().clone()
    }

    /// The token of the session's forms, as its page carries it.
    async fn csrf(&self, browser: &Browser) -> String {
        let page = self.get(browser, "/panel/security").await;
        assert_eq!(page.status, StatusCode::OK, "{}", page.body);
        let (_, rest) = page.body.split_once(r#"name="csrf" value=""#).unwrap();
        rest.split_once('"').unwrap().0.to_owned()
    }

    /// Sends a form with the session's token; the page it leads to.
    async fn submit(&self, browser: &Browser, path: &str, fields: &[(&str, &str)]) -> Answer {
        let csrf = self.csrf(browser).await;
        let mut all = vec![("csrf", csrf.as_str())];
        all.extend_from_slice(fields);
        let answer = self.post(browser, path, &all).await;
        assert_eq!(answer.status, StatusCode::SEE_OTHER, "{}", answer.body);
        self.get(browser, answer.location()).await
    }
}

/// `name=value` of an answer's cookie.
fn cookie_of(answer: &Answer) -> String {
    answer.cookie().split(';').next().unwrap().to_owned()
}

fn encoded(fields: &[(&str, &str)]) -> String {
    let escape = |text: &str| -> String {
        text.bytes()
            .map(|b| {
                if b.is_ascii_alphanumeric() {
                    char::from(b).to_string()
                } else {
                    format!("%{b:02X}")
                }
            })
            .collect()
    };
    fields
        .iter()
        .map(|(key, value)| format!("{key}={}", escape(value)))
        .collect::<Vec<_>>()
        .join("&")
}

fn gift(order: i64, sent: bool, text: &str) -> PanelOrder {
    PanelOrder {
        order,
        product: text.to_owned(),
        price: 4_321,
        currency: 1,
        ordered_at: now(),
        state: OrderState::Waiting,
        gift: Some(PanelGift {
            sent,
            character: text.to_owned(),
            message: Some(text.to_owned()),
        }),
    }
}
