//! Normal running, walking and turning are never corrected; late states during a run, a lowered cap,
//! the correction message's round trip and the moves of a full GM.

use super::*;

/// Recorded speeds (R-10): running at 450 cm/s and walking at 150 cm/s, 5 states per second whose
/// arrival jitters by up to ±80 ms, with turns: never refused, never corrected. The server's
/// default mode is the run (the walk leg is judged at the run base, a margin of 3, so it proves
/// nothing about a walk cap); the same ride at 1.3 × the speed is refused and corrected.
#[tokio::test]
async fn normal_walk_run_and_turns_are_never_corrected() {
    let mut m = Moving::new().await;
    assert_eq!(ride(&mut m, &LEGS, 1.0).await, 0, "every state applied");
    assert!(m.transforms().await.is_empty(), "never corrected");
    // vacuum guard: 1.3 × the speed is beyond the tolerance
    let mut fast = Moving::new().await;
    assert!(ride(&mut fast, &LEGS, 1.3).await > 0);
    assert!(!fast.transforms().await.is_empty());
}

/// Review I-3: one state held about 300 ms on the way (a TCP retransmission), the next one bunched
/// behind it, during a straight run at the run base: never refused, never corrected.
#[tokio::test]
async fn a_late_state_during_a_straight_run_is_never_corrected() {
    let mut m = Moving::new().await;
    let step = RUN * 0.2;
    let mut now_ms: u64 = 0;
    for k in 1..=40_u16 {
        let capture_ms = u64::from(k) * 200;
        // state 10 arrives 300 ms late; state 11, due before it, comes in the same tick after it
        let arrival_ms = match k {
            10 | 11 => 2300,
            _ => capture_ms,
        };
        if arrival_ms > now_ms {
            m.advance(Duration::from_millis(arrival_ms - now_ms));
            now_ms = arrival_ms;
        }
        m.queue(east(step * f32::from(k)), 0);
        if k == 10 {
            // held back: it is taken with state 11 in the same tick
            continue;
        }
        m.tick();
        assert_eq!(
            m.position(),
            m.start + east(step * f32::from(k)),
            "state {k}"
        );
    }
    assert!(m.transforms().await.is_empty(), "never corrected");
    // vacuum guard: a real burst still is
    m.advance(Duration::from_millis(200));
    m.send(east(step * 41.0 + 2000.0));
    assert_eq!(m.transforms().await.len(), 1);
}

#[test]
fn without_the_slack_the_late_state_would_refuse_the_run() {
    // The check level of the test above: the late point (taken at 2.0 s, recorded at 2.3 s) and a
    // state taken 1.4 s after it, arriving on time.
    let speed = run_speed();
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let late = AcceptedMove {
        position: east(RUN * 2.0),
        at: at(2300),
    };
    let next = east(RUN * 3.4);
    for (slack, refused) in [(SLACK, false), (Duration::ZERO, true)] {
        let history = history(late, slack, RUN);
        let basis = MoveBasis {
            anchor: &late,
            history: &history,
            last_state_at: at(3200),
        };
        // the anchor alone is measured without slack: a later anchor keeps it out of the way
        let anchor = AcceptedMove {
            position: east(RUN * 3.2),
            at: at(3200),
        };
        let basis = MoveBasis {
            anchor: &anchor,
            ..basis
        };
        let verdict = check_move(basis, next, at(3400), &speed, &CFG);
        assert_eq!(
            matches!(verdict, MoveVerdict::Reject(..)),
            refused,
            "slack {slack:?}: {verdict:?}"
        );
    }
}

#[test]
fn a_lowered_cap_does_not_refuse_moves_sent_before_it() {
    // Review I-4: the points were recorded mounted (900 cm/s); the cap is now the run base (450).
    let speed = run_speed();
    assert_eq!(speed.cm_per_s, RUN, "vacuum guard: on foot now");
    let t0 = Instant::now();
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let p0 = AcceptedMove {
        position: Vec3::ZERO,
        at: t0,
    };
    let p1 = AcceptedMove {
        position: east(900.0),
        at: at(1000),
    };
    // the last 0.2 s still at the mounted speed: 180 cm
    let next = east(1080.0);
    let verdict = |cap: f32| {
        let mut history = history(p0, SLACK, cap);
        history.record(p1, cap);
        let basis = MoveBasis {
            anchor: &p1,
            history: &history,
            last_state_at: at(1000),
        };
        check_move(basis, next, at(1200), &speed, &CFG)
    };
    assert!(matches!(verdict(900.0), MoveVerdict::Accept));
    // vacuum guard: measured at today's cap, the mounted second refuses it
    assert!(matches!(verdict(RUN), MoveVerdict::Reject(..)));
    // and a raised cap applies at once: points at the run base, a mounted move now
    let mounted = ro_game::movement::EffectiveSpeed {
        cm_per_s: 900.0,
        ..speed
    };
    let history = history(p0, SLACK, RUN);
    let basis = MoveBasis {
        anchor: &p0,
        history: &history,
        last_state_at: t0,
    };
    assert!(matches!(
        check_move(basis, east(1100.0), at(1000), &mounted, &CFG),
        MoveVerdict::Accept
    ));
}

#[test]
fn correction_message_round_trip_and_malformed() {
    let player = player_at(9, Vec3::new(1.0, 2.0, 3.0), 45.0);
    let to = Vec3::new(-103_610.5, -2_891.25, -56.0);
    let msg = player.correction(to);
    assert_eq!(round_trip(&msg), msg);
    let TcpMessage::ActorInitTransform(t) = &msg else {
        panic!("not a self transform: {msg:?}")
    };
    assert_eq!(t.actor_kind, CORRECTION_SELECTOR);
    assert_eq!(location(t), to);
    // Malformed: every truncation of the payload is refused, never a panic.
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    for len in 1..bytes.len() {
        assert!(
            decode_tcp(Dir::S2C, &bytes[..len]).is_err(),
            "{len} of {} bytes decoded",
            bytes.len()
        );
    }
}

#[tokio::test]
async fn full_gm_moves_are_logged_not_corrected() {
    // K131 (user, 2026-12-11, after E2E round 3, where a GM's fast run was corrected 19 times): a
    // move of a full GM (authority 0) is never refused or corrected by the speed check, whether
    // the GM-mode toggle is on or off. It is applied, the anchor and the history restart at the new
    // position, and the over-limit move is logged at most once per second.
    for gm_mode in [EGmModeType::NoGmMode, EGmModeType::GmMode] {
        let mut m = Moving::new().await;
        m.gm(Authority::AuthorityGameMaster, gm_mode);
        m.advance(ONE_SECOND);
        let logs = Captured::default();
        {
            let _guard = logs.install();
            // A run far over the limit: 30 m per state, five states one tick apart.
            for step in 1..=5_u8 {
                if step > 1 {
                    m.advance(ONE_TICK);
                }
                m.send(east(3000.0 * f32::from(step)));
                assert_eq!(
                    m.position(),
                    m.start + east(3000.0 * f32::from(step)),
                    "{gm_mode:?}: applied"
                );
            }
        }
        assert!(
            m.transforms().await.is_empty(),
            "{gm_mode:?}: never corrected"
        );
        assert_eq!(m.placed().last_correction_at(), None);
        let text = logs.text();
        let logged: Vec<&str> = text
            .lines()
            .filter(|l| l.contains("move beyond the speed limit applied: full GM (K131)"))
            .collect();
        assert_eq!(logged.len(), 1, "{gm_mode:?}: rate-limited: {text}");
        assert!(logged[0].contains("distance_cm=3000"), "{}", logged[0]);
        assert!(!text.contains("move refused"), "not a refusal: {text}");
        let now = m.zone.clock.now();
        assert_eq!(
            *m.placed().speed_anchor(),
            AcceptedMove {
                position: m.start + east(15_000.0),
                at: now,
            },
            "{gm_mode:?}: the anchor restarts at the new position"
        );
        assert_eq!(m.placed().move_history().len(), 1);
        m.advance(ONE_TICK);
        m.send(east(15_100.0));
        assert_eq!(
            m.position(),
            m.start + east(15_100.0),
            "measured from there"
        );

        // G-Q-75: the limit is a period, not one line for good. One period later the next
        // over-limit state writes the second line, and the state a tick after it none.
        let later = Captured::default();
        {
            let _guard = later.install();
            m.advance(LOG_INTERVAL);
            m.send(east(35_100.0));
            m.advance(ONE_TICK);
            m.send(east(38_100.0));
            assert_eq!(
                m.position(),
                m.start + east(38_100.0),
                "{gm_mode:?}: applied"
            );
        }
        let text = later.text();
        let logged = text
            .lines()
            .filter(|l| l.contains("move beyond the speed limit applied: full GM (K131)"))
            .count();
        assert_eq!(logged, 1, "{gm_mode:?}: one line per period: {text}");
    }

    // vacuum guards: a limited GM (250), in GM mode or not, and a player are refused and corrected
    // like before
    for (authority, gm_mode) in [
        (Authority::AuthorityLimitedGameMaster, EGmModeType::GmMode),
        (Authority::AuthorityLimitedGameMaster, EGmModeType::NoGmMode),
        (Authority::AuthorityPlayer, EGmModeType::NoGmMode),
    ] {
        let mut other = Moving::new().await;
        other.gm(authority, gm_mode);
        other.advance(ONE_SECOND);
        other.send(east(3000.0));
        assert_eq!(other.position(), other.start, "{authority:?} {gm_mode:?}");
        assert_eq!(
            other.transforms().await.len(),
            1,
            "{authority:?} {gm_mode:?}"
        );
    }
}
