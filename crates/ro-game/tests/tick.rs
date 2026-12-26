//! Instance tick skeleton (Task 13): the two-phase tick (R-ARCH-2), the non-blocking queues
//! (R-ARCH-1), the tick metrics and panic supervision (R-ARCH-10).
//!
//! No test installs the global metrics recorder: the metric tests build their own Prometheus
//! recorder and run under `metrics::with_local_recorder`, so they pass in one process (`cargo test`)
//! and in one process per test (nextest).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusRecorder};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Delivery, Instance, InstanceClosed, InstanceConfig, InstanceDef, InstanceDeps,
    InstanceId, InstanceInput, LeaveReason, Outbound, System, WorldNotifier, spawn_instance,
    supervise,
};
use ro_game::movement::{SpeedCheckConfig, SpeedModifiers};
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::PersistHandle;
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{AsUnit, Unit, UnitRef};
use ro_game::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_util::{CharacterId, Clock, ManualClock, SystemClock, ZoneId};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// K91 (2): 30 Hz, guessed (docs/phase-1/guessed-values.md).
const TICK_HZ: u32 = 30;
const INBOUND_CAPACITY: usize = 16;

fn config() -> InstanceConfig {
    InstanceConfig {
        tick_hz: NonZeroU32::new(TICK_HZ).unwrap(),
        inbound_capacity: NonZeroUsize::new(INBOUND_CAPACITY).unwrap(),
        player_actor_ids: ActorIdRange {
            first: 9000,
            last: 9999,
        },
    }
}

fn def() -> InstanceDef {
    InstanceDef {
        name: "test".to_owned(),
        zone: ZoneId(common::DORION),
        channel: 1,
    }
}

fn session() -> TcpSessionDeps {
    TcpSessionDeps {
        content: Arc::new(common::content()),
        social: SocialPorts {
            chat_url: "https://chat.example.test:9443/".to_owned(),
            auction_url: "https://auction.example.test:9444/".to_owned(),
            clan_url: "https://clan.example.test:9096/".to_owned(),
        },
        events: ServerEvents::default(),
        speed_check: SpeedCheckConfig::K91,
        movement: ro_game::movement::MovementConfig::default(),
        wire: ro_protocol::wire_dump::WireDump::off(),
        transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
        server_zone: ro_game::server_zone::ServerZone::default(),
        server: ro_game::server_number::ServerNumber::DEVELOPMENT,
    }
}

/// A notifier whose receiver is dropped: the sync tests never close an instance.
fn unused_world() -> WorldNotifier {
    let (tx, _rx) = mpsc::channel(1);
    WorldNotifier::new(tx)
}

/// A persistence handle without a writer: the players of these tests never entered through World,
/// so nothing of theirs is saved.
fn unused_persist() -> PersistHandle {
    PersistHandle::unattached(NonZeroUsize::new(1).unwrap()).0
}

/// K91 (9): 60 s, guessed (docs/phase-1/guessed-values.md).
const SAVE_INTERVAL: Duration = Duration::from_secs(60);

fn deps(clock: Arc<dyn Clock>, systems: Vec<Box<dyn System>>) -> InstanceDeps {
    InstanceDeps {
        config: config(),
        clock,
        nav: Arc::new(AlwaysWalkable),
        systems,
        world: unused_world(),
        session: session(),
        persist: unused_persist(),
        save_interval: SAVE_INTERVAL,
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    }
}

/// The admission id the tests give character `c`'s player.
fn admission(c: i64) -> AdmissionId {
    AdmissionId::new(u64::try_from(c).unwrap())
}

fn unit_at(position: Vec3) -> Unit {
    Unit {
        position,
        yaw_deg: 0.0,
        health: 100,
        max_health: 100,
        mana: 50,
        max_mana: 50,
        speed: SpeedModifiers::default(),
        motion: ro_game::unit::Motion::default(),
        faction: ro_game::unit::Faction(ro_content::Nation::Karus),
        life: ro_game::unit::Life::Alive,
        combat: ro_game::unit::CombatState::default(),
        buffs: ro_game::buff::BuffSet::default(),
        posture: ro_game::posture::Posture::Standing,
        streams: ro_game::random_stream::UnitStreams::default(),
        next_regen_at: None,
    }
}

/// The player of character `c`, standing at `position`.
fn player_at(c: i64, position: Vec3) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = CharacterId(c);
    player.unit = unit_at(position);
    player
}

/// Builds an instance fed by a fresh inbound channel; returns the sender side too.
fn instance_with(
    id: u32,
    clock: Arc<dyn Clock>,
    systems: Vec<Box<dyn System>>,
) -> (Instance, mpsc::Sender<InstanceInput>) {
    let (tx, rx) = mpsc::channel(INBOUND_CAPACITY);
    let instance = Instance::new(InstanceId(id), def(), deps(clock, systems), rx);
    (instance, tx)
}

/// Moves every player one unit along +x.
struct StepEast;

impl System for StepEast {
    fn name(&self) -> &'static str {
        "step_east"
    }

    fn run(&self, instance: &Instance, _now: Instant, out: &mut Vec<Effect>) {
        for (id, player) in instance.players() {
            out.push(Effect::MoveTo {
                unit: UnitRef::Player(id),
                position: player.unit().position + Vec3::X,
                yaw_deg: Some(90.0),
            });
        }
    }
}

#[test]
fn systems_only_produce_effects_and_apply_changes_state() {
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(0));
    let (mut instance, _tx) = instance_with(1, clock.clone(), vec![Box::new(StepEast)]);
    let id = instance
        .add_player(player_at(10, Vec3::new(1.0, 2.0, 3.0)), admission(10))
        .unwrap();

    let mut effects = Vec::new();
    instance.compute(clock.now(), &mut effects);

    // Compute only proposes: one MoveTo, and the unit has not moved yet.
    assert_eq!(effects.len(), 1);
    assert!(matches!(
        effects[0],
        Effect::MoveTo { unit: UnitRef::Player(p), .. } if p == id
    ));
    let unit = instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, Vec3::new(1.0, 2.0, 3.0));
    assert_eq!(unit.yaw_deg, 0.0);

    instance.apply(&mut effects);

    assert!(effects.is_empty(), "apply consumes the effects");
    let unit = instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, Vec3::new(2.0, 2.0, 3.0));
    assert_eq!(unit.yaw_deg, 90.0);
}

#[test]
fn tick_drains_inbound_without_waiting() {
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(0));
    let (mut instance, tx) = instance_with(2, clock.clone(), Vec::new());
    for c in [1, 2, 3] {
        instance
            .add_player(player_at(c, Vec3::ZERO), admission(c))
            .unwrap();
    }
    assert_eq!(instance.player_count(), 3);

    // An empty queue: the tick returns at once. A plain #[test] has no runtime, so a tick that
    // awaited could not return at all.
    instance.tick(clock.now());
    assert_eq!(instance.player_count(), 3);

    for c in [1, 2, 3] {
        tx.try_send(InstanceInput::PlayerLeave {
            character: CharacterId(c),
            admission: admission(c),
            reason: LeaveReason::Logout,
        })
        .unwrap();
    }
    instance.tick(clock.now());

    // All three inputs were taken in the same tick.
    assert_eq!(instance.player_count(), 0);
    for c in [1, 2, 3] {
        assert!(instance.player_id(CharacterId(c)).is_none());
    }
    assert!(!instance.is_stopped());
}

#[test]
fn duplicate_and_unknown_leaves_are_harmless() {
    // World sends `Replaced` once per replacing attempt (Task 21), so the same leave can arrive
    // again in the same tick or a later one, and a leave can name a player that already left.
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(0));
    let (mut instance, tx) = instance_with(3, clock.clone(), Vec::new());
    for c in [1, 2] {
        instance
            .add_player(player_at(c, Vec3::ZERO), admission(c))
            .unwrap();
    }
    let leave = |c| InstanceInput::PlayerLeave {
        character: CharacterId(c),
        admission: admission(c),
        reason: LeaveReason::Replaced,
    };
    for c in [1, 1, 99] {
        tx.try_send(leave(c)).unwrap();
    }
    instance.tick(clock.now());
    assert_eq!(instance.player_count(), 1);
    assert!(instance.player_id(CharacterId(1)).is_none());
    assert!(instance.player_id(CharacterId(2)).is_some());

    tx.try_send(leave(1)).unwrap();
    instance.tick(clock.now());
    assert_eq!(
        instance.player_count(),
        1,
        "a repeated leave removes no one else"
    );
    assert!(instance.player_id(CharacterId(2)).is_some());
    assert!(!instance.is_stopped());
}

#[test]
fn leave_of_an_older_admission_keeps_the_newer_player() {
    // Task 21 re-review: a late leave of a replaced connection names the old admission; the
    // character's newer player must stay.
    let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(0));
    let (mut instance, tx) = instance_with(4, clock.clone(), Vec::new());
    instance
        .add_player(player_at(1, Vec3::ZERO), AdmissionId::new(7))
        .unwrap();
    tx.try_send(InstanceInput::PlayerLeave {
        character: CharacterId(1),
        admission: AdmissionId::new(6),
        reason: LeaveReason::Disconnected,
    })
    .unwrap();
    instance.tick(clock.now());
    assert!(
        instance.player_id(CharacterId(1)).is_some(),
        "an older admission's leave removes nothing"
    );

    tx.try_send(InstanceInput::PlayerLeave {
        character: CharacterId(1),
        admission: AdmissionId::new(7),
        reason: LeaveReason::Disconnected,
    })
    .unwrap();
    instance.tick(clock.now());
    assert!(instance.player_id(CharacterId(1)).is_none());
}

/// Spends `sleep_ms` of the injected clock inside compute: a system that is too slow.
struct SlowSystem {
    clock: Arc<ManualClock>,
    sleep_ms: Arc<AtomicU64>,
}

impl System for SlowSystem {
    fn name(&self) -> &'static str {
        "slow"
    }

    fn run(&self, _instance: &Instance, _now: Instant, _out: &mut Vec<Effect>) {
        let ms = self.sleep_ms.load(Ordering::SeqCst);
        self.clock.advance(Duration::from_millis(ms));
    }
}

fn recorder() -> PrometheusRecorder {
    PrometheusBuilder::new().build_recorder()
}

/// The value of the sample line `<series> <value>` of a Prometheus text rendering.
fn sample(rendered: &str, series: &str) -> Option<f64> {
    rendered.lines().find_map(|line| {
        let rest = line.strip_prefix(series)?;
        rest.strip_prefix(' ')?.trim().parse().ok()
    })
}

#[test]
fn overrun_counter_increments_when_tick_exceeds_budget() {
    let recorder = recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let manual = Arc::new(ManualClock::new(0));
        let sleep_ms = Arc::new(AtomicU64::new(0));
        let slow = SlowSystem {
            clock: manual.clone(),
            sleep_ms: sleep_ms.clone(),
        };
        let clock: Arc<dyn Clock> = manual.clone();
        let (mut instance, _tx) = instance_with(7, clock.clone(), vec![Box::new(slow)]);
        // 30 Hz: the budget is 1/30 s.
        assert_eq!(instance.tick_budget(), Duration::from_secs(1) / TICK_HZ);

        // Within the budget: exactly at 33 ms (< 33.3 ms).
        sleep_ms.store(33, Ordering::SeqCst);
        instance.tick(clock.now());
        let rendered = handle.render();
        assert_eq!(
            sample(
                &rendered,
                "ro_tick_duration_seconds_count{instance_id=\"7\"}"
            ),
            Some(1.0),
            "the tick was measured: {rendered}"
        );
        assert_eq!(
            sample(
                &rendered,
                "ro_tick_budget_overruns_total{instance_id=\"7\"}"
            ),
            Some(0.0),
            "{rendered}"
        );

        // Over the budget.
        sleep_ms.store(40, Ordering::SeqCst);
        instance.tick(clock.now());
        let rendered = handle.render();
        assert_eq!(
            sample(
                &rendered,
                "ro_tick_duration_seconds_count{instance_id=\"7\"}"
            ),
            Some(2.0),
            "{rendered}"
        );
        assert_eq!(
            sample(
                &rendered,
                "ro_tick_budget_overruns_total{instance_id=\"7\"}"
            ),
            Some(1.0),
            "{rendered}"
        );
    });
}

/// Panics when the tick carries a shutdown request: a bug inside a running instance.
struct PanicOnShutdown;

impl System for PanicOnShutdown {
    fn name(&self) -> &'static str {
        "panic_on_shutdown"
    }

    fn run(&self, instance: &Instance, _now: Instant, _out: &mut Vec<Effect>) {
        if instance
            .inputs()
            .any(|i| matches!(i, InstanceInput::Shutdown))
        {
            panic!("test: a system hit a bug");
        }
    }
}

fn spawned_deps(systems: Vec<Box<dyn System>>) -> (InstanceDeps, mpsc::Receiver<InstanceClosed>) {
    let (world_tx, world_rx) = mpsc::channel(4);
    let deps = InstanceDeps {
        config: config(),
        clock: Arc::new(SystemClock),
        nav: Arc::new(AlwaysWalkable),
        systems,
        world: WorldNotifier::new(world_tx),
        session: session(),
        persist: unused_persist(),
        save_interval: SAVE_INTERVAL,
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    };
    (deps, world_rx)
}

#[tokio::test]
async fn panicking_instance_is_closed_and_reported() {
    let recorder = recorder();
    let metrics = recorder.handle();
    let _metrics = metrics::set_default_local_recorder(&recorder);
    let (deps, mut world_rx) = spawned_deps(vec![Box::new(PanicOnShutdown)]);
    let handle = spawn_instance(InstanceId(3), def(), deps);
    assert_eq!(handle.id, InstanceId(3));
    let open = "ro_instance_open{instance_id=\"3\"}";
    let panics = "ro_instances_ended_total{reason=\"panic\"}";
    assert_eq!(sample(&metrics.render(), open), Some(1.0));
    assert_eq!(sample(&metrics.render(), panics), Some(0.0));
    handle.tx.send(InstanceInput::Shutdown).await.unwrap();

    let closed = tokio::time::timeout(Duration::from_secs(10), world_rx.recv())
        .await
        .expect("supervise reports within 10 s")
        .expect("a report");
    assert_eq!(
        closed,
        InstanceClosed {
            id: InstanceId(3),
            panicked: true,
            culprit: None,
        }
    );
    // The instance task is gone: its inbound queue is closed, the process lives on.
    tokio::time::timeout(Duration::from_secs(10), handle.tx.closed())
        .await
        .expect("the inbound queue closes");
    // Its series are marked as ended (the exposition leaves them out) and the panic is counted.
    assert_eq!(sample(&metrics.render(), open), Some(0.0));
    assert_eq!(sample(&metrics.render(), panics), Some(1.0));
}

#[tokio::test]
async fn stopped_instance_is_reported_without_panic() {
    let (deps, mut world_rx) = spawned_deps(Vec::new());
    let handle = spawn_instance(InstanceId(4), def(), deps);
    handle.tx.send(InstanceInput::Shutdown).await.unwrap();

    let closed = tokio::time::timeout(Duration::from_secs(10), world_rx.recv())
        .await
        .expect("the instance stops within 10 s")
        .expect("a report");
    assert_eq!(
        closed,
        InstanceClosed {
            id: InstanceId(4),
            panicked: false,
            culprit: None,
        }
    );
}

#[tokio::test]
async fn supervise_reports_a_panicking_task() {
    let (tx, mut rx) = mpsc::channel(1);
    let task = tokio::spawn(async { panic!("test: a bug") });
    let supervisor = supervise(task, InstanceId(5), WorldNotifier::new(tx));
    let closed = tokio::time::timeout(Duration::from_secs(10), rx.recv())
        .await
        .expect("supervise reports within 10 s")
        .expect("a report");
    assert_eq!(
        closed,
        InstanceClosed {
            id: InstanceId(5),
            panicked: true,
            culprit: None,
        }
    );
    supervisor.await.unwrap();
}

#[test]
fn outbound_full_queue_never_blocks_the_tick() {
    let recorder = recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let (tx, mut rx) = mpsc::channel::<u32>(1);
        let out = Outbound::new(tx, InstanceId(9), "test");

        assert_eq!(out.try_push(1), Delivery::Sent);
        // Full: the message is dropped at once (no runtime here, so a wait could never end).
        assert_eq!(out.try_push(2), Delivery::Full);
        assert_eq!(out.try_push(3), Delivery::Full);

        let rendered = handle.render();
        assert_eq!(
            sample(
                &rendered,
                "ro_outbound_dropped_total{instance_id=\"9\",queue=\"test\"}"
            ),
            Some(2.0),
            "{rendered}"
        );
        // Only the first message arrived.
        assert_eq!(rx.try_recv().ok(), Some(1));
        assert!(rx.try_recv().is_err());

        drop(rx);
        assert_eq!(out.try_push(4), Delivery::Closed);
    });
}

#[test]
fn full_inbound_queue_drops_and_counts() {
    let recorder = recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let (tx, _rx) = mpsc::channel(1);
        let instance = ro_game::instance::InstanceHandle {
            id: InstanceId(11),
            tx,
        };
        let input = |c| InstanceInput::PlayerLeave {
            character: CharacterId(c),
            admission: admission(c),
            reason: LeaveReason::Disconnected,
        };
        assert_eq!(instance.try_submit(input(1)), Delivery::Sent);
        assert_eq!(instance.try_submit(input(2)), Delivery::Full);
        let rendered = handle.render();
        assert_eq!(
            sample(&rendered, "ro_inbound_dropped_total{instance_id=\"11\"}"),
            Some(1.0),
            "{rendered}"
        );
    });
}

/// Refuses every player's move as too fast.
struct RejectAll;

impl System for RejectAll {
    fn name(&self) -> &'static str {
        "reject_all"
    }

    fn run(&self, instance: &Instance, now: Instant, out: &mut Vec<Effect>) {
        for (id, player) in instance.players() {
            out.push(Effect::RejectMove {
                unit: UnitRef::Player(id),
                violation: Violation {
                    kind: ViolationKind::SpeedExceeded,
                    severity: Severity::Medium,
                    context: ViolationContext {
                        character: Some(player.character()),
                        opcode: None,
                        detail: "test",
                    },
                },
                measure: None,
                at: now,
            });
        }
    }
}

#[test]
fn rejected_move_keeps_the_position_and_counts_the_violation() {
    let recorder = recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let clock: Arc<dyn Clock> = Arc::new(ManualClock::new(0));
        let (mut instance, _tx) = instance_with(12, clock.clone(), vec![Box::new(RejectAll)]);
        let id = instance
            .add_player(player_at(1, Vec3::new(5.0, 6.0, 7.0)), admission(1))
            .unwrap();

        instance.tick(clock.now());
        instance.tick(clock.now());

        let unit = instance.unit(UnitRef::Player(id)).unwrap();
        assert_eq!(unit.position, Vec3::new(5.0, 6.0, 7.0));
        let rendered = handle.render();
        assert_eq!(
            sample(&rendered, "ro_violations_total{kind=\"speed_exceeded\"}"),
            Some(2.0),
            "{rendered}"
        );
    });
}

/// Counts the ticks it runs in.
struct CountTicks(Arc<AtomicU64>);

impl System for CountTicks {
    fn name(&self) -> &'static str {
        "count_ticks"
    }

    fn run(&self, _instance: &Instance, _now: Instant, _out: &mut Vec<Effect>) {
        self.0.fetch_add(1, Ordering::SeqCst);
    }
}

/// Lets the spawned instance task run whatever is due at the current (paused) time.
async fn settle() {
    for _ in 0..20 {
        tokio::task::yield_now().await;
    }
}

#[tokio::test(start_paused = true)]
async fn late_ticks_are_skipped_not_burst() {
    let ticks = Arc::new(AtomicU64::new(0));
    let (deps, mut world_rx) = spawned_deps(vec![Box::new(CountTicks(ticks.clone()))]);
    let handle = spawn_instance(InstanceId(6), def(), deps);

    // The first tick fires at once (t = 0).
    settle().await;
    assert_eq!(ticks.load(Ordering::SeqCst), 1);

    // The task is held up past three slots (33.3, 66.7 and 100 ms at 30 Hz): one late tick,
    // not a burst of three (`Burst` would give 4).
    tokio::time::advance(Duration::from_millis(110)).await;
    settle().await;
    assert_eq!(ticks.load(Ordering::SeqCst), 2);

    // The next tick keeps the original grid (133.3 ms), not "late tick + period" (143.3 ms, which
    // `Delay` would give).
    tokio::time::advance(Duration::from_millis(20)).await;
    settle().await;
    assert_eq!(ticks.load(Ordering::SeqCst), 2, "t = 130 ms: no slot due");
    tokio::time::advance(Duration::from_millis(5)).await;
    settle().await;
    assert_eq!(
        ticks.load(Ordering::SeqCst),
        3,
        "t = 135 ms: the 133.3 ms slot fired"
    );

    handle.tx.send(InstanceInput::Shutdown).await.unwrap();
    let closed = world_rx.recv().await.expect("a report");
    assert!(!closed.panicked);
}
