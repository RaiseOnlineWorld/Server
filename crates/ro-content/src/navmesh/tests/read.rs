//! The `.ronm` reader (R-PROTO-7).

use super::*;

/// The payload of [`pair`]. The exporter's `NavExportTests.A_file_has_the_bytes_the_server_reads`
/// pins the same bytes, so a change of the format on one side fails a test.
const PAIR_PAYLOAD: &str = "\
    00000000 00000000 02000000 \
    00000000 00000000 00000000 \
    64000000 00000000 00000000 \
    00000000 64000000 00000000 \
    9cffffff 00000000 00000000 \
    64000000 9cffffff 0a000000 \
    64000000 00000000 00000000 \
    00000000 64000000 00000000 \
    9cffffff 00000000 00000000 \
    0404 3f3f 0101 \
    00000000 01000000 01000000 01000000 01000000 01000000 01000000 01000000 \
    01000000 ffffffff \
    0103 \
    0000 0000 \
    ffff ffff";

fn bytes_of(hex: &str) -> Vec<u8> {
    let digits: String = hex.split_whitespace().collect();
    digits
        .as_bytes()
        .chunks(2)
        .map(|pair| u8::from_str_radix(std::str::from_utf8(pair).unwrap(), 16).unwrap())
        .collect()
}

#[test]
fn the_checksum_is_the_usual_crc_32() {
    // The check value of CRC-32/ISO-HDLC in the catalogue of CRC algorithms.
    assert_eq!(crc32(b"123456789"), 0xCBF4_3926);
    assert_eq!(crc32(b""), 0);
}

#[test]
fn a_file_reads_back_into_its_mesh() {
    let parts = pair().parts();
    assert_eq!(payload(&parts), bytes_of(PAIR_PAYLOAD));
    assert_eq!(decode(&file(&parts)), NavMesh::from_parts(parts));
    // Several cells, floors and more than one stored block, away from the origin.
    let mut sketch = Sketch::new(400);
    for column in 0..40 {
        for row in 0..40 {
            let (x, y) = (column * 100, row * 100);
            sketch = sketch.rect(x, y, x + 100, y + 100, (column - row) * 20);
        }
    }
    let parts = sketch.parts();
    assert!(payload(&parts).len() > 65_535, "vacuum guard");
    let mesh = decode(&file(&parts)).unwrap();
    assert_eq!(mesh.polygon_count(), 1600);
    assert_eq!(Ok(mesh), NavMesh::from_parts(parts));
}

#[test]
fn every_header_check_refuses_its_file() {
    let good = file(&pair().parts());
    assert!(decode(&good).is_ok(), "vacuum guard");
    // Each damage with a checksum that fits the damaged bytes.
    let refused = |offset: usize, bytes: &[u8]| {
        let mut damaged = good.clone();
        damaged[offset..offset + bytes.len()].copy_from_slice(bytes);
        seal(&mut damaged);
        decode(&damaged).unwrap_err()
    };
    assert_eq!(refused(0, b"ROZH"), NavMeshError::Magic);
    assert_eq!(refused(4, &2_u16.to_le_bytes()), NavMeshError::Version(2));
    assert_eq!(refused(6, &3_u16.to_le_bytes()), NavMeshError::Flags(3));
    assert_eq!(refused(12, &0_f32.to_le_bytes()), NavMeshError::Grid);
    assert_eq!(refused(16, &f64::NAN.to_le_bytes()), NavMeshError::Grid);
    assert_eq!(
        refused(24, &f64::INFINITY.to_le_bytes()),
        NavMeshError::Grid
    );
    for size in [32, 36, 40] {
        assert_eq!(
            refused(size, &(-1_f32).to_le_bytes()),
            NavMeshError::Agent,
            "{size}"
        );
    }
    // The five counts, the payload's and the compressed length.
    for count in [44, 48, 52, 56, 60, 64, 68] {
        assert_eq!(
            refused(count, &9_u32.to_le_bytes()),
            NavMeshError::Length,
            "{count}"
        );
    }
    assert_eq!(decode(&good[..HEADER_LEN - 1]), Err(NavMeshError::TooShort));
    assert_eq!(decode(&[]), Err(NavMeshError::TooShort));
}

#[test]
fn a_changed_or_missing_byte_breaks_the_checksum() {
    let good = file(&pair().parts());
    let mut damaged = good.clone();
    let last = damaged.len() - 1;
    damaged[last] ^= 1;
    assert!(matches!(
        decode(&damaged),
        Err(NavMeshError::Checksum { .. })
    ));
    assert!(matches!(
        decode(&good[..last]),
        Err(NavMeshError::Checksum { .. })
    ));
    let mut wrong = good.clone();
    wrong[8] ^= 1;
    assert!(matches!(decode(&wrong), Err(NavMeshError::Checksum { .. })));
}

#[test]
fn a_length_the_bytes_cannot_hold_is_refused_before_it_is_allocated() {
    let mut huge = file(&pair().parts());
    // 200 million links: 1.8 GB of payload.
    let links = 200_000_000_u32;
    let before = u32::from_le_bytes(huge[64..68].try_into().unwrap());
    huge[60..64].copy_from_slice(&links.to_le_bytes());
    huge[64..68].copy_from_slice(&(before - 2 * 9 + links * 9).to_le_bytes());
    seal(&mut huge);
    assert_eq!(decode(&huge), Err(NavMeshError::PayloadTooLarge));
    // 20 million links stay under the reader's limit, but not what the bytes can inflate to.
    let links = 20_000_000_u32;
    huge[60..64].copy_from_slice(&links.to_le_bytes());
    huge[64..68].copy_from_slice(&(before - 2 * 9 + links * 9).to_le_bytes());
    seal(&mut huge);
    assert!(matches!(decode(&huge), Err(NavMeshError::Inflate(_))));
}

#[test]
fn a_bad_mesh_in_a_good_file_is_refused() {
    let mut parts = pair().parts();
    parts.links[0].target = 7;
    assert_eq!(decode(&file(&parts)), Err(NavMeshError::Link(0)));
}

proptest! {
    /// Decode fuzz (R-PROTO-7): any byte changed, with or without a fitting checksum, any
    /// truncation and any appended bytes are read without a panic, and a mesh that comes out still
    /// answers.
    #[test]
    fn a_damaged_file_never_panics(
        place in any::<prop::sample::Index>(),
        flip in 1_u8..=255,
        cut in any::<prop::sample::Index>(),
        tail in proptest::collection::vec(any::<u8>(), 1..8),
    ) {
        let good = file(&pair().parts());
        let mut damaged = good.clone();
        let index = place.index(damaged.len());
        damaged[index] ^= flip;
        prop_assert!(decode(&damaged).is_err());
        seal(&mut damaged);
        if let Ok(mesh) = decode(&damaged) {
            let _ = mesh.nearest(at(50.0, 50.0, 0.0), 400.0);
            let _ = mesh.straight_line(at(50.0, 50.0, 0.0), at(150.0, 50.0, 0.0));
        }
        prop_assert!(decode(&good[..cut.index(good.len())]).is_err());
        let mut longer = good;
        longer.extend_from_slice(&tail);
        prop_assert!(decode(&longer).is_err());
    }
}
