//! The property codec of the mini class, against a tape written by hand.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::ENetRole;
use ro_protocol::rep::{FieldMask, RepContext, Replicated, ReplicatedClass};
use ro_protocol::structs::{PazarPreview, RuinSlotDetails};
use ro_protocol::udp::MerchantProxyLiteCRep;
use ro_protocol::ue::ObjectRef;
use ro_protocol::{DecodeError, EncodeError};

struct NoObjects;

impl RepContext for NoObjects {
    fn object_written(&mut self, _: &ObjectRef, field: &'static str) -> Result<(), EncodeError> {
        Err(EncodeError::Inconsistent { field })
    }
    fn object_read(&mut self, _: &ObjectRef, field: &'static str) -> Result<(), DecodeError> {
        Err(DecodeError::NotThisMessage { message: field })
    }
}

#[test]
fn merchant_tape_matches_the_hand_written_bits() {
    let mut merchant = MerchantProxyLiteCRep::default();
    merchant.remote_role.set(ENetRole::RoleAuthority);
    merchant.gold.set(-2);
    merchant.pazar_preview_item.set(vec![PazarPreview {
        item_id: 7,
        slot1: RuinSlotDetails {
            is_slot_open: true,
            slot_value: 9,
        },
    }]);
    let mask = merchant.dirty_mask();
    assert_eq!(mask.len(), 3);
    let dynamic: &dyn Replicated = &merchant;
    assert_eq!(dynamic.class().name, "MerchantProxyLite_C");
    let mut w = BitWriter::new();
    dynamic.write_props(&mut w, &mask, &mut NoObjects).unwrap();

    let mut hand = BitWriter::new();
    hand.write_bit(false);
    hand.write_int_packed(5);
    hand.write_bits(3, 3);
    hand.write_int_packed(19);
    hand.write_bits(u64::MAX - 1, 64);
    hand.write_int_packed(20);
    hand.write_u16_le(1);
    hand.write_int_packed(1);
    hand.write_u32_le(7);
    hand.write_int_packed(2);
    hand.write_bit(true);
    hand.write_int_packed(3);
    hand.write_u32_le(9);
    hand.write_int_packed(0);
    hand.write_int_packed(0);
    let bits = w.num_bits();
    assert_eq!(bits, hand.num_bits());
    let bytes = w.finish(false);
    assert_eq!(bytes, hand.finish(false));

    let mut r = BitReader::new(&bytes, bits);
    let back = MerchantProxyLiteCRep::read_props(&mut r, &mut NoObjects).unwrap();
    assert_eq!(back.received, mask);
    assert_eq!(back.values.gold.value(), Some(&-2));
    assert_eq!(
        back.values.pazar_preview_item.value(),
        merchant.pazar_preview_item.value()
    );
    assert_eq!(r.position(), bits);
}

#[test]
fn object_fields_ask_the_context() {
    let mut merchant = MerchantProxyLiteCRep::default();
    merchant
        .attachment_replication_attach_parent
        .set(ObjectRef::new(3));
    let mut w = BitWriter::new();
    let err = merchant
        .write_props(&mut w, &FieldMask::first(4), &mut NoObjects)
        .unwrap_err();
    assert!(matches!(err, EncodeError::Unset { .. }), "{err:?}");
    let only = FieldMask::of_names(
        MerchantProxyLiteCRep::CLASS,
        &["AttachmentReplication.AttachParent"],
    )
    .unwrap();
    let err = merchant
        .write_props(&mut w, &only, &mut NoObjects)
        .unwrap_err();
    assert!(matches!(err, EncodeError::Inconsistent { .. }), "{err:?}");
    assert_eq!(w.num_bits(), 0);
}

#[test]
fn movement_forms_roundtrip_in_a_tape() {
    use ro_protocol::udp::FormsActorCRep;
    use ro_protocol::ue::{
        PackedVector, RepMovement, RootMotionSourceGroup, RotatorBytes, VectorNetQuantize10,
    };
    let mut actor = FormsActorCRep::default();
    actor.replicated_movement.set(RepMovement {
        simulated_physic_sleep: true,
        location: PackedVector::from_vector([1.0, -2.0, 3.0], 100),
        rotation: RotatorBytes::from_degrees(90.0, 0.0, -90.0),
        linear_velocity: PackedVector::from_vector([0.0; 3], 1),
        angular_velocity: Some(PackedVector::from_vector([0.5, 0.0, 0.0], 1)),
        server_frame: Some(42),
        server_physics_handle: Some(0),
        acceleration: Some(PackedVector::from_vector([0.0, 0.0, -980.0], 1)),
    });
    actor.root_motion.set(RootMotionSourceGroup {
        has_additive_sources: true,
        has_override_sources: false,
        has_override_sources_with_ignore_z_accumulate: true,
        last_pre_additive_velocity: VectorNetQuantize10::from_vector([0.0, 1.0, 0.0]),
        is_additive_velocity_applied: false,
        last_accumulated_settings_flags: 1,
    });
    let mask = actor.dirty_mask();
    assert_eq!(mask.len(), 2);
    let mut w = BitWriter::new();
    actor.write_props(&mut w, &mask, &mut NoObjects).unwrap();
    let bits = w.num_bits();
    let bytes = w.finish(false);
    let mut r = BitReader::new(&bytes, bits);
    let back = FormsActorCRep::read_props(&mut r, &mut NoObjects).unwrap();
    assert_eq!(r.position(), bits);
    assert_eq!(
        back.values.replicated_movement.value(),
        actor.replicated_movement.value()
    );
    assert_eq!(back.values.root_motion.value(), actor.root_motion.value());
}
