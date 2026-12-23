//! Town return and in-zone teleport (plan Phase 2 Task 25; R-12, R-05 #7; K113 Q7, K122, K126).
//!
//! - **Request and checks.** c2s 0x05/0x01 `town_return_request` (official session 2: the client's
//!   request, answered with the s2c 0x05 self transform, selector 3) goes through the checks: the
//!   re-use window (s2c 0x38 reason 2 with the seconds left), HP below half (s2c 0x38 reason 1)
//!   and a town point of the nation (s2c 0x38 reason 12).
//! - **Landing.** A random spot within the RandomRadius of a town point of the player's nation,
//!   then `teleport_within_zone`:
//!   - the server-side position set (Task 22): anchor, history and placement epoch;
//!   - the s2c 0x05 to the player and to the players that see it.
//! - **Interest.** The interest update then closes the player for its old neighbours and opens it
//!   for its new ones.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_content::Nation;
use ro_game::effect::Effect;
use ro_game::instance::{ActorIdRange, InstanceInput, OpenBudget};
use ro_game::interest::InterestConfig;
use ro_game::movement::{AcceptedMove, AnchorKind, Placement};
use ro_game::player::AbnormalType;
use ro_game::teleport::town::TOWN_RETURN_WINDOW;
use ro_game::teleport::{RejectReason, TeleportKind, teleport_within_zone};
use ro_game::unit::{PlayerId, UnitRef};
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{
    ActorInitTransform, PingKeepalive, PositionSmoothsyncState,
    PositionSmoothsyncStateSmoothSyncState, TownReturnRequest, TownTeleportReject,
};
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{Dir, TcpMessage, decode_tcp, facts};
use ro_util::{Clock, ZoneId};
use std::time::{Duration, Instant};
use zone_join::{Login, Zone};

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
/// Ticks between two interest updates.
const EVERY: usize = 6;
/// Where the mover stands before its town return: 300 m east of the Karus town point.
const AWAY: Vec3 = Vec3::new(
    common::KARUS_TOWN.x + 30_000.0,
    common::KARUS_TOWN.y,
    common::KARUS_TOWN.z,
);

fn setup() -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: common::DORION_LEVEL.to_owned(),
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

/// The town of the player's nation in the test content: its centre and radius.
fn town_of(nation: Nation) -> (Vec3, f32) {
    match nation {
        Nation::Elmorad => (common::ELMORAD_TOWN, common::ELMORAD_TOWN_RADIUS),
        _ => (common::KARUS_TOWN, common::KARUS_TOWN_RADIUS),
    }
}

/// One f32 rounding of each coordinate sum of `random_point_within` (as in its own test): at most
/// one unit in the last place of the centre's largest coordinate per axis.
fn rounding(center: Vec3) -> f32 {
    2.0 * center.abs().max_element() * f32::EPSILON
}

fn horizontal(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}

/// A zone with the mover logged in at `AWAY` (Karus, full HP) and interest set up; the first
/// login (at the Karus town) is not a viewer unless a test makes it one.
struct Town {
    z: Zone,
    mover: Login,
    id: PlayerId,
    metrics: PrometheusHandle,
}

impl Town {
    async fn new() -> Self {
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let mut z =
            zone_join::zone_with_player_recorded(setup(), FIRST_ACTOR_ID, START_MS, &recorder)
                .await;
        z.instance
            .set_interest(tuning().setup(std::iter::empty()).unwrap())
            .unwrap();
        let mover = z.login("Mert", AWAY).await;
        let id = z.instance.player_id(mover.character).unwrap();
        observer(&mut z, id);
        let mut town = Self {
            z,
            mover,
            id,
            metrics,
        };
        town.ticks(EVERY);
        town.mover.tcp.drain().await;
        town
    }

    fn ticks(&mut self, n: usize) {
        for _ in 0..n {
            self.z.clock.advance(Duration::from_millis(33));
            self.z.instance.tick(self.z.clock.now());
        }
    }

    fn send(&mut self, msg: TcpMessage) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.mover.character,
                admission: self.mover.admission,
                msg,
            })
            .unwrap();
    }

    /// Asks for the town return and runs one tick.
    fn town(&mut self) {
        self.send(TcpMessage::TownReturnRequest(TownReturnRequest {}));
        self.ticks(1);
    }

    /// Asks for the town return in a tick `elapsed` after the last tick.
    fn town_after(&mut self, elapsed: Duration) {
        self.send(TcpMessage::TownReturnRequest(TownReturnRequest {}));
        self.z.clock.advance(elapsed);
        self.z.instance.tick(self.z.clock.now());
    }

    /// Every violation recorded (`ro_violations_total`, all kinds).
    fn violations(&self) -> f64 {
        self.metrics
            .render()
            .lines()
            .filter(|l| l.starts_with("ro_violations_total"))
            .filter_map(|l| l.rsplit(' ').next())
            .filter_map(|v| v.parse::<f64>().ok())
            .sum()
    }

    fn position(&self) -> Vec3 {
        self.z
            .instance
            .unit(UnitRef::Player(self.id))
            .unwrap()
            .position
    }

    fn actor_id(&self) -> u64 {
        self.z
            .instance
            .player(self.id)
            .unwrap()
            .player
            .actor_id
            .get()
    }

    /// The messages the mover's client got since the last call.
    async fn received(&mut self) -> Vec<TcpMessage> {
        self.mover.tcp.drain().await
    }
}

fn transforms(msgs: &[TcpMessage]) -> Vec<ActorInitTransform> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorInitTransform(t) => Some(t.clone()),
            _ => None,
        })
        .collect()
}

fn rejects(msgs: &[TcpMessage]) -> Vec<TownTeleportReject> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::TownTeleportReject(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

fn location(t: &ActorInitTransform) -> Vec3 {
    #[allow(
        clippy::cast_possible_truncation,
        reason = "the transform carries f32 positions as f64"
    )]
    Vec3::new(
        t.location_x as f32,
        t.location_y as f32,
        t.location_z as f32,
    )
}

// covers: tcp:0x05:town_return_request
#[tokio::test]
async fn town_return_lands_within_the_random_radius() {
    let mut t = Town::new().await;
    let (center, radius) = town_of(Nation::Karus);
    let mut landings = Vec::new();
    for _ in 0..8 {
        t.town();
        let landing = t.position();
        assert!(
            horizontal(landing, center) <= radius + rounding(center),
            "{landing} is {} cm from the town",
            horizontal(landing, center)
        );
        assert_eq!(landing.z, center.z, "the point's height (guessed)");
        // the player's client: one s2c 0x05 with the town selector, at the landing
        let got = transforms(&t.received().await);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].actor_kind, 3);
        assert_eq!(
            got[0].actor_kind,
            u8::try_from(facts::TCP_TELEPORT_TOWN_SELECTOR).unwrap()
        );
        assert_eq!(got[0].actor_id, t.actor_id());
        assert_eq!(location(&got[0]), landing);
        landings.push(landing);
        t.z.clock.advance(TOWN_RETURN_WINDOW);
    }
    // vacuum guards: the spots are drawn (not all the same, not all the centre)
    assert!(landings.windows(2).any(|w| w[0] != w[1]), "{landings:?}");
    assert!(landings.iter().any(|l| horizontal(*l, center) > 1.0));
}

#[tokio::test]
async fn town_return_uses_the_nation_start_point() {
    for nation in [Nation::Karus, Nation::Elmorad] {
        let mut t = Town::new().await;
        t.z.instance.player_mut(t.id).unwrap().nation = nation;
        t.town();
        let (center, radius) = town_of(nation);
        let landing = t.position();
        assert!(
            horizontal(landing, center) <= radius + rounding(center),
            "{nation:?}: {landing}"
        );
        // vacuum guard: the other nation's town is far away
        let (other, other_radius) = town_of(match nation {
            Nation::Karus => Nation::Elmorad,
            _ => Nation::Karus,
        });
        assert!(horizontal(landing, other) > other_radius, "{nation:?}");
    }
}

#[tokio::test]
async fn town_return_reseeds_the_anchor() {
    let mut t = Town::new().await;
    let before = t.z.instance.player(t.id).unwrap().placement_epoch();
    t.town();
    let now = t.z.clock.now();
    let placed = t.z.instance.player(t.id).unwrap();
    let landing = t.position();
    assert_ne!(landing, AWAY);
    assert_eq!(
        *placed.speed_anchor(),
        AcceptedMove {
            position: landing,
            at: now
        }
    );
    assert_eq!(placed.placement_epoch(), before + 1);
    let history: Vec<_> = placed.move_history().points().collect();
    assert_eq!(history.len(), 1, "the history restarts at the landing");
    assert_eq!(history[0].at.position, landing);
}

/// Review M-6 (Task 22): a state the client sent before it got the teleport arrives right after it.
/// The check refuses it, but the town return just placed the player, so no correction (a second
/// s2c 0x05) follows; the player stays at the landing and its next state there is accepted.
#[tokio::test]
async fn a_state_right_after_a_teleport_is_not_corrected_back() {
    let mut t = Town::new().await;
    t.town();
    let landing = t.position();
    assert_eq!(transforms(&t.received().await).len(), 1, "the town return");
    // the stale state, 200 ms after the teleport, from 1 m east of where the mover stood
    t.z.clock.advance(Duration::from_millis(200));
    t.send(state(AWAY + Vec3::X * 100.0, 1.0));
    t.ticks(1);
    assert_eq!(t.position(), landing, "refused, the player stays");
    assert!(
        transforms(&t.received().await).is_empty(),
        "not corrected back"
    );
    // the client's first state at the landing
    t.z.clock.advance(Duration::from_millis(200));
    t.send(state(landing + Vec3::X * 50.0, 1.2));
    t.ticks(1);
    assert_eq!(t.position(), landing + Vec3::X * 50.0, "accepted");

    // vacuum guard: the same stale state more than the correction interval after the teleport is
    // corrected
    t.z.clock.advance(Duration::from_secs(1));
    t.send(state(AWAY + Vec3::X * 200.0, 2.5));
    t.ticks(1);
    let corrections = transforms(&t.received().await);
    assert_eq!(corrections.len(), 1, "{corrections:?}");
    assert_eq!(corrections[0].actor_kind, 1, "the correction's selector");
}

/// A c2s 0x02 state at `position` with owner timestamp `ts`.
fn state(position: Vec3, ts: f64) -> TcpMessage {
    TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
        smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
            sync_flags: 0x01 | 0x02,
            owner_timestamp: ts,
            world_time_seconds: ts,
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

// covers: tcp:0x38:town_teleport_reject
#[tokio::test]
async fn refused_town_return_sends_0x38_with_the_reason() {
    let mut t = Town::new().await;
    // where the login put the mover (the stored position is whole centimetres)
    let start = t.position();
    let max = t.z.instance.player(t.id).unwrap().player.unit.max_health;
    // below half the maximum: reason 1 with the share of the maximum (recorded 2026-12-22: 0.395, 0.482 and
    // 0.494)
    let low = (max - 1) / 2;
    assert!(i64::from(low) * 2 < i64::from(max));
    t.z.instance.player_mut(t.id).unwrap().unit.health = low;
    t.town();
    let got = t.received().await;
    #[allow(clippy::cast_precision_loss, reason = "small test HP")]
    let value = low as f32 / max as f32;
    assert!(value > 0.4 && value < 0.5, "vacuum guard: {value}");
    assert_eq!(
        rejects(&got),
        [TownTeleportReject {
            reject_reason: RejectReason::HpTooLow as u8,
            reject_value: value,
        }]
    );
    assert_eq!(RejectReason::HpTooLow as u8, 1);
    assert!(transforms(&got).is_empty());
    assert_eq!(t.position(), start, "stays");

    // a nation without a town point in the level: [Err-12]
    t.z.instance.player_mut(t.id).unwrap().unit.health = max;
    t.z.instance.player_mut(t.id).unwrap().nation = Nation::None;
    t.town();
    let got = t.received().await;
    assert_eq!(
        rejects(&got),
        [TownTeleportReject {
            reject_reason: 12,
            reject_value: 0.0,
        }]
    );
    assert_eq!(t.position(), start, "stays");

    // vacuum guard: exactly half the maximum (rounded up) goes to town
    t.z.instance.player_mut(t.id).unwrap().nation = Nation::Karus;
    t.z.instance.player_mut(t.id).unwrap().unit.health = (max + 1) / 2;
    t.town();
    let got = t.received().await;
    assert!(rejects(&got).is_empty(), "{got:?}");
    assert_eq!(transforms(&got).len(), 1);
}

/// Every official town landing (s2c 0x05 with selector 3) faces a random whole degree, -179 to 180,
/// whatever the player faced before; the server keeps that yaw and the record carries it.
#[tokio::test]
async fn a_town_return_turns_the_player_to_a_whole_degree() {
    let mut t = Town::new().await;
    let mut ways = std::collections::BTreeSet::new();
    for _ in 0..8 {
        t.z.instance.player_mut(t.id).unwrap().unit.yaw_deg = 12.5;
        t.town();
        let got = transforms(&t.received().await);
        assert_eq!(got.len(), 1, "{got:?}");
        let yaw = t.z.instance.unit(UnitRef::Player(t.id)).unwrap().yaw_deg;
        assert_eq!(yaw.fract(), 0.0, "{yaw}");
        assert!((-179.0..=180.0).contains(&yaw), "{yaw}");
        let half = f64::from(yaw).to_radians() / 2.0;
        assert_eq!(
            (got[0].rotation_z, got[0].rotation_w),
            (half.sin(), half.cos())
        );
        ways.insert(got[0].rotation_z.to_bits());
        t.z.clock.advance(TOWN_RETURN_WINDOW);
    }
    assert!(ways.len() > 1, "it faces the same way each time");
}

/// The official re-use window (session-3 proxy capture 2026-12-10 22:05, frames 193097 → 193109):
/// a town return 0.229 s after an accepted one got s2c 0x38 reason 2 with 2.77, the seconds left of
/// 3.0 s, 65 ms later. 3.0 s is the client's reason-2/3 threshold (fact
/// `tcp.teleport.town_return_window_ms`). The refusal records no violation.
#[tokio::test]
async fn a_town_return_within_the_window_is_refused_with_the_seconds_left() {
    assert_eq!(TOWN_RETURN_WINDOW, Duration::from_secs(3));
    let mut t = Town::new().await;
    t.town();
    assert_eq!(transforms(&t.received().await).len(), 1);
    let first = t.position();
    // The capture's second request, 0.229 s after the accepted one.
    let elapsed = Duration::from_millis(229);
    t.town_after(elapsed);
    let got = t.received().await;
    assert!(transforms(&got).is_empty(), "no landing: {got:?}");
    let refused = rejects(&got);
    assert_eq!(refused.len(), 1, "{got:?}");
    assert_eq!(refused[0].reject_reason, RejectReason::Cooldown as u8);
    assert_eq!(refused[0].reject_reason, 2, "reason 2, as captured");
    // The seconds left, derived from the window and the elapsed time: 2.771 s.
    let left = (TOWN_RETURN_WINDOW - elapsed).as_secs_f32();
    assert_eq!(left, Duration::from_millis(2771).as_secs_f32());
    assert_eq!(refused[0].reject_value, left);
    assert_eq!(t.position(), first);
    // One millisecond before the window's end: still refused, 1 ms left.
    t.town_after(TOWN_RETURN_WINDOW - elapsed - Duration::from_millis(1));
    let got = rejects(&t.received().await);
    assert_eq!(got.len(), 1);
    assert_eq!(got[0].reject_value, Duration::from_millis(1).as_secs_f32());
    // At +3.0 s the request is served.
    t.town_after(Duration::from_millis(1));
    let got = t.received().await;
    assert_eq!(transforms(&got).len(), 1, "served at 3.0 s: {got:?}");
    assert!(rejects(&got).is_empty());
    // A refusal is an answer, not a violation.
    assert_eq!(t.violations(), 0.0);
}

/// Task 25 review, Minor 1: two requests in one tick both pass the compute check (the window
/// starts in apply), so apply checks again: one landing, one s2c 0x05; the second gets the window's
/// refusal with the whole window left.
#[tokio::test]
async fn two_requests_in_one_tick_land_once() {
    let mut t = Town::new().await;
    t.send(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    t.send(TcpMessage::TownReturnRequest(TownReturnRequest {}));
    t.ticks(1);
    let msgs = t.received().await;
    let got = transforms(&msgs);
    assert_eq!(got.len(), 1, "{msgs:?}");
    assert_eq!(location(&got[0]), t.position(), "the first landing stands");
    let refused = rejects(&msgs);
    assert_eq!(refused.len(), 1, "{msgs:?}");
    assert_eq!(refused[0].reject_reason, RejectReason::Cooldown as u8);
    assert_eq!(refused[0].reject_value, TOWN_RETURN_WINDOW.as_secs_f32());
    // vacuum guard: the same two requests a window apart, in two ticks, land twice
    t.town_after(TOWN_RETURN_WINDOW);
    t.town_after(TOWN_RETURN_WINDOW);
    assert_eq!(transforms(&t.received().await).len(), 2);
    assert_eq!(t.violations(), 0.0);
}

/// The official server sends the 0x05 to the players that see the teleported player too
/// (session 2, Dorion channel 1). Then the interest update closes the player for the old
/// neighbour and opens it for the player at the town.
#[tokio::test]
async fn observers_see_departure_and_arrival() {
    let mut t = Town::new().await;
    // the first login stands at the Karus town (its stored position), 300 m from the mover
    let at_town = t.z.instance.player_id(t.z.character).unwrap();
    observer(&mut t.z, at_town);
    // an old neighbour 10 m from the mover
    let mut near = t.z.login("Yakin", AWAY + Vec3::X * 1000.0).await;
    let near_id = t.z.instance.player_id(near.character).unwrap();
    observer(&mut t.z, near_id);
    t.ticks(EVERY * 2);
    let mover = UnitRef::Player(t.id);
    let sees =
        |z: &Zone, viewer: PlayerId| z.instance.player(viewer).unwrap().visible().contains(mover);
    assert!(sees(&t.z, near_id), "the neighbour sees the mover");
    assert!(!sees(&t.z, at_town), "the town is 300 m away");
    near.tcp.drain().await;
    t.z.tcp.drain().await;

    t.town();
    let landing = t.position();
    // the old neighbour got the same s2c 0x05 as the mover: town selector, the mover's actor
    let seen = transforms(&near.tcp.drain().await);
    assert_eq!(seen.len(), 1, "{seen:?}");
    assert_eq!(seen[0].actor_kind, 3);
    assert_eq!(seen[0].actor_id, t.actor_id());
    assert_eq!(location(&seen[0]), landing);
    // the player at the town did not see the mover yet: nothing for it
    assert!(transforms(&t.z.tcp.drain().await).is_empty());

    // the next interest updates: gone for the old neighbour, there for the town
    t.ticks(EVERY * 2);
    assert!(!sees(&t.z, near_id), "departure");
    assert!(sees(&t.z, at_town), "arrival");
}

#[test]
fn teleport_within_zone_is_the_position_set_and_the_transform() {
    let now = Instant::now();
    let unit = UnitRef::Player(PlayerId::default());
    let to = Placement::at(Vec3::new(1.0, 2.0, 3.0));
    let effects = teleport_within_zone(unit, to, TeleportKind::Gate, now);
    assert!(matches!(
        effects.as_slice(),
        [
            Effect::Placing { kind, .. },
            Effect::MoveTo { position, .. },
            Effect::SpeedAnchor { kind: AnchorKind::Placement, epoch: None, .. },
            Effect::Teleported { kind: TeleportKind::Gate, .. },
        ] if *position == to.position && *kind == TeleportKind::Gate.placement()
    ));
    assert_eq!(TeleportKind::Town.selector(), 3);
    assert_eq!(TeleportKind::Gate.selector(), 1);
}

/// The teleport keeps the zone connection: after it the client is still served (a ping gets its
/// pong) and the player is still the same admission's.
#[tokio::test]
async fn teleport_within_zone_keeps_the_connection() {
    let mut t = Town::new().await;
    let admission = t.z.instance.player(t.id).unwrap().admission;
    t.town();
    assert_eq!(transforms(&t.received().await).len(), 1);
    t.send(TcpMessage::PingKeepalive(PingKeepalive { qpc_ticks: 7 }));
    t.ticks(1);
    let got = t.received().await;
    assert!(
        got.iter()
            .any(|m| matches!(m, TcpMessage::Pong(p) if p.qpc_ticks == 7)),
        "{got:?}"
    );
    assert_eq!(t.z.instance.player(t.id).unwrap().admission, admission);
    assert_eq!(t.z.instance.player_id(t.mover.character), Some(t.id));
}

/// c2s 0x05/0x01 has no body; s2c 0x38 is `[0x38][0x01][u8 reason][f32 value]`. Both round trip,
/// and a frame with a byte too many or too few is refused.
#[test]
fn town_return_request_and_0x38_round_trip_and_refuse_malformed_frames() {
    let request = TcpMessage::TownReturnRequest(TownReturnRequest {});
    let mut bytes = Vec::new();
    request.encode(&mut bytes).unwrap();
    assert_eq!(bytes, [0x05, 0x01]);
    assert_eq!(decode_tcp(Dir::C2S, &bytes).unwrap(), request);
    assert!(decode_tcp(Dir::C2S, &[0x05, 0x01, 0xff]).is_err());

    let reject = TcpMessage::TownTeleportReject(TownTeleportReject {
        reject_reason: 1,
        reject_value: 20.0,
    });
    let mut bytes = Vec::new();
    reject.encode(&mut bytes).unwrap();
    let mut expected = vec![0x38, 0x01, 0x01];
    expected.extend_from_slice(&20.0_f32.to_le_bytes());
    assert_eq!(bytes, expected);
    assert_eq!(decode_tcp(Dir::S2C, &bytes).unwrap(), reject);
    assert!(
        ro_game::player::tcp_out::framing(&reject).is_some(),
        "0x38 has its catalog frame kind (guessed: cipher)"
    );
    assert!(decode_tcp(Dir::S2C, &bytes[..bytes.len() - 1]).is_err());
}
