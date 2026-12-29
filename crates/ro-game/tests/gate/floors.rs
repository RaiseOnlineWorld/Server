//! A level with floors (Phase 5 Task 5c, K219 (2)): the floor gates, the landing on a floor's ground and the
//! way back of a player that fell. The test level is L_Dorion with
//! two floors in the shape of Narun Tower's (test values); the tower's own rows are checked in
//! `ro-content::phase5_zones`, what two floors see of each other in `visibility.rs`.

use super::{Gates, common, level_text};
use glam::Vec3;
use ro_content::ground::GridSpec;
use ro_content::{Content, FloorGateActor, FloorTarget, LayeredGrid, Nation, StartPoint};
use ro_game::instance::InstanceInput;
use ro_game::player::Authority;
use ro_game::teleport::TeleportKind;
use ro_protocol::TcpMessage;
use ro_protocol::tcp::{PositionSmoothsyncState, PositionSmoothsyncStateSmoothSyncState};
use ro_util::ZoneId;
use std::time::Duration;

/// The gate of the first floor, 10 m from the first player: up, and out of the level.
const GATE_1: &str = "11111111-22222222-33333333-44444401";
/// The gate of the second floor: down.
const GATE_2: &str = "11111111-22222222-33333333-44444402";
const UP: u8 = 0;
const OUT: u8 = 1;
const DOWN: u8 = 0;

/// The start of the first floor: the point of the other nation, as in the tower. 40 m west of the second, on the
/// same test grid: since K306 a point without ground under it is no destination.
const FLOOR_1: Vec3 = Vec3::new(222_390.0, -2_890.0, 200.0);
/// The start of the second floor, 3.3 km away.
const FLOOR_2: Vec3 = Vec3::new(226_390.0, -2_890.0, 300.0);
const FLOOR_RADIUS: f32 = 1_000.0;
/// The height of the floors' ground in [`ground`].
const FLOOR_GROUND: f32 = 200.0;
/// The ground of the second floor ends this far east of its start.
const FLOOR_2_EDGE: f32 = 500.0;
/// The lowest ground of the level.
const LOWEST: i32 = -960;
const LOWEST_CM: f32 = -960.0;

fn start(actor: &str, at: Vec3, nation: Nation, minimum_level: i32) -> StartPoint {
    StartPoint {
        level_path: common::DORION_LEVEL.to_owned(),
        actor_name: actor.to_owned(),
        location_cm: at,
        rotation_pitch_deg: 0.0,
        rotation_yaw_deg: 0.0,
        rotation_roll_deg: 0.0,
        town_nation: nation,
        random_radius_cm: FLOOR_RADIUS,
        nation,
        minimum_level,
        maximum_level: 70,
        level_number: 0,
        gate_name: String::new(),
        player_level_cap: 0,
    }
}

fn gate(actor: &str, guid: &str, at: Vec3, targets: &[(&str, i32)]) -> FloorGateActor {
    FloorGateActor {
        level_path: common::DORION_LEVEL.to_owned(),
        actor_name: actor.to_owned(),
        gate_guid: guid.to_owned(),
        position_cm: at,
        nation: Nation::All,
        click_distance_cm: 2_000.0,
        is_floor_level: true,
        targets: targets
            .iter()
            .map(|(point, zone)| FloorTarget {
                start_point_name: (*point).to_owned(),
                zone_number: *zone,
            })
            .collect(),
    }
}

/// The ground of the second floor, 200 cm cells from 51 m south-west of its start: it ends
/// [`FLOOR_2_EDGE`] east of the start, and one cell in the corner lies at [`LOWEST`].
fn ground() -> LayeredGrid {
    let from = |start: f32| f64::from(start) - 5_100.0;
    let spec = GridSpec::new(from(FLOOR_2.x), from(FLOOR_2.y), 200.0, 50, 50).unwrap();
    // The columns 0 to 27 reach 5600 cm east of the origin, 500 cm east of the start.
    let cells: Vec<Vec<i32>> = (0..2_500)
        .map(|i| match i % 50 {
            _ if i == 0 => vec![LOWEST],
            0..=27 => vec![200],
            _ => vec![],
        })
        .collect();
    LayeredGrid::from_cells(spec, &cells).unwrap()
}

fn content() -> Content {
    let mut content = common::content_builder(common::dorion())
        .with_premiums()
        .start_point(start("Floor1", FLOOR_1, Nation::Elmorad, 1))
        .start_point(start("Floor2", FLOOR_2, Nation::Karus, 30))
        .start_point(start("WayOut", FLOOR_1, Nation::Karus, 1))
        .floor_gate(gate(
            "Gate1",
            GATE_1,
            common::GATE,
            &[("Floor2", 0), ("WayOut", common::LUNASKAR)],
        ))
        .floor_gate(gate(
            "Gate2",
            GATE_2,
            FLOOR_2 + Vec3::new(-1_200.0, 0.0, -200.0),
            &[("Floor1", 0)],
        ))
        .build()
        .unwrap();
    content
        .ground
        .insert(common::DORION_LEVEL, ground(), 35.0)
        .unwrap();
    content
}

/// The s2c 0x05 self transforms among `got`: their selectors.
fn transforms(got: &[TcpMessage]) -> Vec<u8> {
    got.iter()
        .filter_map(|m| match m {
            TcpMessage::ActorInitTransform(t) => Some(t.actor_kind),
            _ => None,
        })
        .collect()
}

impl Gates {
    fn position(&self) -> Vec3 {
        self.z
            .instance
            .player(self.id)
            .unwrap()
            .player
            .unit
            .position
    }

    fn set_level(&mut self, level: i32) {
        self.z.instance.player_mut(self.id).unwrap().level = level;
    }

    /// The client reports its pawn at `at`, `client_s` seconds into its world, and one tick runs.
    fn report(&mut self, at: Vec3, client_s: f64) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.z.character,
                admission: self.z.admission,
                msg: TcpMessage::PositionSmoothsyncState(PositionSmoothsyncState {
                    smooth_sync_state: PositionSmoothsyncStateSmoothSyncState {
                        sync_flags: 0x01 | 0x02,
                        owner_timestamp: client_s,
                        world_time_seconds: client_s,
                        movement_mode: None,
                        position_x: Some(at.x),
                        position_y: Some(at.y),
                        position_z: Some(at.z),
                        yaw_byte: Some(0),
                        velocity_x_byte: None,
                        velocity_y_byte: None,
                        velocity_z_byte: None,
                        angular_velocity_x: None,
                        angular_velocity_y: None,
                        angular_velocity_z: None,
                    },
                }),
            })
            .unwrap();
        self.tick_after(Duration::from_millis(33));
    }
}

/// Within `radius` of `floor`, standing on the floor's ground (K306: the landing is put on the ground, the
/// player's half height above it).
fn on_floor(at: Vec3, floor: Vec3, radius: f32) -> bool {
    // One f32 rounding of each coordinate sum, as in `same_zone_gate_uses_teleport_within_zone`.
    let rounding = 2.0 * floor.abs().max_element() * f32::EPSILON;
    (at - floor).truncate().length() <= radius + rounding
        && at.z == FLOOR_GROUND + ro_content::ground::PLAYER_HALF_HEIGHT_CM
}

#[tokio::test]
async fn a_gate_leads_to_its_floor() {
    let mut g = Gates::with(content()).await;
    g.set_level(30);
    g.request(UP, GATE_1);
    assert!(
        on_floor(g.position(), FLOOR_2, FLOOR_RADIUS),
        "{:?}",
        g.position()
    );
    // The change of floor is the gate's transform and nothing else.
    assert_eq!(
        transforms(&g.answers().await),
        [TeleportKind::Gate.selector()]
    );
    assert!(g.requests().is_empty(), "no zone transfer");
    assert_eq!(g.gold(), super::GOLD, "a floor costs nothing");
    // Down again: the first floor's point is Elmorad's, the player Karus.
    g.place(FLOOR_2);
    g.request(DOWN, GATE_2);
    assert!(
        on_floor(g.position(), FLOOR_1, FLOOR_RADIUS),
        "{:?}",
        g.position()
    );
    assert_eq!(g.violations(), 0.0);
}

#[tokio::test]
async fn a_floor_below_its_gates_level_is_refused() {
    let mut g = Gates::with(content()).await;
    let before = g.position();
    g.set_level(29);
    g.request(UP, GATE_1);
    level_text(&g.answers().await, 30, 70);
    assert_eq!(g.position(), before);
    assert_eq!(g.violations(), 1.0);
    g.set_level(30);
    g.request(UP, GATE_1);
    assert_ne!(g.position(), before, "vacuum guard: level 30 goes");
}

#[tokio::test]
async fn a_floor_gate_is_used_only_from_its_own_floor() {
    let mut g = Gates::with(content()).await;
    g.set_level(70);
    let before = g.position();
    // The gate of the second floor, from the first.
    g.request(DOWN, GATE_2);
    assert_eq!(g.position(), before);
    assert!(g.answers().await.is_empty(), "no answer");
    assert_eq!(g.violations(), 1.0);
}

#[tokio::test]
async fn the_way_out_starts_a_zone_transfer() {
    let mut g = Gates::with(content()).await;
    g.request(OUT, GATE_1);
    let zones: Vec<ZoneId> = g.requests().iter().map(|r| r.zone).collect();
    assert_eq!(zones, [ZoneId(common::LUNASKAR)]);
}

#[tokio::test]
async fn every_landing_is_on_the_floors_ground() {
    let mut g = Gates::with(content()).await;
    g.set_level(30);
    let mut farthest = 0.0_f32;
    for _ in 0..50 {
        g.place(common::GATE);
        g.request(UP, GATE_1);
        assert_eq!(transforms(&g.answers().await).len(), 1);
        let at = g.position();
        assert!(on_floor(at, FLOOR_2, FLOOR_2_EDGE), "{at:?}");
        farthest = farthest.max((at - FLOOR_2).truncate().length());
    }
    // Vacuum guard: the landings spread, they are not all the centre.
    assert!(farthest > FLOOR_2_EDGE / 2.0, "{farthest}");
}

/// The first player on the second floor, taken there by the gate.
async fn upstairs() -> Gates {
    let mut g = Gates::with(content()).await;
    g.set_level(30);
    g.request(UP, GATE_1);
    assert_eq!(transforms(&g.answers().await).len(), 1);
    g
}

#[tokio::test]
async fn a_player_that_fell_goes_back_to_its_floor() {
    let mut g = upstairs().await;
    let health = g.z.instance.player(g.id).unwrap().player.unit.health;
    let landed = g.position();
    // In the air beside the floor it goes on falling.
    let falling = Vec3::new(landed.x, landed.y, FLOOR_2.z - 400.0);
    g.report(falling, 10.0);
    assert_eq!(g.position(), falling);
    assert!(transforms(&g.answers().await).is_empty());
    // At the lowest ground it could still stand; below it there is none.
    let lowest = Vec3::new(landed.x, landed.y, LOWEST_CM);
    g.report(lowest, 10.1);
    assert_eq!(g.position(), lowest);
    g.report(lowest - Vec3::Z, 10.2);
    assert!(
        on_floor(g.position(), FLOOR_2, FLOOR_2_EDGE),
        "{:?}",
        g.position()
    );
    assert_eq!(
        transforms(&g.answers().await),
        [TeleportKind::Gate.selector()]
    );
    let placed = g.z.instance.player(g.id).unwrap();
    assert_eq!(placed.player.unit.health, health, "unhurt");
    assert_eq!(g.gold(), super::GOLD);
}

#[tokio::test]
async fn a_full_gm_below_the_level_stays_there() {
    let mut g = upstairs().await;
    g.z.instance.player_mut(g.id).unwrap().authority = Authority::AuthorityGameMaster;
    let deep = g.position() - Vec3::Z * 5_000.0;
    g.report(deep, 10.0);
    assert_eq!(g.position(), deep);
}
