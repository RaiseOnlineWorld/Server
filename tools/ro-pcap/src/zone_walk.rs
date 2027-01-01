//! `ro-pcap walk-zone` (Phase 2 Task 16b): walks the zone UDP sessions of one capture and reports
//! what the zone and channel changes need from the official server (Task 8a items 1 and 2,
//! `docs/phase-2/blockers.md`): when the old zone's `TeleportUserSucces`, the new zone's
//! `SetZoneName` and `ReloadZoneClinet` and the sessions' ends come, the `BeaconTeleportUser`
//! values (`ZoneID`, `ZonePort`, `ZoneKanalID`), the first replication handle and rows of
//! `SocialGameState_C`'s property updates (`zoneChannelInfo`), and how level actors (the NPCs) are
//! closed and opened again as the player moves (their channel closes with the reason, any
//! destruction info, and whether a reopen uses the same static NetGUID), and the client's RPC
//! calls (c2s), among them any `ServerUpdateCamera` (the relevancy view point, Phase 2
//! official-align (d)).
//!
//! Phase 3 Task 15a adds the frames and parameters of the loot, gold, shop, experience, level and
//! death RPCs ([`params`], T4-G2) and, per session, the archetype of every actor channel open and
//! close ([`archetypes`], T4-G3 and T4-G4): for a class of the catalog the fields its property
//! tapes carried ([`props`]), for a class the catalog does not have the bit lengths and first
//! replication handles of its content blocks. A session is walked with every datagram of its
//! connection, also those a capture on several interfaces holds on another interface.
//!
//! Zone UDP is not encrypted, so no session key is read (K125). The report is written to stdout
//! only. It carries no secret and no player identity: the teleport token only by its length, no
//! character name or id. It does carry the official servers' addresses (each session's server
//! and the decoded `ZoneAdress`), class names and the instance names of level actors (NPCs, chat
//! areas), so it is local evidence and is not committed.
//!
//! Reassembly as the engine does it (`UChannel::ReceivedRawBunch` / `ReceivedNextBunch`): a
//! reliable bunch is taken once per full channel sequence (see [`ReliableFilter`]), the package
//! map exports of each piece are read first, the rest of a partial piece is appended until its
//! final piece.

mod archetypes;
mod npc_props;
mod params;
mod pawn_props;
mod pet_props;
mod props;
mod rates;
mod town_npcs;

use std::collections::{BTreeMap, HashMap, HashSet};
use std::fmt::Write as _;
use std::path::Path;

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::export::{ExportedObject, read_exports};
use ro_net_ue::make_relative;
use ro_net_ue::replication::{
    ContentObject, PlayerControllerInit, read_content_block_header, read_new_actor,
};
use ro_net_ue::rpc::{read_field_header, rpc_info};
use ro_protocol::packet::BunchHeader;
use ro_protocol::rep::{RepContext, ReplicatedClass, Rpc};
use ro_protocol::rpcs::mmo_player_controller_c::{InitNpcClinetParams, ServerUpdateCameraParams};
use ro_protocol::rpcs::mmo_player_state_c::{SetZoneNameParams, TeleportUserSuccesParams};
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp::{CLASSES, MmoPlayerStateCRep, SocialGameStateCRep};
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, Dir, EncodeError, FString};

use crate::ConvertError;
use crate::guard::check_capture;
use crate::udp::capture::read_datagrams;
use crate::udp::session::{Session, find_sessions, find_whole_sessions};
use crate::udp::walk::{Parsed, get_bits, parse};
use archetypes::ArchetypeStats;

/// The RPCs the report lists, by name, whatever their class.
const LISTED: [&str; 8] = [
    "TeleportUserSucces",
    "SetZoneName",
    "ReloadZoneClinet",
    "ClinetTravelZone",
    "TeleportFinishServer",
    "ClientCancelPendingMapChange",
    "clinetReloadZoneInfo",
    "ClientSetLocation",
];

/// The archetypes whose every channel open and close the report lists with the time between them
/// (session mining gap G-M3, `docs/phase-3/official-session-mining.md` §0, §12: the life of a loot
/// box).
const LIFE_LISTED: [&str; 1] = ["DropBox_C"];

/// The classes whose channel opens and closes the report lists.
const WATCHED: [&str; 3] = [
    "MMOPlayerController_C",
    "MMOPlayerState_C",
    "SocialGameState_C",
];

/// A `RepContext` that takes every reference: the walker only reads.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// Walks every zone session of the capture at `path` and returns the report.
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub fn walk_zone(path: &Path) -> Result<String, ConvertError> {
    walk_zone_with(path, WalkOptions::default())
}

/// What [`walk_zone_with`] lists beyond the standard report.
#[derive(Debug, Clone, Copy, Default)]
pub struct WalkOptions {
    /// `walk-zone --npc-props`: every property tape of the spawned NPCs' channels.
    pub npc_props: bool,
    /// `walk-zone --town-npcs`: every `InitNpcClinet` and every open of a placed `NPC_C` (Phase 4
    /// Task 24).
    pub town_npcs: bool,
    /// `walk-zone --pawn-props`: every property tape of the player pawns' channels (Phase 4
    /// Task 23).
    pub pawn_props: bool,
    /// `walk-zone --pets`: every property tape of the pets' channels, and whose pet it is (Phase 4
    /// Task 13).
    pub pets: bool,
    /// `walk-zone --rates`: only how fast each session's client sent (Phase 4 Task 20).
    pub rates: bool,
}

/// [`walk_zone`] that, with [`WalkOptions::town_npcs`], also lists the placed NPCs' init values
/// and, with [`WalkOptions::npc_props`], every property tape of the spawned NPCs'
/// channels (`BP_NPC_Base_C`: open or update, its fields and the values of the game-state fields
/// `hp`, `MaxHp`, `bHidden`, `IsNpcSleep`, `RemoteViewPitch16`, `ReplicatedMovementMode`) and their
/// counts per session (Phase 3 Task 20, `walk-zone --npc-props`).
///
/// # Errors
/// As [`walk_zone`].
pub fn walk_zone_with(path: &Path, options: WalkOptions) -> Result<String, ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let datagrams = read_datagrams(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    // A session with every datagram of its connection: a capture on several interfaces holds a
    // connection whose route changed in pieces, and a walk of one piece misses the object names
    // and the RPCs of the others.
    let whole = find_whole_sessions(&file, &datagrams);
    let mut out = String::new();
    let origin = whole.sessions.first().map_or(0, |s| s.start_ns);
    let _ = writeln!(
        out,
        "{file}: {} zone sessions ({} copies of a datagram on a second capture interface dropped, {} flows of a later login on a session's client port not walked); times in s from the first session's start",
        whole.sessions.len(),
        whole.copies,
        whole.later_logins
    );
    for (n, session) in whole.sessions.iter().enumerate() {
        let joined = whole.joined.get(n).copied().unwrap_or(0);
        let mut w = Walker::default();
        w.npc_props.on = options.npc_props;
        w.town_npcs = options.town_npcs;
        // The rates tell the calls on the own pawn from those on another one.
        w.pawn_props.on = options.pawn_props || options.rates;
        w.pet_props.on = options.pets;
        if options.rates {
            // Counts only: the session's report names the servers' addresses.
            let w = walk_session(n, session, joined, origin, &mut String::new(), w);
            out.push_str(&w.rates.report(n));
            continue;
        }
        walk_session(n, session, joined, origin, &mut out, w);
    }
    Ok(out)
}

/// One s2c RPC field as captured: the field header (`FieldNetIndex`, packed payload size) and the
/// parameters, bit for bit, after the engine's reassembly.
#[derive(Debug, Clone)]
pub(crate) struct CapturedRpc {
    /// Index of the zone session in the capture (chronological).
    pub(crate) session: usize,
    /// Capture frame of the bunch that carries the field (of its first piece, when partial), as the
    /// report lists it.
    pub(crate) frame: u64,
    /// The class the RPC is called on.
    pub(crate) class: &'static ClassInfo,
    /// The field's bits, LSB first ([`BitWriter::finish`] without a termination bit).
    pub(crate) bytes: Vec<u8>,
    /// Number of bits of the field.
    pub(crate) bits: usize,
}

/// The capture's file name and every s2c RPC field named in `names`, in capture order, walked as
/// [`walk_zone`] walks (reliable resends taken once, partial bunches reassembled).
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub(crate) fn captured_rpcs(
    path: &Path,
    names: &'static [&'static str],
) -> Result<(String, Vec<CapturedRpc>), ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let datagrams = read_datagrams(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let (sessions, _) = find_sessions(&file, &datagrams);
    let origin = sessions.first().map_or(0, |s| s.start_ns);
    let mut report = String::new();
    let mut captured = Vec::new();
    for (n, session) in sessions.iter().enumerate() {
        let w = Walker {
            collect: names,
            ..Walker::default()
        };
        let w = walk_session(n, session, 0, origin, &mut report, w);
        captured.extend(
            w.captured
                .into_iter()
                .map(|c| CapturedRpc { session: n, ..c }),
        );
    }
    Ok((file, captured))
}

/// [`captured_rpcs`] over whole sessions, as [`walk_zone_with`] walks them: a connection whose route
/// changed between capture interfaces is one session with every datagram (the 2026-12-06 capture
/// D6B; Phase 3 Task 26's `convert-death`).
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub(crate) fn captured_rpcs_whole(
    path: &Path,
    names: &'static [&'static str],
) -> Result<(String, Vec<CapturedRpc>), ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let datagrams = read_datagrams(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let whole = find_whole_sessions(&file, &datagrams);
    let origin = whole.sessions.first().map_or(0, |s| s.start_ns);
    let mut report = String::new();
    let mut captured = Vec::new();
    for (n, session) in whole.sessions.iter().enumerate() {
        let joined = whole.joined.get(n).copied().unwrap_or(0);
        let w = Walker {
            collect: names,
            ..Walker::default()
        };
        let w = walk_session(n, session, joined, origin, &mut report, w);
        captured.extend(
            w.captured
                .into_iter()
                .map(|c| CapturedRpc { session: n, ..c }),
        );
    }
    Ok((file, captured))
}

/// One captured open of an actor channel of a listed class ([`captured_opens`]): what the open's
/// exports said of the archetype, which parts of the spawn information it carried, and the
/// actor's own property tape (its initial state), bit for bit after the engine's reassembly.
#[derive(Debug, Clone)]
pub(crate) struct CapturedOpen {
    /// Index of the zone session in the capture (chronological).
    pub(crate) session: usize,
    /// Capture frame of the open bunch (of its first piece, when partial).
    pub(crate) frame: u64,
    /// The archetype's class.
    pub(crate) class: &'static ClassInfo,
    /// The network checksum the archetype's export carried, if this session exported it.
    pub(crate) checksum: Option<u32>,
    /// The name of the archetype's outer (its package), if this session exported it.
    pub(crate) package: Option<String>,
    /// Which parts of the spawn information the open carried: location, rotation, scale,
    /// velocity.
    pub(crate) spawn: [bool; 4],
    /// The actor's property tape of the open, LSB first.
    pub(crate) tape: Vec<u8>,
    /// Number of bits of the tape.
    pub(crate) tape_bits: usize,
}

/// What [`captured_opens`] found: the opens and the player names the sessions showed (the
/// `PlayerNamePrivate` of the replicated player states), which the converter's leak scan looks
/// for.
#[derive(Debug, Default)]
pub(crate) struct CapturedOpens {
    /// The capture's file name.
    pub(crate) file: String,
    /// The opens, in capture order.
    pub(crate) opens: Vec<CapturedOpen>,
    /// The player names of the sessions' player states.
    pub(crate) player_names: Vec<FString>,
}

/// Every dynamic open of an actor channel whose archetype's class is named in `classes`, in capture
/// order, walked as [`walk_zone`] walks (whole sessions, reliable resends taken once, partial
/// bunches reassembled).
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub(crate) fn captured_opens(
    path: &Path,
    classes: &'static [&'static str],
) -> Result<CapturedOpens, ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let datagrams = read_datagrams(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let whole = find_whole_sessions(&file, &datagrams);
    let origin = whole.sessions.first().map_or(0, |s| s.start_ns);
    let mut report = String::new();
    let mut found = CapturedOpens {
        file,
        ..CapturedOpens::default()
    };
    for (n, session) in whole.sessions.iter().enumerate() {
        let joined = whole.joined.get(n).copied().unwrap_or(0);
        let w = Walker {
            open_classes: classes,
            ..Walker::default()
        };
        let w = walk_session(n, session, joined, origin, &mut report, w);
        found.opens.extend(
            w.opens
                .into_iter()
                .map(|o| CapturedOpen { session: n, ..o }),
        );
        found.player_names.extend(w.player_names);
    }
    Ok(found)
}

/// One captured property update of a spawned NPC's actor channel (`BP_NPC_Base_C`, [`captured_npc_updates`]): the
/// actor's property tape of a bunch that is not its open, bit for bit after the engine's reassembly (P11-103).
#[derive(Debug, Clone)]
pub(crate) struct CapturedNpcUpdate {
    /// Index of the zone session in the capture (chronological).
    pub(crate) session: usize,
    /// Capture frame of the bunch (of its first piece, when partial).
    pub(crate) frame: u64,
    /// The actor channel.
    pub(crate) channel: u32,
    /// The property tape, LSB first.
    pub(crate) tape: Vec<u8>,
    /// Number of bits of the tape.
    pub(crate) tape_bits: usize,
}

/// What [`captured_npc_updates`] found: the updates and the player names the sessions showed, which the converter's
/// leak scan looks for.
#[derive(Debug, Default)]
pub(crate) struct CapturedNpcUpdates {
    /// The capture's file name.
    pub(crate) file: String,
    /// The updates, in capture order.
    pub(crate) updates: Vec<CapturedNpcUpdate>,
    /// The player names of the sessions' player states.
    pub(crate) player_names: Vec<FString>,
}

/// Every property update of a spawned NPC's actor channel, in capture order, walked as [`walk_zone`] walks (P11-103).
///
/// # Errors
/// The capture is refused ([`check_capture`]) or does not read.
pub(crate) fn captured_npc_updates(path: &Path) -> Result<CapturedNpcUpdates, ConvertError> {
    let (canonical, bytes) = check_capture(path)?;
    let datagrams = read_datagrams(&bytes)?;
    let file = canonical
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    let whole = find_whole_sessions(&file, &datagrams);
    let origin = whole.sessions.first().map_or(0, |s| s.start_ns);
    let mut report = String::new();
    let mut found = CapturedNpcUpdates {
        file,
        ..CapturedNpcUpdates::default()
    };
    for (n, session) in whole.sessions.iter().enumerate() {
        let joined = whole.joined.get(n).copied().unwrap_or(0);
        let w = Walker {
            keep_npc_updates: true,
            ..Walker::default()
        };
        let w = walk_session(n, session, joined, origin, &mut report, w);
        found.updates.extend(
            w.npc_updates
                .into_iter()
                .map(|u| CapturedNpcUpdate { session: n, ..u }),
        );
        found.player_names.extend(w.player_names);
    }
    Ok(found)
}

/// What a channel holds while its partial bunch is being assembled.
struct Pending {
    bits: BitWriter,
    open: bool,
    must_be_mapped: bool,
    frame: u64,
}

/// Takes each reliable bunch once, as `UNetConnection::ReceivedPacket` does: the wire carries the
/// channel sequence modulo `MAX_CHSEQUENCE` (1024), and the receiver makes it relative to the last
/// reliable sequence of the channel index (`MakeRelative`, UE 5.8.2 `NetConnection.cpp:3755`) and
/// drops a bunch it already has (`:4018`). The engine's `InReliable` belongs to the channel index
/// and is kept when the channel closes and the index is opened again (it is only written at
/// `DataChannel.cpp:781`), so the full sequence goes on across a reuse: a resent bunch of the old
/// channel (its close, say) stays a resend and cannot close the new one. Unlike the engine, a
/// bunch that comes before a missing one is taken at once rather than queued; the walker counts,
/// it does not need the engine's order.
#[derive(Default)]
struct ReliableFilter {
    /// Channel index → the highest full sequence taken on it.
    highest: HashMap<u32, i64>,
    /// (channel index, full sequence) of every reliable bunch taken.
    taken: HashSet<(u32, i64)>,
    /// Reliable bunches dropped because they were already taken (resends).
    resends: usize,
}

impl ReliableFilter {
    /// Whether the reliable bunch with the wire sequence `wire` on channel `ch` is new.
    fn accept(&mut self, ch: u32, wire: u32) -> bool {
        let full = self
            .highest
            .get(&ch)
            .map_or(i64::from(wire), |&last| make_relative(wire, last));
        if !self.taken.insert((ch, full)) {
            self.resends += 1;
            return false;
        }
        let highest = self.highest.entry(ch).or_insert(full);
        *highest = (*highest).max(full);
        true
    }
}

/// The client's side of a session (c2s): its RPCs, for the relevancy view point (Phase 2
/// official-align (d): does the client send its camera location, `ServerUpdateCamera`?).
#[derive(Default)]
struct ClientSide {
    reliable: ReliableFilter,
    partial: HashMap<u32, Pending>,
    /// RPC calls per `Class.Function`.
    counts: std::collections::BTreeMap<String, usize>,
    /// `ServerUpdateCamera` calls: frame and `CamLoc` (cm).
    cameras: Vec<(u64, [f64; 3])>,
    problems: std::collections::BTreeMap<&'static str, usize>,
}

/// What an actor channel was opened for.
struct ActorSeen {
    guid: u64,
    name: String,
    /// A static (level) actor: `SerializeNewActor` without spawn information.
    is_static: bool,
    /// Opened for an object named like an NPC (a `BP_NPC_*` archetype) or of class `NPC_C`. A
    /// placed NPC's instance name (`LuferArmor`) is neither, so placed NPCs count as static actors.
    is_npc: bool,
    /// Bunches on the channel after the open.
    bunches: usize,
    /// Frame of the channel's last bunch.
    last: u64,
    /// The longest stretch without a bunch on the channel: (frame before, frame after).
    gap: (u64, u64),
    /// What the report calls the channel's archetype ([`archetypes::label`]).
    label: String,
    /// Whether the catalog has the actor's class.
    class_known: bool,
}

/// The level-actor summary of a session.
#[derive(Default)]
struct LevelStats {
    static_opens: usize,
    static_reopens: usize,
    dynamic_opens: usize,
    closes: std::collections::BTreeMap<String, usize>,
    destruction_infos: usize,
    /// NPC opens: (first opens, reopens of a NetGUID already opened, static, dynamic).
    npc_opens: (usize, usize, usize, usize),
    npc_closes: std::collections::BTreeMap<String, usize>,
    /// Dynamic opens per archetype name.
    archetypes: std::collections::BTreeMap<String, usize>,
    /// Closes of every actor channel by reason.
    all_closes: std::collections::BTreeMap<String, usize>,
}

/// Most level-actor lines a session lists (the summary counts them all).
const LEVEL_LINES: usize = 80;

/// `NMT_DestructionInfo`: the control-channel form of a destruction info, used when the server
/// sets `net.ControlChannelDestructionInfo` (UE 5.8.2 `Net/DataChannel.h`,
/// `DEFINE_CONTROL_CHANNEL_MESSAGE(DestructionInfo, 22)`; the default form is an actor channel
/// opened and closed in one bunch).
const NMT_DESTRUCTION_INFO: u8 = 22;

/// One session's walker.
#[derive(Default)]
struct Walker {
    /// NetGUID → object name (the last path component), from the exports.
    names: HashMap<u64, String>,
    /// NetGUID → the network checksum its export carried (an archetype's: its class's checksum).
    checksums: HashMap<u64, u32>,
    /// Channel → (NetGUID, frame and time of the open) of a channel whose life the report lists
    /// ([`LIFE_LISTED`]).
    lives: HashMap<u32, (u64, u64, u128)>,
    /// Channel → the class of its actor.
    classes: HashMap<u32, &'static ClassInfo>,
    partial: HashMap<u32, Pending>,
    /// The reliable bunches already taken.
    reliable: ReliableFilter,
    /// The client's bunches.
    client: ClientSide,
    /// Report lines with their capture time.
    lines: Vec<(u128, String)>,
    /// RPC calls per class and name, listed or not.
    counts: HashMap<String, usize>,
    /// The object names of opens whose class is not a catalog class.
    unknown: std::collections::BTreeSet<String>,
    /// Channel → the actor it was opened for.
    actors: HashMap<u32, ActorSeen>,
    /// Every actor NetGUID opened so far (a second open of one is a reopen).
    opened: HashSet<u64>,
    level: LevelStats,
    level_lines: Vec<(u128, String)>,
    /// First opens of static actors.
    static_open_lines: Vec<(u128, String)>,
    problems: HashMap<&'static str, usize>,
    /// The RPCs whose fields are kept whole ([`captured_rpcs`]).
    collect: &'static [&'static str],
    /// The fields kept.
    captured: Vec<CapturedRpc>,
    /// The archetype classes whose opens are kept ([`captured_opens`]).
    open_classes: &'static [&'static str],
    /// The opens kept.
    opens: Vec<CapturedOpen>,
    /// The open of a kept class whose bunch is being read: its property tape comes next.
    pending_open: Option<CapturedOpen>,
    /// The player names of the session's player states (kept with the opens and the NPC updates).
    player_names: Vec<FString>,
    /// Whether the property updates of the spawned NPCs' channels are kept ([`captured_npc_updates`]).
    keep_npc_updates: bool,
    /// The spawned NPCs' property updates kept.
    npc_updates: Vec<CapturedNpcUpdate>,
    /// NetGUID → the NetGUID of its outer, from the exports.
    outers: HashMap<u64, u64>,
    /// What the session shows of each archetype, by its label.
    archetypes: BTreeMap<String, ArchetypeStats>,
    /// Datagrams that did not split into bunches, by direction and reason: their bunches are
    /// missing from everything else the report says.
    unsplit: BTreeMap<(&'static str, &'static str), usize>,
    /// Server bunches that carried package map exports.
    export_bunches: usize,
    /// The property tapes of the spawned NPCs' channels (`walk-zone --npc-props`).
    npc_props: npc_props::NpcProps,
    /// Whether the placed NPCs' init values are listed (`walk-zone --town-npcs`).
    town_npcs: bool,
    /// The property tapes of the player pawns' channels (`walk-zone --pawn-props`).
    pawn_props: pawn_props::PawnProps,
    /// The pets' property tapes (`walk-zone --pets`).
    pet_props: pet_props::PetProps,
    /// How fast the client sent (`walk-zone --rates`).
    rates: rates::Rates,
}

/// Walks one session with the walker `w`, writes its report to `out` and returns the walker with
/// what it kept (the s2c fields of the RPCs named in its `collect`, the opens of its
/// `open_classes`). `joined` is the number of the session's datagrams that came over another
/// capture interface or from another client address than its handshake.
fn walk_session(
    n: usize,
    session: &Session,
    joined: usize,
    origin: u128,
    out: &mut String,
    mut w: Walker,
) -> Walker {
    let mut first = None;
    let mut last = None;
    let mut last_s2c = None;
    let mut s2c = 0usize;
    for packet in &session.packets {
        let at = session.start_ns.saturating_add(packet.t_ns);
        first.get_or_insert((packet.frame, at));
        last = Some((packet.frame, at));
        if packet.dir == Dir::C2S {
            w.rates.datagram(at, packet.bytes.len());
        }
        if packet.truncated {
            continue;
        }
        if packet.dir == Dir::C2S {
            match parse(&packet.bytes, Dir::C2S) {
                Ok(Parsed::Data { bunches, .. }) => {
                    for b in bunches {
                        let bits = b.end.saturating_sub(b.data_start);
                        match get_bits(&packet.bytes, b.data_start, bits) {
                            Some(data) => w.client_bunch(packet.frame, at, &b.header, &data, bits),
                            None => *w.client.problems.entry("bunch bits").or_default() += 1,
                        }
                    }
                }
                Ok(Parsed::Handshake { .. }) => {}
                Err(error) => *w.unsplit.entry(("c2s", error.0)).or_default() += 1,
            }
            continue;
        }
        s2c += 1;
        last_s2c = Some((packet.frame, at));
        let bunches = match parse(&packet.bytes, Dir::S2C) {
            Ok(Parsed::Data { bunches, .. }) => bunches,
            Ok(Parsed::Handshake { .. }) => continue,
            Err(error) => {
                *w.unsplit.entry(("s2c", error.0)).or_default() += 1;
                continue;
            }
        };
        for b in bunches {
            let bits = b.end.saturating_sub(b.data_start);
            let Some(data) = get_bits(&packet.bytes, b.data_start, bits) else {
                *w.problems.entry("bunch bits").or_default() += 1;
                continue;
            };
            w.bunch(packet.frame, at, &b.header, &data, bits);
        }
    }
    let secs = |t: u128| t.saturating_sub(origin) as f64 / 1e9;
    let _ = writeln!(
        out,
        "\nsession {n}: server {}, client port {}, {} datagrams ({s2c} s2c), {joined} of them over another capture interface or from another client address than the handshake",
        session.server,
        session.client_port,
        session.packets.len()
    );
    if let (Some((f0, t0)), Some((f1, t1))) = (first, last) {
        let _ = writeln!(
            out,
            "  first frame {f0} at {:.3}, last frame {f1} at {:.3}",
            secs(t0),
            secs(t1)
        );
    }
    if let Some((f, t)) = last_s2c {
        let _ = writeln!(out, "  last s2c frame {f} at {:.3}", secs(t));
    }
    w.lines.sort_by_key(|(t, _)| *t);
    for (t, line) in &w.lines {
        let _ = writeln!(out, "  {:.3} {line}", secs(*t));
    }
    let mut counts: Vec<_> = w.counts.iter().collect();
    counts.sort();
    let _ = writeln!(out, "  rpc counts: {counts:?}");
    let _ = writeln!(
        out,
        "  c2s rpc counts: {:?}; c2s problems: {:?}",
        w.client.counts, w.client.problems
    );
    let _ = writeln!(
        out,
        "  ServerUpdateCamera calls: {}",
        w.client.cameras.len()
    );
    let l = &w.level;
    let _ = writeln!(
        out,
        "  level actors: {} static opens ({} reopens of a NetGUID already opened), {} dynamic opens, static closes by reason {:?}, {} destruction infos",
        l.static_opens, l.static_reopens, l.dynamic_opens, l.closes, l.destruction_infos
    );
    let _ = writeln!(
        out,
        "  NPC archetypes and NPC_C opens (placed NPCs by instance name are static actors above): {} first opens, {} reopens of the same NetGUID, {} static opens, {} dynamic opens, closes by reason {:?}",
        l.npc_opens.0, l.npc_opens.1, l.npc_opens.2, l.npc_opens.3, l.npc_closes
    );
    let _ = writeln!(out, "  actor channel closes by reason: {:?}", l.all_closes);
    for summary in [w.npc_props.summary(), w.pet_props.summary()] {
        if !summary.is_empty() {
            let _ = writeln!(out, "{summary}");
        }
    }
    let _ = writeln!(
        out,
        "  reliable bunches dropped as resends of a bunch already taken: {}",
        w.reliable.resends
    );
    let _ = writeln!(
        out,
        "  datagrams not split into bunches (their content is missing from this report), by direction and reason: {:?}; server bunches with package map exports: {}, object names learned: {}",
        w.unsplit,
        w.export_bunches,
        w.names.len()
    );
    let mut archetypes: Vec<_> = l.archetypes.iter().collect();
    archetypes.sort_by(|a, b| b.1.cmp(a.1));
    let top: Vec<_> = archetypes.iter().take(12).collect();
    let _ = writeln!(out, "  dynamic opens per archetype (top 12): {top:?}");
    let mut by_opens: Vec<_> = w.archetypes.iter().collect();
    by_opens.sort_by(|a, b| b.1.opens.cmp(&a.1.opens).then(a.0.cmp(b.0)));
    let _ = writeln!(
        out,
        "  archetypes of the actor channels ({}; closes by reason; a class of the catalog with the fields of its property blocks, any other class with bit lengths and first replication handles only):",
        by_opens.len()
    );
    for (label, stats) in by_opens {
        let _ = writeln!(out, "    {}", stats.line(label));
    }
    for (t, line) in &w.static_open_lines {
        let _ = writeln!(out, "  {:.3} {line}", secs(*t));
    }
    let mut still_open: Vec<_> = w.actors.values().filter(|a| a.is_static).collect();
    still_open.sort_unstable_by(|a, b| a.name.cmp(&b.name));
    let _ = writeln!(
        out,
        "  static actor channels still open at the session's end: {}",
        still_open.len()
    );
    let end = last.map_or(0, |(f, _)| f);
    for a in still_open {
        let _ = writeln!(
            out,
            "    {}: {} bunches after the open, the longest stretch between two of them (or the open) frames {}..{}, silent from frame {} to the session's end at {end}",
            a.name, a.bunches, a.gap.0, a.gap.1, a.last
        );
    }
    for (t, line) in &w.level_lines {
        let _ = writeln!(out, "  {:.3} {line}", secs(*t));
    }
    if !w.unknown.is_empty() {
        let names: Vec<_> = w.unknown.iter().take(40).collect();
        let _ = writeln!(
            out,
            "  open names of unknown classes ({}): {names:?}",
            w.unknown.len()
        );
    }
    if !w.problems.is_empty() {
        let mut problems: Vec<_> = w.problems.iter().collect();
        problems.sort();
        let _ = writeln!(out, "  not decoded: {problems:?}");
    }
    w
}

impl Walker {
    fn learn(&mut self, object: &ExportedObject) {
        if let Some(path) = &object.path {
            if let Ok(name) = path.name.to_text() {
                self.names.insert(object.guid.0, name);
            }
            if let Some(checksum) = path.network_checksum {
                self.checksums.insert(object.guid.0, checksum);
            }
            self.outers.insert(object.guid.0, path.outer.guid.0);
            self.learn(&path.outer);
        }
    }

    fn bunch(&mut self, frame: u64, at: u128, h: &BunchHeader, data: &[u8], bits: usize) {
        let ch = h.ch_index;
        if let (true, Some(seq)) = (h.reliable, h.ch_sequence)
            && !self.reliable.accept(ch, seq)
        {
            return;
        }
        if !h.open
            && let Some(actor) = self.actors.get_mut(&ch)
        {
            actor.bunches += 1;
            if frame.saturating_sub(actor.last) > actor.gap.1.saturating_sub(actor.gap.0) {
                actor.gap = (actor.last, frame);
            }
            actor.last = frame;
        }
        let mut r = BitReader::new(data, bits);
        if h.has_package_map_exports {
            self.export_bunches += 1;
            match read_exports(&mut r) {
                Ok(objects) => objects.iter().for_each(|o| self.learn(o)),
                Err(_) => {
                    *self.problems.entry("exports").or_default() += 1;
                    return;
                }
            }
        }
        let left = r.remaining();
        let rest = take(&mut r, left);
        if ch == 0
            && !h.partial
            && !h.has_package_map_exports
            && BitReader::new(data, bits).read_bits(8).ok() == Some(u64::from(NMT_DESTRUCTION_INFO))
        {
            self.level.destruction_infos += 1;
            self.level_line(
                at,
                format!("frame {frame}: destruction info on the control channel"),
            );
        }
        if h.open && h.close && !h.partial && ch != 0 {
            // Destruction info (`UNetDriver::SendDestructionInfo`): a channel opened and closed in
            // one bunch whose payload is the destroyed actor's NetGUID.
            self.destruction_info(frame, at, ch, rest, h);
            return;
        }
        let whole = if h.partial {
            if h.partial_initial {
                self.partial.insert(
                    ch,
                    Pending {
                        bits: rest,
                        open: h.open,
                        must_be_mapped: h.has_must_be_mapped_guids,
                        frame,
                    },
                );
            } else if let Some(p) = self.partial.get_mut(&ch) {
                append(&mut p.bits, rest);
                p.open |= h.open;
                p.must_be_mapped |= h.has_must_be_mapped_guids;
            } else {
                *self
                    .problems
                    .entry("partial without its start")
                    .or_default() += 1;
            }
            if h.partial_final {
                self.partial.remove(&ch)
            } else {
                None
            }
        } else {
            Some(Pending {
                bits: rest,
                open: h.open,
                must_be_mapped: h.has_must_be_mapped_guids,
                frame,
            })
        };
        if let Some(p) = whole
            && ch != 0
            && self.content(at, ch, p).is_err()
        {
            *self.problems.entry("actor bunch").or_default() += 1;
        }
        if h.close && (!h.partial || h.partial_final) {
            if let Some((guid, open_frame, opened)) = self.lives.remove(&ch) {
                let label = self.actors.get(&ch).map_or("?", |a| a.label.as_str());
                let line = format!(
                    "frame {frame}: {label} NetGUID {guid} closed on channel {ch}, reason {:?}, {:.3} s after its open in frame {open_frame}",
                    h.close_reason,
                    at.saturating_sub(opened) as f64 / 1e9
                );
                self.lines.push((at, line));
            }
            if let Some(actor) = self.actors.remove(&ch) {
                let reason = format!("{:?}", h.close_reason);
                *self
                    .archetypes
                    .entry(actor.label.clone())
                    .or_default()
                    .closes
                    .entry(reason.clone())
                    .or_default() += 1;
                *self.level.all_closes.entry(reason.clone()).or_default() += 1;
                if actor.is_static {
                    *self.level.closes.entry(reason.clone()).or_default() += 1;
                }
                if actor.is_npc {
                    *self.level.npc_closes.entry(reason.clone()).or_default() += 1;
                }
                if actor.is_static || actor.is_npc {
                    let kind = if actor.is_static { "static" } else { "dynamic" };
                    self.level_line(at, format!(
                        "frame {frame}: {kind} actor {} (NetGUID {}) channel {ch} closed, reason {reason}, close bunch payload {left} bits",
                        actor.name, actor.guid
                    ));
                }
            }
            if ch == 0 {
                self.lines.push((
                    at,
                    format!("frame {frame}: control channel closed (connection close)"),
                ));
            } else if let Some(class) = self.classes.remove(&ch)
                && WATCHED.contains(&class.name)
            {
                self.lines.push((
                    at,
                    format!(
                        "frame {frame}: channel {ch} ({}) closed, reason {:?}",
                        class.name, h.close_reason
                    ),
                ));
            }
        }
    }

    /// A client bunch: its RPC calls on the channels the server opened (the class comes from the
    /// server's open).
    fn client_bunch(&mut self, frame: u64, at: u128, h: &BunchHeader, data: &[u8], bits: usize) {
        let ch = h.ch_index;
        if ch == 0 {
            return;
        }
        if let (true, Some(seq)) = (h.reliable, h.ch_sequence)
            && !self.client.reliable.accept(ch, seq)
        {
            return;
        }
        let mut r = BitReader::new(data, bits);
        if h.has_package_map_exports && read_exports(&mut r).is_err() {
            *self.client.problems.entry("exports").or_default() += 1;
            return;
        }
        let left = r.remaining();
        let rest = take(&mut r, left);
        let whole = if h.partial {
            if h.partial_initial {
                self.client.partial.insert(
                    ch,
                    Pending {
                        bits: rest,
                        open: false,
                        must_be_mapped: h.has_must_be_mapped_guids,
                        frame,
                    },
                );
            } else if let Some(p) = self.client.partial.get_mut(&ch) {
                append(&mut p.bits, rest);
                p.must_be_mapped |= h.has_must_be_mapped_guids;
            } else {
                *self
                    .client
                    .problems
                    .entry("partial without its start")
                    .or_default() += 1;
            }
            if h.partial_final {
                self.client.partial.remove(&ch)
            } else {
                None
            }
        } else {
            Some(Pending {
                bits: rest,
                open: false,
                must_be_mapped: h.has_must_be_mapped_guids,
                frame,
            })
        };
        if let Some(p) = whole
            && self.client_content(at, ch, p).is_err()
        {
            *self.client.problems.entry("client bunch").or_default() += 1;
        }
    }

    fn client_content(&mut self, at: u128, ch: u32, p: Pending) -> Result<(), DecodeError> {
        let n = p.bits.num_bits();
        let bytes = p.bits.finish(false);
        let mut r = BitReader::new(&bytes, n);
        if p.must_be_mapped {
            let count = r
                .read_u16_le()
                .map_err(ro_protocol::bits::read_err("must be mapped"))?;
            for _ in 0..count {
                r.read_int_packed64()
                    .map_err(ro_protocol::bits::read_err("must be mapped"))?;
            }
        }
        let Some(class) = self.classes.get(&ch).copied() else {
            *self
                .client
                .problems
                .entry("bunch on a channel of an unknown class")
                .or_default() += 1;
            return Ok(());
        };
        while r.remaining() > 0 {
            let h = read_content_block_header(&mut r, false, &mut AnyRefs)?;
            let payload = take(&mut r, h.payload_bits);
            let object_class = match h.object {
                ContentObject::Actor => Some(class),
                ContentObject::StablyNamed(guid) => self.class_of(guid.0),
                ContentObject::Created { class, .. } => self.class_of(class.0),
                // A client names a sub-object by path (Phase 4 Task 33: the calls on
                // `CharacterHelperComponent`) or by a NetGUID the server exported.
                ContentObject::ClientSubObject(ref object) => self.client_object_class(object),
            };
            let Some(object_class) = object_class else {
                continue;
            };
            if h.has_rep_layout {
                continue;
            }
            let payload_bits = payload.num_bits();
            let payload = payload.finish(false);
            let mut f = BitReader::new(&payload, payload_bits);
            while f.remaining() > 0 {
                let field = read_field_header(&mut f, object_class)?;
                let params = take(&mut f, field.payload_bits);
                let name = rpc_name(object_class.name, field.index);
                *self
                    .client
                    .counts
                    .entry(format!("{}.{name}", object_class.name))
                    .or_default() += 1;
                self.rates.call(at, format!("{}.{name}", object_class.name));
                let on = if self.pawn_props.is_own(ch) {
                    "the own pawn"
                } else {
                    class.name
                };
                self.rates.carried(on, object_class.name);
                if params::listed(name) {
                    let line = params::parameter_line(
                        "c2s",
                        p.frame,
                        (object_class.name, rpc_class(object_class.name, field.index)),
                        name,
                        field.index,
                        params.clone(),
                    );
                    self.lines.push((at, line));
                }
                if name == ServerUpdateCameraParams::NAME {
                    let n = params.num_bits();
                    let bytes = params.finish(false);
                    let mut pr = BitReader::new(&bytes, n);
                    match ServerUpdateCameraParams::read_params(&mut pr, &mut AnyRefs) {
                        Ok(ServerUpdateCameraParams {
                            cam_loc: Some(loc), ..
                        }) => self.client.cameras.push((p.frame, loc.to_vector())),
                        _ => {
                            *self
                                .client
                                .problems
                                .entry("ServerUpdateCamera not decoded")
                                .or_default() += 1;
                        }
                    }
                }
            }
        }
        Ok(())
    }

    fn class_of(&self, guid: u64) -> Option<&'static ClassInfo> {
        self.names.get(&guid).and_then(|name| class_named(name))
    }

    /// The class of a sub-object a client's content block names: by the NetGUID the server
    /// exported, else by the object name of the client's own path.
    fn client_object_class(&self, object: &ObjectRef) -> Option<&'static ClassInfo> {
        self.class_of(object.net_guid).or_else(|| {
            let path = object.export.as_ref()?.path.as_ref()?;
            class_named(&path.name.to_text().ok()?)
        })
    }

    fn content(&mut self, at: u128, ch: u32, p: Pending) -> Result<(), DecodeError> {
        let n = p.bits.num_bits();
        let bytes = p.bits.finish(false);
        let mut r = BitReader::new(&bytes, n);
        if p.must_be_mapped {
            let count = r
                .read_u16_le()
                .map_err(ro_protocol::bits::read_err("must be mapped"))?;
            for _ in 0..count {
                r.read_int_packed64()
                    .map_err(ro_protocol::bits::read_err("must be mapped"))?;
            }
        }
        if p.open {
            let actor = read_new_actor(&mut r, true, &mut AnyRefs)?;
            let named = actor.spawn.map_or(actor.actor.0, |s| s.archetype.0);
            self.note_open(at, p.frame, ch, actor.actor.0, named, actor.spawn.is_none());
            let known = self.class_of(named);
            let label = archetypes::label(
                known.map(|class| class.name),
                self.names.get(&named).map(String::as_str),
                actor.spawn.is_none(),
            );
            let stats = self.archetypes.entry(label.clone()).or_default();
            stats.opens += 1;
            stats.class_known = known.is_some();
            if let Some(checksum) = self.checksums.get(&named) {
                stats.checksums.insert(*checksum);
            }
            if LIFE_LISTED.contains(&label.as_str()) {
                self.lives.insert(ch, (actor.actor.0, p.frame, at));
                self.lines.push((
                    at,
                    format!(
                        "frame {}: {label} NetGUID {} opened on channel {ch}",
                        p.frame, actor.actor.0
                    ),
                ));
            }
            if let Some(seen) = self.actors.get_mut(&ch) {
                seen.label = label;
                seen.class_known = known.is_some();
            }
            self.pending_open = None;
            if let (Some(class), Some(spawn)) = (known, &actor.spawn)
                && self.open_classes.contains(&class.name)
            {
                let package = self
                    .outers
                    .get(&named)
                    .and_then(|outer| self.names.get(outer))
                    .cloned();
                self.pending_open = Some(CapturedOpen {
                    session: 0,
                    frame: p.frame,
                    class,
                    checksum: self.checksums.get(&named).copied(),
                    package,
                    spawn: [
                        spawn.location.is_some(),
                        spawn.rotation.is_some(),
                        spawn.scale.is_some(),
                        spawn.velocity.is_some(),
                    ],
                    tape: Vec::new(),
                    tape_bits: 0,
                });
            }
            match known {
                Some(class) => {
                    self.classes.insert(ch, class);
                    if class.name == "MMOPlayerController_C" {
                        PlayerControllerInit::read(&mut r)?;
                    }
                    if WATCHED.contains(&class.name) {
                        self.lines.push((
                            at,
                            format!("frame {}: channel {ch} opens {}", p.frame, class.name),
                        ));
                    }
                }
                None => {
                    *self.problems.entry("open of an unknown class").or_default() += 1;
                    if let Some(name) = self.names.get(&named) {
                        self.unknown.insert(name.clone());
                    }
                    if self.town_npcs
                        && actor.spawn.is_none()
                        && self.checksums.get(&named).copied() == ro_protocol::udp::NPC_C.checksum
                    {
                        let n = r.remaining();
                        let bytes = take(&mut r, n).finish(false);
                        let name = self.names.get(&named).map_or("?", String::as_str);
                        let line =
                            town_npcs::open_line(p.frame, name, &mut BitReader::new(&bytes, n))?;
                        self.lines.push((at, line));
                        self.unresolved_blocks(ch, &mut BitReader::new(&bytes, n));
                        return Ok(());
                    }
                    // The class is not in the catalog: the bunches of the channel are read down to
                    // their content blocks, and only bit lengths and first handles are kept.
                    self.unresolved_blocks(ch, &mut r);
                    return Ok(());
                }
            }
        }
        let Some(class) = self.classes.get(&ch).copied() else {
            self.unresolved_blocks(ch, &mut r);
            return Ok(());
        };
        while r.remaining() > 0 {
            let h = read_content_block_header(&mut r, true, &mut AnyRefs)?;
            let payload = take(&mut r, h.payload_bits);
            let object_class = match h.object {
                ContentObject::Actor => Some(class),
                ContentObject::StablyNamed(guid) => self.class_of(guid.0),
                ContentObject::Created { class, .. } => self.class_of(class.0),
                ContentObject::ClientSubObject(_) => None,
            };
            let Some(object_class) = object_class else {
                continue;
            };
            let payload_bits = payload.num_bits();
            let payload = payload.finish(false);
            if h.has_rep_layout {
                if object_class.name == "SocialGameState_C" {
                    self.social_props(at, p.frame, &payload, payload_bits);
                }
                // A spawned NPC's update tape, kept for `convert-npc-updates` (P11-103).
                if self.keep_npc_updates
                    && !p.open
                    && h.object == ContentObject::Actor
                    && class.name == ro_protocol::udp::BP_NPC_BASE_C.name
                {
                    self.npc_updates.push(CapturedNpcUpdate {
                        session: 0,
                        frame: p.frame,
                        channel: ch,
                        tape: payload.clone(),
                        tape_bits: payload_bits,
                    });
                }
                // A spawned NPC's tape, listed with `--npc-props` (Phase 3 Task 20).
                if h.object == ContentObject::Actor
                    && class.name == ro_protocol::udp::BP_NPC_BASE_C.name
                    && let Some(line) =
                        self.npc_props
                            .tape(p.frame, ch, p.open, &payload, payload_bits)
                {
                    self.lines.push((at, line));
                }
                // A player pawn's tape, listed with `--pawn-props` (Phase 4 Task 23).
                if h.object == ContentObject::Actor
                    && class.name == ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C.name
                    && let Some(line) =
                        self.pawn_props
                            .tape(p.frame, ch, p.open, &payload, payload_bits)
                {
                    self.lines.push((at, line));
                }
                // A pet's tape, listed with `--pets`, and whose pawn is whose (Phase 4 Task 13).
                if h.object == ContentObject::Actor
                    && p.open
                    && class.name == ro_protocol::udp::MODULAR_PLAYER_CHARACTER_C.name
                    && let Some(pawn) = self.actors.get(&ch)
                {
                    self.pet_props.pawn(pawn.guid, &payload, payload_bits);
                }
                if h.object == ContentObject::Actor
                    && class.name == ro_protocol::udp::PET_C.name
                    && let Some(line) =
                        self.pet_props
                            .tape(p.frame, ch, p.open, &payload, payload_bits)
                {
                    self.lines.push((at, line));
                }
                // The actor's own property tape, read with its class's codec.
                if h.object == ContentObject::Actor
                    && let Some(actor) = self.actors.get(&ch)
                    && let Some(stats) = self.archetypes.get_mut(&actor.label)
                {
                    stats.props.tape(class, &payload, payload_bits);
                }
                if h.object == ContentObject::Actor
                    && let Some(mut open) = self.pending_open.take()
                {
                    open.tape = payload.clone();
                    open.tape_bits = payload_bits;
                    self.opens.push(open);
                }
                if h.object == ContentObject::Actor
                    && (!self.open_classes.is_empty() || self.keep_npc_updates)
                    && object_class.name == MmoPlayerStateCRep::CLASS.name
                {
                    self.player_name(&payload, payload_bits);
                }
                continue;
            }
            let mut f = BitReader::new(&payload, payload_bits);
            while f.remaining() > 0 {
                let start = f.position();
                let field = read_field_header(&mut f, object_class)?;
                let params = take(&mut f, field.payload_bits);
                let name = rpc_name(object_class.name, field.index);
                if self.collect.contains(&name) {
                    let mut whole = BitReader::new(&payload, payload_bits);
                    let _ = take(&mut whole, start);
                    let bits = take(&mut whole, f.position().saturating_sub(start));
                    let n = bits.num_bits();
                    self.captured.push(CapturedRpc {
                        session: 0,
                        frame: p.frame,
                        class: object_class,
                        bytes: bits.finish(false),
                        bits: n,
                    });
                }
                *self
                    .counts
                    .entry(format!("{}.{name}", object_class.name))
                    .or_default() += 1;
                if self.town_npcs && name == InitNpcClinetParams::NAME {
                    let line = town_npcs::init_line(p.frame, params.clone(), |guid| {
                        self.names.get(&guid).map(String::as_str)
                    });
                    self.lines.push((at, line));
                }
                if params::listed(name) {
                    let line = params::parameter_line(
                        "s2c",
                        p.frame,
                        (object_class.name, rpc_class(object_class.name, field.index)),
                        name,
                        field.index,
                        params.clone(),
                    );
                    self.lines.push((at, line));
                }
                if LISTED.contains(&name) {
                    let detail = detail(name, params);
                    self.lines.push((
                        at,
                        format!("frame {}: {}.{name} {detail}", p.frame, object_class.name),
                    ));
                }
            }
        }
        if self.pending_open.take().is_some() {
            *self
                .problems
                .entry("open of a kept class without a property tape")
                .or_default() += 1;
        }
        Ok(())
    }

    /// The `PlayerNamePrivate` of a player state's property tape, kept for the converter's leak scan.
    fn player_name(&mut self, payload: &[u8], bits: usize) {
        let mut r = BitReader::new(payload, bits);
        match MmoPlayerStateCRep::read_props(&mut r, &mut AnyRefs) {
            Ok(tape) => {
                if let Some(name) = tape.values.player_name_private.value() {
                    self.player_names.push(name.clone());
                }
            }
            Err(_) => *self.problems.entry("player state tape").or_default() += 1,
        }
    }

    /// The content blocks of a bunch on a channel opened for a class the catalog does not have
    /// ([`ArchetypeStats::blocks`]); nothing on any other channel.
    fn unresolved_blocks(&mut self, ch: u32, r: &mut BitReader<'_>) {
        if let Some(actor) = self.actors.get(&ch).filter(|actor| !actor.class_known)
            && let Some(stats) = self.archetypes.get_mut(&actor.label)
        {
            stats.blocks(r);
        }
    }

    /// Notes an actor channel's open: a static (level) actor's open and reopen are listed.
    fn note_open(&mut self, at: u128, frame: u64, ch: u32, guid: u64, named: u64, is_static: bool) {
        let name = self
            .names
            .get(&named)
            .cloned()
            .unwrap_or_else(|| "?".to_owned());
        let again = !self.opened.insert(guid);
        let is_npc =
            name.contains("NPC") || self.class_of(named).is_some_and(|c| c.name == "NPC_C");
        if is_static {
            self.level.static_opens += 1;
            if again {
                self.level.static_reopens += 1;
            } else if self.static_open_lines.len() < LEVEL_LINES {
                let camera = match self.client.cameras.last() {
                    Some((f, [x, y, z])) => {
                        format!(
                            "; the last ServerUpdateCamera at frame {f}: CamLoc {x:.0} {y:.0} {z:.0}"
                        )
                    }
                    None => "; no ServerUpdateCamera before it".to_owned(),
                };
                self.static_open_lines.push((
                    at,
                    format!("frame {frame}: static actor {name} (NetGUID {guid}) opened on channel {ch}{camera}"),
                ));
            }
        } else {
            self.level.dynamic_opens += 1;
            *self.level.archetypes.entry(name.clone()).or_default() += 1;
        }
        if is_npc {
            let o = &mut self.level.npc_opens;
            if again {
                o.1 += 1
            } else {
                o.0 += 1
            }
            if is_static { o.2 += 1 } else { o.3 += 1 }
        }
        if again && (is_static || is_npc) {
            let kind = if is_static {
                "static: no spawn information"
            } else {
                "dynamic: archetype, level and spawn location"
            };
            self.level_line(
                at,
                format!(
                    "frame {frame}: actor {name} (NetGUID {guid}, {kind}) reopened on channel {ch}"
                ),
            );
        }
        self.actors.insert(
            ch,
            ActorSeen {
                is_npc,
                guid,
                name,
                is_static,
                bunches: 0,
                last: frame,
                gap: (frame, frame),
                label: String::new(),
                class_known: false,
            },
        );
    }

    fn destruction_info(
        &mut self,
        frame: u64,
        at: u128,
        ch: u32,
        payload: BitWriter,
        h: &BunchHeader,
    ) {
        self.level.destruction_infos += 1;
        let n = payload.num_bits();
        let bytes = payload.finish(false);
        let mut r = BitReader::new(&bytes, n);
        let guid = r.read_int_packed64().ok();
        let name = guid
            .and_then(|g| self.names.get(&g).cloned())
            .unwrap_or_else(|| "?".to_owned());
        self.level_line(at, format!(
            "frame {frame}: destruction info on channel {ch} for {name} (NetGUID {guid:?}), reason {:?}",
            h.close_reason
        ));
    }

    fn level_line(&mut self, at: u128, line: String) {
        if self.level_lines.len() < LEVEL_LINES {
            self.level_lines.push((at, line));
        }
    }

    /// A property update of `SocialGameState_C`: its first handle and, when the generated codec
    /// reads the whole tape, the `zoneChannelInfo` rows.
    fn social_props(&mut self, at: u128, frame: u64, payload: &[u8], bits: usize) {
        let mut first = BitReader::new(payload, bits);
        let handle = first.read_int_packed().ok();
        let mut r = BitReader::new(payload, bits);
        let decoded = match SocialGameStateCRep::read_props(&mut r, &mut AnyRefs) {
            Ok(tape) => {
                let class = SocialGameStateCRep::CLASS;
                let received: Vec<String> = class
                    .fields
                    .iter()
                    .enumerate()
                    .filter(|(i, _)| tape.received.contains(*i))
                    .map(|(_, f)| format!("{}@{}", f.name, f.handle.map_or(-1, i32::from)))
                    .collect();
                let current = tape
                    .values
                    .current_channel_spesific_rules_channel_id
                    .value()
                    .copied();
                let assistant = tape
                    .values
                    .current_channel_spesific_rules_is_row_enable
                    .value()
                    .copied();
                let rows = tape.values.zone_channel_info.value().map(|rows| {
                    rows.iter()
                        .map(|row| {
                            format!(
                                "{}:{}:{}:IsRowEnable {}",
                                row.m_n_zone_number,
                                row.zone_name.to_text().unwrap_or_default(),
                                row.zone_spesific_parameters.channel_id,
                                row.zone_spesific_parameters.is_row_enable
                            )
                        })
                        .collect::<Vec<_>>()
                });
                format!(
                    "decoded with the build layer's handles, {} bits left, fields {received:?}, zoneChannelInfo {rows:?}, CurrentChannelSpesificRules.ChannelId {current:?} IsRowEnable {assistant:?}",
                    r.remaining()
                )
            }
            Err(error) => format!("not decoded with the build layer's handles ({error})"),
        };
        self.lines.push((
            at,
            format!(
                "frame {frame}: SocialGameState_C properties, first handle {handle:?}, {decoded}"
            ),
        ));
    }
}

/// The report of a listed RPC's parameters; never a secret or an identity.
fn detail(name: &str, params: BitWriter) -> String {
    let n = params.num_bits();
    let bytes = params.finish(false);
    let mut r = BitReader::new(&bytes, n);
    match name {
        "TeleportUserSucces" => match TeleportUserSuccesParams::read_params(&mut r, &mut AnyRefs) {
            Ok(p) => {
                let level = p
                    .zone_name_packet
                    .as_ref()
                    .and_then(|s| s.to_text().ok())
                    .unwrap_or_default();
                match p.teleport_info {
                    Some(b) => format!(
                        "ZoneID {} ZonePort {} ZoneKanalID {} TeleportError {:?} TeleportGuid {} chars ZoneAdress {} ZoneNamePacket {level:?} ({} bits left)",
                        b.zone_id,
                        b.zone_port,
                        b.zone_kanal_id,
                        b.teleport_error.to_text().unwrap_or_default(),
                        b.teleport_guid.to_text().map(|t| t.len()).unwrap_or(0),
                        b.zone_adress.to_text().unwrap_or_default(),
                        r.remaining()
                    ),
                    None => format!("no TeleportInfo, ZoneNamePacket {level:?}"),
                }
            }
            Err(error) => format!("parameters not decoded ({error})"),
        },
        "SetZoneName" => match SetZoneNameParams::read_params(&mut r, &mut AnyRefs) {
            Ok(p) => format!(
                "ZoneName {:?} ZoneNumber {:?} isEventZone {} ({} bits left)",
                p.zone_name.as_ref().and_then(|s| s.to_text().ok()),
                p.zone_number,
                p.is_event_zone,
                r.remaining()
            ),
            Err(error) => format!("parameters not decoded ({error})"),
        },
        _ => format!("({n} parameter bits)"),
    }
}

/// The class a NetGUID's object name stands for: `Default__<Class>` (an archetype), `<Class>`
/// itself, a level actor `<Class>_<suffix>` (`_3`, `_UAID_…`), the longest matching class name
/// winning, a level actor instance `<Base>_<n>` of class `<Base>_C`, or a component sub-object
/// named after its Blueprint class without the `_C` (`SocialSystemComponent` of class
/// `SocialSystemComponent_C`; a component template instance may end in `_GEN_VARIABLE`). Session
/// mining gap G-M1 (`docs/phase-3/official-session-mining.md` §0): a component's instance name is
/// not a class name, and its RPCs were dropped.
fn class_named(name: &str) -> Option<&'static ClassInfo> {
    let bare = name.strip_prefix("Default__").unwrap_or(name);
    let component = bare.strip_suffix("_GEN_VARIABLE").unwrap_or(bare);
    if let Some(class) = CLASSES
        .iter()
        .find(|c| c.name.strip_suffix("_C") == Some(component))
    {
        return Some(class);
    }
    let direct = CLASSES
        .iter()
        .filter(|c| {
            bare == c.name
                || bare
                    .strip_prefix(c.name)
                    .and_then(|rest| rest.strip_prefix('_'))
                    .is_some_and(|n| !n.is_empty())
        })
        .max_by_key(|c| c.name.len());
    // A level actor's instance name drops the class's `_C`: `ChatAreaMaradon_2` is an instance of
    // `ChatAreaMaradon_C`.
    direct.or_else(|| {
        let (base, number) = bare.rsplit_once('_')?;
        if number.is_empty() || !number.bytes().all(|b| b.is_ascii_digit()) {
            return None;
        }
        let class = format!("{base}_C");
        CLASSES.iter().find(|c| c.name == class)
    })
}

/// Classes without RPC records of their own whose class net cache is another catalog class's: the
/// spawned NPCs' `BP_NPC_Base_C` has the net cache of its child `NPC_C`, which owns no net field
/// (class-net-field-tables.json; equal export checksums `0x3d06ca97`, Phase 3 Task 17), and so
/// has the pets' `Pet_C`, another child without one (Phase 4 Task 13): an RPC field index on a
/// monster's or a pet's channel names the `NPC_C` RPC of that index.
const SHARED_NET_CACHE: [(&str, &str); 2] = [("BP_NPC_Base_C", "NPC_C"), ("Pet_C", "NPC_C")];

/// The class whose RPC records name the field index `index` of `class`: `class` itself, or the
/// class whose net cache it shares ([`SHARED_NET_CACHE`]) when only that one has a record.
pub(crate) fn rpc_class(class: &'static str, index: u32) -> &'static str {
    if rpc_info(class, index).is_some() {
        return class;
    }
    SHARED_NET_CACHE
        .iter()
        .find(|(shared, owner)| *shared == class && rpc_info(owner, index).is_some())
        .map_or(class, |(_, owner)| owner)
}

/// The name of the RPC with field index `index` of `class` (or of the class whose net cache it
/// shares, [`SHARED_NET_CACHE`]); `?` when the catalog has none.
fn rpc_name(class: &'static str, index: u32) -> &'static str {
    rpc_info(rpc_class(class, index), index).map_or("?", |info| info.name)
}

/// Takes `n` bits into their own writer.
fn take(r: &mut BitReader<'_>, n: usize) -> BitWriter {
    let mut w = BitWriter::new();
    for _ in 0..n {
        match r.read_bit() {
            Ok(bit) => w.write_bit(bit),
            Err(_) => break,
        }
    }
    w
}

/// Appends every bit of `tail` to `w`.
fn append(w: &mut BitWriter, tail: BitWriter) {
    let n = tail.num_bits();
    let bytes = tail.finish(false);
    let mut r = BitReader::new(&bytes, n);
    for _ in 0..n {
        if let Ok(bit) = r.read_bit() {
            w.write_bit(bit);
        }
    }
}

#[cfg(test)]
mod tests;
