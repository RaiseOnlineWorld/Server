//! The limits of `/login` (Phase 8 Task 3, G-P8-14) through the router: failed logins, new accounts,
//! equal work for unknown names, and forty players behind one address.

use super::*;
use ro_login::LoginLimits;

const WAIT: &str = facts::HTTP_REFUSAL_LOGIN_WAIT;
const CREDENTIALS: &str = facts::HTTP_REFUSAL_CREDENTIALS;

fn peer(n: u8) -> SocketAddr {
    SocketAddr::from(([198, 51, 100, n], 40_000))
}

fn limited(limits: LoginLimits, auto: bool) -> Fixture {
    let cfg = LoginConfig { limits, ..config() };
    fixture_configured(&cfg, auto_register(auto), |accounts| accounts)
}

fn is_accepted(answer: &Answer) -> bool {
    matches!(answer.decoded("/login"), HttpBody::LoginResponse(_))
}

/// The message of a refused login.
async fn refusal(f: &Fixture, name: &str, password: &str, peer: SocketAddr) -> String {
    let answer = f.login_as(name, password, peer).await;
    answer.json()["message"]
        .as_str()
        .unwrap_or_default()
        .to_owned()
}

/// Counts Argon2 runs, not time: an unknown name, an unknown name without a password and a wrong
/// password cost one each.
#[tokio::test]
async fn an_unknown_name_costs_the_same_work_as_a_wrong_password() {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let accounts = Arc::new(MemAccountRepo::new(clock.clone()));
    stored_account(&accounts, "Ali", "right-pw").await;
    let passwords = PasswordHasher::for_tests(2);
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(dorion())
        .build()
        .unwrap();
    let state = LoginState::new(
        &config(),
        LoginDeps {
            accounts: accounts.clone(),
            characters: Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone())),
            settings: Arc::new(auto_register(false)),
            gateway: Arc::new(FakeWorld::default()),
            passwords: passwords.clone(),
            content: ContentHandle::new(content),
            clock: clock.clone() as Arc<dyn Clock>,
            rng: Box::new(StdRng::seed_from_u64(FIXTURE_SEED)),
        },
    )
    .unwrap();
    let f = Fixture {
        characters: Arc::new(MemCharacterRepo::new(accounts.clone(), clock.clone())),
        world: Arc::new(FakeWorld::default()),
        state,
        clock,
        accounts,
    };
    for (name, password) in [
        ("Ali", "wrong-pw"),
        ("Nobody", "wrong-pw"),
        ("Nobody", ""),
        ("Ali", ""),
    ] {
        let before = passwords.runs();
        assert_eq!(refusal(&f, name, password, peer(1)).await, CREDENTIALS);
        assert_eq!(passwords.runs() - before, 1, "{name} {password:?}");
    }
}

/// Five failures are free; after the sixth the name waits a minute at this address, also with the
/// right password, and its password is not looked at. Another address logs in to it meanwhile.
#[tokio::test]
async fn a_name_waits_only_where_it_failed() {
    let f = limited(LoginLimits::default(), true);
    assert!(is_accepted(&f.login_as("Ali", "right-pw", peer(1)).await));
    for _ in 0..6 {
        assert_eq!(refusal(&f, "Ali", "wrong", peer(1)).await, CREDENTIALS);
    }
    f.login_as("ali", "right-pw", peer(1))
        .await
        .assert_refusal(StatusCode::OK, WAIT);
    assert!(is_accepted(&f.login_as("Ali", "right-pw", peer(2)).await));
    assert!(
        is_accepted(&f.login_as("Neighbour", "pw-pw-pw", peer(1)).await),
        "the others behind the address"
    );
    f.clock.advance(Duration::from_secs(60));
    assert!(is_accepted(&f.login_as("Ali", "right-pw", peer(1)).await));
}

#[tokio::test]
async fn automatic_accounts_per_source_are_limited() {
    let limits = LoginLimits {
        new_accounts: 2,
        ..LoginLimits::default()
    };
    let f = limited(limits, true);
    assert!(is_accepted(&f.login_as("New1", "pw-pw-pw", peer(1)).await));
    assert!(is_accepted(&f.login_as("New2", "pw-pw-pw", peer(1)).await));
    assert_eq!(refusal(&f, "New3", "pw-pw-pw", peer(1)).await, WAIT);
    assert!(f.accounts.find_by_login("New3").await.unwrap().is_none());
    // Accounts that exist log in, another address makes its own, and an hour later there is room.
    assert!(is_accepted(&f.login_as("New1", "pw-pw-pw", peer(1)).await));
    assert!(is_accepted(&f.login_as("New3", "pw-pw-pw", peer(2)).await));
    f.clock.advance(Duration::from_secs(3_600));
    assert!(is_accepted(&f.login_as("New4", "pw-pw-pw", peer(1)).await));
}

/// A name tried from more than twenty addresses: its answers take two seconds more, for the right
/// password and a wrong one alike, and its player gets in.
#[tokio::test(start_paused = true)]
async fn a_name_tried_from_many_sources_is_answered_later() {
    let f = limited(LoginLimits::default(), true);
    assert!(is_accepted(&f.login_as("Ali", "right-pw", peer(200)).await));
    let slow = Duration::from_secs(2);
    for n in 0..21 {
        let started = tokio::time::Instant::now();
        assert_eq!(refusal(&f, "Ali", "wrong", peer(n)).await, CREDENTIALS);
        assert_eq!(started.elapsed() >= slow, n == 20, "address {n}");
    }
    let started = tokio::time::Instant::now();
    assert!(is_accepted(&f.login_as("Ali", "right-pw", peer(200)).await));
    assert!(started.elapsed() >= slow);
    let started = tokio::time::Instant::now();
    assert!(is_accepted(
        &f.login_as("Kaan", "pw-pw-pw", peer(200)).await
    ));
    assert!(started.elapsed() < slow, "another name");
}

/// An internet cafe on the first day with the committed limits: forty players behind one address make
/// their accounts, some mistype, all log in again after a restart, and somebody else there guesses
/// passwords. Nobody is refused for the others. (The zone's part of this comes with Task 4.)
#[tokio::test]
async fn the_assumed_players_of_one_address_log_in_and_return_after_a_restart() {
    const PLAYERS: usize = 40;
    let f = limited(LoginLimits::default(), true);
    let cafe = peer(9);
    let name = |n: usize| format!("Player{n}");
    for n in 0..PLAYERS {
        assert!(is_accepted(&f.login_as(&name(n), "pw-pw-pw", cafe).await));
        if n % 4 == 0 {
            assert_eq!(refusal(&f, &name(n), "typo", cafe).await, CREDENTIALS);
        }
    }
    // All at once, as after a restart of the server.
    let answers = futures::future::join_all((0..PLAYERS).map(|n| {
        let (f, name) = (&f, name(n));
        async move { f.login_as(&name, "pw-pw-pw", cafe).await }
    }))
    .await;
    assert_eq!(answers.len(), PLAYERS, "vacuum guard");
    assert!(answers.iter().all(is_accepted));
    // Somebody there guesses until every name waits: six times each, more than the address may fail.
    let limits = LoginLimits::default();
    let mut looked_at = 0;
    for n in 0..PLAYERS * 8 {
        if refusal(&f, &name(n % PLAYERS), "guess", cafe).await == CREDENTIALS {
            looked_at += 1;
        }
    }
    assert_eq!(looked_at, PLAYERS * 6, "the rest was held back");
    assert!(looked_at > usize::try_from(limits.failed_logins).unwrap());
    // The guessed names wait at this address, and only here; a player nobody guessed at gets in.
    assert!(is_accepted(
        &f.login_as("Player1", "pw-pw-pw", peer(10)).await
    ));
    assert!(is_accepted(
        &f.login_as("Unguessed", "pw-pw-pw", cafe).await
    ));
}
