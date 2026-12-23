//! Golden test of the actor channel writer (R-PROTO-8, R-TEST-3, R-TEST-4) against the captured
//! server bunches of `tests/golden/2026-12-04/udp-bunches.jsonl`: every piece of the reference
//! session's actor opens (`actor_open`: PlayerController, PlayerState, own pawn, SocialGameState_C,
//! ChatAreaMaradon_C, WorldSettings, the level NPCs) and of its PlayerController RPC sequence
//! (`pc_sequence`, server to client) is decoded with the readers of `ro_net_ue` and the generated
//! codecs, written again with the writers (`write_exports`, `write_new_actor`,
//! `write_content_block`, `write_rpc`) and compared whole, bunch header included, bit for bit. No
//! tolerance: a difference is fixed in the code or the catalog, never in the fixture.
//!
//! - NetGUIDs: the fixture keeps the captured values (`guid_map` gives their order of first use,
//!   fact `udp.netguid.values_session_dependent`). The test normalizes by injection: the cache's
//!   allocator hands out the captured NetGUID of each object at the moment the walk first meets it,
//!   so every packed width matches and nothing is masked.
//! - Exports: the export piece is checked twice: it re-encodes from its own objects, and the
//!   connection's package map, given the references the re-encoded content made, writes exactly
//!   that piece (the server's real order: content first, then exports). Acknowledgements are not in
//!   the fixture; an object the capture writes without its path is acknowledged before the piece,
//!   one it writes with its path must not be.
//! - Partial pieces of one logical bunch are re-encoded together and compared piece by piece.
//! - Every captured RPC has a parameter codec (`Client_ReceiveSystemMessage` since K136, Phase 3
//!   Task 1): none is compared by its field header alone, and the test fails if one needs that.
//!
//! The vacuum bound of each test is the number of records of its role in the fixture: every one
//! must be compared.
//!
//! Not compared here: the client's bunches (c2s; the server reads them, Task 33) and the 46 server
//! `packet_mate` bunches, other actors' traffic that shares the datagrams: 6 are pieces of partial
//! bunches whose other pieces lie in datagrams outside the fixture; 11 MerchantProxyLite_C opens
//! and 2 closes reference archetypes exported in datagrams outside the fixture; 16 property
//! updates (12 MerchantProxyLite_C, 4 peer ModularPlayerCharacter_C) are on channels whose opens lie
//! outside the fixture, so the objects they reference are unknown to the walk; and 11 are
//! SocialGameState_C property ticks, the periodic replication of Task 33 (its tick golden test).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::export::{
    ConnectionPackageMap, ExportSection, ExportedObject, HAS_PATH, NO_LOAD, PackageMapContext,
    read_exports,
};
use ro_net_ue::netguid::{
    Load, NetGuid, NetGuidAllocator, NetGuidCache, NetGuidError, NetworkChecksum, ObjectPath,
};
use ro_net_ue::packet_id::PacketId;
use ro_net_ue::replication::{
    ContentObject, PlayerControllerInit, RepFlags, SpawnInfo, SpawnRotation, SpawnVector,
    condition_mask, read_content_block_header, read_new_actor, write_content_block,
    write_content_block_payload, write_new_actor,
};
use ro_net_ue::rpc::{class_info, read_field_header, rpc_info, write_rpc};
use ro_pcap::{Fixture, assert_non_vacuous, load_fixture};
use ro_protocol::packet::BunchHeader;
use ro_protocol::rep::{RepContext, ReplicatedClass, Rpc};
use ro_protocol::tables::ClassInfo;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError, rpcs, udp};
use serde_json::Value;

// ------------------------------------------------------------------------------------------------
// Fixture records and bits
// ------------------------------------------------------------------------------------------------

struct Rec {
    source_ref: String,
    role: String,
    class: Option<String>,
    channel: u64,
    open: bool,
    partial: bool,
    partial_final: bool,
    exports: bool,
    reliable: bool,
    ch_seq: Option<u64>,
    data_bits: usize,
    bits: usize,
    bytes: Vec<u8>,
}

fn rec(v: &Value) -> Rec {
    let s = |k: &str| {
        v.get(k)
            .and_then(Value::as_str)
            .unwrap_or_default()
            .to_owned()
    };
    let b = |k: &str| v.get(k).and_then(Value::as_bool).unwrap();
    let n = |k: &str| v.get(k).and_then(Value::as_u64).unwrap();
    Rec {
        source_ref: s("source_ref"),
        role: s("role"),
        class: v.get("class").and_then(Value::as_str).map(str::to_owned),
        channel: n("channel"),
        open: b("open"),
        partial: b("partial"),
        partial_final: b("partial_final"),
        exports: b("has_package_map_exports"),
        reliable: b("reliable"),
        ch_seq: v.get("ch_seq").and_then(Value::as_u64),
        data_bits: usize::try_from(n("data_bits")).unwrap(),
        bits: usize::try_from(n("bits")).unwrap(),
        bytes: hex::decode(s("hex")).unwrap(),
    }
}

fn get_bit(bytes: &[u8], i: usize) -> bool {
    (bytes[i / 8] >> (i % 8)) & 1 == 1
}

fn bits_of_bytes(bytes: &[u8], start: usize, n: usize) -> Vec<bool> {
    (start..start + n).map(|i| get_bit(bytes, i)).collect()
}

fn bits_of(w: &BitWriter) -> Vec<bool> {
    let bytes = w.clone().finish(false);
    bits_of_bytes(&bytes, 0, w.num_bits())
}

fn pack(bits: &[bool]) -> BitWriter {
    let mut w = BitWriter::new();
    for b in bits {
        w.write_bit(*b);
    }
    w
}

fn first_difference(a: &[bool], b: &[bool]) -> Option<usize> {
    (0..a.len().max(b.len())).find(|&i| a.get(i) != b.get(i))
}

/// Reads `n` bits of `r` into their own buffer.
fn take(r: &mut BitReader<'_>, n: usize) -> Result<Vec<bool>, String> {
    (0..n)
        .map(|_| r.read_bit().map_err(|e| format!("take: {e}")))
        .collect()
}

// ------------------------------------------------------------------------------------------------
// Walk state
// ------------------------------------------------------------------------------------------------

#[derive(Clone, Default)]
struct Script(Arc<Mutex<VecDeque<NetGuid>>>);

impl NetGuidAllocator for Script {
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        self.0
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(NetGuidError::Exhausted { is_static })
    }
}

/// Collects the NetGUIDs a decode pass reads; `open_flags` carries the replication flags of an
/// actor's open tape to the tape check.
#[derive(Default)]
struct Collect(Vec<NetGuid>, Option<RepFlags>);

impl RepContext for Collect {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, o: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        if o.export.is_none() && o.net_guid != 0 {
            self.0.push(NetGuid(o.net_guid));
        }
        Ok(())
    }
}

/// An export piece waiting for the content it was sent for.
struct PendingExport {
    map_before: ConnectionPackageMap,
    bits: Vec<bool>,
    /// The objects the section announces.
    tops: Vec<NetGuid>,
}

#[derive(Default)]
struct Channel {
    open: bool,
    export: Option<PendingExport>,
    pieces: Vec<Rec>,
}

struct Walk {
    script: Script,
    cache: NetGuidCache,
    map: ConnectionPackageMap,
    channels: HashMap<u64, Channel>,
    sub_classes: HashMap<NetGuid, &'static ClassInfo>,
    packet: u64,
    /// RPCs compared by framing only.
    framing_only: Vec<&'static str>,
    /// Exports that went out in front of a bunch that does not reference them: the engine attaches
    /// the pending export bunch of the package map to the next bunch sent
    /// (`UChannel::SendBunch` → `GetAdditionalRequiredBunches`, `DataChannel.cpp:1302-1311`). A later
    /// bunch of the channel must reference them.
    deferred: Vec<NetGuid>,
}

impl Walk {
    fn new() -> Self {
        let script = Script::default();
        Self {
            cache: NetGuidCache::with_allocator(Box::new(script.clone())),
            script,
            map: ConnectionPackageMap::new(),
            channels: HashMap::new(),
            sub_classes: HashMap::new(),
            packet: 0,
            framing_only: Vec::new(),
            deferred: Vec::new(),
        }
    }

    fn push(&self, guid: NetGuid) {
        self.script.0.lock().unwrap().push_back(guid);
    }

    /// The object path the cache holds for a static NetGUID.
    fn path_of(&self, guid: NetGuid) -> Result<ObjectPath, String> {
        let obj = self
            .cache
            .lookup(guid)
            .and_then(|o| o.path.clone())
            .ok_or_else(|| format!("no path for {}", guid.0))?;
        let checksum = checksum_kind(obj.network_checksum)?;
        let load = if obj.no_load {
            Load::NoLoad
        } else {
            Load::Loadable
        };
        let name = obj.name.to_text().map_err(|e| e.to_string())?;
        Ok(if obj.outer.is_valid() {
            ObjectPath {
                name,
                outer: Some(Box::new(self.path_of(obj.outer)?)),
                load,
                checksum,
            }
        } else {
            ObjectPath {
                name,
                outer: None,
                load,
                checksum,
            }
        })
    }

    /// Registers an exported object (and its outers) under the captured NetGUIDs.
    fn register_export(&mut self, e: &ExportedObject) -> Result<(), String> {
        let Some(path) = &e.path else {
            return if e.guid.is_valid() && self.cache.lookup(e.guid).is_none() {
                Err(format!(
                    "NetGUID {} referenced by an export before it is known",
                    e.guid.0
                ))
            } else {
                Ok(())
            };
        };
        self.register_export(&path.outer)?;
        if self.cache.lookup(e.guid).is_some() {
            return Ok(());
        }
        let flags = e.flags.unwrap_or_default();
        let checksum = checksum_kind(path.network_checksum.ok_or("export without checksum")?)?;
        let name = path.name.to_text().map_err(|e| e.to_string())?;
        if e.guid.is_dynamic() {
            self.push(e.guid);
            let got = self
                .cache
                .assign_dynamic_subobject(path.outer.guid, &name, checksum)
                .map_err(|x| x.to_string())?;
            let class = sub_object_class(&name)?;
            self.sub_classes.insert(got, class);
            return Ok(());
        }
        let load = if flags & NO_LOAD != 0 {
            Load::NoLoad
        } else {
            Load::Loadable
        };
        let full = ObjectPath {
            name,
            outer: if path.outer.guid.is_valid() {
                Some(Box::new(self.path_of(path.outer.guid)?))
            } else {
                None
            },
            load,
            checksum,
        };
        // The outers are registered already, so the object takes exactly one NetGUID.
        self.push(e.guid);
        let got = self.cache.assign_static(&full).map_err(|x| x.to_string())?;
        if got != e.guid {
            return Err(format!("assigned {} for {}", got.0, e.guid.0));
        }
        if let Some(class) = sub_object_class_opt(&full.name) {
            self.sub_classes.insert(got, class);
        }
        Ok(())
    }

    /// Acknowledges what the capture writes without a path; refuses a path for an acknowledged one.
    /// `with_path` collects the objects this section wrote with their path: a later mention in
    /// the same section has no path because of that (`ShouldSendFullPath` checks the current
    /// export bunch), not because of an acknowledgement.
    fn infer_acks(
        &mut self,
        e: &ExportedObject,
        with_path: &mut Vec<NetGuid>,
    ) -> Result<(), String> {
        if !e.guid.is_valid() {
            return Ok(());
        }
        if e.flags.unwrap_or_default() & HAS_PATH != 0 {
            with_path.push(e.guid);
        } else if with_path.contains(&e.guid) {
            return Ok(());
        }
        let stable = self.cache.lookup(e.guid).is_some_and(|o| o.path.is_some());
        let has_path = e.flags.unwrap_or_default() & HAS_PATH != 0;
        if has_path && self.map.is_acked(e.guid) {
            return Err(format!(
                "NetGUID {} exported again after its acknowledgement",
                e.guid.0
            ));
        }
        if stable && !has_path && !self.map.is_acked(e.guid) {
            self.packet += 1;
            self.map.commit(PacketId(self.packet), &[e.guid]);
            self.map.on_delivered(PacketId(self.packet));
        }
        if let Some(path) = &e.path {
            self.infer_acks(&path.outer, with_path)?;
        }
        Ok(())
    }

    /// Registers the dynamic NetGUIDs a decode pass met for the first time.
    fn register_dynamic(&mut self, guids: &[NetGuid]) -> Result<(), String> {
        for g in guids {
            if self.cache.lookup(*g).is_some() {
                continue;
            }
            if !g.is_dynamic() {
                return Err(format!("static NetGUID {} used before its export", g.0));
            }
            self.push(*g);
            let got = self.cache.assign_dynamic().map_err(|e| e.to_string())?;
            assert_eq!(got, *g);
        }
        Ok(())
    }
}

fn checksum_kind(value: u32) -> Result<NetworkChecksum, String> {
    if value == 0 {
        return Ok(NetworkChecksum::NoReplicatedProperties);
    }
    udp::CLASSES
        .iter()
        .find(|c| c.checksum == Some(value))
        .map(NetworkChecksum::Class)
        .ok_or_else(|| format!("checksum {value:#x} is in no class of the build layer"))
}

fn sub_object_class_opt(name: &str) -> Option<&'static ClassInfo> {
    match name {
        "SocialSystemComponent" => Some(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        "CharacterHelperComponent" => Some(&udp::CHARACTER_HELPER_COMPONENT_C),
        "BehaviorComponent" => Some(&udp::BP_BEHAVIOR_COMPONENT_C),
        _ => None,
    }
}

fn sub_object_class(name: &str) -> Result<&'static ClassInfo, String> {
    sub_object_class_opt(name).ok_or_else(|| format!("sub-object `{name}` of unknown class"))
}

// ------------------------------------------------------------------------------------------------
// Typed round trips
// ------------------------------------------------------------------------------------------------

/// The encoder side of a round trip: `None` in the decode pass.
type Enc<'a, 'b> = Option<&'a mut PackageMapContext<'b>>;

fn tape<T: ReplicatedClass>(
    r: &mut BitReader<'_>,
    target: &ContentObject,
    reg: &mut Collect,
    enc: Enc<'_, '_>,
    out: &mut BitWriter,
    raw: &mut BitWriter,
) -> Result<(), String> {
    let read = T::read_props(r, reg).map_err(|e| format!("{}: {e}", T::CLASS.name))?;
    // The server's field selection on open: every field the capture sends passes the class's
    // replication conditions for this connection.
    if let Some(flags) = reg.1.take() {
        let allowed = condition_mask(T::CLASS, flags).map_err(|e| e.to_string())?;
        if read.received.intersection(&allowed) != read.received {
            let refused: Vec<&str> = read
                .received
                .iter()
                .filter(|i| !allowed.contains(*i))
                .filter_map(|i| T::CLASS.fields.get(i).map(|f| f.name))
                .collect();
            return Err(format!(
                "{} open sends fields its conditions refuse: {refused:?}",
                T::CLASS.name
            ));
        }
    }
    if let Some(ctx) = enc {
        let wrote = write_content_block(&read.values, target, &read.received, ctx, out)
            .map_err(|e| format!("{}: {e}", T::CLASS.name))?;
        if !wrote {
            return Err("empty tape".into());
        }
        read.values
            .write_props(raw, &read.received, ctx)
            .map_err(|e| format!("{}: {e}", T::CLASS.name))?;
    }
    Ok(())
}

fn rpc<R: Rpc>(
    class: &'static ClassInfo,
    payload: &[bool],
    reg: &mut Collect,
    enc: Enc<'_, '_>,
    out: &mut BitWriter,
) -> Result<(), String> {
    let w = pack(payload);
    let bytes = w.clone().finish(false);
    let mut r = BitReader::new(&bytes, payload.len());
    let value = R::read_params(&mut r, reg).map_err(|e| format!("{}: {e}", R::INFO.name))?;
    if r.remaining() != 0 {
        return Err(format!(
            "{}: {} parameter bits left",
            R::INFO.name,
            r.remaining()
        ));
    }
    if let Some(ctx) = enc {
        write_rpc(&value, class, ctx, out).map_err(|e| format!("{}: {e}", R::INFO.name))?;
    }
    Ok(())
}

fn dispatch_tape(
    class: &str,
    r: &mut BitReader<'_>,
    target: &ContentObject,
    reg: &mut Collect,
    enc: Enc<'_, '_>,
    out: &mut BitWriter,
    raw: &mut BitWriter,
) -> Result<(), String> {
    match class {
        "MMOPlayerController_C" => {
            tape::<udp::MmoPlayerControllerCRep>(r, target, reg, enc, out, raw)
        }
        "MMOPlayerState_C" => tape::<udp::MmoPlayerStateCRep>(r, target, reg, enc, out, raw),
        "ModularPlayerCharacter_C" => {
            tape::<udp::ModularPlayerCharacterCRep>(r, target, reg, enc, out, raw)
        }
        "SocialGameState_C" => tape::<udp::SocialGameStateCRep>(r, target, reg, enc, out, raw),
        "ChatAreaMaradon_C" => tape::<udp::ChatAreaMaradonCRep>(r, target, reg, enc, out, raw),
        "WorldSettings" => tape::<udp::WorldSettingsRep>(r, target, reg, enc, out, raw),
        "NPC_C" => tape::<udp::NpcCRep>(r, target, reg, enc, out, raw),
        "MerchantProxyLite_C" => tape::<udp::MerchantProxyLiteCRep>(r, target, reg, enc, out, raw),
        other => Err(format!("no tape codec in the test for `{other}`")),
    }
}

/// The RPCs of the captured server sequence, by class and function name.
fn dispatch_rpc(
    target: &'static ClassInfo,
    name: &str,
    payload: &[bool],
    reg: &mut Collect,
    enc: Enc<'_, '_>,
    out: &mut BitWriter,
) -> Option<Result<(), String>> {
    use rpcs::character_helper_component_c as ch;
    use rpcs::mmo_player_controller_c as pc;
    use rpcs::mmo_player_state_c as ps;
    use rpcs::modular_player_character_c as mc;
    use rpcs::social_system_component_c as sc;
    macro_rules! go {
        ($t:ty) => {
            Some(rpc::<$t>(target, payload, reg, enc, out))
        };
    }
    match (target.name, name) {
        ("MMOPlayerController_C", "ClinetLoginPlayerController") => {
            go!(pc::ClinetLoginPlayerControllerParams)
        }
        ("MMOPlayerController_C", "ClientSetHUD") => go!(pc::ClientSetHudParams),
        ("MMOPlayerController_C", "ClientVoiceHandshakeComplete") => {
            go!(pc::ClientVoiceHandshakeCompleteParams)
        }
        ("MMOPlayerController_C", "ClientEnableNetworkVoice") => {
            go!(pc::ClientEnableNetworkVoiceParams)
        }
        ("MMOPlayerController_C", "ClientCapBandwidth") => go!(pc::ClientCapBandwidthParams),
        ("MMOPlayerController_C", "ClinetSendNft") => go!(pc::ClinetSendNftParams),
        ("MMOPlayerController_C", "ClientRestart") => go!(pc::ClientRestartParams),
        ("MMOPlayerController_C", "ClientSetViewTarget") => go!(pc::ClientSetViewTargetParams),
        ("MMOPlayerController_C", "ClientSetCameraMode") => go!(pc::ClientSetCameraModeParams),
        ("MMOPlayerController_C", "ClientSetRotation") => go!(pc::ClientSetRotationParams),
        ("MMOPlayerController_C", "PlayerPostBegin") => go!(pc::PlayerPostBeginParams),
        ("MMOPlayerController_C", "Client_SetAutoLootingOptionsResult") => {
            go!(pc::ClientSetAutoLootingOptionsResultParams)
        }
        ("MMOPlayerController_C", "AntiCheatMessageToClient") => {
            go!(pc::AntiCheatMessageToClientParams)
        }
        ("MMOPlayerController_C", "ClientRetryClientRestart") => {
            go!(pc::ClientRetryClientRestartParams)
        }
        ("MMOPlayerController_C", "Client_LoadPlayer") => go!(pc::ClientLoadPlayerParams),
        ("MMOPlayerController_C", "Client_UpdateServerTime") => {
            go!(pc::ClientUpdateServerTimeParams)
        }
        ("MMOPlayerController_C", "InitNpcClinet") => go!(pc::InitNpcClinetParams),
        ("MMOPlayerState_C", "SetZoneName") => go!(ps::SetZoneNameParams),
        ("MMOPlayerState_C", "ClientRecvEventStatusMap") => go!(ps::ClientRecvEventStatusMapParams),
        ("ModularPlayerCharacter_C", "ChangeAbilty") => go!(mc::ChangeAbiltyParams),
        ("ModularPlayerCharacter_C", "UpdateAcceptedCompletedQuests") => {
            go!(mc::UpdateAcceptedCompletedQuestsParams)
        }
        ("ModularPlayerCharacter_C", "ClientReciveAnimalsInfo") => {
            go!(mc::ClientReciveAnimalsInfoParams)
        }
        ("ModularPlayerCharacter_C", "ClientReciveCraftInfo") => {
            go!(mc::ClientReciveCraftInfoParams)
        }
        ("ModularPlayerCharacter_C", "ClinetRecvSkillOpen") => go!(mc::ClinetRecvSkillOpenParams),
        ("ModularPlayerCharacter_C", "ClientExternalBonusInfo") => {
            go!(mc::ClientExternalBonusInfoParams)
        }
        ("ModularPlayerCharacter_C", "HelmetHidingEquip_Multicast") => {
            go!(mc::HelmetHidingEquipMulticastParams)
        }
        ("ModularPlayerCharacter_C", "MultiCastHideHelmet") => go!(mc::MultiCastHideHelmetParams),
        ("ModularPlayerCharacter_C", "MultiCastHideWing") => go!(mc::MultiCastHideWingParams),
        ("ModularPlayerCharacter_C", "UpdateInventoryNativeRobItemClinet") => {
            go!(mc::UpdateInventoryNativeRobItemClinetParams)
        }
        ("SocialSystemComponent_C", "Client_ReceiveSystemMessage") => {
            go!(sc::ClientReceiveSystemMessageParams)
        }
        ("SocialSystemComponent_C", "Client_UpdateSequentialDetails") => {
            go!(sc::ClientUpdateSequentialDetailsParams)
        }
        ("CharacterHelperComponent_C", "ClinetGetStatus") => go!(ch::ClinetGetStatusParams),
        ("NPC_C", "ChangePlayerLvlClinet") => go!(rpcs::npc_c::ChangePlayerLvlClinetParams),
        _ => None,
    }
}

/// The replication flags of the captured opens: the connection owns its PlayerController, its pawn
/// and its PlayerState (`bNetOwner`, `DataChannel.cpp:3812`); `bNetSimulated` is the actor's
/// `RemoteRole == ROLE_SimulatedProxy` (`:3837`): autonomous for the own PlayerController and pawn,
/// simulated for every other actor (the PlayerState's RemoteRole is SimulatedProxy).
fn open_flags(class: &str) -> RepFlags {
    let owner = matches!(
        class,
        "MMOPlayerController_C" | "ModularPlayerCharacter_C" | "MMOPlayerState_C"
    );
    let autonomous = matches!(class, "MMOPlayerController_C" | "ModularPlayerCharacter_C");
    RepFlags {
        net_initial: true,
        net_owner: owner,
        net_simulated: !autonomous,
        rep_physics: false,
    }
}

/// The server's spawn choice: `SpawnInfo::from_transform` of the decoded transform gives exactly
/// the captured spawn information (which components, quantized or not, and the values).
fn check_spawn_choice(spawn: &SpawnInfo) -> Result<(), String> {
    let vector = |v: &Option<SpawnVector>, default: [f64; 3]| match v {
        Some(SpawnVector::Quantized(q)) => q.to_vector(),
        Some(SpawnVector::Full(f)) => *f,
        None => default,
    };
    let rotation = match &spawn.rotation {
        Some(SpawnRotation::Quantized(r)) => {
            let (p, y, rl) = r.to_degrees();
            [p, y, rl]
        }
        Some(SpawnRotation::Full(f)) => *f,
        None => [0.0; 3],
    };
    let ours = SpawnInfo::from_transform(
        spawn.archetype,
        spawn.level,
        vector(&spawn.location, [0.0; 3]),
        rotation,
        vector(&spawn.scale, [1.0; 3]),
        vector(&spawn.velocity, [0.0; 3]),
    );
    if ours == *spawn {
        Ok(())
    } else {
        Err(format!(
            "from_transform chose {ours:?}, the capture {spawn:?}"
        ))
    }
}

/// The budget of an export section in this test: a whole datagram (`MAX_PACKET_BYTES` × 8). No
/// captured section comes close (the largest is 2505 bits), so each must come out as one section.
const ONE_BUNCH: usize = 8192;

/// The one section a captured export piece must be; its exported NetGUIDs.
fn single_section(
    sections: Vec<ExportSection>,
    out: &mut BitWriter,
) -> Result<Vec<NetGuid>, String> {
    let mut sections = sections.into_iter();
    let first = sections.next().ok_or("no export section")?;
    if sections.next().is_some() {
        return Err("more than one export section".into());
    }
    out.append(&first.bits);
    Ok(first.exported)
}

/// RPCs without a parameter codec, compared by framing (field header) only. None since K136.
const FRAMING_ONLY: &[&str] = &[];

/// Decodes (and with `enc` re-encodes) a logical server bunch body.
fn content(
    walk: &mut Walk,
    body: &[bool],
    open: bool,
    class: &'static ClassInfo,
    reg: &mut Collect,
    mut enc: Enc<'_, '_>,
    out: &mut BitWriter,
) -> Result<(), String> {
    let w = pack(body);
    let bytes = w.clone().finish(false);
    let mut r = BitReader::new(&bytes, body.len());
    if open {
        let actor = read_new_actor(&mut r, true, reg).map_err(|e| format!("new actor: {e}"))?;
        if let Some(spawn) = &actor.spawn {
            check_spawn_choice(spawn)?;
        }
        if let Some(ctx) = enc.as_deref_mut() {
            write_new_actor(&actor, ctx, out).map_err(|e| format!("new actor: {e}"))?;
        }
        if class.name == "MMOPlayerController_C" {
            let init = PlayerControllerInit::read(&mut r).map_err(|e| e.to_string())?;
            if enc.is_some() {
                init.write(out);
            }
        }
    }
    while r.remaining() > 0 {
        let header =
            read_content_block_header(&mut r, true, reg).map_err(|e| format!("block: {e}"))?;
        let object_class = match &header.object {
            ContentObject::Actor => class,
            ContentObject::StablyNamed(g) => *walk
                .sub_classes
                .get(g)
                .ok_or_else(|| format!("sub-object {} of unknown class", g.0))?,
            other => return Err(format!("unexpected block object {other:?}")),
        };
        let payload_bits = take(&mut r, header.payload_bits)?;
        let pw = pack(&payload_bits);
        let pbytes = pw.clone().finish(false);
        let mut p = BitReader::new(&pbytes, payload_bits.len());
        let mut fields = BitWriter::new();
        // A property block is the tape, optionally followed by queued unreliable RPC fields
        // (`FObjectReplicator::ReplicateProperties` appends them to the same payload).
        let mut block = BitWriter::new();
        let mut raw = BitWriter::new();
        if header.has_rep_layout {
            reg.1 = (open && header.object == ContentObject::Actor).then(|| open_flags(class.name));
            dispatch_tape(
                object_class.name,
                &mut p,
                &header.object,
                reg,
                enc.as_deref_mut(),
                &mut block,
                &mut raw,
            )?;
        }
        while p.remaining() > 0 {
            let field =
                read_field_header(&mut p, object_class).map_err(|e| format!("field: {e}"))?;
            let info = rpc_info(object_class.name, field.index)
                .ok_or_else(|| format!("{} field {} is no RPC", object_class.name, field.index))?;
            let params = take(&mut p, field.payload_bits)?;
            match dispatch_rpc(
                object_class,
                info.name,
                &params,
                reg,
                enc.as_deref_mut(),
                &mut fields,
            ) {
                Some(result) => result?,
                None if FRAMING_ONLY.contains(&info.name) => {
                    if enc.is_some() {
                        walk.framing_only.push(info.name);
                    }
                    let max = class_info(object_class.name)
                        .and_then(|c| c.net_field_count)
                        .ok_or("no net cache size")?;
                    fields.write_int_wrapped(field.index, u32::from(max) + 1);
                    fields.write_int_packed(u32::try_from(params.len()).unwrap());
                    fields.append(&pack(&params));
                }
                None => {
                    return Err(format!(
                        "RPC {}.{} is not in the test's table",
                        object_class.name, info.name
                    ));
                }
            }
        }
        if let Some(ctx) = enc.as_deref_mut() {
            if header.has_rep_layout && fields.num_bits() == 0 {
                out.append(&block);
            } else {
                raw.append(&fields);
                write_content_block_payload(&header.object, header.has_rep_layout, &raw, ctx, out)
                    .map_err(|e| format!("block: {e}"))?;
            }
        }
    }
    Ok(())
}

// ------------------------------------------------------------------------------------------------
// The walk
// ------------------------------------------------------------------------------------------------

/// Compares one record: its header re-encoded with the given body bits must be the record.
fn compare_piece(rec: &Rec, body: &[bool]) -> Result<(), String> {
    let mut r = BitReader::new(&rec.bytes, rec.bits);
    let header = BunchHeader::decode(&mut r).map_err(|e| format!("header: {e}"))?;
    let header_bits = rec.bits - rec.data_bits;
    if r.position() != header_bits {
        return Err("header length".into());
    }
    let mut w = BitWriter::new();
    let mut h = header.clone();
    h.bunch_data_bits = u32::try_from(body.len()).unwrap();
    h.encode(&mut w).map_err(|e| format!("header: {e}"))?;
    w.append(&pack(body));
    let ours = bits_of(&w);
    let theirs = bits_of_bytes(&rec.bytes, 0, rec.bits);
    if body.len() != rec.data_bits {
        return Err(format!(
            "body {} bits, captured {}",
            body.len(),
            rec.data_bits
        ));
    }
    match first_difference(&ours, &theirs) {
        Some(i) => Err(format!("bits differ from bit {i} (header {header_bits})")),
        None => Ok(()),
    }
}

fn body_of(rec: &Rec) -> Vec<bool> {
    bits_of_bytes(&rec.bytes, rec.bits - rec.data_bits, rec.data_bits)
}

/// The result of one record.
struct Outcome {
    role: String,
    source: String,
    /// Channel and reliable sequence, for matching resends.
    key: Option<(u64, u64)>,
    result: Result<(), String>,
}

fn outcome(rec: &Rec, result: Result<(), String>) -> Outcome {
    Outcome {
        role: rec.role.clone(),
        source: rec.source_ref.clone(),
        key: rec.ch_seq.map(|q| (rec.channel, q)),
        result,
    }
}

/// One result per s2c actor_open / pc_sequence record.
fn walk_session() -> (Vec<Outcome>, Vec<&'static str>) {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let mut walk = Walk::new();
    let mut results: Vec<Outcome> = Vec::new();
    // Reliable bunches already seen: a resend carries the same channel and sequence and must be
    // the identical bunch (the engine resends the stored bunch, `UChannel::ReceivedNak`).
    let mut originals: HashMap<(u64, u64), Vec<bool>> = HashMap::new();
    let mut resends: Vec<Outcome> = Vec::new();
    for value in &fx.records {
        if value.get("dir").and_then(Value::as_str) != Some("s2c") {
            continue;
        }
        let rec = rec(value);
        if rec.role != "actor_open" && rec.role != "pc_sequence" {
            continue;
        }
        let bits = bits_of_bytes(&rec.bytes, 0, rec.bits);
        if let (true, Some(q)) = (rec.reliable, rec.ch_seq) {
            if let Some(original) = originals.get(&(rec.channel, q)) {
                let same = *original == bits;
                resends.push(outcome(
                    &rec,
                    if same {
                        Ok(())
                    } else {
                        Err("a resend differs from its original".into())
                    },
                ));
                continue;
            }
            originals.insert((rec.channel, q), bits);
        }
        results.extend(step(&mut walk, rec));
    }
    // A resend is only as good as its original.
    for mut r in resends {
        let original_ok = results
            .iter()
            .any(|o| o.key == r.key && o.source != r.source && o.result.is_ok());
        if r.result.is_ok() && !original_ok {
            r.result = Err("its original failed".into());
        }
        results.push(r);
    }
    // Pieces still waiting for their final piece are failures, and so are exports no bunch used.
    for ch in walk.channels.values() {
        for p in &ch.pieces {
            results.push(outcome(p, Err("no final piece".into())));
        }
    }
    if !walk.deferred.is_empty() {
        results.push(Outcome {
            role: "pc_sequence".into(),
            source: "end of session".into(),
            key: None,
            result: Err(format!("exports never referenced: {:?}", walk.deferred)),
        });
    }
    (results, walk.framing_only.clone())
}

fn step(walk: &mut Walk, rec: Rec) -> Vec<Outcome> {
    if rec.exports {
        let r = export_piece(walk, &rec);
        return vec![outcome(&rec, r)];
    }
    let channel = walk.channels.entry(rec.channel).or_default();
    if rec.open {
        channel.open = true;
    }
    let done = !rec.partial || rec.partial_final;
    channel.pieces.push(rec);
    if !done {
        return Vec::new();
    }
    let pieces = std::mem::take(&mut channel.pieces);
    let open = std::mem::take(&mut channel.open);
    let export = channel.export.take();
    let result = logical(walk, &pieces, open, export);
    pieces
        .iter()
        .enumerate()
        .map(|(i, p)| {
            let r = match &result {
                Ok(bodies) => compare_piece(p, &bodies[i]),
                Err(e) => Err(e.clone()),
            };
            outcome(p, r)
        })
        .collect()
}

fn export_piece(walk: &mut Walk, rec: &Rec) -> Result<(), String> {
    let body = body_of(rec);
    let w = pack(&body);
    let bytes = w.clone().finish(false);
    let mut r = BitReader::new(&bytes, body.len());
    let objects = read_exports(&mut r).map_err(|e| format!("exports: {e}"))?;
    if r.remaining() != 0 {
        return Err(format!("{} bits after the exports", r.remaining()));
    }
    for o in &objects {
        walk.register_export(o)?;
    }
    let mut with_path = Vec::new();
    for o in &objects {
        walk.infer_acks(o, &mut with_path)?;
    }
    let map_before = walk.map.clone();
    let top: Vec<NetGuid> = objects.iter().map(|o| o.guid).collect();
    let tops = top.clone();
    let mut out = BitWriter::new();
    let exported = single_section(
        walk.map
            .write_exports(&top, &walk.cache, ONE_BUNCH)
            .map_err(|e| format!("write exports: {e}"))?,
        &mut out,
    )?;
    walk.packet += 1;
    walk.map.commit(PacketId(walk.packet), &exported);
    compare_piece(rec, &bits_of(&out))?;
    let channel = walk.channels.entry(rec.channel).or_default();
    if rec.open {
        channel.open = true;
    }
    channel.export = Some(PendingExport {
        map_before,
        bits: bits_of(&out),
        tops,
    });
    Ok(())
}

/// Re-encodes the logical bunch of `pieces`; returns the body of each piece.
fn logical(
    walk: &mut Walk,
    pieces: &[Rec],
    open: bool,
    export: Option<PendingExport>,
) -> Result<Vec<Vec<bool>>, String> {
    let first = pieces.first().ok_or("no piece")?;
    let class = first
        .class
        .as_deref()
        .and_then(class_info)
        .ok_or_else(|| format!("channel class {:?} has no table", first.class))?;
    let body: Vec<bool> = pieces.iter().flat_map(body_of).collect();
    // Pass 1: decode, register the dynamic objects met first here.
    let mut reg = Collect::default();
    content(
        walk,
        &body,
        open,
        class,
        &mut reg,
        None,
        &mut BitWriter::new(),
    )?;
    walk.register_dynamic(&reg.0)?;
    // Pass 2: decode and write.
    let mut out = BitWriter::new();
    let references = {
        let cache = std::mem::replace(&mut walk.cache, NetGuidCache::new());
        let mut ctx = PackageMapContext::new(&cache);
        let mut reg = Collect::default();
        let r = content(walk, &body, open, class, &mut reg, Some(&mut ctx), &mut out);
        let refs = ctx.references().to_vec();
        drop(ctx);
        walk.cache = cache;
        r?;
        refs
    };
    // The export piece in front of this content is what the package map writes for its references.
    walk.deferred.retain(|g| !references.contains(g));
    if let Some(export) = export.filter(|e| {
        let used = e.tops.iter().any(|g| references.contains(g));
        if !used {
            walk.deferred.extend(e.tops.iter().copied());
        }
        used
    }) {
        let map = export.map_before;
        let mut w = BitWriter::new();
        single_section(
            map.write_exports(&references, &walk.cache, ONE_BUNCH)
                .map_err(|e| format!("exports from references: {e}"))?,
            &mut w,
        )?;
        if let Some(i) = first_difference(&bits_of(&w), &export.bits) {
            return Err(format!(
                "exports from the content's references differ from bit {i}"
            ));
        }
    }
    let ours = bits_of(&out);
    let mut bodies = Vec::new();
    let mut at = 0usize;
    for p in pieces {
        let end = (at + p.data_bits).min(ours.len());
        bodies.push(ours[at.min(end)..end].to_vec());
        at += p.data_bits;
    }
    if ours.len() != body.len() {
        return Err(format!(
            "re-encoded {} bits, captured {}",
            ours.len(),
            body.len()
        ));
    }
    Ok(bodies)
}

fn check(role: &str) {
    let fx = load_fixture("2026-12-04", "udp-bunches");
    let expected = fx
        .records
        .iter()
        .filter(|v| {
            v.get("dir").and_then(Value::as_str) == Some("s2c")
                && v.get("role").and_then(Value::as_str) == Some(role)
        })
        .count();
    let (results, framing_only) = walk_session();
    let mine: Vec<&Outcome> = results.iter().filter(|o| o.role == role).collect();
    let ok = mine.iter().filter(|o| o.result.is_ok()).count();
    let fails: Vec<String> = mine
        .iter()
        .filter_map(|o| {
            o.result
                .as_ref()
                .err()
                .map(|e| format!("{}: {e}", o.source))
        })
        .collect();
    eprintln!(
        "{role}: {ok} bit-exact of {expected} records, {} failures; framing only: {framing_only:?}",
        fails.len()
    );
    assert!(fails.is_empty(), "{} failures: {fails:#?}", fails.len());
    assert!(
        framing_only.iter().all(|n| FRAMING_ONLY.contains(n)),
        "{framing_only:?}"
    );
    assert_eq!(mine.len(), expected, "every {role} record is compared");
    assert_non_vacuous(
        ok,
        &Fixture {
            records: Vec::new(),
            min_samples: expected,
        },
    );
}

#[test]
fn pc_rpc_bunches_reencode_byte_exact_after_guid_normalization() {
    check("pc_sequence");
}

#[test]
fn actor_open_bunches_reencode_byte_exact() {
    check("actor_open");
}
