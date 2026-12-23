//! Data tables and object-held arrays (non-SQLite tables) from synthetic dumps.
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

fn extract(m: &mut Mem, tables: &str) -> Vec<ro_ramtables::extract::Extracted> {
    m.finish();
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("t.dmp");
    m.write(&path);
    let dump = Minidump::open(&path).unwrap();
    let mut spec = format!("{}{tables}", build_header());
    for t in ["T_ITEM", "T_ARR", "T_IDX", "T_NEVER"] {
        spec.push_str(&format!(
            "\n[[unloaded]]\nname = \"{t}\"\nevidence = \"test\"\n"
        ));
    }
    let spec = BuildSpec::parse(&spec).unwrap();
    extract_all(&dump, "t.dmp", &spec, &Schema::parse(SCHEMA).unwrap())
        .unwrap()
        .1
}

#[test]
fn datatable_rows_carry_the_row_name_and_all_reflected_members() {
    let mut m = Mem::new();
    let script = m.package("/Script/FrameForge");
    let row = m.script_struct(
        script,
        "Mask",
        0x28,
        8,
        &[
            P::Str("MaskName_2_FF3B10D74D83412E97421FB43B3F62FD", 8),
            P::Int("SliceIndex", 0x18),
            P::Bool("IsNeedUpdate", 0x20),
        ],
    );
    let game = m.package("/Game/UI/DT_Masks");
    let dt_class = m.class("DataTable", 0);
    let dt = m.object(0x80, dt_class, "DT_Masks", game);
    m.put_u64(dt + 0x28, row);
    // RowMap: 2 rows, element = FName + row pointer + hash (24 bytes).
    let elems = m.alloc(48);
    for (i, (name, mask, slice, flag)) in
        [("b", "B", 2, 0u8), ("a", "A", 1, 1u8)].iter().enumerate()
    {
        let r = m.alloc(0x28);
        m.put_fstring(r + 8, mask);
        m.put_i32(r + 0x18, *slice);
        m.put(r + 0x20, &[*flag]);
        let e = elems + 24 * i as u64;
        m.put_name(e, name);
        m.put_u64(e + 8, r);
    }
    m.set_header(dt + 0x30, elems, &[true, true]);
    let t = extract(
        &mut m,
        "\n[[table]]\nname = \"DT_Masks\"\nsqlite = false\ncontainer = \"datatable\"\nobject = \"/Game/UI/DT_Masks.DT_Masks\"\n",
    );
    let rows: Vec<String> = t[0].rows.iter().map(|r| r.to_json()).collect();
    assert_eq!(
        rows,
        [
            r#"{"_row_name":"a","MaskName":"A","SliceIndex":1,"IsNeedUpdate":true}"#,
            r#"{"_row_name":"b","MaskName":"B","SliceIndex":2,"IsNeedUpdate":false}"#
        ]
    );
    assert_eq!(t[0].entry.status, Status::Extracted);
}

#[test]
fn object_arrays_are_read_from_every_instance_of_the_class() {
    let mut m = Mem::new();
    let script = m.package("/Script/RiseOnline");
    let level = m.script_struct(
        script,
        "CareerLevelUP",
        0x10,
        8,
        &[P::Int("CraftLevel", 8), P::Name("CraftingGroup", 0)],
    );
    let base = m.uclass(
        script,
        "MMOCraftInfoLevel",
        0,
        0x40,
        &[P::ArrayOfStruct("ExpLevel", 0x30, level)],
    );
    let pkg = m.package("/Game/Career");
    let cdo = m.object(0x40, base, "Default__MMOCraftInfoLevel", script);
    let _ = cdo;
    for (asset, levels) in [
        ("Mining", vec![(1, "Novice"), (2, "Novice")]),
        ("Cooking", vec![(1, "Çırak")]),
    ] {
        let o = m.object(0x40, base, asset, pkg);
        let data = m.alloc(0x10 * levels.len() as u64);
        for (i, (lv, group)) in levels.iter().enumerate() {
            m.put_name(data + 0x10 * i as u64, group);
            m.put_i32(data + 0x10 * i as u64 + 8, *lv);
        }
        m.array_header(o + 0x30, data, levels.len() as i32);
    }
    let t = extract(
        &mut m,
        "\n[[table]]\nname = \"Career\"\nsqlite = false\ncontainer = \"object_array\"\nclass = \"MMOCraftInfoLevel\"\nproperty = \"ExpLevel\"\n",
    );
    let rows: Vec<String> = t[0].rows.iter().map(|r| r.to_json()).collect();
    assert_eq!(
        rows,
        [
            r#"{"_object":"/Game/Career.Cooking","_index":0,"CraftLevel":1,"CraftingGroup":"Çırak"}"#,
            r#"{"_object":"/Game/Career.Mining","_index":0,"CraftLevel":1,"CraftingGroup":"Novice"}"#,
            r#"{"_object":"/Game/Career.Mining","_index":1,"CraftLevel":2,"CraftingGroup":"Novice"}"#
        ]
    );
    assert_eq!(
        t[0].entry.containers.len(),
        2,
        "the class default object is skipped"
    );
    assert_eq!(t[0].entry.status, Status::Extracted);
}

/// One data table row with Text, Enum8, Int64, Double, Object and SoftObject members.
fn typed_table(text_data: Option<u64>) -> Vec<ro_ramtables::extract::Extracted> {
    let mut m = Mem::new();
    let script = m.package("/Script/RiseOnline");
    let row = m.script_struct(
        script,
        "Typed",
        0x60,
        8,
        &[
            P::Text("Title", 0x08),
            P::Enum8("Race", 0x18),
            P::Int64("MaxXp", 0x20),
            P::Double("Scale", 0x28),
            P::Object("Icon", 0x30),
            P::SoftObject("Mesh", 0x38),
        ],
    );
    let game = m.package("/Game/UI/DT_Typed");
    let tex_pkg = m.package("/Game/Textures/T_Icon");
    let tex_class = m.class("Texture2D", 0);
    let tex = m.object(0x40, tex_class, "T_Icon", tex_pkg);
    let sub = m.object(0x40, tex_class, "Mip0", tex);
    let dt_class = m.class("DataTable", 0);
    let dt = m.object(0x80, dt_class, "DT_Typed", game);
    m.put_u64(dt + 0x28, row);
    let r = m.alloc(0x60);
    match text_data {
        Some(p) => m.put_u64(r + 0x08, p),
        None => m.put_ftext(r + 0x08, "Anti-Aliasing"),
    }
    m.put(r + 0x18, &[3]);
    m.put_u64(r + 0x20, 8_787_513_576);
    m.put(r + 0x28, &0.1f64.to_le_bytes());
    m.put_u64(r + 0x30, sub);
    m.put_name(r + 0x38 + 8, "/Game/Meshes/SM_Sword");
    m.put_name(r + 0x38 + 16, "SM_Sword");
    let elems = m.alloc(24);
    m.put_name(elems, "row1");
    m.put_u64(elems + 8, r);
    m.set_header(dt + 0x30, elems, &[true]);
    extract(
        &mut m,
        "
[[table]]
name = \"DT_Typed\"
sqlite = false
container = \"datatable\"
object = \"/Game/UI/DT_Typed.DT_Typed\"
",
    )
}

#[test]
fn text_enum_int64_double_object_and_soft_object_members_are_decoded() {
    let t = typed_table(None);
    assert_eq!(t[0].entry.status, Status::Extracted, "{:?}", t[0].entry);
    assert_eq!(
        t[0].rows[0].to_json(),
        r#"{"_row_name":"row1","Title":"Anti-Aliasing","Race":3,"MaxXp":8787513576,"Scale":0.1,"Icon":"/Game/Textures/T_Icon.T_Icon:Mip0","Mesh":"/Game/Meshes/SM_Sword.SM_Sword"}"#
    );
}

#[test]
fn text_data_pointer_at_the_top_of_the_address_space_is_an_error_not_a_panic() {
    let t = typed_table(Some(0xFFFF_FFFF_FFFF_FFF0));
    assert_eq!(t[0].entry.status, Status::Error);
}
