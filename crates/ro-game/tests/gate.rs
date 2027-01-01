//! The gate use (plan Phase 2 Task 27; R-05, R-12; K122 G1–G8, K126, K113 Q7 as amended by K129).
//!
//! - **Request.** c2s 0x05/0x03 names the gate by its GUID and the destination by its index in the
//!   gate's menu (`destination_index`, 5 of 5 accepted captured requests).
//! - **Checks, in K122's order.** Nation (s2c 0x38 Err-10), served zone (s2c 0x38 Err-11), click
//!   distance (a violation, no answer), level range (a violation, no answer), gold (always passes in
//!   Phase 2; the cost is logged, never deducted).
//! - **Same zone.** `teleport_within_zone` with the gate kind: s2c 0x05 with selector 1 at a spot
//!   within the RandomRadius of the destination's arrival point.
//! - **Another zone.** The zone transfer is asked of World through the transfer port, with the
//!   arrival spot drawn at a town point of the player's nation in the destination zone.
//!
//! - **Gold (Phase 3 Task 23, K113 Q7 → K129).** A cost the balance does not cover is answered with
//!   `Client_GateTeleportCostError(finalCost)` and nothing moves; the cost is charged once, as a
//!   Consume, on the landing of a same-zone gate or on World's issued transfer, and the client hears
//!   `ChangeGoldClinetSend(Type 1, cost, balance)`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "gate/floors.rs"]
mod floors;
#[path = "gate/punished.rs"]
mod punished;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusHandle};
use ro_game::effect::Effect;
use ro_game::gm::{GmAction, GmOrder, GmReply, GmTarget};
use ro_game::instance::{ActorIdRange, InstanceInput};
use ro_game::item::Counterpart;
use ro_game::persist::{PersistHandle, PersistJob};
use ro_game::player::money::{
    self, GoldReason, MoneyError, MoneyPolicy, gain_gold, has_gold, lose_gold,
};
use ro_game::teleport::{RejectReason, TeleportKind};
use ro_game::unit::PlayerId;
use ro_game::world::{
    HomePlace, RoomKey, RoomPlace, RoomSeat, TransferAnswer, TransferPort, TransferRefusal,
    TransferRequest,
};
use ro_game::zone::world_actors::ZoneSetup;
use ro_net_ue::NetGuidCache;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ELogWindowTypeGroup, ENativeSystemMessageType, EPlayerStateMessageType};
use ro_protocol::rep::FieldMask;
use ro_protocol::tcp::GateTeleportRequest;
use ro_protocol::text::AnsiString;
use ro_protocol::udp::SocialGameStateCRep;
use ro_util::{CharacterId, Clock, Gold, ZoneId};
use std::collections::BTreeSet;
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::oneshot;
use zone_join::Zone;

const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;

/// The menu indices of the test gate (`common::GATE_MENU`).
const TO_LUNASKAR: u8 = 0;
const TO_ORC_CAMP: u8 = 1;
const TO_HADDAR: u8 = 2;
const TO_PROTEAN: u8 = 3;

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

/// A transfer port that serves `served` and records the requests.
#[derive(Debug, Default)]
struct Recorder {
    served: BTreeSet<ZoneId>,
    requests: Mutex<Vec<TransferRequest>>,
}

impl TransferPort for Recorder {
    fn serves(&self, zone: ZoneId) -> bool {
        self.served.contains(&zone)
    }

    fn request(&self, request: TransferRequest) {
        self.requests.lock().unwrap().push(request);
    }
}

/// The gold the test player carries: ten gate costs.
const GOLD: Gold = Gold(10 * common::GATE_COST);

/// The first player of the zone (a level-1 Karus warrior at the Karus town, 10 m from the gate)
/// with [`GOLD`]; the persistence jobs of the instance (no writer: the test reads them).
struct Gates {
    z: Zone,
    id: PlayerId,
    port: Arc<Recorder>,
    metrics: PrometheusHandle,
    jobs: tokio::sync::mpsc::Receiver<PersistJob>,
}

impl Gates {
    async fn new() -> Self {
        let content = common::content_builder(common::dorion())
            .with_premiums()
            .build()
            .unwrap();
        Self::with(content).await
    }

    /// [`Gates::new`] in an instance with `content`.
    async fn with(content: ro_content::Content) -> Self {
        let port = Arc::new(Recorder {
            served: [ZoneId(common::DORION), ZoneId(common::LUNASKAR)].into(),
            requests: Mutex::default(),
        });
        let recorder = PrometheusBuilder::new().build_recorder();
        let metrics = recorder.handle();
        let edit_port = port.clone();
        let (persist, jobs) = PersistHandle::unattached(std::num::NonZeroUsize::new(64).unwrap());
        let mut z = zone_join::zone_with_player_using(
            setup(),
            FIRST_ACTOR_ID,
            START_MS,
            Some(&recorder),
            move |deps| {
                deps.session.transfers = edit_port;
                deps.session.content = Arc::new(content);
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
            port,
            metrics,
            jobs,
        }
    }

    /// Sends the gate request and runs one tick.
    fn request(&mut self, destination_index: u8, guid: &str) {
        self.z
            .inbound
            .try_send(InstanceInput::Tcp {
                character: self.z.character,
                admission: self.z.admission,
                msg: TcpMessage::GateTeleportRequest(GateTeleportRequest {
                    destination_index,
                    gate_guid: AnsiString::from_bytes(guid.as_bytes().to_vec()),
                }),
            })
            .unwrap();
        self.tick();
    }

    fn tick(&mut self) {
        self.tick_after(Duration::from_millis(33));
    }

    /// World's GM order `action` (`InstanceInput::Gm`) and one tick; the instance's answer.
    fn gm(&mut self, action: GmAction) -> GmReply {
        let (reply, mut answer) = oneshot::channel();
        self.z
            .inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
            .unwrap();
        self.tick();
        answer.try_recv().unwrap()
    }

    /// World's refusal of a transfer to `zone` and one tick.
    fn refusal(&mut self, zone: ZoneId) {
        self.refused_for(zone, TransferRefusal::ChannelsFull);
    }

    /// World's refusal `refusal` of a transfer to `zone` and one tick.
    fn refused_for(&mut self, zone: ZoneId, refusal: TransferRefusal) {
        self.z
            .inbound
            .try_send(InstanceInput::Transfer(Box::new(TransferAnswer {
                character: self.z.character,
                admission: self.z.admission,
                zone,
                outcome: Err(refusal),
            })))
            .unwrap();
        self.tick();
    }

    fn pending(&self) -> bool {
        self.z.instance.player(self.id).unwrap().transfer_pending()
    }

    /// Advances the clock by `elapsed`, then runs one tick.
    fn tick_after(&mut self, elapsed: Duration) {
        self.z.clock.advance(elapsed);
        self.z.instance.tick(self.z.clock.now());
    }

    fn requests(&self) -> Vec<TransferRequest> {
        self.port.requests.lock().unwrap().clone()
    }

    fn gold(&self) -> Gold {
        self.z.instance.player(self.id).unwrap().player.gold
    }

    /// The gold amounts of the item transactions queued since the last call (a gate cost is a
    /// Consume, written behind), each answered as committed (a dropped answer is a lost writer,
    /// which disconnects the player, K145).
    fn charged(&mut self) -> Vec<i64> {
        let mut out = Vec::new();
        while let Ok(job) = self.jobs.try_recv() {
            if let PersistJob::ItemTxn(job) = job {
                out.push(job.record.gold.map_or(0, |g| g.delta.get()));
                job.done.send(Ok(())).unwrap();
            }
        }
        out
    }

    /// World's issued transfer to Lunaskar and one tick.
    fn issue(&mut self) {
        let address = std::net::SocketAddrV4::new(std::net::Ipv4Addr::new(203, 0, 113, 42), 2000);
        self.z
            .inbound
            .try_send(InstanceInput::Transfer(Box::new(TransferAnswer {
                character: self.z.character,
                admission: self.z.admission,
                zone: ZoneId(common::LUNASKAR),
                outcome: Ok(ro_game::world::TransferIssued {
                    hash: ro_util::credential::TeleportHash::new(
                        "0123ABCD-4567EF01-89ABCDEF-01234567".to_owned(),
                    ),
                    zone: ZoneId(common::LUNASKAR),
                    channel: ro_game::world::ChannelNo::new(1).unwrap(),
                    wire_zone: ZoneId(common::LUNASKAR),
                    address,
                }),
            })))
            .unwrap();
        self.tick();
    }

    fn violations(&self) -> f64 {
        self.count("unexpected_message")
    }

    /// `ro_violations_total{kind}`.
    fn count(&self, kind: &str) -> f64 {
        self.metrics
            .render()
            .lines()
            .find(|l| {
                l.starts_with("ro_violations_total") && l.contains(&format!("kind=\"{kind}\""))
            })
            .and_then(|l| l.rsplit(' ').next())
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.0)
    }

    fn place(&mut self, at: Vec3) {
        self.z.instance.player_mut(self.id).unwrap().unit.position = at;
    }

    /// What the player's TCP connection got.
    async fn answers(&mut self) -> Vec<TcpMessage> {
        self.z.tcp.drain().await
    }
}

/// The s2c 0x38 refusal with `reason`, and nothing else.
fn refused(got: &[TcpMessage], reason: RejectReason) {
    match got {
        [TcpMessage::TownTeleportReject(reject)] => {
            assert_eq!(reject.reject_reason, reason as u8);
        }
        other => panic!("expected one s2c 0x38, got {other:?}"),
    }
}

#[tokio::test]
async fn gate_in_range_with_level_starts_the_transfer() {
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    let requests = g.requests();
    assert_eq!(
        requests,
        [TransferRequest {
            character: g.z.character,
            admission: g.z.admission,
            zone: ZoneId(common::LUNASKAR),
            channel: None,
            kind: ro_game::world::TransferKind::Zone,
        }]
    );
    let placed = g.z.instance.player(g.id).unwrap();
    assert!(placed.transfer_pending());
    // The player stays where it is until World answers; nothing is sent yet.
    assert!(g.answers().await.is_empty());
    // A second click while the transfer is under way asks nothing more.
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 1);
    assert_eq!(g.violations(), 0.0);
}

/// A member of a room leaves it by the room's ways, which count the leave (K226 (3)), not through a gate.
#[tokio::test]
async fn a_member_of_a_room_uses_no_gate_into_another_zone() {
    let mut g = Gates::new().await;
    let home = HomePlace {
        zone: ZoneId(common::DORION),
        channel: None,
        place: RoomPlace {
            position: Vec3::ZERO,
            rotation_yaw: 0.0,
        },
    };
    g.z.instance.player_mut(g.id).unwrap().room = Some(RoomSeat {
        run: ro_db::EventRoomRunId(5),
        key: RoomKey {
            zone: ZoneId(common::DORION),
            room: 3,
        },
        event: ro_util::EventId(-12),
        room_type: ro_protocol::enums::RoomType::Event,
        team: None,
        home,
    });
    g.request(TO_LUNASKAR, common::GATE_GUID);
    refused(&g.answers().await, RejectReason::GateZoneNotServed);
    assert!(g.requests().is_empty());
}

#[tokio::test]
async fn too_far_click_is_refused_and_recorded() {
    let mut g = Gates::new().await;
    // 25.01 m from the gate: beyond its ClickDistance of 2500 cm.
    g.place(common::GATE + Vec3::new(0.0, 2501.0, 0.0));
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert!(g.requests().is_empty());
    assert!(g.answers().await.is_empty(), "no answer");
    assert_eq!(g.violations(), 1.0);
    // At exactly the ClickDistance it is within reach.
    g.place(common::GATE + Vec3::new(0.0, 2500.0, 0.0));
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 1);
    assert_eq!(g.violations(), 1.0);
}

/// The official answer to a level-range refusal (official session 2, frames 20901 → 20903, 17 ms
/// later): s2c 0x27/0x15 `write_log_from_server`, an error line of the status log with the text
/// the server renders from the destination's level range, and nothing else.
fn level_text(got: &[TcpMessage], minimum: i32, maximum: i32) {
    let [TcpMessage::WriteLogFromServer(line)] = got else {
        panic!("expected one s2c 0x27/0x15, got {got:?}");
    };
    assert_eq!(line.message_type, EPlayerStateMessageType::ErrorMsg);
    assert_eq!(
        line.log_text.to_str().unwrap(),
        format!(
            "You are not allowed to enter this gate at your current level Min={minimum} / Max={maximum}"
        )
    );
    assert_eq!(
        line.system_message_type,
        u8::from(ENativeSystemMessageType::Error)
    );
    assert!(!line.reset_pvp);
    assert_eq!(
        line.log_window_type_group,
        u8::from(ELogWindowTypeGroup::Status)
    );
}

#[tokio::test]
async fn level_outside_range_is_refused() {
    let mut g = Gates::new().await;
    // Haddar needs level 59; the player is level 1.
    g.request(TO_HADDAR, common::GATE_GUID);
    assert!(g.requests().is_empty());
    level_text(&g.answers().await, 59, 85);
    // The refusal stays a recorded violation too.
    assert_eq!(g.violations(), 1.0);
    let placed = g.z.instance.player(g.id).unwrap();
    assert!(!placed.transfer_pending());
    // Above the destination's MaxLevel (85) too (review M-8).
    g.z.instance.player_mut(g.id).unwrap().level = 86;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert!(g.requests().is_empty());
    level_text(&g.answers().await, 1, 85);
    assert_eq!(g.violations(), 2.0);
    // At MaxLevel it goes.
    g.z.instance.player_mut(g.id).unwrap().level = 85;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 1);
}

#[tokio::test]
async fn a_gate_the_gold_does_not_cover_neither_travels_nor_charges() {
    let mut g = Gates::new().await;
    // One gold short of the cost (K113 Q7 → K129): refused, never clamped.
    g.z.instance.player_mut(g.id).unwrap().gold = Gold(common::GATE_COST - 1);
    let at = g.z.instance.player(g.id).unwrap().player.unit.position;
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    g.request(TO_LUNASKAR, common::GATE_GUID);
    let placed = g.z.instance.player(g.id).unwrap();
    assert_eq!(placed.player.unit.position, at, "it stays");
    assert!(!placed.transfer_pending());
    assert!(g.requests().is_empty(), "World is not asked");
    assert_eq!(g.gold(), Gold(common::GATE_COST - 1));
    assert!(g.charged().is_empty(), "nothing charged");
    // Not a violation: the client cannot know the cost check's outcome. The answer is the UDP
    // `Client_GateTeleportCostError` (this player has no UDP session: `shop.rs` checks it on the
    // wire).
    assert_eq!(g.violations(), 0.0);
    assert!(g.answers().await.is_empty(), "no TCP answer");
}

/// `getGateCostFinal` `0x14557F040` (K141) holds a gate's cost to 100,000, after the discount too:
/// 200,000 and 150,000 (25 % less) both cost that.
#[tokio::test]
async fn a_gate_costs_at_most_100_000() {
    let mut g = Gates::new().await;
    let mut asked = 0;
    for premium in [None, Some(3)] {
        g.z.instance.player_mut(g.id).unwrap().premiums = own(premium);
        // In reach again (the last use moved the player).
        g.z.instance.player_mut(g.id).unwrap().unit.position = common::GATE;
        g.z.instance.player_mut(g.id).unwrap().gold = Gold(99_999);
        g.request(0, common::DEAR_GATE_GUID);
        assert!(g.charged().is_empty(), "one short");
        g.z.instance.player_mut(g.id).unwrap().gold = Gold(100_001);
        g.request(0, common::DEAR_GATE_GUID);
        assert_eq!(g.charged(), [-100_000]);
        assert_eq!(g.gold(), Gold(1));
        asked += 1;
    }
    assert_eq!(asked, 2, "vacuum guard");
}

/// The premiums of an account whose active one is `kind`, if any, for another hour.
fn own(kind: Option<i16>) -> ro_game::premium::Premiums {
    let rows = kind.map(|premium_type| ro_db::AccountPremium {
        premium_type,
        active_server: 0,
        expires_at: jiff::Timestamp::from_second(START_MS / 1000 + 3600).unwrap(),
        is_active: true,
    });
    ro_game::premium::Premiums::from_stored(
        rows.as_slice(),
        START_MS / 1000,
        ro_game::server_number::ServerNumber::DEVELOPMENT,
    )
}

/// Phase 4 Task 14: the active premium's teleport discount (`getGateCostFinal` `0x14557F040`):
/// 1000 less 25 % with a Farm premium; that price is asked for and charged.
#[tokio::test]
async fn a_premium_lowers_the_gate_cost() {
    const COST: i64 = common::GATE_COST - common::GATE_COST / 4;
    let mut g = Gates::new().await;
    g.z.instance.player_mut(g.id).unwrap().premiums = own(Some(3));
    g.z.instance.player_mut(g.id).unwrap().gold = Gold(COST - 1);
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    assert_eq!(g.gold(), Gold(COST - 1), "one short of the lowered cost");
    assert!(g.charged().is_empty());
    g.z.instance.player_mut(g.id).unwrap().gold = Gold(COST);
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    assert_eq!(g.charged(), [-COST]);
    assert_eq!(g.gold(), Gold(0));
}

/// Phase 6 Tasks 10 and 12 (audit A-4, P9-317): the clan's discount (`MarketDiscountBonusPercent`) is added
/// to the premium's percent (`getGateCostFinal` `0x14557F040`): 1000 less 10 % alone, less 35 % beside a
/// Farm premium's 25 %; that price is asked for and charged.
#[tokio::test]
async fn the_clan_discount_lowers_the_gate_cost_beside_the_premium() {
    let mut cases = 0;
    for (premium, cost) in [
        (None, common::GATE_COST - common::GATE_COST / 10),
        (Some(3), common::GATE_COST - common::GATE_COST * 35 / 100),
    ] {
        let mut g = Gates::new().await;
        let player = g.z.instance.player_mut(g.id).unwrap();
        player.premiums = own(premium);
        player.clan_bonuses = ro_game::player::stats::ClanBonuses {
            discount_percent: 10,
            ..ro_game::player::stats::ClanBonuses::default()
        };
        player.gold = Gold(cost - 1);
        g.request(TO_ORC_CAMP, common::GATE_GUID);
        assert_eq!(g.gold(), Gold(cost - 1), "one short of the lowered cost");
        assert!(g.charged().is_empty());
        g.z.instance.player_mut(g.id).unwrap().gold = Gold(cost);
        g.request(TO_ORC_CAMP, common::GATE_GUID);
        assert_eq!(g.charged(), [-cost], "premium {premium:?}");
        assert_eq!(g.gold(), Gold(0));
        cases += 1;
    }
    assert_eq!(cases, 2, "vacuum guard");
}

#[tokio::test]
async fn a_gate_cost_is_charged_once_and_never_for_a_refused_transfer() {
    // A gate into the player's own zone: charged once, on the landing.
    let mut g = Gates::new().await;
    let at = g.z.instance.player(g.id).unwrap().player.unit.position;
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    assert_ne!(
        g.z.instance.player(g.id).unwrap().player.unit.position,
        at,
        "teleported"
    );
    assert_eq!(g.gold(), Gold(GOLD.0 - common::GATE_COST));
    assert_eq!(g.charged(), [-common::GATE_COST], "one Consume of the cost");
    for _ in 0..3 {
        g.tick();
    }
    assert!(g.charged().is_empty(), "never twice");
    assert_eq!(g.gold(), Gold(GOLD.0 - common::GATE_COST));

    // A gate into another zone: nothing at the request (World may refuse it). The charge on
    // World's issued transfer needs a joined UDP session (`udp_join.rs`,
    // `an_issued_transfer_sends_teleport_user_succes_then_leaves_with_the_destination_saved`):
    // this player has none, so the issued transfer cannot be sent and costs nothing either.
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(
        g.gold(),
        GOLD,
        "a transfer World may refuse costs nothing yet"
    );
    assert!(g.charged().is_empty());
    g.issue();
    assert!(!g.pending());
    assert_eq!(g.gold(), GOLD);
    assert!(g.charged().is_empty());

    // A transfer World refuses costs nothing.
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    g.refusal(ZoneId(common::LUNASKAR));
    assert_eq!(g.gold(), GOLD);
    assert!(g.charged().is_empty());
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

/// P9-401: a GUID the level does not know (17.0.1 changed 20 of them) is never silent: it is answered with
/// s2c 0x38 [`RejectReason::GateUnknown`] ("[Err-15]", our code, guessed) and logged at `warn` with the
/// GUID and the level, so a gate that does not work can be found in the log; the Low violation stays.
#[tokio::test]
async fn unknown_gate_guid_is_refused() {
    let mut g = Gates::new().await;
    let log = Captured::default();
    {
        let _guard = log.install();
        g.request(TO_LUNASKAR, "FFFFFFFF-FFFFFFFF-FFFFFFFF-FFFFFFFF");
    }
    refused(&g.answers().await, RejectReason::GateUnknown);
    // Not ASCII: no gate has such a GUID.
    g.request(TO_LUNASKAR, "Ğ");
    refused(&g.answers().await, RejectReason::GateUnknown);
    assert!(g.requests().is_empty());
    assert_eq!(g.violations(), 2.0);
    assert_eq!(g.count("malformed_packet"), 0.0);
    assert_eq!(RejectReason::GateUnknown as u8, 15);
    let text = log.text();
    // The gate's own line; the violation record repeats the text in its `detail` field under its own target.
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| {
            l.contains("ro_game::teleport::gate:")
                && l.contains("gate request names no gate of the level")
        })
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    assert!(lines[0].contains("WARN"), "{}", lines[0]);
    for field in [
        "gate_guid=FFFFFFFF-FFFFFFFF-FFFFFFFF-FFFFFFFF",
        "level=",
        "character_id=",
    ] {
        assert!(lines[0].contains(field), "{field}: {}", lines[0]);
    }
}

// covers: tcp:0x05:gate_teleport_request
#[tokio::test]
async fn a_destination_index_outside_the_menu_is_malformed() {
    // Controller ruling (Task 27 concern 1, review I-1): a stock client builds the menu from the
    // same GateListName, so an index outside it is malformed: one Medium violation, no answer.
    let mut g = Gates::new().await;
    g.request(
        u8::try_from(common::GATE_MENU.len()).unwrap(),
        common::GATE_GUID,
    );
    g.request(u8::MAX, common::GATE_GUID);
    assert!(g.requests().is_empty());
    assert!(g.answers().await.is_empty(), "no answer");
    assert_eq!(g.count("malformed_packet"), 2.0);
    assert_eq!(g.violations(), 0.0);
    // The last entry of the menu is a destination.
    g.request(
        u8::try_from(common::GATE_MENU.len() - 1).unwrap(),
        common::GATE_GUID,
    );
    assert_eq!(g.count("malformed_packet"), 2.0);
}

#[tokio::test]
async fn other_nation_and_unserved_zone_are_refused_with_their_codes() {
    let mut g = Gates::new().await;
    // Protean is not served here: s2c 0x38 Err-11.
    g.request(TO_PROTEAN, common::GATE_GUID);
    refused(&g.answers().await, RejectReason::GateZoneNotServed);
    // An Elmorad player at the Karus gate: s2c 0x38 Err-10, checked first.
    g.z.instance.player_mut(g.id).unwrap().nation = ro_content::Nation::Elmorad;
    g.request(TO_PROTEAN, common::GATE_GUID);
    refused(&g.answers().await, RejectReason::GateOtherNation);
    assert!(g.requests().is_empty());
    assert_eq!(g.violations(), 0.0, "refusals, not violations");
    assert_eq!(RejectReason::GateOtherNation as u8, 10);
    assert_eq!(RejectReason::GateZoneNotServed as u8, 11);
}

/// Phase 5 Task 5b: Lunaskar's entry closed (`content.zone_entry_closed`), as a dungeon or an event arena is
/// until its Phase 7 task. A player's gate into it is refused like an unserved zone (s2c 0x38 Err-11, ours:
/// the official server has no gate into such a zone), World is asked nothing and nothing is charged; a full GM
/// passes the same gate. The plan named it `a_closed_zone_refuses_a_gate_and_a_teleport`, but the gate is
/// the only player-made cross-zone move today; Phase 6's Summon and Recall bring the next one, which World
/// must check (`docs/data/tables/zone_entry_closed.md`, the Phase 5 close audit B-14 and B-15).
#[tokio::test]
async fn a_closed_zone_refuses_a_gate() {
    let closed = || {
        common::content_builder(common::dorion())
            .with_premiums()
            .closed_zone(ZoneId(common::LUNASKAR), "Phase 7 Task 11a")
            .build()
            .unwrap()
    };
    let mut g = Gates::with(closed()).await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    refused(&g.answers().await, RejectReason::GateZoneNotServed);
    assert!(g.requests().is_empty(), "World is not asked");
    assert!(!g.pending());
    assert_eq!(g.gold(), GOLD, "nothing is charged");
    assert!(g.charged().is_empty());
    assert_eq!(g.violations(), 0.0, "a refusal, not a violation");
    // a destination inside the player's own zone is no entry into another zone: not refused
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    assert!(g.requests().is_empty());
    assert!(
        !g.answers()
            .await
            .iter()
            .any(|m| matches!(m, TcpMessage::TownTeleportReject(_)))
    );
    // the same gate takes a full GM in
    let mut g = Gates::with(closed()).await;
    g.z.instance.player_mut(g.id).unwrap().authority =
        ro_game::player::Authority::AuthorityGameMaster;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 1, "a GM goes in");
    assert!(g.pending());
    // vacuum guard: without the row the player goes in too
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 1);
}

/// Phase 5 Task 5b: a GM's order moves a player into a closed zone (K219 (2): "a closed zone is reached only
/// by a GM"), as into an open one: the pending zone transfer of a gate, asked of World.
#[tokio::test]
async fn a_gm_reaches_a_closed_zone() {
    let content = common::content_builder(common::dorion())
        .with_premiums()
        .closed_zone(ZoneId(common::LUNASKAR), "Phase 7 Task 11a")
        .build()
        .unwrap();
    assert!(content.zones.is_entry_closed(ZoneId(common::LUNASKAR)));
    let mut g = Gates::with(content).await;
    let character = g.z.character;
    for position in [None, Some(common::LUNASKAR_ELMORAD_TOWN)] {
        if position.is_some() {
            g.refusal(ZoneId(common::LUNASKAR));
            assert!(!g.pending(), "World's refusal ends the first transfer");
        }
        assert_eq!(
            g.gm(GmAction::Transfer {
                character,
                zone: ZoneId(common::LUNASKAR),
                position,
            }),
            GmReply::Done,
            "{position:?}"
        );
        assert!(g.pending());
    }
    let requests = g.requests();
    assert_eq!(requests.len(), 2);
    assert!(requests.iter().all(
        |r| r.zone == ZoneId(common::LUNASKAR) && r.kind == ro_game::world::TransferKind::Zone
    ));
}

#[tokio::test]
async fn an_all_nations_gate_serves_both_nations() {
    // Review M-1 (R1-M-2): a gate of `Nation::All` is no other nation's gate (K122 G3 refuses only
    // the other nation).
    for nation in [ro_content::Nation::Karus, ro_content::Nation::Elmorad] {
        let mut g = Gates::new().await;
        g.z.instance.player_mut(g.id).unwrap().nation = nation;
        g.request(TO_LUNASKAR, common::ALL_NATIONS_GATE_GUID);
        assert!(g.answers().await.is_empty(), "{nation:?}: no refusal");
        assert_eq!(g.requests().len(), 1, "{nation:?}: World is asked");
        assert!(g.z.instance.player(g.id).unwrap().transfer_pending());
    }
}

#[tokio::test]
async fn an_unanswered_transfer_is_given_up_at_the_timeout() {
    // Review M-5 (R1-M-2): World's answer never comes. The transfer is still under way one
    // millisecond before TRANSFER_ANSWER_TIMEOUT, given up at it, and the next click asks again.
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert!(g.z.instance.player(g.id).unwrap().transfer_pending());
    let timeout = ro_game::teleport::gate::TRANSFER_ANSWER_TIMEOUT;
    g.tick_after(timeout - Duration::from_millis(1));
    assert!(g.z.instance.player(g.id).unwrap().transfer_pending());
    g.tick_after(Duration::from_millis(1));
    assert!(!g.z.instance.player(g.id).unwrap().transfer_pending());
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 2);
}

#[tokio::test]
async fn same_zone_gate_uses_teleport_within_zone() {
    let mut g = Gates::new().await;
    g.request(TO_ORC_CAMP, common::GATE_GUID);
    let placed = g.z.instance.player(g.id).unwrap();
    let landed = placed.player.unit.position;
    // A spot within the RandomRadius of OrcCamp's arrival point (its height kept); one f32
    // rounding of each coordinate sum (spec 6.4) at most (review M-8).
    let rounding = 2.0 * common::ORC_CAMP.abs().max_element() * f32::EPSILON;
    let horizontal = (landed - common::ORC_CAMP).truncate().length();
    assert!(
        horizontal <= common::ORC_CAMP_RADIUS + rounding,
        "{horizontal}"
    );
    assert_eq!(landed.z, common::ORC_CAMP.z);
    // The speed anchor restarts there (Task 22's server-side position set).
    assert_eq!(placed.speed_anchor().position, landed);
    assert!(g.requests().is_empty(), "no zone transfer");
    // The client gets the s2c 0x05 self transform with the gate's selector.
    let got = g.answers().await;
    let transform = got
        .iter()
        .find_map(|m| match m {
            TcpMessage::ActorInitTransform(t) => Some(t),
            _ => None,
        })
        .unwrap();
    assert_eq!(transform.actor_kind, TeleportKind::Gate.selector());
    assert_eq!(TeleportKind::Gate.selector(), 1);
}

#[tokio::test]
async fn money_is_enforced_never_clamped() {
    let g = Gates::new().await;
    let content = common::content();
    let mut player = g.z.instance.player(g.id).unwrap().player.clone();
    assert_eq!(money::POLICY, MoneyPolicy::Enforce);
    player.gold = Gold(500);
    assert_eq!(has_gold(&player, Gold(200), money::POLICY), Ok(Gold(300)));
    assert_eq!(
        has_gold(&player, Gold(501), money::POLICY),
        Err(MoneyError::NotEnoughGold {
            amount: Gold(501),
            spendable: Gold(500)
        })
    );
    // A cost is a Consume of gold with no other side.
    let cost = lose_gold(
        &player,
        Gold(200),
        GoldReason::GateTeleport,
        &content,
        money::POLICY,
    )
    .unwrap();
    assert_eq!(cost.class(), ro_game::item::TxnClass::Consume);
    assert_eq!(cost.gold_delta(), -200);
    assert!(matches!(
        lose_gold(
            &player,
            Gold(501),
            GoldReason::GateTeleport,
            &content,
            money::POLICY
        ),
        Err(MoneyError::NotEnoughGold { .. })
    ));
    // A payment is an exchange with its other side, refused beyond the carry cap.
    let cap = content.mechanics.gold_carry_cap();
    let paid = gain_gold(
        &player,
        Gold(100),
        GoldReason::MonsterDrop,
        Counterpart::Ground,
        &content,
        money::POLICY,
    )
    .unwrap();
    assert_eq!(paid.class(), ro_game::item::TxnClass::Exchange);
    assert_eq!(paid.gold_delta(), 100);
    player.gold = cap;
    assert_eq!(
        gain_gold(
            &player,
            Gold(1),
            GoldReason::MonsterDrop,
            Counterpart::Ground,
            &content,
            money::POLICY
        ),
        Err(MoneyError::AboveCap),
        "no overflow, no clamp"
    );
    assert!(matches!(
        has_gold(&player, Gold(-1), money::POLICY),
        Err(MoneyError::NegativeAmount(_))
    ));
}

#[tokio::test]
async fn a_gm_transfer_starts_the_same_pending_transfer() {
    // Task 29's ZoneTransfer seam (Task 27 fix round 2): World's GM order starts the zone transfer
    // a gate into another zone starts, and is answered once it is queued.
    let mut g = Gates::new().await;
    let lunaskar = ZoneId(common::LUNASKAR);
    let character = g.z.character;
    let transfer = |position| GmAction::Transfer {
        character,
        zone: lunaskar,
        position,
    };
    assert_eq!(
        g.gm(transfer(Some(common::LUNASKAR_ELMORAD_TOWN))),
        GmReply::Done
    );
    assert_eq!(
        g.requests(),
        [TransferRequest {
            character,
            admission: g.z.admission,
            zone: lunaskar,
            channel: None,
            kind: ro_game::world::TransferKind::Zone,
        }]
    );
    assert!(g.pending());
    // It is the gate's pending transfer: a gate click is dropped, a second GM transfer refused.
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert!(matches!(
        g.gm(transfer(None)),
        GmReply::TransferRefused { .. }
    ));
    assert_eq!(g.requests().len(), 1);
    // A character of another instance.
    assert_eq!(
        g.gm(GmAction::Transfer {
            character: CharacterId(character.0 + 1),
            zone: lunaskar,
            position: None,
        }),
        GmReply::NotHere
    );
    assert!(g.answers().await.is_empty(), "nothing to the client yet");
    assert_eq!(g.violations(), 0.0);
}

/// Final re-review N-1 (guessed, registered: a dead player is not moved): a GM's zone transfer of
/// a dead player is answered "the character is dead" and World is asked nothing, whether the
/// player died before the order (compute refuses it) or earlier in the same pass (a GM's kill
/// queued before it; the apply guard drops the start, and the answer waits for that apply). A move
/// that does not happen is never answered done.
#[tokio::test]
async fn a_gm_transfer_of_a_dead_player_is_refused() {
    let lunaskar = ZoneId(common::LUNASKAR);
    let refused = |reply: GmReply| {
        assert_eq!(
            reply,
            GmReply::TransferRefused {
                reason: "the character is dead"
            }
        );
    };
    for same_pass in [false, true] {
        let mut g = Gates::new().await;
        let character = g.z.character;
        let kill = GmAction::Kill {
            target: GmTarget::Player(character),
        };
        let transfer = GmAction::Transfer {
            character,
            zone: lunaskar,
            position: Some(common::LUNASKAR_ELMORAD_TOWN),
        };
        if same_pass {
            let (kill_reply, mut killed) = oneshot::channel();
            let (move_reply, mut moved) = oneshot::channel();
            for (action, reply) in [(kill, kill_reply), (transfer, move_reply)] {
                g.z.inbound
                    .try_send(InstanceInput::Gm(Box::new(GmOrder { action, reply })))
                    .unwrap();
            }
            g.tick();
            assert_eq!(killed.try_recv().unwrap(), GmReply::Done);
            refused(moved.try_recv().unwrap());
        } else {
            assert_eq!(g.gm(kill), GmReply::Done);
            refused(g.gm(transfer));
        }
        assert!(
            g.z.instance.player(g.id).unwrap().player.is_dead(),
            "vacuum guard: the kill killed"
        );
        assert!(g.requests().is_empty(), "same pass {same_pass}");
        assert!(!g.pending(), "same pass {same_pass}");
    }
    // Vacuum guard: alive, the same order starts the transfer.
    let mut g = Gates::new().await;
    let character = g.z.character;
    assert_eq!(
        g.gm(GmAction::Transfer {
            character,
            zone: lunaskar,
            position: Some(common::LUNASKAR_ELMORAD_TOWN),
        }),
        GmReply::Done
    );
    assert_eq!(g.requests().len(), 1);
}

#[tokio::test]
async fn a_gm_transfer_needs_another_zone_and_a_town_point() {
    // The instance's own zone is another channel's move (Task 28's channel change); a zone without
    // a town point of the player's nation (Protean has no level here) has no arrival.
    let mut g = Gates::new().await;
    let character = g.z.character;
    for zone in [common::DORION, common::PROTEAN] {
        assert!(matches!(
            g.gm(GmAction::Transfer {
                character,
                zone: ZoneId(zone),
                position: None,
            }),
            GmReply::TransferRefused { .. }
        ));
    }
    assert!(g.requests().is_empty());
    assert!(!g.pending());
}

#[tokio::test]
async fn a_transfer_answer_for_another_zone_is_dropped() {
    // Review R1-M-3: a late answer to an earlier transfer (given up after the timeout, then another
    // asked) is never applied to the newer one.
    let mut g = Gates::new().await;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    g.refusal(ZoneId(common::PROTEAN));
    assert!(g.pending(), "an answer for Protean");
    assert!(g.answers().await.is_empty());
    g.refusal(ZoneId(common::LUNASKAR));
    assert!(!g.pending());
    refused(&g.answers().await, RejectReason::GateZoneNotServed);
}

/// G-P8-29: World refuses a gate during a database outage. The client's wait ends with the refusal
/// World's other refusals get (s2c 0x38 Err-11), the player stays where it is and pays nothing.
#[tokio::test]
async fn a_gate_refused_for_a_database_outage_ends_the_wait_and_costs_nothing() {
    let mut g = Gates::new().await;
    let at = g.z.instance.player(g.id).unwrap().player.unit.position;
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert!(g.pending(), "vacuum guard: World was asked");
    assert_eq!(g.requests().len(), 1);
    g.refused_for(ZoneId(common::LUNASKAR), TransferRefusal::DatabaseOutage);
    assert!(!g.pending());
    refused(&g.answers().await, RejectReason::GateZoneNotServed);
    let placed = g.z.instance.player(g.id).unwrap();
    assert_eq!(placed.player.unit.position, at, "it stays");
    assert_eq!(g.gold(), GOLD);
    assert!(g.charged().is_empty(), "nothing charged");
    assert_eq!(g.violations(), 0.0, "a refusal, not a violation");
    // The player may try again: World is asked anew.
    g.request(TO_LUNASKAR, common::GATE_GUID);
    assert_eq!(g.requests().len(), 2);
}

#[tokio::test]
async fn a_second_transfer_start_in_one_tick_is_logged_with_its_zone() {
    // Task 27 re-review R2-M-2: two GM transfer orders in one tick both pass compute; apply starts
    // the first and drops the second with a line that names both zones and whether they differ.
    // K177 (residue review): the dropped second order is answered that a transfer is under way,
    // not done.
    let mut g = Gates::new().await;
    let character = g.z.character;
    let (first, mut first_answer) = oneshot::channel();
    let (second, mut second_answer) = oneshot::channel();
    for (zone, reply) in [(common::LUNASKAR, first), (common::PROTEAN, second)] {
        g.z.inbound
            .try_send(InstanceInput::Gm(Box::new(GmOrder {
                action: GmAction::Transfer {
                    character,
                    zone: ZoneId(zone),
                    position: Some(common::LUNASKAR_TOWN),
                },
                reply,
            })))
            .unwrap();
    }
    let log = Captured::default();
    {
        let _guard = log.install();
        g.tick();
    }
    assert_eq!(first_answer.try_recv().unwrap(), GmReply::Done);
    assert_eq!(second_answer.try_recv().unwrap(), GmReply::TransferUnderWay);
    let requests = g.requests();
    assert_eq!(requests.len(), 1);
    assert_eq!(requests[0].zone, ZoneId(common::LUNASKAR));
    let text = log.text();
    let lines: Vec<&str> = text
        .lines()
        .filter(|l| l.contains("zone transfer start dropped"))
        .collect();
    assert_eq!(lines.len(), 1, "{text}");
    for field in [
        format!("zone_id={}", common::PROTEAN),
        format!("pending_zone_id={}", common::LUNASKAR),
        "other_zone=true".to_owned(),
    ] {
        assert!(lines[0].contains(&field), "{field}: {}", lines[0]);
    }
}

/// A stun that holds the player `g` for `seconds`.
fn stun(g: &mut Gates, seconds: u64) {
    let me = ro_game::unit::UnitRef::Player(g.id);
    let buff = ro_game::buff::Buff {
        magic: ro_content::MagicId(1),
        kind: ro_game::buff::BuffType::FREEZE,
        ends_at: g.z.clock.now() + Duration::from_secs(seconds),
        caster: me,
        applied: Default::default(),
        debuff: true,
        speed_percent: 100,
    };
    let mut effects = vec![Effect::ApplyBuff { to: me, buff }];
    g.z.instance.apply(&mut effects);
    let unit = &g.z.instance.player(g.id).unwrap().player.unit;
    assert!(unit.is_frozen(g.z.clock.now()), "vacuum guard");
}

/// What keeps a player from its town keeps it from a gate too (Phase 4 Task 20 M-2; K183).
type Holds = fn(&mut Gates);

const HOLDS: [(&str, Holds, RejectReason); 3] = [
    ("stunned", |g| stun(g, 2), RejectReason::Frozen),
    (
        "hit",
        |g| {
            let now = g.z.clock.now();
            let unit = &mut g.z.instance.player_mut(g.id).unwrap().unit;
            unit.combat.last_damage_taken_at = Some(now);
        },
        RejectReason::Cooldown,
    ),
    (
        "fighting",
        |g| {
            let now = g.z.clock.now();
            let unit = &mut g.z.instance.player_mut(g.id).unwrap().unit;
            unit.combat.last_damage_dealt_at = Some(now);
        },
        RejectReason::RecentDamageDealt,
    ),
];

/// The s2c 0x38 among `got`.
fn reasons(got: &[TcpMessage]) -> Vec<u8> {
    let of = |msg: &TcpMessage| match msg {
        TcpMessage::TownTeleportReject(reject) => Some(reject.reject_reason),
        _ => None,
    };
    got.iter().filter_map(of).collect()
}

#[tokio::test]
async fn a_stunned_or_fighting_player_uses_no_gate() {
    for destination in [TO_LUNASKAR, TO_ORC_CAMP] {
        for (what, hold, reason) in HOLDS {
            let mut g = Gates::new().await;
            hold(&mut g);
            g.answers().await;
            let at = g.z.instance.player(g.id).unwrap().player.unit.position;
            g.request(destination, common::GATE_GUID);
            assert_eq!(reasons(&g.answers().await), [reason as u8], "{what}");
            assert!(!g.pending() && g.requests().is_empty(), "{what}");
            assert_eq!(g.gold(), GOLD, "{what}");
            let now = g.z.instance.player(g.id).unwrap().player.unit.position;
            assert_eq!(now, at, "{what}");
            // After it the gate opens.
            g.tick_after(Duration::from_secs(3));
            g.request(destination, common::GATE_GUID);
            assert!(g.pending() || g.gold() != GOLD, "{what}: later");
        }
    }
}

/// The same holds when it lands in the tick of the request, before it: judged again in apply. A GM's move is
/// not held back.
#[tokio::test]
async fn a_hold_of_the_same_pass_stops_the_gate_but_no_gm() {
    let start = |g: &Gates, is_same_zone: bool, is_gm_order: bool| {
        let unit = ro_game::unit::UnitRef::Player(g.id);
        let points = vec![ro_game::teleport::town::TownPoint {
            center: common::ORC_CAMP,
            radius_cm: 0.0,
        }];
        let at = g.z.clock.now();
        let cost = Gold(common::GATE_COST);
        if is_same_zone {
            Effect::GateTeleport {
                unit,
                points,
                at,
                cost,
            }
        } else {
            Effect::StartTransfer {
                unit,
                zone: ZoneId(common::LUNASKAR),
                points,
                at,
                cost,
                is_gm_order,
            }
        }
    };
    for (what, hold, reason) in HOLDS {
        for is_same_zone in [true, false] {
            let mut g = Gates::new().await;
            hold(&mut g);
            g.answers().await;
            let effect = start(&g, is_same_zone, false);
            g.z.instance.apply(&mut vec![effect]);
            g.tick();
            assert_eq!(reasons(&g.answers().await), [reason as u8], "{what}");
            assert!(!g.pending(), "{what}");
            assert_eq!(g.gold(), GOLD, "{what}");
        }
        let mut g = Gates::new().await;
        hold(&mut g);
        let effect = start(&g, false, true);
        g.z.instance.apply(&mut vec![effect]);
        assert!(g.pending(), "{what}: a GM moves the player");
    }
}
