//! The server-side speed check on the effective movement speed (plan Task 36; K18, K91 (6), K94 P7,
//! K96).
//!
//! The check-level tests call [`check_move`] with a unit's [`EffectiveSpeed`]; the instance-level
//! tests tick an instance by hand with an injected clock and feed it c2s 0x02 SmoothSync states the
//! way the zone TCP endpoint delivers them. Metrics are read from a local Prometheus recorder the
//! instance binds its violation counters to; log lines from a thread-local subscriber.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use ro_content::Mount;
use ro_content::test_support::ContentBuilder;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    WorldNotifier,
};
use ro_game::movement::{
    AcceptedMove, EffectiveSpeed, MountSpeed, MoveBasis, MoveHistory, MoveVerdict,
    SpeedCheckConfig, SpeedSlot, SpeedSource, check_move,
};
use ro_game::nav::{AlwaysWalkable, NavValidator};
use ro_game::persist::{PersistConfig, PersistHandle, PersistJob};
use ro_game::player::Player;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{AsUnit, Unit, UnitRef};
use ro_game::violation::ViolationKind;
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::TcpMessage;
use ro_protocol::enums::EWalkType;
use ro_protocol::facts;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState};
use ro_protocol::udp::SocialGameStateCRep;
use ro_util::{CharacterId, ClientBuild, Clock, ItemId, ManualClock, ZoneId};
use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tokio::sync::mpsc;

/// K91 (6): +25 % over a 1 s window (guessed, docs/phase-1/guessed-values.md).
const CFG: SpeedCheckConfig = SpeedCheckConfig {
    tolerance_pct: 25,
    window_ms: 1000,
};
const ONE_SECOND: Duration = Duration::from_secs(1);
/// One tick at 30 Hz (K91 (2)), rounded down to whole milliseconds.
const ONE_TICK: Duration = Duration::from_millis(33);
/// A mount item of `content.mount` and its speed (docs/data/tables/mount.md, sample row).
const MOUNT_ITEM: ItemId = ItemId(800_450_010);
const MOUNT_SPEED: f32 = 900.0;
/// Where the common test character stands (its stored position).
const SPAWN: Vec3 = Vec3::new(-103_610.0, -2891.0, -56.0);
const CHARACTER: CharacterId = CharacterId(170_647);

// --- Check level ---------------------------------------------------------------------------------

/// A unit of the common test character, on foot, running (the server's default mode).
fn unit() -> Unit {
    common::player(&common::warrior_row(), 1).unit
}

fn east(cm: f32) -> Vec3 {
    SPAWN + Vec3::new(cm, 0.0, 0.0)
}

fn anchor(at: Instant) -> AcceptedMove {
    AcceptedMove {
        position: SPAWN,
        at,
    }
}

/// The history of a unit placed at the anchor with the speed cap `cap` (no arrival slack: these
/// tests measure the anchor).
fn history(anchor: AcceptedMove, cap: f32) -> MoveHistory {
    MoveHistory::new(NonZeroUsize::new(32).unwrap(), Duration::ZERO, anchor, cap)
}

fn judge(speed: &EffectiveSpeed, next: Vec3, elapsed: Duration) -> MoveVerdict {
    let start = Instant::now();
    let anchor = anchor(start);
    let history = history(anchor, speed.cm_per_s);
    // The client's previous state came with the anchor: no silence (K108).
    let basis = MoveBasis {
        anchor: &anchor,
        history: &history,
        last_state_at: start,
    };
    check_move(basis, next, start + elapsed, speed, &CFG)
}

fn is_accept(v: &MoveVerdict) -> bool {
    matches!(v, MoveVerdict::Accept)
}

fn is_speed_reject(v: &MoveVerdict) -> bool {
    matches!(v, MoveVerdict::Reject(violation, _) if violation.kind == ViolationKind::SpeedExceeded)
}

/// The walk base is `MaxPlayerWalkSpeed` (150 cm/s, K98 O-5): 150 × 1.25 × 1 s = 187.5 cm is the
/// last accepted distance; any farther is refused, and so is the run distance.
#[test]
fn walking_at_max_speed_is_accepted() {
    let mut u = unit();
    u.speed.walk_type = EWalkType::Walk;
    let speed = u.effective_speed();
    assert_eq!(speed.cm_per_s, 150.0);
    assert_eq!(speed.unwired, None);

    assert!(is_accept(&judge(&speed, east(187.5), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&speed, east(188.0), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&speed, east(562.5), ONE_SECOND)));
}

/// P9-521 (K397 (2), RE8-9): a move may rise the horizontal allowance of its measurement (a slope or a
/// staircase), one step (`MaxStepHeight` 45 cm) and one jump (210² / (2 × 980) = 22.5 cm), all measured. Running
/// (450 cm/s) for 1 s: 562.5 + 45 + 22.5 = 630 cm in place passes, 631 cm is `InvalidPosition`; a fall is free,
/// and a 45° slope at full speed passes.
#[test]
fn a_rise_beyond_a_step_a_jump_and_a_slope_is_refused_and_a_fall_is_free() {
    let up = |cm: f32| SPAWN + Vec3::new(0.0, 0.0, cm);
    let speed = unit().effective_speed();
    assert_eq!(speed.cm_per_s, 450.0, "vacuum guard: the run speed");
    assert!(is_accept(&judge(&speed, up(630.0), ONE_SECOND)));
    let hover = judge(&speed, up(631.0), ONE_SECOND);
    assert!(
        matches!(hover, MoveVerdict::Reject(v, _) if v.kind == ViolationKind::InvalidPosition),
        "{hover:?}"
    );
    assert!(
        is_accept(&judge(&speed, up(-10_000.0), ONE_SECOND)),
        "a fall"
    );
    let slope = SPAWN + Vec3::new(397.0, 0.0, 397.0);
    assert!(is_accept(&judge(&speed, slope, ONE_SECOND)), "a slope");
}

/// Running takes the run base, the pawn's `MaxWalkSpeed` (catalog fact, 450 cm/s): 562.5 cm in
/// 1 s passes, 563 cm does not.
#[test]
fn running_uses_the_run_base() {
    let u = unit();
    assert_eq!(
        u.speed.walk_type,
        EWalkType::Sprint,
        "the server's default mode"
    );
    let speed = u.effective_speed();
    let run_base = i32::try_from(facts::PAWN_MOVEMENT_MAX_WALK_SPEED_CM_PER_S).unwrap();
    assert_eq!(f64::from(speed.cm_per_s), f64::from(run_base));
    assert_eq!(speed.unwired, None);

    assert!(is_accept(&judge(&speed, east(562.5), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&speed, east(563.0), ONE_SECOND)));
    // The distance is horizontal: a fall of 10 m while standing still is not travel.
    assert!(is_accept(&judge(
        &speed,
        SPAWN - Vec3::new(0.0, 0.0, 1000.0),
        ONE_TICK
    )));
}

/// K94 P7: mounted, the base is the mount item's `content.mount.speed` (the mount writes
/// `MaxWalkSpeed`); a mount item the table does not hold cannot be judged (K96).
#[test]
fn mounted_speed_comes_from_content_mount() {
    let content = ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .mount(Mount {
            item_id: MOUNT_ITEM,
            speed_cm_per_s: MOUNT_SPEED,
        })
        .build()
        .unwrap();
    assert_eq!(content.counts().mounts, 1, "vacuum guard: one mount row");
    let ridden = MountSpeed::of(&content.mounts, MOUNT_ITEM);
    assert_eq!(ridden, MountSpeed::Known(MOUNT_SPEED));

    let on_foot = unit().effective_speed();
    let mut u = unit();
    u.speed.walk_type = EWalkType::Mound;
    u.speed.mount = Some(ridden);
    let mounted = u.effective_speed();
    assert_eq!(mounted.cm_per_s, MOUNT_SPEED);
    assert_eq!(mounted.unwired, None);

    // 900 × 1.25 × 1 s = 1125 cm.
    assert!(is_accept(&judge(&mounted, east(1125.0), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&mounted, east(1126.0), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&on_foot, east(1125.0), ONE_SECOND)));

    let unknown = MountSpeed::of(&content.mounts, ItemId(MOUNT_ITEM.0 + 1));
    assert_eq!(unknown, MountSpeed::Unknown(ItemId(MOUNT_ITEM.0 + 1)));
    u.speed.mount = Some(unknown);
    assert_eq!(u.effective_speed().unwired, Some(SpeedSource::Mount));
}

/// Phase 4 Task 13 I-1: a rider with a set mount bonus of 10 % is judged against the bound
/// `900 × 110 / 100 = 990` cm/s: 990 × 1.25 × 1 s = 1237.5 cm is accepted, farther refused; a freeze
/// still stops it (the bound is no exemption).
#[test]
fn a_bonus_rider_is_judged_against_the_bound() {
    let mut u = unit();
    u.speed.walk_type = EWalkType::Mound;
    u.speed.mount = Some(MountSpeed::Known(MOUNT_SPEED));
    let bare = u.effective_speed();
    assert!(
        is_speed_reject(&judge(&bare, east(1237.5), ONE_SECOND)),
        "vacuum guard: beyond the bare speed"
    );
    u.speed.mount_bonus_percent = 10;
    let bounded = u.effective_speed();
    assert_eq!((bounded.cm_per_s, bounded.unwired), (990.0, None));
    assert!(is_accept(&judge(&bounded, east(1237.5), ONE_SECOND)));
    assert!(is_speed_reject(&judge(&bounded, east(1238.0), ONE_SECOND)));
    u.speed.freeze = Some(ro_game::buff::Frozen {
        magic: ro_content::MagicId(1),
        until: Instant::now() + ONE_SECOND,
    });
    assert!(is_speed_reject(&judge(
        &u.effective_speed(),
        east(100.0),
        ONE_SECOND
    )));
}

/// K96: an active source the check cannot compute yet (here the transform speed of MAGIC_TYPE6,
/// Phase 3) never leads to a refusal: a move beyond the wired limit is accepted as a candidate
/// with its measurement; a move within it is a plain accept.
#[test]
fn unwired_active_modifier_logs_a_candidate_and_does_not_reject() {
    let mut u = unit();
    u.speed.unwired.insert(SpeedSource::Transform);
    let speed = u.effective_speed();
    assert_eq!(speed.unwired, Some(SpeedSource::Transform));

    match judge(&speed, east(10_000.0), ONE_SECOND) {
        MoveVerdict::AcceptUnjudged(candidate) => {
            assert_eq!(candidate.unwired, SpeedSource::Transform);
            assert_eq!(candidate.measure.distance_cm, 10_000.0);
            assert_eq!(candidate.measure.interval, ONE_SECOND);
            assert_eq!(candidate.measure.limit_cm, 562.5);
        }
        other => panic!("expected an unjudged accept, got {other:?}"),
    }
    assert!(is_accept(&judge(&speed, east(100.0), ONE_SECOND)));

    // Through the instance: the move is applied, no violation is counted, the candidate is logged
    // at warn with the source and the numbers.
    let mut hand = Hand::new();
    let mut player = common::player(&common::warrior_row(), 1);
    player.unit.speed.unwired.insert(SpeedSource::Transform);
    let id = hand.add(player);
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(10_000.0), 1.0));
    let logs = Captured::default();
    {
        let _guard = logs.install();
        hand.tick();
    }
    assert_eq!(hand.position(id), east(10_000.0));
    assert_eq!(hand.violations("speed_exceeded"), 0.0);
    let text = logs.text();
    let candidate: Vec<_> = text
        .lines()
        .filter(|l| l.contains("WARN") && l.contains("speed violation candidate"))
        .collect();
    assert_eq!(candidate.len(), 1, "logs: {text}");
    assert!(
        candidate[0].contains("unwired=\"transform\""),
        "{}",
        candidate[0]
    );
    assert!(
        candidate[0].contains("distance_cm=10000"),
        "{}",
        candidate[0]
    );
    assert!(candidate[0].contains("limit_cm=562.5"), "{}", candidate[0]);
}

/// K96 under the overwrite model of the client (character-values.md §5b; the plan's name
/// `effective_speed_sums_every_registered_modifier_source` was renamed, nothing is summed): the
/// effective speed takes every registered source into account:
/// the mount swaps the base, the one `SpeedPercend` slot scales it (the latest MAGIC_TYPE4 effect
/// overwrites, never stacks), the walk type picks the base field, and any unwired source is
/// reported.
#[test]
fn effective_speed_takes_every_registered_modifier_source() {
    let mut u = unit();
    let sources = u.speed.sources();
    let registered: Vec<SpeedSource> = sources.iter().map(|s| s.source()).collect();
    assert_eq!(
        registered,
        [SpeedSource::Mount, SpeedSource::SpeedSlot],
        "every wired source is consulted, in this order"
    );
    assert!(
        u.speed.unwired.first().is_none(),
        "no unwired source at entry"
    );

    u.speed.mount = Some(MountSpeed::Known(1000.0));
    u.speed.walk_type = EWalkType::Mound;
    // A slow, then a buff: the buff overwrites the slow (latest wins).
    u.speed.slot = SpeedSlot::Percent(50);
    u.speed.slot = SpeedSlot::Percent(150);
    let speed = u.effective_speed();
    assert_eq!(speed.cm_per_s, 1500.0, "mount base × latest slot");
    assert_eq!(speed.unwired, None);

    // Walking while mounted takes the walk field, which the mount does not touch.
    u.speed.walk_type = EWalkType::Walk;
    assert_eq!(u.effective_speed().cm_per_s, 225.0);

    // Freeze/stun (MAGIC_TYPE4 speed types 22/47, Task 28): the separate freeze slot holds it at 0.
    u.speed.freeze = Some(ro_game::buff::Frozen {
        until: std::time::Instant::now() + std::time::Duration::from_secs(3),
        magic: ro_content::MagicId(1),
    });
    assert_eq!(u.effective_speed().cm_per_s, 0.0);
    u.speed.freeze = None;

    // Sitting: no movement (K98 O-5).
    u.speed.slot = SpeedSlot::Neutral;
    u.speed.walk_type = EWalkType::SitDown;
    assert_eq!(u.effective_speed().cm_per_s, 0.0);

    u.speed.walk_type = EWalkType::Sprint;
    u.speed.unwired.insert(SpeedSource::Freeze);
    let speed = u.effective_speed();
    assert_eq!(speed.cm_per_s, 1000.0);
    assert_eq!(speed.unwired, Some(SpeedSource::Freeze));
    u.speed.unwired.remove(SpeedSource::Freeze);
    assert_eq!(u.effective_speed().unwired, None);
}

// --- Instance level ------------------------------------------------------------------------------

fn instance_config() -> InstanceConfig {
    InstanceConfig {
        tick_hz: NonZeroU32::new(30).unwrap(),
        inbound_capacity: NonZeroUsize::new(64).unwrap(),
        player_actor_ids: ActorIdRange {
            first: 9000,
            last: 9999,
        },
    }
}

/// The instance's dependencies; its periodic saves land in `persist` (no writer: the speed tests
/// do not read them).
fn instance_deps(
    clock: Arc<dyn Clock>,
    persist: PersistHandle,
    nav: Arc<dyn NavValidator>,
) -> InstanceDeps {
    let (closed, _) = mpsc::channel(1);
    InstanceDeps {
        config: instance_config(),
        clock,
        nav,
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
            speed_check: CFG,
            movement: ro_game::movement::MovementConfig::default(),
            wire: ro_protocol::wire_dump::WireDump::off(),
            transfers: std::sync::Arc::new(ro_game::world::NoTransfers),
            server_zone: ro_game::server_zone::ServerZone::default(),
            server: ro_game::server_number::ServerNumber::DEVELOPMENT,
        },
        persist,
        save_interval: Duration::from_secs(PersistConfig::default().save_interval_s.get()),
        rng: Box::new(<rand::rngs::StdRng as rand::SeedableRng>::seed_from_u64(25)),
        items: ro_game::instance::ItemDeps::new(ro_util::Gold(2_100_000_000)),
    }
}

/// A c2s 0x02 state with position and rotation; `client_s` is what the client claims as its
/// world time (both SmoothSync timestamps).
fn smoothsync(position: Vec3, client_s: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            // Position and rotation present (catalog 0x02 `sync_flags`).
            sync_flags: 0x01 | 0x02,
            owner_timestamp: client_s,
            world_time_seconds: client_s,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(0),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

/// A hand-ticked instance with an injected clock.
struct Hand {
    clock: Arc<ManualClock>,
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    metrics: PrometheusHandle,
    _recorder: PrometheusRecorder,
    /// The periodic saves, kept so the queue stays open.
    _saves: mpsc::Receiver<PersistJob>,
}

impl Hand {
    fn new() -> Self {
        Self::with_nav(Arc::new(AlwaysWalkable))
    }

    /// [`Hand::new`] over the navigation `nav`.
    fn with_nav(nav: Arc<dyn NavValidator>) -> Self {
        let clock = Arc::new(ManualClock::new(1_765_000_000_000));
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let (tx, rx) = mpsc::channel(64);
        let (instance, saves) = metrics::with_local_recorder(&recorder, || {
            let (persist, saves) = PersistHandle::unattached(NonZeroUsize::new(64).unwrap());
            let instance = Instance::new(
                InstanceId(1),
                InstanceDef {
                    name: "Dorion 1".to_owned(),
                    zone: ZoneId(common::DORION),
                    channel: 1,
                },
                instance_deps(clock.clone() as Arc<dyn Clock>, persist, nav),
                rx,
            );
            (instance, saves)
        });
        Self {
            clock,
            instance,
            tx,
            metrics,
            _recorder: recorder,
            _saves: saves,
        }
    }

    /// Places `player` in the instance now, as an entry does.
    fn add(&mut self, player: Player) -> ro_game::unit::PlayerId {
        let id = self
            .instance
            .add_player(player, AdmissionId::new(1))
            .unwrap();
        let p = self.instance.player(id).unwrap();
        assert_eq!(
            *p.speed_anchor(),
            AcceptedMove {
                position: p.unit().position,
                at: self.clock.now(),
            },
            "the anchor is seeded at the entry, from the start point"
        );
        assert_eq!(p.last_movement_state(), self.clock.now());
        id
    }

    fn send(&self, msg: TcpMessage) {
        self.tx
            .try_send(InstanceInput::Tcp {
                character: CHARACTER,
                // The admission `add` gives the player.
                admission: AdmissionId::new(1),
                msg,
            })
            .unwrap();
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
    }

    fn position(&self, id: ro_game::unit::PlayerId) -> Vec3 {
        self.instance.unit(UnitRef::Player(id)).unwrap().position
    }

    fn saved_position(&self, id: ro_game::unit::PlayerId) -> Vec3 {
        self.instance.player(id).unwrap().player.snapshot().position
    }

    /// The value of the counter `name` without labels; 0 before it is written.
    fn counter(&self, name: &str) -> f64 {
        let series = format!("{name} ");
        self.metrics
            .render()
            .lines()
            .find(|l| l.starts_with(&series))
            .and_then(|l| l.rsplit(' ').next())
            .map_or(0.0, |v| v.parse().unwrap())
    }

    fn violations(&self, kind: &str) -> f64 {
        let label = format!("kind=\"{kind}\"");
        self.metrics
            .render()
            .lines()
            .filter(|l| l.starts_with("ro_violations_total"))
            .find(|l| l.contains(&label))
            .and_then(|l| l.rsplit(' ').next())
            .map_or(0.0, |v| v.parse().unwrap())
    }
}

fn spawned() -> (Hand, ro_game::unit::PlayerId) {
    let mut hand = Hand::new();
    let player = common::player(&common::warrior_row(), 1);
    assert_eq!(
        player.unit.position, SPAWN,
        "vacuum guard: the stored position"
    );
    let id = hand.add(player);
    (hand, id)
}

/// A jump of 100 m one tick after the entry is refused: the position stays, a `SpeedExceeded`
/// violation is counted and logged in one line with the distance, the interval and the limit. A
/// client that keeps sending refused states within the period (one minute, G-P8-34) is counted, not
/// logged again.
#[test]
fn teleport_jump_is_rejected_and_logged() {
    let (mut hand, id) = spawned();
    hand.clock.advance(ONE_TICK);
    hand.send(smoothsync(east(10_000.0), 0.033));
    let logs = Captured::default();
    {
        let _guard = logs.install();
        hand.tick();
        hand.clock.advance(ONE_TICK);
        hand.send(smoothsync(east(10_001.0), 0.066));
        hand.tick();
    }
    assert_eq!(hand.position(id), SPAWN);
    assert_eq!(hand.violations("speed_exceeded"), 2.0);
    let text = logs.text();
    let warns: Vec<_> = text.lines().filter(|l| l.contains("WARN")).collect();
    assert_eq!(
        warns.len(),
        1,
        "one line for two refusals in a second: {text}"
    );
    let line = warns[0];
    assert!(line.contains("move refused"), "{line}");
    assert!(line.contains("kind=\"speed_exceeded\""), "{line}");
    assert!(line.contains("character_id=170647"), "{line}");
    assert!(line.contains("distance_cm=10000"), "{line}");
    assert!(line.contains("interval_ms=33"), "{line}");
    // The interval is shorter than the window: the window's allowance applies.
    assert!(line.contains("limit_cm=562.5"), "{line}");
    assert!(line.contains("speed_cm_per_s=450"), "{line}");

    // A second later the next refusal is counted, not logged: the period goes on.
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(10_002.0), 1.066));
    let later = Captured::default();
    {
        let _guard = later.install();
        hand.tick();
    }
    assert_eq!(hand.violations("speed_exceeded"), 3.0);
    let text = later.text();
    assert_eq!(
        text.lines()
            .filter(|l| l.contains("move refused") || l.contains("violations repeated"))
            .count(),
        0,
        "{text}"
    );
}

/// R-ARCH-6: only the server clock measures the interval. A client that claims an hour passed
/// still gets one second's allowance; a client that claims no time passed gets the full second.
#[test]
fn client_timestamps_are_ignored() {
    let (mut hand, id) = spawned();
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(1000.0), 3600.0));
    hand.tick();
    assert_eq!(
        hand.position(id),
        SPAWN,
        "an hour of client time buys nothing"
    );
    assert_eq!(hand.violations("speed_exceeded"), 1.0);

    hand.send(smoothsync(east(562.5), 0.0));
    hand.tick();
    assert_eq!(
        hand.position(id),
        east(562.5),
        "no client time passed, one server second did"
    );
}

/// A refused move leaves the position a save writes unchanged.
#[test]
fn rejected_move_does_not_change_the_saved_position() {
    let (mut hand, id) = spawned();
    assert_eq!(hand.saved_position(id), SPAWN);
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(300.0), 1.0));
    hand.tick();
    assert_eq!(
        hand.saved_position(id),
        east(300.0),
        "an accepted move is saved"
    );

    hand.clock.advance(ONE_TICK);
    hand.send(smoothsync(east(5000.0), 1.033));
    hand.tick();
    assert_eq!(hand.violations("speed_exceeded"), 1.0);
    assert_eq!(hand.saved_position(id), east(300.0));
}

/// States that arrive bunched (network jitter) are judged over the window, not per tick: after
/// half a second of silence, two states 33 ms apart that cover 0.75 s of running pass; the first
/// state once the window has run out starts the next window, without a second allowance.
#[test]
fn jitter_within_the_window_is_accepted() {
    let (mut hand, id) = spawned();
    let start = hand.clock.now();
    hand.clock.advance(Duration::from_millis(500));
    hand.send(smoothsync(east(225.0), 0.5));
    hand.tick();
    hand.clock.advance(ONE_TICK);
    // 337.5 cm is 0.75 s at 450 cm/s, delivered 0.533 s after the entry.
    hand.send(smoothsync(east(337.5), 0.75));
    hand.tick();
    assert_eq!(hand.position(id), east(337.5));
    assert_eq!(hand.violations("speed_exceeded"), 0.0);
    assert_eq!(
        hand.instance.player(id).unwrap().speed_anchor().at,
        start,
        "inside the window the anchor stays"
    );

    hand.clock.advance(Duration::from_millis(467));
    hand.send(smoothsync(east(450.0), 1.0));
    hand.tick();
    assert_eq!(hand.position(id), east(450.0));
    let anchor = *hand.instance.player(id).unwrap().speed_anchor();
    assert_eq!(
        anchor,
        AcceptedMove {
            position: east(450.0),
            at: hand.clock.now(),
        },
        "the first state after the window starts the next one"
    );

    // The next window measures from there, but the move history still holds the start point
    // (G-P2-11 b, Task 22): one tick later the window restart brings no second allowance. From the
    // anchor 562.5 cm farther would pass; from the start point only 562.5 × (1.033 s + 0.3 s
    // arrival slack) = 749.8 cm do.
    hand.clock.advance(ONE_TICK);
    hand.send(smoothsync(east(450.0 + 562.5), 1.033));
    hand.tick();
    assert_eq!(hand.position(id), east(450.0));
    assert_eq!(hand.violations("speed_exceeded"), 1.0);
    hand.send(smoothsync(east(581.0), 1.033));
    hand.tick();
    assert_eq!(hand.position(id), east(581.0));
}

/// K94 P7: the first state after the entry is measured from the start point, at the entry time.
#[test]
fn first_move_after_join_is_measured_from_the_spawn_point() {
    let (mut hand, id) = spawned();
    // One second after the entry: 562.5 cm from the start point pass, 563 do not.
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(563.0), 1.0));
    hand.tick();
    assert_eq!(hand.position(id), SPAWN);
    assert_eq!(hand.violations("speed_exceeded"), 1.0);
    hand.send(smoothsync(east(562.5), 1.0));
    hand.tick();
    assert_eq!(hand.position(id), east(562.5));

    // A second entry of the same character elsewhere: its first state is measured from where it
    // entered, not from the earlier player's last position.
    let (mut other, other_id) = spawned();
    other.clock.advance(ONE_TICK);
    other.send(smoothsync(east(1125.0), 0.033));
    other.tick();
    assert_eq!(other.position(other_id), SPAWN);
    assert_eq!(other.violations("speed_exceeded"), 1.0);
}

/// K108: SmoothSync sends nothing while the pawn stands still, so after more than a window of
/// silence only the last window counts: a minute of idling buys no 337 m jump.
#[test]
fn idling_earns_no_extra_distance() {
    let (mut hand, id) = spawned();
    hand.clock.advance(Duration::from_secs(60));
    hand.send(smoothsync(east(1000.0), 60.0));
    hand.tick();
    assert_eq!(
        hand.position(id),
        SPAWN,
        "60 s idle, then 10 m in one state"
    );
    assert_eq!(hand.violations("speed_exceeded"), 1.0);

    hand.send(smoothsync(east(500.0), 60.0));
    hand.tick();
    assert_eq!(
        hand.position(id),
        east(500.0),
        "within one window's 562.5 cm"
    );
    assert_eq!(
        *hand.instance.player(id).unwrap().speed_anchor(),
        AcceptedMove {
            position: east(500.0),
            at: hand.clock.now(),
        },
        "the accepted state after the idle window starts the next window"
    );

    // Idling again after that move: the same rule.
    hand.clock.advance(Duration::from_secs(30));
    hand.send(smoothsync(east(500.0 + 563.0), 90.0));
    hand.tick();
    assert_eq!(hand.position(id), east(500.0));
    assert_eq!(hand.violations("speed_exceeded"), 2.0);

    // A state that only turns the pawn after a silence does not unlock the idle time either.
    hand.clock.advance(Duration::from_secs(30));
    let TcpMessage::PositionSmoothsyncState(mut turn) = smoothsync(Vec3::ZERO, 120.0) else {
        unreachable!()
    };
    let state = &mut turn.smooth_sync_state;
    state.sync_flags = 0x02;
    (state.position_x, state.position_y, state.position_z) = (None, None, None);
    hand.send(TcpMessage::PositionSmoothsyncState(turn));
    hand.tick();
    hand.clock.advance(ONE_TICK);
    hand.send(smoothsync(east(500.0 + 1000.0), 120.033));
    hand.tick();
    assert_eq!(hand.position(id), east(500.0));
    assert_eq!(hand.violations("speed_exceeded"), 3.0);
}

/// K108: a refused client that keeps sending states keeps the interval from the anchor and catches
/// up once its distance fits; the same client silent for longer than a window does not.
#[test]
fn a_refused_client_that_keeps_sending_catches_up() {
    // 10 m from the start point, sent every half second from 0.5 s on: refused while the
    // allowance (562.5 cm per second since the entry, at least one window) is short of it.
    let (mut hand, id) = spawned();
    for (step, refused_so_far) in [(1_u32, 1.0), (2, 2.0), (3, 3.0)] {
        hand.clock.advance(Duration::from_millis(500));
        hand.send(smoothsync(east(1000.0), f64::from(step) * 0.5));
        hand.tick();
        assert_eq!(hand.position(id), SPAWN, "step {step}");
        assert_eq!(hand.violations("speed_exceeded"), refused_so_far);
    }
    // 2 s after the entry: 1125 cm allowed.
    hand.clock.advance(Duration::from_millis(500));
    hand.send(smoothsync(east(1000.0), 2.0));
    hand.tick();
    assert_eq!(hand.position(id), east(1000.0), "caught up");
    assert_eq!(hand.violations("speed_exceeded"), 3.0);

    // The same refusal, then 1.5 s of silence: only the last window counts.
    let (mut quiet, quiet_id) = spawned();
    quiet.clock.advance(Duration::from_millis(500));
    quiet.send(smoothsync(east(1000.0), 0.5));
    quiet.tick();
    quiet.clock.advance(Duration::from_millis(1500));
    quiet.send(smoothsync(east(1000.0), 2.0));
    quiet.tick();
    assert_eq!(quiet.position(quiet_id), SPAWN);
    assert_eq!(quiet.violations("speed_exceeded"), 2.0);
}

/// A state with a rotation and no position only turns the unit: queued in the same tick after an
/// accepted move, it keeps the moved position (and the anchor the move started).
#[test]
fn a_rotation_only_state_after_a_move_keeps_the_moved_position() {
    let (mut hand, id) = spawned();
    hand.clock.advance(ONE_SECOND);
    hand.send(smoothsync(east(300.0), 1.0));
    // A later client time than the move's: a state that is not newer is refused whole (Task 21).
    let TcpMessage::PositionSmoothsyncState(mut turn) = smoothsync(Vec3::ZERO, 1.016) else {
        unreachable!()
    };
    let state = &mut turn.smooth_sync_state;
    // Rotation only (catalog 0x02 `sync_flags` 0x02); yaw byte 128 is half a turn.
    state.sync_flags = 0x02;
    (state.position_x, state.position_y, state.position_z) = (None, None, None);
    state.yaw_byte = Some(128);
    hand.send(TcpMessage::PositionSmoothsyncState(turn));
    hand.tick();
    let unit = hand.instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, east(300.0));
    assert_eq!(unit.yaw_deg, 180.0);
    assert_eq!(hand.saved_position(id), east(300.0));
    assert_eq!(
        hand.instance.player(id).unwrap().speed_anchor().position,
        east(300.0)
    );

    // A position without a rotation keeps the yaw.
    let TcpMessage::PositionSmoothsyncState(mut step) = smoothsync(east(400.0), 1.033) else {
        unreachable!()
    };
    step.smooth_sync_state.sync_flags = 0x01;
    step.smooth_sync_state.yaw_byte = None;
    hand.clock.advance(ONE_TICK);
    hand.send(TcpMessage::PositionSmoothsyncState(step));
    hand.tick();
    let unit = hand.instance.unit(UnitRef::Player(id)).unwrap();
    assert_eq!(unit.position, east(400.0));
    assert_eq!(unit.yaw_deg, 180.0);
}

/// K94 P7 on the production entry path: a zone TCP login admitted by World enters through
/// `Effect::Admit`, whose tick time seeds the anchor at the stored start point; a jump on the
/// next tick is refused.
#[tokio::test]
async fn the_admitted_entry_seeds_the_anchor_at_the_start_point() {
    let mut zone = zone_join::zone_with_player(zone_setup(), 9000, 1_765_000_000_000).await;
    let entered = zone.clock.now();
    let id = zone.instance.player_id(zone.character).unwrap();
    let player = zone.instance.player(id).unwrap();
    assert_eq!(
        player.unit().position,
        SPAWN,
        "vacuum guard: the stored start point"
    );
    assert_eq!(
        *player.speed_anchor(),
        AcceptedMove {
            position: SPAWN,
            at: entered,
        }
    );
    assert_eq!(player.last_movement_state(), entered);

    zone.clock.advance(ONE_TICK);
    zone.inbound
        .try_send(InstanceInput::Tcp {
            character: zone.character,
            admission: zone.admission,
            msg: smoothsync(east(1000.0), 0.033),
        })
        .unwrap();
    zone.instance.tick(zone.clock.now());
    assert_eq!(
        zone.instance.unit(UnitRef::Player(id)).unwrap().position,
        SPAWN
    );
    zone.inbound
        .try_send(InstanceInput::Tcp {
            character: zone.character,
            admission: zone.admission,
            msg: smoothsync(east(562.5), 0.033),
        })
        .unwrap();
    zone.instance.tick(zone.clock.now());
    assert_eq!(
        zone.instance.unit(UnitRef::Player(id)).unwrap().position,
        east(562.5)
    );
}

fn zone_setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        // The level's placed actors are not part of the speed check (Task 35's level_actors.rs).
        level_actors: Vec::new(),
        npc_actor_ids: ActorIdRange {
            first: 257,
            last: 999,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::new(),
    }
}

// --- Log capture ---------------------------------------------------------------------------------

/// A `tracing` writer that keeps every line.
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
    /// Installs a thread-local subscriber writing here (the tick runs on this thread).
    fn install(&self) -> tracing::subscriber::DefaultGuard {
        let writer = self.clone();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(move || writer.clone())
            .finish();
        tracing::subscriber::set_default(subscriber)
    }

    fn text(&self) -> String {
        String::from_utf8(self.0.lock().unwrap().clone()).unwrap()
    }
}

impl io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

/// Phase 8 Task 18: players are only observed. A move to a position the navigation refuses is
/// accepted whatever it is, counted in `ro_moves_off_navmesh_total` and noted in one `info` line for
/// the period (G-P8-34's minute); it is no violation, so no rule sees it.
#[test]
fn a_move_off_the_navmesh_is_counted_and_never_refused() {
    struct Wall;
    impl NavValidator for Wall {
        fn is_walkable(&self, _pos: Vec3) -> bool {
            false
        }
        fn line_of_sight(&self, _a: Vec3, _b: Vec3) -> bool {
            false
        }
    }
    let moves = |hand: &mut Hand| {
        hand.clock.advance(ONE_SECOND);
        hand.send(smoothsync(east(100.0), 1.0));
        hand.tick();
        hand.clock.advance(ONE_TICK);
        hand.send(smoothsync(east(110.0), 1.033));
        hand.tick();
    };

    // Vacuum guard: over the same moves a level that accepts every position counts nothing.
    let (mut plain, plain_id) = spawned();
    moves(&mut plain);
    assert_eq!(plain.position(plain_id), east(110.0));
    assert_eq!(plain.counter("ro_moves_off_navmesh_total"), 0.0);

    let mut hand = Hand::with_nav(Arc::new(Wall));
    let id = hand.add(common::player(&common::warrior_row(), 1));
    let logs = Captured::default();
    {
        let _guard = logs.install();
        moves(&mut hand);
    }
    assert_eq!(hand.position(id), east(110.0), "never refused");
    assert_eq!(hand.violations("invalid_position"), 0.0);
    assert_eq!(hand.counter("ro_moves_off_navmesh_total"), 2.0);
    let text = logs.text();
    let lines: Vec<_> = text
        .lines()
        .filter(|l| l.contains("move off the navmesh"))
        .collect();
    assert_eq!(lines.len(), 1, "one line for the period: {text}");
    assert!(lines[0].contains("INFO"), "{}", lines[0]);
    assert!(lines[0].contains("character_id=170647"), "{}", lines[0]);
    assert!(lines[0].contains("x=-103510"), "{}", lines[0]);
}
