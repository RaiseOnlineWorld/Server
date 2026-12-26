//! Property and RPC writer, `SerializeNewActor`, replication conditions and the per-connection
//! shadow state (`ro_net_ue::replication`, `ro_net_ue::rpc`): hand-written bits for each form, round
//! trips through the readers, malformed input (R-PROTO-7/8) and the spec §9.4 invariants.

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use ro_bitstream::{BitReader, BitWriter};
use ro_net_ue::export::PackageMapContext;
use ro_net_ue::netguid::{Load, NetGuid, NetGuidCache, NetworkChecksum, ObjectPath};
use ro_net_ue::packet_id::{PacketId, PacketIdRange};
use ro_net_ue::replication::{
    ChangeVersions, ContentObject, NewActor, PlayerControllerInit, RepFlags, RepShadow, SpawnInfo,
    SpawnRotation, SpawnVector, condition_mask, read_content_block_header, read_new_actor,
    write_content_block, write_content_block_payload, write_new_actor,
};
use ro_net_ue::rpc::{read_field_header, write_rpc, write_rpc_block};
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::{FieldMask, Replicated, ReplicatedClass, Rpc};
use ro_protocol::rpcs::mmo_player_controller_c::{
    ClientCapBandwidthParams, ClientRestartParams, ClientSetHudParams, ClientSetRotationParams,
};
use ro_protocol::rpcs::mmo_player_state_c::SetZoneNameParams;
use ro_protocol::udp::{self, MmoPlayerStateCRep};
use ro_protocol::ue::{ObjectRef, Rotator};
use ro_protocol::{EncodeError, FString};

fn bits_of(w: &BitWriter) -> Vec<bool> {
    let n = w.num_bits();
    let bytes = w.clone().finish(false);
    (0..n).map(|i| (bytes[i / 8] >> (i % 8)) & 1 == 1).collect()
}

fn reader(w: &BitWriter) -> (Vec<u8>, usize) {
    (w.clone().finish(false), w.num_bits())
}

/// A null context: no NetGUID is known.
struct NoObjects;

impl ro_protocol::rep::RepContext for NoObjects {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(
        &mut self,
        _: &ObjectRef,
        _: &'static str,
    ) -> Result<(), ro_protocol::DecodeError> {
        Ok(())
    }
}

fn player_state() -> MmoPlayerStateCRep {
    let mut ps = MmoPlayerStateCRep::default();
    ps.remote_role.set(ENetRole::RoleSimulatedProxy);
    ps.role.set(ENetRole::RoleAuthority);
    ps.player_name_private.set(FString::new("Hero"));
    ps.player_id.set(7);
    ps
}

#[test]
fn open_writes_full_state_and_later_updates_only_changes() {
    let class = &udp::MMO_PLAYER_STATE_C;
    let mut ps = player_state();
    let mut versions = ChangeVersions::new(class);
    versions.fold(&mut ps);
    assert!(ps.dirty_mask().is_empty(), "fold clears the dirty bits");

    // A connection opening the channel gets every field ever set.
    let mut shadow = RepShadow::new(class);
    assert!(shadow.nothing_sent());
    let full = shadow.pending(&versions);
    assert_eq!(full, versions.set_fields());
    assert_eq!(full.len(), 4);
    let cache = NetGuidCache::new();
    let mut ctx = PackageMapContext::new(&cache);
    let mut open = BitWriter::new();
    assert!(write_content_block(&ps, &ContentObject::Actor, &full, &mut ctx, &mut open).unwrap());
    shadow.sent(PacketIdRange::one(PacketId(1)), &full, &versions);
    assert!(!shadow.nothing_sent());

    // Nothing changed: nothing pending, and an empty selection writes no block.
    assert!(shadow.pending(&versions).is_empty());
    let mut none = BitWriter::new();
    let empty = FieldMask::empty();
    assert!(!write_content_block(&ps, &ContentObject::Actor, &empty, &mut ctx, &mut none).unwrap());
    assert_eq!(none.num_bits(), 0);

    // One change: only that field, also for a connection that has the open in flight.
    ps.player_name_private.set(FString::new("Hero2"));
    ps.role.set(ENetRole::RoleAuthority); // same value: not dirty
    versions.fold(&mut ps);
    let update = shadow.pending(&versions);
    let name = MmoPlayerStateCRep::PLAYER_NAME_PRIVATE_INDEX;
    assert_eq!(update.iter().collect::<Vec<_>>(), vec![name]);

    // A late joiner still gets the full state, with the new name.
    let late = RepShadow::new(class);
    assert_eq!(late.pending(&versions), versions.set_fields());

    // The open block is the header (bHasRepLayout 1, bIsActor 1), the packed size and the tape.
    let mut tape = BitWriter::new();
    let first = player_state();
    first.write_props(&mut tape, &full, &mut NoObjects).unwrap();
    let mut expected = BitWriter::new();
    expected.write_bit(true);
    expected.write_bit(true);
    expected.write_int_packed(u32::try_from(tape.num_bits()).unwrap());
    expected.append(&tape);
    assert_eq!(bits_of(&open), bits_of(&expected));
    let (bytes, n) = reader(&open);
    let mut r = BitReader::new(&bytes, n);
    let header = read_content_block_header(&mut r, true, &mut NoObjects).unwrap();
    assert!(header.has_rep_layout);
    assert_eq!(header.object, ContentObject::Actor);
    assert_eq!(header.payload_bits, tape.num_bits());
    let read = MmoPlayerStateCRep::read_props(&mut r, &mut NoObjects).unwrap();
    assert_eq!(read.received, full);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn nak_marks_fields_for_resend_for_that_connection_only() {
    let class = &udp::MMO_PLAYER_STATE_C;
    let mut ps = player_state();
    let mut versions = ChangeVersions::new(class);
    versions.fold(&mut ps);
    let mut a = RepShadow::new(class);
    let mut b = RepShadow::new(class);
    let full = versions.set_fields();
    a.sent(PacketIdRange::one(PacketId(1)), &full, &versions);
    b.sent(PacketIdRange::one(PacketId(1)), &full, &versions);
    a.on_delivered(PacketId(1));
    b.on_delivered(PacketId(1));

    ps.player_id.set(8);
    ps.player_name_private.set(FString::new("X"));
    versions.fold(&mut ps);
    let changed = a.pending(&versions);
    assert_eq!(changed.len(), 2);
    a.sent(PacketIdRange::one(PacketId(2)), &changed, &versions);
    b.sent(PacketIdRange::one(PacketId(2)), &changed, &versions);
    a.on_lost(PacketId(2));
    b.on_delivered(PacketId(2));
    assert_eq!(
        a.pending(&versions),
        changed,
        "lost fields are pending again on a"
    );
    assert!(b.pending(&versions).is_empty(), "b received them");

    // The loss of an older packet makes its whole changelist pending again, even a field a later
    // packet already carries in a newer version (the engine merges the NAK'd changelist into the
    // next send, G-P2-22 (b)).
    a.sent(PacketIdRange::one(PacketId(3)), &changed, &versions);
    ps.player_id.set(9);
    versions.fold(&mut ps);
    let only_id = FieldMask::of_names(class, &["PlayerID"]).unwrap();
    assert_eq!(a.pending(&versions), only_id);
    a.sent(PacketIdRange::one(PacketId(4)), &only_id, &versions);
    assert!(a.pending(&versions).is_empty());
    a.on_lost(PacketId(3));
    assert_eq!(a.pending(&versions), changed, "the whole lost changelist");
    // Delivered later: the newer send of PlayerID arrived, the lost name is still pending.
    a.on_delivered(PacketId(4));
    let pending: Vec<usize> = a.pending(&versions).iter().collect();
    assert_eq!(
        pending,
        vec![
            MmoPlayerStateCRep::PLAYER_ID_INDEX,
            MmoPlayerStateCRep::PLAYER_NAME_PRIVATE_INDEX
        ],
        "a resend is decided at the loss; the next update sends both"
    );
    // A lost open makes its fields pending again; whether the channel is still opening is the
    // channel's state (`bNetInitial`), which a NAK never resets: the reliable open is resent.
    let mut c = RepShadow::new(class);
    c.sent(
        PacketIdRange::one(PacketId(5)),
        &versions.set_fields(),
        &versions,
    );
    c.on_lost(PacketId(5));
    assert_eq!(c.pending(&versions), versions.set_fields());

    // A bunch split over packets 10..=12: a NAK of any of them makes its fields pending again;
    // the bunch is delivered when the last one is acknowledged.
    let mut d = RepShadow::new(class);
    let split = PacketIdRange::new(PacketId(10), PacketId(12)).unwrap();
    d.sent(split, &versions.set_fields(), &versions);
    d.on_lost(PacketId(11));
    assert_eq!(d.pending(&versions), versions.set_fields());
    let mut e = RepShadow::new(class);
    e.sent(split, &versions.set_fields(), &versions);
    e.on_delivered(PacketId(11));
    e.on_lost(PacketId(10));
    assert_eq!(
        e.pending(&versions),
        versions.set_fields(),
        "not delivered before its last packet"
    );
    let mut f = RepShadow::new(class);
    f.sent(split, &versions.set_fields(), &versions);
    f.on_delivered(PacketId(12));
    f.on_lost(PacketId(12));
    assert!(
        f.pending(&versions).is_empty(),
        "delivered, a late NAK changes nothing"
    );
    assert!(PacketIdRange::new(PacketId(3), PacketId(2)).is_none());
}

#[test]
fn conditions_follow_the_engine_condition_map() {
    let class = &udp::MMO_PLAYER_STATE_C;
    let field = |name: &str| class.field_index(name).unwrap();
    let owner_open = condition_mask(
        class,
        RepFlags {
            net_initial: true,
            net_owner: true,
            net_simulated: false,
            rep_physics: false,
        },
    )
    .unwrap();
    assert!(
        owner_open.contains(field("PlayerID")),
        "initial_only on open"
    );
    assert!(!owner_open.contains(field("CompressedPing")), "skip_owner");
    assert!(
        !owner_open.contains(field("ReplicatedMovement")),
        "simulated_or_physics"
    );
    assert!(
        owner_open.contains(field("AttachmentReplication.AttachParent")),
        "custom"
    );
    let other_update = condition_mask(
        class,
        RepFlags {
            net_initial: false,
            net_owner: false,
            net_simulated: true,
            rep_physics: false,
        },
    )
    .unwrap();
    assert!(!other_update.contains(field("PlayerID")));
    assert!(other_update.contains(field("CompressedPing")));
    assert!(other_update.contains(field("ReplicatedMovement")));
    assert!(other_update.contains(field("PlayerNamePrivate")));
    // Every condition of every generated class is an engine condition.
    for class in udp::CLASSES {
        assert!(
            condition_mask(class, RepFlags::default()).is_ok(),
            "{}",
            class.name
        );
    }
}

#[test]
fn sub_object_headers_have_the_server_form() {
    let mut cache = NetGuidCache::new();
    let actor = cache.assign_dynamic().unwrap();
    let component = cache
        .assign_dynamic_subobject(
            actor,
            "SocialSystemComponent",
            NetworkChecksum::Class(&udp::SOCIAL_SYSTEM_COMPONENT_C),
        )
        .unwrap();
    let class = cache
        .assign_static(
            &ObjectPath::package("/Script/Engine", Load::Loadable).child(
                "SpectatorPawn",
                Load::Loadable,
                NetworkChecksum::Class(&udp::SPECTATOR_PAWN),
            ),
        )
        .unwrap();
    let mut ctx = PackageMapContext::new(&cache);
    let empty = BitWriter::new();
    let mut w = BitWriter::new();
    write_content_block_payload(
        &ContentObject::StablyNamed(component),
        false,
        &empty,
        &mut ctx,
        &mut w,
    )
    .unwrap();
    let created = ContentObject::Created {
        object: component,
        class,
        outer: Some(actor),
    };
    write_content_block_payload(&created, false, &empty, &mut ctx, &mut w).unwrap();
    let mut expected = BitWriter::new();
    expected.write_bit(false);
    expected.write_bit(false);
    expected.write_int_packed64(component.0);
    expected.write_bit(true);
    expected.write_int_packed(0);
    expected.write_bit(false);
    expected.write_bit(false);
    expected.write_int_packed64(component.0);
    expected.write_bit(false); // not stably named
    expected.write_bit(false); // not a delete
    expected.write_int_packed64(class.0);
    expected.write_bit(false); // the actor is not the outer
    expected.write_int_packed64(actor.0);
    expected.write_int_packed(0);
    assert_eq!(bits_of(&w), bits_of(&expected));
    // The references went to the context, so the class can be exported.
    assert_eq!(ctx.references(), &[component, class, actor]);

    let (bytes, n) = reader(&w);
    let mut r = BitReader::new(&bytes, n);
    let first = read_content_block_header(&mut r, true, &mut NoObjects).unwrap();
    assert_eq!(first.object, ContentObject::StablyNamed(component));
    let second = read_content_block_header(&mut r, true, &mut NoObjects).unwrap();
    assert_eq!(second.object, created);
    assert_eq!(r.remaining(), 0);
    // Every cut is an error: of the first header, or of the second.
    for cut in 0..n {
        let mut r = BitReader::new(&bytes, cut);
        let both = read_content_block_header(&mut r, true, &mut NoObjects)
            .and_then(|_| read_content_block_header(&mut r, true, &mut NoObjects));
        assert!(both.is_err(), "cut {cut}");
    }
    // A payload size beyond the bunch is an error.
    let mut lying = BitWriter::new();
    lying.write_bit(true);
    lying.write_bit(true);
    lying.write_int_packed(500);
    let (b, n) = reader(&lying);
    assert!(read_content_block_header(&mut BitReader::new(&b, n), true, &mut NoObjects).is_err());
    // The server refuses an unknown object in a header.
    let mut ctx = PackageMapContext::new(&cache);
    assert!(
        write_content_block_payload(
            &ContentObject::StablyNamed(NetGuid(999)),
            false,
            &empty,
            &mut ctx,
            &mut BitWriter::new(),
        )
        .is_err()
    );
}

#[test]
fn new_actor_and_spawn_info_have_the_engine_form() {
    let mut cache = NetGuidCache::new();
    let level = cache
        .assign_static(
            &ObjectPath::package("/Game/Maps/Dorion/L_Dorion", Load::NoLoad)
                .child(
                    "L_Dorion",
                    Load::NoLoad,
                    NetworkChecksum::NoReplicatedProperties,
                )
                .child(
                    "PersistentLevel",
                    Load::NoLoad,
                    NetworkChecksum::NoReplicatedProperties,
                ),
        )
        .unwrap();
    let archetype = cache
        .assign_static(
            &ObjectPath::package(
                "/Game/MMO/Blueprints/ModularPlayerCharacter",
                Load::Loadable,
            )
            .child(
                "Default__ModularPlayerCharacter_C",
                Load::Loadable,
                NetworkChecksum::Class(&udp::MODULAR_PLAYER_CHARACTER_C),
            ),
        )
        .unwrap();
    let pawn = cache.assign_dynamic().unwrap();
    let spawn = SpawnInfo::from_transform(
        archetype,
        level,
        [-105_770.0, -4332.0, -186.0],
        [0.0, 167.34, 0.0],
        [1.0, 1.0, 1.0],
        [0.0, 0.0, 0.0],
    );
    assert!(matches!(spawn.location, Some(SpawnVector::Quantized(_))));
    assert!(matches!(spawn.rotation, Some(SpawnRotation::Quantized(_))));
    assert_eq!(spawn.scale, None);
    assert_eq!(spawn.velocity, None);
    let actor = NewActor {
        actor: pawn,
        spawn: Some(spawn),
    };
    let mut ctx = PackageMapContext::new(&cache);
    let mut w = BitWriter::new();
    write_new_actor(&actor, &mut ctx, &mut w).unwrap();
    assert_eq!(ctx.references(), &[pawn, archetype, level]);
    let mut expected = BitWriter::new();
    expected.write_int_packed64(pawn.0);
    expected.write_int_packed64(archetype.0);
    expected.write_int_packed64(level.0);
    expected.write_bit(true);
    expected.write_bit(true);
    use ro_protocol::bits::BitCodec;
    ro_protocol::ue::VectorNetQuantize10::from_vector([-105_770.0, -4332.0, -186.0])
        .write(&mut expected, "t")
        .unwrap();
    expected.write_bit(true);
    Rotator::from_degrees(0.0, 167.34, 0.0)
        .write(&mut expected, "t")
        .unwrap();
    expected.write_bit(false);
    expected.write_bit(false);
    assert_eq!(bits_of(&w), bits_of(&expected));
    let (bytes, n) = reader(&w);
    let mut r = BitReader::new(&bytes, n);
    assert_eq!(read_new_actor(&mut r, true, &mut NoObjects).unwrap(), actor);
    assert_eq!(r.remaining(), 0);
    for cut in 0..n {
        let mut r = BitReader::new(&bytes, cut);
        assert!(
            read_new_actor(&mut r, true, &mut NoObjects).is_err(),
            "cut {cut}"
        );
    }

    // A static actor is its reference only; a mismatch of kind and spawn info is refused.
    let npc = cache
        .assign_static(
            &ObjectPath::package("/Game/Maps/Dorion/L_Dorion", Load::NoLoad)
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
                .child(
                    "AgathaQuest",
                    Load::NoLoad,
                    NetworkChecksum::Class(&udp::NPC_C),
                ),
        )
        .unwrap();
    let mut ctx = PackageMapContext::new(&cache);
    let mut w = BitWriter::new();
    let static_actor = NewActor {
        actor: npc,
        spawn: None,
    };
    write_new_actor(&static_actor, &mut ctx, &mut w).unwrap();
    assert_eq!(w.num_bits(), 8);
    assert!(
        write_new_actor(
            &NewActor {
                actor: pawn,
                spawn: None
            },
            &mut ctx,
            &mut BitWriter::new()
        )
        .is_err()
    );

    // OnSerializeNewActor of a PlayerController: 72 bits.
    let mut pc = BitWriter::new();
    PlayerControllerInit::default().write(&mut pc);
    assert_eq!(bits_of(&pc), vec![false; 72]);
    let (b, n) = reader(&pc);
    assert_eq!(
        PlayerControllerInit::read(&mut BitReader::new(&b, n)).unwrap(),
        PlayerControllerInit::default()
    );
}

/// G-Q-40: a writer that fails after it recorded references takes them back (`or_rollback`), so
/// a failed write leaves no export behind and writes no bits.
#[test]
fn a_new_actor_whose_level_is_unknown_takes_back_its_references() {
    let mut cache = NetGuidCache::new();
    let archetype = cache
        .assign_static(
            &ObjectPath::package(
                "/Game/MMO/Blueprints/ModularPlayerCharacter",
                Load::Loadable,
            )
            .child(
                "Default__ModularPlayerCharacter_C",
                Load::Loadable,
                NetworkChecksum::Class(&udp::MODULAR_PLAYER_CHARACTER_C),
            ),
        )
        .unwrap();
    let level = cache
        .assign_static(
            &ObjectPath::package("/Game/Maps/Dorion/L_Dorion", Load::NoLoad).child(
                "L_Dorion",
                Load::NoLoad,
                NetworkChecksum::NoReplicatedProperties,
            ),
        )
        .unwrap();
    let pawn = cache.assign_dynamic().unwrap();
    // A NetGUID the cache never assigned: the third reference of the write.
    let unknown = NetGuid(level.0 + 1000);
    assert!(cache.lookup(unknown).is_none());
    let actor = |level| NewActor {
        actor: pawn,
        spawn: Some(SpawnInfo::from_transform(
            archetype,
            level,
            [0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0],
            [0.0, 0.0, 0.0],
        )),
    };
    let mut ctx = PackageMapContext::new(&cache);
    // Vacuum guard: the same write with a known level records its three references.
    write_new_actor(&actor(level), &mut ctx, &mut BitWriter::new()).unwrap();
    assert_eq!(ctx.references(), &[pawn, archetype, level]);

    let mut ctx = PackageMapContext::new(&cache);
    let mut w = BitWriter::new();
    assert_eq!(
        write_new_actor(&actor(unknown), &mut ctx, &mut w),
        Err(EncodeError::Inconsistent {
            field: "SerializeNewActor.Level"
        })
    );
    assert_eq!(w.num_bits(), 0);
    assert!(ctx.references().is_empty(), "{:?}", ctx.references());
    assert!(ctx.occurrences().is_empty(), "{:?}", ctx.occurrences());
}

#[test]
fn rpc_fields_have_the_engine_form() {
    let mut cache = NetGuidCache::new();
    let hud = cache
        .assign_static(
            &ObjectPath::package("/Game/MMO/Blueprints/MMOHud", Load::Loadable).child(
                "MMOHud_C",
                Load::Loadable,
                NetworkChecksum::Class(&udp::MMO_HUD_C),
            ),
        )
        .unwrap();
    // ClientCapBandwidth(100000): WriteIntWrapped(20, 194), IntPacked(33), send bit, int32.
    let mut ctx = PackageMapContext::new(&cache);
    let mut w = BitWriter::new();
    write_rpc(
        &ClientCapBandwidthParams { cap: Some(100_000) },
        &udp::MMO_PLAYER_CONTROLLER_C,
        &mut ctx,
        &mut w,
    )
    .unwrap();
    let mut expected = BitWriter::new();
    expected.write_int_wrapped(20, 194);
    expected.write_int_packed(33);
    expected.write_bit(true);
    expected.write_u32_le(100_000);
    assert_eq!(bits_of(&w), bits_of(&expected));
    assert_eq!(ClientCapBandwidthParams::INFO.name, "ClientCapBandwidth");

    // A zero parameter is not sent, even when it is `Some`.
    let mut zero = BitWriter::new();
    ClientCapBandwidthParams { cap: Some(0) }
        .write_params(&mut zero, &mut ctx)
        .unwrap();
    assert_eq!(bits_of(&zero), vec![false]);

    // A struct parameter is always sent; an unset one is an error.
    let mut rot = BitWriter::new();
    ClientSetRotationParams {
        new_rotation: Some(Rotator::default()),
        b_reset_camera: true,
    }
    .write_params(&mut rot, &mut ctx)
    .unwrap();
    assert_eq!(bits_of(&rot), vec![true, false, false, false, true]);
    assert_eq!(
        ClientSetRotationParams {
            new_rotation: None,
            b_reset_camera: true
        }
        .write_params(&mut BitWriter::new(), &mut ctx),
        Err(EncodeError::Unset {
            field: "ClientSetRotation.NewRotation"
        })
    );

    // An object parameter is passed to the context: the HUD class becomes an export of the bunch.
    let mut block = BitWriter::new();
    write_rpc_block(
        &ClientSetHudParams {
            new_hud_class: Some(ObjectRef::new(hud.0)),
        },
        &ContentObject::Actor,
        &udp::MMO_PLAYER_CONTROLLER_C,
        &mut ctx,
        &mut block,
    )
    .unwrap();
    assert_eq!(ctx.references(), &[hud]);
    // An unknown pawn is refused and nothing is written.
    let mut refused = BitWriter::new();
    assert!(
        write_rpc(
            &ClientRestartParams {
                new_pawn: Some(ObjectRef::new(10))
            },
            &udp::MMO_PLAYER_CONTROLLER_C,
            &mut ctx,
            &mut refused
        )
        .is_err()
    );
    assert_eq!(refused.num_bits(), 0);

    // The field header reads back; an index beyond the net cache is an error.
    let (bytes, n) = reader(&block);
    let mut r = BitReader::new(&bytes, n);
    let header = read_content_block_header(&mut r, true, &mut NoObjects).unwrap();
    assert!(!header.has_rep_layout);
    let field = read_field_header(&mut r, &udp::MMO_PLAYER_CONTROLLER_C).unwrap();
    assert_eq!(field.index, 49);
    let params = ClientSetHudParams::read_params(&mut r, &mut NoObjects).unwrap();
    assert_eq!(params.new_hud_class, Some(ObjectRef::new(hud.0)));
    assert_eq!(r.remaining(), 0);
    // The bound is the build's net cache size plus one (193 + 1 in 2026-12-04, 199 + 1 since 2026-12-17); the
    // index equal to the size names no field.
    let size = u32::from(udp::MMO_PLAYER_CONTROLLER_C.net_field_count.unwrap());
    let mut bad = BitWriter::new();
    bad.write_int_wrapped(size, size + 1);
    bad.write_int_packed(0);
    let (b, n) = reader(&bad);
    assert!(read_field_header(&mut BitReader::new(&b, n), &udp::MMO_PLAYER_CONTROLLER_C).is_err());
    let mut long = BitWriter::new();
    long.write_int_wrapped(20, size + 1);
    long.write_int_packed(64);
    let (b, n) = reader(&long);
    assert!(read_field_header(&mut BitReader::new(&b, n), &udp::MMO_PLAYER_CONTROLLER_C).is_err());

    // A PlayerState RPC uses the PlayerState's net cache (65 + 1).
    let mut zone = BitWriter::new();
    write_rpc(
        &SetZoneNameParams {
            zone_name: Some(FString::new("Dorion 1")),
            zone_number: Some(7000),
            is_event_zone: false,
        },
        &udp::MMO_PLAYER_STATE_C,
        &mut ctx,
        &mut zone,
    )
    .unwrap();
    let (b, n) = reader(&zone);
    let mut r = BitReader::new(&b, n);
    let header = read_field_header(&mut r, &udp::MMO_PLAYER_STATE_C).unwrap();
    assert_eq!(header.index, 62);
    assert_eq!(header.payload_bits, r.remaining());

    // The field index and its bound belong to the target object's class: an RPC of another class
    // is refused (`NetDriver.cpp:3138-3145` takes the target's class net cache).
    let mut wrong = BitWriter::new();
    assert_eq!(
        write_rpc(
            &ClientCapBandwidthParams { cap: Some(1) },
            &udp::MMO_PLAYER_STATE_C,
            &mut ctx,
            &mut wrong,
        ),
        Err(EncodeError::Inconsistent {
            field: "ClientCapBandwidth"
        })
    );
    assert_eq!(wrong.num_bits(), 0);
    let before = ctx.references().len();
    assert!(
        write_rpc_block(
            &ClientSetHudParams {
                new_hud_class: Some(ObjectRef::new(hud.0)),
            },
            &ContentObject::Actor,
            &udp::NPC_C,
            &mut ctx,
            &mut wrong,
        )
        .is_err()
    );
    assert_eq!(wrong.num_bits(), 0);
    assert_eq!(ctx.references().len(), before);
}
