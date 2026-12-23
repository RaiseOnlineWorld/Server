//! Extractor `pak_data_asset` (`docs/data/profession-sources.md` section 3) on small hand-written
//! records, through fixture mappings: row and array mode, native class defaults, the value decoding,
//! the dropped list and the refusals. No database.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use common::{Fixture, parse};
use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::source::{IdMaps, SourceFacts, read_table};

const FILE: &str = "data/assets/pak_data_assets.jsonl";

/// Row mode: every member kind, defaults, an enum, a reference, a text, a soft path, 0 as NULL.
const ROW_MAPPING: &str = r#"
target = "content.thing_asset"
kind = "imported"
status = "verified"
basis = "fixture"
key = ["thing_asset"]

[[source]]
file = "data/assets/pak_data_assets.jsonl"
no_table_reason = "fixture"
extractor = "pak_data_asset"
params = { class = "ThingAsset", fields = "Count=0|Active=true|Kind=0|Career=null|Label=|Icon=|ItemNum=0|Rate=1", enum_fields = "Kind", zero_is_null = "ItemNum", drop = "Notes|Hidden=client texts", child = "Elements|Extras" }

[[column]]
target = "thing_asset"
source = "_asset"
ty = "text"

[[column]]
target = "count"
source = "Count"
ty = "integer"

[[column]]
target = "active"
source = "Active"
ty = "boolean"

[[column]]
target = "kind"
source = "Kind"
ty = "smallint"
enum = "CraftSytemType"

[[column]]
target = "career"
source = "Career"
ty = "text"
nullable = true

[[column]]
target = "label"
source = "Label"
ty = "text"

[[column]]
target = "icon"
source = "Icon"
ty = "text"

[[column]]
target = "item_id"
source = "ItemNum"
ty = "integer"
nullable = true

[[column]]
target = "rate"
source = "Rate"
ty = "real"
"#;

/// Array mode over two arrays, with struct members expanded by `RuneDetails.*`.
const ELEMENT_MAPPING: &str = r#"
target = "content.thing_element"
kind = "imported"
status = "verified"
basis = "fixture"
key = ["thing_asset", "list", "position"]

[[source]]
file = "data/assets/pak_data_assets.jsonl"
no_table_reason = "fixture"
extractor = "pak_data_asset"
params = { class = "ThingAsset", fields = "Count=0|Active=true|Kind=0|Career=null|Label=|Icon=|ItemNum=0|Rate=1", array = "Elements|Extras", element_fields = "ItemNum=0|Amount=1|RuneDetails.*=default", zero_is_null = "[].ItemNum", enum_fields = "[].RuneDetails.Slot*.SlotType|[].RuneDetails.Slot*.LimitedSlot|[].RuneDetails.Slot*.RuinFlag", drop = "Notes|Hidden=client texts;[].bFlag=meaning unresolved" }

[[column]]
target = "thing_asset"
source = "_asset"
ty = "text"

[[column]]
target = "list"
source = "_array"
ty = "text"

[[column]]
target = "position"
source = "_index"
ty = "smallint"

[[column]]
target = "item_id"
source = "ItemNum"
ty = "integer"
nullable = true

[[column]]
target = "amount"
source = "Amount"
ty = "integer"
"#;

/// The 28 rune columns the element mapping needs (`RuneDetails.*`).
fn rune_columns() -> String {
    let mut text = String::new();
    for slot in 1..=4 {
        for (member, ty) in [
            ("isSlotEmpty", "boolean"),
            ("isSlotOpen", "boolean"),
            ("SlotType", "smallint"),
            ("SlotValue", "integer"),
            ("LimitedSlot", "smallint"),
            ("RuinFlag", "smallint"),
            ("RuinExpirationTime", "integer"),
        ] {
            text.push_str(&format!(
                "\n[[column]]\ntarget = \"rune{slot}_{}\"\nsource = \"RuneDetails.Slot{slot}.{member}\"\nty = \"{ty}\"\n",
                member.to_lowercase()
            ));
        }
    }
    text
}

fn text(value: &str) -> String {
    format!(r#"{{"Namespace":"","Key":"K","SourceString":"{value}","LocalizedString":"{value}"}}"#)
}

fn runes(slot_type: &str) -> String {
    let slot = format!(
        r#"{{"isSlotEmpty":true,"isSlotOpen":false,"SlotType":"{slot_type}","SlotValue":5,"LimitedSlot":"ERuinLimitedSlotType::LeftRing","RuinFlag":"ERuinFlagType::None","RuinExpirationTime":0}}"#
    );
    format!(r#"{{"Slot1":{slot},"Slot2":{slot},"Slot3":{slot},"Slot4":{slot}}}"#)
}

fn record(name: &str, properties: &str) -> String {
    format!(
        r#"{{"path":"RiseOnline/Content/T/{name}.uasset","exports":[{{"Type":"ThingAsset","Name":"{name}","Flags":"RF_Public","Class":"UScriptClass'ThingAsset'","Package":"/Game/T/{name}","Properties":{{{properties}}}}}]}}"#
    )
}

/// Asset B stores everything, asset A nothing (no `Properties` at all), plus a widget package.
fn records() -> Vec<String> {
    let b = format!(
        r#""Count":7,"Active":false,"Kind":"CraftSytemType::Alchemy","Career":{{"ObjectName":"MMOCraftInfoLevel'Alchemy'","ObjectPath":"/Game/C/Alchemy.0"}},"Label":{},"Icon":{{"AssetPathName":"/Game/I/X.X","SubPathString":""}},"ItemNum":0,"Rate":2.5,"Notes":{},"Elements":[{{"ItemNum":650011010,"Amount":3,"bFlag":1,"RuneDetails":{}}},{{"ItemNum":0}}],"Extras":[{{"Amount":2}}]"#,
        text("Thing B"),
        text("note"),
        runes("ERuinType::HPBONUS")
    );
    let a = r#"{"path":"RiseOnline/Content/T/A.uasset","exports":[{"Type":"ThingAsset","Name":"A","Flags":"RF_Public","Class":"UScriptClass'ThingAsset'","Package":"/Game/T/A"}]}"#;
    let widget = r#"{"path":"RiseOnline/Content/T/W.uasset","exports":[{"Type":"Image","Name":"I","Anything":[1,2]}]}"#;
    // B before A in the file: the output follows the byte order of the object paths
    vec![widget.to_owned(), record("B", &b), a.to_owned()]
}

fn fixture(records: &[String]) -> Fixture {
    let mut fixture = Fixture::new();
    let mut content = records.join("\n");
    content.push('\n');
    fixture.file(FILE, content);
    fixture
}

fn read(
    fixture: &Fixture,
    mapping_text: &str,
) -> Result<(Vec<Vec<String>>, SourceFacts), ImportError> {
    let registry = ExtractorRegistry::builtin();
    let mapping = parse(mapping_text, &registry);
    let mut rows = Vec::new();
    let facts = read_table(
        &mapping,
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(
                mapping
                    .columns
                    .iter()
                    .zip(&row)
                    .map(|(c, cell)| format!("{}={cell}", c.target))
                    .collect(),
            );
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

fn element_mapping() -> String {
    format!("{ELEMENT_MAPPING}{}", rune_columns())
}

fn strings(values: &[&str]) -> Vec<String> {
    values.iter().map(|v| (*v).to_owned()).collect()
}

#[test]
fn row_mode_decodes_values_and_fills_the_native_defaults() {
    let (rows, facts) = read(&fixture(&records()), ROW_MAPPING).unwrap();
    assert_eq!(
        rows,
        [
            // A stores nothing: every member takes its default
            strings(&[
                "thing_asset=/Game/T/A.A",
                "count=0",
                "active=true",
                "kind=0",
                "career=NULL",
                "label=",
                "icon=",
                "item_id=NULL",
                "rate=1",
            ]),
            strings(&[
                "thing_asset=/Game/T/B.B",
                "count=7",
                "active=false",
                "kind=8",
                "career=/Game/C/Alchemy.Alchemy",
                "label=Thing B",
                "icon=/Game/I/X.X",
                "item_id=NULL",
                "rate=2.5",
            ]),
        ]
    );
    let dropped: Vec<(String, &str, u64)> = facts
        .dropped
        .iter()
        .map(|d| (d.path.clone(), d.reason, d.count))
        .collect();
    let has = |path: &str, count: u64| {
        assert!(
            dropped.iter().any(|(p, _, c)| p == path && *c == count),
            "{path} x{count} not in {dropped:?}"
        );
    };
    has("exports[*]", 1);
    has("exports[*].Flags", 2);
    has("exports[*].Properties.Notes", 1);
    has("exports[*].Properties.Elements", 1);
    has("exports[*].Properties.Label.LocalizedString", 1);
    has("exports[*].Properties.Career.ObjectName", 1);
    assert!(
        dropped
            .iter()
            .any(|(p, r, _)| p == "exports[*].Properties.Notes" && *r == "client texts")
    );
}

#[test]
fn array_mode_explodes_every_listed_array_with_element_defaults() {
    let (rows, _) = read(&fixture(&records()), &element_mapping()).unwrap();
    let short: Vec<Vec<String>> = rows.iter().map(|r| r[..5].to_vec()).collect();
    assert_eq!(
        short,
        [
            strings(&[
                "thing_asset=/Game/T/B.B",
                "list=Elements",
                "position=0",
                "item_id=650011010",
                "amount=3",
            ]),
            // ItemNum 0 -> NULL; Amount absent -> its element default 1
            strings(&[
                "thing_asset=/Game/T/B.B",
                "list=Elements",
                "position=1",
                "item_id=NULL",
                "amount=1",
            ]),
            strings(&[
                "thing_asset=/Game/T/B.B",
                "list=Extras",
                "position=0",
                "item_id=NULL",
                "amount=2",
            ]),
        ]
    );
    // stored runes decoded (ERuinType::HPBONUS 3, ERuinLimitedSlotType::LeftRing 5), absent ones default
    assert_eq!(
        rows[0][5..12],
        strings(&[
            "rune1_isslotempty=true",
            "rune1_isslotopen=false",
            "rune1_slottype=3",
            "rune1_slotvalue=5",
            "rune1_limitedslot=5",
            "rune1_ruinflag=0",
            "rune1_ruinexpirationtime=0",
        ])[..]
    );
    assert_eq!(
        rows[1][5..8],
        strings(&[
            "rune1_isslotempty=false",
            "rune1_isslotopen=false",
            "rune1_slottype=0"
        ])[..]
    );
}

/// The error text of reading `records` with `mapping`.
fn refusal(records: &[String], mapping: &str) -> String {
    match read(&fixture(records), mapping) {
        Ok((rows, _)) => panic!("accepted {} rows", rows.len()),
        Err(e) => e.to_string(),
    }
}

fn with_b(properties: &str) -> Vec<String> {
    vec![record("B", properties)]
}

#[test]
fn a_member_that_no_parameter_names_is_refused() {
    let error = refusal(&with_b(r#""Count":1,"Weight":3"#), ROW_MAPPING);
    assert!(error.contains("Weight"), "{error}");
    let error = refusal(
        &with_b(r#""Elements":[{"ItemNum":1,"Colour":2}]"#),
        &element_mapping(),
    );
    assert!(error.contains("Colour"), "{error}");
    // an array that is neither exploded, a child nor dropped
    let error = refusal(&with_b(r#""Others":[1]"#), ROW_MAPPING);
    assert!(error.contains("Others"), "{error}");
}

#[test]
fn enum_members_must_be_declared_and_known() {
    let error = refusal(&with_b(r#""Label":"CraftSytemType::Alchemy""#), ROW_MAPPING);
    assert!(error.contains("enum_fields"), "{error}");
    let error = refusal(&with_b(r#""Kind":"CraftSytemType::Painting""#), ROW_MAPPING);
    assert!(error.contains("Painting"), "{error}");
    let error = refusal(&with_b(r#""Kind":3"#), ROW_MAPPING);
    assert!(error.contains("not an enum member"), "{error}");
}

#[test]
fn texts_references_and_paths_of_unknown_shape_are_refused() {
    let error = refusal(
        &with_b(r#""Label":{"Namespace":"","Key":"K","SourceString":"a","LocalizedString":"b"}"#),
        ROW_MAPPING,
    );
    assert!(error.contains("differs from SourceString"), "{error}");
    let error = refusal(
        &with_b(r#""Icon":{"AssetPathName":"/Game/I/X.X","SubPathString":"Sub"}"#),
        ROW_MAPPING,
    );
    assert!(error.contains("sub path"), "{error}");
    let error = refusal(
        &with_b(
            r#""Career":{"ObjectName":"MMOCraftInfoLevel'Alchemy'","ObjectPath":"/Game/C/Alchemy"}"#,
        ),
        ROW_MAPPING,
    );
    assert!(error.contains("<package>.<index>"), "{error}");
    let error = refusal(&with_b(r#""Label":{"TableId":"T","Key":"K"}"#), ROW_MAPPING);
    assert!(error.contains("unknown reference or text shape"), "{error}");
}

#[test]
fn a_path_twice_or_no_asset_of_the_class_is_refused() {
    let twice = vec![record("B", r#""Count":1"#), record("B", r#""Count":2"#)];
    let error = refusal(&twice, ROW_MAPPING);
    assert!(error.contains("occurs twice"), "{error}");
    let widget = vec![records()[0].clone()];
    let error = refusal(&widget, ROW_MAPPING);
    assert!(error.contains("no export of the class"), "{error}");
}
