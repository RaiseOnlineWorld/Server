//! NetGUID cache and per-connection exports (`ro_net_ue::netguid`, `ro_net_ue::export`): the engine's
//! assignment rule, injectable allocation, the export grammar against hand-written bits, the
//! acknowledgement rules per connection, and malformed export sections (R-PROTO-7/8).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::export::{
    ConnectionPackageMap, ExportError, ExportedObject, HAS_NETWORK_CHECKSUM, HAS_PATH, NO_LOAD,
    PackageMapContext, read_exports,
};
use ro_net_ue::netguid::{
    EngineAllocator, Load, NetGuid, NetGuidAllocator, NetGuidCache, NetGuidError, NetworkChecksum,
    ObjectPath,
};
use ro_net_ue::packet_id::PacketId;
use ro_protocol::rep::RepContext;
use ro_protocol::ue::{ObjectExport, ObjectRef};
use ro_protocol::{EncodeError, FString, udp};

/// A budget no test section reaches: one export bunch of 1024 bytes.
const ONE_BUNCH: usize = 8192;

/// Writes the export sections of `guids`, which must fit one section, into `w`.
fn write_one(
    map: &mut ConnectionPackageMap,
    guids: &[NetGuid],
    cache: &NetGuidCache,
    w: &mut BitWriter,
) -> Vec<NetGuid> {
    let sections = map.write_exports(guids, cache, ONE_BUNCH).unwrap();
    assert!(sections.len() <= 1, "{} sections", sections.len());
    let mut exported = Vec::new();
    for section in sections {
        w.append(&section.bits);
        exported = section.exported;
    }
    exported
}

fn hud_class() -> ObjectPath {
    ObjectPath::package("/Game/MMO/Blueprints/MMOHud", Load::Loadable).child(
        "MMOHud_C",
        Load::Loadable,
        NetworkChecksum::Class(&udp::MMO_HUD_C),
    )
}

fn persistent_level() -> ObjectPath {
    ObjectPath::package("/Game/Maps/Dorion/L_Dorion", Load::NoLoad)
        .child(
            "L_Dorion",
            Load::NoLoad,
            NetworkChecksum::NoReplicatedProperties,
        )
        .child(
            "PersistentLevel",
            Load::NoLoad,
            NetworkChecksum::NoReplicatedProperties,
        )
}

fn bits_of(w: &BitWriter) -> Vec<bool> {
    let n = w.num_bits();
    let bytes = w.clone().finish(false);
    (0..n).map(|i| (bytes[i / 8] >> (i % 8)) & 1 == 1).collect()
}

/// Hands out a fixed list of NetGUIDs, as a test that replays a capture's values does.
#[derive(Clone, Default)]
struct Scripted(Arc<Mutex<VecDeque<NetGuid>>>);

impl NetGuidAllocator for Scripted {
    fn allocate(&mut self, is_static: bool) -> Result<NetGuid, NetGuidError> {
        self.0
            .lock()
            .unwrap()
            .pop_front()
            .ok_or(NetGuidError::Exhausted { is_static })
    }
}

#[test]
fn static_and_dynamic_guids_follow_the_engine_bit_rule() {
    // CreateFromIndex(++NetworkGuidIndex[IsStatic], IsStatic): (index << 1) | static.
    let mut engine = EngineAllocator::default();
    assert_eq!(engine.allocate(false), Ok(NetGuid(2)));
    assert_eq!(engine.allocate(true), Ok(NetGuid(3)));
    assert_eq!(engine.allocate(false), Ok(NetGuid(4)));
    assert_eq!(engine.allocate(true), Ok(NetGuid(5)));
    assert_eq!(NetGuid::from_index(41, true), Some(NetGuid(83)));
    assert_eq!(NetGuid::from_index(u64::MAX, false), None);
    assert!(NetGuid(3).is_static() && !NetGuid(3).is_dynamic());
    assert!(NetGuid(2).is_dynamic() && !NetGuid(2).is_static());
    assert!(!NetGuid(0).is_valid() && !NetGuid(0).is_dynamic());
    assert!(NetGuid(1).is_default());

    let mut cache = NetGuidCache::new();
    // The object first, then its outers, as InternalWriteObject assigns them while exporting: the
    // capture's level chain is PersistentLevel 3, L_Dorion 5, its package 7.
    let level = cache.assign_static(&persistent_level()).unwrap();
    assert_eq!(level, NetGuid(3));
    let world = cache.lookup(level).unwrap().path.clone().unwrap();
    assert_eq!(world.outer, NetGuid(5));
    assert!(world.no_load);
    let package = cache
        .lookup(NetGuid(5))
        .unwrap()
        .path
        .clone()
        .unwrap()
        .outer;
    assert_eq!(package, NetGuid(7));
    assert_eq!(
        cache.lookup(package).unwrap().path.as_ref().unwrap().outer,
        NetGuid::NULL
    );
    // A path is assigned once: the registry returns it again.
    assert_eq!(cache.assign_static(&persistent_level()), Ok(NetGuid(3)));
    assert_eq!(cache.find_static(&persistent_level()), Some(NetGuid(3)));
    // A new object under a known outer takes one new NetGUID.
    let hud = cache.assign_static(&hud_class()).unwrap();
    assert_eq!(hud, NetGuid(9));
    assert_eq!(
        cache
            .lookup(hud)
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .network_checksum,
        0x295e_1466
    );
    // Dynamic objects are even and have no path; a stably named sub-object of one has.
    let actor = cache.assign_dynamic().unwrap();
    assert_eq!(actor, NetGuid(2));
    assert!(cache.lookup(actor).unwrap().path.is_none());
    let component = cache
        .assign_dynamic_subobject(
            actor,
            "SocialSystemComponent",
            NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        )
        .unwrap();
    assert_eq!(component, NetGuid(4));
    let path = cache.lookup(component).unwrap().path.clone().unwrap();
    assert_eq!(path.outer, actor);
    assert!(path.no_load);
    assert_eq!(path.network_checksum, 0xa012_a0a3);
}

#[test]
fn allocation_order_is_injectable() {
    let script = Scripted::default();
    script
        .0
        .lock()
        .unwrap()
        .extend([NetGuid(13), NetGuid(15), NetGuid(141_892)]);
    let mut cache = NetGuidCache::with_allocator(Box::new(script.clone()));
    assert_eq!(cache.assign_static(&hud_class()), Ok(NetGuid(13)));
    assert_eq!(
        cache
            .lookup(NetGuid(13))
            .unwrap()
            .path
            .as_ref()
            .unwrap()
            .outer,
        NetGuid(15)
    );
    assert_eq!(cache.assign_dynamic(), Ok(NetGuid(141_892)));
}

#[test]
fn bad_allocations_and_inconsistent_paths_are_refused() {
    let script = Scripted::default();
    let mut cache = NetGuidCache::with_allocator(Box::new(script.clone()));
    let push = |g: u64| script.0.lock().unwrap().push_back(NetGuid(g));
    // Wrong kind, the default GUID, the null GUID.
    push(4);
    assert!(matches!(
        cache.assign_static(&hud_class()),
        Err(NetGuidError::BadAllocation { guid: 4, .. })
    ));
    push(1);
    assert!(cache.assign_static(&hud_class()).is_err());
    push(0);
    assert!(cache.assign_dynamic().is_err());
    // A NetGUID handed out twice.
    push(6);
    assert_eq!(cache.assign_dynamic(), Ok(NetGuid(6)));
    push(6);
    assert!(matches!(
        cache.assign_dynamic(),
        Err(NetGuidError::BadAllocation { guid: 6, .. })
    ));
    // A failed assignment leaves nothing behind.
    assert!(cache.find_static(&hud_class()).is_none());
    // The same path with another checksum is a conflict.
    push(3);
    push(5);
    cache.assign_static(&hud_class()).unwrap();
    let other = ObjectPath::package("/Game/MMO/Blueprints/MMOHud", Load::Loadable).child(
        "MMOHud_C",
        Load::Loadable,
        NetworkChecksum::NoReplicatedProperties,
    );
    assert!(matches!(
        cache.assign_static(&other),
        Err(NetGuidError::Conflict { .. })
    ));
    // A class without a build-layer checksum cannot be exported.
    let actor = ObjectPath::package("/Script/Engine", Load::Loadable).child(
        "Actor",
        Load::Loadable,
        NetworkChecksum::Class(&udp::ACTOR),
    );
    assert!(matches!(
        cache.assign_static(&actor),
        Err(NetGuidError::NoChecksum { class: "Actor" })
    ));
    // A sub-object of an unknown outer.
    assert!(matches!(
        cache.assign_dynamic_subobject(NetGuid(100), "X", NetworkChecksum::NoReplicatedProperties),
        Err(NetGuidError::Unknown { guid: 100 })
    ));
    // An outer chain deeper than the client accepts.
    let mut deep = ObjectPath::package("/Game/Deep", Load::Loadable);
    for i in 0..20 {
        deep = deep.child(
            &format!("o{i}"),
            Load::Loadable,
            NetworkChecksum::NoReplicatedProperties,
        );
    }
    assert!(matches!(
        cache.assign_static(&deep),
        Err(NetGuidError::TooDeep { .. })
    ));
}

/// The export section of the HUD class as `ExportNetGUID` writes it, by hand.
fn hud_export_bits(hud: u64, package: u64, with_path: bool) -> BitWriter {
    let mut w = BitWriter::new();
    w.write_bit(false); // bHasRepLayoutExport
    w.write_u32_le(1); // NumGUIDsInBunch
    w.write_int_packed64(hud);
    if with_path {
        w.write_bits(u64::from(HAS_PATH | HAS_NETWORK_CHECKSUM), 8);
        w.write_int_packed64(package);
        w.write_bits(u64::from(HAS_PATH | HAS_NETWORK_CHECKSUM), 8);
        w.write_int_packed64(0);
        FString::new("/Game/MMO/Blueprints/MMOHud")
            .write_bits(&mut w, "t")
            .unwrap();
        w.write_u32_le(0);
        FString::new("MMOHud_C").write_bits(&mut w, "t").unwrap();
        w.write_u32_le(0x295e_1466);
    }
    w
}

#[test]
fn exports_are_written_once_per_connection() {
    let mut cache = NetGuidCache::new();
    let hud = cache.assign_static(&hud_class()).unwrap();
    let mut first = ConnectionPackageMap::new();
    let mut second = ConnectionPackageMap::new();

    let mut w = BitWriter::new();
    let exported = write_one(&mut first, &[hud, hud], &cache, &mut w);
    assert_eq!(exported, vec![hud, NetGuid(5)]);
    assert_eq!(bits_of(&w), bits_of(&hud_export_bits(3, 5, true)));

    // In flight: the engine exports again until the packet is acknowledged.
    first.commit(PacketId(10), &exported);
    let mut again = BitWriter::new();
    assert_eq!(write_one(&mut first, &[hud], &cache, &mut again).len(), 2);
    // Acknowledged: never again on this connection.
    first.on_delivered(PacketId(10));
    assert!(first.is_acked(hud) && first.is_acked(NetGuid(5)));
    let mut none = BitWriter::new();
    assert!(write_one(&mut first, &[hud], &cache, &mut none).is_empty());
    assert_eq!(none.num_bits(), 0);
    // Another connection of the same instance has seen nothing.
    let mut other = BitWriter::new();
    assert_eq!(write_one(&mut second, &[hud], &cache, &mut other).len(), 2);
    assert_eq!(bits_of(&other), bits_of(&hud_export_bits(3, 5, true)));

    // A lost packet makes its exports pending again; an older acknowledged one stays.
    second.commit(PacketId(7), &[hud, NetGuid(5)]);
    second.on_lost(PacketId(7));
    assert!(!second.is_acked(hud));
    let mut resend = BitWriter::new();
    assert_eq!(write_one(&mut second, &[hud], &cache, &mut resend).len(), 2);
    // An acknowledgement of an earlier packet does not cover a later one.
    second.commit(PacketId(9), &[hud, NetGuid(5)]);
    second.on_delivered(PacketId(8));
    assert!(!second.is_acked(hud));
    second.on_delivered(PacketId(9));
    assert!(second.is_acked(hud));
}

#[test]
fn an_acknowledged_outer_is_written_without_its_path() {
    let mut cache = NetGuidCache::new();
    let level = cache.assign_static(&persistent_level()).unwrap();
    let npc_path = persistent_level().child(
        "AgathaQuest",
        Load::NoLoad,
        NetworkChecksum::Class(&udp::NPC_C),
    );
    let npc = cache.assign_static(&npc_path).unwrap();
    let mut map = ConnectionPackageMap::new();
    map.commit(PacketId(1), &[level, NetGuid(5), NetGuid(7)]);
    map.on_delivered(PacketId(1));
    let mut w = BitWriter::new();
    let exported = write_one(&mut map, &[npc], &cache, &mut w);
    assert_eq!(exported, vec![npc]);
    // The capture's InitNpcClinet exports: (NPC, 7, (3, 6), name, checksum).
    let mut expected = BitWriter::new();
    expected.write_bit(false);
    expected.write_u32_le(1);
    expected.write_int_packed64(npc.0);
    expected.write_bits(u64::from(HAS_PATH | NO_LOAD | HAS_NETWORK_CHECKSUM), 8);
    expected.write_int_packed64(level.0);
    expected.write_bits(u64::from(NO_LOAD | HAS_NETWORK_CHECKSUM), 8);
    FString::new("AgathaQuest")
        .write_bits(&mut expected, "t")
        .unwrap();
    // The class checksum of NPC_C in the served build (0x3d06ca97 up to 2026-12-04, 0xaf01fc75 since 2026-12-17).
    expected.write_u32_le(udp::NPC_C.checksum.unwrap());
    assert_eq!(bits_of(&w), bits_of(&expected));

    // A dynamic outer is never exported by path: flags 6, as SocialSystemComponent's PC.
    let pc = cache.assign_dynamic().unwrap();
    let component = cache
        .assign_dynamic_subobject(
            pc,
            "SocialSystemComponent",
            NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        )
        .unwrap();
    let mut w = BitWriter::new();
    // The actor itself needs no export.
    assert_eq!(
        write_one(&mut map, &[pc, component], &cache, &mut w),
        vec![component]
    );
    let bytes = w.clone().finish(false);
    let mut r = BitReader::new(&bytes, w.num_bits());
    let read = read_exports(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(read.len(), 1);
    assert_eq!(
        read[0].flags,
        Some(HAS_PATH | NO_LOAD | HAS_NETWORK_CHECKSUM)
    );
    let path = read[0].path.as_ref().unwrap();
    assert_eq!(path.outer.guid, pc);
    assert_eq!(path.outer.flags, Some(NO_LOAD | HAS_NETWORK_CHECKSUM));
    assert_eq!(path.network_checksum, Some(0xa012_a0a3));
}

#[test]
fn export_sections_roundtrip() {
    let mut cache = NetGuidCache::new();
    let hud = cache.assign_static(&hud_class()).unwrap();
    let level = cache.assign_static(&persistent_level()).unwrap();
    let mut map = ConnectionPackageMap::new();
    let mut w = BitWriter::new();
    write_one(&mut map, &[hud, level], &cache, &mut w);
    let bytes = w.clone().finish(false);
    let mut r = BitReader::new(&bytes, w.num_bits());
    let read: Vec<ExportedObject> = read_exports(&mut r).unwrap();
    assert_eq!(r.remaining(), 0);
    assert_eq!(read.len(), 2);
    assert_eq!(read[0].guid, hud);
    assert_eq!(read[1].guid, level);
    let name = &read[1].path.as_ref().unwrap().name;
    assert_eq!(name.to_text().unwrap(), "PersistentLevel");
}

#[test]
fn malformed_export_sections_are_errors() {
    let mut cache = NetGuidCache::new();
    let hud = cache.assign_static(&hud_class()).unwrap();
    let mut w = BitWriter::new();
    write_one(&mut ConnectionPackageMap::new(), &[hud], &cache, &mut w);
    let bytes = w.clone().finish(false);
    // Every cut is an error, never a panic.
    for cut in 0..w.num_bits() {
        let mut r = BitReader::new(&bytes, cut);
        assert!(read_exports(&mut r).is_err(), "cut at {cut}");
    }
    // A RepLayout export is refused on a game connection.
    let mut relayout = BitWriter::new();
    relayout.write_bit(true);
    relayout.write_u32_le(0);
    let b = relayout.clone().finish(false);
    assert!(read_exports(&mut BitReader::new(&b, relayout.num_bits())).is_err());
    // More objects than MaxSerializedNetGuids.
    let mut many = BitWriter::new();
    many.write_bit(false);
    many.write_u32_le(2049);
    let b = many.clone().finish(false);
    assert!(read_exports(&mut BitReader::new(&b, many.num_bits())).is_err());
    // An outer chain of 17 levels.
    let mut deep = BitWriter::new();
    deep.write_bit(false);
    deep.write_u32_le(1);
    for g in 0..18u64 {
        deep.write_int_packed64(3 + 2 * g);
        deep.write_bits(u64::from(HAS_PATH), 8);
    }
    let b = deep.clone().finish(false);
    assert!(read_exports(&mut BitReader::new(&b, deep.num_bits())).is_err());
}

#[test]
fn the_context_refuses_references_the_server_cannot_write() {
    let mut cache = NetGuidCache::new();
    let hud = cache.assign_static(&hud_class()).unwrap();
    let mut ctx = PackageMapContext::new(&cache);
    assert_eq!(ctx.object_written(&ObjectRef::new(0), "f"), Ok(()));
    assert_eq!(ctx.object_written(&ObjectRef::new(hud.0), "f"), Ok(()));
    assert_eq!(ctx.object_written(&ObjectRef::new(hud.0), "f"), Ok(()));
    assert_eq!(ctx.references(), &[hud]);
    assert_eq!(
        ctx.object_written(&ObjectRef::new(41), "f"),
        Err(EncodeError::Inconsistent { field: "f" })
    );
    let by_path = ObjectRef {
        net_guid: 1,
        export: Some(Box::new(ObjectExport {
            flags: 0,
            path: None,
        })),
    };
    assert!(ctx.object_written(&by_path, "f").is_err());
}

fn npc(name: &str) -> ObjectPath {
    persistent_level().child(name, Load::NoLoad, NetworkChecksum::Class(&udp::NPC_C))
}

#[test]
fn exports_overflowing_one_bunch_go_into_several_sections() {
    // The engine closes an export bunch when the next object does not fit and starts a new one
    // (`ExportNetGUID`, PackageMapClient.cpp:1382-1500); each section is consumed on its own.
    let mut cache = NetGuidCache::new();
    let npcs: Vec<NetGuid> = (0..40)
        .map(|i| {
            cache
                .assign_static(&npc(&format!("LevelNpc{i:02}")))
                .unwrap()
        })
        .collect();
    // The first NPC took the first static NetGUID, its outers the next ones.
    let level = cache.find_static(&persistent_level()).unwrap();
    let map = ConnectionPackageMap::new();
    let budget = 1200;
    let sections = map.write_exports(&npcs, &cache, budget).unwrap();
    assert!(sections.len() > 1, "{} sections", sections.len());
    let mut announced = Vec::new();
    for section in &sections {
        assert!(section.bits.num_bits() <= budget);
        let bytes = section.bits.clone().finish(false);
        let mut r = BitReader::new(&bytes, section.bits.num_bits());
        let objects = read_exports(&mut r).unwrap();
        assert_eq!(r.remaining(), 0);
        // A new section does not know the previous one's paths: the level chain goes again.
        let first = objects.first().unwrap();
        assert_eq!(
            first.path.as_ref().unwrap().outer.flags,
            Some(HAS_PATH | NO_LOAD | HAS_NETWORK_CHECKSUM)
        );
        announced.extend(objects.iter().map(|o| o.guid));
        assert!(section.exported.contains(&level));
    }
    assert_eq!(announced, npcs);
    // One object that does not fit an empty section is an error (the engine's Fatal).
    assert!(matches!(
        map.write_exports(&npcs[..1], &cache, 64),
        Err(ExportError::TooLarge { .. })
    ));
    // Nothing to export: no section.
    assert!(map.write_exports(&[], &cache, budget).unwrap().is_empty());
}

/// Phase 2 G-P2-22 (a): the engine exports at every reference (`SerializeObject`), so an object
/// referenced again after its export bunch closed is exported again in the next one. The context
/// keeps every reference in write order; `references` stays first-reference order.
#[test]
fn a_repeated_reference_after_a_section_split_is_exported_again() {
    let mut cache = NetGuidCache::new();
    let npcs: Vec<NetGuid> = (0..40)
        .map(|i| {
            cache
                .assign_static(&npc(&format!("LevelNpc{i:02}")))
                .unwrap()
        })
        .collect();
    let first = npcs[0];
    let mut ctx = PackageMapContext::new(&cache);
    for guid in npcs.iter().chain([&first]) {
        ctx.reference(*guid, "f").unwrap();
    }
    assert_eq!(ctx.references(), npcs.as_slice(), "first-reference order");
    assert_eq!(ctx.occurrences().len(), npcs.len() + 1, "every reference");
    let map = ConnectionPackageMap::new();
    let budget = 1200;
    let sections = map
        .write_exports(ctx.occurrences(), &cache, budget)
        .unwrap();
    assert!(sections.len() > 1, "{} sections", sections.len());
    let announced = |section: &ro_net_ue::export::ExportSection| {
        let bytes = section.bits.clone().finish(false);
        let mut r = BitReader::new(&bytes, section.bits.num_bits());
        read_exports(&mut r)
            .unwrap()
            .iter()
            .map(|o| o.guid)
            .collect::<Vec<_>>()
    };
    let head = announced(&sections[0]);
    let tail = announced(sections.last().unwrap());
    assert_eq!(head.first(), Some(&first));
    assert_eq!(
        tail.last(),
        Some(&first),
        "the repeat after the split is announced again"
    );
    // Within one section a repeat is announced once.
    let deduplicated = map.write_exports(&[first, first], &cache, budget).unwrap();
    assert_eq!(deduplicated.len(), 1);
    assert_eq!(announced(&deduplicated[0]), [first]);
    // A rollback forgets the repeats after the mark, and the references they alone made.
    let mark = ctx.mark();
    ctx.reference(npcs[1], "f").unwrap();
    ctx.rollback(mark);
    assert_eq!(ctx.occurrences().len(), npcs.len() + 1);
    let mut fresh = PackageMapContext::new(&cache);
    let mark = fresh.mark();
    fresh.reference(first, "f").unwrap();
    fresh.rollback(mark);
    assert!(fresh.references().is_empty() && fresh.occurrences().is_empty());
}

#[test]
fn wire_sequences_extend_to_packet_ids() {
    // The 14-bit header sequence is the low bits of the connection's packet id; a report names a
    // packet of the in-flight window ending at the newest packet sent.
    let newest = PacketId(16_384 * 3 + 5);
    assert_eq!(PacketId::from_wire(5, newest), Some(newest));
    assert_eq!(
        PacketId::from_wire(16_383, newest),
        Some(PacketId(16_384 * 3 - 1))
    );
    assert_eq!(PacketId::from_wire(0, PacketId(2)), Some(PacketId(0)));
    // A sequence ahead of the newest packet, or older than the window, names no packet in flight.
    assert_eq!(PacketId::from_wire(6, newest), None);
    assert_eq!(
        PacketId::from_wire(16_384 - 300, PacketId(16_384 + 5)),
        None
    );
    assert_eq!(PacketId::from_wire(20_000, newest), None);
}

#[test]
fn removed_actors_take_their_sub_objects_and_connections_forget_them() {
    let mut cache = NetGuidCache::new();
    let actor = cache.assign_dynamic().unwrap();
    let component = cache
        .assign_dynamic_subobject(
            actor,
            "SocialSystemComponent",
            NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        )
        .unwrap();
    let mut map = ConnectionPackageMap::new();
    map.commit(PacketId(1), &[component]);
    map.on_delivered(PacketId(1));
    assert!(map.is_acked(component));
    let removed = cache.remove_dynamic(actor);
    assert_eq!(removed, [actor, component]);
    assert!(cache.lookup(actor).is_none());
    assert!(cache.lookup(component).is_none());
    for guid in removed {
        map.forget(guid);
    }
    assert!(!map.is_acked(component));
}

/// G-Q-40: sub-objects are found by the outer of their path; a dynamic object without a path is
/// linked to no actor and stays until it is removed by its own NetGUID. Static objects never go.
#[test]
fn only_stably_named_sub_objects_go_with_their_actor() {
    let mut cache = NetGuidCache::new();
    let level = cache.assign_static(&persistent_level()).unwrap();
    let actor = cache.assign_dynamic().unwrap();
    let component = cache
        .assign_dynamic_subobject(
            actor,
            "SocialSystemComponent",
            NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        )
        .unwrap();
    let unnamed = cache.assign_dynamic().unwrap();
    assert_eq!(cache.remove_dynamic(actor), [actor, component]);
    assert!(cache.lookup(unnamed).is_some());
    assert_eq!(cache.remove_dynamic(unnamed), [unnamed]);
    assert!(cache.lookup(unnamed).is_none());
    // A static object, or one already gone, removes nothing.
    assert!(cache.remove_dynamic(level).is_empty());
    assert!(cache.lookup(level).is_some());
    assert!(cache.remove_dynamic(actor).is_empty());
}

/// G-Q-40: the second `TooLarge` of `write_exports`. An object that fits the open section only
/// because its outers are already in it closes that section; in the fresh one its outers carry
/// their paths again, and if it does not fit an empty section then, it is refused.
#[test]
fn an_object_that_fits_only_beside_its_outers_is_too_large_for_a_fresh_section() {
    let mut cache = NetGuidCache::new();
    let short = cache.assign_static(&npc("A")).unwrap();
    let long = cache
        .assign_static(&npc("AnNpcWhoseNameIsLongerThanTheFirst"))
        .unwrap();
    let map = ConnectionPackageMap::new();
    let alone = |guid: NetGuid| {
        let sections = map.write_exports(&[guid], &cache, ONE_BUNCH).unwrap();
        assert_eq!(sections.len(), 1);
        sections[0].bits.num_bits()
    };
    // The budget is exactly the short NPC's section with the level chain.
    let budget = alone(short);
    let long_alone = alone(long);
    assert!(long_alone > budget, "{long_alone} <= {budget}");
    assert_eq!(
        map.write_exports(&[short], &cache, budget).unwrap().len(),
        1
    );
    match map.write_exports(&[short, long], &cache, budget) {
        Err(ExportError::TooLarge {
            guid,
            bits,
            budget: refused_budget,
        }) => {
            assert_eq!(guid, long.0, "the second object, not the first");
            assert_eq!(bits, long_alone);
            assert_eq!(refused_budget, budget);
        }
        other => panic!("expected TooLarge, got {other:?}"),
    }
}

#[test]
fn a_failed_write_takes_its_references_back() {
    let mut cache = NetGuidCache::new();
    let hud = cache.assign_static(&hud_class()).unwrap();
    let mut ctx = PackageMapContext::new(&cache);
    let mark = ctx.mark();
    ctx.object_written(&ObjectRef::new(hud.0), "f").unwrap();
    assert_eq!(ctx.references(), &[hud]);
    ctx.rollback(mark);
    assert!(ctx.references().is_empty());
}
