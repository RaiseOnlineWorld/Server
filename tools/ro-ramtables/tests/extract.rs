//! End-to-end extraction from synthetic minidumps.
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
use ro_ramtables::build::BuildSpec;
use ro_ramtables::extract::extract_all;
use ro_ramtables::inventory::Status;
use ro_ramtables::minidump::Minidump;
use ro_ramtables::schema::Schema;

const ITEM_MAP: u64 = GLOBALS;
const ARR: u64 = GLOBALS + 0x100;
const IDX_MAP: u64 = GLOBALS + 0x200;
const SHARDED: u64 = GLOBALS + 0x1000;

/// Memory with an item struct, a map of 3 items (one free slot), an array with an exact duplicate and
/// a load-index map.
fn fixture() -> (Mem, u64) {
    let mut m = Mem::new();
    let pkg = m.package("/Script/RiseOnline");
    let item = m.script_struct(
        pkg,
        "ITEM_S",
        0x20,
        8,
        &[
            P::Int("Num", 0),
            P::Str("name", 8),
            P::Byte("Kind", 0x18),
            P::Float("Rate", 0x1C),
        ],
    );
    // Map elements: key @0, value @8, stride 0x30. Slot 1 is free.
    let data = m.alloc(0x30 * 4);
    let rows: [(i32, &str, u8, f32); 4] = [
        (30, "Gamma", 3, 0.1),
        (0, "", 0, 0.0),
        (10, "Alpha", 1, 5736.9683),
        (20, "Beta ünicode", 255, -1.5),
    ];
    for (i, (num, name, kind, rate)) in rows.iter().enumerate() {
        let e = data + 0x30 * i as u64;
        m.put_i32(e, *num);
        m.put_i32(e + 8, *num);
        m.put_fstring(e + 16, name);
        m.put(e + 8 + 0x18, &[*kind]);
        m.put_f32(e + 8 + 0x1C, *rate);
    }
    m.set_header(ITEM_MAP, data, &[true, false, true, true]);
    let arr = m.script_struct(pkg, "ARR_S", 8, 4, &[P::Int("Id", 0), P::Int("Code", 4)]);
    let adata = m.alloc(8 * 3);
    for (i, (id, code)) in [(2, 7), (1, 9), (2, 7)].iter().enumerate() {
        m.put_i32(adata + 8 * i as u64, *id);
        m.put_i32(adata + 8 * i as u64 + 4, *code);
    }
    m.array_header(ARR, adata, 3);
    let idx = m.script_struct(
        pkg,
        "IDX_S",
        0x18,
        8,
        &[P::Int("ClassType", 0), P::Str("Description", 8)],
    );
    // stride: value offset 8, pair 0x20, element 0x28.
    let idata = m.alloc(0x28 * 2);
    for (i, (key, d)) in [(1, "Rogue"), (0, "Warrior")].iter().enumerate() {
        let e = idata + 0x28 * i as u64;
        m.put_i32(e, *key);
        m.put_fstring(e + 8 + 8, d);
    }
    m.set_header(IDX_MAP, idata, &[true, true]);
    let _ = (pkg, arr, idx);
    (m, item)
}

fn spec_text() -> String {
    format!(
        "{}\n[[table]]\nname = \"T_ITEM\"\ncontainer = \"map\"\nstruct = \"ITEM_S\"\naddresses = [{ITEM_MAP}]\nkey = [\"Num\"]\n\n[[table]]\nname = \"T_ARR\"\ncontainer = \"array\"\nstruct = \"ARR_S\"\naddresses = [{ARR}]\nkey = [\"Id\"]\n\n[[table]]\nname = \"T_IDX\"\ncontainer = \"map\"\nstruct = \"IDX_S\"\naddresses = [{IDX_MAP}]\nmap_key = \"load_index\"\nemit_load_index = true\nkey = [\"_load_index\"]\n\n[[unloaded]]\nname = \"T_NEVER\"\nevidence = \"no loader\"\n",
        build_header()
    )
}

fn run(
    m: &mut Mem,
    spec: &str,
) -> (
    ro_ramtables::inventory::Inventory,
    Vec<ro_ramtables::extract::Extracted>,
) {
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    let spec = BuildSpec::parse(spec).unwrap();
    let schema = Schema::parse(SCHEMA).unwrap();
    extract_all(&dump, "t.dmp", &spec, &schema).unwrap()
}

fn lines(t: &ro_ramtables::extract::Extracted) -> Vec<String> {
    t.rows.iter().map(|r| r.to_json()).collect()
}

#[test]
fn map_rows_are_sorted_mapped_to_schema_columns_and_checked() {
    let (mut m, _) = fixture();
    let (inv, tables) = run(&mut m, &spec_text());
    let item = &tables[0];
    assert_eq!(item.entry.status, Status::Extracted, "{:?}", item.entry);
    assert_eq!(
        lines(item),
        [
            r#"{"Num":10,"Name":"Alpha","Kind":1,"Rate":5736.9683}"#,
            r#"{"Num":20,"Name":"Beta ünicode","Kind":255,"Rate":-1.5}"#,
            r#"{"Num":30,"Name":"Gamma","Kind":3,"Rate":0.1}"#,
        ]
    );
    assert!(item.entry.checks.count_matches);
    assert_eq!(item.entry.checks.map_key_mismatches, 0);
    assert_eq!(item.entry.columns_not_loaded, ["Extra"]);
    assert_eq!(item.entry.element.as_ref().unwrap().stride, 0x30);
    assert_eq!(item.entry.containers[0].declared, 3);
    let never = inv.tables.iter().find(|t| t.name == "T_NEVER").unwrap();
    assert_eq!(never.status, Status::NotLoaded);
}

#[test]
fn repeats_inside_one_container_are_kept_and_counted() {
    let (mut m, _) = fixture();
    let (_, tables) = run(&mut m, &spec_text());
    let arr = &tables[1];
    assert_eq!(
        lines(arr),
        [
            r#"{"Id":1,"Code":9}"#,
            r#"{"Id":2,"Code":7}"#,
            r#"{"Id":2,"Code":7}"#
        ]
    );
    assert_eq!(arr.entry.checks.repeats_within_container, 1);
    assert_eq!(arr.entry.checks.rows_merged_across_containers, 0);
    assert_eq!(
        arr.entry.checks.duplicate_keys, 0,
        "an exact repeat is not a key conflict"
    );
    assert_eq!(arr.entry.status, Status::Extracted);
}

#[test]
fn rows_held_by_several_containers_are_merged_once() {
    let (mut m, _) = fixture();
    // An extra array of ITEM_S holding a copy of row Num 10 (as QUEST_MANAGER's arrays overlap its maps).
    let data = m.get(ITEM_MAP, 8);
    let map_data = u64::from_le_bytes(data.try_into().unwrap());
    let copy = m.alloc(0x20);
    let row10 = m.get(map_data + 0x30 * 2 + 8, 0x20);
    m.put(copy, &row10);
    m.array_header(GLOBALS + 0x300, copy, 1);
    let spec = spec_text().replace(
        &format!(
            "addresses = [{ITEM_MAP}]
key"
        ),
        &format!(
            "addresses = [{ITEM_MAP}]
arrays = [{}]
key",
            GLOBALS + 0x300
        ),
    );
    let (_, tables) = run(&mut m, &spec);
    let item = &tables[0];
    assert_eq!(item.rows.len(), 3);
    assert_eq!(item.entry.checks.rows_merged_across_containers, 1);
    assert_eq!(item.entry.checks.repeats_within_container, 0);
    assert_eq!(item.entry.status, Status::Extracted);
}

#[test]
fn an_empty_table_fails_unless_the_build_file_expects_it() {
    let (mut m, _) = fixture();
    m.array_header(ARR, 0, 0);
    let (_, tables) = run(&mut m, &spec_text());
    assert_eq!(tables[1].entry.status, Status::CheckFailed);
    let (mut m, _) = fixture();
    m.array_header(ARR, 0, 0);
    let spec = spec_text().replace(
        "name = \"T_ARR\"
",
        "name = \"T_ARR\"
expect_empty = true
",
    );
    let (_, tables) = run(&mut m, &spec);
    assert_eq!(tables[1].entry.status, Status::Empty);
}

#[test]
fn load_index_map_writes_the_key_and_drops_the_member_without_column() {
    let (mut m, _) = fixture();
    let (_, tables) = run(&mut m, &spec_text());
    let idx = &tables[2];
    assert_eq!(
        lines(idx),
        [
            r#"{"Description":"Warrior","_load_index":0}"#,
            r#"{"Description":"Rogue","_load_index":1}"#
        ]
    );
    assert_eq!(idx.entry.members_without_column, ["ClassType"]);
    assert_eq!(idx.entry.columns_not_loaded, ["Id"]);
    assert_eq!(idx.entry.status, Status::Extracted);
}

#[test]
fn map_key_that_disagrees_with_the_key_column_fails_the_check() {
    let (mut m, _) = fixture();
    let data = m.get(ITEM_MAP, 8);
    let data = u64::from_le_bytes(data.try_into().unwrap());
    m.put_i32(data, 99); // key of slot 0 no longer equals Num 30
    let (_, tables) = run(&mut m, &spec_text());
    assert_eq!(tables[0].entry.checks.map_key_mismatches, 1);
    assert_eq!(tables[0].entry.status, Status::CheckFailed);
}

#[test]
fn fstring_without_nul_is_an_error_that_names_the_address() {
    let (mut m, _) = fixture();
    let data = u64::from_le_bytes(m.get(ITEM_MAP, 8).try_into().unwrap());
    let sptr = u64::from_le_bytes(m.get(data + 16, 8).try_into().unwrap());
    m.put_u16(sptr + 10, b'x' as u16); // overwrite the NUL of "Gamma"
    let (_, tables) = run(&mut m, &spec_text());
    let e = &tables[0].entry;
    assert_eq!(e.status, Status::Error);
    assert!(
        e.error.as_ref().unwrap().contains(&format!("{sptr:#x}")),
        "{:?}",
        e.error
    );
    assert!(tables[0].rows.is_empty());
}

#[test]
fn pointer_outside_the_captured_memory_is_an_error_with_the_address() {
    let (mut m, _) = fixture();
    m.array_header(ARR, 0x7_0000_0000, 3);
    let (_, tables) = run(&mut m, &spec_text());
    let e = &tables[1].entry;
    assert_eq!(e.status, Status::Error);
    assert!(
        e.error.as_ref().unwrap().contains("0x700000000"),
        "{:?}",
        e.error
    );
}

#[test]
fn set_header_whose_bits_disagree_with_the_free_count_is_rejected() {
    let (mut m, _) = fixture();
    m.put_i32(ITEM_MAP + 52, 0); // says no free slot, but one bit is clear
    let (_, tables) = run(&mut m, &spec_text());
    assert_eq!(tables[0].entry.status, Status::Error);
}

#[test]
fn a_dump_of_another_module_build_is_refused() {
    let (mut m, _) = fixture();
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    let spec = BuildSpec::parse(
        &spec_text().replace(&format!("time_date_stamp = {STAMP}"), "time_date_stamp = 1"),
    )
    .unwrap();
    let err = extract_all(&dump, "t.dmp", &spec, &Schema::parse(SCHEMA).unwrap()).unwrap_err();
    assert!(err.to_string().contains("TimeDateStamp"), "{err}");
}

fn sharded(counter: i32, declared_excess: Option<u64>) -> Status {
    let (mut m, _) = fixture();
    // Two shards with one element each.
    for (shard, num) in [(0u64, 5i32), (200, 6)] {
        let data = m.alloc(0x30);
        m.put_i32(data, num);
        m.put_i32(data + 8, num);
        m.set_header(SHARDED + 80 * shard, data, &[true]);
    }
    m.put_i32(SHARDED + 0x5000, counter);
    let excess = declared_excess.map_or(String::new(), |n| {
        format!(
            "loader_counter_excess = {{ rows = {n}, reason = \"repeated keys\" }}
"
        )
    });
    let spec = format!(
        "{}
[[table]]
name = \"T_ITEM\"
container = \"sharded_map\"
struct = \"ITEM_S\"
addresses = [{SHARDED}]
key = [\"Num\"]
{excess}",
        build_header()
    );
    let (_, tables) = run(&mut m, &spec);
    let t = &tables[0];
    assert_eq!(t.rows.len(), 2);
    assert_eq!(
        t.entry.containers[0].loader_counter,
        Some(i64::from(counter))
    );
    assert_eq!(t.entry.containers[0].declared, 2);
    t.entry.status
}

#[test]
fn sharded_map_loader_counter_must_equal_the_rows_read() {
    assert_eq!(sharded(2, None), Status::Extracted);
    assert_eq!(
        sharded(3, None),
        Status::CheckFailed,
        "an undeclared difference fails"
    );
}

#[test]
fn a_declared_loader_counter_excess_must_match_exactly() {
    assert_eq!(sharded(3, Some(1)), Status::Extracted);
    assert_eq!(
        sharded(3, Some(2)),
        Status::CheckFailed,
        "no tolerance: 2 declared, 1 found"
    );
    assert_eq!(sharded(2, Some(1)), Status::CheckFailed);
}

#[test]
fn every_schema_table_must_be_configured_or_listed_as_unloaded() {
    let (mut m, _) = fixture();
    let spec = spec_text().replace(
        "[[unloaded]]\nname = \"T_NEVER\"\nevidence = \"no loader\"\n",
        "",
    );
    let (inv, _) = run(&mut m, &spec);
    let never = inv.tables.iter().find(|t| t.name == "T_NEVER").unwrap();
    assert_eq!(never.status, Status::Error);
}

/// A pointer just below the top of the address space: `ptr + offset` would overflow.
const TOP: u64 = 0xFFFF_FFFF_FFFF_FFF0;

#[test]
fn set_data_pointer_at_the_top_of_the_address_space_is_an_error_not_a_panic() {
    let (mut m, _) = fixture();
    m.set_header(ITEM_MAP, TOP, &[true, true]);
    let (_, tables) = run(&mut m, &spec_text());
    assert_eq!(tables[0].entry.status, Status::Error);
    assert!(
        tables[0]
            .entry
            .error
            .as_ref()
            .unwrap()
            .contains("0xfffffffffffffff0"),
        "{:?}",
        tables[0].entry.error
    );
}

#[test]
fn property_next_pointer_at_the_top_of_the_address_space_is_an_error_not_a_panic() {
    let (mut m, item) = fixture();
    let first = u64::from_le_bytes(m.get(item + 0x50, 8).try_into().unwrap());
    m.put_u64(first + 0x18, TOP);
    let (_, tables) = run(&mut m, &spec_text());
    assert_eq!(
        tables[0].entry.status,
        Status::Error,
        "{:?}",
        tables[0].entry
    );
}

#[test]
fn object_chunk_pointer_at_the_top_of_the_address_space_is_an_error_not_a_panic() {
    let (mut m, _) = fixture();
    m.finish();
    let chunks = u64::from_le_bytes(m.get(OBJECTS, 8).try_into().unwrap());
    m.put_u64(chunks, 0xFFFF_FFFF_FFFF_FFFC); // item + 8 overflows
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    let spec = BuildSpec::parse(&spec_text()).unwrap();
    let (_, tables) = extract_all(&dump, "t.dmp", &spec, &Schema::parse(SCHEMA).unwrap()).unwrap();
    assert!(
        tables.iter().all(|t| t.entry.status == Status::Error),
        "every struct lookup fails"
    );
}
