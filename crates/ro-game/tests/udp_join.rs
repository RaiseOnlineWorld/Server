//! The UDP join in the instance (Task 33): NMT_Welcome, the actor channels of the player and the
//! world, the PlayerController RPC sequence and the replies to the client's calls, driven through
//! the instance's tick with a simulated engine client (`common/ue_client.rs`) on a real
//! `UeConnection`. The byte comparison with the capture is `udp_join_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use bytes::Bytes;
use ro_game::instance::{ActorIdRange, Instance, InstanceInput, LeaveReason, UdpAttach};
use ro_game::world::{AdmissionId, ChannelEntry, ChannelKey, ChannelListUpdate, ChannelNo};
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::replication::ContentObject;
use ro_net_ue::{Bits, InitialSequences, NetGuid, NetGuidCache, UeConnection};
use ro_protocol::TcpMessage;
use ro_protocol::enums::MmoESystemMessageType;
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::FieldMask;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::structs::ZoneNetworkChannel;
use ro_protocol::udp::{self, SocialGameStateCRep};
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::wire_dump::{Flow, Outcome, WireDump, WireEvent, WireReceiver, format_event};
use ro_protocol::{FString, facts};
use ro_util::{CharacterId, Clock, ManualClock, ZoneId};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tokio::sync::mpsc;
use ue_client::{Client, Delivered, Item, actor_props, call, decode, items};
use zone_join::{TICK_HZ, TcpClient};

#[path = "udp_join/channels.rs"]
mod channels;
#[path = "udp_join/holders.rs"]
mod holders;
#[path = "udp_join/interest.rs"]
mod interest;
#[path = "udp_join/join.rs"]
mod join;
#[path = "udp_join/rooms.rs"]
mod rooms;
#[path = "udp_join/session.rs"]
mod session;
#[path = "udp_join/streaming.rs"]
mod streaming;
#[path = "udp_join/times.rs"]
mod times;
#[path = "udp_join/transfers.rs"]
mod transfers;
#[path = "udp_join/wire_log.rs"]
mod wire_log;

const CLIENT_ID: u8 = 4;
const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
const LINK: UdpLinkId = UdpLinkId(77);
const FIRST_ACTOR_ID: u64 = 9000;
/// The tick's clock start (Unix ms).
const START_MS: i64 = 1_796_000_000_000;

fn setup() -> ZoneSetup {
    setup_on(1)
}

/// The setup of channel `channel` of Dorion.
fn setup_on(channel: u32) -> ZoneSetup {
    ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: "/Game/Maps/Dorion/L_Dorion".to_owned(),
        world_settings: Some("WorldSettings_1".to_owned()),
        // The level's other placed actors are Task 35's (level_actors.rs).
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

struct Harness {
    instance: Instance,
    inbound: mpsc::Sender<InstanceInput>,
    /// Links the instance closed.
    closed: Vec<UdpLinkId>,
    /// Links the instance asked the endpoint to time out short (`ServerShortTimeout`).
    short_timeouts: Vec<UdpLinkId>,
    out: mpsc::Receiver<OutboundDatagram>,
    clock: Arc<ManualClock>,
    client: Client,
    character: CharacterId,
    admission: AdmissionId,
    /// The player's zone TCP connection.
    tcp: TcpClient,
    /// Actor channels in the order the client saw them open.
    opens: Vec<u32>,
}

impl Harness {
    /// A player that entered over the zone TCP login, whose UDP connection is attached.
    async fn new() -> Self {
        Self::with_wire(WireDump::off()).await
    }

    /// [`Harness::new`] whose instance writes the development wire log to `wire` (Task 41).
    async fn with_wire(wire: WireDump) -> Self {
        Self::with(setup(), wire).await
    }

    /// [`Harness::with_wire`] on the zone `setup` (another channel, for example).
    async fn with(setup: ZoneSetup, wire: WireDump) -> Self {
        let zone = zone_join::zone_with_player_wired(setup, FIRST_ACTOR_ID, START_MS, wire).await;
        Self::from_zone(zone)
    }

    /// [`Harness::new`] whose instance dependencies `edit` changes first (Task 27: a transfer
    /// port, a persistence queue the test reads).
    async fn with_deps(edit: impl FnOnce(&mut ro_game::instance::InstanceDeps) + 'static) -> Self {
        let zone =
            zone_join::zone_with_player_using(setup(), FIRST_ACTOR_ID, START_MS, None, edit).await;
        Self::from_zone(zone)
    }

    fn from_zone(zone: zone_join::Zone) -> Self {
        Self::from_zone_with_queue(zone, 4096).0
    }

    /// [`Harness::new`] whose outbound datagram queue holds `capacity` messages; the returned
    /// sender is a second handle on that queue, so a test can fill it (G-Q-55: a full queue).
    async fn with_queue(capacity: usize) -> (Self, mpsc::Sender<OutboundDatagram>) {
        let zone =
            zone_join::zone_with_player_wired(setup(), FIRST_ACTOR_ID, START_MS, WireDump::off())
                .await;
        Self::from_zone_with_queue(zone, capacity)
    }

    fn from_zone_with_queue(
        zone: zone_join::Zone,
        capacity: usize,
    ) -> (Self, mpsc::Sender<OutboundDatagram>) {
        let (out_tx, out) = mpsc::channel(capacity);
        let filler = out_tx.clone();
        let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
        // The endpoint's part: the client's login packets reached the connection.
        let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, zone.clock.now());
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
        conn.on_datagram(&client.packet(&[hello]), zone.clock.now())
            .unwrap();
        let mut h = Self {
            instance: zone.instance,
            inbound: zone.inbound,
            closed: Vec::new(),
            short_timeouts: Vec::new(),
            out,
            clock: zone.clock,
            client,
            character: zone.character,
            admission: zone.admission,
            tcp: zone.tcp,
            opens: Vec::new(),
        };
        h.input(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character: h.character,
            admission: h.admission,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_000)),
            conn: Box::new(conn),
            out: out_tx,
        })));
        (h, filler)
    }

    fn session_actor_guids(&self) -> Vec<NetGuid> {
        let id = self.instance.player_id(self.character).unwrap();
        let ids = self.instance.udp_session(id).unwrap().actor_ids().unwrap();
        vec![ids.controller, ids.pawn, ids.state]
    }

    /// Runs one tick with `input` and hands the server's datagrams to the client.
    fn input(&mut self, input: InstanceInput) {
        self.inbound.try_send(input).unwrap();
        self.tick();
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
        while let Ok(out) = self.out.try_recv() {
            match out {
                OutboundDatagram::Send { link, bytes } => {
                    assert_eq!(link, LINK);
                    let before = self.client.delivered.len();
                    self.client.receive(&bytes);
                    for d in &self.client.delivered[before..] {
                        if d.open {
                            self.opens.push(d.channel);
                        }
                    }
                }
                OutboundDatagram::Close { link } => self.closed.push(link),
                OutboundDatagram::ShortTimeout { link } => self.short_timeouts.push(link),
                OutboundDatagram::LatencyMark { .. } => panic!("no mark was sent"),
            }
        }
    }

    /// Sends a client packet with `bunches` to the instance and runs a tick.
    fn send(&mut self, bunches: &[ro_net_ue::WireBunch]) {
        let datagram = self.client.packet(bunches);
        self.input(InstanceInput::Udp {
            character: self.character,
            link: LINK,
            client_id: CLIENT_ID,
            datagram: Bytes::from(datagram),
        });
    }

    fn join(&mut self) {
        let msgs = [
            NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
            NmtMessage::Join(Join {}),
        ];
        let b = self.client.control(&msgs);
        self.send(&[b]);
    }

    fn channel(&self, n: usize) -> u32 {
        self.opens[n]
    }

    fn pc(&self) -> u32 {
        self.channel(0)
    }
    fn ps(&self) -> u32 {
        self.channel(1)
    }
    fn pawn(&self) -> u32 {
        self.channel(2)
    }
    fn game_state(&self) -> u32 {
        self.channel(3)
    }

    fn class_of(&self, channel: u32) -> &'static ro_protocol::tables::ClassInfo {
        let index = self.opens.iter().position(|c| *c == channel).unwrap();
        [
            &udp::MMO_PLAYER_CONTROLLER_C,
            &udp::MMO_PLAYER_STATE_C,
            &udp::MODULAR_PLAYER_CHARACTER_C,
            &udp::SOCIAL_GAME_STATE_C,
            &udp::WORLD_SETTINGS,
        ][index]
    }

    /// The RPCs of the bunches delivered from index `from` on: (channel, name, params, datagram).
    fn rpcs_since(&self, from: usize) -> Vec<(u32, &'static str, ro_net_ue::Bits, usize)> {
        let mut out = Vec::new();
        for d in self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel != 0)
        {
            for item in items(d, self.class_of(d.channel)) {
                if let Item::Rpc(name, params) = item {
                    out.push((d.channel, name, params, d.datagram));
                }
            }
        }
        out
    }

    fn mark(&self) -> usize {
        self.client.delivered.len()
    }

    fn pawn_guid(&self) -> u64 {
        let (_, _, params, _) = self
            .rpcs_since(0)
            .into_iter()
            .find(|(_, n, ..)| *n == "ClientRestart")
            .unwrap();
        decode::<pc::ClientRestartParams>(&params)
            .new_pawn
            .unwrap()
            .net_guid
    }

    fn pc_call(&mut self, fields: &[bytes_writer::W]) {
        let channel = self.pc();
        let bunch = self.client.actor_calls(channel, true, fields);
        self.send(&[bunch]);
    }
}

mod bytes_writer {
    pub type W = ro_bitstream::BitWriter;
}

fn pc_class() -> &'static ro_protocol::tables::ClassInfo {
    &udp::MMO_PLAYER_CONTROLLER_C
}

#[derive(Clone, Default)]
struct Captured(Arc<Mutex<Vec<u8>>>);

impl Captured {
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

// --- Development wire log (Task 41) ------------------------------------------------------------

async fn wired() -> (Harness, WireReceiver) {
    let (wire, rx) = WireDump::channel(4096);
    (Harness::with_wire(wire).await, rx)
}

fn drain(rx: &WireReceiver) -> Vec<WireEvent> {
    let mut out = Vec::new();
    while let Some(event) = rx.try_recv() {
        out.push(event);
    }
    out
}

// ------------------------------------------------------------------------------------------------
// Channels (Task 17)
// ------------------------------------------------------------------------------------------------

/// The open channels `numbers` of Dorion as World lists them, at `generation`.
fn channel_list(generation: u64, numbers: &[u16]) -> InstanceInput {
    let list = numbers
        .iter()
        .map(|n| {
            let key = ChannelKey::new(ZoneId(common::DORION), ChannelNo::new(*n).unwrap());
            ChannelEntry::new(key, "Dorion", ro_game::world::ChannelRules::default()).unwrap()
        })
        .collect();
    InstanceInput::ChannelList(ChannelListUpdate { generation, list })
}

impl Harness {
    /// The `zoneChannelInfo` values the client got in the game state's bunches since `mark`.
    fn channel_infos_since(&self, mark: usize) -> Vec<Vec<ZoneNetworkChannel>> {
        let game_state = self.game_state();
        self.client.delivered[mark..]
            .iter()
            .filter(|d| d.channel == game_state)
            .filter_map(actor_props::<SocialGameStateCRep>)
            .filter_map(|props| props.values.zone_channel_info.value().cloned())
            .collect()
    }

    /// Runs the ticks of one game state update period.
    fn update_period(&mut self) {
        for _ in 0..TICK_HZ / u32::try_from(facts::UDP_NET_UPDATE_HZ).unwrap() {
            self.clock
                .advance(Duration::from_millis(1000 / u64::from(TICK_HZ)));
            self.tick();
        }
    }

    fn zone_numbers(&self) -> Option<Vec<i32>> {
        let zone = self.instance.zone().unwrap();
        zone.zone_channel_info()
            .map(|list| list.iter().map(|c| c.m_n_zone_number).collect())
    }
}
