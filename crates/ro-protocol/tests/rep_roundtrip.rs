//! Property tapes of the generated replicated classes (`ro_protocol::udp::<Class>Rep`, Task 14):
//! round trips, the bits against tapes written by hand and malformed input. The open tapes the prototype
//! decoded from the captures of client build 2026-12-04 round-trip with that build's layouts, in
//! `rep_roundtrip_2026_12_04` (P9-538).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "tests"
)]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::{ENetRole, ERuinFlagType, ERuinLimitedSlotType, ERuinType};
use ro_protocol::rep::{FieldMask, FieldUpdates, Rep, RepContext, Replicated, ReplicatedClass};
use ro_protocol::structs::{
    ChannelSpesificRulesData, ItemRuinSlot, PazarPreview, RuinSlotDetails, ZoneNetworkChannel,
};
use ro_protocol::udp::{MerchantProxyLiteCRep, ModularPlayerCharacterCRep, SocialGameStateCRep};
use ro_protocol::ue::{
    ObjectRef, PackedVector, RepMovement, RootMotionSourceGroup, RotatorBytes, VectorNetQuantize10,
    VectorQuantization,
};
use ro_protocol::{DecodeError, EncodeError, FString};

/// Records the object references the codecs pass to the package map.
#[derive(Debug, Default)]
struct Ctx {
    written: Vec<u64>,
    read: Vec<u64>,
}

impl RepContext for Ctx {
    fn object_written(
        &mut self,
        object: &ObjectRef,
        _field: &'static str,
    ) -> Result<(), EncodeError> {
        self.written.push(object.net_guid);
        Ok(())
    }
    fn object_read(&mut self, object: &ObjectRef, _field: &'static str) -> Result<(), DecodeError> {
        self.read.push(object.net_guid);
        Ok(())
    }
}

fn write<T: Replicated>(value: &T, mask: &FieldMask) -> (Vec<u8>, usize) {
    let mut w = BitWriter::new();
    value
        .write_props(&mut w, mask, &mut Ctx::default())
        .unwrap();
    let bits = w.num_bits();
    (w.finish(false), bits)
}

fn read<T: ReplicatedClass>(bytes: &[u8], bits: usize) -> FieldUpdates<T> {
    let mut r = BitReader::new(bytes, bits);
    let out = T::read_props(&mut r, &mut Ctx::default()).unwrap();
    assert_eq!(r.position(), bits, "the reader must consume the whole tape");
    out
}

fn mask<T: ReplicatedClass>(names: &[&str]) -> FieldMask {
    FieldMask::of_names(T::CLASS, names).unwrap()
}

/// The own pawn's open values of the capture (prototype docs/pc-rpc-sequence.md, frame 1484 ch=43).
fn own_pawn() -> ModularPlayerCharacterCRep {
    let mut pawn = ModularPlayerCharacterCRep::default();
    pawn.remote_role.set(ENetRole::RoleAutonomousProxy);
    pawn.role.set(ENetRole::RoleAuthority);
    pawn.max_hp.set(816);
    pawn
}

#[test]
fn pawn_open_props_roundtrip() {
    let pawn = own_pawn();
    let m = mask::<ModularPlayerCharacterCRep>(&["RemoteRole", "Role", "MaxHp"]);
    assert_eq!(pawn.dirty_mask(), m);
    let (bytes, bits) = write(&pawn, &m);

    // bDoChecksum 0; handle 5, RemoteRole in 3 bits; handle 14, Role in 3 bits; handle 64, MaxHp as
    // i32; handle 0.
    let mut hand = BitWriter::new();
    hand.write_bit(false);
    hand.write_int_packed(5);
    hand.write_bits(2, 3);
    hand.write_int_packed(14);
    hand.write_bits(3, 3);
    hand.write_int_packed(64);
    hand.write_u32_le(816);
    hand.write_int_packed(0);
    assert_eq!(bits, hand.num_bits());
    assert_eq!(bits, 71);
    assert_eq!(bytes, hand.finish(false));

    let back = read::<ModularPlayerCharacterCRep>(&bytes, bits);
    assert_eq!(back.received, m);
    assert_eq!(
        back.values.remote_role.value(),
        Some(&ENetRole::RoleAutonomousProxy)
    );
    assert_eq!(back.values.role.value(), Some(&ENetRole::RoleAuthority));
    assert_eq!(back.values.max_hp.value(), Some(&816));
    assert_eq!(back.values.hp.value(), None);
    assert!(!back.values.max_hp.is_dirty());
}

#[test]
fn handle_order_is_root_first() {
    // The mask names the fields in reverse order; the tape is in ascending handle order.
    let mut pawn = own_pawn();
    pawn.hp.set(700);
    pawn.owner.set(ObjectRef::new(18));
    let m = mask::<ModularPlayerCharacterCRep>(&["MaxHp", "hp", "Role", "Owner", "RemoteRole"]);
    let (bytes, bits) = write(&pawn, &m);
    let mut r = BitReader::new(&bytes, bits);
    assert!(!r.read_bit().unwrap());
    let mut handles = Vec::new();
    let widths = [(5, 3), (13, 0), (14, 3), (63, 32), (64, 32)];
    for (handle, width) in widths {
        handles.push(r.read_int_packed().unwrap());
        if width == 0 {
            assert_eq!(r.read_int_packed64().unwrap(), 18);
        } else {
            r.read_bits(width).unwrap();
        }
        assert_eq!(*handles.last().unwrap(), handle);
    }
    assert_eq!(r.read_int_packed().unwrap(), 0);
    assert_eq!(r.position(), bits);

    // A tape whose handles go down is refused.
    let mut w = BitWriter::new();
    w.write_bit(false);
    w.write_int_packed(14);
    w.write_bits(3, 3);
    w.write_int_packed(5);
    w.write_bits(2, 3);
    w.write_int_packed(0);
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let err = ModularPlayerCharacterCRep::read_props(&mut r, &mut Ctx::default()).unwrap_err();
    assert!(
        matches!(err, DecodeError::InvalidHandle { handle: 5, .. }),
        "{err:?}"
    );
}

#[test]
fn truncated_property_stream_is_an_error() {
    let mut pawn = own_pawn();
    pawn.owner.set(ObjectRef::new(141_894));
    let m = mask::<ModularPlayerCharacterCRep>(&["RemoteRole", "Owner", "Role", "MaxHp"]);
    let (bytes, bits) = write(&pawn, &m);
    assert!(bits > 0);
    for cut in 0..bits {
        let mut r = BitReader::new(&bytes, cut);
        let result = ModularPlayerCharacterCRep::read_props(&mut r, &mut Ctx::default());
        assert!(
            result.is_err(),
            "a tape cut at bit {cut} of {bits} was accepted"
        );
    }
}

#[test]
fn malformed_tapes_are_errors() {
    let tape = |build: &dyn Fn(&mut BitWriter)| {
        let mut w = BitWriter::new();
        build(&mut w);
        let bits = w.num_bits();
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, bits);
        ModularPlayerCharacterCRep::read_props(&mut r, &mut Ctx::default()).unwrap_err()
    };
    // A handle the class does not have.
    let err = tape(&|w| {
        w.write_bit(false);
        w.write_int_packed(5000);
    });
    assert!(
        matches!(err, DecodeError::InvalidHandle { handle: 5000, .. }),
        "{err:?}"
    );
    // Property checksums.
    let err = tape(&|w| w.write_bit(true));
    assert!(matches!(err, DecodeError::Unsupported { .. }), "{err:?}");
    // An enum value outside ENetRole.
    let err = tape(&|w| {
        w.write_bit(false);
        w.write_int_packed(5);
        w.write_bits(7, 3);
        w.write_int_packed(0);
    });
    assert!(
        matches!(err, DecodeError::InvalidEnum { value: 7, .. }),
        "{err:?}"
    );
}

#[test]
fn writing_selects_set_fields_and_writes_nothing_on_error() {
    let pawn = own_pawn();
    // An empty selection writes no tape at all (RepLayout.cpp:2988-2996).
    let (bytes, bits) = write(&pawn, &FieldMask::empty());
    assert_eq!((bytes.len(), bits), (0, 0));
    // A field that was never set.
    let mut w = BitWriter::new();
    let m = mask::<ModularPlayerCharacterCRep>(&["RemoteRole", "hp"]);
    let err = pawn
        .write_props(&mut w, &m, &mut Ctx::default())
        .unwrap_err();
    assert!(matches!(err, EncodeError::Unset { .. }), "{err:?}");
    assert_eq!(w.num_bits(), 0);
    // An index that is not a field of the class.
    let mut outside = FieldMask::empty();
    assert!(outside.insert(ModularPlayerCharacterCRep::CLASS.fields.len()));
    let err = pawn
        .write_props(&mut w, &outside, &mut Ctx::default())
        .unwrap_err();
    assert!(matches!(err, EncodeError::OutOfRange { .. }), "{err:?}");
    assert_eq!(w.num_bits(), 0);
}

#[test]
fn set_marks_only_changes_dirty() {
    let mut pawn = own_pawn();
    assert_eq!(pawn.dirty_mask().len(), 3);
    pawn.clear_dirty();
    assert!(pawn.dirty_mask().is_empty());
    pawn.max_hp.set(816);
    assert!(
        pawn.dirty_mask().is_empty(),
        "the same value is not a change"
    );
    pawn.max_hp.set(900);
    assert_eq!(
        pawn.dirty_mask(),
        mask::<ModularPlayerCharacterCRep>(&["MaxHp"])
    );
    assert_eq!(
        ModularPlayerCharacterCRep::MAX_HP_INDEX,
        ModularPlayerCharacterCRep::CLASS
            .field_index("MaxHp")
            .unwrap()
    );
    let mut unset: Rep<i32> = Rep::unset();
    unset.mark_dirty();
    assert!(!unset.is_dirty());
}

#[test]
fn object_references_go_through_the_context() {
    let mut pawn = own_pawn();
    pawn.owner.set(ObjectRef::new(18));
    pawn.instigator.set(ObjectRef::new(0));
    let m = mask::<ModularPlayerCharacterCRep>(&["Owner", "Instigator"]);
    let mut ctx = Ctx::default();
    let mut w = BitWriter::new();
    pawn.write_props(&mut w, &m, &mut ctx).unwrap();
    assert_eq!(ctx.written, [18, 0]);
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let mut ctx = Ctx::default();
    let back = ModularPlayerCharacterCRep::read_props(&mut r, &mut ctx).unwrap();
    assert_eq!(ctx.read, [18, 0]);
    assert_eq!(back.values.owner.value(), Some(&ObjectRef::new(18)));
}

fn ruin_slot(empty: bool) -> RuinSlotDetails {
    RuinSlotDetails {
        is_slot_empty: empty,
        is_slot_open: !empty,
        slot_type: ERuinType::Unlock,
        slot_value: 7,
        limited_slot: ERuinLimitedSlotType::LeftEarring,
        ruin_flag: ERuinFlagType::Expirated,
        ruin_expiration_time: 12_915,
    }
}

fn preview(item_id: i32) -> PazarPreview {
    PazarPreview {
        item_id,
        duration: 1,
        ruin: ItemRuinSlot {
            slot1: ruin_slot(true),
            slot2: ruin_slot(false),
            slot3: ruin_slot(true),
            slot4: ruin_slot(true),
        },
        gold: 2_500,
    }
}

#[test]
fn struct_arrays_carry_one_handle_per_flattened_member() {
    let mut merchant = MerchantProxyLiteCRep::default();
    merchant
        .pazar_preview_item
        .set(vec![preview(650_014_175), preview(146_130_048)]);
    let m = mask::<MerchantProxyLiteCRep>(&["PazarPreviewItem"]);
    let (bytes, bits) = write(&merchant, &m);

    // Handle 19, u16 count 2, element handles 1..=62 (31 per element), handle 0, tape end.
    let mut r = BitReader::new(&bytes, bits);
    assert!(!r.read_bit().unwrap());
    assert_eq!(r.read_int_packed().unwrap(), 19);
    assert_eq!(r.read_u16_le().unwrap(), 2);
    assert_eq!(r.read_int_packed().unwrap(), 1);
    assert_eq!(r.read_u32_le().unwrap(), 650_014_175);
    assert_eq!(r.read_int_packed().unwrap(), 2);
    assert_eq!(r.read_u32_le().unwrap(), 1);
    assert_eq!(r.read_int_packed().unwrap(), 3);
    assert!(r.read_bit().unwrap(), "Ruin.Slot1.isSlotEmpty");

    let back = read::<MerchantProxyLiteCRep>(&bytes, bits);
    assert_eq!(
        back.values.pazar_preview_item.value(),
        merchant.pazar_preview_item.value()
    );

    // Every element handle costs 8 bits here: 2 × 31 handles plus the array and tape framing.
    let element_bits = 32 + 32 + 4 * (1 + 1 + 6 + 32 + 3 + 2 + 32) + 32;
    assert_eq!(bits, 1 + 8 + 16 + 2 * (31 * 8 + element_bits) + 8 + 8);
}

#[test]
fn a_partial_array_element_is_refused() {
    let tape = |after_item_id: u32, padding: usize| {
        // Handle 19, one element, ItemId (element handle 1), then `after_item_id`.
        let mut w = BitWriter::new();
        w.write_bit(false);
        w.write_int_packed(19);
        w.write_u16_le(1);
        w.write_int_packed(1);
        w.write_u32_le(5);
        w.write_int_packed(after_item_id);
        for _ in 0..padding {
            w.write_bit(false);
        }
        let bits = w.num_bits();
        let bytes = w.finish(false);
        let mut r = BitReader::new(&bytes, bits);
        MerchantProxyLiteCRep::read_props(&mut r, &mut Ctx::default()).unwrap_err()
    };
    // Duration (element handle 2) is skipped: the element is not complete.
    let err = tape(3, 1024);
    assert!(
        matches!(err, DecodeError::InvalidHandle { handle: 3, .. }),
        "{err:?}"
    );
    // The array ends after ItemId; the count check refuses it before reading the element.
    let err = tape(0, 8);
    assert!(matches!(err, DecodeError::Truncated { .. }), "{err:?}");
}

#[test]
fn scalar_and_string_arrays_roundtrip() {
    let mut state = SocialGameStateCRep::default();
    state.game_ah_tax.set(vec![3.0; 10]);
    state.zone_channel_info.set(vec![ZoneNetworkChannel {
        m_n_zone_number: 7001,
        zone_name: FString::new("Dorion 2"),
        zone_spesific_parameters: ChannelSpesificRulesData {
            channel_id: 1,
            is_row_enable: true,
            is_crafting_disabled: false,
            is_fishing_disabled: false,
            is_all_drop_disabled: false,
            is_item_drop_disabled: false,
            is_gold_drop_disabled: false,
        },
    }]);
    let m = mask::<SocialGameStateCRep>(&["GameAHTax", "zoneChannelInfo"]);
    let (bytes, bits) = write(&state, &m);
    let mut r = BitReader::new(&bytes, bits);
    assert!(!r.read_bit().unwrap());
    assert_eq!(r.read_int_packed().unwrap(), 25);
    assert_eq!(r.read_u16_le().unwrap(), 10);
    for element in 1..=10 {
        assert_eq!(r.read_int_packed().unwrap(), element);
        assert_eq!(f32::from_bits(r.read_u32_le().unwrap()), 3.0);
    }
    assert_eq!(r.read_int_packed().unwrap(), 0);
    assert_eq!(r.read_int_packed().unwrap(), 73);
    let back = read::<SocialGameStateCRep>(&bytes, bits);
    assert_eq!(back.received, m);
    assert_eq!(back.values.game_ah_tax, Rep::received(vec![3.0; 10]));
    assert_eq!(
        back.values.zone_channel_info.value(),
        state.zone_channel_info.value()
    );
}

fn movement() -> RepMovement {
    let location = PackedVector::from_vector(
        [-105_770.0, -4_332.0, -186.3],
        VectorQuantization::RoundTwoDecimals.scale(),
    );
    RepMovement {
        simulated_physic_sleep: false,
        location,
        rotation: RotatorBytes::from_degrees(0.0, 167.34, 0.0),
        linear_velocity: PackedVector::from_vector([0.0; 3], 1),
        angular_velocity: None,
        server_frame: None,
        server_physics_handle: None,
        acceleration: None,
    }
}

#[test]
fn rep_movement_and_root_motion_roundtrip() {
    let mut npc = ModularPlayerCharacterCRep::default();
    npc.replicated_movement.set(movement());
    let group = RootMotionSourceGroup {
        has_additive_sources: false,
        has_override_sources: true,
        has_override_sources_with_ignore_z_accumulate: false,
        last_pre_additive_velocity: VectorNetQuantize10::from_vector([1.5, 0.0, -2.0]),
        is_additive_velocity_applied: true,
        last_accumulated_settings_flags: 2,
    };
    npc.rep_root_motion_authoritative_root_motion.set(group);
    let m = mask::<ModularPlayerCharacterCRep>(&[
        "ReplicatedMovement",
        "RepRootMotion.AuthoritativeRootMotion",
    ]);
    let (bytes, bits) = write(&npc, &m);
    let back = read::<ModularPlayerCharacterCRep>(&bytes, bits);
    assert_eq!(back.values.replicated_movement.value(), Some(&movement()));
    assert_eq!(
        back.values
            .rep_root_motion_authoritative_root_motion
            .value(),
        Some(&group)
    );

    // FRepMovement: 4 flag bits, location, ByteComponents rotation (yaw only: 1 + 9 + 1 bits),
    // velocity, the acceleration bit (ReplicatedState.cpp:67-160).
    let m = mask::<ModularPlayerCharacterCRep>(&["ReplicatedMovement"]);
    let (_, bits) = write(&npc, &m);
    let packed_bits = |v: &PackedVector| {
        let mut w = BitWriter::new();
        ro_protocol::bits::BitCodec::write(v, &mut w, "t").unwrap();
        w.num_bits()
    };
    let value = movement();
    let movement_bits =
        4 + packed_bits(&value.location) + 11 + packed_bits(&value.linear_velocity) + 1;
    assert_eq!(bits, 1 + 8 + movement_bits + 8);
    assert_eq!(value.rotation.yaw, Some(119));
    assert_eq!((value.rotation.pitch, value.rotation.roll), (None, None));

    // FRootMotionSourceGroup with a root motion source is not read.
    let mut w = BitWriter::new();
    for _ in 0..3 {
        w.write_u32_le(0);
    }
    ro_protocol::bits::BitCodec::write(&VectorNetQuantize10::from_vector([0.0; 3]), &mut w, "t")
        .unwrap();
    w.write_u32_le(0);
    w.write_bits(0, 8);
    w.write_bits(1, 8);
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let err =
        <RootMotionSourceGroup as ro_protocol::bits::BitCodec>::read(&mut r, "t").unwrap_err();
    assert!(matches!(err, DecodeError::Unsupported { .. }), "{err:?}");
}
