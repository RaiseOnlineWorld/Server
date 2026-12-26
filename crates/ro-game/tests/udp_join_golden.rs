//! Golden test of the UDP join (Task 33, R-PROTO-8, R-TEST-3/4) against the reference session of
//! `tests/golden/2026-12-04/udp-bunches.jsonl` (capture `zone-20261204-141121-multi`, frames
//! 1450–1486): the instance writes the join of a player built from the capture's decoded values,
//! through a real `UeConnection`, and every bunch the simulated client processes is compared with
//! the captured one, bunch header and payload bit for bit. No tolerance: a difference is fixed in
//! the code or the catalog, never in the fixture.
//!
//! Normalization (fact `udp.netguid.values_session_dependent`):
//! - NetGUIDs: the instance's cache gets an allocator that hands out the captured NetGUIDs in the
//!   order the server assigns them (the world at instance start, then the join; see
//!   `ZoneNet::new` and the session's join). The captured values are read from the capture's own
//!   export sections and opens, by object name.
//! - Channel indices: the official server had other actors open, so its channels are 3, 20, 43,
//!   44, 46; ours are the lowest free ones. Channels are mapped by class; every other header field
//!   is compared, the reliable sequences included (the connection's initial packet sequence is
//!   chosen so that its first reliable sequence is the captured 832).
//! - State: the player (name, actor id = IRep, vitals, spawn and pawn location, facing) and the
//!   world-system values of `SocialGameState_C` (taxes, king and castle-war state, the other
//!   channels; Phase 1 has none of those systems) are the capture's decoded values, given to the
//!   server as its state; the world clocks are the capture's at the instance start, with the
//!   clock standing still. Everything else comes from the catalog and the code.
//!
//! Not compared, each for a reason:
//! - the pawn's property update right after its open (frame 1484, MaxHp 816, MaxMana 1964,
//!   gear score 180): the official server opened the pawn before its item bonuses were applied;
//!   this server's player is complete at the open, so nothing is pending.
//! - the `ChatAreaMaradon_C` open (frame 1485): a level actor of Task 35.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation
)]

mod common;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use bytes::Bytes;
use glam::Vec3;
use ro_bitstream::BitReader;
use ro_game::instance::{ActorIdRange, Instance, InstanceInput, UdpAttach};
use ro_game::zone::world_actors::ZoneSetup;
use ro_game::zone::{OutboundDatagram, UdpLinkId};
use ro_net_ue::export::{ExportedObject, read_exports};
use ro_net_ue::netguid::{NetGuidAllocator, NetGuidError};
use ro_net_ue::replication::{
    PlayerControllerInit, SpawnRotation, SpawnVector, read_content_block_header, read_new_actor,
};
use ro_net_ue::{Bits, InitialSequences, NetGuid, NetGuidCache, UeConnection, WireBunch};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::nmt::{Join, Netspeed, NmtMessage};
use ro_protocol::rep::{FieldUpdates, ReplicatedClass};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{
    MmoPlayerControllerCRep, MmoPlayerStateCRep, ModularPlayerCharacterCRep, SocialGameStateCRep,
};
use ro_util::{Clock, ZoneId};
use serde_json::Value;
use std::collections::{HashMap, VecDeque};
use std::net::{Ipv4Addr, SocketAddr};
use std::sync::{Arc, Mutex};
use tokio::sync::mpsc;
use ue_client::{AnyRefs, Client, Item, items, take};

/// The last frame of the join in the reference capture.
const LAST_JOIN_FRAME: u64 = 1486;
/// The first reliable sequence of every captured channel of the session.
const FIRST_RELIABLE: u16 = 832;
const CLIENT_ID: u8 = 4;
const LINK: UdpLinkId = UdpLinkId(5);

// ------------------------------------------------------------------------------------------------
// The capture
// ------------------------------------------------------------------------------------------------

struct Rec {
    channel: u32,
    class: String,
    frame: u64,
    bunch: WireBunch,
}

fn class_table(name: &str) -> &'static ClassInfo {
    ro_net_ue::rpc::class_info(name).unwrap_or_else(|| panic!("class {name}"))
}

/// The server pieces of the reference session's join, in capture order.
fn captured() -> (Vec<Rec>, usize) {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let mut out = Vec::new();
    for v in &fx.records {
        let s = |k: &str| v.get(k).and_then(Value::as_str).unwrap_or_default();
        if v.get("session").and_then(Value::as_u64) != Some(0)
            || s("dir") != "s2c"
            || !matches!(s("role"), "actor_open" | "pc_sequence")
        {
            continue;
        }
        let frame: u64 = s("source_ref").rsplit('#').next().unwrap().parse().unwrap();
        if frame > LAST_JOIN_FRAME {
            continue;
        }
        let bytes = hex::decode(s("hex")).unwrap();
        let bits = usize::try_from(v.get("bits").and_then(Value::as_u64).unwrap()).unwrap();
        let mut r = BitReader::new(&bytes, bits);
        let bunch = WireBunch::read(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        out.push(Rec {
            channel: u32::try_from(v.get("channel").and_then(Value::as_u64).unwrap()).unwrap(),
            class: s("class").to_owned(),
            frame,
            bunch,
        });
    }
    (out, fx.min_samples)
}

/// Joins the data pieces of a channel's logical bunch that starts at `at`; returns the data and the
/// index after it.
fn logical(recs: &[&Rec], at: usize) -> (Bits, usize) {
    let mut data = Bits::new();
    let mut i = at;
    loop {
        let h = recs[i].bunch.header();
        if !h.has_package_map_exports {
            data.append(recs[i].bunch.data());
        }
        i += 1;
        if !h.partial || h.partial_final {
            return (data, i);
        }
    }
}

/// The content of the open of `class`.
fn open_content(recs: &[Rec], class: &str) -> Bits {
    let pieces: Vec<&Rec> = recs.iter().filter(|r| r.class == class).collect();
    assert!(pieces[0].bunch.header().open, "{class}: first piece opens");
    logical(&pieces, 0).0
}

/// Decodes an open: its new actor and the tape of `T`.
fn decode_open<T: ReplicatedClass>(
    content: &Bits,
) -> (ro_net_ue::replication::NewActor, FieldUpdates<T>) {
    let mut r = content.reader();
    let actor = read_new_actor(&mut r, true, &mut AnyRefs).unwrap();
    if T::CLASS.name == "MMOPlayerController_C" {
        PlayerControllerInit::read(&mut r).unwrap();
    }
    let header = read_content_block_header(&mut r, true, &mut AnyRefs).unwrap();
    let payload = take(&mut r, header.payload_bits);
    let tape = T::read_props(&mut payload.reader(), &mut AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0);
    (actor, tape)
}

/// Name → (NetGUID, outer NetGUID) of every object the captured export sections carry.
fn exported_names(recs: &[Rec]) -> HashMap<String, (NetGuid, NetGuid)> {
    fn walk(o: &ExportedObject, out: &mut HashMap<String, (NetGuid, NetGuid)>) {
        if let Some(path) = &o.path {
            out.insert(path.name.to_text().unwrap(), (o.guid, path.outer.guid));
            walk(&path.outer, out);
        }
    }
    let mut out = HashMap::new();
    for rec in recs
        .iter()
        .filter(|r| r.bunch.header().has_package_map_exports)
    {
        let mut r = rec.bunch.data().reader();
        for o in read_exports(&mut r).unwrap() {
            walk(&o, &mut out);
        }
    }
    out
}

// ------------------------------------------------------------------------------------------------
// NetGUID normalization
// ------------------------------------------------------------------------------------------------

/// Hands out fixed NetGUIDs per kind, in order.
#[derive(Clone, Default)]
struct Script(Arc<Mutex<(VecDeque<NetGuid>, VecDeque<NetGuid>)>>);

impl NetGuidAllocator for Script {
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        let mut q = self.0.lock().unwrap();
        let queue = if is_static { &mut q.0 } else { &mut q.1 };
        queue
            .pop_front()
            .ok_or(NetGuidError::Exhausted { is_static })
    }
}

// ------------------------------------------------------------------------------------------------
// The server
// ------------------------------------------------------------------------------------------------

struct Run {
    client: Client,
    /// Our actor channels in open order.
    opens: Vec<u32>,
    /// Static and dynamic NetGUIDs the server did not take (must be none).
    left: (usize, usize),
}

async fn run_join() -> Run {
    let (recs, _) = captured();
    let names = exported_names(&recs);
    let guid = |name: &str| {
        names
            .get(name)
            .unwrap_or_else(|| panic!("no export of {name}"))
            .0
    };
    let with_outer = |name: &str| {
        let (g, outer) = names[name];
        [g, outer]
    };

    let (pc_actor, pc_tape) =
        decode_open::<MmoPlayerControllerCRep>(&open_content(&recs, "MMOPlayerController_C"));
    let (ps_actor, ps_tape) =
        decode_open::<MmoPlayerStateCRep>(&open_content(&recs, "MMOPlayerState_C"));
    let (pawn_actor, pawn_tape) =
        decode_open::<ModularPlayerCharacterCRep>(&open_content(&recs, "ModularPlayerCharacter_C"));
    let (gs_actor, gs_tape) =
        decode_open::<SocialGameStateCRep>(&open_content(&recs, "SocialGameState_C"));

    // The order the server assigns them: the world at instance start, then the join.
    let level = with_outer("PersistentLevel");
    let world = names["L_Dorion"];
    let mut statics: Vec<NetGuid> = vec![level[0], world.0, world.1];
    statics.extend(with_outer("MMOGame_C"));
    statics.extend(with_outer("SpectatorPawn"));
    statics.push(guid("WorldSettings_1"));
    statics.extend(with_outer("Default__MMOPlayerController_C"));
    statics.extend(with_outer("MMOHud_C"));
    statics.extend(with_outer("Default__MMOPlayerState_C"));
    statics.extend(with_outer("Default__ModularPlayerCharacter_C"));
    statics.extend(with_outer("Default__SocialGameState_C"));
    let dynamics = vec![
        gs_actor.actor,
        pc_actor.actor,
        ps_actor.actor,
        pawn_actor.actor,
    ];
    let script = Script::default();
    *script.0.lock().unwrap() = (statics.into(), dynamics.into());

    // The world, as the capture shows it.
    let gs = gs_tape.values;
    let setup = ZoneSetup {
        zone: ZoneId(common::DORION),
        zone_name: "Dorion".to_owned(),
        channel: u32::try_from(
            *gs.current_channel_spesific_rules_channel_id
                .value()
                .unwrap(),
        )
        .unwrap(),
        channel_rules: ro_game::world::ChannelRules::default(),
        is_event_zone: false,
        level_path: names
            .iter()
            .find(|(_, (g, _))| *g == world.1)
            .map(|(n, _)| n.clone())
            .unwrap(),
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
        world_time_at_start_s: *gs.replicated_world_time_seconds_double.value().unwrap(),
        elapsed_at_start_s: *gs.elapsed_time.value().unwrap(),
        game_state_fields: gs_tape.received,
        game_state: gs,
        netguids: NetGuidCache::with_allocator(Box::new(script.clone())),
    };

    // The player of a zone TCP login (Task 32), with the state the capture shows.
    let pawn_values = &pawn_tape.values;
    let irep = pawn_values.i_rep.value().unwrap().unsigned_abs();
    let zone = zone_join::zone_with_player(setup, irep, 1_796_000_000_000).await;
    let zone_join::Zone {
        clock,
        mut instance,
        inbound,
        character,
        admission,
        ..
    } = zone;
    let id = instance.player_id(character).unwrap();
    let player = instance.player_mut(id).unwrap();
    assert_eq!(
        player.actor_id.get(),
        irep,
        "the entry's actor id is the IRep"
    );
    let pc_values = &pc_tape.values;
    let spawn = pc_values.spawn_location.value().unwrap();
    player.spawn_location = Vec3::new(spawn.x as f32, spawn.y as f32, spawn.z as f32);
    let pawn_spawn = pawn_actor.spawn.unwrap();
    let Some(SpawnVector::Quantized(location)) = pawn_spawn.location else {
        panic!("pawn location");
    };
    let [x, y, z] = location.to_vector();
    player.unit.position = Vec3::new(x as f32, y as f32, z as f32);
    let Some(SpawnRotation::Quantized(rotation)) = pawn_spawn.rotation else {
        panic!("pawn rotation");
    };
    player.unit.yaw_deg = rotation.to_degrees().1 as f32;
    player.unit.health = *pawn_values.hp.value().unwrap();
    player.unit.max_health = *pawn_values.max_hp.value().unwrap();
    player.unit.mana = *pawn_values.mana.value().unwrap();
    player.unit.max_mana = *pawn_values.max_mana.value().unwrap();
    player.name = ps_tape
        .values
        .player_name_private
        .value()
        .unwrap()
        .to_text()
        .unwrap();

    // The connection: its first reliable sequence is the captured one (initial sequence + 1).
    let sequences = InitialSequences {
        server: FIRST_RELIABLE - 1 + 4 * 1024,
        client: 9030,
    };
    let mut client = Client::new(CLIENT_ID, sequences.server, sequences.client);
    let mut conn = UeConnection::new(CLIENT_ID, sequences, clock.now());
    let first = client.control(&[NmtMessage::Netspeed(Netspeed { rate: 100_000 })]);
    conn.on_datagram(&client.packet(&[first]), clock.now())
        .unwrap();
    let (out_tx, mut out) = mpsc::channel(4096);
    let mut deliver = |instance: &mut Instance, client: &mut Client, input: InstanceInput| {
        inbound.try_send(input).unwrap();
        instance.tick(clock.now());
        // Other outbound messages (close, short timeout) are for the endpoint.
        while let Ok(datagram) = out.try_recv() {
            if let OutboundDatagram::Send { bytes, .. } = datagram {
                client.receive(&bytes);
            }
        }
    };
    deliver(
        &mut instance,
        &mut client,
        InstanceInput::UdpAttach(Box::new(UdpAttach {
            character,
            admission,
            link: LINK,
            addr: SocketAddr::from((Ipv4Addr::LOCALHOST, 50_001)),
            conn: Box::new(conn),
            out: out_tx,
        })),
    );
    let join = client.control(&[
        NmtMessage::Netspeed(Netspeed { rate: 100_000 }),
        NmtMessage::Join(Join {}),
    ]);
    let datagram = client.packet(&[join]);
    deliver(
        &mut instance,
        &mut client,
        InstanceInput::Udp {
            character,
            link: LINK,
            client_id: CLIENT_ID,
            datagram: Bytes::from(datagram),
        },
    );
    let mut opens = Vec::new();
    for d in &client.delivered {
        if d.open {
            opens.push(d.channel);
        }
    }
    let left = {
        let q = script.0.lock().unwrap();
        (q.0.len(), q.1.len())
    };
    Run {
        client,
        opens,
        left,
    }
}

const CLASSES: [&str; 5] = [
    "MMOPlayerController_C",
    "MMOPlayerState_C",
    "ModularPlayerCharacter_C",
    "SocialGameState_C",
    "WorldSettings",
];

impl Run {
    fn class_of(&self, channel: u32) -> &'static str {
        let i = self.opens.iter().position(|c| *c == channel).unwrap();
        CLASSES[i]
    }
}

/// Compares a piece of ours with a captured one: every header field but the channel index, and
/// the payload bits.
fn same_piece(ours: &WireBunch, theirs: &WireBunch) -> Result<(), String> {
    let mut h = ours.header().clone();
    h.ch_index = theirs.header().ch_index;
    if &h != theirs.header() {
        return Err(format!("header {h:?} vs {:?}", theirs.header()));
    }
    if ours.data() != theirs.data() {
        let a = ours.data();
        let b = theirs.data();
        let diff = (0..a.len().max(b.len())).find(|&i| bit(a, i) != bit(b, i));
        return Err(format!(
            "payload differs: {} vs {} bits, first difference at bit {diff:?}",
            a.len(),
            b.len()
        ));
    }
    Ok(())
}

fn bit(b: &Bits, i: usize) -> Option<bool> {
    (i < b.len()).then(|| (b.as_bytes()[i / 8] >> (i % 8)) & 1 == 1)
}

/// The captured pieces this server sends, in order, by class, and the pieces it does not send.
fn compared_capture(recs: &[Rec]) -> Vec<&Rec> {
    let skip_pawn_update = |r: &Rec| {
        r.class == "ModularPlayerCharacter_C" && !r.bunch.header().reliable && r.frame == 1484 && {
            // The pawn's property update (not ChangeAbilty, which is an RPC).
            let d = ue_client::Delivered {
                channel: r.channel,
                data: r.bunch.data().clone(),
                open: false,
                reliable: false,
                datagram: 0,
            };
            items(&d, class_table(&r.class)) == vec![Item::Props]
        }
    };
    recs.iter()
        .filter(|r| r.class != "ChatAreaMaradon_C" && !skip_pawn_update(r))
        .collect()
}

#[tokio::test]
async fn join_channel_opens_reencode_byte_exact_with_capture_values() {
    let (recs, min_samples) = captured();
    let run = run_join().await;
    assert_eq!(run.left, (0, 0), "every captured NetGUID was assigned");
    assert_eq!(run.opens.len(), CLASSES.len());
    let mut compared = 0;
    let mut failures = Vec::new();
    for class in CLASSES {
        let theirs: Vec<&Rec> = recs.iter().filter(|r| r.class == class).collect();
        let (_, end) = logical(&theirs, 0);
        let ours_channel = run.opens[CLASSES.iter().position(|c| *c == class).unwrap()];
        let ours: Vec<&WireBunch> = run
            .client
            .pieces
            .iter()
            .filter(|p| p.header().ch_index == ours_channel)
            .collect();
        for (i, theirs) in theirs[..end].iter().enumerate() {
            let result = ours
                .get(i)
                .ok_or_else(|| "missing piece".to_owned())
                .and_then(|o| same_piece(o, &theirs.bunch));
            match result {
                Ok(()) => compared += 1,
                Err(e) => failures.push(format!(
                    "{class} open piece {i} (frame {}): {e}",
                    theirs.frame
                )),
            }
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // Every open has its export piece and its content piece.
    assert_eq!(compared, 2 * CLASSES.len());
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(2 * CLASSES.len()),
        },
    );
}

#[tokio::test]
async fn join_message_order_matches_the_capture() {
    let (recs, min_samples) = captured();
    let run = run_join().await;
    let theirs = compared_capture(&recs);
    let ours: Vec<&WireBunch> = run
        .client
        .pieces
        .iter()
        .filter(|p| p.header().ch_index != 0)
        .collect();
    let class = |r: &Rec| r.class.clone();
    let our_classes: Vec<&str> = ours
        .iter()
        .map(|p| run.class_of(p.header().ch_index))
        .collect();
    let their_classes: Vec<String> = theirs.iter().map(|r| class(r)).collect();
    assert_eq!(
        our_classes, their_classes,
        "pieces per class in capture order"
    );

    // The logical bunches in order, as the client reads them.
    let our_items: Vec<String> = run
        .client
        .actor_bunches()
        .iter()
        .flat_map(|d| {
            let class = run.class_of(d.channel);
            items(d, class_table(class))
                .into_iter()
                .map(move |i| describe(class, &i))
        })
        .collect();
    let mut their_items = Vec::new();
    let mut i = 0;
    while i < theirs.len() {
        let same_channel: Vec<&Rec> = theirs[i..]
            .iter()
            .copied()
            .filter(|r| r.channel == theirs[i].channel)
            .collect();
        let (data, used) = logical(&same_channel, 0);
        let first = same_channel[0];
        let d = ue_client::Delivered {
            channel: first.channel,
            data,
            open: first.bunch.header().open,
            reliable: first.bunch.header().reliable,
            datagram: 0,
        };
        their_items.extend(
            items(&d, class_table(&first.class))
                .into_iter()
                .map(|it| describe(&first.class, &it)),
        );
        i += used;
    }
    assert_eq!(our_items, their_items);

    // And every piece is the captured one, the auto-loot filter of a new character included.
    let mut compared = 0;
    let mut failures = Vec::new();
    for (ours, theirs) in ours.iter().zip(&theirs) {
        match same_piece(ours, &theirs.bunch) {
            Ok(()) => compared += 1,
            Err(e) => failures.push(format!("{} frame {}: {e}", theirs.class, theirs.frame)),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(compared, theirs.len());
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(theirs.len()),
        },
    );
}

fn describe(class: &str, item: &Item) -> String {
    match item {
        Item::Open => format!("open {class}"),
        Item::Props => format!("props {class}"),
        Item::Rpc(name, _) => (*name).to_owned(),
        Item::SubObject(guid) => format!("sub-object {guid}"),
        Item::SubRpc(guid, name, _) => format!("sub-object {guid} {name}"),
    }
}
