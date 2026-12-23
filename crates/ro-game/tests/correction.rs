//! Correction candidates (plan Phase 2 Task 37, R-04): the player entity writes the offered
//! candidate from the catalog codecs (R-PROTO-6), and the instance takes the development input:
//! for a player with a zone TCP connection the message reaches the client, the unit is placed at
//! the target and its speed anchor re-seeded, and the command gets the actor id; a player without a
//! connection gets nothing and keeps its position. The admin command itself is
//! `crates/ro-server/tests/dev_commands.rs`.
//!
//! Movement validation (plan Phase 2 Task 22; G-P2-11, K113 Q8, K121 U-7): a refused move under the
//! `correct` policy brings the s2c 0x05 correction to the last accepted position, rate-limited per
//! player, never a kick; the speed check measures from the move history, so a window restart gives
//! no second allowance; the interval restarts at a correction; every server-side position set
//! re-seeds the anchor and the history; normal running, walking and turning are never corrected;
//! the moves of a full GM (authority 0) are logged, never corrected, GM mode on or off (K131).
//!
//! The development speed-limit override (plan Phase 2 Task 29, review I-2), set through the GM
//! command path: it replaces the limit the speed check judges with, a K96 cast window's included,
//! and `off` brings the normal limit back.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle, PrometheusRecorder};
use ro_game::effect::Effect;
use ro_game::gm::{GmCommand, GmContext, GmOutcome, NoZoneTransfer, execute};
use ro_game::instance::{
    ActorIdRange, DevSendOutcome, DevSendPosition, Instance, InstanceDef, InstanceId,
    InstanceInput, System,
};
use ro_game::movement::correction::CORRECTION_SELECTOR;
use ro_game::movement::{
    AcceptedMove, AnchorKind, MAX_HISTORY_SLACK_MS, MoveBasis, MoveHistory, MoveVerdict,
    MovementConfig, MovementSettings, MovementSettingsError, Placement, PolicySetting,
    SpeedCheckConfig, ViolationPolicy, check_move, server_set_position,
};
use ro_game::nav::AlwaysWalkable;
use ro_game::player::Authority;
use ro_game::player::correction::{
    CLIENT_ADJUST_POSITION, CLIENT_SET_LOCATION, CandidateLookup, CorrectionCandidate,
    FACING_0X02_01, MULTICAST_RESET_LOCATION, lookup,
};
use ro_game::player::tcp_out::framing;
use ro_game::player::{Player, SkillShortcut};
use ro_game::teleport::TeleportKind;
use ro_game::unit::PlayerId;
use ro_game::unit::{AsUnit, UnitRef};
use ro_game::violation::ViolationKind;
use ro_game::world::AdmissionId;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::enums::EGmModeType;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    ActorInitTransform, ActorStateFlag01, PositionSmoothsyncState,
    PositionSmoothsyncStateSmoothSyncState, SkillCast,
};
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use std::time::Instant;
use tokio::sync::{mpsc, oneshot};

#[path = "correction/candidates.rs"]
mod candidates;
#[path = "correction/cast_windows.rs"]
mod cast_windows;
#[path = "correction/runs.rs"]
mod runs;
#[path = "correction/speed_override.rs"]
mod speed_override;
#[path = "correction/validation.rs"]
mod validation;

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;

fn player_at(c: i64, position: Vec3, yaw_deg: f32) -> Player {
    let mut player = common::player(&common::warrior_row(), 1);
    player.character = CharacterId(c);
    player.unit.position = position;
    player.unit.yaw_deg = yaw_deg;
    player
}

/// Encodes `msg` and decodes it back as the client would read it.
fn round_trip(msg: &TcpMessage) -> TcpMessage {
    let mut bytes = Vec::new();
    msg.encode(&mut bytes).unwrap();
    decode_tcp(Dir::S2C, &bytes).unwrap()
}

fn dev_input(
    character: CharacterId,
    selector: u8,
    target: Vec3,
) -> (InstanceInput, oneshot::Receiver<DevSendOutcome>) {
    let (reply, answer) = oneshot::channel();
    let input = InstanceInput::DevSendPosition(Box::new(DevSendPosition {
        character,
        candidate: CorrectionCandidate::Transform0x05,
        selector,
        target,
        reply,
    }));
    (input, answer)
}

/// The world of a UDP-less zone: the zone TCP login is all the test needs.
fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: None,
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

// ------------------------------------------------------------------------------------------------
// Task 22: correction, history, policy, server-side position sets (G-P2-11, K113 Q8)
// ------------------------------------------------------------------------------------------------

/// K91 (6): +25 % over a 1 s window.
const CFG: SpeedCheckConfig = SpeedCheckConfig::K91;
const ONE_SECOND: Duration = Duration::from_secs(1);
/// One tick at 30 Hz (K91 (2)), rounded down to whole milliseconds.
const ONE_TICK: Duration = Duration::from_millis(33);
/// The arrival slack of a history point (`movement.history_slack_ms`, default).
const SLACK: Duration = Duration::from_millis(300);
/// The run base of the common warrior, cm/s (R-10).
const RUN: f32 = 450.0;

/// A c2s 0x02 state with position, the yaw byte `yaw` and the owner timestamp `ts` (client
/// seconds; the timestamps of accepted states must increase, Task 21).
fn state(position: Vec3, yaw: u8, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            // Position and rotation present (catalog 0x02 `sync_flags`).
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
            movement_mode: None,
            position_x: Some(position.x),
            position_y: Some(position.y),
            position_z: Some(position.z),
            yaw_byte: Some(yaw),
            velocity_x_byte: None,
            velocity_y_byte: None,
            velocity_z_byte: None,
            angular_velocity_x: None,
            angular_velocity_y: None,
            angular_velocity_z: None,
        },
    })
}

/// A c2s 0x02 state with a rotation and no position (catalog 0x02 `sync_flags` 0x02).
fn turn(yaw: u8, ts: f64) -> TcpMessage {
    let TcpMessage::PositionSmoothsyncState(mut msg) = state(Vec3::ZERO, yaw, ts) else {
        unreachable!()
    };
    let s = &mut msg.smooth_sync_state;
    s.sync_flags = 0x02;
    (s.position_x, s.position_y, s.position_z) = (None, None, None);
    TcpMessage::PositionSmoothsyncState(msg)
}

fn east(cm: f32) -> Vec3 {
    Vec3::new(cm, 0.0, 0.0)
}

/// The player of a zone TCP login in a hand-ticked instance (default `[movement]`: `correct`,
/// one correction per second, 300 ms slack).
struct Moving {
    zone: zone_join::Zone,
    id: PlayerId,
    start: Vec3,
    /// The owner timestamp of the next state (client seconds).
    ts: f64,
}

impl Moving {
    async fn new() -> Self {
        Self::of(zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await)
    }

    /// [`Moving::new`] whose instance counts its violations on `recorder`.
    async fn recorded(recorder: &PrometheusRecorder) -> Self {
        Self::of(
            zone_join::zone_with_player_recorded(setup(), FIRST_ACTOR_ID, START_MS, recorder).await,
        )
    }

    fn of(zone: zone_join::Zone) -> Self {
        let id = zone.instance.player_id(zone.character).unwrap();
        let start = zone.instance.player(id).unwrap().unit().position;
        Self {
            zone,
            id,
            start,
            ts: 0.0,
        }
    }

    /// The next owner timestamp.
    fn next_ts(&mut self) -> f64 {
        self.ts += 0.1;
        self.ts
    }

    /// Queues a 0x02 state to `offset` from the start, with the next timestamp.
    fn queue(&mut self, offset: Vec3, yaw: u8) {
        let ts = self.next_ts();
        let msg = state(self.start + offset, yaw, ts);
        self.queue_msg(msg);
    }

    fn queue_msg(&mut self, msg: TcpMessage) {
        self.zone
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.zone.character,
                admission: self.zone.admission,
                msg,
            })
            .unwrap();
    }

    fn tick(&mut self) {
        self.zone.instance.tick(self.zone.clock.now());
    }

    /// Sends a 0x02 state to `offset` from the start now and runs a tick.
    fn send(&mut self, offset: Vec3) {
        self.queue(offset, 0);
        self.tick();
    }

    /// Sends a turn in place now and runs a tick.
    fn send_turn(&mut self, yaw: u8) {
        let ts = self.next_ts();
        self.queue_msg(turn(yaw, ts));
        self.tick();
    }

    fn advance(&self, by: Duration) {
        self.zone.clock.advance(by);
    }

    fn position(&self) -> Vec3 {
        self.zone
            .instance
            .unit(UnitRef::Player(self.id))
            .unwrap()
            .position
    }

    fn placed(&self) -> &ro_game::instance::InstancePlayer {
        self.zone.instance.player(self.id).unwrap()
    }

    /// Puts `skills` on the player's skill bar (bar 0, slots 0..).
    fn bar(&mut self, skills: &[i32]) {
        let player = self.zone.instance.player_mut(self.id).unwrap();
        player.skill_bar = skills
            .iter()
            .zip(0_u8..)
            .map(|(&skill, slot)| SkillShortcut {
                column: 0,
                slot,
                fill: [0, 0],
                skill,
            })
            .collect();
    }

    /// Puts the player in `gm_mode` with `authority`.
    fn gm(&mut self, authority: Authority, gm_mode: EGmModeType) {
        let player = self.zone.instance.player_mut(self.id).unwrap();
        player.authority = authority;
        player.gm_mode = gm_mode;
    }

    /// The self transforms (s2c 0x05) the client got since the last call.
    async fn transforms(&mut self) -> Vec<ActorInitTransform> {
        self.zone
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|msg| match msg {
                TcpMessage::ActorInitTransform(t) => Some(t),
                _ => None,
            })
            .collect()
    }
}

fn location(t: &ActorInitTransform) -> Vec3 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "test positions are f32 values"
    )]
    Vec3::new(
        t.location_x as f32,
        t.location_y as f32,
        t.location_z as f32,
    )
}

/// A thread-local log capture (the tick runs on the test's thread).
#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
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

impl std::io::Write for Captured {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

fn history(seed: AcceptedMove, slack: Duration, cap: f32) -> MoveHistory {
    MoveHistory::new(std::num::NonZeroUsize::new(32).unwrap(), slack, seed, cap)
}

fn run_speed() -> ro_game::movement::EffectiveSpeed {
    common::player(&common::warrior_row(), 1)
        .unit
        .effective_speed()
}

/// A run along `legs` (speed, direction, yaw byte, duration ms) at 5 states per second whose arrival
/// jitters by up to ±80 ms; every speed times `factor`. Returns the number of states that were not
/// applied.
async fn ride(m: &mut Moving, legs: &[(f32, Vec3, u8, i64)], factor: f32) -> usize {
    // A fixed jitter sequence in ms (deterministic), within ±80.
    const JITTER_MS: [i64; 10] = [37, -61, 80, -12, -80, 55, 3, -44, 71, -29];
    let period_ms: i64 = 200;
    let mut client_ms: i64 = 0;
    let mut arrival_ms: i64 = 0;
    let mut position = Vec3::ZERO;
    let mut sent = 0;
    let mut missed = 0;
    for &(speed, direction, yaw, duration_ms) in legs {
        let end = client_ms + duration_ms;
        while client_ms < end {
            client_ms += period_ms;
            #[allow(clippy::cast_precision_loss, reason = "a test of a few seconds")]
            let step = speed * factor * (period_ms as f32 / 1000.0);
            position += direction * step;
            let arrival = client_ms + JITTER_MS[sent % JITTER_MS.len()];
            m.advance(Duration::from_millis(
                u64::try_from(arrival - arrival_ms).unwrap(),
            ));
            arrival_ms = arrival;
            m.queue(position, yaw);
            m.tick();
            sent += 1;
            if m.position() != m.start + position {
                missed += 1;
            }
        }
    }
    missed
}

/// 10 s running with a quarter turn every 2 s, then 5 s walking.
const LEGS: [(f32, Vec3, u8, i64); 6] = [
    (RUN, Vec3::X, 0, 2000),
    (RUN, Vec3::Y, 64, 2000),
    (RUN, Vec3::NEG_X, 128, 2000),
    (RUN, Vec3::NEG_Y, 192, 2000),
    (RUN, Vec3::X, 0, 2000),
    (150.0, Vec3::Y, 64, 5000),
];

/// A c2s 0x19 skill cast of `skill_id` (a self buff; the target position is unused).
fn cast(skill_id: i32) -> TcpMessage {
    TcpMessage::SkillCast(SkillCast {
        phase: ro_protocol::enums::MagicOpcodeBluePrint::MagicCasting,
        cast_mode: ro_protocol::enums::MagicSendType::TargetLocation,
        skill_id: u32::try_from(skill_id).unwrap(),
        target_actor_id: None,
        target_registry: None,
        target_location_x: None,
        target_location_y: None,
        target_location_z: None,
        target_pos_x: Some(0.0),
        target_pos_y: Some(0.0),
        target_pos_z: Some(0.0),
    })
}

/// Runs `states` states east at `factor` × the run speed from where the player is, five a second,
/// a c2s 0x18/0x01 before each when `ack`; returns how many were refused (the player is not where
/// the state put it).
fn run(m: &mut Moving, factor: f32, states: u16, ack: bool) -> u32 {
    let from = m.position() - m.start;
    let step = RUN * factor * 0.2;
    let mut refused = 0;
    for k in 1..=states {
        m.advance(Duration::from_millis(200));
        if ack {
            m.queue_msg(TcpMessage::ActorStateFlag01(ActorStateFlag01 {}));
        }
        let to = from + east(step * f32::from(k));
        m.send(to);
        if m.position() != m.start + to {
            refused += 1;
        }
    }
    refused
}
