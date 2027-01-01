//! The account web panel against the running server and a database (Phase 8 Task 12): the bridge to the
//! game's protection-password desk, the end of an account's sessions, and the listener.

use std::sync::Arc;
use std::time::Duration;

use reqwest::header;
use ro_db::{
    AccountEventKind, AccountRepo, AccountRow, NewListener, PasswordHash, PasswordHasher,
    PgAccountEvents, PgAccountRepo, PgPool, SealReset,
};
use ro_game::item::service::{
    SealChanged, SealChanges, SealCheck, SealDesk, SealPassword, SealPurpose, SealVerdict,
    spawn_seal_desk_with_changes,
};
use ro_login::panel::{PanelFailure, PanelGateway as _};
use ro_server::account_panel::PanelBridge;
use ro_server::config::PanelSection;
use ro_util::{Clock, ManualClock};
use tokio::sync::{mpsc, oneshot};

use super::*;

const OLD: &str = "1234";
const NEW: &str = "5678";
const ORIGIN: &str = "http://localhost:9250";
const HOST: &str = "localhost:9250";

struct Panel {
    server: Server,
    bridge: PanelBridge,
    /// The desk as an instance asks it.
    desk: SealDesk,
    clock: Arc<ManualClock>,
    asked: mpsc::Receiver<ro_util::AccountId>,
    /// The hash a player in the game was loaded with.
    loaded: PasswordHash,
}

async fn set_seal(pool: &PgPool, account: &AccountRow, hash: &PasswordHash) {
    sqlx::query("UPDATE game.account SET seal_password_hash = $2 WHERE account_id = $1")
        .bind(account.id.0)
        .bind(hash.as_str())
        .execute(pool)
        .await
        .unwrap();
}

/// A bridge with a desk of its own, on the World and the database of a running server.
async fn panel(db: &TestDb) -> Panel {
    panel_with(db, PasswordHasher::for_tests(2), |changes| changes).await
}

/// [`panel`] with a desk that checks with `hasher`; the bridge tells the desk's changes to what `between`
/// makes of the desk's address.
async fn panel_with(
    db: &TestDb,
    hasher: PasswordHasher,
    between: impl FnOnce(SealChanges) -> SealChanges,
) -> Panel {
    panel_wired(db, hasher, |desk| desk, between).await
}

/// [`panel_with`] whose bridge also asks the desk through what `asking` makes of the desk's address. The
/// player in the game asks the desk itself ([`Panel::desk`]).
async fn panel_wired(
    db: &TestDb,
    hasher: PasswordHasher,
    asking: impl FnOnce(SealDesk) -> SealDesk,
    between: impl FnOnce(SealChanges) -> SealChanges,
) -> Panel {
    let server = start(db).await;
    let clock = Arc::new(ManualClock::new(1_800_000_000_000));
    let (desk, changes) =
        spawn_seal_desk_with_changes(hasher, Arc::clone(&clock) as Arc<dyn Clock>);
    let (reset_asked, asked) = mpsc::channel(4);
    let bridge = PanelBridge::new(
        db.pool(),
        server.running.world().clone(),
        (asking(desk.clone()), between(changes)),
        reset_asked,
        Arc::clone(&clock) as Arc<dyn Clock>,
    );
    Panel {
        server,
        bridge,
        desk,
        clock,
        asked,
        loaded: PasswordHasher::for_tests(1).hash(OLD).await.unwrap(),
    }
}

impl Panel {
    /// A protection asked for in the game with `typed`, by a player loaded with the old password.
    async fn in_game(&self, account: &AccountRow, typed: &str) -> SealVerdict {
        self.ask_in_game(account, typed).await.unwrap()
    }

    /// [`Self::in_game`] without waiting for the answer.
    fn ask_in_game(&self, account: &AccountRow, typed: &str) -> oneshot::Receiver<SealVerdict> {
        let (reply, answer) = oneshot::channel();
        let check = SealCheck {
            account: account.id,
            password: SealPassword::from_text(typed).unwrap(),
            stored: Some(self.loaded.clone()),
            purpose: SealPurpose::Lock,
            reply,
        };
        self.desk.try_send(check).unwrap();
        answer
    }

    async fn change(&self, account: &AccountRow, old: &str) -> Result<(), PanelFailure> {
        self.change_to(account, old, NEW).await
    }

    async fn change_to(
        &self,
        account: &AccountRow,
        old: &str,
        new: &str,
    ) -> Result<(), PanelFailure> {
        let new = PasswordHasher::for_tests(1).hash(new).await.unwrap();
        self.bridge
            .change_seal_password(account.id, old.to_owned(), new)
            .await
    }

    /// The protection password the database holds: whether it is `typed`.
    async fn stored_is(&self, db: &TestDb, account: &AccountRow, typed: &str) -> bool {
        let stored: String =
            sqlx::query_scalar("SELECT seal_password_hash FROM game.account WHERE account_id = $1")
                .bind(account.id.0)
                .fetch_one(db.pool())
                .await
                .unwrap();
        let stored = PasswordHash::new(stored).unwrap();
        PasswordHasher::for_tests(1)
            .verify(typed, &stored)
            .await
            .unwrap()
    }
}

/// The player in the game still carries the hash it was loaded with, and only the new password passes.
#[tokio::test]
async fn the_new_seal_password_works_in_the_running_game() {
    let db = TestDb::pooled().await;
    let p = panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    assert_eq!(p.change(&ali, OLD).await, Err(PanelFailure::NoSealPassword));
    set_seal(db.pool(), &ali, &p.loaded).await;
    assert_eq!(p.in_game(&ali, OLD).await, SealVerdict::Correct);
    assert_eq!(p.change(&ali, OLD).await, Ok(()));
    assert_eq!(p.in_game(&ali, NEW).await, SealVerdict::Correct);
    assert!(matches!(p.in_game(&ali, OLD).await, SealVerdict::Wrong(_)));
    // The panel judges by the new one as well, and memory and database agree.
    assert!(matches!(
        p.change(&ali, OLD).await,
        Err(PanelFailure::WrongSealPassword(_))
    ));
    let stored: String =
        sqlx::query_scalar("SELECT seal_password_hash FROM game.account WHERE account_id = $1")
            .bind(ali.id.0)
            .fetch_one(db.pool())
            .await
            .unwrap();
    let stored = PasswordHash::new(stored).unwrap();
    let hasher = PasswordHasher::for_tests(1);
    assert!(hasher.verify(NEW, &stored).await.unwrap());
    p.server.running.shutdown(StopCause::Requested).await;
}

/// K198 (1): one count. Three wrong ones here and three in the game start the wait in both places.
#[tokio::test]
async fn wrong_old_passwords_on_the_panel_count_toward_the_wait() {
    let db = TestDb::pooled().await;
    let p = panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    set_seal(db.pool(), &ali, &p.loaded).await;
    for _ in 0..3 {
        assert_eq!(
            p.change(&ali, "9999").await,
            Err(PanelFailure::WrongSealPassword(Duration::ZERO))
        );
    }
    for wait in [0, 0, 60] {
        assert_eq!(
            p.in_game(&ali, "9999").await,
            SealVerdict::Wrong(Duration::from_secs(wait))
        );
    }
    let minute = Duration::from_secs(60);
    assert_eq!(
        p.change(&ali, OLD).await,
        Err(PanelFailure::SealWait(minute)),
        "the right one is not heard meanwhile"
    );
    p.clock.advance(minute);
    assert_eq!(p.change(&ali, OLD).await, Ok(()));
    p.server.running.shutdown(StopCause::Requested).await;
}

/// A protection asked for in the game is under way, held at the hasher, while the panel changes the password:
/// it is judged by the password of its time, and afterwards the game, the panel and the database know one
/// password, the new one.
#[tokio::test]
async fn a_change_during_a_protection_request_keeps_one_password() {
    let db = TestDb::pooled().await;
    let permits = Arc::new(tokio::sync::Semaphore::new(0));
    let hasher = PasswordHasher::with_limiter(Arc::clone(&permits));
    let p = panel_with(&db, hasher, |changes| changes).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    set_seal(db.pool(), &ali, &p.loaded).await;
    let mut request = p.ask_in_game(&ali, OLD);
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
    assert_eq!(
        request.try_recv(),
        Err(oneshot::error::TryRecvError::Empty),
        "vacuum guard: the request is under way"
    );
    // The change reads the database and queues its own check behind the request; then the hasher runs.
    let release = async {
        tokio::time::sleep(Duration::from_millis(200)).await;
        permits.add_permits(8);
    };
    let (changed, ()) = tokio::join!(p.change(&ali, OLD), release);
    assert_eq!(changed, Ok(()));
    assert_eq!(request.await.unwrap(), SealVerdict::Correct);
    assert_eq!(p.in_game(&ali, NEW).await, SealVerdict::Correct);
    assert!(matches!(p.in_game(&ali, OLD).await, SealVerdict::Wrong(_)));
    assert!(matches!(
        p.change(&ali, OLD).await,
        Err(PanelFailure::WrongSealPassword(_))
    ));
    assert!(p.stored_is(&db, &ali, NEW).await);
    assert!(!p.stored_is(&db, &ali, OLD).await);
    p.server.running.shutdown(StopCause::Requested).await;
}

/// Two changes one after the other from two sessions, the second made while the word of the first is still on
/// its way to the desk: the desk hears them in the order of their commits, so it keeps the password the
/// database holds. The way to the desk here delivers a later word before one it holds, as a busy scheduler
/// may.
#[tokio::test]
async fn two_changes_at_once_leave_the_game_the_password_of_the_database() {
    const LAST: &str = "2468";
    let db = TestDb::pooled().await;
    let (door, mut told) = mpsc::channel::<SealChanged>(4);
    let mut desk_changes = None;
    let p = panel_with(&db, PasswordHasher::for_tests(2), |changes| {
        desk_changes = Some(changes);
        door
    })
    .await;
    let desk_changes = desk_changes.unwrap();
    let (ali, _) = account_with_character(&db, "Ali").await;
    set_seal(db.pool(), &ali, &p.loaded).await;
    // The pinned changes borrow the panel to the end of this block; the server stops after it.
    {
        let first = p.change_to(&ali, OLD, NEW);
        tokio::pin!(first);
        let held = tokio::select! {
            held = told.recv() => held.unwrap(),
            done = &mut first => panic!("the first change ended before it told the desk: {done:?}"),
        };
        // The database holds the first change already: the second session changes it again.
        assert!(p.stored_is(&db, &ali, NEW).await);
        let second = p.change_to(&ali, NEW, LAST);
        tokio::pin!(second);
        let overtaking = tokio::time::timeout(Duration::from_secs(2), async {
        tokio::select! {
            next = told.recv() => next.unwrap(),
            done = &mut second => panic!("the second change ended before it told the desk: {done:?}"),
        }
    })
    .await;
        // A word that overtook the held one reaches the desk first.
        if let Ok(next) = overtaking {
            desk_changes.send(next).await.unwrap();
        }
        desk_changes.send(held).await.unwrap();
        let forward = tokio::spawn(async move {
            while let Some(next) = told.recv().await {
                desk_changes.send(next).await.unwrap();
            }
        });
        let (first, second) = tokio::join!(first, second);
        assert_eq!((first, second), (Ok(()), Ok(())));
        assert!(p.stored_is(&db, &ali, LAST).await);
        assert_eq!(p.in_game(&ali, LAST).await, SealVerdict::Correct);
        for older in [OLD, NEW] {
            assert!(
                matches!(p.in_game(&ali, older).await, SealVerdict::Wrong(_)),
                "{older}"
            );
        }
        forward.abort();
    }
    p.server.running.shutdown(StopCause::Requested).await;
}

/// K374 (3): two sessions change the protection password from the same old one at once. Both judged the
/// old password before either wrote; the one that writes second is told that the password changed
/// meanwhile, writes nothing and tells the desk nothing. The database and the game keep the winner's
/// password, the account stays open, and the loser's next try with that password goes through.
#[tokio::test]
async fn a_lost_seal_race_is_told_and_the_winner_stands() {
    const LAST: &str = "2468";
    let db = TestDb::pooled().await;
    let (door, mut asked_desk) = mpsc::channel::<SealCheck>(4);
    let mut real_desk = None;
    let p = panel_wired(
        &db,
        PasswordHasher::for_tests(2),
        |desk| {
            real_desk = Some(desk);
            door
        },
        |changes| changes,
    )
    .await;
    let real_desk = real_desk.unwrap();
    let (ali, _) = account_with_character(&db, "Ali").await;
    set_seal(db.pool(), &ali, &p.loaded).await;
    // The pinned changes borrow the panel to the end of this block; the server stops after it.
    {
        let to_new = p.change_to(&ali, OLD, NEW);
        let to_last = p.change_to(&ali, OLD, LAST);
        tokio::pin!(to_new, to_last);
        // Both read the old hash and ask the desk before either is judged, so neither has written.
        let mut held = Vec::new();
        while held.len() < 2 {
            tokio::select! {
                check = asked_desk.recv() => held.push(check.unwrap()),
                done = &mut to_new => panic!("the first change ended before it was judged: {done:?}"),
                done = &mut to_last => panic!("the second change ended before it was judged: {done:?}"),
            }
        }
        for check in &held {
            assert_eq!(
                check.stored.as_ref(),
                Some(&p.loaded),
                "vacuum guard: both judge the old password"
            );
        }
        for check in held {
            real_desk.send(check).await.unwrap();
        }
        let forward = tokio::spawn(async move {
            while let Some(next) = asked_desk.recv().await {
                real_desk.send(next).await.unwrap();
            }
        });
        let (to_new, to_last) = tokio::join!(to_new, to_last);
        let (winner, loser) = match (to_new, to_last) {
            (Ok(()), Err(PanelFailure::SealChangedMeanwhile)) => (NEW, LAST),
            (Err(PanelFailure::SealChangedMeanwhile), Ok(())) => (LAST, NEW),
            other => panic!("one change wins, the other is told it lost: {other:?}"),
        };
        assert!(p.stored_is(&db, &ali, winner).await);
        assert!(!p.stored_is(&db, &ali, loser).await);
        assert_eq!(p.in_game(&ali, winner).await, SealVerdict::Correct);
        // The session's next request is served: the account is not gone.
        let account = p.bridge.account(ali.id).await;
        assert!(
            matches!(&account, Ok(found) if found.is_active),
            "{account:?}"
        );
        // Tried again with the password that won, the lost change goes through.
        assert_eq!(p.change_to(&ali, winner, loser).await, Ok(()));
        assert!(p.stored_is(&db, &ali, loser).await);
        assert_eq!(p.in_game(&ali, loser).await, SealVerdict::Correct);
        forward.abort();
    }
    p.server.running.shutdown(StopCause::Requested).await;
}

/// K233 (3): the whole way of a forgotten password, and the waits it was guessed with are over.
#[tokio::test]
async fn a_finished_reset_works_in_the_running_game() {
    let db = TestDb::pooled().await;
    let mut p = panel(&db).await;
    let (ali, _) = account_with_character(&db, "Ali").await;
    set_seal(db.pool(), &ali, &p.loaded).await;
    for _ in 0..6 {
        p.in_game(&ali, "9999").await;
    }
    p.bridge.request_reset(ali.id).await.unwrap();
    assert_eq!(p.asked.try_recv(), Ok(ali.id), "the player is told at once");
    let new = PasswordHasher::for_tests(1).hash(NEW).await.unwrap();
    assert_eq!(
        p.bridge.finish_reset(ali.id, new.clone()).await,
        Err(PanelFailure::Reset)
    );
    p.clock.advance(Duration::from_secs(72 * 3_600));
    assert!(matches!(
        p.bridge.reset(ali.id).await,
        Ok(SealReset::Open(_))
    ));
    p.bridge.finish_reset(ali.id, new).await.unwrap();
    assert_eq!(p.in_game(&ali, NEW).await, SealVerdict::Correct);
    assert!(matches!(p.in_game(&ali, OLD).await, SealVerdict::Wrong(_)));
    p.server.running.shutdown(StopCause::Requested).await;
}

/// The end of an account's sessions reaches the player in the game: its connection closes.
#[tokio::test]
async fn the_end_of_the_sessions_disconnects_the_player() {
    let db = TestDb::pooled().await;
    let p = panel(&db).await;
    let (ali, _, key, mut client) = join(&p.server, &db, "Ali").await;
    p.bridge.end_game_sessions(ali.id).await.unwrap();
    while client.recv().await.is_some() {}
    assert!(
        p.server
            .running
            .world()
            .session_account(&key)
            .await
            .is_err()
    );
    p.server.running.shutdown(StopCause::Requested).await;
}

/// The panel on its own listener: the login page over HTTP, a login with the account of the game, and
/// the login in the history.
#[tokio::test]
async fn the_panel_serves_on_its_own_listener() {
    let db = TestDb::pooled().await;
    seed(&db).await;
    let mut rows = common::network_rows(Mode::Development, common::free_zone_port());
    rows.listeners.push(NewListener {
        service: ListenerService::AccountPanel,
        listen_ip: std::net::Ipv4Addr::LOCALHOST.into(),
        port: 0,
        advertised_host: None,
        tls: false,
        enabled: true,
        sort_order: 0,
    });
    assert!(
        PgGameServerRepo::new(db.pool().clone())
            .insert_if_empty(&rows)
            .await
            .unwrap()
    );
    let (certs, logs) = (certs(), tempfile::tempdir().unwrap());
    let configured = |with_section: bool| {
        let mut cfg = config(&db, Mode::Development, CLIENT_BUILD, logs.path(), &certs);
        cfg.panel = with_section.then(|| PanelSection {
            origin: ORIGIN.to_owned(),
            tls: None,
            connections: std::num::NonZeroUsize::new(1_024).unwrap(),
            registration: true,
            mail: ro_server::config::PanelMail::Log,
            mail_dir: std::path::PathBuf::from("tmp/panel-mail"),
            trusted_proxy: None,
        });
        cfg
    };
    // A row without the section is a boot error, not a panel without an address.
    let error = common::boot_retrying(&db, || configured(false))
        .await
        .err()
        .expect("the boot must fail");
    assert!(error.to_string().contains("[panel]"), "{error}");

    let running = common::boot_retrying(&db, || configured(true))
        .await
        .unwrap();
    let hash = PasswordHasher::for_tests(1)
        .hash("right-password")
        .await
        .unwrap();
    let accounts = PgAccountRepo::new(db.pool().clone());
    let ali = accounts.create("Ali", &hash).await.unwrap();
    let addr = running.addrs().panel.expect("the panel is bound");
    let client = reqwest::Client::builder()
        .redirect(reqwest::redirect::Policy::none())
        .build()
        .unwrap();
    let page = client
        .get(format!("http://{addr}/panel/login"))
        .header(header::HOST, HOST)
        .send()
        .await
        .unwrap();
    assert_eq!(page.status(), 200);
    assert!(page.headers().contains_key(header::CONTENT_SECURITY_POLICY));
    let login = client
        .post(format!("http://{addr}/panel/login"))
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("name=Ali&password=right-password")
        .send()
        .await
        .unwrap();
    assert_eq!(login.status(), 303);
    let cookie = login.headers()[header::SET_COOKIE].to_str().unwrap();
    let cookie = cookie.split(';').next().unwrap().to_owned();
    let overview = client
        .get(format!("http://{addr}/panel/overview"))
        .header(header::HOST, HOST)
        .header(header::COOKIE, cookie)
        .send()
        .await
        .unwrap();
    assert_eq!(overview.status(), 200);
    assert!(overview.text().await.unwrap().contains("Rise Cash"));
    let events = PgAccountEvents::new(db.pool().clone())
        .for_owner(ali.id, 10)
        .await
        .unwrap();
    let kinds: Vec<_> = events.iter().map(|e| e.kind).collect();
    assert_eq!(kinds, [AccountEventKind::PanelLogin]);

    // K308 (8): the registration page makes an account with its e-mail address, logged in at once.
    let made = client
        .post(format!("http://{addr}/panel/register"))
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("name=Kaan&email=kaan%40example.org&password=kaan-password&again=kaan-password")
        .send()
        .await
        .unwrap();
    assert_eq!(made.status(), 303);
    assert_eq!(made.headers()[header::LOCATION], "/panel/overview");
    let kaan = accounts.find_by_login("kaan").await.unwrap().unwrap();
    assert_eq!(kaan.email.as_deref(), Some("kaan@example.org"));
    assert!(
        PasswordHasher::for_tests(1)
            .verify("kaan-password", &kaan.password_hash)
            .await
            .unwrap()
    );
    // K309 (2): the address belongs to Kaan now, in any case.
    let again = client
        .post(format!("http://{addr}/panel/register"))
        .header(header::HOST, HOST)
        .header(header::ORIGIN, ORIGIN)
        .header(header::CONTENT_TYPE, "application/x-www-form-urlencoded")
        .body("name=Ayse&email=KAAN%40example.org&password=ayse-password&again=ayse-password")
        .send()
        .await
        .unwrap();
    assert_eq!(again.status(), 409);
    assert!(
        again
            .text()
            .await
            .unwrap()
            .contains("This e-mail address belongs to another account")
    );
    assert!(accounts.find_by_login("ayse").await.unwrap().is_none());
    running.shutdown(StopCause::Requested).await;
}
