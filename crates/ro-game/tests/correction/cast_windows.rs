//! The K96 cast windows: the sprint run, the state flags, unknown or off-bar skills, slows, recasts,
//! speeds beyond u16 and long speed buffs.

use super::*;

/// E2E-A and fix round 2 (review I-6, controller ruling d), since Task 28 through the buff layer:
/// while Sprint's buff runs (+50 % for 10 s, `content.magic_type_4`) the check still judges, with the
/// limit raised by `Speed / 100`. A run at 1.5 times the run speed is accepted and nothing is logged
/// as unjudged; after the buff the same run is refused and corrected again.
#[tokio::test]
async fn a_sprint_run_at_one_and_a_half_times_is_accepted() {
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    let logs = Captured::default();
    {
        let _guard = logs.install();
        // 5 s of the 10 s window
        assert_eq!(run(&mut m, 1.5, 25, false), 0, "Sprint's +50 % is accepted");
    }
    assert!(m.transforms().await.is_empty(), "never corrected");
    let text = logs.text();
    assert!(!text.contains("move refused"), "{text}");
    assert!(
        !text.contains("speed violation candidate") && !text.contains("unjudged"),
        "judged, not waved through: {text}"
    );

    // 11 s after the cast the window is over: the same run is refused and corrected again.
    m.advance(Duration::from_secs(6));
    assert!(run(&mut m, 1.5, 25, false) > 0, "judged at the run speed");
    assert!(!m.transforms().await.is_empty(), "corrected again");
}

/// Review I-6 (d): Sprint raises the limit by its `Speed` only; twice the run speed is refused and
/// corrected inside the window (the vacuum guard is the 1.5 times run above).
#[tokio::test]
async fn twice_the_run_speed_during_sprint_is_refused_and_corrected() {
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    assert!(run(&mut m, 2.0, 25, false) > 0, "beyond Sprint's +50 %");
    assert!(!m.transforms().await.is_empty(), "corrected");
}

/// Review I-6 (a): a c2s 0x18/0x01 names no skill and opens no window, however often it comes.
#[tokio::test]
async fn state_flag_ones_open_no_window() {
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    for _ in 0..5 {
        m.advance(ONE_SECOND);
        m.queue_msg(TcpMessage::ActorStateFlag01(ActorStateFlag01 {}));
        m.tick();
    }
    assert!(run(&mut m, 1.5, 25, true) > 0, "0x18/0x01 opens nothing");
    assert!(!m.transforms().await.is_empty(), "corrected");
}

/// Review I-6 (b): a cast of an id the content does not hold opens no window and counts one Low
/// `UnexpectedMessage` (R-SEC-3), on the bar or not. The bar plays no part (K221): Sprint off it opens
/// its window.
#[tokio::test]
async fn an_unknown_skill_opens_nothing_and_counts_a_violation() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut m = Moving::recorded(&recorder).await;
    // 12345 is on the bar but no magic of the build; 12346 is neither.
    m.bar(&[12_345]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(12_345));
    m.queue_msg(cast(12_346));
    m.tick();
    assert_eq!(unexpected(&metrics), 2.0);
    assert!(run(&mut m, 1.5, 25, false) > 0, "no window");
    assert!(!m.transforms().await.is_empty(), "corrected");

    // vacuum guard: Sprint opens the window and counts nothing
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut m = Moving::recorded(&recorder).await;
    m.bar(&[]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    assert_eq!(unexpected(&metrics), 0.0);
    assert_eq!(run(&mut m, 1.5, 25, false), 0);
}

/// Review I-6 (b): a slow (`Speed` below 100) on the skill bar never speeds the caster up: it
/// opens no window, and it is no violation either.
#[tokio::test]
async fn a_slow_on_the_bar_opens_no_window_and_is_no_violation() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut m = Moving::recorded(&recorder).await;
    m.bar(&[common::SLOW]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SLOW));
    m.tick();
    assert_eq!(unexpected(&metrics), 0.0);
    assert!(run(&mut m, 1.5, 25, false) > 0, "no window");
}

/// Review I-6 (c): a cast never extends an open window. Sprint cast again 8 s into its 10 s window
/// leaves the end where it was, so the run past it is judged at the run speed again.
#[tokio::test]
async fn a_recast_does_not_extend_the_window() {
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    m.advance(Duration::from_secs(8));
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    // 8 s to 15 s after the first cast; an extended window (to 18 s) would accept all of it
    assert!(run(&mut m, 1.5, 35, false) > 0, "the window ended at 10 s");
    assert!(!m.transforms().await.is_empty(), "corrected");
    // vacuum guard: a cast after the window has ended opens a new one
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    m.advance(ONE_SECOND);
    assert_eq!(run(&mut m, 1.5, 25, false), 0, "a new window");
}

/// Review M-9: a content `Speed` beyond the window's u16 opens no window (and is no violation),
/// never a limit raised to the u16 maximum.
#[tokio::test]
async fn a_speed_beyond_u16_opens_no_window() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut m = Moving::recorded(&recorder).await;
    m.bar(&[common::ABSURD_SPEED_UP]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::ABSURD_SPEED_UP));
    m.tick();
    assert_eq!(unexpected(&metrics), 0.0);
    assert!(run(&mut m, 2.0, 25, false) > 0, "no window");
    assert!(!m.transforms().await.is_empty(), "corrected");
}

/// Fix round 3: a long speed-up keeps the raised limit for its whole content duration (fix round 2
/// cut it to 30 s and corrected a legitimate run after that).
#[tokio::test]
async fn a_long_speed_buff_keeps_the_raised_limit_for_its_duration() {
    let mut m = Moving::new().await;
    m.bar(&[common::LONG_SPEED_UP]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::LONG_SPEED_UP));
    m.tick();
    // 2 minutes into its 600 s
    m.advance(Duration::from_secs(120));
    assert_eq!(run(&mut m, 1.5, 25, false), 0, "still +50 %");
    assert!(m.transforms().await.is_empty());
    // vacuum guard: after the 600 s the same run is refused and corrected
    m.advance(Duration::from_secs(480));
    assert!(run(&mut m, 1.5, 25, false) > 0, "judged at the run speed");
    assert!(!m.transforms().await.is_empty());
}

/// The `unexpected_message` violations counted on `metrics`.
fn unexpected(metrics: &PrometheusHandle) -> f64 {
    metrics
        .render()
        .lines()
        .find(|l| l.starts_with("ro_violations_total") && l.contains("kind=\"unexpected_message\""))
        .and_then(|l| l.rsplit(' ').next())
        .and_then(|v| v.parse().ok())
        .unwrap_or(0.0)
}
