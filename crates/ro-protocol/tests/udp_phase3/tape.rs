//! The replicated Phase 3 classes on the tape: the spawned NPC, the loot box, the NPC layout and the
//! loot container's bits.

use super::*;

/// A `RepContext` that takes every reference.
struct AnyRefs;

impl RepContext for AnyRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// A tape of `value` with the fields in `mask`, read back with `T`'s codec: what came back.
fn tape_round_trip<T: ReplicatedClass + std::fmt::Debug>(
    value: &T,
    mask: &FieldMask,
) -> ro_protocol::rep::FieldUpdates<T> {
    let mut w = BitWriter::new();
    value.write_props(&mut w, mask, &mut AnyRefs).unwrap();
    let n = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, n);
    let back = T::read_props(&mut r, &mut AnyRefs).unwrap();
    assert_eq!(r.remaining(), 0);
    back
}

#[test]
fn a_spawned_npc_opens_with_its_initial_state_and_updates_its_hp() {
    // The fields every captured monster open carries (ro-pcap walk-zone, the official session
    // 2026-12-12): roles, owner, controller, instigator, replication id, HP, maximum HP, the NPC
    // table id, movement mode and the movement component flag.
    let mut npc = BpNpcBaseCRep::default();
    npc.b_hidden.set(false);
    npc.remote_role.set(ENetRole::RoleSimulatedProxy);
    npc.role.set(ENetRole::RoleAuthority);
    npc.owner.set(ObjectRef::new(12));
    npc.controller.set(ObjectRef::new(12));
    npc.instigator.set(ObjectRef::new(11));
    npc.b_proxy_is_character_movement_active.set(true);
    npc.replicated_movement_mode.set(1);
    npc.i_rep.set(9_000_001);
    npc.hp.set(16_480);
    npc.max_hp.set(16_480);
    npc.spawn_s_sid.set(70_002);
    let names = [
        "bHidden",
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
    let initial = FieldMask::of_names(BpNpcBaseCRep::CLASS, &names).unwrap();
    let back = tape_round_trip(&npc, &initial);
    assert_eq!(back.received, initial);
    assert_eq!(back.values.hp.value(), Some(&16_480));
    assert_eq!(back.values.spawn_s_sid.value(), Some(&70_002));
    assert_eq!(back.values.controller.value().unwrap().net_guid, 12);

    // A hit: only the HP is dirty and travels.
    npc.clear_dirty();
    npc.hp.set(15_000);
    let update = npc.dirty_mask();
    assert_eq!(
        update,
        FieldMask::of_names(BpNpcBaseCRep::CLASS, &["hp"]).unwrap()
    );
    let back = tape_round_trip(&npc, &update);
    assert_eq!(back.values.hp.value(), Some(&15_000));
    assert_eq!(back.values.max_hp.value(), None);
}

#[test]
fn a_loot_box_opens_with_its_owner_and_updates_its_roles() {
    let mut drop_box = DropBoxCRep::default();
    drop_box.remote_role.set(ENetRole::RoleSimulatedProxy);
    drop_box.role.set(ENetRole::RoleAuthority);
    drop_box.instigator.set(ObjectRef::new(68_276));
    drop_box.owner_id.set(FString::new("Placeholder"));
    drop_box.owner_party.set(-1);
    let initial = FieldMask::of_names(
        DropBoxCRep::CLASS,
        &["RemoteRole", "Role", "Instigator", "OwnerID", "OwnerParty"],
    )
    .unwrap();
    let back = tape_round_trip(&drop_box, &initial);
    assert_eq!(back.received, initial);
    assert_eq!(
        back.values.owner_id.value().unwrap().to_text().unwrap(),
        "Placeholder"
    );
    assert_eq!(back.values.owner_party.value(), Some(&-1));
    // BoxType is never sent by the official server (its default 0): no writer selects it.
    assert_eq!(back.values.box_type.value(), None);

    // A property update (values constructed): the box passes to a party; only that field travels.
    drop_box.clear_dirty();
    drop_box.owner_party.set(305);
    let update = drop_box.dirty_mask();
    assert_eq!(
        update,
        FieldMask::of_names(DropBoxCRep::CLASS, &["OwnerParty"]).unwrap()
    );
    let back = tape_round_trip(&drop_box, &update);
    assert_eq!(back.values.owner_party.value(), Some(&305));
    assert_eq!(back.values.owner_id.value(), None);
}

#[test]
fn the_spawned_npc_class_is_npc_cs_layout_with_its_own_relevancy() {
    // The RepLayout of NPC_C begins with that of BP_NPC_Base_C; its six own properties came with
    // client build 2026-12-17 (`ro-codegen::build_layers`).
    let (base, npc) = (BpNpcBaseCRep::CLASS, NpcCRep::CLASS);
    assert_eq!(base.checksum, Some(0x3d06_ca97));
    assert!(base.net_field_count <= npc.net_field_count);
    assert_eq!(*base.fields, npc.fields[..base.fields.len()]);
    assert_eq!(npc.fields.len(), base.fields.len() + 6);
    assert_eq!(
        base.path,
        "/Game/MMO/AI/AIBehaviorToolkit/Blueprints/BP_NPC_Base.BP_NPC_Base_C"
    );
    // The loot box: the 15 AActor commands and its three properties, 16 to 18.
    let drop_box = DropBoxCRep::CLASS;
    assert_eq!(drop_box.checksum, Some(0xd9ac_b8d3));
    assert_eq!(drop_box.net_field_count, Some(13));
    let own: Vec<(&str, Option<u16>)> = drop_box.fields[15..]
        .iter()
        .map(|f| (f.name, f.handle))
        .collect();
    assert_eq!(
        own,
        [
            ("BoxType", Some(16)),
            ("OwnerID", Some(17)),
            ("OwnerParty", Some(18))
        ]
    );
    // R3-05: 80 m, 5 Hz (at least 2), priority 3, not loaded on the client.
    assert_eq!(
        (facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_CULL_DISTANCE_SQ as f64).sqrt(),
        8000.0
    );
    assert_eq!(facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_UPDATE_FREQUENCY, 5.0);
    assert_eq!(
        facts::UDP_RELEVANCY_BP_NPC_BASE_C_MIN_NET_UPDATE_FREQUENCY,
        2.0
    );
    assert_eq!(facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_PRIORITY, 3.0);
    const { assert!(!facts::UDP_RELEVANCY_BP_NPC_BASE_C_NET_LOAD_ON_CLIENT) };
}

#[test]
fn open_loot_container_has_784_bits_for_one_entry_and_reads_a_sent_title_as_a_source_text() {
    use modular_player_character_c::OpenLootContainerParams;
    // The captured shape (official session 2026-12-12): 196 bits empty, 784 with one entry.
    let (bytes, n) = write(&open_loot_spec(false));
    assert_eq!(n, 784);
    let open = OpenLootContainerParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    assert!(open.name.is_none() && !open.is_special);
    let items = open.items_array.unwrap();
    assert_eq!(
        (items[0].item_num, items[0].amount, items[0].slot_number),
        (900_000_000, 1265, -1)
    );
    // P9-278: the title is the one FText form of the catalog, a source text. The server sends none (every
    // captured box has the empty one, whose send bit is 0): 196 bits for an empty box.
    let box_of = |name| OpenLootContainerParams {
        name,
        items_array: Some(Vec::new()),
        location: Some(ro_protocol::ue::Vector {
            x: 0.0,
            y: 0.0,
            z: 0.0,
        }),
        is_special: false,
    };
    let mut w = BitWriter::new();
    ro_protocol::rep::Rpc::write_params(&box_of(None), &mut w, &mut AnyRefs).unwrap();
    assert_eq!(w.num_bits(), 196);
    // A sent title comes back as it was written.
    let titled = box_of(Some(ro_protocol::ue::SourceText::literal(
        "BoxTitle", "Chest",
    )));
    let mut w = BitWriter::new();
    ro_protocol::rep::Rpc::write_params(&titled, &mut w, &mut AnyRefs).unwrap();
    let n = w.num_bits();
    let bytes = w.finish(false);
    let read = OpenLootContainerParams::decode(&mut BitReader::new(&bytes, n)).unwrap();
    assert_eq!(read.name, titled.name);
}
