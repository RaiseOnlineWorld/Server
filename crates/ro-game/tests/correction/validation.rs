//! Task 22: correction, history, policy, server-side position sets (G-P2-11, K113 Q8): the refused
//! move, the rate limit, no kick, the window boundary, the interval restart and the re-seeded anchor.

use super::*;

// covers: tcp:0x05:actor_init_transform
#[tokio::test]
async fn refused_move_sends_the_last_accepted_position() {
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    m.send(east(300.0));
    assert_eq!(m.position(), m.start + east(300.0), "accepted");
    assert!(m.transforms().await.is_empty(), "no correction yet");

    m.advance(ONE_TICK);
    m.send(east(10_000.0));
    let last_accepted = m.start + east(300.0);
    assert_eq!(m.position(), last_accepted, "refused: the position stays");
    let sent = m.transforms().await;
    assert_eq!(sent.len(), 1, "{sent:?}");
    let t = &sent[0];
    assert_eq!(t.actor_kind, CORRECTION_SELECTOR);
    assert_eq!(t.actor_id, m.placed().player.actor_id.get());
    assert_eq!(location(t), last_accepted);
    // the entity wrote it
    assert_eq!(
        TcpMessage::ActorInitTransform(t.clone()),
        m.placed().player.correction(last_accepted)
    );
    // a server-side position set there, now: anchor and history restart, the epoch moves on
    let now = m.zone.clock.now();
    assert_eq!(
        *m.placed().speed_anchor(),
        AcceptedMove {
            position: last_accepted,
            at: now,
        }
    );
    assert_eq!(m.placed().move_history().len(), 1);
    assert_eq!(m.placed().last_correction_at(), Some(now));
    assert_eq!(m.placed().placement_epoch(), 1);
}

#[tokio::test]
async fn corrections_are_rate_limited() {
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    m.send(east(10_000.0));
    assert_eq!(
        m.transforms().await.len(),
        1,
        "the first refusal is corrected"
    );
    let first = m.zone.clock.now();

    // Half a second later: refused again, logged, not corrected; the anchor stays the correction's.
    m.advance(Duration::from_millis(500));
    m.send(east(10_000.0));
    assert_eq!(m.position(), m.start);
    assert!(
        m.transforms().await.is_empty(),
        "inside the minimum interval"
    );
    assert_eq!(m.placed().speed_anchor().at, first);
    assert_eq!(m.placed().last_correction_at(), Some(first));

    // One second after the first correction: corrected again.
    m.advance(Duration::from_millis(500));
    m.send(east(10_000.0));
    assert_eq!(m.transforms().await.len(), 1);
    assert_eq!(m.placed().last_correction_at(), Some(m.zone.clock.now()));
}

#[tokio::test]
async fn no_kick_in_phase_two() {
    // Any number of refusals: the connection and the player stay.
    let mut m = Moving::new().await;
    for step in 1..=40_u16 {
        m.advance(Duration::from_millis(250));
        m.send(east(10_000.0 + 10.0 * f32::from(step)));
    }
    assert!(m.zone.instance.player_id(m.zone.character).is_some());
    assert_eq!(m.position(), m.start);
    let corrections = m.transforms().await.len();
    assert_eq!(corrections, 10, "one per second over 10 s");

    // A kick policy is refused by the configuration (K113 Q8: Phase 8).
    for (settings, key) in [
        (
            MovementSettings {
                speed_exceeded: PolicySetting::Kick,
                ..MovementSettings::DEFAULT
            },
            "speed_exceeded",
        ),
        (
            MovementSettings {
                invalid_position: PolicySetting::Kick,
                ..MovementSettings::DEFAULT
            },
            "invalid_position",
        ),
    ] {
        let error = settings.config().unwrap_err();
        assert_eq!(error, MovementSettingsError::Kick { key });
        let text = error.to_string();
        assert!(
            text.contains("Phase 8") && text.contains("K113 Q8"),
            "{text}"
        );
    }
    // A history longer than the bound is refused too (review M-2).
    let long = MovementSettings {
        history_len: std::num::NonZeroUsize::new(257).unwrap(),
        ..MovementSettings::DEFAULT
    };
    assert_eq!(
        long.config().unwrap_err(),
        MovementSettingsError::HistoryLen { len: 257 }
    );
    // A history slack of half a window or more is refused (review N-1): it would give back the
    // window boundary allowance the history closes. The bound itself is accepted.
    assert_eq!(MAX_HISTORY_SLACK_MS, 500);
    let loose = MovementSettings {
        history_slack_ms: MAX_HISTORY_SLACK_MS + 1,
        ..MovementSettings::DEFAULT
    };
    assert_eq!(
        loose.config().unwrap_err(),
        MovementSettingsError::HistorySlack { ms: 501 }
    );
    let bound = MovementSettings {
        history_slack_ms: MAX_HISTORY_SLACK_MS,
        ..MovementSettings::DEFAULT
    };
    assert_eq!(
        bound.config().unwrap().history_slack,
        Duration::from_millis(500)
    );
    // vacuum guard: the defaults are accepted, `correct` for both kinds
    let config = MovementSettings::DEFAULT.config().unwrap();
    assert_eq!(config, MovementConfig::default());
    assert_eq!(
        config.policy(ViolationKind::SpeedExceeded),
        ViolationPolicy::Correct
    );
    assert_eq!(
        config.policy(ViolationKind::MalformedPacket),
        ViolationPolicy::Log
    );
}

#[test]
fn history_closes_the_window_boundary_allowance() {
    // The old allowance: a window that restarts lets its last move and the next window's first
    // move each use a full window. 0.95 s after the start 562 cm (inside the first window), 1.0 s
    // the same position starts the next window, 1.05 s another 562 cm.
    let speed = run_speed();
    let t0 = Instant::now();
    let p0 = AcceptedMove {
        position: Vec3::ZERO,
        at: t0,
    };
    let at = |ms: u64| t0 + Duration::from_millis(ms);
    let restart = AcceptedMove {
        position: east(562.0),
        at: at(1000),
    };
    let mut history = history(p0, SLACK, RUN);
    history.record(
        AcceptedMove {
            position: east(562.0),
            at: at(950),
        },
        RUN,
    );
    history.record(restart, RUN);
    let basis = MoveBasis {
        anchor: &restart,
        history: &history,
        last_state_at: at(1000),
    };
    let next = east(1124.0);
    match check_move(basis, next, at(1050), &speed, &CFG, &AlwaysWalkable) {
        MoveVerdict::Reject(v, measure) => {
            assert_eq!(v.kind, ViolationKind::SpeedExceeded);
            // measured from the start point: 1.05 s plus the slack, 562.5 × 1.35 cm allowed
            assert_eq!(measure.distance_cm, 1124.0);
            assert_eq!(measure.interval, Duration::from_millis(1050));
            assert_eq!(measure.limit_cm, 562.5 * 1.35);
        }
        other => panic!("expected a refusal, got {other:?}"),
    }
    // vacuum guard: measured from the restarted window alone it passes (the allowance the history
    // closes)
    let only_restart = MoveHistory::new(
        std::num::NonZeroUsize::new(32).unwrap(),
        SLACK,
        restart,
        RUN,
    );
    let restarted = MoveBasis {
        history: &only_restart,
        ..basis
    };
    assert!(matches!(
        check_move(restarted, next, at(1050), &speed, &CFG, &AlwaysWalkable),
        MoveVerdict::Accept
    ));
    // and the history never refuses a move within the speed: 590 cm from the start in 1.05 s
    assert!(matches!(
        check_move(basis, east(590.0), at(1050), &speed, &CFG, &AlwaysWalkable),
        MoveVerdict::Accept
    ));
}

#[tokio::test]
async fn interval_restarts_after_a_correction() {
    let mut m = Moving::new().await;
    // Three seconds of turning in place (the client keeps sending: no silence, K108, so the anchor
    // stays at the entry), then a refused jump.
    for _ in 0..6 {
        m.advance(Duration::from_millis(500));
        m.send_turn(64);
    }
    m.send(east(10_000.0));
    let corrected_at = m.zone.clock.now();
    assert_eq!(m.transforms().await.len(), 1);
    assert_eq!(m.placed().speed_anchor().at, corrected_at);
    // 15 m one tick later: within 3 s of running from the entry (1706 cm), but the interval
    // restarted at the correction: one window's 562.5 cm.
    m.advance(ONE_TICK);
    m.send(east(1500.0));
    assert_eq!(m.position(), m.start, "measured from the correction");
    m.send(east(562.0));
    assert_eq!(m.position(), m.start + east(562.0));
}

#[test]
fn server_set_position_reseeds_the_anchor() {
    let clock = Arc::new(ManualClock::new(1_765_000_000_000));
    let (_tx, rx) = mpsc::channel(16);
    let deps = zone_join::instance_deps(clock.clone() as Arc<dyn Clock>, FIRST_ACTOR_ID);
    let def = InstanceDef {
        name: "server set".to_owned(),
        zone: ZoneId(common::DORION),
        channel: 1,
    };
    let mut instance = Instance::new(InstanceId(3), def, deps, rx);
    let start = Vec3::new(100.0, 200.0, 300.0);
    let id = instance
        .add_player(player_at(6, start, 0.0), AdmissionId::new(6))
        .unwrap();
    clock.advance(Duration::from_secs(2));
    let now = clock.now();
    let unit = UnitRef::Player(id);
    let to = Placement {
        position: Vec3::new(50_000.0, -3_000.0, 120.0),
        yaw_deg: Some(90.0),
    };
    let kind = TeleportKind::Gate.placement();
    let effects = server_set_position(unit, to, kind, now);
    assert_eq!(
        effects,
        [
            Effect::Placing {
                unit,
                kind,
                to: to.position,
            },
            Effect::MoveTo {
                unit,
                position: to.position,
                yaw_deg: Some(90.0),
            },
            Effect::SpeedAnchor {
                unit,
                anchor: AcceptedMove {
                    position: to.position,
                    at: now,
                },
                kind: AnchorKind::Placement,
                epoch: None,
            },
        ]
    );
    instance.apply(&mut effects.to_vec());
    let placed = instance.player(id).unwrap();
    assert_eq!(placed.unit().position, to.position);
    assert_eq!(placed.unit().yaw_deg, 90.0);
    let anchor = AcceptedMove {
        position: to.position,
        at: now,
    };
    assert_eq!(*placed.speed_anchor(), anchor);
    assert_eq!(
        placed.move_history().iter().copied().collect::<Vec<_>>(),
        [anchor],
        "the history restarts at the destination"
    );
    assert_eq!(placed.placement_epoch(), 1);
}

#[tokio::test]
async fn first_move_after_server_set_is_measured_from_the_destination() {
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    m.send(east(400.0));
    assert_eq!(m.position(), m.start + east(400.0));
    // A server-side position set 30 km away (as a gate or GM move would).
    m.advance(ONE_TICK);
    let destination = m.start + Vec3::new(30_000.0, 0.0, 0.0);
    let mut effects = server_set_position(
        UnitRef::Player(m.id),
        Placement::at(destination),
        TeleportKind::Gate.placement(),
        m.zone.clock.now(),
    )
    .to_vec();
    m.zone.instance.apply(&mut effects);
    // One tick later 5 m from the destination pass; nothing near the old position does.
    m.advance(ONE_TICK);
    m.send(Vec3::new(30_500.0, 0.0, 0.0));
    assert_eq!(m.position(), destination + east(500.0));
    m.advance(ONE_TICK);
    m.send(east(450.0));
    assert_eq!(
        m.position(),
        destination + east(500.0),
        "the old place is far"
    );
}

#[tokio::test]
async fn server_set_position_resets_the_motion_baseline() {
    // Task 21: an accepted state's owner timestamp is the baseline; a state that is not newer is
    // refused whole. A level reload or teleport restarts the client's clock, so a server-side set
    // starts a new baseline (review M-8).
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    m.queue_msg(state(m.start + east(100.0), 0, 500.0));
    m.tick();
    let unit = m.placed().unit();
    assert_eq!(unit.position, m.start + east(100.0));
    assert_eq!(unit.motion.owner_timestamp, Some(500.0));
    // vacuum guard: an older timestamp is refused before the set
    m.advance(ONE_TICK);
    m.queue_msg(state(m.start + east(150.0), 0, 1.0));
    m.tick();
    assert_eq!(m.position(), m.start + east(100.0));
    // The set: the baseline is gone, and the restarted client clock is accepted from there.
    let destination = m.start + Vec3::new(20_000.0, 0.0, 0.0);
    let mut effects = server_set_position(
        UnitRef::Player(m.id),
        Placement::at(destination),
        TeleportKind::Town.placement(),
        m.zone.clock.now(),
    )
    .to_vec();
    m.zone.instance.apply(&mut effects);
    assert_eq!(m.placed().unit().motion.owner_timestamp, None);
    m.advance(ONE_TICK);
    m.queue_msg(state(destination + east(50.0), 0, 1.0));
    m.tick();
    assert_eq!(m.position(), destination + east(50.0));
    assert_eq!(m.placed().unit().motion.owner_timestamp, Some(1.0));
}

#[tokio::test]
async fn a_state_judged_before_a_same_tick_server_set_is_dropped() {
    // Review I-5: compute judges every state against the place before the tick; a server-side set
    // earlier in the same tick moves the placement epoch on, and apply drops the state's effects.
    let mut m = Moving::new().await;
    m.advance(ONE_SECOND);
    let target = m.start + Vec3::new(0.0, 25_000.0, 0.0);
    // [set, accepted-looking state near the old place]
    let (dev, _answer) = dev_input(m.zone.character, 1, target);
    m.zone.inbound.try_send(dev).unwrap();
    m.queue(east(200.0), 0);
    m.tick();
    assert_eq!(m.position(), target, "the set stands");
    let sent = m.transforms().await;
    assert_eq!(sent.len(), 1, "only the set's own transform: {sent:?}");
    assert_eq!(location(&sent[0]), target);
    // [set, refused state]: its correction to the old place is dropped too
    m.advance(ONE_SECOND);
    let second = target + Vec3::new(0.0, 25_000.0, 0.0);
    let (dev, _answer) = dev_input(m.zone.character, 1, second);
    m.zone.inbound.try_send(dev).unwrap();
    m.queue(east(90_000.0), 0);
    m.tick();
    assert_eq!(m.position(), second);
    let sent = m.transforms().await;
    assert_eq!(sent.len(), 1, "no correction after the set: {sent:?}");
    assert_eq!(location(&sent[0]), second);
    // vacuum guard: the same state alone is refused and corrected
    m.advance(ONE_SECOND);
    m.queue(east(90_000.0), 0);
    m.tick();
    assert_eq!(m.transforms().await.len(), 1);
}
