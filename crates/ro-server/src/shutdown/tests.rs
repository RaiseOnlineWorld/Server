//! The bounds, the latch and the steps of the shutdown that need no running server.

use std::sync::Mutex;

use ro_game::persist::DrainReport;
use ro_game::world::SessionView;
use ro_util::CharacterId;

use super::*;
use crate::tasks::TaskEnd;

/// G-Q-46: every bounded wait of the shutdown besides the drain is in the sum, and the documents state
/// it: the module documentation, `docs/tools/logging.md` and the guessed-values row.
#[test]
fn the_documented_worst_case_holds() {
    assert_eq!(
        WORST_CASE_FIXED,
        ACCEPT_STOP_LIMIT * 3
            + EVENT_STOP_LIMIT
            + SOCIAL_STOP_LIMIT
            + INSTANCE_STOP_LIMIT
            + HUNG_PLAYERS_LIST_LIMIT
            + ADMIN_STOP_LIMIT
            + POOL_CLOSE_LIMIT
    );
    // Phase 7 added the event service's 5 s (Task 5) and the open rooms' 5 s (Task 4a) to Phase 8's 40 s.
    assert_eq!(WORST_CASE_FIXED, Duration::from_secs(50));
    let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for (file, statement) in [
        (
            "docs/tools/logging.md",
            "`persistence.drain_deadline_s` + 50 s (80 s",
        ),
        (
            "docs/phase-1/guessed-values.md",
            "Worst case `drain_deadline_s` + 50 s (80 s",
        ),
        ("crates/ro-server/src/shutdown.rs", "30 s + 50 s = 80 s"),
    ] {
        let text = std::fs::read_to_string(root.join(file)).unwrap();
        assert!(text.contains(statement), "{file}: {statement}");
    }
}

/// G-Q-46: login or the side services that do not stop within their limit are aborted at it.
#[tokio::test(start_paused = true)]
async fn a_task_that_does_not_stop_in_time_is_aborted_at_the_limit() {
    let hung = WatchedTask::new(GameTask::Login, tokio::spawn(std::future::pending::<()>()));
    let start = tokio::time::Instant::now();
    assert!(!stop_within(&hung, ACCEPT_STOP_LIMIT).await);
    assert_eq!(start.elapsed(), ACCEPT_STOP_LIMIT);
    assert!(matches!(hung.ended().await, TaskEnd::Cancelled));

    // Vacuum guard: a task that ends within the limit is not aborted, and is not waited for longer.
    let quick = WatchedTask::new(
        GameTask::SideServices,
        tokio::spawn(tokio::time::sleep(Duration::from_secs(1))),
    );
    let start = tokio::time::Instant::now();
    assert!(stop_within(&quick, ACCEPT_STOP_LIMIT).await);
    assert_eq!(start.elapsed(), Duration::from_secs(1));
    assert!(matches!(quick.ended().await, TaskEnd::Returned));
}

/// A `tracing` writer that keeps every line.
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

fn session(character: Option<i64>, instance: Option<u32>) -> SessionView {
    SessionView {
        account_id: 1,
        login_name: None,
        session_live: true,
        character_id: character,
        instance_id: instance,
        admission: None,
    }
}

/// G-Q-46: one `error` line per character of an instance that did not stop, and their number.
#[test]
fn every_player_of_an_instance_that_did_not_stop_gets_its_line() {
    let overview = WorldOverview {
        sessions: vec![
            session(Some(11), Some(1)),
            session(Some(12), Some(2)),
            session(Some(13), Some(1)),
            session(None, Some(1)),
            session(Some(14), None),
        ],
        instances: Vec::new(),
    };
    let (lost, named) = named_players(
        &overview,
        &[InstanceId(1), InstanceId(3)],
        &DrainReport::default(),
    );
    assert_eq!(lost, 2);
    assert_eq!(named, vec![11, 13]);
}

/// Runs [`log_players_in`] and returns its number and the characters of its lines, each checked for
/// its level, its text and its instance (1).
fn named_players(
    overview: &WorldOverview,
    hung: &[InstanceId],
    report: &DrainReport,
) -> (usize, Vec<i64>) {
    let captured = Captured::default();
    let writer = captured.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let lost =
        tracing::subscriber::with_default(subscriber, || log_players_in(overview, hung, report));
    let text = String::from_utf8(captured.0.lock().unwrap().clone()).unwrap();
    let mut named = Vec::new();
    for line in text
        .lines()
        .filter(|l| l.contains("character not saved at shutdown: its instance did not stop"))
    {
        assert!(line.contains("ERROR"), "{line}");
        assert!(line.contains("instance_id=1"), "{line}");
        let character = line
            .split("character_id=")
            .nth(1)
            .and_then(|rest| rest.split_whitespace().next())
            .and_then(|id| id.parse::<i64>().ok());
        named.push(character.unwrap_or_else(|| panic!("no character id: {line}")));
    }
    assert_eq!(text.lines().count(), named.len(), "no other line: {text}");
    (lost, named)
}

/// G-P8-28: the players of an instance that did not stop in time, as World lists them. The instance
/// stopped later, during the drain, and the writer committed the final save of 11 (its report); 12 is
/// in an instance that stopped.
fn stuck_instance() -> WorldOverview {
    WorldOverview {
        sessions: vec![
            session(Some(11), Some(1)),
            session(Some(12), Some(2)),
            session(Some(13), Some(1)),
        ],
        instances: Vec::new(),
    }
}

/// G-P8-28: a player of an instance that did not stop, whose final save the writer committed during
/// the drain, is not named; the other player of that instance is.
#[test]
fn a_player_of_a_stuck_instance_whose_final_save_was_written_is_not_named() {
    let report = DrainReport {
        unsaved: Vec::new(),
        final_saves: [CharacterId(11), CharacterId(12)].into_iter().collect(),
    };
    let (lost, named) = named_players(&stuck_instance(), &[InstanceId(1)], &report);
    assert_eq!(lost, 1);
    assert_eq!(named, vec![13]);
    assert_eq!(unsaved_total(&report, lost), 1);
}

/// G-P8-28: when the writer wrote no save of a stuck instance, all of its players are named; a player
/// the writer named itself (a save of it waited at the deadline) is not named twice, nor counted twice.
#[test]
fn every_player_of_a_stuck_instance_without_a_written_save_is_named() {
    let (lost, named) = named_players(&stuck_instance(), &[InstanceId(1)], &DrainReport::default());
    assert_eq!(lost, 2);
    assert_eq!(named, vec![11, 13]);
    assert_eq!(unsaved_total(&DrainReport::default(), lost), 2);

    let report = DrainReport {
        unsaved: vec![CharacterId(13), CharacterId(40)],
        final_saves: std::collections::BTreeSet::new(),
    };
    let (lost, named) = named_players(&stuck_instance(), &[InstanceId(1)], &report);
    assert_eq!(lost, 1);
    assert_eq!(named, vec![11]);
    assert_eq!(
        unsaved_total(&report, lost),
        3,
        "11 here, 13 and 40 by the writer"
    );
}

/// Phase 8 Task 11: with the committed drain deadline of 30 s a player with a pending exchange kept
/// its instance for 30 s, and the shutdown gave the instance up after 10 s.
#[test]
fn a_leaving_player_never_outwaits_the_stop_of_its_instance() {
    for drain_s in [1, 5, 30, 600] {
        let wait = leave_wait(Duration::from_secs(drain_s));
        assert!(wait < INSTANCE_STOP_LIMIT, "{drain_s}");
        assert!(wait <= Duration::from_secs(drain_s));
    }
    assert_eq!(leave_wait(Duration::from_secs(30)), Duration::from_secs(5));
}

/// I-1: a stop nobody asked for ends the process with an error even when every save was made.
#[test]
fn a_stop_after_a_task_ended_is_a_failure() {
    let report = |cause, unsaved_characters| ShutdownReport {
        cause,
        instances_stopped: 1,
        instances: 1,
        unsaved_characters,
    };
    for cause in [StopCause::CtrlC, StopCause::AdminCommand] {
        assert_eq!(report(cause, Some(0)).failure(), None);
        assert!(report(cause, Some(2)).failure().unwrap().contains('2'));
        assert!(report(cause, None).failure().is_some());
    }
    let ended = StopCause::TaskEnded(GameTask::World);
    let failure = report(ended, Some(0)).failure().unwrap();
    assert!(failure.contains("world"), "{failure}");
    let failure = report(ended, Some(2)).failure().unwrap();
    assert!(
        failure.contains("world") && failure.contains('2'),
        "{failure}"
    );
}

#[tokio::test]
async fn only_the_first_request_counts() {
    let latch = ShutdownLatch::new();
    assert_eq!(latch.requested(), None);
    let waiter = tokio::spawn({
        let latch = latch.clone();
        async move { latch.wait().await }
    });
    assert!(latch.request(StopCause::CtrlC));
    assert!(!latch.request(StopCause::AdminCommand));
    assert!(!latch.clone().request(StopCause::Terminate));
    assert_eq!(latch.requested(), Some(StopCause::CtrlC));
    assert_eq!(waiter.await.ok(), Some(StopCause::CtrlC));
    // A late waiter sees the request too.
    assert_eq!(latch.wait().await, StopCause::CtrlC);
}
