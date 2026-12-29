//! The harness of the remote actor tests (Phase 2 Task 19, `remote_actors.rs` and
//! `remote_actors_golden.rs`; Phase 2 Task 20's NPC answers in `remote_tcp.rs`): a viewer of a zone
//! TCP login, attached and joined over UDP with the simulated engine client, interest management
//! set up from the `[interest]` tunables and the relevancy facts, test players with actor NetGUIDs,
//! and the decoders of the pawn bunches.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ue_client::{AnyRefs, Client, Delivered, take};
use bytes::Bytes;
use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, LevelActor, LevelSelection, NpcInitSeed, Placement, Rotation, ValueStatus, ZoneLevel,
};
use ro_game::effect::Effect;
use ro_game::instance::{
    ActorIdRange, Instance, InstanceInput, InterestSetup, OpenBudget, UdpAttach,
};
use ro_game::interest::InterestConfig;
use ro_game::player::PlayerActorIds;
use ro_game::unit::{ActorId, PlayerId, UnitRef};
use ro_game::world::AdmissionId;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::udp_join::UdpSession;
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::replication::{ContentObject, NewActor, read_content_block_header, read_new_actor};
use ro_net_ue::{InitialSequences, NetGuid, UeConnection};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::{FieldMask, FieldUpdates, ReplicatedClass};
use ro_protocol::udp::{self, ModularPlayerCharacterCRep};
use ro_protocol::ue::ObjectRef;
use ro_util::{CharacterId, ClientBuild, Clock, ManualClock, NpcId, ZoneId};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::Arc;
use tokio::sync::mpsc;

pub const CLIENT_ID: u8 = 4;
pub const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
pub const LINK: UdpLinkId = UdpLinkId(19);
pub const FIRST_ACTOR_ID: u64 = 9000;
pub const START_MS: i64 = 1_796_000_000_000;
pub const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
pub const NPC_IDS: ActorIdRange = ActorIdRange {
    first: 257,
    last: 8999,
};
/// The interest update period of the tests (the registered 6 ticks, 5 Hz at 30 Hz).
pub const EVERY: usize = 6;
pub const NEAR_NPC: &str = "AgathaQuest";
pub const FAR_NPC: &str = "AltheaPotionMerchant3";
pub const CHAT: &str = "ChatAreaMaradon_2";
pub const WORLD_SETTINGS: &str = "WorldSettings_1";

// ------------------------------------------------------------------------------------------------
// Set-up
// ------------------------------------------------------------------------------------------------

/// The registered `[interest]` values with the cap and the relevant timeout of the test.
pub fn tuning(max_visible: u16, relevant_timeout_ms: u32) -> InterestTuning {
    InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible,
            update_every_ticks: u16::try_from(EVERY).unwrap(),
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms,
        join_classes: vec![
            udp::CHAT_AREA_MARADON_C.name.to_owned(),
            udp::CHAT_AREA_BASE_C.name.to_owned(),
        ],
    }
}

pub fn placed(name: &str, class: &str, npc: Option<i32>, at: Vec3) -> LevelActor {
    LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        placement: Some(Placement {
            location_cm: at,
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: 0.0,
                roll_deg: 0.0,
            },
        }),
    }
}

/// Where the zone TCP login places the viewer (`zone_join`).
pub const VIEWER: Vec3 = Vec3::new(-103_610.0, -2891.0, -56.0);

/// Dorion's level with an NPC 30 m from the viewer, one 200 m away, the chat area 500 m away and
/// the WorldSettings.
pub fn level() -> Content {
    level_builder().build().unwrap()
}

/// The actor ids of the two NPCs: `NPC_IDS` in actor-name order (AgathaQuest, then
/// AltheaPotionMerchant3).
pub const NEAR_NPC_ID: u64 = 257;
pub const FAR_NPC_ID: u64 = 258;

/// The init seed of one of the two NPCs (an s2c 0x03/0x05 entry needs it, Task 38a).
pub fn npc_seed(npc: i32) -> NpcInitSeed {
    let (name, npc_type, selling_group) = match npc {
        7111 => ("[Potion Merchant] Althea", 21, 253),
        7114 => ("[Quest] Agatha", 0, 0),
        _ => panic!("no seed {npc}"),
    };
    NpcInitSeed {
        npc_id: NpcId(npc),
        name: name.to_owned(),
        npc_type,
        selling_group,
        level: 70,
        title: 0,
        box_drop_type: 0,
        maximum_health: 100_000,
        maximum_mana: Some(2000),
        status: ValueStatus::Observed,
    }
}

/// [`level_setup`] with the init seeds of both NPCs.
pub fn seeded_level_setup() -> ZoneSetup {
    let content = level_builder()
        .npc_init_seed(npc_seed(7114))
        .npc_init_seed(npc_seed(7111))
        .build()
        .unwrap();
    ZoneSetup::from_content(
        &content,
        ZoneId(crate::common::DORION),
        1,
        None,
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap()
}

pub fn level_builder() -> ContentBuilder {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(crate::common::dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(crate::common::DORION),
            level_path: LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .level_actor(
            LEVEL,
            placed(
                NEAR_NPC,
                udp::NPC_C.name,
                Some(7114),
                VIEWER + Vec3::X * 3000.0,
            ),
        )
        .level_actor(
            LEVEL,
            placed(
                FAR_NPC,
                udp::NPC_C.name,
                Some(7111),
                VIEWER + Vec3::X * 20_000.0,
            ),
        )
        .level_actor(
            LEVEL,
            placed(
                CHAT,
                udp::CHAT_AREA_MARADON_C.name,
                None,
                VIEWER + Vec3::Y * 50_000.0,
            ),
        )
        .level_actor(
            LEVEL,
            LevelActor {
                placement: None,
                ..placed(WORLD_SETTINGS, udp::WORLD_SETTINGS.name, None, Vec3::ZERO)
            },
        )
}

pub fn level_setup() -> ZoneSetup {
    ZoneSetup::from_content(
        &level(),
        ZoneId(crate::common::DORION),
        1,
        None,
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap()
}

/// Dorion without placed level actors but its WorldSettings.
pub fn empty_setup() -> ZoneSetup {
    ZoneSetup {
        level_actors: Vec::new(),
        ..level_setup()
    }
}

pub struct Harness {
    pub instance: Instance,
    pub inbound: mpsc::Sender<InstanceInput>,
    pub out: mpsc::Receiver<OutboundDatagram>,
    pub clock: Arc<ManualClock>,
    pub client: Client,
    pub character: CharacterId,
    pub viewer: PlayerId,
    /// The channels the client saw open, in order, with the index in `client.delivered`.
    pub opens: Vec<(u32, usize)>,
    /// The most packets in flight the session had after any tick.
    pub max_in_flight: usize,
    /// The links the instance told the endpoint to forget (`OutboundDatagram::Close`), in order:
    /// [`Harness::tick`] drains `out` after every tick, so a close is kept here.
    pub closed: Vec<UdpLinkId>,
    pub next_subject: u64,
    /// The viewer's zone TCP connection and its admission.
    pub tcp: crate::zone_join::TcpClient,
    pub admission: AdmissionId,
    /// World and the repositories of the zone TCP logins (more players: [`Harness::zone_login`]).
    pub world: ro_game::world::WorldHandle,
    pub accounts: Arc<ro_db::MemAccountRepo>,
    pub characters: Arc<ro_db::MemCharacterRepo>,
}

impl Harness {
    /// The viewer of a zone TCP login, attached and joined over UDP, ready to see others.
    pub async fn new(setup: ZoneSetup, tuning: &InterestTuning) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let zone = crate::zone_join::zone_with_player(setup, FIRST_ACTOR_ID, START_MS).await;
        Self::joined(zone, interest)
    }

    /// [`Harness::new`] whose level NPCs are spawned actors for the client (client build 2026-12-17).
    pub async fn with_spawned_npcs(setup: ZoneSetup, tuning: &InterestTuning) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let mut zone =
            crate::zone_join::zone_with_player(empty_setup(), FIRST_ACTOR_ID, START_MS).await;
        zone.instance.set_zone_with_npc_form(setup, true).unwrap();
        Self::joined(zone, interest)
    }

    /// [`Harness::new`] whose level NPCs are placed actors for the client (client build 2026-12-04), whatever
    /// the served build takes them as.
    pub async fn with_placed_npcs(setup: ZoneSetup, tuning: &InterestTuning) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let mut zone =
            crate::zone_join::zone_with_player(empty_setup(), FIRST_ACTOR_ID, START_MS).await;
        zone.instance.set_zone_with_npc_form(setup, false).unwrap();
        Self::joined(zone, interest)
    }

    /// [`Harness::with_placed_npcs`] whose instance registers its metrics (violation counters) on `recorder`.
    pub async fn with_placed_npcs_recorded(
        setup: ZoneSetup,
        tuning: &InterestTuning,
        recorder: &metrics_exporter_prometheus::PrometheusRecorder,
    ) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let mut zone = crate::zone_join::zone_with_player_recorded(
            empty_setup(),
            FIRST_ACTOR_ID,
            START_MS,
            recorder,
        )
        .await;
        zone.instance.set_zone_with_npc_form(setup, false).unwrap();
        Self::joined(zone, interest)
    }

    /// [`Harness::new`] with `content` as the instance's content (spawn rows, NPC stats and templates
    /// of the spawned NPC tests, Phase 3 Task 20).
    pub async fn with_content(setup: ZoneSetup, tuning: &InterestTuning, content: Content) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let content = Arc::new(content);
        let zone = crate::zone_join::zone_with_player_using(
            setup,
            FIRST_ACTOR_ID,
            START_MS,
            None,
            move |deps| deps.session.content = content,
        )
        .await;
        Self::joined(zone, interest)
    }

    /// [`Harness::new`] whose instance registers its metrics (violation counters) on `recorder`.
    pub async fn new_recorded(
        setup: ZoneSetup,
        tuning: &InterestTuning,
        recorder: &metrics_exporter_prometheus::PrometheusRecorder,
    ) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let zone =
            crate::zone_join::zone_with_player_recorded(setup, FIRST_ACTOR_ID, START_MS, recorder)
                .await;
        Self::joined(zone, interest)
    }

    /// [`Harness::new`] whose instance dependencies `edit` changes before the instance starts (the
    /// content, the persistence handle, the serial source: Phase 3 Task 19), its metrics
    /// registered on `recorder` when given.
    pub async fn new_using(
        setup: ZoneSetup,
        tuning: &InterestTuning,
        recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
        edit: impl FnOnce(&mut ro_game::instance::InstanceDeps) + 'static,
    ) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let zone = crate::zone_join::zone_with_player_using(
            setup,
            FIRST_ACTOR_ID,
            START_MS,
            recorder,
            edit,
        )
        .await;
        Self::joined(zone, interest)
    }

    /// [`Harness::new_using`] whose viewer is stored with `health` (the warrior's when `None`;
    /// Phase 3 Task 26: 0 for a character saved dead).
    pub async fn new_entering(
        setup: ZoneSetup,
        tuning: &InterestTuning,
        recorder: Option<&metrics_exporter_prometheus::PrometheusRecorder>,
        edit: impl FnOnce(&mut ro_game::instance::InstanceDeps) + 'static,
        health: Option<i32>,
    ) -> Self {
        let interest = tuning.setup(setup.level_classes()).unwrap();
        let zone = crate::zone_join::zone_with_player_entering(
            setup,
            FIRST_ACTOR_ID,
            START_MS,
            recorder,
            edit,
            health,
        )
        .await;
        Self::joined(zone, interest)
    }

    fn joined(zone: crate::zone_join::Zone, interest: InterestSetup) -> Self {
        let (out_tx, out) = mpsc::channel(1 << 16);
        let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
        let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, zone.clock.now());
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
        conn.on_datagram(&client.packet(&[hello]), zone.clock.now())
            .unwrap();
        let mut instance = zone.instance;
        instance.set_interest(interest).unwrap();
        let viewer = instance.player_id(zone.character).unwrap();
        let mut h = Self {
            instance,
            inbound: zone.inbound,
            out,
            clock: zone.clock,
            client,
            character: zone.character,
            viewer,
            opens: Vec::new(),
            max_in_flight: 0,
            closed: Vec::new(),
            next_subject: 0,
            tcp: zone.tcp,
            admission: zone.admission,
            world: zone.world,
            accounts: zone.accounts,
            characters: zone.characters,
        };
        h.input(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character: h.character,
            admission: zone.admission,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000)),
            conn: Box::new(conn),
            out: out_tx,
        })));
        let msgs = [
            NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
            NmtMessage::Join(Join {}),
        ];
        let join = h.client.control(&msgs);
        h.send(&[join]);
        h.tick();
        assert!(h.instance.player(viewer).unwrap().is_view_ready());
        h
    }

    pub fn session(&self) -> &UdpSession {
        self.instance.udp_session(self.viewer).unwrap()
    }

    pub fn input(&mut self, input: InstanceInput) {
        self.inbound.try_send(input).unwrap();
        self.tick();
    }

    /// Runs one tick and hands the server's datagrams to the client.
    pub fn tick(&mut self) {
        self.instance.tick(self.clock.now());
        if let Some(session) = self.instance.udp_session(self.viewer) {
            self.max_in_flight = self.max_in_flight.max(session.packets_in_flight());
        }
        while let Ok(out) = self.out.try_recv() {
            match out {
                OutboundDatagram::Send { bytes, .. } => {
                    let before = self.client.delivered.len();
                    self.client.receive(&bytes);
                    for (i, d) in self.client.delivered.iter().enumerate().skip(before) {
                        if d.open {
                            self.opens.push((d.channel, i));
                        }
                    }
                }
                OutboundDatagram::Close { link } => self.closed.push(link),
                _ => {}
            }
        }
    }

    /// Sends a client packet with `bunches` (its acknowledgements) and runs a tick.
    pub fn send(&mut self, bunches: &[ro_net_ue::WireBunch]) {
        let datagram = self.client.packet(bunches);
        self.input(InstanceInput::Udp {
            character: self.character,
            link: LINK,
            client_id: CLIENT_ID,
            datagram: Bytes::from(datagram),
        });
    }

    /// One more player over the zone TCP login (character name `<name>_hero`), at `at`; its login
    /// burst has been read.
    pub async fn zone_login(&mut self, name: &str, at: Vec3) -> crate::zone_join::Login {
        crate::zone_join::login(
            &self.world,
            &self.accounts,
            &self.characters,
            &self.clock,
            &mut self.instance,
            &self.inbound,
            name,
            at,
        )
        .await
    }

    /// The client authorises its entry (`AuthorizeEnterGame`), as every client does after its join: only
    /// then does the controller's `SocialSystemComponent` exist, which the answers of the social calls go to
    /// (`udp_join::receive`). One tick.
    #[allow(
        dead_code,
        reason = "each test binary compiles this module; not all use it"
    )]
    pub fn authorize_entry(&mut self) {
        let channel = self.pc_channel();
        let field = crate::ue_client::call(
            &ro_protocol::rpcs::mmo_player_controller_c::AuthorizeEnterGameParams {},
            &ro_protocol::udp::MMO_PLAYER_CONTROLLER_C,
        );
        let bunch = self.client.actor_calls(channel, true, &[field]);
        self.send(&[bunch]);
    }

    /// The channel of the viewer's PlayerController and of its pawn.
    pub fn pc_channel(&self) -> u32 {
        self.channel_of(self.session().actor_ids().unwrap().controller)
    }
    pub fn pawn_channel(&self) -> u32 {
        self.channel_of(self.session().actor_ids().unwrap().pawn)
    }

    /// The GM command context of this World (development, no zone transfer).
    pub fn gm_context(&self) -> ro_game::gm::GmContext {
        ro_game::gm::GmContext {
            world: self.world.clone(),
            transfer: Arc::new(ro_game::gm::NoZoneTransfer),
            development: true,
            notices: None,
            clock: self.clock.clone(),
            audit: None,
            events: None,
        }
    }

    /// Ticks the instance until `task` (a World command that waits for this instance) ends, at
    /// most 200 ticks.
    pub async fn run_until<T: std::fmt::Debug>(&mut self, task: tokio::task::JoinHandle<T>) -> T {
        for _ in 0..200 {
            if task.is_finished() {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
            self.tick();
        }
        assert!(task.is_finished(), "the command did not end");
        task.await.unwrap()
    }

    /// The calls `R` the client got on `channel` after delivered index `from`.
    pub fn calls_since<R: ro_protocol::rep::Rpc>(&self, from: usize, channel: u32) -> Vec<R> {
        self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| crate::ue_client::items(d, &udp::MODULAR_PLAYER_CHARACTER_C))
            .filter_map(|item| match item {
                crate::ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                    Some(crate::ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The calls of `R` on the viewer's controller's `SocialSystemComponent_C` since the client's delivery `from`.
    pub fn social_calls_since<R: ro_protocol::rep::Rpc>(&self, from: usize) -> Vec<R> {
        let channel = self.pc_channel();
        self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| crate::ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                crate::ue_client::Item::SubRpc(_, name, params) if name == R::INFO.name => {
                    Some(crate::ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The calls of `R` on the viewer's own PlayerState since the client's delivery `from`.
    pub fn state_calls_since<R: ro_protocol::rep::Rpc>(&self, from: usize) -> Vec<R> {
        let channel = self.channel_of(self.session().actor_ids().unwrap().state);
        self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| crate::ue_client::items(d, &udp::MMO_PLAYER_STATE_C))
            .filter_map(|item| match item {
                crate::ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                    Some(crate::ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The calls of `R` on the viewer's own controller since the client's delivery `from`.
    pub fn controller_calls_since<R: ro_protocol::rep::Rpc>(&self, from: usize) -> Vec<R> {
        let channel = self.pc_channel();
        self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == channel && !d.open)
            .flat_map(|d| crate::ue_client::items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|item| match item {
                crate::ue_client::Item::Rpc(name, params) if name == R::INFO.name => {
                    Some(crate::ue_client::decode::<R>(&params))
                }
                _ => None,
            })
            .collect()
    }

    /// The client says it entered the game (`AuthorizeEnterGame` on its controller): from then on the server writes
    /// the calls of the controller's `SocialSystemComponent` (`udp_join::receive`).
    #[allow(
        dead_code,
        reason = "not every binary of the harness asks for the social component"
    )]
    pub fn authorize_enter_game(&mut self) {
        let channel = self.pc_channel();
        let call = crate::ue_client::call(
            &ro_protocol::rpcs::mmo_player_controller_c::AuthorizeEnterGameParams {},
            &udp::MMO_PLAYER_CONTROLLER_C,
        );
        let bunch = self.client.actor_calls(channel, true, &[call]);
        self.send(&[bunch]);
    }

    /// Queues `msg` as the viewer's zone TCP input and runs a tick.
    pub fn send_tcp(&mut self, msg: TcpMessage) {
        self.input(InstanceInput::Tcp {
            character: self.character,
            admission: self.admission,
            msg,
        });
    }

    /// One tick in which the client acknowledges what it received.
    pub fn ack(&mut self) {
        self.send(&[]);
    }

    /// Runs (acknowledged) ticks through the next interest update and the ticks after it that
    /// open its subjects within the budget.
    pub fn update(&mut self) {
        for _ in 0..EVERY {
            self.ack();
        }
    }

    pub fn viewer_at(&self) -> Vec3 {
        self.instance
            .player(self.viewer)
            .unwrap()
            .player
            .unit
            .position
    }

    /// A test player at `at` with actor NetGUIDs, so that the viewer's connection opens its pawn.
    pub fn subject(&mut self, at: Vec3) -> (PlayerId, PlayerActorIds) {
        self.next_subject += 1;
        let mut player = crate::common::player(&crate::common::warrior_row(), 1);
        player.character =
            CharacterId(self.character.0 + 1000 + i64::try_from(self.next_subject).unwrap());
        player.actor_id = ActorId::new(5000 + self.next_subject).unwrap();
        player.unit.position = at;
        player.unit.yaw_deg = 90.0;
        player.combat.gear_score = 180;
        let id = self
            .instance
            .add_player(player, AdmissionId::new(10_000 + self.next_subject))
            .unwrap();
        let ids = self.instance.assign_actor_ids(id).unwrap();
        (id, ids)
    }

    /// Moves a player as an accepted move does (the grid follows), between ticks.
    pub fn move_to(&mut self, unit: PlayerId, at: Vec3) {
        self.instance.apply(&mut vec![Effect::MoveTo {
            unit: UnitRef::Player(unit),
            position: at,
            yaw_deg: None,
        }]);
    }

    /// The opens of the actor `guid` the client processed, as indices into `client.delivered`.
    pub fn opens_of(&self, guid: NetGuid) -> Vec<usize> {
        self.opens
            .iter()
            .filter(|(_, i)| new_actor(&self.client.delivered[*i]).actor == guid)
            .map(|(_, i)| *i)
            .collect()
    }

    /// The channel of the last open of `guid`.
    pub fn channel_of(&self, guid: NetGuid) -> u32 {
        let at = *self.opens_of(guid).last().expect("opened");
        self.client.delivered[at].channel
    }

    /// The closes the client processed on `channel` after delivered index `from`.
    pub fn closes_since(&self, channel: u32, from: usize) -> Vec<Option<EChannelCloseReason>> {
        self.client
            .closed
            .iter()
            .filter(|(c, _, at)| *c == channel && *at > from)
            .map(|(_, reason, _)| *reason)
            .collect()
    }
}

pub fn new_actor(d: &Delivered) -> NewActor {
    read_new_actor(&mut d.data.reader(), true, &mut AnyRefs).unwrap()
}

/// The new actor and the property tape of a pawn open.
pub fn pawn_open(d: &Delivered) -> (NewActor, FieldUpdates<ModularPlayerCharacterCRep>) {
    assert!(d.open);
    let mut r = d.data.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(header.object, ContentObject::Actor);
    assert!(header.has_rep_layout);
    let payload = take(&mut r, header.payload_bits);
    let tape = ModularPlayerCharacterCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0, "nothing after the properties");
    (actor, tape)
}

/// The property tape of a pawn update.
pub fn pawn_update(d: &Delivered) -> FieldUpdates<ModularPlayerCharacterCRep> {
    assert!(!d.open);
    let mut r = d.data.reader();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert!(header.has_rep_layout);
    let payload = take(&mut r, header.payload_bits);
    ModularPlayerCharacterCRep::read_props(&mut payload.reader(), &mut AnyRefs).unwrap()
}

/// The pawn bunches on `channel` processed after delivered index `from`, opens excluded.
pub fn updates_on(
    h: &Harness,
    channel: u32,
    from: usize,
) -> Vec<FieldUpdates<ModularPlayerCharacterCRep>> {
    h.client.delivered[from + 1..]
        .iter()
        .filter(|d| d.channel == channel && !d.open && !d.data.is_empty())
        .map(pawn_update)
        .collect()
}

pub fn fields(names: &[&str]) -> FieldMask {
    FieldMask::of_names(&udp::MODULAR_PLAYER_CHARACTER_C, names).unwrap()
}

/// The fields of a remote pawn's open: what the 49 captured remote opens carry.
pub fn remote_open_fields() -> FieldMask {
    fields(&[
        "RemoteRole",
        "Owner",
        "Role",
        "Instigator",
        "PlayerState",
        "Controller",
        "bProxyIsCharacterMovementActive",
        "ReplicatedMovementMode",
        "IRep",
        "hp",
        "MaxHp",
        "m_TotalGearScore",
    ])
}

pub fn object(guid: NetGuid) -> ObjectRef {
    ObjectRef::new(guid.0)
}
