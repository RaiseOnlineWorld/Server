//! Wire forms written by hand from the engine source, and their round trips.
#![allow(clippy::unwrap_used, clippy::indexing_slicing, reason = "tests")]

use ro_bitstream::{BitReader, BitWriter};

use super::*;
use crate::FString;

fn bytes_of<T: BitCodec>(value: &T) -> Vec<u8> {
    let mut w = BitWriter::new();
    value.write(&mut w, "v").unwrap();
    w.finish(false)
}

fn decode<T: BitCodec>(bytes: &[u8]) -> Result<T, DecodeError> {
    let mut r = BitReader::new(bytes, bytes.len() * 8);
    T::read(&mut r, "v")
}

#[track_caller]
fn assert_wire<T: BitCodec + PartialEq + std::fmt::Debug>(value: &T, wire: &[u8]) {
    assert_eq!(bytes_of(value), wire);
    assert_eq!(&decode::<T>(wire).unwrap(), value);
}

#[test]
fn names() {
    assert_wire(&Name::Hardcoded(5), &[0x15, 0x00]);
    let text = Name::Text {
        name: FString::new("A"),
        number: 2,
    };
    assert_wire(&text, &[0x04, 0, 0, 0, 0x82, 0, 0x04, 0, 0, 0, 0]);
}

#[test]
fn object_references() {
    assert_wire(&ObjectRef::new(0x12), &[0x24]);
    let exported = ObjectRef {
        net_guid: ObjectRef::DEFAULT_GUID,
        export: Some(Box::new(ObjectExport {
            flags: ObjectRef::HAS_PATH | ObjectRef::HAS_NETWORK_CHECKSUM,
            path: Some(ObjectPath {
                outer: ObjectRef::new(0x40),
                name: FString::new("P"),
                network_checksum: Some(0xaabb_ccdd),
            }),
        })),
    };
    assert_wire(
        &exported,
        &[
            0x02, 0x05, 0x80, 2, 0, 0, 0, b'P', 0, 0xdd, 0xcc, 0xbb, 0xaa,
        ],
    );
    // Default GUID without flags: inconsistent.
    let mut w = BitWriter::new();
    let bad = ObjectRef::new(ObjectRef::DEFAULT_GUID);
    assert_eq!(
        bad.write(&mut w, "v"),
        Err(EncodeError::Inconsistent { field: "v" })
    );
}

#[test]
fn object_references_nested_too_deep_and_superfluous_packed_bytes_are_rejected() {
    let mut deep = Vec::new();
    for _ in 0..=ObjectRef::MAX_DEPTH + 1 {
        deep.extend_from_slice(&[0x02, 0x01]);
    }
    deep.push(0);
    assert_eq!(
        decode::<ObjectRef>(&deep),
        Err(DecodeError::NestingTooDeep { field: "v" })
    );
    assert_eq!(
        decode::<ObjectRef>(&[0x01, 0x00]),
        Err(DecodeError::NonCanonical { field: "v" })
    );
}

#[test]
fn vectors_quaternions_and_dates() {
    let v = Vector {
        x: 1.0,
        y: -2.0,
        z: 0.5,
    };
    let mut wire = Vec::new();
    for f in [1.0f64, -2.0, 0.5] {
        wire.extend_from_slice(&f.to_le_bytes());
    }
    assert_wire(&v, &wire);
    assert_wire(
        &Quat {
            x: 1.0,
            y: -2.0,
            z: 0.5,
        },
        &wire,
    );
    assert_wire(&Vector2d { x: 1.0, y: -2.0 }, &wire[..16]);
    assert_wire(&DateTime { ticks: 1 }, &[1, 0, 0, 0, 0, 0, 0, 0]);
    assert_eq!(
        Quat {
            x: 0.0,
            y: 0.0,
            z: 0.6
        }
        .w(),
        0.8
    );
}

#[test]
fn rotators() {
    let r = Rotator {
        pitch: Some(0x4000),
        yaw: None,
        roll: Some(1),
    };
    assert_wire(&r, &[0x01, 0x80, 0x0c, 0x00, 0x00]);
    assert_eq!(
        Rotator::from_degrees(90.0, 0.0, 360.0),
        Rotator {
            pitch: Some(0x4000),
            yaw: None,
            roll: None
        }
    );
    assert_eq!(
        Rotator {
            pitch: Some(0x4000),
            yaw: None,
            roll: None
        }
        .to_degrees(),
        (90.0, 0.0, 0.0)
    );
    // A set bit with a zero short is accepted and kept.
    let zero = Rotator {
        pitch: Some(0),
        yaw: None,
        roll: None,
    };
    assert_wire(&zero, &[0x01, 0x00, 0x00]);
}

#[test]
fn quantized_vectors() {
    let v = VectorNetQuantize100::from_vector([1.0, -1.0, 0.0]);
    assert_wire(&v, &[0x48, 0x32, 0x4e, 0x00]);
    assert_eq!(v.to_vector(), [1.0, -1.0, 0.0]);
    let nan = VectorNetQuantize::from_vector([f64::NAN, 0.0, 0.0]);
    assert_wire(&nan, &[0x41, 0x00]);
    let huge = VectorNetQuantize10::from_vector([1e300, 0.0, 0.0]);
    assert!(matches!(huge.0, PackedVector::Full64(_)));
    let wire = bytes_of(&huge);
    assert_eq!(wire.len(), 25, "7 header bits and 192 value bits");
    assert_eq!(decode::<VectorNetQuantize10>(&wire).unwrap(), huge);
    let full32 = PackedVector::Full32([1.0f32.to_bits(), 0, 0]);
    assert_eq!(decode::<PackedVector>(&bytes_of(&full32)).unwrap(), full32);
    let bad = PackedVector::Quantized {
        scaled: true,
        component_bits: 2,
        x: 4,
        y: 0,
        z: 0,
    };
    assert_eq!(
        bad.write(&mut BitWriter::new(), "v"),
        Err(EncodeError::Inconsistent { field: "v" })
    );
}

#[test]
fn normals() {
    let n = VectorNetQuantizeNormal::from_vector([0.0, 1.0, -1.0]);
    assert_wire(&n, &[0x00, 0x80, 0xff, 0xff, 0x01, 0x00]);
    assert_eq!(
        VectorNetQuantizeNormal::from_vector([2.0, -2.0, 0.0]).0,
        [u16::MAX, 0, 0x8000]
    );
    assert_eq!(n.to_vector(), [0.0, 1.0, -1.0]);
}

#[test]
fn level_visibility_packed_bits_and_guids() {
    let id = LevelVisibilityTransactionId {
        is_client_instigator: true,
        transaction_index: 3,
    };
    assert_wire(&id, &[0x0d, 0x00]);
    assert_wire(&PackedBits::new(&[0b101], 3).unwrap(), &[0x06, 0x05]);
    assert_eq!(PackedBits::new(&[], 1), None);
    let mut w = BitWriter::new();
    w.write_int_packed(PackedBits::MAX_BITS + 1);
    let wire = w.finish(false);
    assert!(matches!(
        decode::<PackedBits>(&wire),
        Err(DecodeError::TooLong { .. })
    ));
    assert_wire(
        &Guid([1, 2, 3, 4]),
        &[1, 0, 0, 0, 2, 0, 0, 0, 3, 0, 0, 0, 4, 0, 0, 0],
    );
    assert_wire(&NetGuid(0x12), &[0x24]);
}

/// Written by hand from `FText::SerializeText` and `FTextHistory_Base::Serialize`: flags, history type,
/// the empty namespace with its counted terminator, key, source.
#[test]
fn local_texts() {
    // The flags `IMMUTABLE` and the history type 0, then the empty namespace: a count of 1, the terminator.
    const HEAD: [u8; 10] = [8, 0, 0, 0, 0, 1, 0, 0, 0, 0];
    let text = SourceText::literal("K1", "No.");
    let wire = [&HEAD[..], &[3, 0, 0, 0], b"K1\0", &[4, 0, 0, 0], b"No.\0"].concat();
    assert_wire(&text, &wire);
    assert!(!text.is_empty());
    assert!(SourceText::literal("K1", "").is_empty());
    // A text beyond ASCII is written in UTF-16, the key is not.
    let wide = SourceText::literal("K", "\u{011f}");
    // A negative count: -2 UTF-16 units, the letter and the terminator.
    let utf16 = [
        &HEAD[..],
        &[2, 0, 0, 0],
        b"K\0",
        &[0xfe, 0xff, 0xff, 0xff],
        &[0x1f, 0x01, 0, 0],
    ];
    assert_wire(&wide, &utf16.concat());
    // The history None of an empty or culture invariant text, and a format.
    for history in [0xff, 1] {
        let mut other = wire.clone();
        other[4] = history;
        assert!(matches!(
            decode::<SourceText>(&other),
            Err(DecodeError::Unsupported { field: "v", .. })
        ));
    }
    // Cut anywhere, it never panics and is never a text.
    for end in 0..wire.len() {
        assert!(decode::<SourceText>(&wire[..end]).is_err(), "{end}");
    }
}

/// The fish message of client 17.0.1 as the official server sends it (`docs/phase-9/re-1701-ftext-rpc-net-serialization.md`,
/// the official capture of 2026-12-25): history type `Base`, namespace `MMOFishingArea`, the key `PossesPlayer_Log<NN>`,
/// the English source.
#[test]
fn localized_texts() {
    // An ANSI FString as written: the count with the terminator, the letters, the terminator.
    fn ansi(text: &str) -> Vec<u8> {
        let count = u32::try_from(text.len() + 1).unwrap();
        [&count.to_le_bytes()[..], text.as_bytes(), &[0]].concat()
    }
    let text = SourceText::localized("MMOFishingArea", "PossesPlayer_Log13", "Start Fishing Mode");
    // The flags 8 (IMMUTABLE) and the history type 0 (Base), then namespace, key and source.
    let wire = [
        &[8, 0, 0, 0, 0][..],
        &ansi("MMOFishingArea"),
        &ansi("PossesPlayer_Log13"),
        &ansi("Start Fishing Mode"),
    ]
    .concat();
    assert_wire(&text, &wire);
    assert_eq!(text.to_text().unwrap(), "Start Fishing Mode");
    // The text of a build that sends an FString, made by the same call (K248).
    let string = <crate::FString as LocalizedText>::localized(
        "MMOFishingArea",
        "PossesPlayer_Log13",
        "Start Fishing Mode",
    );
    assert_eq!(string, crate::FString::new("Start Fishing Mode"));
    // Cut anywhere, it never panics and is never a text.
    for end in 0..wire.len() {
        assert!(decode::<SourceText>(&wire[..end]).is_err(), "{end}");
    }
}

#[test]
fn level_visibility_infos() {
    let request = LevelVisibilityTransactionId {
        is_client_instigator: true,
        transaction_index: 3,
    };
    // What a game client sends for a level it wants to show: file name as the package, no cook package.
    let wish = LevelVisibilityInfo {
        package_name: Name::Hardcoded(5),
        file_name: None,
        cook_package_name: CookPackageName::None,
        is_visible: false,
        try_make_visible: true,
        visibility_request_id: request,
    };
    assert_wire(&wish, &[0xb5, 0x42, 0x03]);
    let named = LevelVisibilityInfo {
        file_name: Some(Name::Hardcoded(6)),
        cook_package_name: CookPackageName::Named(Name::Hardcoded(7)),
        is_visible: true,
        try_make_visible: false,
        visibility_request_id: LevelVisibilityTransactionId {
            is_client_instigator: false,
            transaction_index: 1,
        },
        ..wish.clone()
    };
    assert_wire(&named, &[0xa2, 0x42, 0x86, 0x0e, 0x04, 0x00]);
    let same = LevelVisibilityInfo {
        cook_package_name: CookPackageName::SameAsPackage,
        is_visible: true,
        try_make_visible: false,
        ..wish
    };
    assert_wire(&same, &[0xab, 0x42, 0x03]);
    // No cook package and the same one at once.
    assert_eq!(
        decode::<LevelVisibilityInfo>(&[0xbb, 0x42, 0x03]),
        Err(DecodeError::NonCanonical { field: "v" })
    );
    // Cut inside the package name: the bit reader runs out.
    assert!(matches!(
        decode::<LevelVisibilityInfo>(&[0xb5]),
        Err(DecodeError::Bits { .. })
    ));
}

#[test]
fn unique_net_ids() {
    assert_wire(&UniqueNetId::empty(), &[0x03]);
    let encoded = UniqueNetId {
        flags: 0x01,
        payload: NetIdPayload::Encoded {
            type_name: None,
            bytes: vec![0xab, 0xcd],
        },
    };
    assert_wire(&encoded, &[0x01, 0x02, 0xab, 0xcd]);
    let named = UniqueNetId {
        flags: 31 << 3,
        payload: NetIdPayload::Unencoded {
            type_name: Some(FString::new("EOS")),
            contents: FString::new("x"),
        },
    };
    assert_wire(
        &named,
        &[0xf8, 4, 0, 0, 0, b'E', b'O', b'S', 0, 2, 0, 0, 0, b'x', 0],
    );
    let v2 = UniqueNetId {
        flags: (30 << 3) | 1,
        payload: NetIdPayload::V2 {
            services: 2,
            data: vec![0x11, 0x22],
        },
    };
    assert_wire(&v2, &[0xf1, 0x02, 2, 0, 0, 0, 0x11, 0x22]);
    let invalid = UniqueNetId {
        flags: 31 << 3,
        payload: NetIdPayload::InvalidType {
            type_name: FString::new(""),
        },
    };
    assert_wire(&invalid, &[0xf8, 0, 0, 0, 0]);
    let mismatch = UniqueNetId {
        flags: 0x01,
        payload: NetIdPayload::Empty,
    };
    assert_eq!(
        mismatch.write(&mut BitWriter::new(), "v"),
        Err(EncodeError::Inconsistent { field: "v" })
    );
    let negative = [0xf1, 0x02, 0xff, 0xff, 0xff, 0xff];
    assert_eq!(
        decode::<UniqueNetId>(&negative),
        Err(DecodeError::InvalidLength { field: "v" })
    );
}
