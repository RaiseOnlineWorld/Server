//! A GM logs in only from the allowed networks (Phase 8 Task 21, K234 (4)).

use super::*;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_db::AccountAuthority;
use ro_util::source_limit::AllowedNetworks;

const INSIDE: &str = "192.0.2.10:50000";
const OUTSIDE: &str = "203.0.113.5:50000";

async fn office_only() -> Fixture {
    let cfg = LoginConfig {
        gm_networks: AllowedNetworks::only("192.0.2.0/24").unwrap(),
        ..config()
    };
    let f = fixture_configured(&cfg, auto_register(true), |accounts| accounts);
    for (name, authority) in [("Boss", 0), ("Helper", 250), ("Ali", 1)] {
        stored_account(&f.accounts, name, "right-pw").await;
        f.accounts.set_authority(name, authority).await.unwrap();
    }
    f
}

async fn try_from(f: &Fixture, name: &str, password: &str, peer: &str) -> Answer {
    f.login_as(name, password, peer.parse().unwrap()).await
}

/// The right password from elsewhere is answered, byte for byte, like a wrong one, and opens no session.
#[tokio::test]
async fn a_stolen_gm_password_does_not_work_elsewhere() {
    let f = office_only().await;
    for name in ["Boss", "Helper"] {
        let right = try_from(&f, name, "right-pw", OUTSIDE).await;
        let wrong = try_from(&f, name, "wrong-pw", OUTSIDE).await;
        right.assert_refusal(StatusCode::OK, facts::HTTP_REFUSAL_CREDENTIALS);
        assert_eq!((right.status, &right.bytes), (wrong.status, &wrong.bytes));
    }
    assert!(f.world.opened.lock().unwrap().is_empty());
}

#[tokio::test]
async fn gms_inside_and_players_everywhere_log_in() {
    let f = office_only().await;
    for (name, peer) in [
        ("Boss", INSIDE),
        ("Helper", INSIDE),
        ("Ali", OUTSIDE),
        ("Ali", INSIDE),
    ] {
        let answer = try_from(&f, name, "right-pw", peer).await;
        assert!(
            matches!(answer.decoded("/login"), HttpBody::LoginResponse(_)),
            "{name} from {peer}"
        );
    }
}

/// Whoever goes on guessing must not see from the waiting time that the password was right.
#[tokio::test]
async fn a_right_password_from_elsewhere_counts_as_a_failed_one() {
    let f = office_only().await;
    let mut answers = [Vec::new(), Vec::new()];
    // Two addresses, so that neither name's tries count for the other.
    let tries = [
        ("Boss", "right-pw", "203.0.113.5:1"),
        ("Helper", "wrong-pw", "203.0.113.6:1"),
    ];
    for ((name, password, peer), answers) in tries.into_iter().zip(&mut answers) {
        for _ in 0..30 {
            let answer = try_from(&f, name, password, peer).await;
            answers.push((answer.status, answer.bytes));
        }
    }
    assert_eq!(answers[0], answers[1]);
    let first = &answers[0][0];
    assert!(
        answers[0].iter().any(|a| a != first),
        "the name has to wait"
    );
}

/// P9-288: the login and every request with a session name their own address to World, which binds the
/// session of a GM to the login's address and refuses it from elsewhere (`ro-game`, `world/session.rs`).
#[tokio::test]
async fn the_login_and_every_session_request_name_their_address() {
    let f = fixture(auto_register(true));
    stored_account(&f.accounts, "Ali", "right-pw").await;
    let login: SocketAddr = PEER.parse().unwrap();
    let elsewhere: SocketAddr = OUTSIDE.parse().unwrap();
    let answer = f.login_as("Ali", "right-pw", login).await;
    let HttpBody::LoginResponse(response) = answer.decoded("/login") else {
        panic!("login refused");
    };
    for path in ["/servers", "/characters"] {
        let answer = f
            .send(
                Method::GET,
                path,
                Some(&response.token),
                Body::empty(),
                elsewhere,
            )
            .await;
        assert_eq!(answer.status, StatusCode::OK, "{path}");
    }
    assert_eq!(
        *f.world.froms.lock().unwrap(),
        [
            ("open", login.ip()),
            ("session", elsewhere.ip()),
            ("session", elsewhere.ip()),
        ]
    );
}

/// The value of `ro_gm_logins_total` at the game's login for `result`.
fn gm_logins(metrics: &PrometheusHandle, result: &str) -> Option<f64> {
    let result = format!("result=\"{result}\"");
    metrics
        .render()
        .lines()
        .filter(|line| line.starts_with("ro_gm_logins_total{"))
        .find(|line| line.contains("kind=\"game\"") && line.contains(&result))
        .and_then(|line| line.rsplit(' ').next())
        .and_then(|value| value.parse().ok())
}

/// G-P8-38: every GM login at the game is counted, which the alert `GmLoggedIn` watches; a player's login is
/// not, and neither is a GM's right password from elsewhere (that is `refused`, alert `GmLoginRefused`).
#[tokio::test]
async fn a_gm_login_is_counted_and_a_players_is_not() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let f = office_only().await;
    // Vacuum guard: the series are there at zero before the first login.
    assert_eq!(
        gm_logins(&metrics, "accepted"),
        Some(0.0),
        "{}",
        metrics.render()
    );
    assert_eq!(gm_logins(&metrics, "refused"), Some(0.0));

    for (name, peer, accepted, refused) in [
        ("Ali", OUTSIDE, 0.0, 0.0),
        ("Ali", INSIDE, 0.0, 0.0),
        ("Boss", INSIDE, 1.0, 0.0),
        ("Helper", INSIDE, 2.0, 0.0),
        ("Boss", OUTSIDE, 2.0, 1.0),
    ] {
        try_from(&f, name, "right-pw", peer).await;
        assert_eq!(
            (
                gm_logins(&metrics, "accepted"),
                gm_logins(&metrics, "refused")
            ),
            (Some(accepted), Some(refused)),
            "after {name} from {peer}"
        );
    }
    // A wrong password of a GM is no GM login.
    try_from(&f, "Boss", "wrong-pw", INSIDE).await;
    assert_eq!(gm_logins(&metrics, "accepted"), Some(2.0));
    assert_eq!(gm_logins(&metrics, "refused"), Some(1.0));
}
