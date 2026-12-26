//! TCP frames carry the admission of the connection that read them (plan Phase 2 Task 40,
//! G-P2-23): a frame a replaced connection read just before its close may reach the instance after
//! the newer join of the same character. The instance drops it, counts it
//! (`ro_tcp_stale_frames_total`) and logs it at `debug`, as it ignores a `PlayerLeave` of an older
//! admission; a frame of the current connection is applied.
//!
//! The player is added by test support with admission 2 (the newer connection); admission 1 stands
//! for the replaced one.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use ro_game::instance::{
    ActorIdRange, Instance, InstanceConfig, InstanceDef, InstanceDeps, InstanceId, InstanceInput,
    WorldNotifier,
};
use ro_game::movement::SpeedCheckConfig;
use ro_game::nav::AlwaysWalkable;
use ro_game::persist::PersistHandle;
use ro_game::player::tcp_out::{ServerEvents, SocialPorts};
use ro_game::unit::{AsUnit, PlayerId};
use ro_game::world::AdmissionId;
use ro_game::zone::TcpSessionDeps;
use ro_protocol::TcpMessage;
use ro_protocol::tcp::{
    ActorSelfCompactRequest, PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState,
};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::num::{NonZeroU32, NonZeroUsize};
use std::sync::Arc;
use std::time::Duration;
use tokio::sync::mpsc;

const CHARACTER: CharacterId = CharacterId(40);
const START: Vec3 = Vec3::new(100.0, 200.0, 300.0);

fn replaced() -> AdmissionId {
    AdmissionId::new(1)
}

fn current() -> AdmissionId {
    AdmissionId::new(2)
}

struct Harness {
    instance: Instance,
    tx: mpsc::Sender<InstanceInput>,
    clock: Arc<ManualClock>,
    id: PlayerId,
    metrics: PrometheusHandle,
    _recorder: PrometheusRecorder,
}

impl Harness {
    fn new() -> Self {
        let clock = Arc::new(ManualClock::new(1_765_000_000_000));
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let (tx, rx) = mpsc::channel(16);
        let mut instance = metrics::with_local_recorder(&recorder, || {
            let (closed, _) = mpsc::channel(1);
            let deps = InstanceDeps {
                config: InstanceConfig {
                    tick_hz: NonZeroU32::new(30).unwrap(),
                    inbound_capacity: NonZeroUsize::new(16).unwrap(),
                    player_actor_ids: ActorIdRange {
                        first: 9000,
                        last: 9999,
                    },
                },
                clock: clock.clone() as Arc<dyn Clock>,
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
            };
            let def = InstanceDef {
                name: "admission".to_owned(),
                zone: ZoneId(common::DORION),
                channel: 1,
            };
            Instance::new(InstanceId(40), def, deps, rx)
        });
        let mut player = common::player(&common::warrior_row(), 1);
        player.character = CHARACTER;
        player.unit.position = START;
        let id = instance.add_player(player, current()).unwrap();
        // A second later: a short move is within the speed check (K91 (6)).
        clock.advance(Duration::from_secs(1));
        Self {
            instance,
            tx,
            clock,
            id,
            metrics,
            _recorder: recorder,
        }
    }

    /// Delivers `msg` as read by the connection of `admission` and ticks.
    fn deliver(&mut self, admission: AdmissionId, msg: TcpMessage) {
        self.tx
            .try_send(InstanceInput::Tcp {
                character: CHARACTER,
                admission,
                msg,
            })
            .unwrap();
        self.instance.tick(self.clock.now());
    }

    fn position(&self) -> Vec3 {
        self.instance.player(self.id).unwrap().unit().position
    }

    /// The value of the sample of `name` whose labels contain every one of `labels`; 0 when absent.
    fn sample(&self, name: &str, labels: &[&str]) -> f64 {
        self.metrics
            .render()
            .lines()
            .filter(|l| {
                l.strip_prefix(name)
                    .is_some_and(|rest| rest.starts_with('{') || rest.starts_with(' '))
            })
            .find(|l| labels.iter().all(|label| l.contains(label)))
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    fn stale_frames(&self) -> f64 {
        self.sample("ro_tcp_stale_frames_total", &["instance_id=\"40\""])
    }

    fn unexpected_messages(&self) -> f64 {
        self.sample("ro_violations_total", &["kind=\"unexpected_message\""])
    }
}

/// A 0x02 SmoothSync state with a position (catalog 0x02 `sync_flags` 0x01).
fn move_to(position: Vec3) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01,
            owner_timestamp: 1.0,
            world_time_seconds: 1.0,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: None,
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

fn self_compact_request(actor_id: u64) -> TcpMessage {
    TcpMessage::ActorSelfCompactRequest(ActorSelfCompactRequest {
        selector: 0,
        actor_id,
    })
}

#[test]
fn frame_of_a_replaced_connection_is_dropped() {
    let mut h = Harness::new();
    h.deliver(replaced(), move_to(START + Vec3::new(100.0, 0.0, 0.0)));
    assert_eq!(
        h.position(),
        START,
        "the old connection's move is not applied"
    );
    assert_eq!(h.stale_frames(), 1.0);
}

#[test]
fn frame_of_the_current_connection_is_applied() {
    let mut h = Harness::new();
    let target = START + Vec3::new(100.0, 0.0, 0.0);
    h.deliver(current(), move_to(target));
    assert_eq!(h.position(), target);
    assert_eq!(h.stale_frames(), 0.0);
    // And a stale frame after it changes nothing.
    h.deliver(replaced(), move_to(START));
    assert_eq!(h.position(), target);
    assert_eq!(h.stale_frames(), 1.0);
}

#[test]
fn stale_actor_id_from_an_old_connection_is_not_a_violation() {
    let mut h = Harness::new();
    let own = h.instance.player(h.id).unwrap().player.actor_id.get();
    // The replaced connection's entry had another actor id.
    let old = own + 1;
    h.deliver(replaced(), self_compact_request(old));
    assert_eq!(
        h.unexpected_messages(),
        0.0,
        "no violation for the old connection"
    );
    assert_eq!(h.stale_frames(), 1.0);
    // The same request on the current connection is one (Low): the check above is not vacuous.
    h.deliver(current(), self_compact_request(old));
    assert_eq!(h.unexpected_messages(), 1.0);
    assert_eq!(h.stale_frames(), 1.0);
}
