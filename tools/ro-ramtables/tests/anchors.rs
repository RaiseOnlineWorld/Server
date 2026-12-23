//! Verification that each configured container is written by the loader that references the table's
//! text (directly or through a thunk it references).
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::cast_possible_wrap,
    clippy::unwrap_used,
    clippy::expect_used,
    reason = "tests"
)]

mod common;

use common::*;
use ro_ramtables::anchor::verify_anchors;
use ro_ramtables::build::BuildSpec;
use ro_ramtables::locate::locate;
use ro_ramtables::minidump::Minidump;

const TEXT: u64 = MODULE_BASE + 0x3000; // code section
const RDATA: u64 = MODULE_BASE + 0x8000;
const DATA: u64 = MODULE_BASE + 0x20000;

/// Writes `48 8D 0D <rel32>` (lea rcx, [rip+target]) at `at`.
fn lea(m: &mut Mem, at: u64, target: u64) {
    m.put(at, &[0x48, 0x8D, 0x0D]);
    m.put_i32(at + 3, (target as i64 - (at + 7) as i64) as i32);
}

fn module() -> Mem {
    let mut m = Mem::new();
    // Minimal PE header with one executable section .text at RVA 0x3000, size 0x1000.
    m.put(MODULE_BASE, b"MZ");
    m.put_u32(MODULE_BASE + 0x3C, 0x80);
    m.put(MODULE_BASE + 0x80, b"PE\0\0");
    m.put(MODULE_BASE + 0x86, &2u16.to_le_bytes());
    m.put(MODULE_BASE + 0x94, &0xF0u16.to_le_bytes());
    let sec = MODULE_BASE + 0x80 + 24 + 0xF0;
    m.put(sec, b".text\0\0\0");
    m.put_u32(sec + 8, 0x1000);
    m.put_u32(sec + 12, 0x3000);
    m.put_u32(sec + 36, 0x6000_0020);
    m.put(sec + 40, b".data\0\0\0");
    m.put_u32(sec + 48, 0x1000);
    m.put_u32(sec + 52, 0x20000);
    m.put_u32(sec + 76, 0xC000_0040);
    m.put(TEXT, &[0xCC; 0x1000]);
    // PE32+ optional header with the exception directory (data directory 3) listing the functions.
    m.put(MODULE_BASE + 0x80 + 24, &0x20Bu16.to_le_bytes());
    let pdata_rva = 0x9000u32;
    let funcs: [(u32, u32); 4] = [
        (0x3100, 0x3140),
        (0x3200, 0x3230),
        (0x3300, 0x3305),
        (0x3400, 0x3420),
    ];
    m.put_u32(MODULE_BASE + 0x80 + 24 + 112 + 3 * 8, pdata_rva);
    m.put_u32(
        MODULE_BASE + 0x80 + 24 + 112 + 3 * 8 + 4,
        12 * funcs.len() as u32,
    );
    for (i, (b, e)) in funcs.iter().enumerate() {
        let at = MODULE_BASE + u64::from(pdata_rva) + 12 * i as u64;
        m.put_u32(at, *b);
        m.put_u32(at + 4, *e);
    }
    // Strings: UTF-16 SQL text and an ASCII table name, each NUL-preceded.
    let sql: Vec<u8> = "SELECT * FROM A_TABLE "
        .encode_utf16()
        .flat_map(|u| u.to_le_bytes())
        .collect();
    m.put(RDATA + 0x10, &sql);
    m.put(RDATA + 0x100, b"B_TABLE\0");
    // Loader of A: references the SQL text and the container directly.
    m.put(TEXT + 0x100, &[0x90; 0x40]);
    lea(&mut m, TEXT + 0x104, RDATA + 0x10);
    lea(&mut m, TEXT + 0x110, DATA);
    // Loader of B: references the name and a thunk (jmp) whose target writes the container.
    m.put(TEXT + 0x200, &[0x90; 0x30]);
    lea(&mut m, TEXT + 0x204, RDATA + 0x100);
    lea(&mut m, TEXT + 0x210, TEXT + 0x300);
    m.put(TEXT + 0x300, &[0xE9]);
    m.put_i32(TEXT + 0x301, (0x400i64 - 0x305) as i32);
    m.put(TEXT + 0x400, &[0x90; 0x20]);
    lea(&mut m, TEXT + 0x408, DATA + 0x100);
    m
}

fn spec(b_address: u64) -> BuildSpec {
    BuildSpec::parse(&format!(
        "{}\n[[table]]\nname = \"A_TABLE\"\ncontainer = \"map\"\nstruct = \"S\"\naddresses = [{DATA}]\nanchor = \"SELECT * FROM A_TABLE \"\n\n[[table]]\nname = \"B_TABLE\"\ncontainer = \"map\"\nstruct = \"S\"\naddresses = [{b_address}]\nanchor = \"B_TABLE\"\n",
        build_header()
    ))
    .unwrap()
}

fn verify(m: &mut Mem, b_address: u64) -> Vec<(String, Result<String, String>)> {
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.dmp");
    m.write(&p);
    let dump = Minidump::open(&p).unwrap();
    verify_anchors(&dump, &spec(b_address)).unwrap()
}

#[test]
fn direct_and_thunk_references_link_the_anchor_to_the_container() {
    let mut m = module();
    let r = verify(&mut m, DATA + 0x100);
    assert_eq!(r.len(), 2);
    assert!(r[0].1.is_ok(), "{:?}", r[0]);
    assert!(r[1].1.is_ok(), "{:?}", r[1]);
    assert!(
        r[1].1
            .as_ref()
            .unwrap()
            .contains(&format!("{:#X}", TEXT + 0x400)),
        "{:?}",
        r[1]
    );
}

#[test]
fn a_container_the_loader_does_not_reference_fails() {
    let mut m = module();
    let r = verify(&mut m, DATA + 0x200);
    assert!(r[0].1.is_ok());
    let e = r[1].1.as_ref().unwrap_err();
    assert!(e.contains(&format!("{:#X}", DATA + 0x200)), "{e}");
}

#[test]
fn locate_lists_the_data_addresses_each_loader_references() {
    let mut m = module();
    m.set_header(DATA, HEAP + 0x100, &[true]);
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let p = dir.path().join("a.dmp");
    m.write(&p);
    let dump = Minidump::open(&p).unwrap();
    let r = locate(&dump, &spec(DATA + 0x200)).unwrap();
    let a = r[0].1.as_ref().unwrap();
    assert_eq!(
        a.iter().map(|c| (c.address, c.shape)).collect::<Vec<_>>(),
        [(DATA, "set")]
    );
    let b = r[1].1.as_ref().unwrap();
    assert!(
        b.iter()
            .any(|c| c.address == DATA + 0x100 && c.function == TEXT + 0x400),
        "{b:?}"
    );
}
