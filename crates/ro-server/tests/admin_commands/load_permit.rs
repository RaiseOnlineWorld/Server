//! The permit of the load client (Phase 8 Task 30, K228 (5)): only a server started with `load_test` and an
//! admin API with a token give one, one run at a time, and the permit ends with the run.

use super::{call, free};
use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_admin::{CommandHandler, CommandRegistry};
use ro_server::load_permit::{
    CHECK_COMMAND, END_COMMAND, LoadPermits, LoadSwitch, MAX_RUN_MINUTES, PERMIT_BYTES,
    PERMIT_COMMAND, RUN_GRACE, handler, register_load_permit,
};
use ro_util::{Clock, ManualClock};
use std::sync::Arc;
use std::time::Duration;

const START_MILLIS: i64 = 1_765_000_000_000;

fn permits(load_test: bool, admin_token: bool) -> (Arc<LoadPermits>, Arc<ManualClock>) {
    let clock = Arc::new(ManualClock::new(START_MILLIS));
    let permits = LoadPermits::new(
        LoadSwitch {
            load_test,
            admin_token,
        },
        clock.clone() as Arc<dyn Clock>,
        Box::new(StdRng::seed_from_u64(31)),
    );
    (Arc::new(permits), clock)
}

fn command(permits: &Arc<LoadPermits>, name: &str) -> CommandHandler {
    handler(name, permits).unwrap()
}

/// The permit of a granted answer.
fn permit_of(answer: &serde_json::Value) -> String {
    answer["permit"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn a_permit_needs_the_admin_token_and_ends_with_the_run() {
    // Without the switch, or without the admin token: refused with the reason, nothing held.
    for (load_test, admin_token, reason) in [
        (false, true, "load_test"),
        (false, false, "load_test"),
        (true, false, "token"),
    ] {
        let (permits, _) = permits(load_test, admin_token);
        let (refused, _) = call(&command(&permits, PERMIT_COMMAND), "10").await;
        let refused = refused.unwrap_err();
        assert!(
            refused.contains(reason),
            "{load_test} {admin_token}: {refused}"
        );
    }
    let (permits, clock) = permits(true, true);
    let ask = command(&permits, PERMIT_COMMAND);
    let check = command(&permits, CHECK_COMMAND);
    let end = command(&permits, END_COMMAND);
    // A run's length is 1 to a day.
    for bad in ["0", "-1", "ten", "", "10 11"] {
        assert!(call(&ask, bad).await.0.is_err(), "{bad:?}");
    }
    assert!(
        call(&ask, &(MAX_RUN_MINUTES + 1).to_string())
            .await
            .0
            .is_err()
    );
    // Both: a permit for 10 minutes, never written to a log.
    let (granted, log) = call(&ask, "10").await;
    let granted = granted.unwrap();
    let permit = permit_of(&granted);
    assert_eq!(permit.len(), PERMIT_BYTES * 2);
    assert!(permit.bytes().all(|b| b.is_ascii_hexdigit()), "{permit}");
    assert!(
        log.contains("permit"),
        "vacuum guard: the grant is logged: {log}"
    );
    assert!(!log.contains(&permit), "{log}");
    let lasts = 10 * 60 + i64::try_from(RUN_GRACE.as_secs()).unwrap();
    let ends = START_MILLIS / 1000 + lasts;
    assert_eq!(granted["ends_at_unix_s"], ends);
    // One run at a time.
    let (second, _) = call(&ask, "5").await;
    assert!(second.unwrap_err().contains("one run at a time"));
    // The check: the permit holds, another text does not.
    let holds = |answer: Result<serde_json::Value, String>| answer.unwrap()["valid"] == true;
    assert!(holds(call(&check, &permit).await.0));
    assert!(!holds(call(&check, &"0".repeat(PERMIT_BYTES * 2)).await.0));
    assert!(!holds(call(&check, "short").await.0));
    // It ends with the run's minutes and the grace: one second before, it holds.
    clock.advance(Duration::from_secs(u64::try_from(lasts - 1).unwrap()));
    assert!(holds(call(&check, &permit).await.0));
    clock.advance(Duration::from_secs(1));
    assert!(!holds(call(&check, &permit).await.0));
    // A new run gets a new permit; its end ends it before its time, and only its own text does.
    let next = permit_of(&call(&ask, "10").await.0.unwrap());
    assert_ne!(next, permit);
    let ended = |answer: Result<serde_json::Value, String>| answer.unwrap()["ended"] == true;
    assert!(!ended(call(&end, &permit).await.0), "the old permit");
    assert!(holds(call(&check, &next).await.0), "vacuum guard");
    assert!(ended(call(&end, &next).await.0));
    assert!(!holds(call(&check, &next).await.0));
    assert!(!ended(call(&end, &next).await.0), "ended once");
    // Then the next run may start at once.
    assert!(call(&ask, "10").await.0.is_ok());
}

/// The three commands are registered on every server, so the client hears the reason of a refusal.
#[test]
fn the_permit_commands_are_registered() {
    let (permits, _) = permits(false, false);
    let mut registry = CommandRegistry::new();
    for name in [PERMIT_COMMAND, CHECK_COMMAND, END_COMMAND] {
        assert!(
            free(&mut CommandRegistry::new(), name),
            "vacuum guard: {name}"
        );
    }
    register_load_permit(&mut registry, &permits).unwrap();
    for name in [PERMIT_COMMAND, CHECK_COMMAND, END_COMMAND] {
        assert!(!free(&mut registry, name), "{name}");
    }
    assert!(handler("load_permits", &permits).is_none());
}
