//! The movement broadcast s2c 0x02/0x02 (Phase 2 Task 21): every accepted SmoothSync state of a
//! player reaches the players that see it, written from the server's state, never to the mover, never
//! for a refused move, with owner timestamps that only increase per mover. Driven through the
//! instance's tick with players of the zone TCP login (`common/zone_join.rs`); interest management
//! is set up from the `[interest]` tunables and the relevancy facts. The byte comparison with the
//! capture is `broadcast_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_game::instance::{ActorIdRange, InstanceInput, OpenBudget};
use ro_game::interest::InterestConfig;
use ro_game::movement::broadcast::{
    SyncParts, velocity_bytes, velocity_of, yaw_byte, yaw_from_byte,
};
use ro_game::player::AbnormalType;
use ro_game::unit::PlayerId;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::enums::EMovementMode;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    PositionSmoothsyncBroadcast, PositionSmoothsyncBroadcastSmoothSyncState,
    PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState,
};
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use ro_util::{Clock, ZoneId};
use std::time::Duration;
use zone_join::{Login, TcpClient, Zone};

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
const EVERY: usize = 6;
/// Where the first login (the observer) stands.
const AT: Vec3 = Vec3::new(-103_610.0, -2891.0, -56.0);
/// Where the mover enters: 10 m from the observer.
const MOVER_AT: Vec3 = Vec3::new(-102_610.0, -2891.0, -56.0);
/// The time between two states of the mover (about the client's 5.7 Hz).
const STEP: Duration = Duration::from_millis(175);

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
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

fn tuning() -> InterestTuning {
    InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: u16::try_from(EVERY).unwrap(),
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms: 0,
        join_classes: Vec::new(),
    }
}

/// A ready, normal viewer (its UDP join and spawn protection are not part of these tests).
fn observer(z: &mut Zone, id: PlayerId) {
    z.instance.set_view_ready(id);
    z.instance.player_mut(id).unwrap().abnormal_type = AbnormalType::Normal;
}

struct World {
    z: Zone,
    mover: Login,
    mover_id: PlayerId,
    far: Login,
    /// The instance's violation counters (a local recorder).
    metrics: PrometheusHandle,
}

/// The observer (first login), the mover 10 m away and a player 300 m away; everybody sees whom it
/// is in range of.
async fn world() -> World {
    let recorder = PrometheusBuilder::new().build_recorder();
    let metrics = recorder.handle();
    let mut z =
        zone_join::zone_with_player_recorded(setup(), FIRST_ACTOR_ID, START_MS, &recorder).await;
    z.instance
        .set_interest(tuning().setup(std::iter::empty()).unwrap())
        .unwrap();
    let a = z.instance.player_id(z.character).unwrap();
    observer(&mut z, a);
    let mover = z.login("Mert", MOVER_AT).await;
    let mover_id = z.instance.player_id(mover.character).unwrap();
    observer(&mut z, mover_id);
    let far = z.login("Uzak", AT + Vec3::X * 30_000.0).await;
    let far_id = z.instance.player_id(far.character).unwrap();
    observer(&mut z, far_id);
    for _ in 0..EVERY {
        z.instance.tick(z.clock.now());
    }
    let mut w = World {
        z,
        mover,
        mover_id,
        far,
        metrics,
    };
    drain(&mut w.z.tcp).await;
    drain(&mut w.mover.tcp).await;
    drain(&mut w.far.tcp).await;
    w
}

/// A client SmoothSync state with the given parts (sync flags as the client sets them).
#[derive(Clone, Copy, Default)]
struct State {
    position: Option<Vec3>,
    yaw: Option<u8>,
    velocity: Option<[u8; 3]>,
    mode: Option<EMovementMode>,
    angular: Option<[f32; 3]>,
    scale_bit: bool,
    rest: u8,
    owner_timestamp: f64,
    world_time: f64,
}

fn flag(fact: i64) -> u8 {
    u8::try_from(fact).unwrap()
}

impl State {
    fn moving(position: Vec3, owner_timestamp: f64) -> Self {
        Self {
            position: Some(position),
            yaw: Some(64),
            velocity: Some([140, 128, 128]),
            mode: Some(EMovementMode::MoveWalking),
            owner_timestamp,
            world_time: owner_timestamp - 0.5,
            ..Self::default()
        }
    }

    fn message(self) -> TcpMessage {
        let mut flags = self.rest;
        let mut set = |on: bool, fact: i64| {
            if on {
                flags |= flag(fact);
            }
        };
        set(self.position.is_some(), facts::TCP_SMOOTHSYNC_FLAG_POSITION);
        set(self.yaw.is_some(), facts::TCP_SMOOTHSYNC_FLAG_ROTATION);
        set(self.velocity.is_some(), facts::TCP_SMOOTHSYNC_FLAG_VELOCITY);
        set(
            self.mode.is_some(),
            facts::TCP_SMOOTHSYNC_FLAG_MOVEMENT_MODE,
        );
        if self.angular.is_some() {
            flags |= 0x10;
        }
        if self.scale_bit {
            flags |= 0x04;
        }
        TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
            smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
                sync_flags: flags,
                owner_timestamp: self.owner_timestamp,
                world_time_seconds: self.world_time,
                movement_mode: self.mode,
                position_x: self.position.map(|p| p.x),
                position_y: self.position.map(|p| p.y),
                position_z: self.position.map(|p| p.z),
                yaw_byte: self.yaw,
                velocity_x_byte: self.velocity.map(|v| v[0]),
                velocity_y_byte: self.velocity.map(|v| v[1]),
                velocity_z_byte: self.velocity.map(|v| v[2]),
                angular_velocity_x: self.angular.map(|a| a[0]),
                angular_velocity_y: self.angular.map(|a| a[1]),
                angular_velocity_z: self.angular.map(|a| a[2]),
            },
        })
    }
}

impl World {
    /// The `unexpected_message` violations counted so far.
    fn unexpected(&self) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains("kind=\"unexpected_message\"")
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    /// Queues the mover's states as one tick's TCP input and runs the tick, `STEP` later.
    fn send(&mut self, states: &[State]) {
        self.z.clock.advance(STEP);
        for state in states {
            self.z
                .inbound
                .try_send(InstanceInput::Tcp {
                    character: self.mover.character,
                    admission: self.mover.admission,
                    msg: state.message(),
                })
                .unwrap();
        }
        self.z.instance.tick(self.z.clock.now());
    }

    fn mover_actor(&self) -> u64 {
        self.z
            .instance
            .player(self.mover_id)
            .unwrap()
            .player
            .actor_id
            .get()
    }

    /// The broadcast the observer should get for a state the server accepted as is.
    fn expected(&self, state: &State) -> TcpMessage {
        let mut flags = state.rest;
        let mut set = |on: bool, fact: i64| {
            if on {
                flags |= flag(fact);
            }
        };
        set(
            state.position.is_some(),
            facts::TCP_SMOOTHSYNC_FLAG_POSITION,
        );
        set(state.yaw.is_some(), facts::TCP_SMOOTHSYNC_FLAG_ROTATION);
        set(
            state.velocity.is_some(),
            facts::TCP_SMOOTHSYNC_FLAG_VELOCITY,
        );
        set(
            state.mode.is_some(),
            facts::TCP_SMOOTHSYNC_FLAG_MOVEMENT_MODE,
        );
        TcpMessage::PositionSmoothsyncBroadcast(PositionSmoothsyncBroadcast {
            actor_kind: 0,
            actor_id: self.mover_actor(),
            smooth_sync_state: PositionSmoothsyncBroadcastSmoothSyncState {
                sync_flags: flags,
                owner_timestamp: state.owner_timestamp,
                world_time_seconds: state.world_time,
                movement_mode: state.mode,
                position_x: state.position.map(|p| p.x),
                position_y: state.position.map(|p| p.y),
                position_z: state.position.map(|p| p.z),
                yaw_byte: state.yaw,
                velocity_x_byte: state.velocity.map(|v| v[0]),
                velocity_y_byte: state.velocity.map(|v| v[1]),
                velocity_z_byte: state.velocity.map(|v| v[2]),
                angular_velocity_x: None,
                angular_velocity_y: None,
                angular_velocity_z: None,
            },
        })
    }
}

async fn drain(tcp: &mut TcpClient) -> Vec<TcpMessage> {
    tcp.drain().await
}

fn broadcasts(msgs: &[TcpMessage]) -> Vec<&PositionSmoothsyncBroadcast> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::PositionSmoothsyncBroadcast(b) => Some(b),
            _ => None,
        })
        .collect()
}

// covers: tcp:0x02:position_smoothsync_broadcast
#[tokio::test]
async fn accepted_move_reaches_observers() {
    let mut w = world().await;
    let state = State::moving(MOVER_AT + Vec3::X * 50.0, 100.0);
    w.send(&[state]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&state)]);
    assert!(drain(&mut w.mover.tcp).await.is_empty(), "no self-echo");
}

#[tokio::test]
async fn non_observers_receive_nothing() {
    let mut w = world().await;
    for i in 1..=3 {
        let step = f32::from(u8::try_from(i).unwrap()) * 50.0;
        w.send(&[State::moving(MOVER_AT + Vec3::X * step, f64::from(i))]);
    }
    assert_eq!(
        broadcasts(&drain(&mut w.z.tcp).await).len(),
        3,
        "the observer"
    );
    assert!(drain(&mut w.far.tcp).await.is_empty(), "300 m away");
    assert!(drain(&mut w.mover.tcp).await.is_empty(), "the mover itself");
}

#[tokio::test]
async fn refused_move_is_not_broadcast() {
    let mut w = world().await;
    // 100 m in one state step: far beyond the effective speed.
    w.send(&[State::moving(MOVER_AT + Vec3::X * 10_000.0, 100.0)]);
    assert!(drain(&mut w.z.tcp).await.is_empty());
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.position, MOVER_AT, "refused");
}

#[tokio::test]
async fn turn_only_state_is_broadcast_as_turn() {
    let mut w = world().await;
    let turn = State {
        yaw: Some(200),
        owner_timestamp: 50.0,
        world_time: 49.0,
        ..State::default()
    };
    w.send(&[turn]);
    let got = drain(&mut w.z.tcp).await;
    assert_eq!(got, [w.expected(&turn)]);
    let b = broadcasts(&got)[0];
    assert_eq!(b.smooth_sync_state.sync_flags, 0x02, "rotation only");
    assert_eq!(b.smooth_sync_state.position_x, None);
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.yaw_deg, yaw_from_byte(200));
}

/// R-ARCH-6 / R-PROTO-9: the broadcast is written from the accepted state the server keeps, never
/// forwarded: the client's angular velocity and scale bit are not written, so the blob differs from
/// the client's while position, yaw, velocity, mode and timestamps are the accepted ones; a later
/// state without velocity announces none, though the unit keeps the last.
#[tokio::test]
async fn broadcast_uses_server_state_not_client_blob() {
    let mut w = world().await;
    let mut state = State::moving(MOVER_AT + Vec3::Y * 60.0, 10.0);
    state.angular = Some([1.0, 2.0, 3.0]);
    state.scale_bit = true;
    w.send(&[state]);
    let got = drain(&mut w.z.tcp).await;
    let mut plain = state;
    plain.angular = None;
    plain.scale_bit = false;
    assert_eq!(got, [w.expected(&plain)]);
    let mut client = Vec::new();
    state.message().encode(&mut client).unwrap();
    let mut ours = Vec::new();
    got[0].encode(&mut ours).unwrap();
    assert_ne!(client[1..], ours[1..], "not the client's blob");

    let without_velocity = State {
        velocity: None,
        ..State::moving(MOVER_AT + Vec3::Y * 120.0, 11.0)
    };
    w.send(&[without_velocity]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&without_velocity)]);
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.motion.velocity, velocity_of_bytes([140, 128, 128]));
}

fn velocity_of_bytes(bytes: [u8; 3]) -> Option<Vec3> {
    velocity_of(&velocity_state([
        Some(bytes[0]),
        Some(bytes[1]),
        Some(bytes[2]),
    ]))
}

/// A state that carries only the velocity bytes `bytes`.
fn velocity_state(bytes: [Option<u8>; 3]) -> PositionSmoothsyncStateSmoothSyncState {
    PositionSmoothsyncStateSmoothSyncState {
        sync_flags: 0x08,
        owner_timestamp: 0.0,
        world_time_seconds: 0.0,
        movement_mode: None,
        position_x: None,
        position_y: None,
        position_z: None,
        yaw_byte: None,
        velocity_x_byte: bytes[0],
        velocity_y_byte: bytes[1],
        velocity_z_byte: bytes[2],
        angular_velocity_x: None,
        angular_velocity_y: None,
        angular_velocity_z: None,
    }
}

/// G-Q-70 (Task 21 review M-3): the velocity is a part of a state only with all three bytes, the
/// same rule `velocity_of` reads it by, so a broadcast never announces a velocity the unit lacks.
#[test]
fn the_velocity_is_a_part_only_with_all_three_bytes() {
    let whole = velocity_state([Some(140), Some(128), Some(128)]);
    assert!(SyncParts::of(&whole).velocity, "vacuum guard");
    assert!(velocity_of(&whole).is_some());
    for bytes in [
        [Some(140), None, None],
        [Some(140), Some(128), None],
        [None, Some(128), Some(128)],
    ] {
        let state = velocity_state(bytes);
        assert!(!SyncParts::of(&state).velocity, "{bytes:?}");
        assert_eq!(velocity_of(&state), None, "{bytes:?}");
    }
}

/// Plan addition T21-2: one broadcast per accepted state, no throttle, in order, each with its own
/// state's values, two states of one tick included.
#[tokio::test]
async fn every_accepted_state_is_broadcast_once() {
    let mut w = world().await;
    let mut sent = Vec::new();
    for i in 1..=5u8 {
        let state = State::moving(MOVER_AT + Vec3::X * f32::from(i) * 50.0, f64::from(i));
        w.send(&[state]);
        sent.push(state);
    }
    let a = State::moving(MOVER_AT + Vec3::X * 300.0, 6.0);
    let b = State::moving(MOVER_AT + Vec3::X * 330.0, 6.1);
    w.send(&[a, b]);
    sent.extend([a, b]);
    let expected: Vec<TcpMessage> = sent.iter().map(|s| w.expected(s)).collect();
    assert_eq!(drain(&mut w.z.tcp).await, expected);
}

/// Plan addition T21-2: the owner timestamps an observer gets of one mover only increase; a state
/// that is not newer is refused whole (controller ruling on Task 21 concern 1): neither its move
/// nor its broadcast happens.
#[tokio::test]
async fn owner_timestamps_are_monotonic_per_sender() {
    let mut w = world().await;
    let first = State::moving(MOVER_AT + Vec3::X * 50.0, 10.0);
    let older = State::moving(MOVER_AT + Vec3::X * 100.0, 9.0);
    let same = State::moving(MOVER_AT + Vec3::X * 150.0, 10.0);
    let newer = State::moving(MOVER_AT + Vec3::X * 200.0, 11.0);
    for state in [first, older, same, newer] {
        w.send(&[state]);
    }
    let got = drain(&mut w.z.tcp).await;
    assert_eq!(got, [w.expected(&first), w.expected(&newer)]);
    let stamps: Vec<f64> = broadcasts(&got)
        .iter()
        .map(|b| b.smooth_sync_state.owner_timestamp)
        .collect();
    assert!(stamps.windows(2).all(|p| p[0] < p[1]), "{stamps:?}");
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.position, MOVER_AT + Vec3::X * 200.0);
    assert_eq!(w.unexpected(), 2.0, "the older and the equal state");
}

/// Controller ruling on Task 21 concern 1: a stale state (owner timestamp not newer than the last
/// accepted one, also within one tick) moves nothing, turns nothing, is not broadcast and counts one
/// Low `UnexpectedMessage`; the server and the observers keep agreeing.
#[tokio::test]
async fn a_stale_timestamp_state_moves_nothing_and_is_not_broadcast() {
    let mut w = world().await;
    let first = State::moving(MOVER_AT + Vec3::X * 50.0, 10.0);
    w.send(&[first]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&first)]);
    let stale = State {
        yaw: Some(200),
        ..State::moving(MOVER_AT + Vec3::X * 100.0, 10.0)
    };
    let stale_turn = State {
        yaw: Some(10),
        owner_timestamp: 9.0,
        world_time: 8.5,
        ..State::default()
    };
    w.send(&[stale]);
    w.send(&[stale_turn]);
    assert!(drain(&mut w.z.tcp).await.is_empty(), "not broadcast");
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.position, MOVER_AT + Vec3::X * 50.0, "not moved");
    assert_eq!(unit.yaw_deg, yaw_from_byte(64), "not turned");
    assert_eq!(unit.motion.owner_timestamp, Some(10.0));
    assert_eq!(w.unexpected(), 2.0);

    // Within one tick: the second state is judged against the first, not yet applied.
    let a = State::moving(MOVER_AT + Vec3::X * 100.0, 20.0);
    let b = State::moving(MOVER_AT + Vec3::X * 120.0, 19.0);
    w.send(&[a, b]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&a)]);
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.position, MOVER_AT + Vec3::X * 100.0);
    assert_eq!(w.unexpected(), 3.0);
}

/// Controller ruling on Task 21 concern 1: after one huge owner timestamp every later normal state
/// is refused (the client freezes only itself, consistently for everybody) until a server-side
/// position set starts a new baseline. Every server-side position set resets it: its `Placement`
/// anchor calls `Unit::reset_motion` (`Instance::speed_anchor`, G-Q-70 M-5); the test calls the
/// hook itself to stay on Task 21's part.
#[tokio::test]
async fn a_huge_timestamp_freezes_the_mover_until_a_server_position_set() {
    let mut w = world().await;
    let huge = State::moving(MOVER_AT + Vec3::X * 50.0, 1.0e12);
    w.send(&[huge]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&huge)]);
    let normal = State::moving(MOVER_AT + Vec3::X * 100.0, 11.0);
    w.send(&[normal]);
    assert!(drain(&mut w.z.tcp).await.is_empty());
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(
        unit.position,
        MOVER_AT + Vec3::X * 50.0,
        "frozen for everybody"
    );
    assert_eq!(w.unexpected(), 1.0);

    w.z.instance
        .player_mut(w.mover_id)
        .unwrap()
        .unit
        .reset_motion();
    let again = State::moving(MOVER_AT + Vec3::X * 100.0, 12.0);
    w.send(&[again]);
    assert_eq!(drain(&mut w.z.tcp).await, [w.expected(&again)]);
    let unit = &w.z.instance.player(w.mover_id).unwrap().player.unit;
    assert_eq!(unit.position, MOVER_AT + Vec3::X * 100.0);
    assert_eq!(w.unexpected(), 1.0);
}

/// R-PROTO-8: the broadcast round-trips and every truncation is refused; the velocity and yaw bytes
/// of the server state are the bytes the client sent, for every byte value.
#[tokio::test]
async fn broadcast_roundtrips_and_quantization_is_exact() {
    let mut w = world().await;
    w.send(&[State::moving(MOVER_AT + Vec3::Z * 10.0, 1.0)]);
    let got = drain(&mut w.z.tcp).await;
    let mut bytes = Vec::new();
    got[0].encode(&mut bytes).unwrap();
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), got[0]);
    for cut in 2..bytes.len() {
        assert!(decode_tcp(Dir::S2C, &bytes[..cut]).is_err(), "cut at {cut}");
    }
    let mut trailing = bytes;
    trailing.push(0);
    assert!(decode_tcp(Dir::S2C, &trailing).is_err());
    for byte in 1..=u8::MAX {
        let v = velocity_of_bytes([byte, byte, byte]).unwrap();
        assert_eq!(
            velocity_bytes(v),
            [byte, byte, byte],
            "velocity byte {byte}"
        );
    }
    for byte in 0..=u8::MAX {
        assert_eq!(yaw_byte(yaw_from_byte(byte)), byte, "yaw byte {byte}");
    }
    assert_eq!(yaw_byte(-1.40625), 255, "wrapped");
    assert_eq!(
        velocity_bytes(Vec3::splat(1.0e9)),
        [255, 255, 255],
        "clamped"
    );
}
