//! The reference session of the level actor tests (Task 35): the captured opens, answers and
//! requests of `tests/golden/2026-12-04/udp-bunches.jsonl` (capture `zone-20261204-141121-multi`)
//! and a run of the instance that joins a player and sends the client's captured
//! `ServerGetNpcClinet` requests. Shared by `level_actors_golden.rs` (seeds from the capture) and
//! `level_actors_content.rs` (seeds from the imported content). See `level_actors_golden.rs` for the
//! normalization.

#![allow(dead_code, clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use crate::ue_client::{AnyRefs, Client, Delivered, Item, call, decode, items, take};
use crate::zone_join;
use bytes::Bytes;
use ro_bitstream::{BitReader, BitWriter};
use ro_content::{LevelActor, NpcInitSeed, ValueStatus};
use ro_game::instance::{ActorIdRange, InstanceInput, UdpAttach};
use ro_game::zone::level_actors::LevelActorSetup;
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::export::{ConnectionPackageMap, ExportedObject, read_exports};
use ro_net_ue::netguid::{NetGuidAllocator, NetGuidError};
use ro_net_ue::replication::{
    ContentObject, read_content_block_header, read_new_actor, write_content_block,
    write_content_block_payload, write_new_actor,
};
use ro_net_ue::rpc::{read_field_header, rpc_info};
use ro_net_ue::{
    Bits, InitialSequences, MAX_SINGLE_BUNCH, NetGuid, NetGuidCache, PacketId, UeConnection,
    WireBunch,
};
use ro_pcap::load_fixture;
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::{FieldMask, RepContext, ReplicatedClass};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::udp::{self, NpcCRep, SocialGameStateCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};
use ro_util::{Clock, NpcId, ZoneId};
use serde_json::Value;
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use tokio::sync::mpsc;

pub const FIRST_RELIABLE: u16 = 832;
pub const CLIENT_ID: u8 = 4;
pub const LINK: UdpLinkId = UdpLinkId(5);
pub const FIRST_ACTOR_ID: u64 = 9000;
/// The captured `IRep` of the first NPC in name order.
pub const FIRST_NPC_ID: u64 = 257;
/// Maximum health of the NPCs whose open was not captured (not compared; K106 seeds 10000).
pub const UNCAPTURED_HEALTH: i32 = 10_000;
/// NetGUIDs for objects the capture does not show: above every captured one.
pub const SYNTHETIC_STATIC: u64 = 2_000_001;
pub const SYNTHETIC_DYNAMIC: u64 = 2_000_000;
/// Requests per client bunch: the client splits its requests over several bunches (c2s frames 1911
/// and 1937); 16 path references fit one packet.
pub const REQUESTS_PER_BUNCH: usize = 16;
pub const CHAT: &str = "ChatAreaMaradon_2";
pub const WORLD_SETTINGS: &str = "WorldSettings_1";

// ------------------------------------------------------------------------------------------------
// The capture
// ------------------------------------------------------------------------------------------------

#[derive(Clone)]
pub struct Rec {
    pub dir: String,
    pub role: String,
    pub class: String,
    pub channel: u32,
    pub frame: u64,
    pub bunch: WireBunch,
}

pub fn records() -> (Vec<Rec>, usize) {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let mut out = Vec::new();
    for v in &fx.records {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        if v.get("session").and_then(Value::as_u64) != Some(0) || s("role") == "control" {
            continue;
        }
        let bytes = hex::decode(s("hex")).unwrap();
        let bits = usize::try_from(v.get("bits").and_then(Value::as_u64).unwrap()).unwrap();
        let mut r = BitReader::new(&bytes, bits);
        let bunch = WireBunch::read(&mut r).unwrap();
        out.push(Rec {
            dir: s("dir").to_owned(),
            role: s("role").to_owned(),
            class: s("class").to_owned(),
            channel: u32::try_from(v.get("channel").and_then(Value::as_u64).unwrap()).unwrap(),
            frame: s("source_ref").rsplit('#').next().unwrap().parse().unwrap(),
            bunch,
        });
    }
    (out, fx.min_samples)
}

/// A logical server bunch: its export piece, if any, and its content piece.
#[derive(Clone)]
pub struct Logical {
    pub export: Option<Rec>,
    pub content: Rec,
}

/// The s2c logical bunches of `role` on actor channels, each reliable one once (a resend carries
/// the channel and sequence of its original and is skipped).
pub fn logicals(recs: &[Rec], role: &str) -> Vec<Logical> {
    let mut seen = HashSet::new();
    let mut pending: HashMap<u32, Rec> = HashMap::new();
    let mut long: HashSet<u32> = HashSet::new();
    let mut out = Vec::new();
    for rec in recs.iter().filter(|r| r.dir == "s2c" && r.role == role) {
        let h = rec.bunch.header();
        if let Some(seq) = h.ch_sequence
            && !seen.insert((rec.channel, seq))
        {
            continue;
        }
        if h.has_package_map_exports {
            pending.insert(rec.channel, rec.clone());
            continue;
        }
        // A bunch of more than one content piece (a large RPC bunch) is none of the compared ones.
        if h.partial && !h.partial_final {
            pending.remove(&rec.channel);
            long.insert(rec.channel);
            continue;
        }
        if long.remove(&rec.channel) {
            continue;
        }
        out.push(Logical {
            export: pending.remove(&rec.channel),
            content: rec.clone(),
        });
    }
    out
}

/// NetGUID → (name, outer) of every object a captured export piece gives a path.
pub fn export_names(recs: &[Rec]) -> HashMap<u64, (String, u64)> {
    fn walk(o: &ExportedObject, out: &mut HashMap<u64, (String, u64)>) {
        if let Some(path) = &o.path {
            out.insert(o.guid.0, (path.name.to_text().unwrap(), path.outer.guid.0));
            walk(&path.outer, out);
        }
    }
    let mut out = HashMap::new();
    for rec in recs
        .iter()
        .filter(|r| r.dir == "s2c" && r.bunch.header().has_package_map_exports)
    {
        for o in read_exports(&mut rec.bunch.data().reader()).unwrap() {
            walk(&o, &mut out);
        }
    }
    out
}

pub fn delivered(rec: &Rec) -> Delivered {
    Delivered {
        channel: rec.channel,
        data: rec.bunch.data().clone(),
        open: rec.bunch.header().open,
        reliable: rec.bunch.header().reliable,
        datagram: 0,
    }
}

/// A captured NPC open: its actor, `BehaviorComponent`, AI controller and tape.
pub struct NpcOpen {
    pub logical: Logical,
    pub actor: u64,
    pub behavior: u64,
    pub controller: u64,
    pub npc: i32,
    pub max_hp: i32,
    /// Its runtime actor id (`IRep`): the TCP actor id of its 0x03/0x05 entries.
    pub irep: i64,
}

pub fn npc_opens(recs: &[Rec]) -> Vec<NpcOpen> {
    logicals(recs, "actor_open")
        .into_iter()
        .filter(|l| l.content.class == "NPC_C")
        .map(|logical| {
            let data = logical.content.bunch.data().clone();
            let mut r = data.reader();
            let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap().actor.0;
            let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
            let tape = NpcCRep::read_props(
                &mut take(&mut r, header.payload_bits).reader(),
                &mut AnyRefs,
            )
            .unwrap()
            .values;
            let sub = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
            let ContentObject::StablyNamed(behavior) = sub.object else {
                panic!("NPC open without its sub-object block");
            };
            take(&mut r, sub.payload_bits);
            assert_eq!(r.remaining(), 0);
            NpcOpen {
                actor,
                behavior: behavior.0,
                controller: tape.controller.value().unwrap().net_guid,
                npc: *tape.spawn_s_sid.value().unwrap(),
                max_hp: *tape.max_hp.value().unwrap(),
                irep: *tape.i_rep.value().unwrap(),
                logical,
            }
        })
        .collect()
}

/// The NPC_C tape of an open's content, for failure messages.
pub fn npc_tape(data: &Bits) -> NpcCRep {
    let mut r = data.reader();
    read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    NpcCRep::read_props(
        &mut take(&mut r, header.payload_bits).reader(),
        &mut AnyRefs,
    )
    .unwrap()
    .values
}

/// A captured NPC open's content written again from its decoded parts, with `irep` in place of the
/// captured `IRep` when given.
pub fn npc_content_with_irep(data: &Bits, irep: Option<i64>) -> Bits {
    let mut r = data.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let mut tape = NpcCRep::read_props(
        &mut take(&mut r, header.payload_bits).reader(),
        &mut AnyRefs,
    )
    .unwrap();
    let sub = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    assert_eq!(sub.payload_bits, 0);
    assert_eq!(r.remaining(), 0);
    if let Some(irep) = irep {
        tape.values.i_rep.set(irep);
    }
    let mut w = BitWriter::new();
    write_new_actor(&actor, &mut AnyRefs, &mut w).unwrap();
    write_content_block(
        &tape.values,
        &ContentObject::Actor,
        &tape.received,
        &mut AnyRefs,
        &mut w,
    )
    .unwrap();
    write_content_block_payload(&sub.object, false, &BitWriter::new(), &mut AnyRefs, &mut w)
        .unwrap();
    Bits::from_writer(w)
}

/// The captured `InitNpcClinet` answers by NPC NetGUID.
pub fn answers(recs: &[Rec]) -> BTreeMap<u64, (Logical, pc::InitNpcClinetParams)> {
    let mut out = BTreeMap::new();
    for logical in logicals(recs, "pc_sequence") {
        if logical.content.class != "MMOPlayerController_C" {
            continue;
        }
        for item in items(&delivered(&logical.content), &udp::MMO_PLAYER_CONTROLLER_C) {
            if let Item::Rpc("InitNpcClinet", params) = item {
                let init = decode::<pc::InitNpcClinetParams>(&params);
                let npc = init.npc.as_ref().unwrap().net_guid;
                out.insert(npc, (logical.clone(), init));
            }
        }
    }
    out
}

/// The client's `ServerGetNpcClinet` references of the capture, in order.
pub fn requests(recs: &[Rec]) -> Vec<ObjectRef> {
    let mut out = Vec::new();
    // Every c2s bunch of the PlayerController channel: the fixture files one of them (frame 1937,
    // HaldunQuest) as a packet mate.
    let pc = recs
        .iter()
        .find(|r| r.dir == "c2s" && r.class == "MMOPlayerController_C")
        .unwrap()
        .channel;
    let mut seen = HashSet::new();
    for rec in recs.iter().filter(|r| r.dir == "c2s" && r.channel == pc) {
        if let Some(seq) = rec.bunch.header().ch_sequence
            && !seen.insert(seq)
        {
            continue;
        }
        let mut r = rec.bunch.data().reader();
        while r.remaining() > 0 {
            let header = read_content_block_header(&mut r, false, &mut AnyRefs).unwrap();
            let payload = take(&mut r, header.payload_bits);
            if header.object != ContentObject::Actor {
                continue;
            }
            let mut p = payload.reader();
            while p.remaining() > 0 {
                let f = read_field_header(&mut p, &udp::MMO_PLAYER_CONTROLLER_C).unwrap();
                let params = take(&mut p, f.payload_bits);
                if rpc_info("MMOPlayerController_C", f.index).unwrap().name == "ServerGetNpcClinet"
                {
                    out.push(decode::<pc::ServerGetNpcClinetParams>(&params).npc.unwrap());
                }
            }
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------
// NetGUID normalization
// ------------------------------------------------------------------------------------------------

/// Hands out fixed NetGUIDs per kind, in order, then synthetic ones.
pub struct Script {
    pub statics: VecDeque<NetGuid>,
    pub dynamics: VecDeque<NetGuid>,
    pub next_static: u64,
    pub next_dynamic: u64,
}

impl NetGuidAllocator for Script {
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        let (queue, counter) = if is_static {
            (&mut self.statics, &mut self.next_static)
        } else {
            (&mut self.dynamics, &mut self.next_dynamic)
        };
        Ok(queue.pop_front().unwrap_or_else(|| {
            let g = NetGuid(*counter);
            *counter += 2;
            g
        }))
    }
}

// ------------------------------------------------------------------------------------------------
// The server
// ------------------------------------------------------------------------------------------------

/// Where the level's actors and their seeds come from.
pub enum Level {
    /// Built from the capture: the 47 NPCs the answers name with the values their answers carry,
    /// the chat area (see the golden test's module documentation).
    Capture,
    /// The content's level actors (`ZoneSetup::from_content`), WorldSettings excluded.
    Content(Vec<LevelActorSetup>),
}

/// One of our `InitNpcClinet` answers as the client received it.
pub struct OurAnswer {
    /// The export piece of the bunch, if it had one.
    pub export: Option<Bits>,
    /// The content of the bunch.
    pub content: Bits,
    pub reliable: bool,
    /// The NetGUIDs the client had been sent a path for when it sent the request: what the server
    /// knew acknowledged when it wrote the answer (every request packet acknowledges everything the
    /// client received before it).
    pub acked: Vec<NetGuid>,
}

pub struct Run {
    pub instance: ro_game::instance::Instance,
    pub client: Client,
    /// Our actor channels: actor NetGUID → channel.
    pub channels: HashMap<u64, u32>,
    pub cache_names: HashMap<u64, String>,
    /// Our answers by NPC NetGUID.
    pub answers: HashMap<u64, OurAnswer>,
    /// The client's request count.
    pub requests: usize,
}

impl Run {
    pub fn cache(&self) -> &NetGuidCache {
        self.instance.zone().unwrap().netguids()
    }

    /// Our pieces on the channel of `actor`, in processing order.
    pub fn pieces_of(&self, actor: u64) -> Vec<&WireBunch> {
        let channel = self.channels[&actor];
        self.client
            .pieces
            .iter()
            .filter(|p| p.header().ch_index == channel)
            .collect()
    }
}

/// The level of [`Level::Capture`]: (name, setup), sorted by name.
fn capture_level(
    names: &HashMap<u64, (String, u64)>,
    opens: &[NpcOpen],
    replies: &BTreeMap<u64, (Logical, pc::InitNpcClinetParams)>,
    chat: u64,
) -> Vec<LevelActorSetup> {
    let mut level = Vec::new();
    for (i, (guid, (_, init))) in replies.iter().enumerate() {
        let name = names[guid].0.clone();
        let open = opens.iter().find(|o| o.actor == *guid);
        let npc = open.map_or(900_000 + i32::try_from(i).unwrap(), |o| o.npc);
        let seed = NpcInitSeed {
            npc_id: NpcId(npc),
            name: init
                .npc_name
                .as_ref()
                .map_or(String::new(), |n| n.to_text().unwrap()),
            npc_type: init.npc_type.unwrap_or(0),
            selling_group: init.selling_grup.unwrap_or(0),
            level: init.npc_level.unwrap_or(0),
            title: init.npc_title.unwrap_or(0),
            box_drop_type: init.box_drop_type.unwrap_or(0),
            maximum_health: open.map_or(UNCAPTURED_HEALTH, |o| o.max_hp),
            // Not on the UDP wire (the TCP 0x03/0x05 entry carries it; `actor_list_golden.rs`).
            maximum_mana: None,
            status: ValueStatus::Observed,
        };
        level.push(LevelActorSetup {
            is_spawned: false,
            presentation: None,
            blueprint_class: None,
            actor: LevelActor {
                actor_name: name,
                actor_class: udp::NPC_C.name.to_owned(),
                npc_id: Some(NpcId(npc)),
                placement: None,
            },
            seed: Some(seed),
        });
    }
    // NPCs of one id answer alike.
    for a in &level {
        for b in &level {
            if a.actor.npc_id == b.actor.npc_id {
                assert_eq!(
                    a.seed, b.seed,
                    "{} and {} share an id",
                    a.actor.actor_name, b.actor.actor_name
                );
            }
        }
    }
    level.push(LevelActorSetup {
        is_spawned: false,
        presentation: None,
        blueprint_class: None,
        actor: LevelActor {
            actor_name: names[&chat].0.clone(),
            actor_class: udp::CHAT_AREA_MARADON_C.name.to_owned(),
            npc_id: None,
            placement: None,
        },
        seed: None,
    });
    level
}

/// One tick of `instance` with `input`; the datagrams it sent.
fn step(
    instance: &mut ro_game::instance::Instance,
    inbound: &mpsc::Sender<InstanceInput>,
    out: &mut mpsc::Receiver<OutboundDatagram>,
    now: std::time::Instant,
    input: InstanceInput,
) -> Vec<Vec<u8>> {
    inbound.try_send(input).unwrap();
    instance.tick(now);
    let mut sent = Vec::new();
    // Other outbound messages (close, short timeout) are for the endpoint.
    while let Ok(datagram) = out.try_recv() {
        if let OutboundDatagram::Send { bytes, .. } = datagram {
            sent.push(bytes.to_vec());
        }
    }
    sent
}

/// The join of a player and the client's `ServerGetNpcClinet` requests of the capture. The first
/// request bunch leaves before the client received the join (so its answers find nothing
/// acknowledged and carry their exports); the others after it.
pub async fn run(source: Level) -> Run {
    let (recs, _) = records();
    let names = export_names(&recs);
    let opens = npc_opens(&recs);
    let replies = answers(&recs);
    let guid_of = |name: &str| -> u64 {
        *names
            .iter()
            .find(|(_, (n, _))| n == name)
            .unwrap_or_else(|| panic!("no export of {name}"))
            .0
    };
    let mut level = match source {
        Level::Capture => capture_level(&names, &opens, &replies, guid_of(CHAT)),
        Level::Content(level) => level,
    };
    level.sort_by(|a, b| a.actor.actor_name.cmp(&b.actor.actor_name));
    assert_eq!(level.len(), 48, "47 NPCs and the chat area");

    // The order the server assigns NetGUIDs: the world, the level actors in name order, the join.
    let with_outer = |name: &str| {
        let g = guid_of(name);
        [NetGuid(g), NetGuid(names[&g].1)]
    };
    let persistent = with_outer("PersistentLevel");
    let world = with_outer("L_Dorion");
    let mut statics = vec![persistent[0], world[0], world[1]];
    statics.extend(with_outer("MMOGame_C"));
    statics.extend(with_outer("SpectatorPawn"));
    statics.push(NetGuid(guid_of(WORLD_SETTINGS)));
    let mut dynamics = vec![NetGuid(SYNTHETIC_DYNAMIC - 2)];
    let mut synthetic_static = SYNTHETIC_STATIC + 1_000;
    let mut synthetic_dynamic = SYNTHETIC_DYNAMIC + 1_000;
    let mut level_guids = Vec::new();
    for setup in &level {
        let guid = guid_of(&setup.actor.actor_name);
        level_guids.push((guid, setup.actor.actor_name.clone()));
        statics.push(NetGuid(guid));
        if setup.actor.actor_class != udp::NPC_C.name {
            continue;
        }
        match opens.iter().find(|o| o.actor == guid) {
            Some(open) => {
                statics.push(NetGuid(open.behavior));
                dynamics.push(NetGuid(open.controller));
            }
            None => {
                statics.push(NetGuid(synthetic_static));
                dynamics.push(NetGuid(synthetic_dynamic));
                synthetic_static += 2;
                synthetic_dynamic += 2;
            }
        }
    }
    let script = Script {
        statics: statics.into(),
        dynamics: dynamics.into(),
        next_static: SYNTHETIC_STATIC + 100_000,
        next_dynamic: SYNTHETIC_DYNAMIC + 100_000,
    };

    let level_path = names[&world[1].0].0.clone();
    let setup = ZoneSetup {
        zone: ZoneId(crate::common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: 1,
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path,
        world_settings: Some(WORLD_SETTINGS.to_owned()),
        level_actors: level,
        npc_actor_ids: ActorIdRange {
            first: FIRST_NPC_ID,
            last: FIRST_ACTOR_ID - 1,
        },
        spawned_actor_ids: ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
        game_state: SocialGameStateCRep::default(),
        game_state_fields: FieldMask::empty(),
        world_time_at_start_s: 0.0,
        elapsed_at_start_s: 0,
        netguids: NetGuidCache::with_allocator(Box::new(script)),
    };
    let zone = zone_join::zone_with_player(setup, FIRST_ACTOR_ID, 1_796_000_000_000).await;
    let zone_join::Zone {
        clock,
        mut instance,
        inbound,
        character,
        admission,
        ..
    } = zone;
    let now = clock.now();

    let sequences = InitialSequences {
        server: FIRST_RELIABLE - 1 + 4 * 1024,
        client: 9030,
    };
    let mut client = Client::new(CLIENT_ID, sequences.server, sequences.client);
    let mut conn = UeConnection::new(CLIENT_ID, sequences, now);
    let first = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 100_000 })]);
    conn.on_datagram(&client.packet(&[first]), now).unwrap();
    let (out_tx, mut out) = mpsc::channel(4096);
    let attach = InstanceInput::UdpAttach(Box::new(UdpAttach {
        character,
        admission,
        link: LINK,
        addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_001)),
        conn: Box::new(conn),
        out: out_tx,
    }));
    let welcome = step(&mut instance, &inbound, &mut out, now, attach);
    for d in &welcome {
        client.receive(d);
    }
    let join = client.control(&[
        NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
        NmtMessage::Join(Join {}),
    ]);
    let datagram = client.packet(&[join]);
    let udp = |datagram: Vec<u8>| InstanceInput::Udp {
        character,
        link: LINK,
        client_id: CLIENT_ID,
        datagram: Bytes::from(datagram),
    };
    // The join, held back from the client until its first request has left.
    let held = step(&mut instance, &inbound, &mut out, now, udp(datagram));
    // The PlayerController's channel (the first open), read by a second client of the same
    // connection.
    let mut probe = Client::new(CLIENT_ID, sequences.server, sequences.client);
    // It sends the client's two packets, so that the server's acknowledgements match.
    for msgs in [
        vec![NmtMessage::Netspeed(Netspeed { rate: 100_000 })],
        vec![
            NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
            NmtMessage::Join(Join {}),
        ],
    ] {
        let bunch = probe.control(&msgs);
        probe.packet(&[bunch]);
    }
    for d in welcome.iter().chain(&held) {
        probe.receive(d);
    }
    let pc_channel = probe.delivered.iter().find(|d| d.open).unwrap().channel;

    // The client asks for every NPC, with the references of its captured requests, in bunches that
    // fit a packet (it split them too, c2s frames 1911 and 1937).
    let refs = requests(&recs);
    let mut ours = HashMap::new();
    let mut held = Some(held);
    for chunk in refs.chunks(REQUESTS_PER_BUNCH) {
        let acked = client
            .learned
            .iter()
            .copied()
            .map(NetGuid)
            .collect::<Vec<_>>();
        let fields: Vec<_> = chunk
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
        let bunch = client.actor_calls(pc_channel, true, &fields);
        let datagram = client.packet(&[bunch]);
        let sent = step(&mut instance, &inbound, &mut out, now, udp(datagram));
        for d in held.take().unwrap_or_default() {
            client.receive(&d);
        }
        let mark = client.pieces.len();
        for d in sent {
            client.receive(&d);
        }
        // Our answers: an optional export piece, then the content piece.
        let mut export = None;
        for piece in client.pieces[mark..]
            .iter()
            .filter(|p| p.header().ch_index == pc_channel)
        {
            let h = piece.header();
            if h.has_package_map_exports {
                export = Some(piece.data().clone());
                continue;
            }
            assert!(
                !h.partial || h.partial_final,
                "an answer of more than two pieces"
            );
            let d = Delivered {
                channel: pc_channel,
                data: piece.data().clone(),
                open: false,
                reliable: h.reliable,
                datagram: 0,
            };
            for item in items(&d, &udp::MMO_PLAYER_CONTROLLER_C) {
                if let Item::Rpc("InitNpcClinet", params) = item {
                    let init = decode::<pc::InitNpcClinetParams>(&params);
                    let answer = OurAnswer {
                        export: export.take(),
                        content: piece.data().clone(),
                        reliable: h.reliable,
                        acked: acked.clone(),
                    };
                    assert!(
                        ours.insert(init.npc.unwrap().net_guid, answer).is_none(),
                        "one answer per NPC"
                    );
                }
            }
        }
    }
    let mut channels = HashMap::new();
    for d in client.delivered.iter().filter(|d| d.open) {
        let actor = read_new_actor(&mut d.data.reader(), true, &mut AnyRefs).unwrap();
        channels.insert(actor.actor.0, d.channel);
    }
    let cache = instance.zone().unwrap().netguids();
    let cache_names: HashMap<u64, String> = level_guids
        .into_iter()
        .map(|(guid, name)| {
            let path = cache.lookup(NetGuid(guid)).unwrap().path.as_ref().unwrap();
            assert_eq!(path.name.to_text().unwrap(), name, "the scripted NetGUID");
            (guid, name)
        })
        .collect();
    Run {
        instance,
        client,
        channels,
        cache_names,
        answers: ours,
        requests: refs.len(),
    }
}

// ------------------------------------------------------------------------------------------------
// Exports
// ------------------------------------------------------------------------------------------------

/// The NetGUIDs a captured export piece writes without a path although the same section did not
/// write their path before: the objects the client had acknowledged (`ShouldSendFullPath` checks
/// the acknowledgement and the current export bunch).
pub fn captured_acks(captured: &Rec) -> Vec<NetGuid> {
    fn walk(o: &ExportedObject, with_path: &mut Vec<NetGuid>, acked: &mut Vec<NetGuid>) {
        if !o.guid.is_valid() {
            return;
        }
        match &o.path {
            Some(path) => {
                walk(&path.outer, with_path, acked);
                with_path.push(o.guid);
            }
            None if with_path.contains(&o.guid) => {}
            None => acked.push(o.guid),
        }
    }
    let mut with_path = Vec::new();
    let mut acked = Vec::new();
    for o in read_exports(&mut captured.bunch.data().reader()).unwrap() {
        walk(&o, &mut with_path, &mut acked);
    }
    acked
}

/// The export section the connection's package map writes for `references` when the client has
/// acknowledged `acked`; `None` when nothing needs an export.
pub fn exports_with_acked(
    acked: &[NetGuid],
    references: &[NetGuid],
    cache: &NetGuidCache,
) -> Option<Bits> {
    let mut map = ConnectionPackageMap::new();
    map.commit(PacketId(1), acked);
    map.on_delivered(PacketId(1));
    let sections = map
        .write_exports(references, cache, MAX_SINGLE_BUNCH)
        .unwrap();
    assert!(sections.len() <= 1, "one export section");
    sections
        .into_iter()
        .next()
        .map(|s| Bits::from_writer(s.bits))
}

/// Records the NetGUIDs of the object references it reads, in order.
#[derive(Default)]
pub struct Refs(pub Vec<NetGuid>);

impl RepContext for Refs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, object: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        self.0.push(NetGuid(object.net_guid));
        Ok(())
    }
}

/// The NetGUIDs an NPC open's content references, in the order the server writes them (the new
/// actor, the tape's object properties, the sub-object block header), each once: the references
/// the connection's package map exports for.
pub fn npc_open_references(content: &Bits) -> Vec<NetGuid> {
    let mut r = content.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    let mut refs = vec![actor.actor];
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let mut tape = Refs::default();
    NpcCRep::read_props(&mut take(&mut r, header.payload_bits).reader(), &mut tape).unwrap();
    refs.extend(tape.0);
    let sub = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let ContentObject::StablyNamed(behavior) = sub.object else {
        panic!("NPC open without its sub-object block");
    };
    refs.push(behavior);
    let mut out: Vec<NetGuid> = Vec::new();
    for g in refs {
        if g.is_valid() && !out.contains(&g) {
            out.push(g);
        }
    }
    out
}

/// Every header field but the channel index (and, for an export piece, its size) and the data.
pub fn same_piece(ours: &WireBunch, theirs: &WireBunch, data: bool) -> Result<(), String> {
    let mut h = ours.header().clone();
    h.ch_index = theirs.header().ch_index;
    if !data {
        h.bunch_data_bits = theirs.header().bunch_data_bits;
    }
    if &h != theirs.header() {
        return Err(format!("header {h:?} vs {:?}", theirs.header()));
    }
    if data && ours.data() != theirs.data() {
        return Err(format!(
            "payload differs: {} vs {} bits",
            ours.data().len(),
            theirs.data().len()
        ));
    }
    Ok(())
}
