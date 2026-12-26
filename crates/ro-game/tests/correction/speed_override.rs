//! The development speed-limit override (Task 29, review I-2), and the buffs' speed (Phase 3
//! Task 28, K96).

use super::*;

// ------------------------------------------------------------------------------------------------
// The development speed-limit override (Task 29, review I-2)
// ------------------------------------------------------------------------------------------------

/// A raised override: twice the run speed, cm/s.
const RAISED: u16 = 900;
/// A lowered override: two thirds of the run speed, cm/s (with the window's 25 % below the run).
const LOWERED: u16 = 300;

/// Sets (`Some`) or ends (`None`) the mover's speed-limit override through the GM command path:
/// World routes it to the instance, whose apply phase takes it.
async fn override_limit(m: &mut Moving, run_cm_s: Option<u16>) {
    let ctx = GmContext {
        world: m.zone.world.clone(),
        transfer: Arc::new(NoZoneTransfer),
        development: true,
        notices: None,
        clock: m.zone.clock.clone(),
        audit: None,
        events: None,
    };
    let character = m.zone.character;
    let command = GmCommand::SpeedLimitOverride {
        character,
        run_cm_s: run_cm_s.map(u32::from),
    };
    let task = tokio::spawn(async move { execute(&ctx, command).await });
    for _ in 0..200 {
        if task.is_finished() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(5)).await;
        m.tick();
    }
    assert!(
        task.is_finished(),
        "the override did not reach the instance"
    );
    assert_eq!(task.await.unwrap(), Ok(GmOutcome::Accepted));
    assert_eq!(m.placed().speed_limit_override(), run_cm_s.map(f32::from));
}

/// A raised override accepts a run over the normal limit (the same run without it is refused and
/// corrected), and a run over the override is still refused and corrected. `off` brings the normal
/// limit back: the same run is refused again once the points recorded under the override have
/// left the measurement.
#[tokio::test]
async fn a_raised_speed_limit_override_accepts_a_run_over_the_normal_limit() {
    // vacuum guard: without the override, 1.8 times the run speed is refused
    let mut plain = Moving::new().await;
    plain.advance(ONE_SECOND);
    assert!(run(&mut plain, 1.8, 25, false) > 0, "over the normal limit");
    assert!(!plain.transforms().await.is_empty(), "corrected");

    let mut m = Moving::new().await;
    override_limit(&mut m, Some(RAISED)).await;
    m.advance(ONE_SECOND);
    assert_eq!(run(&mut m, 1.8, 25, false), 0, "within the override");
    assert!(m.transforms().await.is_empty(), "never corrected");

    assert!(run(&mut m, 3.0, 25, false) > 0, "over the override");
    assert!(!m.transforms().await.is_empty(), "corrected");

    override_limit(&mut m, None).await;
    assert!(
        run(&mut m, 1.8, 25, false) > 0,
        "off: the normal limit again"
    );
    assert!(!m.transforms().await.is_empty(), "corrected");
}

/// A lowered override refuses and corrects a run at the normal run speed (accepted before it);
/// `off` brings the normal limit back at once (a raised cap applies at once).
#[tokio::test]
async fn a_lowered_speed_limit_override_refuses_the_normal_run_until_off() {
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    assert_eq!(run(&mut m, 1.0, 5, false), 0, "vacuum guard: the run speed");
    assert!(m.transforms().await.is_empty());

    override_limit(&mut m, Some(LOWERED)).await;
    assert!(run(&mut m, 1.0, 25, false) > 0, "over the lowered override");
    assert!(!m.transforms().await.is_empty(), "corrected");

    override_limit(&mut m, None).await;
    m.advance(ONE_SECOND);
    assert_eq!(
        run(&mut m, 1.0, 25, false),
        0,
        "off: the run speed is accepted"
    );
    assert!(m.transforms().await.is_empty(), "never corrected");
}

/// The Task 29 rebase ruling: inside a K96 cast window the override still decides the limit (it
/// replaces the window's raised limit, so a forced limit holds while a buff runs). Under a lowered
/// override a Sprint run at 1.5 times is refused (Sprint alone accepts it), under a raised one a
/// run at twice the run speed is accepted (Sprint alone refuses it,
/// `twice_the_run_speed_during_sprint_is_refused_and_corrected`).
#[tokio::test]
async fn inside_a_cast_window_the_speed_limit_override_wins() {
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    assert!(
        m.placed()
            .player
            .unit
            .buffs
            .get(ro_game::buff::BuffType::SPEED)
            .is_some(),
        "the speed buff runs"
    );
    assert_eq!(
        run(&mut m, 1.5, 5, false),
        0,
        "vacuum guard: Sprint's +50 %"
    );
    assert!(m.transforms().await.is_empty());

    override_limit(&mut m, Some(LOWERED)).await;
    assert!(run(&mut m, 1.5, 10, false) > 0, "the lowered override wins");
    assert!(!m.transforms().await.is_empty(), "corrected");

    override_limit(&mut m, Some(RAISED)).await;
    assert_eq!(run(&mut m, 2.0, 10, false), 0, "the raised override wins");
    assert!(m.transforms().await.is_empty(), "never corrected");
    assert!(
        m.placed()
            .player
            .unit
            .buffs
            .get(ro_game::buff::BuffType::SPEED)
            .is_some(),
        "the speed buff still runs"
    );
}

// ------------------------------------------------------------------------------------------------
// The buffs' speed (Phase 3 Task 28, K96)
// ------------------------------------------------------------------------------------------------

/// Task 28: the recorded ride (`LEGS`: running with quarter turns, then walking, five states a second
/// with ±80 ms of arrival jitter) under Sprint at 1.5 times and under a slow at 0.6 times its speed:
/// never refused, never corrected; the vacuum guard: the slowed ride 50 % faster than the slow allows
/// is refused.
#[tokio::test]
async fn buffed_and_slowed_runs_have_no_false_refusal() {
    // Sprint: +50 % for 10 s; the first 10 s of the ride (the five running legs).
    let mut m = Moving::new().await;
    m.bar(&[common::SPRINT]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SPRINT));
    m.tick();
    assert_eq!(
        ride(&mut m, &LEGS[..4], 1.5).await,
        0,
        "Sprint's +50 % ride"
    );
    assert!(m.transforms().await.is_empty(), "never corrected");
    // A slow (`Speed` 60) for 5 s: the ride at 0.6 times.
    let mut m = Moving::new().await;
    m.bar(&[common::SLOW]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SLOW));
    m.tick();
    assert_eq!(
        m.placed().player.unit.speed.slot,
        ro_game::movement::SpeedSlot::Percent(60)
    );
    assert_eq!(ride(&mut m, &LEGS[..2], 0.6).await, 0, "the slowed ride");
    assert!(m.transforms().await.is_empty(), "never corrected");
    // Vacuum guard: 50 % above the slowed speed is refused while the slow runs.
    let mut fast = Moving::new().await;
    fast.bar(&[common::SLOW]);
    fast.advance(ONE_SECOND);
    fast.queue_msg(cast(common::SLOW));
    fast.tick();
    assert!(ride(&mut fast, &LEGS[..2], 0.6 * 1.5).await > 0);
}

/// K131 with Task 28: a full GM's moves are never pulled back, slowed or not.
#[tokio::test]
async fn gm_moves_are_never_pulled_back_while_slowed() {
    let mut m = Moving::new().await;
    m.gm(Authority::AuthorityGameMaster, EGmModeType::NoGmMode);
    m.bar(&[common::SLOW]);
    m.advance(ONE_SECOND);
    m.queue_msg(cast(common::SLOW));
    m.tick();
    assert_eq!(
        m.placed().player.unit.speed.slot,
        ro_game::movement::SpeedSlot::Percent(60),
        "slowed"
    );
    assert_eq!(
        run(&mut m, 1.5, 10, false),
        0,
        "applied at 2.5 times the slowed speed"
    );
    assert!(m.transforms().await.is_empty(), "never corrected");
    // Vacuum guard: a player slowed the same way is refused.
    let mut p = Moving::new().await;
    p.bar(&[common::SLOW]);
    p.advance(ONE_SECOND);
    p.queue_msg(cast(common::SLOW));
    p.tick();
    assert!(run(&mut p, 1.5, 10, false) > 0);
}

/// G-Q-48: the `AcceptUnjudged` candidate warn (an unwired speed source is active, K96) is written at
/// most once per second per player, like "move refused": ten candidates in the same second write one
/// line, the first one a second later writes the next; the moves are still accepted.
#[tokio::test]
async fn unjudged_warning_is_rate_limited() {
    let mut m = Moving::new().await;
    m.zone
        .instance
        .player_mut(m.id)
        .unwrap()
        .unit
        .speed
        .unwired
        .insert(ro_game::movement::SpeedSource::Transform);
    m.advance(ONE_SECOND);
    let unit = ro_game::unit::UnitRef::Player(m.id);
    let measure = ro_game::movement::SpeedMeasure {
        distance_cm: 900.0,
        interval: Duration::from_millis(1000),
        limit_cm: 562.5,
        speed_cm_per_s: 450.0,
    };
    let candidate = |at| Effect::UnjudgedMove {
        unit,
        measure,
        why: ro_game::effect::Unjudged::Unwired(ro_game::movement::SpeedSource::Transform),
        at,
    };
    let now = m.zone.clock.now();
    let logs = Captured::default();
    {
        let _guard = logs.install();
        let mut effects: Vec<Effect> = (0..10_u64)
            .map(|k| candidate(now + Duration::from_millis(k * 90)))
            .collect();
        effects.push(candidate(now + ONE_SECOND));
        m.zone.instance.apply(&mut effects);
    }
    let text = logs.text();
    let warned = text
        .lines()
        .filter(|l| l.contains("speed violation candidate"))
        .count();
    assert_eq!(warned, 2, "one line per second: {text}");
    // Vacuum guard: the speed check itself proposes the candidate, so a run at twice the speed with
    // the source active is accepted and warned.
    let mut v = Moving::new().await;
    v.zone
        .instance
        .player_mut(v.id)
        .unwrap()
        .unit
        .speed
        .unwired
        .insert(ro_game::movement::SpeedSource::Transform);
    v.advance(ONE_SECOND);
    let logs = Captured::default();
    {
        let _guard = logs.install();
        assert_eq!(run(&mut v, 2.0, 10, false), 0, "unjudged: accepted");
    }
    assert!(logs.text().contains("speed violation candidate"));
    assert!(v.transforms().await.is_empty());
}
