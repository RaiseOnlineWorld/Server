//! The minidump reader on synthetic files.
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests"
)]

mod common;

use std::collections::BTreeMap;

use common::write_minidump;
use ro_ramtables::Error;
use ro_ramtables::minidump::Minidump;

fn two_ranges() -> (tempfile::TempDir, std::path::PathBuf) {
    let mut regions = BTreeMap::new();
    regions.insert(0x1000u64, (0u8..=255).collect::<Vec<u8>>());
    regions.insert(0x1100u64, vec![0xAA; 0x100]); // adjacent to the first
    regions.insert(0x9000u64, vec![0x55; 0x10]);
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("x.dmp");
    write_minidump(&p, &regions, &[("game.exe", 0x1000, 0x200, 7)]);
    (dir, p)
}

#[test]
fn reads_within_and_across_adjacent_ranges() {
    let (_d, p) = two_ranges();
    let m = Minidump::open(&p).unwrap();
    assert_eq!(m.read(0x1010, 4).unwrap(), [0x10, 0x11, 0x12, 0x13]);
    assert_eq!(m.read(0x10FE, 4).unwrap(), [0xFE, 0xFF, 0xAA, 0xAA]);
    assert_eq!(m.u32(0x9000).unwrap(), 0x5555_5555);
    let module = m.module("GAME.EXE").unwrap();
    assert_eq!(
        (module.base, module.size, module.time_date_stamp),
        (0x1000, 0x200, 7)
    );
}

#[test]
fn reads_outside_the_captured_memory_name_the_address() {
    let (_d, p) = two_ranges();
    let m = Minidump::open(&p).unwrap();
    for (addr, len) in [(0x8FFF, 4), (0x9008, 16), (0x1200, 1), (u64::MAX - 1, 4)] {
        match m.read(addr, len) {
            Err(Error::NotCaptured { addr: a, len: l }) => assert_eq!((a, l), (addr, len)),
            other => panic!("{other:?}"),
        }
    }
    assert!(matches!(
        m.read(0x1000, 1 << 40),
        Err(Error::ReadTooLarge { .. })
    ));
}

#[test]
fn malformed_files_are_errors_not_panics() {
    let (d, p) = two_ranges();
    let full = std::fs::read(&p).unwrap();
    for cut in [0usize, 10, 40, 100, full.len() - 1] {
        let q = d.path().join(format!("cut{cut}.dmp"));
        std::fs::write(&q, &full[..cut]).unwrap();
        assert!(Minidump::open(&q).is_err(), "cut at {cut}");
    }
    let mut bad = full.clone();
    bad[0] = b'X';
    let q = d.path().join("sig.dmp");
    std::fs::write(&q, &bad).unwrap();
    assert!(matches!(Minidump::open(&q), Err(Error::Minidump(_))));
}
