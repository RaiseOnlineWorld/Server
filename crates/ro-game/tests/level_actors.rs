//! The level's placed actors in the instance (Task 35): the channel opens of the chat areas and
//! NPCs of the zone's level at the join, and `InitNpcClinet` answering the client's
//! `ServerGetNpcClinet`, driven through the instance's tick with the simulated engine client
//! (`common/ue_client.rs`) on a real `UeConnection`. The content is in memory: three NPCs of
//! L_Dorion (two with an init seed, values of content migration 0014), its chat area and its
//! WorldSettings. The byte comparison with the capture is `level_actors_golden.rs`.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use bytes::Bytes;
use glam::Vec3;
use ro_content::test_support::ContentBuilder;
use ro_content::{
    Content, LevelActor, LevelSelection, NpcInitSeed, Placement, Rotation, ValueStatus, ZoneLevel,
};
use ro_game::instance::{ActorIdRange, Instance, InstanceInput, UdpAttach};
use ro_game::world::AdmissionId;
use ro_game::zone::level_actors::LevelActorSetup;
use ro_game::zone::world_actors::{ZoneSetup, ZoneSetupError};
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::replication::{read_content_block_header, read_new_actor};
use ro_net_ue::{InitialSequences, NetGuid, NetGuidCache, UeConnection};
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::{FieldUpdates, RepContext, ReplicatedClass};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{self, NpcCRep};
use ro_protocol::ue::{ObjectExport, ObjectPath, ObjectRef};
use ro_protocol::{DecodeError, EncodeError, FString, facts};
use ro_util::{CharacterId, ClientBuild, Clock, ManualClock, NpcId, ZoneId};
use std::collections::{HashMap, HashSet};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ue_client::{Client, Delivered, Item, call, decode, items, take};

const CLIENT_ID: u8 = 4;
const SEQUENCES: InitialSequences = InitialSequences {
    server: 4415,
    client: 9030,
};
const LINK: UdpLinkId = UdpLinkId(35);
const FIRST_ACTOR_ID: u64 = 9000;
const START_MS: i64 = 1_796_000_000_000;
const LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
/// The NPC ids of the test: from the official server's first Dorion NPC id (capture: `IRep` 257 +
/// the position in the name order for the first NPCs) up to below the players' range.
const NPC_IDS: ActorIdRange = ActorIdRange {
    first: 257,
    last: 8999,
};

const AGATHA: &str = "AgathaQuest";
const ALTHEA: &str = "AltheaPotionMerchant3";
const CHAT: &str = "ChatAreaMaradon_2";
const UNSEEDED: &str = "NPC17";
const WORLD_SETTINGS: &str = "WorldSettings_1";

// ------------------------------------------------------------------------------------------------
// Content
// ------------------------------------------------------------------------------------------------

fn placed(name: &str, class: &str, npc: Option<i32>) -> LevelActor {
    LevelActor {
        actor_name: name.to_owned(),
        actor_class: class.to_owned(),
        npc_id: npc.map(NpcId),
        // Never on the wire (spec §17); any placement.
        placement: (class != udp::WORLD_SETTINGS.name).then_some(Placement {
            location_cm: Vec3::new(-110_929.18, -3_495.852_5, -189.942_43),
            rotation: Rotation {
                pitch_deg: 0.0,
                yaw_deg: -164.611_05,
                roll_deg: 0.0,
            },
        }),
    }
}

/// Init seeds of content migration 0014 (Althea 7111, Agatha 7114).
fn seed(npc: i32) -> NpcInitSeed {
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

/// An NPC id that occurs nowhere in the content (Dorion's NPC ids are 7101-8132, 80109, 80123), so
/// it has no init seed.
const UNSEEDED_NPC: i32 = 999_001;

/// Dorion with its level, three NPCs (NPC17 stands for [`UNSEEDED_NPC`]), the chat area and the
/// WorldSettings, given in an order that is not the name order.
fn content() -> Content {
    ContentBuilder::new(ClientBuild::new("2026-12-04").unwrap())
        .zone(common::dorion())
        .zone_level(ZoneLevel {
            zone_id: ZoneId(common::DORION),
            level_path: LEVEL.to_owned(),
            map_name: None,
            level_selection: LevelSelection::Only,
            is_default: true,
            landing_level_number: None,
            row_status: ValueStatus::Verified,
        })
        .level_actor(LEVEL, placed(UNSEEDED, udp::NPC_C.name, Some(UNSEEDED_NPC)))
        .level_actor(
            LEVEL,
            placed(WORLD_SETTINGS, udp::WORLD_SETTINGS.name, None),
        )
        .level_actor(LEVEL, placed(ALTHEA, udp::NPC_C.name, Some(7111)))
        .level_actor(LEVEL, placed(CHAT, udp::CHAT_AREA_MARADON_C.name, None))
        .level_actor(LEVEL, placed(AGATHA, udp::NPC_C.name, Some(7114)))
        .npc_init_seed(seed(7111))
        .npc_init_seed(seed(7114))
        .build()
        .unwrap()
}

fn setup() -> ZoneSetup {
    ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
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

// ------------------------------------------------------------------------------------------------
// Harness
// ------------------------------------------------------------------------------------------------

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

struct Harness {
    instance: Instance,
    inbound: mpsc::Sender<InstanceInput>,
    out: mpsc::Receiver<OutboundDatagram>,
    clock: Arc<ManualClock>,
    client: Client,
    character: CharacterId,
    admission: AdmissionId,
    /// Actor channels in open order, with the opened actor's NetGUID.
    opens: Vec<(u32, NetGuid)>,
}

impl Harness {
    async fn new() -> Self {
        // The placed form of the level's NPCs (client build 2026-12-04), which these tests are about: since
        // 2026-12-17 the client takes them as spawned actors (`remote_actors.rs`, `Harness::with_spawned_npcs`).
        let mut zone = zone_join::zone_with_player(setup(), FIRST_ACTOR_ID, START_MS).await;
        zone.instance
            .set_zone_with_npc_form(setup(), false)
            .unwrap();
        let (out_tx, out) = mpsc::channel(4096);
        let mut client = Client::new(CLIENT_ID, SEQUENCES.server, SEQUENCES.client);
        let mut conn = UeConnection::new(CLIENT_ID, SEQUENCES, zone.clock.now());
        let hello = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 1 })]);
        conn.on_datagram(&client.packet(&[hello]), zone.clock.now())
            .unwrap();
        let mut h = Self {
            instance: zone.instance,
            inbound: zone.inbound,
            out,
            clock: zone.clock,
            client,
            character: zone.character,
            admission: zone.admission,
            opens: Vec::new(),
        };
        h.input(InstanceInput::UdpAttach(Box::new(UdpAttach {
            character: h.character,
            admission: h.admission,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_035)),
            conn: Box::new(conn),
            out: out_tx,
        })));
        h
    }

    fn input(&mut self, input: InstanceInput) {
        self.inbound.try_send(input).unwrap();
        self.tick();
    }

    fn tick(&mut self) {
        self.instance.tick(self.clock.now());
        while let Ok(out) = self.out.try_recv() {
            if let OutboundDatagram::Send { bytes, .. } = out {
                let before = self.client.delivered.len();
                self.client.receive(&bytes);
                for d in &self.client.delivered[before..] {
                    if d.open {
                        let mut r = d.data.reader();
                        let actor = read_new_actor(&mut r, true, &mut ue_client::AnyRefs).unwrap();
                        self.opens.push((d.channel, actor.actor));
                    }
                }
            }
        }
    }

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
        let b = self.client.control(&[
            NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
            NmtMessage::Join(Join {}),
        ]);
        self.send(&[b]);
    }

    fn cache(&self) -> &NetGuidCache {
        self.instance.zone().unwrap().netguids()
    }

    /// The name of a static object of the instance's cache.
    fn name_of(&self, guid: NetGuid) -> Option<String> {
        let path = self.cache().lookup(guid)?.path.as_ref()?;
        Some(path.name.to_text().unwrap())
    }

    /// The NetGUID of the level actor `name`, from its open.
    fn guid_of(&self, name: &str) -> NetGuid {
        self.opens
            .iter()
            .map(|(_, g)| *g)
            .find(|g| self.name_of(*g).as_deref() == Some(name))
            .unwrap_or_else(|| panic!("{name} was not opened"))
    }

    fn pc_channel(&self) -> u32 {
        self.opens[0].0
    }

    /// The class of the actor on `channel`: the player's actors and the game state open first, in
    /// this order; the level actors are known by name.
    fn class_of(&self, channel: u32) -> &'static ClassInfo {
        let at = self.opens.iter().position(|(c, _)| *c == channel).unwrap();
        let fixed: [&'static ClassInfo; 4] = [
            &udp::MMO_PLAYER_CONTROLLER_C,
            &udp::MMO_PLAYER_STATE_C,
            &udp::MODULAR_PLAYER_CHARACTER_C,
            &udp::SOCIAL_GAME_STATE_C,
        ];
        if let Some(class) = fixed.get(at) {
            return class;
        }
        match self.name_of(self.opens[at].1).as_deref() {
            Some(WORLD_SETTINGS) => &udp::WORLD_SETTINGS,
            Some(CHAT) => &udp::CHAT_AREA_MARADON_C,
            Some(AGATHA | ALTHEA | UNSEEDED) => &udp::NPC_C,
            other => panic!("unexpected open {other:?}"),
        }
    }

    /// Requests the NPCs named by `requests` (one call each, one packet).
    fn request(&mut self, requests: &[ObjectRef]) {
        let fields: Vec<_> = requests
            .iter()
            .map(|r| {
                call(
                    &pc::ServerGetNpcClinetParams {
                        npc: Some(r.clone()),
                    },
                    &udp::MMO_PLAYER_CONTROLLER_C,
                )
            })
            .collect();
        let channel = self.pc_channel();
        let bunch = self.client.actor_calls(channel, true, &fields);
        self.send(&[bunch]);
    }

    /// The `InitNpcClinet` calls delivered from `from` on.
    fn inits_since(&self, from: usize) -> Vec<pc::InitNpcClinetParams> {
        let pc = self.pc_channel();
        self.client.delivered[from..]
            .iter()
            .filter(|d| d.channel == pc)
            .flat_map(|d| items(d, &udp::MMO_PLAYER_CONTROLLER_C))
            .filter_map(|i| match i {
                Item::Rpc("InitNpcClinet", params) => {
                    Some(decode::<pc::InitNpcClinetParams>(&params))
                }
                _ => None,
            })
            .collect()
    }
}

/// A reference by path as the client writes it for an NPC it has not been sent: the default
/// NetGUID, the name under the persistent level `level`, the class checksum.
fn by_path(name: &str, level: NetGuid, checksum: Option<u32>) -> ObjectRef {
    ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH
                | if checksum.is_some() {
                    ObjectRef::HAS_NETWORK_CHECKSUM
                } else {
                    0
                },
            path: Some(ObjectPath {
                outer: ObjectRef::new(level.0),
                name: FString::new(name),
                network_checksum: checksum,
            }),
        })),
    }
}

/// The open of a level actor as the client reads it: its property tape and its blocks.
fn decode_open<T: ReplicatedClass>(d: &Delivered, refs: &mut dyn RepContext) -> FieldUpdates<T> {
    let mut r = d.data.reader();
    read_new_actor(&mut r, true, refs).unwrap();
    let header = read_content_block_header(&mut r, true, refs).unwrap();
    let payload = take(&mut r, header.payload_bits);
    T::read_props(&mut payload.reader(), refs).unwrap()
}

fn open_of(h: &Harness, guid: NetGuid) -> &Delivered {
    let channel = h.opens.iter().find(|(_, g)| *g == guid).unwrap().0;
    h.client
        .delivered
        .iter()
        .find(|d| d.channel == channel && d.open)
        .unwrap()
}

// ------------------------------------------------------------------------------------------------
// Opens
// ------------------------------------------------------------------------------------------------

#[tokio::test]
async fn every_seeded_actor_is_opened_once_per_connection() {
    let mut h = Harness::new().await;
    h.join();
    for _ in 0..30 {
        h.clock.advance(std::time::Duration::from_millis(33));
        h.tick();
    }
    // Every channel is opened once; after the player and the game state: the chat area, the
    // WorldSettings, the NPCs in name order (seeded or not).
    let channels: HashSet<u32> = h.opens.iter().map(|(c, _)| *c).collect();
    assert_eq!(channels.len(), h.opens.len(), "a channel opened twice");
    let actors: HashSet<NetGuid> = h.opens.iter().map(|(_, g)| *g).collect();
    assert_eq!(actors.len(), h.opens.len(), "an actor opened twice");
    let level: Vec<String> = h.opens[4..]
        .iter()
        .map(|(_, g)| h.name_of(*g).unwrap())
        .collect();
    assert_eq!(level, [CHAT, WORLD_SETTINGS, AGATHA, ALTHEA, UNSEEDED]);

    // The NPC opens: the handles of the capture's NPC opens, with the server's values.
    let fields = |names: &[&str], class: &ClassInfo| -> Vec<usize> {
        names
            .iter()
            .map(|n| class.fields.iter().position(|f| f.name == *n).unwrap())
            .collect()
    };
    let npc_fields = [
        "RemoteRole",
        "Owner",
        "Role",
        "Instigator",
        "Controller",
        "bProxyIsCharacterMovementActive",
        "ReplicatedMovementMode",
        "IRep",
        "hp",
        "MaxHp",
        "SpawnSSid",
    ];
    let mut controllers = Vec::new();
    for (i, (name, npc, health)) in [
        (AGATHA, 7114, Some(100_000)),
        (ALTHEA, 7111, Some(100_000)),
        (UNSEEDED, UNSEEDED_NPC, None),
    ]
    .into_iter()
    .enumerate()
    {
        let guid = h.guid_of(name);
        let open = open_of(&h, guid);
        let tape = decode_open::<NpcCRep>(open, &mut ue_client::AnyRefs);
        let v = &tape.values;
        let sent: Vec<usize> = tape.received.iter().collect();
        // Without a seed there is no health to send.
        let names: Vec<&str> = npc_fields
            .iter()
            .copied()
            .filter(|f| health.is_some() || !["hp", "MaxHp"].contains(f))
            .collect();
        let expected = fields(&names, &udp::NPC_C);
        assert_eq!(sent, expected, "{name}: the open's fields");
        assert_eq!(
            *v.i_rep.value().unwrap(),
            i64::try_from(NPC_IDS.first).unwrap() + i64::try_from(i).unwrap(),
            "{name}: IRep in name order from the NPC range"
        );
        assert_eq!(v.spawn_s_sid.value(), Some(&npc));
        assert_eq!(v.hp.value().copied(), health);
        assert_eq!(v.max_hp.value().copied(), health);
        assert_eq!(v.instigator.value().unwrap().net_guid, guid.0);
        let controller = v.controller.value().unwrap().net_guid;
        assert_eq!(v.owner.value().unwrap().net_guid, controller);
        assert!(NetGuid(controller).is_dynamic(), "the AI controller");
        controllers.push(controller);
        assert_eq!(
            v.b_proxy_is_character_movement_active.value(),
            Some(&facts::UDP_NPC_CHARACTER_MOVEMENT_ACTIVE)
        );
        assert_eq!(v.replicated_movement_mode.value(), Some(&1));
        // Its BehaviorComponent: an empty sub-object block, exported under the NPC.
        let subs: Vec<u64> = items(open, &udp::NPC_C)
            .into_iter()
            .filter_map(|i| match i {
                Item::SubObject(g) => Some(g),
                _ => None,
            })
            .collect();
        assert_eq!(subs.len(), 1, "{name}: one sub-object block");
        let behavior = h.cache().lookup(NetGuid(subs[0])).unwrap();
        let path = behavior.path.as_ref().unwrap();
        assert_eq!(
            path.name.to_text().unwrap(),
            facts::UDP_NPC_BEHAVIOR_COMPONENT_NAME
        );
        assert_eq!(path.outer, guid);
        assert_eq!(
            path.network_checksum,
            udp::BP_BEHAVIOR_COMPONENT_C.checksum.unwrap()
        );
    }
    // Each NPC has its own AI controller, which never gets a channel.
    let distinct: HashSet<u64> = controllers.iter().copied().collect();
    assert_eq!(distinct.len(), 3);
    assert!(controllers.iter().all(|c| !actors.contains(&NetGuid(*c))));

    // The chat area: its roles only.
    let chat = open_of(&h, h.guid_of(CHAT));
    let tape = decode_open::<udp::ChatAreaMaradonCRep>(chat, &mut ue_client::AnyRefs);
    let sent: Vec<usize> = tape.received.iter().collect();
    assert_eq!(
        sent,
        fields(&["RemoteRole", "Role"], &udp::CHAT_AREA_MARADON_C)
    );
    assert_eq!(
        items(chat, &udp::CHAT_AREA_MARADON_C),
        vec![Item::Open, Item::Props]
    );
}

// ------------------------------------------------------------------------------------------------
// InitNpcClinet
// ------------------------------------------------------------------------------------------------

// covers: rpc:MMOPlayerController_C.ServerGetNpcClinet rpc:MMOPlayerController_C.InitNpcClinet
#[tokio::test]
async fn init_npc_answers_requests_by_netguid_and_by_path_from_the_seed() {
    let mut h = Harness::new().await;
    h.join();
    let agatha = h.guid_of(AGATHA);
    let althea = h.guid_of(ALTHEA);
    let level = h
        .cache()
        .lookup(agatha)
        .unwrap()
        .path
        .as_ref()
        .unwrap()
        .outer;
    let mark = h.client.delivered.len();
    h.request(&[
        ObjectRef::new(agatha.0),
        by_path(ALTHEA, level, udp::NPC_C.checksum),
    ]);
    let inits = h.inits_since(mark);
    assert_eq!(inits.len(), 2, "one answer per request");
    // Agatha: NpcType and SellingGrup 0 are not sent (the engine's send rule).
    assert_eq!(
        inits[0],
        pc::InitNpcClinetParams {
            npc: Some(ObjectRef::new(agatha.0)),
            npc_name: Some(FString::new("[Quest] Agatha")),
            npc_type: None,
            selling_grup: None,
            npc_level: Some(70),
            npc_title: None,
            box_drop_type: None,
        }
    );
    // Althea asked by path: the answer names the server's NetGUID of the NPC.
    assert_eq!(
        inits[1],
        pc::InitNpcClinetParams {
            npc: Some(ObjectRef::new(althea.0)),
            npc_name: Some(FString::new("[Potion Merchant] Althea")),
            npc_type: Some(21),
            selling_grup: Some(253),
            npc_level: Some(70),
            npc_title: None,
            box_drop_type: None,
        }
    );
    // Each answer is a reliable bunch of its own.
    let pc = h.pc_channel();
    let bunches: Vec<&Delivered> = h.client.delivered[mark..]
        .iter()
        .filter(|d| d.channel == pc)
        .filter(|d| {
            items(d, &udp::MMO_PLAYER_CONTROLLER_C)
                .iter()
                .any(|i| matches!(i, Item::Rpc("InitNpcClinet", _)))
        })
        .collect();
    assert_eq!(bunches.len(), 2);
    assert!(
        bunches
            .iter()
            .all(|d| d.reliable && items(d, &udp::MMO_PLAYER_CONTROLLER_C).len() == 1)
    );
}

#[tokio::test]
async fn unseeded_npc_request_is_ignored_and_logged_once() {
    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let mut h = Harness::new().await;
    h.join();
    let unseeded = h.guid_of(UNSEEDED);
    let agatha = h.guid_of(AGATHA);
    let mark = h.client.delivered.len();
    h.request(&[ObjectRef::new(unseeded.0)]);
    h.request(&[ObjectRef::new(unseeded.0), ObjectRef::new(agatha.0)]);
    let inits = h.inits_since(mark);
    // Vacuum guard: the seeded NPC of the same packet is answered.
    assert_eq!(inits.len(), 1);
    assert_eq!(inits[0].npc, Some(ObjectRef::new(agatha.0)));
    let text = logs.text();
    assert_eq!(
        text.matches("NPC without an init seed: InitNpcClinet not sent")
            .count(),
        1,
        "{text}"
    );
    assert!(text.contains(UNSEEDED));
    assert!(
        !text.contains("ServerGetNpcClinet names no NPC"),
        "not a violation"
    );
}

#[tokio::test]
async fn a_request_for_anything_but_a_level_npc_is_a_violation_without_answer() {
    let logs = Captured::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_max_level(tracing::Level::TRACE)
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _guard = tracing::subscriber::set_default(subscriber);

    let mut h = Harness::new().await;
    h.join();
    let agatha = h.guid_of(AGATHA);
    let chat = h.guid_of(CHAT);
    let level = h
        .cache()
        .lookup(agatha)
        .unwrap()
        .path
        .as_ref()
        .unwrap()
        .outer;
    let controller = h.opens[0].1;
    let bad = [
        ObjectRef::new(0),
        ObjectRef::new(chat.0),
        ObjectRef::new(controller.0),
        ObjectRef::new(999_999),
        by_path("NoSuchMerchant", level, udp::NPC_C.checksum),
        by_path(AGATHA, level, Some(0x1234_5678)),
        by_path(AGATHA, NetGuid(999_999), udp::NPC_C.checksum),
    ];
    let mark = h.client.delivered.len();
    h.request(&bad);
    assert!(h.inits_since(mark).is_empty(), "nothing is answered");
    // Every one is a violation: the first is logged, the others become one line with their number once the
    // period is over (`ro_game::violation::ViolationRecorder`, G-P8-34).
    h.clock.advance(std::time::Duration::from_secs(1));
    h.tick();
    let in_period = logs
        .text()
        .lines()
        .filter(|line| line.contains("ServerGetNpcClinet names no NPC of the level"))
        .count();
    assert_eq!(in_period, 1, "a second later the period goes on");
    h.clock.advance(ro_game::violation::REPEAT_INTERVAL);
    h.tick();
    let text = logs.text();
    let lines: Vec<&str> = text
        .lines()
        .filter(|line| line.contains("ServerGetNpcClinet names no NPC of the level"))
        .collect();
    assert_eq!(lines.len(), 2, "{text}");
    assert!(
        lines[1].contains(&format!("count={}", bad.len() - 1)),
        "{text}"
    );
    // Vacuum guard: the same path with the right checksum, or without one, resolves (one request
    // per tick: a repeat within a tick is answered once).
    let mark = h.client.delivered.len();
    h.request(&[by_path(AGATHA, level, udp::NPC_C.checksum)]);
    h.request(&[by_path(AGATHA, level, None)]);
    assert_eq!(h.inits_since(mark).len(), 2);
}

// ------------------------------------------------------------------------------------------------
// References
// ------------------------------------------------------------------------------------------------

/// Records the NetGUIDs of the object references it reads.
#[derive(Default)]
struct Refs(Vec<u64>);

impl RepContext for Refs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, object: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        self.0.push(object.net_guid);
        Ok(())
    }
}

/// The object references of a whole bunch of an actor of `class`: the new actor, the sub-object
/// headers, the property tapes of the classes the join opens and the `InitNpcClinet` parameters.
fn references(d: &Delivered, class: &'static ClassInfo) -> Vec<u64> {
    let mut refs = Refs::default();
    let mut r = d.data.reader();
    if d.open {
        let actor = read_new_actor(&mut r, true, &mut refs).unwrap();
        refs.0.push(actor.actor.0);
        if let Some(spawn) = actor.spawn {
            refs.0.push(spawn.archetype.0);
            refs.0.push(spawn.level.0);
        }
        if class.name == udp::MMO_PLAYER_CONTROLLER_C.name {
            ro_net_ue::replication::PlayerControllerInit::read(&mut r).unwrap();
        }
    }
    while r.remaining() > 0 {
        let header = read_content_block_header(&mut r, true, &mut refs).unwrap();
        if let ro_net_ue::replication::ContentObject::StablyNamed(g) = header.object {
            refs.0.push(g.0);
        }
        let payload = take(&mut r, header.payload_bits);
        let mut p = payload.reader();
        if header.has_rep_layout {
            let refs = &mut refs;
            match class.name {
                "MMOPlayerController_C" => {
                    udp::MmoPlayerControllerCRep::read_props(&mut p, refs).map(|_| ())
                }
                "MMOPlayerState_C" => udp::MmoPlayerStateCRep::read_props(&mut p, refs).map(|_| ()),
                "ModularPlayerCharacter_C" => {
                    udp::ModularPlayerCharacterCRep::read_props(&mut p, refs).map(|_| ())
                }
                "SocialGameState_C" => {
                    udp::SocialGameStateCRep::read_props(&mut p, refs).map(|_| ())
                }
                "WorldSettings" => udp::WorldSettingsRep::read_props(&mut p, refs).map(|_| ()),
                "ChatAreaMaradon_C" => {
                    udp::ChatAreaMaradonCRep::read_props(&mut p, refs).map(|_| ())
                }
                "NPC_C" => NpcCRep::read_props(&mut p, refs).map(|_| ()),
                other => panic!("no tape reader for {other}"),
            }
            .unwrap();
            continue;
        }
        while p.remaining() > 0 {
            let f = ro_net_ue::rpc::read_field_header(&mut p, class).unwrap();
            let params = take(&mut p, f.payload_bits);
            let info = ro_net_ue::rpc::rpc_info(class.name, f.index).unwrap();
            if info.name == "InitNpcClinet" {
                let init = decode::<pc::InitNpcClinetParams>(&params);
                refs.0.extend(init.npc.map(|n| n.net_guid));
            }
        }
    }
    refs.0.retain(|g| *g != 0);
    refs.0
}

#[tokio::test]
async fn no_reference_to_an_unexported_guid() {
    let mut h = Harness::new().await;
    h.join();
    let agatha = h.guid_of(AGATHA);
    let althea = h.guid_of(ALTHEA);
    h.request(&[ObjectRef::new(agatha.0), ObjectRef::new(althea.0)]);
    assert!(
        h.client.export_errors.is_empty(),
        "{:?}",
        h.client.export_errors
    );
    let opened: HashSet<u64> = h.opens.iter().map(|(_, g)| g.0).collect();
    let mut checked = HashMap::new();
    for (i, d) in h.client.delivered.iter().enumerate() {
        if d.channel == 0 {
            continue;
        }
        let class = h.class_of(d.channel);
        let known = &h.client.learned[..h.client.known_at[i]];
        for guid in references(d, class) {
            let g = NetGuid(guid);
            if g.is_static() {
                // A static object is resolved by the path its export gave before (the prototype's
                // ch 338/341 finding: a reference to an unexported NPC fails the channel).
                assert!(
                    known.contains(&guid),
                    "{}: static NetGUID {guid} ({:?}) referenced before its export",
                    class.name,
                    h.name_of(g)
                );
            } else {
                // A dynamic object is an actor of an open channel, or an NPC's AI controller,
                // which is never replicated (the client keeps it unmapped, as with the official
                // server).
                let ai = h.cache().lookup(g).is_some_and(|o| o.path.is_none())
                    && !opened.contains(&guid);
                assert!(
                    opened.contains(&guid) || ai,
                    "dynamic NetGUID {guid} unknown"
                );
            }
            *checked.entry(class.name).or_insert(0usize) += 1;
        }
    }
    // Vacuum guard: the opens of every class and the two answers were walked.
    for class in [
        "MMOPlayerController_C",
        "MMOPlayerState_C",
        "ModularPlayerCharacter_C",
        "SocialGameState_C",
        "WorldSettings",
        "ChatAreaMaradon_C",
        "NPC_C",
    ] {
        assert!(
            checked.get(class).copied().unwrap_or(0) > 0,
            "{class} not walked: {checked:?}"
        );
    }
    assert!(h.inits_since(0).len() == 2);

    // G-Q-47: the answer side on its own. Each `InitNpcClinet` names its NPC, whose path the client
    // learned before the answer; and the same check against what the client knew at its first
    // delivery, before any NPC was exported, is red, so it can catch an answer sent too early.
    let pc_channel = h.pc_channel();
    let mut answered = Vec::new();
    for (i, d) in h.client.delivered.iter().enumerate() {
        if d.channel != pc_channel {
            continue;
        }
        for item in items(d, &udp::MMO_PLAYER_CONTROLLER_C) {
            let Item::Rpc("InitNpcClinet", params) = item else {
                continue;
            };
            let npc = decode::<pc::InitNpcClinetParams>(&params)
                .npc
                .expect("the answer names its NPC")
                .net_guid;
            assert!(
                h.client.learned[..h.client.known_at[i]].contains(&npc),
                "the answer names NetGUID {npc} before its export"
            );
            assert!(
                !h.client.learned[..h.client.known_at[0]].contains(&npc),
                "NetGUID {npc} was known before any NPC was exported"
            );
            answered.push(npc);
        }
    }
    answered.sort_unstable();
    let mut asked = vec![agatha.0, althea.0];
    asked.sort_unstable();
    assert_eq!(answered, asked);
}

// ------------------------------------------------------------------------------------------------
// Setup refusals
// ------------------------------------------------------------------------------------------------

fn bare_instance() -> Instance {
    let clock = Arc::new(ManualClock::new(START_MS));
    let (_tx, rx) = mpsc::channel(zone_join::QUEUE);
    Instance::new(
        ro_game::instance::InstanceId(9),
        ro_game::instance::InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        },
        zone_join::instance_deps(clock as Arc<dyn Clock>, FIRST_ACTOR_ID),
        rx,
    )
}

#[tokio::test]
async fn npc_actor_ids_stay_outside_the_player_range() {
    // Players take 9000..=9999 (zone_join); three NPCs from 8998 would take 8998..=9000.
    let mut overlapping = setup();
    overlapping.npc_actor_ids = ActorIdRange {
        first: 8998,
        last: 20_000,
    };
    assert_eq!(
        bare_instance().set_zone(overlapping).unwrap_err(),
        ZoneSetupError::ActorIdOverlap {
            first: 8998,
            last: 9000
        }
    );
    // Too few ids for three NPCs.
    let mut short = setup();
    short.npc_actor_ids = ActorIdRange {
        first: 257,
        last: 258,
    };
    assert_eq!(
        bare_instance().set_zone(short).unwrap_err(),
        ZoneSetupError::NpcActorIds { npcs: 3 }
    );
    // Vacuum guard: the ids right below the players' range fit.
    let mut below = setup();
    below.npc_actor_ids = ActorIdRange {
        first: 8997,
        last: 8999,
    };
    assert!(bare_instance().set_zone(below).is_ok());
}

#[tokio::test]
async fn a_level_actor_without_a_model_is_refused() {
    let mut s = setup();
    assert_eq!(
        s.level_actors.len(),
        4,
        "WorldSettings is not a level actor of the setup"
    );
    s.level_actors.push(LevelActorSetup {
        is_spawned: false,
        presentation: None,
        blueprint_class: None,
        actor: placed("GatheringNode_3", "GatheringNode_C", None),
        seed: None,
    });
    assert_eq!(
        bare_instance().set_zone(s).unwrap_err(),
        ZoneSetupError::LevelActorClass("GatheringNode_C".to_owned())
    );
    let mut twice = setup();
    let again = twice.level_actors[0].clone();
    twice.level_actors.push(again);
    assert!(matches!(
        bare_instance().set_zone(twice).unwrap_err(),
        ZoneSetupError::DuplicateLevelActor(_)
    ));
}

#[test]
fn the_world_settings_actor_is_the_levels_row() {
    // Not named: the content row decides.
    assert_eq!(setup().world_settings.as_deref(), Some(WORLD_SETTINGS));
    // Named as the row: accepted.
    let named = ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
        1,
        Some(WORLD_SETTINGS.to_owned()),
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    assert_eq!(named.world_settings.as_deref(), Some(WORLD_SETTINGS));
    // Another name: refused, never an actor the level does not have.
    let other = ZoneSetup::from_content(
        &content(),
        ZoneId(common::DORION),
        1,
        Some("WorldSettings_9".to_owned()),
        NPC_IDS,
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap_err();
    assert_eq!(
        other,
        ZoneSetupError::WorldSettingsName {
            given: "WorldSettings_9".to_owned(),
            level: WORLD_SETTINGS.to_owned(),
        }
    );
}

#[tokio::test]
async fn a_request_repeated_in_one_tick_is_answered_once() {
    let mut h = Harness::new().await;
    h.join();
    let agatha = h.guid_of(AGATHA);
    let mark = h.client.delivered.len();
    h.request(&[ObjectRef::new(agatha.0), ObjectRef::new(agatha.0)]);
    assert_eq!(h.inits_since(mark).len(), 1);
    // A later request is answered again (a client may load the NPC again).
    let mark = h.client.delivered.len();
    h.request(&[ObjectRef::new(agatha.0)]);
    assert_eq!(h.inits_since(mark).len(), 1);
}
