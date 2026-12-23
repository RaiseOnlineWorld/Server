//! RPC parameters, control channel messages and the tables, against bits written by hand.
#![allow(clippy::unwrap_used, reason = "tests")]

use ro_bitstream::{BitReader, BitWriter};
use ro_protocol::enums::ENetRole;
use ro_protocol::nmt::{self, NmtMessage};
use ro_protocol::rpcs::{forms_actor_c, mmo_player_controller_c};
use ro_protocol::structs::{PazarPreview, RuinSlotDetails};
use ro_protocol::tables::NmtDirection;
use ro_protocol::ue::{Guid, NetGuid, Rotator, UniqueNetId};
use ro_protocol::{DecodeError, FString, udp};

fn reader(bytes: &[u8]) -> BitReader<'_> {
    BitReader::new(bytes, bytes.len() * 8)
}

#[test]
fn rpc_parameters_have_a_presence_bit_except_bools() {
    let p = mmo_player_controller_c::ClientSetRotationParams {
        new_rotation: Some(Rotator {
            pitch: None,
            yaw: Some(0x4000),
            roll: None,
        }),
        b_reset_camera: true,
    };
    let mut w = BitWriter::new();
    p.encode(&mut w).unwrap();
    assert_eq!(w.num_bits(), 21);
    let bytes = w.finish(false);
    assert_eq!(bytes, [0x05, 0x00, 0x12]);
    let mut r = reader(&bytes);
    assert_eq!(
        mmo_player_controller_c::ClientSetRotationParams::decode(&mut r).unwrap(),
        p
    );
    assert_eq!(r.position(), 21);
    let none = mmo_player_controller_c::ClientSetRotationParams {
        new_rotation: None,
        b_reset_camera: false,
    };
    let mut w = BitWriter::new();
    none.encode(&mut w).unwrap();
    assert_eq!(w.num_bits(), 2);
}

fn all_absent() -> forms_actor_c::ClientAllFormsParams {
    forms_actor_c::ClientAllFormsParams {
        level: None,
        count: None,
        stamp: None,
        big: None,
        neg: None,
        role: None,
        is_ready: false,
        ratio: None,
        precise: None,
        label: None,
        tag: None,
        target: None,
        pos: None,
        uv: None,
        loc_q: None,
        loc_q10: None,
        loc_q100: None,
        normal: None,
        facing: None,
        spin: None,
        when: None,
        net_id: None,
        moves: None,
        response: None,
        visibility: None,
        items: None,
        scores: None,
        roles: None,
    }
}

#[track_caller]
fn assert_params(p: &forms_actor_c::ClientAllFormsParams, bits: usize, wire: &[u8]) {
    let mut w = BitWriter::new();
    p.encode(&mut w).unwrap();
    assert_eq!(w.num_bits(), bits);
    let bytes = w.finish(false);
    assert_eq!(bytes, wire);
    let mut r = reader(&bytes);
    assert_eq!(
        &forms_actor_c::ClientAllFormsParams::decode(&mut r).unwrap(),
        p
    );
    assert_eq!(r.position(), bits);
}

#[test]
fn every_parameter_absent_is_one_bit_each() {
    assert_params(&all_absent(), 28, &[0, 0, 0, 0]);
}

#[test]
fn integers_with_bits_enums_structs_and_arrays() {
    let p = forms_actor_c::ClientAllFormsParams {
        level: Some(5),
        role: Some(ENetRole::RoleAuthority),
        items: Some(vec![PazarPreview {
            item_id: 7,
            slot1: RuinSlotDetails {
                is_slot_open: true,
                slot_value: -1,
            },
        }]),
        roles: Some(vec![ENetRole::RoleSimulatedProxy, ENetRole::RoleAuthority]),
        ..all_absent()
    };
    let wire = [
        0x0b, 0x1c, 0, 0, 0x06, 0, 0x1c, 0, 0, 0, 0xfc, 0xff, 0xff, 0xff, 0x57, 0, 0xa0, 0x01,
    ];
    assert_params(&p, 137, &wire);
}

#[test]
fn every_native_type_round_trips_inside_the_parameters() {
    use ro_protocol::ue::*;
    let p = forms_actor_c::ClientAllFormsParams {
        count: Some(-3),
        stamp: Some(i64::MIN),
        big: Some(u64::MAX),
        neg: Some(-1),
        is_ready: true,
        ratio: Some(0.25),
        precise: Some(-0.5),
        label: Some(FString::new("ğ")),
        tag: Some(Name::Hardcoded(7)),
        target: Some(ObjectRef::new(42)),
        pos: Some(Vector {
            x: 1.0,
            y: 2.0,
            z: 3.0,
        }),
        uv: Some(Vector2d { x: 0.5, y: 0.25 }),
        loc_q: Some(VectorNetQuantize::from_vector([1.0, 2.0, 3.0])),
        loc_q10: Some(VectorNetQuantize10::from_vector([1.5, -2.5, 3.0])),
        loc_q100: Some(VectorNetQuantize100::from_vector([0.01, 0.0, -0.02])),
        normal: Some(VectorNetQuantizeNormal::from_vector([0.0, 0.0, 1.0])),
        facing: Some(Rotator::from_degrees(10.0, 20.0, 30.0)),
        spin: Some(Quat {
            x: 0.0,
            y: 0.0,
            z: 0.6,
        }),
        when: Some(DateTime {
            ticks: 638_000_000_000_000_000,
        }),
        net_id: Some(UniqueNetId::empty()),
        moves: Some(PackedBits::new(&[0xff, 0x01], 9).unwrap()),
        response: Some(PackedBits::new(&[], 0).unwrap()),
        visibility: Some(LevelVisibilityTransactionId {
            is_client_instigator: false,
            transaction_index: 300,
        }),
        scores: Some(vec![1, -1]),
        ..all_absent()
    };
    let mut w = BitWriter::new();
    p.encode(&mut w).unwrap();
    let bits = w.num_bits();
    let bytes = w.finish(true);
    let mut r = BitReader::from_terminated(&bytes).unwrap();
    assert_eq!(
        forms_actor_c::ClientAllFormsParams::decode(&mut r).unwrap(),
        p
    );
    assert_eq!(r.position(), bits);
    assert_eq!(r.remaining(), 0);
}

#[test]
fn an_encode_error_writes_nothing() {
    let p = forms_actor_c::ClientAllFormsParams {
        level: Some(32),
        ..all_absent()
    };
    let mut w = BitWriter::new();
    w.write_bit(true);
    assert!(p.encode(&mut w).is_err());
    assert_eq!(w.num_bits(), 1);
}

#[test]
fn control_channel_messages() {
    let hello = NmtMessage::Hello(nmt::Hello {
        b_is_little_endian: 1,
        local_network_version: 0x0102_0304,
        encryption_token: FString::new(""),
        net_features: 3,
    });
    let cases = [
        (hello, vec![0, 1, 4, 3, 2, 1, 0, 0, 0, 0, 3, 0]),
        (NmtMessage::Join(nmt::Join {}), vec![9]),
        (
            NmtMessage::NetGuidAssign(nmt::NetGuidAssign {
                net_guid: NetGuid(5),
                path: FString::new("A"),
            }),
            vec![0x12, 0x0a, 2, 0, 0, 0, b'A', 0],
        ),
        (
            NmtMessage::Netspeed(nmt::Netspeed { rate: -1 }),
            vec![4, 0xff, 0xff, 0xff, 0xff],
        ),
        (
            NmtMessage::Skip(nmt::Skip {
                package_guid: Guid([1, 0, 0, 2]),
            }),
            {
                let mut v = vec![12];
                v.extend([1, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 2, 0, 0, 0]);
                v
            },
        ),
        (
            NmtMessage::Login(nmt::Login {
                client_response: FString::new("R"),
                url: FString::new(""),
                unique_id: UniqueNetId::empty(),
                online_platform_name: FString::new(""),
            }),
            vec![5, 2, 0, 0, 0, b'R', 0, 0, 0, 0, 0, 3, 0, 0, 0, 0],
        ),
    ];
    for (message, wire) in cases {
        let mut w = BitWriter::new();
        message.encode(&mut w).unwrap();
        assert_eq!(w.finish(false), wire, "{message:?}");
        let mut r = reader(&wire);
        assert_eq!(NmtMessage::decode(&mut r).unwrap(), message);
    }
    assert_eq!(nmt::Hello::INDEX, 0);
    assert_eq!(NmtMessage::Join(nmt::Join {}).direction(), None);
    assert_eq!(
        NmtMessage::Netspeed(nmt::Netspeed { rate: 0 }).direction(),
        Some(NmtDirection::C2S)
    );
    assert_eq!(
        NmtMessage::decode(&mut reader(&[7])),
        Err(DecodeError::UnknownNmt { index: 7 })
    );
    assert_eq!(
        NmtMessage::decode(&mut reader(&[22, 0])),
        Err(DecodeError::NmtNoCodec { index: 22 })
    );
    let info = nmt::MESSAGES
        .iter()
        .find(|m| m.name == "DestructionInfo")
        .unwrap();
    assert!(!info.has_codec);
}

#[test]
fn class_tables_and_rpc_tables_list_every_record() {
    let fields = udp::FORMS_ACTOR_C_FIELDS;
    assert_eq!(fields.len(), 3);
    assert_eq!(fields[0].handle, Some(1));
    assert_eq!(fields[0].bits, Some(5));
    assert!(fields[0].has_codec);
    assert!(fields[1].has_codec, "rep_movement has a codec");
    assert!(fields[2].has_codec, "root_motion_source_group has a codec");
    let merchant = udp::CLASSES
        .iter()
        .find(|c| c.name == "MerchantProxyLite_C")
        .unwrap();
    assert_eq!(merchant.checksum, Some(0x3d06_ca97));
    assert_eq!(merchant.fields[1].cond, None);
    let gold = merchant.fields.iter().find(|f| f.name == "Gold").unwrap();
    assert_eq!(gold.cond, Some("owner_only"));
    let rpcs = ro_protocol::rpcs::RPCS;
    let moved = rpcs.iter().find(|r| r.name == "ClientMove").unwrap();
    assert!(moved.has_codec);
    assert_eq!(moved.index, Some(5));
    let shown = rpcs.iter().find(|r| r.name == "ClientShowItems").unwrap();
    assert!(
        !shown.has_codec,
        "an unresolved array element type has no codec"
    );
    assert_eq!(rpcs.len(), 5);
}
