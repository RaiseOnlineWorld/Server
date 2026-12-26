//! Every position the server chooses for a player stands on the ground of the map (K306: "take the
//! ground heights from the maps, so that a town return, gate, revive or teleport never leaves a
//! character floating"; `docs/phase-4/ground-height.md` section 9), on the real `L_Dorion` of client
//! 17.0.0: the committed grids of `data/zones/2026-12-17`, the ones the server loads when it runs that
//! build.
//!
//! A landing's height is compared exactly with the grid: its location less the player's 95 cm is one
//! of the whole-cm layers of the 200 cm cell under it (the grid's own resolution). The Karus town
//! point (`LunaskarCastleTown1_0`, unchanged in 2026-12-17) lies 232 cm above its terrain, so a
//! landing at the point's own height, as before K306, fails every one of these checks.
//!
//! A move into another zone or channel is read from the player's final save at World's issued
//! transfer. The skill paths (a forward or backward warp, a dash, a portal, `Escape`) are tested on the
//! same grid in `magic_types/teleports.rs`, where the skill harness is.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use ro_content::ground::PLAYER_HALF_HEIGHT_CM;
use ro_content::{GroundGrids, Nation, StartPoint};
use ro_game::effect::Effect;
use ro_game::gm::{GmAction, GmOrder, GmReply};
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::persist::PersistJob;
use ro_game::teleport::town::TOWN_RETURN_WINDOW;
use ro_game::teleport::{RejectReason, TeleportKind};
use ro_game::unit::{Life, PlayerId, UnitRef};
use ro_game::world::{
    ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo, ChannelRules, TransferKind,
    TransferPort, TransferRequest,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::{ActorInitTransform, GateTeleportRequest, TownReturnRequest};
use ro_protocol::text::AnsiString;
use ro_protocol::udp::SocialGameStateCRep;
use ro_protocol::{TcpMessage, facts};
use ro_util::{ClientBuild, Clock, Gold, ZoneId};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use zone_join::Zone;

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
/// The build of client 17.0.0 and its ground folder.
const BUILD_17: &str = "2026-12-17";
/// The terrain the placement rule picks under the Karus town point in the 2026-12-17 grid (read
/// independently from `L_Dorion.rozh`, `docs/phase-4/ground-height.md` section 9a).
const KARUS_GROUND: f32 = -289.0;
/// The menu index of OrcCamp at the test gate (`common::GATE_MENU`).
const TO_ORC_CAMP: u8 = 1;
/// A second OrcCamp arrival point of the test content (test values) on the Dorion terrain, 11 m
/// east of the test gate, so a landing stays within the gate's click distance: the grid holds the
/// terrain at -290 cm and the deep floor under it, and every cell of its radius a terrain within
/// 58 cm of that (section 9a).
const ORC_CAMP_ON_GROUND: Vec3 = Vec3::new(-101_500.0, -2891.3936, 0.0);
const ORC_CAMP_ON_GROUND_RADIUS: f32 = 500.0;
/// The gold the player carries: ten gate costs.
const GOLD: Gold = Gold(10 * common::GATE_COST);
/// The menu index of LunaskarKingdom (another zone) at the test gate (`common::GATE_MENU`).
const TO_LUNASKAR: u8 = 0;
/// The terrain under Lunaskar's Karus town point of the test content (`common::LUNASKAR_TOWN`, 178000,
/// 13000, 2100) in the 2026-12-17 `L_LunaskarKingdom` grid: its cell holds the one layer 1945 (read
/// independently from `L_LunaskarKingdom.rozh`); the cells of its 800 cm radius hold one layer each,
/// 1923 to 1987.
const LUNASKAR_GROUND: f32 = 1945.0;
/// A cell of the 2026-12-17 `L_LunaskarKingdom` grid without a layer, 25 km east of the town point
/// (read independently from `L_LunaskarKingdom.rozh`).
const LUNASKAR_BARE: Vec3 = Vec3::new(203_300.0, 12_900.0, 2_000.0);
/// What a GM's move to a position without ground is answered (`instance::gm`).
const NO_GROUND: &str = "no ground at the position";

/// The committed grids of build 2026-12-17; none is refused.
fn grids_17() -> GroundGrids {
    let dir = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../data/zones")
        .join(BUILD_17);
    let (grids, report) =
        GroundGrids::load_dir(&dir, &ClientBuild::new(BUILD_17).unwrap()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    assert!(grids.level(common::DORION_LEVEL).is_some());
    grids
}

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
        spawned_actor_ids: ActorIdRange {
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

/// A transfer port that serves Dorion and Lunaskar and records what it is asked (a move into another
/// zone or channel).
#[derive(Debug, Default)]
struct Recorder(Mutex<Vec<TransferRequest>>);

impl Recorder {
    fn requests(&self) -> Vec<TransferRequest> {
        self.0.lock().unwrap().clone()
    }
}

impl TransferPort for Recorder {
    fn serves(&self, zone: ZoneId) -> bool {
        zone == ZoneId(common::DORION) || zone == ZoneId(common::LUNASKAR)
    }

    fn request(&self, request: TransferRequest) {
        self.0.lock().unwrap().push(request);
    }
}

/// The zone's channel list World sends: Dorion channels 1 and 2.
fn two_channels() -> InstanceInput {
    let list = [1, 2]
        .into_iter()
        .map(|c| {
            ChannelEntry::new(
                ChannelKey::new(ZoneId(common::DORION), ChannelNo::new(c).unwrap()),
                "Dorion",
                ChannelRules::default(),
            )
            .unwrap()
        })
        .collect();
    InstanceInput::ChannelList(ChannelListUpdate {
        generation: 1,
        list,
    })
}

/// A transfer port that serves Dorion; a same-zone gate asks it for nothing.
#[derive(Debug, Default)]
struct ServesDorion;

impl TransferPort for ServesDorion {
    fn serves(&self, zone: ZoneId) -> bool {
        zone == ZoneId(common::DORION)
    }

    fn request(&self, request: TransferRequest) {
        panic!("a same-zone move asked World for {request:?}");
    }
}

/// The first player of the zone (a level-1 Karus warrior at the Karus town, 10 m from the gate)
/// in the test content with the ground of 2026-12-17.
struct Ground {
    z: Zone,
    id: PlayerId,
    grids: GroundGrids,
    /// The persistence queue of the instance: a gate's cost is a Consume of gold, which needs an
    /// open queue to start (no writer: the tests read the final save of a transfer).
    _jobs: tokio::sync::mpsc::Receiver<PersistJob>,
}

impl Ground {
    /// The test content on the 2026-12-17 grids; `orc_camp_on_ground` adds the second OrcCamp
    /// arrival point.
    async fn new(orc_camp_on_ground: bool) -> Self {
        Self::with(orc_camp_on_ground, grids_17(), Arc::new(ServesDorion)).await
    }

    /// [`Self::new`] on `grids`, World's transfers through `port`.
    async fn with(
        orc_camp_on_ground: bool,
        grids: GroundGrids,
        port: Arc<dyn TransferPort>,
    ) -> Self {
        let mut builder = common::content_builder(common::dorion()).ground(grids.clone());
        if orc_camp_on_ground {
            builder = builder.start_point(StartPoint {
                level_path: common::DORION_LEVEL.to_owned(),
                actor_name: "OrcCampTownOnGround_Test".to_owned(),
                location_cm: ORC_CAMP_ON_GROUND,
                rotation_pitch_deg: 0.0,
                rotation_yaw_deg: 0.0,
                rotation_roll_deg: 0.0,
                town_nation: Nation::Karus,
                random_radius_cm: ORC_CAMP_ON_GROUND_RADIUS,
                nation: Nation::Karus,
                minimum_level: 1,
                maximum_level: 85,
                level_number: 0,
                gate_name: "Orc Camp".to_owned(),
                player_level_cap: 0,
            });
        }
        let content = Arc::new(builder.build().unwrap());
        let (persist, jobs) =
            ro_game::persist::PersistHandle::unattached(std::num::NonZeroUsize::new(64).unwrap());
        let mut z = zone_join::zone_with_player_using(
            setup(),
            FIRST_ACTOR_ID,
            START_MS,
            None,
            move |deps| {
                deps.session.transfers = port;
                deps.session.content = content;
                deps.persist = persist;
            },
        )
        .await;
        let id = z.instance.player_id(z.character).unwrap();
        z.instance.player_mut(id).unwrap().gold = GOLD;
        z.tcp.drain().await;
        Self {
            z,
            id,
            grids,
            _jobs: jobs,
        }
    }

    /// Where the started transfer puts the player: the arrival spot drawn when it started, which the
    /// final save writes once World issued it. (World's issued answer is not fed in: the harness's
    /// player has no joined UDP session to be told by, so an issued transfer would not be sent.)
    fn arrival(&self) -> Vec3 {
        let player = self.z.instance.player(self.id).unwrap();
        assert!(player.transfer_pending(), "the transfer started");
        player
            .transfer_arrival()
            .expect("the arrival spot drawn at the start of the transfer")
    }

    /// World's GM order `action` and one tick; the receiver of the instance's answer (a move into
    /// another channel is answered with World's answer).
    fn order(&mut self, action: GmAction) -> oneshot::Receiver<GmReply> {
        let (reply, answer) = oneshot::channel();
        self.z
            .inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
            .unwrap();
        self.tick_after(Duration::from_millis(33));
        answer
    }

    fn pending(&self) -> bool {
        self.z.instance.player(self.id).unwrap().transfer_pending()
    }

    /// The layers of the `L_LunaskarKingdom` cell under `at`, whole cm.
    fn lunaskar_layers(&self, at: Vec3) -> Vec<i32> {
        self.grids
            .level(common::LUNASKAR_LEVEL)
            .unwrap()
            .grid()
            .layers_at(f64::from(at.x), f64::from(at.y))
            .unwrap()
            .iter()
            .collect()
    }

    fn tick_after(&mut self, elapsed: Duration) {
        self.z.clock.advance(elapsed);
        self.z.instance.tick(self.z.clock.now());
    }

    fn send(&mut self, msg: TcpMessage) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.z.character,
                admission: self.z.admission,
                msg,
            })
            .unwrap();
        self.tick_after(Duration::from_millis(33));
    }

    /// World's GM order `action` and one tick; the instance's answer.
    fn gm(&mut self, action: GmAction) -> GmReply {
        let (reply, mut answer) = oneshot::channel();
        self.z
            .inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
            .unwrap();
        self.tick_after(Duration::from_millis(33));
        answer.try_recv().unwrap()
    }

    fn position(&self) -> Vec3 {
        self.z
            .instance
            .unit(UnitRef::Player(self.id))
            .unwrap()
            .position
    }

    /// The layers of the Dorion cell under `at`, whole cm.
    fn layers(&self, at: Vec3) -> Vec<i32> {
        self.grids
            .level(common::DORION_LEVEL)
            .unwrap()
            .grid()
            .layers_at(f64::from(at.x), f64::from(at.y))
            .unwrap()
            .iter()
            .collect()
    }

    /// The surface `at` stands on: its height less the player's half height, which must be a
    /// layer of the cell under it.
    fn surface(&self, at: Vec3) -> i32 {
        let surface = at.z - PLAYER_HALF_HEIGHT_CM;
        #[allow(clippy::cast_possible_truncation, reason = "whole cm")]
        let whole = surface as i32;
        #[allow(clippy::cast_precision_loss, reason = "whole cm below 2^24")]
        let exact = whole as f32 == surface;
        assert!(exact, "{at}: {surface} is no whole cm");
        let layers = self.layers(at);
        assert!(layers.contains(&whole), "{at}: {whole} not in {layers:?}");
        whole
    }

    /// The s2c 0x05 transforms the player's client got since the last call.
    async fn transforms(&mut self) -> Vec<ActorInitTransform> {
        self.z
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|m| match m {
                TcpMessage::ActorInitTransform(t) => Some(t),
                _ => None,
            })
            .collect()
    }

    /// The s2c 0x38 reasons the player's client got since the last call.
    async fn rejects(&mut self) -> Vec<u8> {
        self.z
            .tcp
            .drain()
            .await
            .into_iter()
            .filter_map(|m| match m {
                TcpMessage::TownTeleportReject(r) => Some(r.reject_reason),
                _ => None,
            })
            .collect()
    }
}

fn horizontal(a: Vec3, b: Vec3) -> f32 {
    (a - b).truncate().length()
}

/// One f32 rounding of each coordinate sum of `random_point_within`.
fn rounding(center: Vec3) -> f32 {
    2.0 * center.abs().max_element() * f32::EPSILON
}

#[allow(
    clippy::cast_possible_truncation,
    reason = "the transform carries f32 positions as f64"
)]
fn location(t: &ActorInitTransform) -> Vec3 {
    Vec3::new(
        t.location_x as f32,
        t.location_y as f32,
        t.location_z as f32,
    )
}

/// Eight town returns land within the Karus town's radius, each on a layer of the cell under it and
/// within the radius of the point's ground; the client hears the grounded location.
// covers: tcp:0x05:town_return_request
#[tokio::test]
async fn a_town_return_on_dorion_17_stands_on_the_ground() {
    let mut g = Ground::new(false).await;
    let (center, radius) = (common::KARUS_TOWN, common::KARUS_TOWN_RADIUS);
    let mut landings = Vec::new();
    for _ in 0..8 {
        g.send(TcpMessage::TownReturnRequest(TownReturnRequest {}));
        let landing = g.position();
        assert!(
            horizontal(landing, center) <= radius + rounding(center),
            "{landing}"
        );
        let surface = g.surface(landing);
        #[allow(clippy::cast_precision_loss, reason = "whole cm below 2^24")]
        let rise = (surface as f32 - KARUS_GROUND).abs();
        assert!(
            rise <= radius,
            "{landing}: {rise} cm from the point's ground"
        );
        assert_ne!(landing.z, center.z, "not the point's own height");
        let got = g.transforms().await;
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(
            got[0].actor_kind,
            u8::try_from(facts::TCP_TELEPORT_TOWN_SELECTOR).unwrap()
        );
        assert_eq!(location(&got[0]), landing);
        landings.push(landing);
        g.tick_after(TOWN_RETURN_WINDOW);
    }
    // vacuum guards: eight landings, drawn (not all the same spot)
    assert_eq!(landings.len(), 8);
    assert!(landings.windows(2).any(|w| w[0] != w[1]), "{landings:?}");
}

/// A town revive lands like a town return: on the ground within the town's radius.
#[tokio::test]
async fn a_town_revive_on_dorion_17_stands_on_the_ground() {
    let mut g = Ground::new(false).await;
    let away = common::KARUS_TOWN + Vec3::X * 3000.0;
    let now = g.z.clock.now();
    {
        let player = g.z.instance.player_mut(g.id).unwrap();
        player.unit.position = away;
        player.unit.health = 0;
        player.unit.life = Life::Dead { since: now };
    }
    let mut effects = vec![Effect::Revive {
        player: g.id,
        at: now,
    }];
    g.z.instance.apply(&mut effects);
    // the queued records go out with the next tick
    g.tick_after(Duration::from_millis(33));
    let landing = g.position();
    assert_ne!(landing, away, "revived in town");
    assert!(
        horizontal(landing, common::KARUS_TOWN)
            <= common::KARUS_TOWN_RADIUS + rounding(common::KARUS_TOWN),
        "{landing}"
    );
    let surface = g.surface(landing);
    assert_ne!(landing.z, common::KARUS_TOWN.z);
    let got = g.transforms().await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(location(&got[0]), landing);
    assert!(
        surface > -19_000,
        "vacuum guard: the terrain, never the deep floor"
    );
}

/// A same-zone gate lands on the ground of its arrival point; the other OrcCamp point of the test
/// content lies over a cell of Dorion 17 without a layer and is never drawn.
// covers: tcp:0x05:gate_teleport_request
#[tokio::test]
async fn a_same_zone_gate_on_dorion_17_lands_on_the_ground_and_skips_a_point_without_ground() {
    let mut g = Ground::new(true).await;
    assert!(
        g.grids
            .level(common::DORION_LEVEL)
            .unwrap()
            .grid()
            .layers_at(f64::from(common::ORC_CAMP.x), f64::from(common::ORC_CAMP.y))
            .unwrap()
            .is_empty(),
        "the test's first OrcCamp point lies over no ground"
    );
    let mut landed = 0;
    for _ in 0..6 {
        g.send(TcpMessage::GateTeleportRequest(GateTeleportRequest {
            destination_index: TO_ORC_CAMP,
            gate_guid: AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
        }));
        let landing = g.position();
        let msgs = g.z.tcp.drain().await;
        let got: Vec<ActorInitTransform> = msgs
            .iter()
            .filter_map(|m| match m {
                TcpMessage::ActorInitTransform(t) => Some(t.clone()),
                _ => None,
            })
            .collect();
        let gold = g.z.instance.player(g.id).unwrap().player.gold;
        assert!(
            horizontal(landing, ORC_CAMP_ON_GROUND)
                <= ORC_CAMP_ON_GROUND_RADIUS + rounding(ORC_CAMP_ON_GROUND),
            "{landing} (gold {gold:?}, records {msgs:?})"
        );
        g.surface(landing);
        assert_eq!(got.len(), 1, "{got:?}");
        assert_eq!(got[0].actor_kind, TeleportKind::Gate.selector());
        assert_eq!(location(&got[0]), landing);
        landed += 1;
        g.tick_after(Duration::from_secs(4));
    }
    assert_eq!(landed, 6, "vacuum guard");
}

/// A same-zone gate whose only arrival point lies over a cell without a layer is refused (s2c 0x38
/// [`RejectReason::GateZoneNotServed`]); the player stays and pays nothing.
#[tokio::test]
async fn a_same_zone_gate_whose_only_point_has_no_ground_is_refused() {
    let mut g = Ground::new(false).await;
    let before = g.position();
    g.send(TcpMessage::GateTeleportRequest(GateTeleportRequest {
        destination_index: TO_ORC_CAMP,
        gate_guid: AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
    }));
    assert_eq!(g.position(), before);
    assert_eq!(
        g.z.instance.player(g.id).unwrap().player.gold,
        GOLD,
        "nothing charged"
    );
    assert_eq!(g.rejects().await, [RejectReason::GateZoneNotServed as u8]);
}

/// A GM's move puts the player on the ground under the position (30 m in the air over the Karus
/// town: the terrain under it); a position over a cell without a layer is refused and the player
/// stays.
#[tokio::test]
async fn a_gm_teleport_on_dorion_17_stands_on_the_ground_or_is_refused_over_none() {
    let mut g = Ground::new(false).await;
    let character = g.z.character;
    let high = common::KARUS_TOWN + Vec3::new(500.0, 0.0, 3000.0);
    assert_eq!(
        g.gm(GmAction::Place {
            character,
            position: high,
        }),
        GmReply::Done
    );
    let landing = g.position();
    assert_eq!(landing, high.with_z(KARUS_GROUND + PLAYER_HALF_HEIGHT_CM));
    assert_eq!(g.surface(landing), -289, "vacuum guard: the layer was read");
    let got = g.transforms().await;
    assert_eq!(got.len(), 1, "{got:?}");
    assert_eq!(location(&got[0]), landing);
    // Over no ground: refused, not moved.
    assert_eq!(
        g.gm(GmAction::Place {
            character,
            position: common::ORC_CAMP,
        }),
        GmReply::TransferRefused {
            reason: "no ground at the position"
        }
    );
    assert_eq!(g.position(), landing);
    assert!(g.transforms().await.is_empty());
}

/// Without ground data (the test content of every other test) the old behaviour stays: a town
/// return keeps the town point's height. The Dorion grid is what changes it.
#[tokio::test]
async fn without_ground_data_a_town_return_keeps_the_points_height() {
    let mut z = zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await;
    let id = z.instance.player_id(z.character).unwrap();
    z.tcp.drain().await;
    z.inbound
        .try_send(InstanceInput::Tcp {
            character: z.character,
            admission: z.admission,
            msg: TcpMessage::TownReturnRequest(TownReturnRequest {}),
        })
        .unwrap();
    z.clock.advance(Duration::from_millis(33));
    z.instance.tick(z.clock.now());
    let landing = z.instance.unit(UnitRef::Player(id)).unwrap().position;
    assert!(
        horizontal(landing, common::KARUS_TOWN)
            <= common::KARUS_TOWN_RADIUS + rounding(common::KARUS_TOWN)
    );
    assert_eq!(landing.z, common::KARUS_TOWN.z);
}

/// P9-310: a gate into another zone (LunaskarKingdom) arrives on the ground of the destination's level:
/// World is asked for the transfer, and the final save holds a spot within the town point's radius on a
/// layer of the 2026-12-17 `L_LunaskarKingdom` cell under it, not at the point's own height.
// covers: tcp:0x05:gate_teleport_request
#[tokio::test]
async fn a_gate_into_another_zone_on_17_arrives_on_the_ground_of_its_level() {
    let port = Arc::new(Recorder::default());
    let mut g = Ground::with(false, grids_17(), port.clone()).await;
    g.send(TcpMessage::GateTeleportRequest(GateTeleportRequest {
        destination_index: TO_LUNASKAR,
        gate_guid: AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
    }));
    let requests = port.requests();
    assert_eq!(requests.len(), 1, "World is asked");
    assert_eq!(requests[0].zone, ZoneId(common::LUNASKAR));
    assert_eq!(requests[0].kind, TransferKind::Zone);
    let (center, radius) = (common::LUNASKAR_TOWN, common::LUNASKAR_TOWN_RADIUS);
    let at = g.arrival();
    assert!(horizontal(at, center) <= radius + rounding(center), "{at}");
    let surface = at.z - PLAYER_HALF_HEIGHT_CM;
    assert_eq!(surface.fract(), 0.0, "{at}: whole cm");
    #[allow(clippy::cast_possible_truncation, reason = "whole cm")]
    let whole = surface as i32;
    let layers = g.lunaskar_layers(at);
    assert!(layers.contains(&whole), "{at}: {whole} not in {layers:?}");
    assert!(
        (surface - LUNASKAR_GROUND).abs() <= radius,
        "{at}: within the radius of the point's ground"
    );
    assert_ne!(at.z, center.z, "not the point's own height");
}

/// P9-310: a gate into another zone whose town points have no ground in the destination's level (here
/// `L_LunaskarKingdom` given Dorion's grid, which does not reach them) is refused with s2c 0x38
/// [`RejectReason::GateZoneNotServed`]: World is asked nothing and nothing is charged.
#[tokio::test]
async fn a_gate_into_another_zone_without_ground_at_its_points_is_refused() {
    let mut grids = grids_17();
    let dorion = grids.level(common::DORION_LEVEL).unwrap().grid().clone();
    grids.insert(common::LUNASKAR_LEVEL, dorion, 35.0).unwrap();
    assert!(
        grids
            .player_placed(Some(common::LUNASKAR_LEVEL), common::LUNASKAR_TOWN)
            .is_none(),
        "vacuum guard: no ground under Lunaskar's town point"
    );
    let port = Arc::new(Recorder::default());
    let mut g = Ground::with(false, grids, port.clone()).await;
    let before = g.position();
    g.send(TcpMessage::GateTeleportRequest(GateTeleportRequest {
        destination_index: TO_LUNASKAR,
        gate_guid: AnsiString::from_bytes(common::GATE_GUID.as_bytes().to_vec()),
    }));
    assert!(port.requests().is_empty(), "World is asked nothing");
    assert!(!g.pending());
    assert_eq!(g.position(), before);
    assert_eq!(
        g.z.instance.player(g.id).unwrap().player.gold,
        GOLD,
        "nothing charged"
    );
    assert_eq!(g.rejects().await, [RejectReason::GateZoneNotServed as u8]);
}

/// P9-310: a GM's zone transfer to a position over a cell of the destination's level without a layer is
/// refused ("no ground at the position") and World is asked nothing; to a position 30 m above the
/// Lunaskar town point it arrives on the terrain under it.
#[tokio::test]
async fn a_gm_zone_transfer_on_17_is_refused_over_no_ground_and_arrives_on_the_ground() {
    let port = Arc::new(Recorder::default());
    let mut g = Ground::with(false, grids_17(), port.clone()).await;
    assert!(
        g.lunaskar_layers(LUNASKAR_BARE).is_empty(),
        "vacuum guard: no layer there"
    );
    let character = g.z.character;
    let lunaskar = ZoneId(common::LUNASKAR);
    assert_eq!(
        g.gm(GmAction::Transfer {
            character,
            zone: lunaskar,
            position: Some(LUNASKAR_BARE),
        }),
        GmReply::TransferRefused { reason: NO_GROUND }
    );
    assert!(port.requests().is_empty(), "World is asked nothing");
    assert!(!g.pending());
    let high = common::LUNASKAR_TOWN + Vec3::Z * 3000.0;
    assert_eq!(
        g.gm(GmAction::Transfer {
            character,
            zone: lunaskar,
            position: Some(high),
        }),
        GmReply::Done
    );
    assert_eq!(port.requests().len(), 1);
    let at = g.arrival();
    assert!(horizontal(at, high) <= rounding(high), "{at}");
    assert_eq!(at.z, LUNASKAR_GROUND + PLAYER_HALF_HEIGHT_CM, "{at}");
    assert_eq!(
        g.lunaskar_layers(at),
        [1945],
        "vacuum guard: the layer was read"
    );
}

/// P9-310: a GM's move into another channel of the zone to a position over a cell without a layer is
/// refused ("no ground at the position") and World is asked nothing; to a position 30 m above the
/// Karus town it is asked of World and arrives on the terrain under it.
#[tokio::test]
async fn a_gm_channel_move_on_17_is_refused_over_no_ground_and_arrives_on_the_ground() {
    let port = Arc::new(Recorder::default());
    let mut g = Ground::with(false, grids_17(), port.clone()).await;
    g.z.inbound.try_send(two_channels()).unwrap();
    g.tick_after(Duration::from_millis(33));
    let character = g.z.character;
    let channel = ChannelNo::new(2).unwrap();
    assert!(g.layers(common::ORC_CAMP).is_empty(), "vacuum guard");
    assert_eq!(
        g.gm(GmAction::ChannelMove {
            character,
            channel,
            position: common::ORC_CAMP,
        }),
        GmReply::TransferRefused { reason: NO_GROUND }
    );
    assert!(port.requests().is_empty(), "World is asked nothing");
    assert!(!g.pending());
    let high = common::KARUS_TOWN + Vec3::new(500.0, 0.0, 3000.0);
    let mut asked = g.order(GmAction::ChannelMove {
        character,
        channel,
        position: high,
    });
    let requests = port.requests();
    assert_eq!(requests.len(), 1, "World is asked");
    assert_eq!(requests[0].kind, TransferKind::GmChannelMove);
    assert!(asked.try_recv().is_err(), "answered with World's answer");
    let at = g.arrival();
    assert_eq!(at, high.with_z(KARUS_GROUND + PLAYER_HALF_HEIGHT_CM));
    assert_eq!(g.surface(at), -289, "vacuum guard: the layer was read");
}
