//! Interest management inside the instance (plan Phase 2 Task 14; spec 9.3-9.5, K113 Q4): the
//! players' visible sets, the appear/disappear effects, the observer index, the open budget and the
//! appear sinks, driven through the instance's tick.
//!
//! The radii, cell size, hysteresis, cap, update period and budget are test values: the real
//! radii come from the relevancy facts (Task 16), the rest from the configuration. 80 m is the
//! pawn's CDO cull radius (docs/phase-2/re/R-01-15-relevancy.md).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use glam::Vec3;
use metrics_exporter_prometheus::PrometheusBuilder;
use proptest::prelude::*;
use ro_content::test_support::ContentBuilder;
use ro_content::{LevelActor, LevelSelection, Placement, Rotation, ValueStatus, ZoneLevel};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, AppearSink, DisappearReason, Instance, InstanceConfig, InstanceDef, InstanceDeps,
    InstanceId, InstanceInput, InterestRadii, InterestSetup, InterestSetupError, LeaveReason,
    OpenBudget, WorldNotifier,
};
use ro_game::interest::{InterestConfig, InterestRadius};
use ro_game::movement::{SpeedCheckConfig, SpeedModifiers};
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::PersistHandle;
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{PlayerId, Unit, UnitRef};
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_game::zone::world_actors::ZoneSetup;
use ro_protocol::udp;
use ro_util::{CharacterId, ClientBuild, Clock, ManualClock, NpcId, ZoneId};
use std::collections::{BTreeMap, BTreeSet};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;

/// 80 m, the pawn's and `NPC_C`'s CDO cull radius (R-01); exit 88 m with the 10 % test hysteresis.
const ENTER_CM: u32 = 8000;
const EXIT_CM: f32 = 8800.0;
const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";

// ------------------------------------------------------------------------------------------------
// Harness
// ------------------------------------------------------------------------------------------------

fn interest(update_every_ticks: u16, per_tick: u16, max_visible: u16) -> InterestSetup {
    InterestSetup {
        config: InterestConfig {
            cell_size_cm: 5000,
            hysteresis_pct: 10,
            max_visible,
            update_every_ticks,
        },
        budget: OpenBudget {
            per_connection_per_tick: per_tick,
        },
        // No time hysteresis unless a test sets one (`with_timeout`).
        relevant_timeout_ms: 0,
        radii: InterestRadii {
            player_pawn: InterestRadius { enter_cm: ENTER_CM },
            level_classes: BTreeMap::from([(
                udp::NPC_C.name.to_owned(),
                InterestRadius { enter_cm: ENTER_CM },
            )]),
            dynamic_classes: BTreeMap::from([(
                udp::BP_NPC_BASE_C.name.to_owned(),
                InterestRadius { enter_cm: ENTER_CM },
            )]),
        },
    }
}

fn with_timeout(mut setup: InterestSetup, ms: u32) -> InterestSetup {
    setup.relevant_timeout_ms = ms;
    setup
}

fn deps(clock: Arc<dyn Clock>) -> InstanceDeps {
    let (closed, _) = mpsc::channel(1);
    InstanceDeps {
        config: InstanceConfig {
            tick_hz: NonZeroU32::new(30).unwrap(),
            inbound_capacity: NonZeroUsize::new(16).unwrap(),
            player_actor_ids: ActorIdRange {
                first: 9000,
                last: 9999,
            },
        },
        clock,
        nav: Arc::new(AlwaysWalkable),
        systems: Vec::new(),
        world: WorldNotifier::new(closed),
        session: TcpSessionDeps {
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
        },
        persist: PersistHandle::unattached(NonZeroUsize::new(1).unwrap()).0,
        save_interval: Duration::from_secs(60),
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    }
}

/// What the sink saw.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    Appear(PlayerId, UnitRef),
    Disappear(PlayerId, UnitRef, DisappearReason),
    Reset(PlayerId),
}

#[derive(Clone, Default)]
struct Recorder(Arc<Mutex<Vec<Seen>>>);

impl Recorder {
    fn take(&self) -> Vec<Seen> {
        std::mem::take(&mut *self.0.lock().unwrap())
    }
}

impl AppearSink for Recorder {
    fn reset(&mut self, viewer: PlayerId, _ctx: &mut Instance) {
        self.0.lock().unwrap().push(Seen::Reset(viewer));
    }

    fn appear(&mut self, viewer: PlayerId, subject: UnitRef, _ctx: &mut Instance) {
        self.0.lock().unwrap().push(Seen::Appear(viewer, subject));
    }

    fn disappear(
        &mut self,
        viewer: PlayerId,
        subject: UnitRef,
        reason: DisappearReason,
        _ctx: &mut Instance,
    ) {
        self.0
            .lock()
            .unwrap()
            .push(Seen::Disappear(viewer, subject, reason));
    }
}

struct World {
    instance: Instance,
    clock: Arc<ManualClock>,
    seen: Recorder,
    _tx: mpsc::Sender<InstanceInput>,
}

impl World {
    fn new(setup: InterestSetup) -> Self {
        Self::with_id(1, setup)
    }

    fn with_id(id: u32, setup: InterestSetup) -> Self {
        Self::on_channel(id, 1, setup)
    }

    /// The instance `id` of Dorion channel `channel` (each channel is its own instance, K113 Q2).
    fn on_channel(id: u32, channel: u16, setup: InterestSetup) -> Self {
        let clock = Arc::new(ManualClock::new(0));
        let (tx, rx) = mpsc::channel(16);
        let def = InstanceDef {
            name: "visibility".to_owned(),
            zone: ZoneId(common::DORION),
            channel,
        };
        let mut instance = Instance::new(InstanceId(id), def, deps(clock.clone()), rx);
        instance.set_interest(setup).unwrap();
        let seen = Recorder::default();
        instance.add_appear_sink(Box::new(seen.clone()));
        Self {
            instance,
            clock,
            seen,
            _tx: tx,
        }
    }

    /// Adds the player of character `c` at `pos`, ready to view (as after its UDP join).
    fn add(&mut self, c: i64, pos: Vec3) -> PlayerId {
        let id = self.add_unready(c, pos);
        self.apply(vec![Effect::ViewReady { viewer: id }]);
        id
    }

    /// Adds the player of character `c` at `pos`, not ready to view yet (no UDP join).
    fn add_unready(&mut self, c: i64, pos: Vec3) -> PlayerId {
        let mut player: Player = common::player(&common::warrior_row(), 1);
        player.character = CharacterId(c);
        player.unit = Unit {
            position: pos,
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
        };
        self.instance.add_player(player, admission(c)).unwrap()
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
        self.clock.advance(Duration::from_millis(33));
    }

    /// Applies `effects` outside a tick (the apply phase alone).
    fn apply(&mut self, mut effects: Vec<Effect>) {
        self.instance.apply(&mut effects);
    }

    fn move_to(&mut self, id: PlayerId, pos: Vec3) {
        self.apply(vec![Effect::MoveTo {
            unit: UnitRef::Player(id),
            position: pos,
            yaw_deg: None,
        }]);
    }

    fn visible(&self, id: PlayerId) -> BTreeSet<UnitRef> {
        self.instance.player(id).unwrap().visible().iter().collect()
    }

    fn observers_of(&self, subject: UnitRef) -> Vec<PlayerId> {
        self.instance
            .observers()
            .unwrap()
            .observers_of(subject)
            .to_vec()
    }
}

fn admission(c: i64) -> AdmissionId {
    AdmissionId::new(u64::try_from(c).unwrap())
}

fn at_x(x: f32) -> Vec3 {
    Vec3::new(x, 0.0, 0.0)
}

fn p(id: PlayerId) -> UnitRef {
    UnitRef::Player(id)
}

/// The sink events whose viewer is `viewer`.
fn of_viewer(seen: &[Seen], viewer: PlayerId) -> Vec<Seen> {
    seen.iter()
        .copied()
        .filter(|s| match s {
            Seen::Appear(v, _) | Seen::Disappear(v, _, _) | Seen::Reset(v) => *v == viewer,
        })
        .collect()
}

// ------------------------------------------------------------------------------------------------
// Tests
// ------------------------------------------------------------------------------------------------

#[test]
fn two_players_in_range_see_each_other() {
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    let b = w.add(2, Vec3::new(3000.0, 4000.0, 0.0));
    w.tick();
    assert_eq!(w.visible(a), BTreeSet::from([p(b)]));
    assert_eq!(w.visible(b), BTreeSet::from([p(a)]));
    assert_eq!(w.observers_of(p(a)), vec![b]);
    assert_eq!(w.observers_of(p(b)), vec![a]);
    let mut seen = w.seen.take();
    seen.sort_by_key(|s| format!("{s:?}"));
    let mut expected = vec![Seen::Appear(a, p(b)), Seen::Appear(b, p(a))];
    expected.sort_by_key(|s| format!("{s:?}"));
    assert_eq!(seen, expected);
    // Nothing changes on the next update.
    w.tick();
    assert!(w.seen.take().is_empty());
}

/// A thread-local log capture (the tick runs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::DEBUG)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    fn lines(&self, msg: &str) -> Vec<String> {
        String::from_utf8(self.0.lock().unwrap().clone())
            .unwrap()
            .lines()
            .filter(|l| l.contains(msg))
            .map(str::to_owned)
            .collect()
    }
}

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// E2E diagnostics (after E2E-A round 1): every appear is one `debug` line per viewer with the
/// viewer's character id, the subject's kind and id (no name) and the distance in metres.
#[test]
fn an_appear_writes_one_debug_line_per_viewer() {
    let logs = Captured::default();
    let _guard = logs.install();
    let mut w = World::new(interest(1, 8, 100));
    w.add(1, Vec3::ZERO);
    w.add(2, Vec3::new(3000.0, 4000.0, 0.0));
    w.tick();
    let lines = logs.lines("subject appears");
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (viewer, subject) in [(1, 2), (2, 1)] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains(&format!("viewer={viewer} "))
                    && l.contains("subject_kind=\"player\"")
                    && l.contains(&format!("subject_id={subject} "))
                    && l.contains("distance_m=50.0")),
            "{lines:?}"
        );
    }
    // vacuum guard: nothing changes on the next update, so no new line (none per tick)
    w.tick();
    assert_eq!(logs.lines("subject appears").len(), 2);
}

/// Review of the diagnostics (Important 1): a player who leaves disappears for every viewer with
/// the same `debug` line, naming the leaver by its character id even though it is gone.
#[test]
fn a_leave_writes_the_disappear_line_for_each_viewer() {
    let logs = Captured::default();
    let _guard = logs.install();
    let mut w = World::new(interest(1, 8, 100));
    w.add(1, Vec3::ZERO);
    w.add(2, Vec3::new(3000.0, 4000.0, 0.0));
    w.add(3, Vec3::new(0.0, 1000.0, 0.0));
    w.tick();
    // vacuum guard: nobody has disappeared yet
    assert!(logs.lines("subject disappears").is_empty());
    w.apply(vec![Effect::Leave {
        character: CharacterId(1),
        admission: admission(1),
        reason: LeaveReason::Logout,
    }]);
    let lines = logs.lines("subject disappears");
    assert_eq!(lines.len(), 2, "{lines:?}");
    for (viewer, distance) in [(2, "50.0"), (3, "10.0")] {
        assert!(
            lines
                .iter()
                .any(|l| l.contains(&format!("viewer={viewer} "))
                    && l.contains("subject_kind=\"player\"")
                    && l.contains("subject_id=1 ")
                    && l.contains(&format!("distance_m={distance}"))
                    && l.contains("reason=\"left\"")),
            "{lines:?}"
        );
    }
}

#[test]
fn player_out_of_range_is_not_visible() {
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    // Exactly on the enter radius does not enter (UE: below NetCullDistanceSquared).
    let b = w.add(2, at_x(ENTER_CM as f32));
    let c = w.add(3, Vec3::new(0.0, 20_000.0, 0.0));
    w.tick();
    assert!(w.visible(a).is_empty());
    assert!(w.visible(b).is_empty(), "a and b are 80 m apart");
    assert!(w.visible(c).is_empty());
    assert!(w.seen.take().is_empty());
    assert_eq!(w.instance.observers().unwrap().subject_count(), 0);

    w.move_to(b, at_x(ENTER_CM as f32 - 1.0));
    w.tick();
    assert_eq!(w.visible(a), BTreeSet::from([p(b)]));
    assert!(w.visible(c).is_empty());
}

/// Phase 5 Task 5c: the floors of Narun Tower are places of one level and one instance, 3.3 km and more
/// apart, so distance alone keeps them from seeing each other (the starts of floors 4 and 7).
#[test]
fn two_floors_of_the_tower_do_not_see_each_other() {
    let floor_4 = Vec3::new(-269_874.0, -343_800.0, 144.0);
    let floor_7 = Vec3::new(127_079.0, -340_714.0, 93.0);
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, floor_4);
    let b = w.add(2, floor_4 + Vec3::new(1000.0, 0.0, 0.0));
    let c = w.add(3, floor_7);
    w.tick();
    assert_eq!(
        w.visible(a),
        BTreeSet::from([p(b)]),
        "vacuum guard: one floor"
    );
    assert!(w.visible(c).is_empty());
    // b goes to the other floor.
    w.move_to(b, floor_7 + Vec3::new(1000.0, 0.0, 0.0));
    w.tick();
    assert!(w.visible(a).is_empty());
    assert_eq!(w.visible(c), BTreeSet::from([p(b)]));
    assert_eq!(w.visible(b), BTreeSet::from([p(c)]));
}

#[test]
fn leaving_the_instance_disappears_for_every_viewer() {
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    let b = w.add(2, at_x(1000.0));
    let c = w.add(3, at_x(-1000.0));
    w.tick();
    assert_eq!(w.observers_of(p(a)), {
        let mut v = vec![b, c];
        v.sort();
        v
    });
    w.seen.take();

    w.apply(vec![Effect::Leave {
        character: CharacterId(1),
        admission: admission(1),
        reason: LeaveReason::Logout,
    }]);
    // In the apply of the leave itself, for both observers.
    let mut seen = w.seen.take();
    seen.sort_by_key(|s| format!("{s:?}"));
    let mut expected = vec![
        Seen::Disappear(b, p(a), DisappearReason::Left),
        Seen::Disappear(c, p(a), DisappearReason::Left),
    ];
    expected.sort_by_key(|s| format!("{s:?}"));
    assert_eq!(seen, expected);
    assert!(w.observers_of(p(a)).is_empty());
    assert_eq!(w.visible(b), BTreeSet::from([p(c)]));
    assert_eq!(w.visible(c), BTreeSet::from([p(b)]));
    // The leaver no longer observes anyone.
    assert_eq!(w.observers_of(p(b)), vec![c]);
    assert_eq!(w.observers_of(p(c)), vec![b]);
    // Nothing more on the next update.
    w.tick();
    assert!(w.seen.take().is_empty());
}

#[test]
fn appear_beyond_the_budget_is_deferred_in_distance_order() {
    // Budget 2, no update between the first tick and the fourth.
    let mut w = World::new(interest(10, 2, 100));
    let v = w.add(1, Vec3::ZERO);
    let s500 = w.add(2, at_x(500.0));
    let s100 = w.add(3, at_x(-100.0));
    let s300 = w.add(4, Vec3::new(0.0, 300.0, 0.0));
    let s400 = w.add(5, Vec3::new(0.0, -400.0, 0.0));
    let s200 = w.add(6, Vec3::new(0.0, 0.0, 200.0));

    w.tick();
    assert_eq!(
        of_viewer(&w.seen.take(), v),
        vec![Seen::Appear(v, p(s100)), Seen::Appear(v, p(s200))]
    );
    assert_eq!(
        w.instance.player(v).unwrap().pending_appears(),
        &[p(s300), p(s400), p(s500)]
    );

    w.tick();
    assert_eq!(
        of_viewer(&w.seen.take(), v),
        vec![Seen::Appear(v, p(s300)), Seen::Appear(v, p(s400))]
    );
    assert_eq!(w.instance.player(v).unwrap().pending_appears(), &[p(s500)]);

    w.tick();
    assert_eq!(of_viewer(&w.seen.take(), v), vec![Seen::Appear(v, p(s500))]);
    assert!(w.instance.player(v).unwrap().pending_appears().is_empty());
    assert_eq!(w.visible(v).len(), 5);

    w.tick();
    assert!(w.seen.take().is_empty());
}

#[test]
fn disappear_is_never_deferred() {
    let mut w = World::new(interest(1, 1, 100));
    let v = w.add(1, Vec3::ZERO);
    let subjects: Vec<PlayerId> = (0..4)
        .map(|i| w.add(10 + i, Vec3::new(0.0, 100.0 * (i as f32 + 1.0), 0.0)))
        .collect();
    for _ in 0..8 {
        w.tick();
    }
    assert_eq!(w.visible(v).len(), 4);
    w.seen.take();

    // All four go far away at once: all four disappear in the same tick, despite a budget of 1.
    for (i, s) in subjects.iter().enumerate() {
        w.move_to(*s, Vec3::new(50_000.0, 1000.0 * i as f32, 0.0));
    }
    w.tick();
    let seen = of_viewer(&w.seen.take(), v);
    assert_eq!(seen.len(), 4, "{seen:?}");
    assert!(
        seen.iter()
            .all(|s| matches!(s, Seen::Disappear(_, _, DisappearReason::OutOfRange)))
    );
    assert!(w.visible(v).is_empty());
}

#[test]
fn visibility_changes_only_in_apply() {
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    let b = w.add(2, at_x(1000.0));

    let mut effects = Vec::new();
    w.instance.compute(w.clock.now(), &mut effects);
    assert!(effects.contains(&Effect::Appear {
        viewer: a,
        subject: p(b)
    }));
    assert!(effects.contains(&Effect::Appear {
        viewer: b,
        subject: p(a)
    }));
    // Compute only proposes.
    assert!(w.visible(a).is_empty());
    assert!(w.visible(b).is_empty());
    assert_eq!(w.instance.observers().unwrap().subject_count(), 0);
    assert!(w.seen.take().is_empty());

    w.instance.apply(&mut effects);
    assert_eq!(w.visible(a), BTreeSet::from([p(b)]));
    assert_eq!(w.observers_of(p(a)), vec![b]);
    assert_eq!(w.seen.take().len(), 2);
}

#[test]
fn no_appear_for_self() {
    let mut w = World::new(interest(1, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    let mut effects = Vec::new();
    w.instance.compute(w.clock.now(), &mut effects);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::Appear { .. } | Effect::DeferAppears { .. })),
        "{effects:?}"
    );
    // An appear of the viewer itself is ignored in apply too.
    w.apply(vec![Effect::Appear {
        viewer: a,
        subject: p(a),
    }]);
    assert!(w.visible(a).is_empty());
    assert!(w.seen.take().is_empty());
    assert!(w.observers_of(p(a)).is_empty());
}

#[test]
fn visible_sets_update_every_n_ticks() {
    let mut w = World::new(interest(3, 8, 100));
    let a = w.add(1, Vec3::ZERO);
    let b = w.add(2, at_x(1000.0));
    w.tick(); // tick 0: update
    assert_eq!(w.visible(a), BTreeSet::from([p(b)]));
    w.move_to(b, at_x(EXIT_CM + 1000.0));
    w.tick(); // tick 1
    w.tick(); // tick 2
    assert_eq!(w.visible(a), BTreeSet::from([p(b)]), "no update yet");
    w.tick(); // tick 3: update
    assert!(w.visible(a).is_empty());
}

#[test]
fn sinks_get_disappears_before_appears() {
    let mut w = World::new(interest(1, 8, 100));
    let v = w.add(1, Vec3::ZERO);
    let near = w.add(2, at_x(1000.0));
    let far = w.add(3, at_x(30_000.0));
    w.tick();
    w.seen.take();
    // One apply with an appear before a disappear: the sinks get the disappear first.
    w.move_to(far, at_x(-1000.0));
    w.apply(vec![
        Effect::Appear {
            viewer: v,
            subject: p(far),
        },
        Effect::Disappear {
            viewer: v,
            subject: p(near),
            reason: DisappearReason::OutOfRange,
        },
    ]);
    assert_eq!(
        w.seen.take(),
        vec![
            Seen::Disappear(v, p(near), DisappearReason::OutOfRange),
            Seen::Appear(v, p(far)),
        ]
    );
}

#[test]
fn appear_and_leave_in_one_tick_cancel_out() {
    let mut w = World::new(interest(1, 8, 100));
    let v = w.add(1, Vec3::ZERO);
    let s = w.add(2, at_x(30_000.0));
    w.tick();
    w.seen.take();
    w.apply(vec![
        Effect::Appear {
            viewer: v,
            subject: p(s),
        },
        Effect::Leave {
            character: CharacterId(2),
            admission: admission(2),
            reason: LeaveReason::Disconnected,
        },
    ]);
    assert!(w.seen.take().is_empty(), "the sinks never saw it open");
    assert!(w.visible(v).is_empty());
    assert!(w.observers_of(p(s)).is_empty());
}

#[test]
fn moving_player_is_refiled_from_its_filed_position() {
    // Many moves across cells, then back: the grid holds one entry, so the subject appears once.
    let mut w = World::new(interest(1, 8, 100));
    let v = w.add(1, Vec3::ZERO);
    let s = w.add(2, at_x(1000.0));
    w.tick();
    for i in 1..=20 {
        w.move_to(s, Vec3::new(5000.0 * i as f32, -3000.0 * i as f32, 0.0));
        w.tick();
    }
    assert!(w.visible(v).is_empty());
    let watcher = w.add(3, Vec3::new(100_000.0, -60_000.0, 0.0));
    w.tick();
    assert_eq!(w.visible(watcher), BTreeSet::from([p(s)]));
    w.seen.take();
    w.move_to(s, at_x(500.0));
    w.tick();
    let seen = of_viewer(&w.seen.take(), v);
    assert_eq!(seen, vec![Seen::Appear(v, p(s))]);
    assert!(!w.visible(watcher).contains(&p(s)));
}

#[test]
fn level_actors_with_a_class_radius_are_subjects() {
    let placed = |name: &str, class: &str, npc: Option<i32>, x: f32| LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        placement: Some(Placement {
            location_cm: at_x(x),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        }),
    };
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(common::DORION),
            level_path: LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .level_actor(
            LEVEL,
            placed("NearNpc", udp::NPC_C.name, Some(999_001), 2000.0),
        )
        .level_actor(
            LEVEL,
            placed("FarNpc", udp::NPC_C.name, Some(999_002), 20_000.0),
        )
        .level_actor(
            LEVEL,
            placed(
                "ChatAreaMaradon_2",
                udp::CHAT_AREA_MARADON_C.name,
                None,
                100.0,
            ),
        )
        .build()
        .unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 8999,
        },
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();

    let mut w = World::new(interest(1, 8, 100));
    // Set up twice (review M-9): the level actors are filed once.
    let again = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: 257,
            last: 8999,
        },
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    w.instance.set_zone(again).unwrap();
    w.instance.set_zone(setup).unwrap();
    let index_of = |w: &World, class: &str, x: f32| {
        w.instance
            .zone()
            .unwrap()
            .placed_level_actors()
            .find(|(_, c, pos)| *c == class && pos.x == x)
            .map(|(i, _, _)| UnitRef::Level(i))
            .unwrap()
    };
    let near = index_of(&w, udp::NPC_C.name, 2000.0);
    let far = index_of(&w, udp::NPC_C.name, 20_000.0);
    let v = w.add(1, Vec3::ZERO);
    // Each level actor is a candidate once: compute proposes one appear for the near NPC.
    let mut effects = Vec::new();
    w.instance.compute(w.clock.now(), &mut effects);
    assert_eq!(
        effects
            .iter()
            .filter(|e| matches!(e, Effect::Appear { viewer, .. } if *viewer == v))
            .collect::<Vec<_>>(),
        vec![&Effect::Appear {
            viewer: v,
            subject: near
        }]
    );
    w.tick();
    // The chat area has no radius: not interest-managed, never a subject.
    assert_eq!(w.visible(v), BTreeSet::from([near]));
    assert_eq!(w.observers_of(near), vec![v]);
    w.move_to(v, at_x(19_000.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([far]));
}

#[test]
fn set_interest_refuses_unusable_setups() {
    let clock = Arc::new(ManualClock::new(0));
    let (_tx, rx) = mpsc::channel(16);
    let def = InstanceDef {
        name: "refused".to_owned(),
        zone: ZoneId(common::DORION),
        channel: 1,
    };
    let mut instance = Instance::new(InstanceId(2), def, deps(clock), rx);
    assert_eq!(
        instance.set_interest(interest(1, 0, 100)),
        Err(InterestSetupError::ZeroOpenBudget)
    );
    assert!(matches!(
        instance.set_interest(interest(0, 8, 100)),
        Err(InterestSetupError::Config(_))
    ));
    let mut huge = interest(1, 8, 100);
    huge.radii.player_pawn = InterestRadius { enter_cm: u32::MAX };
    assert!(matches!(
        instance.set_interest(huge),
        Err(InterestSetupError::ExitRadius(_))
    ));
    assert!(instance.observers().is_none(), "interest stays off");
}

/// The value of the first sample line whose series contains every one of `parts`.
fn sample(rendered: &str, name: &str, parts: &[&str]) -> Option<f64> {
    rendered.lines().find_map(|line| {
        let (series, value) = line.rsplit_once(' ')?;
        (series.starts_with(name) && parts.iter().all(|p| series.contains(p)))
            .then(|| value.trim().parse().ok())
            .flatten()
    })
}

#[test]
fn visibility_metrics_count_appears_disappears_and_deferrals() {
    let recorder = PrometheusBuilder::new().build_recorder();
    let handle = recorder.handle();
    metrics::with_local_recorder(&recorder, || {
        let mut w = World::with_id(7, interest(1, 1, 100));
        let _a = w.add(1, Vec3::ZERO);
        let _b = w.add(2, at_x(100.0));
        let _c = w.add(3, at_x(200.0));
        w.tick(); // each viewer: 1 appears, 1 waits
        w.tick(); // the waiting ones appear
        let rendered = handle.render();
        let id = "instance_id=\"7\"";
        assert_eq!(
            sample(&rendered, "ro_appear_total", &[id]),
            Some(6.0),
            "{rendered}"
        );
        assert_eq!(
            sample(&rendered, "ro_appear_deferred_total", &[id]),
            Some(3.0),
            "{rendered}"
        );
        assert_eq!(
            sample(&rendered, "ro_visible_actors_count", &[id]),
            Some(6.0),
            "three viewers recorded on each of two update ticks: {rendered}"
        );
        w.apply(vec![Effect::Leave {
            character: CharacterId(1),
            admission: admission(1),
            reason: LeaveReason::Logout,
        }]);
        let rendered = handle.render();
        assert_eq!(
            sample(&rendered, "ro_disappear_total", &[id, "reason=\"left\""]),
            Some(2.0),
            "{rendered}"
        );
    });
}

#[test]
fn brief_exit_does_not_close_before_the_timeout() {
    // Plan review T14-1: Unreal's RelevantTimeout. 1 s here; ticks of 33 ms, an update every tick.
    let mut w = World::new(with_timeout(interest(1, 8, 100), 1000));
    let v = w.add(1, Vec3::ZERO);
    let s = w.add(2, at_x(1000.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([p(s)]));
    w.seen.take();
    w.move_to(s, at_x(EXIT_CM + 500.0));
    // 0.99 s beyond the exit radius: still visible.
    for _ in 0..30 {
        w.tick();
        assert!(w.visible(v).contains(&p(s)));
    }
    assert!(w.seen.take().is_empty());
    // Past the timeout: it disappears.
    for _ in 0..3 {
        w.tick();
    }
    assert!(!w.visible(v).contains(&p(s)));
    assert_eq!(
        of_viewer(&w.seen.take(), v),
        vec![Seen::Disappear(v, p(s), DisappearReason::OutOfRange)]
    );
}

#[test]
fn return_within_the_timeout_keeps_the_channel() {
    let mut w = World::new(with_timeout(interest(1, 8, 100), 1000));
    let v = w.add(1, Vec3::ZERO);
    let s = w.add(2, at_x(1000.0));
    w.tick();
    w.seen.take();
    for _ in 0..5 {
        w.move_to(s, at_x(EXIT_CM + 500.0));
        for _ in 0..20 {
            w.tick();
        }
        w.move_to(s, at_x(EXIT_CM - 500.0));
        w.tick();
    }
    assert!(w.visible(v).contains(&p(s)));
    assert!(w.seen.take().is_empty(), "no close and reopen");
    // The clock restarted at each return: another 0.66 s outside does not close it either.
    w.move_to(s, at_x(EXIT_CM + 500.0));
    for _ in 0..20 {
        w.tick();
    }
    assert!(w.visible(v).contains(&p(s)));
}

#[test]
fn cap_eviction_does_not_wait_for_the_timeout() {
    // A subject pushed out of the cap while inside its exit radius disappears at once.
    let mut w = World::new(with_timeout(interest(1, 8, 1), 5000));
    let v = w.add(1, Vec3::ZERO);
    let far = w.add(2, at_x(5000.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([p(far)]));
    w.seen.take();
    let near = w.add(3, at_x(100.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([p(near)]));
    assert_eq!(
        of_viewer(&w.seen.take(), v),
        vec![
            Seen::Disappear(v, p(far), DisappearReason::OutOfRange),
            Seen::Appear(v, p(near)),
        ]
    );
}

#[test]
fn no_appear_before_the_viewer_is_ready() {
    // Plan review T14-2: nothing reaches a client that has not finished loading the level.
    let mut w = World::new(interest(1, 8, 100));
    let early = w.add_unready(1, Vec3::ZERO);
    let other = w.add(2, at_x(1000.0));
    for _ in 0..5 {
        w.tick();
    }
    assert!(w.visible(early).is_empty());
    assert!(of_viewer(&w.seen.take(), early).is_empty());
    // It is a subject all the same: the ready player sees it.
    assert_eq!(w.visible(other), BTreeSet::from([p(early)]));
    // An appear for a viewer that is not ready is ignored in apply too.
    w.apply(vec![Effect::Appear {
        viewer: early,
        subject: p(other),
    }]);
    assert!(w.visible(early).is_empty());
}

#[test]
fn appears_flush_in_distance_order_when_ready() {
    let mut w = World::new(interest(1, 2, 100));
    let v = w.add_unready(1, Vec3::ZERO);
    let s300 = w.add(2, at_x(300.0));
    let s100 = w.add(3, at_x(-100.0));
    let s200 = w.add(4, Vec3::new(0.0, 200.0, 0.0));
    w.tick();
    w.tick();
    assert!(of_viewer(&w.seen.take(), v).is_empty());

    w.apply(vec![Effect::ViewReady { viewer: v }]);
    w.tick();
    w.tick();
    assert_eq!(
        of_viewer(&w.seen.take(), v),
        vec![
            Seen::Appear(v, p(s100)),
            Seen::Appear(v, p(s200)),
            Seen::Appear(v, p(s300)),
        ]
    );
}

#[test]
fn compute_proposes_view_ready_only_for_a_joined_client() {
    // A player without a UDP session (test support has no connection) never becomes ready by
    // itself: compute proposes no ViewReady for it.
    let mut w = World::new(interest(1, 8, 100));
    let _unready = w.add_unready(1, Vec3::ZERO);
    let mut effects = Vec::new();
    w.instance.compute(w.clock.now(), &mut effects);
    assert!(
        !effects
            .iter()
            .any(|e| matches!(e, Effect::ViewReady { .. })),
        "{effects:?}"
    );
}

#[test]
fn spawn_or_teleport_inside_one_cell_is_seen() {
    // Plan review T14-3: visible sets come from positions, never only from cell changes. Cells of
    // 50 m; everything here stays inside cell (0, 0).
    let mut w = World::new(interest(1, 8, 100));
    let v = w.add(1, Vec3::new(100.0, 100.0, 0.0));
    w.tick();
    // A spawn inside the viewer's cell.
    let spawned = w.add(2, Vec3::new(200.0, 300.0, 0.0));
    w.tick();
    assert!(w.visible(v).contains(&p(spawned)));
    // A teleport from far away into the viewer's cell.
    let traveller = w.add(3, Vec3::new(90_000.0, 0.0, 0.0));
    w.tick();
    assert!(!w.visible(v).contains(&p(traveller)));
    w.move_to(traveller, Vec3::new(4000.0, 4000.0, 0.0));
    w.tick();
    assert!(w.visible(v).contains(&p(traveller)));
    // A move inside the cell from beyond the exit radius to inside the enter radius: the cell does
    // not change, the visibility does.
    let walker = w.add(4, Vec3::new(4900.0, 4900.0, 9000.0));
    w.tick();
    assert!(
        !w.visible(v).contains(&p(walker)),
        "90 m up is beyond the 88 m exit radius"
    );
    w.move_to(walker, Vec3::new(4900.0, 4900.0, 0.0));
    w.tick();
    assert!(w.visible(v).contains(&p(walker)));
}

#[test]
fn interest_section_parses_with_r01_defaults() {
    // Plan review T14-4: until Task 16's facts, the radii come from the configuration; R-01's CDO
    // values are its defaults (80 m pawn and NPC_C, 150 m MerchantProxyLite_C).
    let text = r#"
        relevant_timeout_ms = 5000
        config = { cell_size_cm = 8000, hysteresis_pct = 10, max_visible = 128, update_every_ticks = 6 }
        budget = { per_connection_per_tick = 4 }

        [radii]
        player_pawn = { enter_cm = 8000 }
        level_classes = { NPC_C = { enter_cm = 8000 }, MerchantProxyLite_C = { enter_cm = 15000 } }
    "#;
    let setup: InterestSetup = toml::from_str(text).unwrap();
    assert_eq!(setup.relevant_timeout_ms, 5000);
    assert_eq!(setup.config.max_visible, 128);
    assert_eq!(setup.budget.per_connection_per_tick, 4);
    assert_eq!(setup.radii.player_pawn, InterestRadius { enter_cm: 8000 });
    assert_eq!(
        setup.radii.level_classes.get("MerchantProxyLite_C"),
        Some(&InterestRadius { enter_cm: 15_000 })
    );
    let mut w = World::new(interest(1, 8, 100));
    w.instance.set_interest(setup).unwrap();
    // An unknown key is refused, as every configuration section is.
    assert!(
        toml::from_str::<InterestSetup>(&format!(
            "{text}
extra = 1"
        ))
        .is_err()
    );
}

#[test]
fn timing_out_subjects_may_exceed_the_cap_until_the_timeout() {
    // Review M-7: a subject waiting out the relevant timeout keeps its place (UE semantics), so the
    // visible count is at most max_visible plus the subjects timing out, each for at most the
    // timeout.
    let mut w = World::new(with_timeout(interest(1, 8, 1), 1000));
    let v = w.add(1, Vec3::ZERO);
    let leaving = w.add(2, at_x(1000.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([p(leaving)]));
    w.move_to(leaving, at_x(EXIT_CM + 500.0));
    let newcomer = w.add(3, at_x(-1000.0));
    w.tick();
    assert_eq!(w.visible(v), BTreeSet::from([p(leaving), p(newcomer)]));
    for _ in 0..40 {
        w.tick();
        assert!(w.visible(v).len() <= 2);
    }
    assert_eq!(w.visible(v), BTreeSet::from([p(newcomer)]));
}

#[test]
fn reset_clears_the_view_lists_and_observers_and_tells_the_sinks() {
    // Review I-2 (test-support path; the UDP attach/detach path is in udp_join.rs).
    let mut w = World::new(with_timeout(interest(1, 1, 100), 5000));
    let v = w.add(1, Vec3::ZERO);
    let a = w.add(2, at_x(100.0));
    let b = w.add(3, at_x(200.0));
    let c = w.add(4, at_x(300.0));
    w.tick(); // v sees a; b and c wait
    w.move_to(a, at_x(EXIT_CM + 500.0));
    w.tick(); // a times out; b appears; c waits
    let placed = w.instance.player(v).unwrap();
    assert!(!placed.pending_appears().is_empty());
    assert!(w.visible(v).contains(&p(a)));
    w.seen.take();
    let watchers = w.observers_of(p(v));
    assert!(!watchers.is_empty());

    w.instance.reset_view(v);
    let placed = w.instance.player(v).unwrap();
    assert!(!placed.is_view_ready());
    assert!(placed.visible().is_empty());
    assert!(placed.pending_appears().is_empty());
    assert!(w.observers_of(p(a)).iter().all(|o| *o != v));
    assert!(w.observers_of(p(b)).iter().all(|o| *o != v));
    assert_eq!(
        w.seen.take(),
        vec![Seen::Reset(v)],
        "a reset, no disappears"
    );
    // Others still see v.
    assert_eq!(w.observers_of(p(v)), watchers);
    // Its stale lists never come back: nothing appears to it until it is ready again.
    for _ in 0..3 {
        w.tick();
    }
    assert!(of_viewer(&w.seen.take(), v).is_empty());
    w.apply(vec![Effect::ViewReady { viewer: v }]);
    for _ in 0..4 {
        w.tick();
    }
    let seen = of_viewer(&w.seen.take(), v);
    assert_eq!(
        seen,
        vec![Seen::Appear(v, p(b)), Seen::Appear(v, p(c))],
        "a is beyond its exit radius and does not enter again"
    );
}

#[test]
fn leave_clears_the_leaver_from_every_pending_list() {
    // Review M-8: a viewer that waited for the leaver without seeing it drops it too.
    let mut w = World::new(interest(10, 1, 100));
    let v = w.add(1, Vec3::ZERO);
    let near = w.add(2, at_x(100.0));
    let far = w.add(3, at_x(300.0));
    w.tick();
    assert_eq!(w.instance.player(v).unwrap().pending_appears(), &[p(far)]);
    w.apply(vec![Effect::Leave {
        character: CharacterId(3),
        admission: admission(3),
        reason: LeaveReason::Logout,
    }]);
    assert!(w.instance.player(v).unwrap().pending_appears().is_empty());
    assert_eq!(w.visible(v), BTreeSet::from([p(near)]));
}

#[test]
fn view_ready_waits_and_defer_lists_are_ignored_for_a_viewer_not_ready() {
    // Review I-1 (apply side): lists from an old view never land on a viewer that is not ready.
    let mut w = World::new(interest(1, 8, 100));
    let v = w.add_unready(1, Vec3::ZERO);
    let s = w.add(2, at_x(100.0));
    w.apply(vec![
        Effect::DeferAppears {
            viewer: v,
            subjects: vec![p(s)],
        },
        Effect::OutsideSince {
            viewer: v,
            subjects: vec![(p(s), w.clock.now())],
        },
    ]);
    assert!(w.instance.player(v).unwrap().pending_appears().is_empty());
    w.tick();
    assert!(w.visible(v).is_empty());
}

// ------------------------------------------------------------------------------------------------
// Property: the observer index mirrors the visible sets
// ------------------------------------------------------------------------------------------------

#[derive(Debug, Clone)]
enum Op {
    Move(usize, Vec3),
    Leave(usize),
    Ready(usize),
    Reset(usize),
    Tick,
}

fn pos() -> impl Strategy<Value = Vec3> {
    (
        -15_000.0_f32..15_000.0,
        -15_000.0_f32..15_000.0,
        -500.0_f32..500.0,
    )
        .prop_map(|(x, y, z)| Vec3::new(x, y, z))
}

fn op() -> impl Strategy<Value = Op> {
    prop_oneof![
        4 => (any::<usize>(), pos()).prop_map(|(i, p)| Op::Move(i, p)),
        1 => any::<usize>().prop_map(Op::Leave),
        1 => any::<usize>().prop_map(Op::Ready),
        1 => any::<usize>().prop_map(Op::Reset),
        4 => Just(Op::Tick),
    ]
}

/// Every `(subject, viewer)` pair of the visible sets.
fn visible_pairs(instance: &Instance) -> BTreeSet<(UnitRef, PlayerId)> {
    instance
        .players()
        .flat_map(|(viewer, placed)| placed.visible().iter().map(move |s| (s, viewer)))
        .collect()
}

#[test]
fn observers_index_matches_visible_sets() {
    use proptest::test_runner::{Config, RngAlgorithm, TestRng, TestRunner};
    use std::sync::atomic::{AtomicUsize, Ordering};

    let pairs_seen = AtomicUsize::new(0);
    let cap_reached = AtomicUsize::new(0);
    let resets = AtomicUsize::new(0);
    let mut runner = TestRunner::new_with_rng(
        Config::with_cases(64),
        TestRng::deterministic_rng(RngAlgorithm::ChaCha),
    );
    let strategy = (
        prop::collection::vec(pos(), 2..8),
        prop::collection::vec(op(), 1..40),
        1u16..4,
        1u16..6,
    );
    runner
        .run(&strategy, |(starts, ops, per_tick, max_visible)| {
            let mut w = World::new(interest(1, per_tick, max_visible));
            let mut live: Vec<(i64, PlayerId)> = Vec::new();
            for (i, start) in starts.iter().enumerate() {
                let c = i64::try_from(i).unwrap() + 1;
                live.push((c, w.add(c, *start)));
            }
            for op in ops {
                match op {
                    Op::Move(i, to) if !live.is_empty() => {
                        let (_, id) = live[i % live.len()];
                        w.move_to(id, to);
                    }
                    Op::Leave(i) if !live.is_empty() => {
                        let (c, _) = live.swap_remove(i % live.len());
                        w.apply(vec![Effect::Leave {
                            character: CharacterId(c),
                            admission: admission(c),
                            reason: LeaveReason::Logout,
                        }]);
                    }
                    Op::Ready(i) if !live.is_empty() => {
                        let (_, id) = live[i % live.len()];
                        w.apply(vec![Effect::ViewReady { viewer: id }]);
                    }
                    Op::Reset(i) if !live.is_empty() => {
                        let (_, id) = live[i % live.len()];
                        w.instance.reset_view(id);
                        resets.fetch_add(1, Ordering::Relaxed);
                    }
                    Op::Move(..) | Op::Leave(_) | Op::Ready(_) | Op::Reset(_) => {}
                    Op::Tick => w.tick(),
                }
                let observed: BTreeSet<(UnitRef, PlayerId)> =
                    w.instance.observers().unwrap().pairs().collect();
                let visible = visible_pairs(&w.instance);
                prop_assert_eq!(&observed, &visible);
                for (viewer, placed) in w.instance.players() {
                    let count = placed.visible().len();
                    prop_assert!(count <= usize::from(max_visible));
                    if count == usize::from(max_visible) {
                        cap_reached.fetch_add(1, Ordering::Relaxed);
                    }
                    if !placed.is_view_ready() {
                        prop_assert_eq!(count, 0, "a viewer not ready sees nothing");
                    }
                    prop_assert!(
                        !placed.visible().contains(p(viewer)),
                        "no viewer sees itself"
                    );
                }
                for (subject, _) in &visible {
                    if let UnitRef::Player(s) = subject {
                        prop_assert!(
                            w.instance.player(*s).is_some(),
                            "a gone player is seen by nobody"
                        );
                    }
                }
                pairs_seen.fetch_add(visible.len(), Ordering::Relaxed);
            }
            Ok(())
        })
        .unwrap();
    // Vacuum guard: the run made pairs visible, filled a cap and reset viewers.
    assert!(pairs_seen.load(Ordering::Relaxed) > 0);
    assert!(cap_reached.load(Ordering::Relaxed) > 0);
    assert!(resets.load(Ordering::Relaxed) > 0);
}

/// Phase 2 Task 28 (K113 Q2): each channel is its own instance, so players on different channels
/// never see each other, even at the same spot. A channel change is a leave of the old channel's
/// instance and an admission to the new one at the kept position: the players left behind see the
/// mover disappear, and on the new channel it sees only that channel's players.
#[test]
fn players_in_different_channels_do_not_see_each_other() {
    let mut one = World::on_channel(1, 1, interest(1, 8, 100));
    let mut two = World::on_channel(2, 2, interest(1, 8, 100));
    let spot = Vec3::new(100.0, 200.0, 0.0);
    let mover = one.add(1, spot);
    let stayer = one.add(2, spot);
    let other = two.add(3, spot);
    one.tick();
    two.tick();
    // Vacuum guard: the same channel's players at the spot see each other.
    assert_eq!(one.visible(mover), BTreeSet::from([p(stayer)]));
    assert_eq!(one.visible(stayer), BTreeSet::from([p(mover)]));
    assert!(
        two.visible(other).is_empty(),
        "channel 1's players are not on channel 2"
    );
    one.seen.take();
    two.seen.take();

    // The change: the mover leaves channel 1 and arrives on channel 2 at the same spot.
    one.apply(vec![Effect::Leave {
        character: CharacterId(1),
        admission: admission(1),
        reason: LeaveReason::Transfer,
    }]);
    let left = one.seen.take();
    one.tick();
    let arrived = two.add(1, spot);
    two.tick();
    assert!(one.visible(stayer).is_empty());
    assert_eq!(
        left,
        [Seen::Disappear(stayer, p(mover), DisappearReason::Left)],
        "the stayer sees the mover leave"
    );
    assert_eq!(two.visible(arrived), BTreeSet::from([p(other)]));
    assert_eq!(two.visible(other), BTreeSet::from([p(arrived)]));
    // Nothing of one instance ever reaches the other's viewers.
    assert!(two.seen.take().iter().all(|s| match s {
        Seen::Appear(_, u) | Seen::Disappear(_, u, _) => *u == p(arrived) || *u == p(other),
        Seen::Reset(_) => true,
    }));
}
