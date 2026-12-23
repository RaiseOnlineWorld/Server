//! Every check of section 7b on damaged files.

use super::*;

/// The valid sample's header and payload, for the corruption tests.
fn sample_parts() -> (Header, Vec<u8>) {
    parts(-400.0, -200.0, 3, 2, &sample_cells())
}

#[test]
fn every_header_check_refuses_its_file() {
    let (header, payload) = sample_parts();
    assert!(
        decode(&with_header(header, &payload)).is_ok(),
        "vacuum guard"
    );
    let refused = |h: Header| decode(&with_header(h, &payload)).unwrap_err();
    assert_eq!(
        refused(Header {
            origin_x: f64::NAN,
            ..header
        }),
        RozhError::Origin
    );
    assert_eq!(
        refused(Header {
            origin_y: f64::INFINITY,
            ..header
        }),
        RozhError::Origin
    );
    assert_eq!(
        refused(Header {
            cell_size: 0.0,
            ..header
        }),
        RozhError::CellSize
    );
    assert_eq!(
        refused(Header {
            cell_size: -200.0,
            ..header
        }),
        RozhError::CellSize
    );
    assert_eq!(
        refused(Header {
            cell_size: f32::NAN,
            ..header
        }),
        RozhError::CellSize
    );
    assert_eq!(
        refused(Header {
            cell_size: f32::INFINITY,
            ..header
        }),
        RozhError::CellSize
    );
    assert_eq!(refused(Header { width: 0, ..header }), RozhError::EmptyGrid);
    assert_eq!(
        refused(Header {
            height: 0,
            ..header
        }),
        RozhError::EmptyGrid
    );
    assert_eq!(
        refused(Header {
            payload_length: header.payload_length + 1,
            ..header
        }),
        RozhError::PayloadLength
    );
    assert_eq!(
        refused(Header {
            layer_total: header.layer_total + 1,
            ..header
        }),
        RozhError::PayloadLength
    );
    // A grid whose cells and layers overflow nothing in u64 but claim far more than the payload.
    assert_eq!(
        refused(Header {
            width: u32::MAX,
            height: u32::MAX,
            ..header
        }),
        RozhError::PayloadLength
    );
    assert_eq!(
        refused(Header {
            base_z: i32::MAX - 65_534,
            ..header
        }),
        RozhError::BaseZ
    );
    assert!(
        decode(&with_header(
            Header {
                base_z: i32::MAX - 65_535,
                ..header
            },
            &payload
        ))
        .is_ok()
    );

    let good = with_header(header, &payload);
    let mut magic = good.clone();
    magic[0] = b'X';
    assert_eq!(decode(&magic), Err(RozhError::Magic));
    let mut version = good.clone();
    version[4] = 2;
    assert_eq!(decode(&version), Err(RozhError::Version(2)));
    let mut flags = good.clone();
    flags[6] = 3;
    assert_eq!(decode(&flags), Err(RozhError::Flags(3)));
    let mut longer = good.clone();
    longer.push(0);
    assert_eq!(decode(&longer), Err(RozhError::FileLength));
    assert_eq!(decode(&good[..good.len() - 1]), Err(RozhError::FileLength));
    assert_eq!(decode(&good[..HEADER_LEN - 1]), Err(RozhError::TooShort));
    assert_eq!(decode(&[]), Err(RozhError::TooShort));
}

#[test]
fn a_payload_larger_than_its_compressed_bytes_allow_is_refused_before_inflating() {
    // 1033 cells of no layer: 1033 payload bytes from one compressed byte claimed.
    let header = Header {
        origin_x: 0.0,
        origin_y: 0.0,
        cell_size: 200.0,
        width: 1033,
        height: 1,
        base_z: 0,
        layer_total: 0,
        payload_length: 1033,
        compressed_length: 1,
    };
    let mut bytes = write_header(header);
    bytes.push(0);
    assert_eq!(decode(&bytes), Err(RozhError::PayloadTooLarge));
    // Past the reader's buffer: 2^28 + 1 cells.
    let big = Header {
        width: 1 << 14,
        height: (1 << 14) + 1,
        payload_length: (1 << 28) + (1 << 14),
        compressed_length: 1 << 20,
        ..header
    };
    let mut bytes = write_header(big);
    bytes.resize(HEADER_LEN + (1 << 20), 0);
    assert_eq!(decode(&bytes), Err(RozhError::PayloadTooLarge));
}

#[test]
fn a_payload_that_does_not_inflate_to_its_length_or_counts_that_do_not_add_up_are_refused() {
    let (header, payload) = sample_parts();
    // One byte short of what the header says.
    let short = with_header(header, &payload[..payload.len() - 1]);
    assert!(matches!(decode(&short), Err(RozhError::Inflate(_))));
    // Not DEFLATE at all.
    let mut garbage = write_header(Header {
        compressed_length: 4,
        ..header
    });
    garbage.extend_from_slice(&[0xff; 4]);
    assert!(matches!(decode(&garbage), Err(RozhError::Inflate(_))));
    // The counts claim one layer more, one height fewer: the lengths agree, the sum does not.
    let mut counts_off = payload.clone();
    // The empty cell 0 claims a layer: 11 counted layers against a layer_total of 10.
    counts_off[0] = 1;
    assert_eq!(
        decode(&with_header(header, &counts_off)),
        Err(RozhError::Counts)
    );
}

#[test]
fn a_grid_built_in_memory_checks_its_parts() {
    let spec = GridSpec::new(0.0, 0.0, 200.0, 2, 1).unwrap();
    assert_eq!(
        LayeredGrid::from_cells(spec, &[vec![0]]).unwrap_err(),
        RozhError::Counts
    );
    assert_eq!(
        LayeredGrid::from_cells(spec, &[vec![0], vec![65_536]]).unwrap_err(),
        RozhError::Span
    );
    assert_eq!(
        LayeredGrid::from_parts(spec, &[1, 1], 0, vec![5]).unwrap_err(),
        RozhError::Counts
    );
    assert!(LayeredGrid::from_cells(spec, &[vec![0], vec![65_535]]).is_ok());
    assert_eq!(
        GridSpec::new(f64::NAN, 0.0, 1.0, 1, 1),
        Err(RozhError::Origin)
    );
}

#[test]
fn a_step_that_is_not_finite_and_positive_is_refused() {
    let mut grids = GroundGrids::new();
    for step in [f64::NAN, f64::INFINITY, -1.0] {
        assert_eq!(
            grids.insert("/Game/Maps/A", one_cell(&[0]), step),
            Err(RozhError::MergeDistance)
        );
    }
    assert!(grids.is_empty());
    grids.insert("/Game/Maps/A", one_cell(&[0]), 0.0).unwrap();
    assert_eq!(grids.ground_at("/Game/Maps/A", 1.0, 1.0, 50.0), Some(0));
    assert_eq!(grids.ground_at("/Game/Maps/B", 1.0, 1.0, 50.0), None);
}
