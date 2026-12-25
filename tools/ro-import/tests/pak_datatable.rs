//! Extractor `pak_datatable` (`docs/data/pak-datatable-extractor.md`) on small hand-written DataTable
//! records, read through test mappings: row mode, array mode, several tables, the value shapes, the
//! dropped list and the refusals. No database.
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

const FILE: &str = "data/database/pak_mmo_datatables.jsonl";
const GATE: &str = "/Game/MMO/DataTables/T/DT_Gate";

fn record(path: &str, row_struct: &str, rows: &str) -> String {
    let name = path.rsplit('/').next().unwrap();
    let pak = path.strip_prefix("/Game/").unwrap();
    format!(
        r#"{{"path":"RiseOnline/Content/{pak}.uasset","exports":[{{"Type":"DataTable","Name":"{name}","Flags":"RF_Public","Class":"UScriptClass'DataTable'","Package":"{path}","Properties":{{"RowStruct":{{"ObjectName":"Class'{row_struct}'","ObjectPath":"/Script/RiseOnline"}}}},"Rows":{{{rows}}}}}]}}"#
    )
}

fn text(value: &str) -> String {
    format!(r#"{{"Namespace":"","Key":"K1","SourceString":"{value}","LocalizedString":"{value}"}}"#)
}

/// Row `A` of the gate table: every value shape.
fn gate_row_a() -> String {
    format!(
        r#""A":{{"Name":"A","Level":7000,"Cost":10000,"Speed":900.5,"Info":{},"Note":{{"CultureInvariantString":null}},"Image":{{"ObjectName":"Texture2D'img_1'","ObjectPath":"/Game/Maps/img_1.0"}},"Icon":{{"AssetPathName":"/Game/Icons/I.I_C","SubPathString":""}},"Town":null,"Race":"ClassRace::Human_Mage_Male","Pos":{{"X":1.0,"Y":2.5,"Z":0.0}},"Ui":{{"Text":"x","Big":[1,2]}},"Items":[{{"ItemNum":11,"Amount":2,"Hex":"FF"}},{{"ItemNum":12,"Amount":3,"Hex":"00"}}],"Ids":[5,6,7],"Bonus":[{{"BonusType":"ERuinType::ACBONUS","BonusValue":4}}],"Done":false}}"#,
        text("Info A")
    )
}

fn gate_row_b() -> String {
    format!(
        r#""B":{{"Name":"B","Level":0,"Cost":5,"Speed":1.0,"Info":{},"Note":{{"CultureInvariantString":"n"}},"Image":null,"Icon":{{"AssetPathName":"","SubPathString":""}},"Town":null,"Race":"ClassRace::Human_Warrior_Female","Pos":{{"X":0.0,"Y":0.0,"Z":0.0}},"Ui":{{"Text":"y","Big":[]}},"Items":[],"Ids":[8],"Bonus":[],"Done":true}}"#,
        text("Info B")
    )
}

fn morph(name: &str, rows: &str) -> String {
    record(&format!("/Game/MMO/DataTables/T/{name}"), "MorphRow", rows)
}

/// The gate table, another table, and two morph tables.
fn records() -> Vec<String> {
    vec![
        record(
            "/Game/MMO/DataTables/T/DT_Other",
            "OtherRow",
            r#""1":{"Whatever":{"x":[1,2]}}"#,
        ),
        record(
            GATE,
            "GateRow",
            &format!("{},{}", gate_row_a(), gate_row_b()),
        ),
        morph(
            "DT_Morph_01",
            r#""Ankle_Tone":{"MinValue":-1.0},"Abdomen_Depth":{"MinValue":-2.0}"#,
        ),
        morph("DT_Morph_00", r#""Body_Size":{"MinValue":0.5}"#),
    ]
}

fn fixture(records: &[String]) -> Fixture {
    let mut fixture = Fixture::new();
    let mut text = records.join("\n");
    text.push('\n');
    fixture.file(FILE, text);
    fixture
}

const GATE_PARAMS: &str = r#"path = "/Game/MMO/DataTables/T/DT_Gate", row_struct = "GateRow", key_field = "Name", enum_fields = "Race", assert_default = "Town", child = "Items|Ids|Bonus", drop = "Ui=window texts, client UI only;Image|Icon=pictures""#;

/// The row-mode columns of the gate table: source key and type.
const GATE_COLUMNS: &[(&str, &str)] = &[
    ("_row", "text"),
    ("Level", "integer"),
    ("Cost", "bigint"),
    ("Speed", "real"),
    ("Info", "text"),
    ("Note", "text"),
    ("Race", "smallint"),
    ("Pos.X", "double precision"),
    ("Pos.Y", "double precision"),
    ("Pos.Z", "double precision"),
    ("Done", "boolean"),
];

/// Output fields that make up the key of a test mapping when they lead its column list.
const KEY_FIELDS: [&str; 4] = ["_row", "_table", "_array", "_index"];

/// A mapping of `content.pak_row` with one block `params` and one column per (source key, type); the
/// leading `KEY_FIELDS` columns are the key, the others are nullable.
fn mapping_text(params: &str, columns: &[(&str, &str)]) -> String {
    let key_len = columns
        .iter()
        .take_while(|(source, _)| KEY_FIELDS.contains(source))
        .count();
    let key = (0..key_len)
        .map(|n| format!("\"c{n}\""))
        .collect::<Vec<_>>()
        .join(", ");
    let mut text = format!(
        "target = \"content.pak_row\"\nkind = \"imported\"\nstatus = \"verified\"\nbasis = \"test\"\nkey = [{key}]\n\n[[source]]\nfile = \"{FILE}\"\nno_table_reason = \"test\"\nextractor = \"pak_datatable\"\nparams = {{ {params} }}\n"
    );
    for (n, (source, ty)) in columns.iter().enumerate() {
        let nullable = if n < key_len { "" } else { "nullable = true\n" };
        text.push_str(&format!(
            "\n[[column]]\ntarget = \"c{n}\"\nsource = \"{source}\"\nty = \"{ty}\"\n{nullable}"
        ));
    }
    text
}

/// Reads the rows of `params` from `records`, each cell as text.
fn read(
    records: &[String],
    params: &str,
    columns: &[(&str, &str)],
) -> Result<(Vec<Vec<String>>, SourceFacts), ImportError> {
    let registry = ExtractorRegistry::builtin();
    let mapping = parse(&mapping_text(params, columns), &registry);
    let mut rows = Vec::new();
    let facts = read_table(
        &mapping,
        &fixture(records).snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(row.iter().map(ToString::to_string).collect());
            Ok(())
        },
    )?;
    Ok((rows, facts))
}

fn strings(rows: &[&[&str]]) -> Vec<Vec<String>> {
    rows.iter()
        .map(|row| row.iter().map(|v| (*v).to_owned()).collect())
        .collect()
}

/// The error of reading the gate table in row mode after `change` of the records.
fn refusal(params: &str, change: impl Fn(&str) -> String) -> String {
    let records: Vec<String> = records().iter().map(|r| change(r)).collect();
    match read(&records, params, GATE_COLUMNS) {
        Err(error) => error.to_string(),
        Ok((rows, _)) => panic!("accepted: {rows:?}"),
    }
}

#[test]
fn row_mode_gives_one_row_per_table_row_with_every_value_shape_decoded() {
    let (rows, facts) = read(&records(), GATE_PARAMS, GATE_COLUMNS).unwrap();
    assert_eq!(
        rows,
        strings(&[
            &[
                "A", "7000", "10000", "900.5", "Info A", "", "5", "1", "2.5", "0", "false"
            ],
            &[
                "B", "0", "5", "1", "Info B", "n", "0", "0", "0", "0", "true"
            ],
        ])
    );
    assert_eq!(facts.rows, 2);
}

#[test]
fn references_and_soft_paths_become_their_object_paths() {
    let params = GATE_PARAMS.replace(";Image|Icon=pictures", "");
    let mut columns = GATE_COLUMNS.to_vec();
    columns.extend([("Image", "text"), ("Icon", "text")]);
    let (rows, _) = read(&records(), &params, &columns).unwrap();
    let pictures: Vec<(&str, &str)> = rows
        .iter()
        .map(|r| (r[11].as_str(), r[12].as_str()))
        .collect();
    assert_eq!(
        pictures,
        [
            ("/Game/Maps/img_1.img_1", "/Game/Icons/I.I_C"),
            ("NULL", "")
        ]
    );
}

#[test]
fn array_mode_explodes_struct_elements_with_parents_and_positions() {
    let params = r#"path = "/Game/MMO/DataTables/T/DT_Gate", row_struct = "GateRow", key_field = "Name", enum_fields = "Race", assert_default = "Town", array = "Items", parent = "Level", child = "Ids|Bonus", drop = "Ui|Image|Icon|Cost|Speed|Info|Note|Race|Pos|Done=parent columns;[].Hex=computed by the exporter""#;
    let columns = [
        ("_row", "text"),
        ("_array", "text"),
        ("_index", "integer"),
        ("^Level", "integer"),
        ("ItemNum", "integer"),
        ("Amount", "integer"),
    ];
    let (rows, facts) = read(&records(), params, &columns).unwrap();
    assert_eq!(
        rows,
        strings(&[
            &["A", "Items", "0", "7000", "11", "2"],
            &["A", "Items", "1", "7000", "12", "3"],
        ])
    );
    let hex = facts
        .dropped
        .iter()
        .find(|d| d.path.ends_with("Hex"))
        .unwrap();
    assert_eq!((hex.reason, hex.count), ("computed by the exporter", 2));
}

#[test]
fn scalar_and_enum_elements_go_to_value() {
    let base = r#"path = "/Game/MMO/DataTables/T/DT_Gate", row_struct = "GateRow", key_field = "Name", assert_default = "Town", drop = "Ui|Image|Icon|Level|Cost|Speed|Info|Note|Race|Pos|Done=parent columns""#;
    let ids = base.replace("drop =", r#"array = "Ids", child = "Items|Bonus", drop ="#);
    let (rows, _) = read(
        &records(),
        &ids,
        &[
            ("_row", "text"),
            ("_array", "text"),
            ("_index", "integer"),
            ("_value", "integer"),
        ],
    )
    .unwrap();
    let ids: Vec<String> = rows.iter().map(|r| r.join(" ")).collect();
    assert_eq!(ids, ["A Ids 0 5", "A Ids 1 6", "A Ids 2 7", "B Ids 0 8"]);
    let bonus = base.replace(
        "drop =",
        r#"array = "Bonus", child = "Items|Ids", enum_fields = "[].BonusType", drop ="#,
    );
    let (rows, _) = read(
        &records(),
        &bonus,
        &[
            ("_row", "text"),
            ("_array", "text"),
            ("_index", "integer"),
            ("BonusType", "smallint"),
            ("BonusValue", "integer"),
        ],
    )
    .unwrap();
    assert_eq!(rows, strings(&[&["A", "Bonus", "0", "2", "4"]]));
}

#[test]
fn several_tables_are_read_in_parameter_order_with_table_name_and_row_enum() {
    let params = r#"path = "/Game/MMO/DataTables/T/DT_Morph_00|/Game/MMO/DataTables/T/DT_Morph_01", row_struct = "MorphRow", row_enum = "EMorfKey""#;
    let columns = [
        ("_row", "text"),
        ("_table", "text"),
        ("_row_enum", "smallint"),
        ("MinValue", "real"),
    ];
    let (rows, _) = read(&records(), params, &columns).unwrap();
    let rows: Vec<String> = rows.iter().map(|r| r.join(" ")).collect();
    assert_eq!(
        rows,
        [
            "Body_Size DT_Morph_00 7 0.5",
            "Ankle_Tone DT_Morph_01 1 -1",
            "Abdomen_Depth DT_Morph_01 0 -2"
        ]
    );
}

#[test]
fn the_dropped_list_names_dropped_asserted_child_and_other_tables() {
    let (_, facts) = read(&records(), GATE_PARAMS, GATE_COLUMNS).unwrap();
    let dropped: Vec<(String, &str, u64)> = facts
        .dropped
        .iter()
        .map(|d| (d.path.clone(), d.reason, d.count))
        .collect();
    let has = |path: &str, reason: &str, count: u64| {
        assert!(
            dropped
                .iter()
                .any(|(p, r, c)| p == path && *r == reason && *c == count),
            "{path} {reason} {count}: {dropped:#?}"
        );
    };
    has(
        "$",
        "another DataTable of the file; whole record, not parsed",
        3,
    );
    has("exports[*].Rows.*.Ui", "window texts, client UI only", 2);
    has("exports[*].Rows.*.Image", "pictures", 2);
    has("exports[*].Rows.*.Town", "default in every row; checked", 2);
    has(
        "exports[*].Rows.*.Items",
        "exploded by another block of this mapping",
        2,
    );
    has(
        "exports[*].Rows.*.Info.Key",
        "localization namespace and key of a text; the client translates itself",
        2,
    );
    has(
        "exports[*].Rows.*.Info.LocalizedString",
        "equal to SourceString (checked for every text)",
        2,
    );
}

/// `skip_rows`: a placeholder row gives no output row, whatever it holds, and is on the dropped list.
#[test]
fn a_skipped_row_is_dropped_with_its_reason() {
    let params = format!(r#"{GATE_PARAMS}, skip_rows = "B=empty row""#);
    // Nothing in the skipped row is decoded: a value no other row may have does not matter.
    let broken = |r: &str| r.replace("ClassRace::Human_Warrior_Female", "NoEnum::X");
    let records: Vec<String> = records().iter().map(|r| broken(r)).collect();
    assert!(read(&records, GATE_PARAMS, GATE_COLUMNS).is_err());
    let (rows, facts) = read(&records, &params, GATE_COLUMNS).unwrap();
    assert_eq!(
        rows.iter().map(|row| row[0].as_str()).collect::<Vec<_>>(),
        ["A"]
    );
    assert!(
        facts
            .dropped
            .iter()
            .any(|d| d.path.starts_with("exports[*].Rows.B") && d.reason == "empty row"),
        "{:#?}",
        facts.dropped.iter().map(|d| &d.path).collect::<Vec<_>>()
    );
    // A row that is gone, and a group without a reason.
    let same = |r: &str| r.to_owned();
    let gone = refusal(&params.replace("\"B=", "\"C="), same);
    assert!(gone.contains("skip_rows `C`"), "{gone}");
    let bare = refusal(&params.replace("\"B=empty row", "\"B"), same);
    assert!(bare.contains("skip_rows group without reason"), "{bare}");
}

#[test]
fn values_and_parameters_the_extractor_cannot_handle_are_refused() {
    let same = |r: &str| r.to_owned();
    let cases: Vec<(&str, String, &str)> = vec![
        (
            "another row struct",
            refusal(&GATE_PARAMS.replace("GateRow", "GateRowX"), same),
            "row struct Class'GateRow', expected `GateRowX`",
        ),
        (
            "a table that is not in the file",
            refusal(&GATE_PARAMS.replace("DT_Gate", "DT_Nope"), same),
            "no DataTable /Game/MMO/DataTables/T/DT_Nope",
        ),
        (
            "a drop group without reason",
            refusal(
                &GATE_PARAMS.replace(";Image|Icon=pictures", ";Image|Icon"),
                same,
            ),
            "drop group without reason",
        ),
        (
            "a declared path that matches nothing",
            refusal(&GATE_PARAMS.replace("Town", "Town|Nope"), same),
            "param path matches nothing in the selected tables: assert_default `Nope`",
        ),
        (
            "a key field that differs from the row key",
            refusal(GATE_PARAMS, |r| {
                r.replace(r#""Name":"B""#, r#""Name":"Bx""#)
            }),
            "key_field `Name` = `Bx` differs from the row key `B`",
        ),
        (
            "a value that is not the asserted default",
            refusal(GATE_PARAMS, |r| {
                r.replacen(r#""Town":null"#, r#""Town":"x""#, 1)
            }),
            "assert_default `Town`",
        ),
        (
            "an undeclared enum-shaped string",
            refusal(&GATE_PARAMS.replace("enum_fields = \"Race\", ", ""), same),
            "string with `::` outside enum_fields: `ClassRace::Human_Mage_Male`",
        ),
        (
            "bit flags in an enum field",
            refusal(GATE_PARAMS, |r| {
                r.replace(
                    "\"ClassRace::Human_Mage_Male\"",
                    "\"ClassRace::A | ClassRace::B\"",
                )
            }),
            "bit flags are not supported",
        ),
        (
            "an unknown enum member",
            refusal(GATE_PARAMS, |r| r.replace("Human_Mage_Male", "Elf")),
            "ClassRace::Elf",
        ),
        (
            "a localized text that differs",
            refusal(GATE_PARAMS, |r| {
                r.replacen(
                    r#""LocalizedString":"Info A""#,
                    r#""LocalizedString":"Bilgi""#,
                    1,
                )
            }),
            "LocalizedString differs from SourceString",
        ),
        (
            "a string-table text",
            refusal(GATE_PARAMS, |r| {
                r.replace(
                    r#""Note":{"CultureInvariantString":null}"#,
                    r#""Note":{"TableId":"T","Key":"k"}"#,
                )
            }),
            "unknown reference/text shape",
        ),
        (
            "a soft path with a sub path",
            refusal(
                &GATE_PARAMS.replace(";Image|Icon=pictures", ";Image=pictures"),
                |r| {
                    r.replace(
                        r#"I.I_C","SubPathString":"""#,
                        r#"I.I_C","SubPathString":"x""#,
                    )
                },
            ),
            "SubPathString is not empty",
        ),
        (
            "an array that is not handled",
            refusal(&GATE_PARAMS.replace("Items|Ids|Bonus", "Items|Bonus"), same),
            "array Ids is not exploded, dropped, asserted default or child",
        ),
        (
            "a member name reserved for output fields",
            refusal(GATE_PARAMS, |r| {
                r.replace(r#""Done":false"#, r#""Done":false,"_x":1"#)
            }),
            "struct member name `_x` is reserved",
        ),
        (
            "a DataTable path twice in the file",
            {
                let mut twice = records();
                twice.push(twice[1].clone());
                match read(&twice, GATE_PARAMS, GATE_COLUMNS) {
                    Err(e) => e.to_string(),
                    Ok(_) => panic!("accepted"),
                }
            },
            "occurs twice; the file must hold one record per path",
        ),
        (
            "a record of another shape",
            refusal(GATE_PARAMS, |r| {
                if r.contains(r#""Name":"DT_Gate""#) {
                    r#"{"path":"RiseOnline/Content/MMO/DataTables/T/DT_Gate.uasset","error":"failed"}"#
                        .to_owned()
                } else {
                    r.to_owned()
                }
            }),
            "a record must have exactly the keys path and exports",
        ),
        (
            "a parent without array mode",
            refusal(&format!("{GATE_PARAMS}, parent = \"Level\""), same),
            "`parent` needs array mode",
        ),
    ];
    for (case, error, expected) in cases {
        assert!(error.contains(expected), "{case}: {error}");
    }
}

#[test]
fn row_paths_in_array_mode_must_be_handled_and_parallel_arrays_must_match() {
    let params = r#"path = "/Game/MMO/DataTables/T/DT_Gate", row_struct = "GateRow", key_field = "Name", enum_fields = "Race", assert_default = "Town", array = "Items", child = "Ids|Bonus", drop = "Ui|Image|Icon|Cost|Speed|Info|Note|Race|Pos|Done=parent columns;[].Hex=computed""#;
    let columns = [
        ("_row", "text"),
        ("ItemNum", "integer"),
        ("Amount", "integer"),
    ];
    let error = read(&records(), params, &columns).unwrap_err().to_string();
    assert!(
        error.contains("row path Level is neither parent, exploded, dropped, asserted nor child"),
        "{error}"
    );
    let parallel = r#"path = "/Game/MMO/DataTables/T/DT_Gate", row_struct = "GateRow", key_field = "Name", enum_fields = "Race", assert_default = "Town", array = "Ids+Bonus", child = "Items", drop = "Ui|Image|Icon|Level|Cost|Speed|Info|Note|Race|Pos|Done=parent columns""#;
    let error = read(
        &records(),
        parallel,
        &[("_row", "text"), ("Ids", "integer")],
    )
    .unwrap_err()
    .to_string();
    assert!(
        error.contains("parallel arrays Ids+Bonus have different lengths"),
        "{error}"
    );
}

#[test]
fn the_package_may_differ_from_the_pak_path_in_letter_case_only() {
    let package = r#""Package":"/Game/MMO/DataTables/T/DT_Gate""#;
    let case = |r: &str| r.replace(package, r#""Package":"/Game/MMO/DataTables/t/DT_Gate""#);
    let records: Vec<String> = records().iter().map(|r| case(r)).collect();
    let (rows, _) = read(&records, GATE_PARAMS, GATE_COLUMNS).unwrap();
    assert_eq!(rows.len(), 2);
    let error = refusal(GATE_PARAMS, |r| {
        r.replace(package, r#""Package":"/Game/MMO/DataTables/T/DT_Other""#)
    });
    assert!(error.contains("the package differs"), "{error}");
}

/// A Rise patch that adds a member is refused until the catalog has it: an unknown row name under
/// `row_enum` and a new member of an enum field in row mode.
#[test]
fn a_row_name_or_enum_member_the_catalog_does_not_know_is_refused() {
    let params = r#"path = "/Game/MMO/DataTables/T/DT_Morph_00|/Game/MMO/DataTables/T/DT_Morph_01", row_struct = "MorphRow", row_enum = "EMorfKey""#;
    let columns = [
        ("_row", "text"),
        ("_table", "text"),
        ("_row_enum", "smallint"),
        ("MinValue", "real"),
    ];
    let records: Vec<String> = records()
        .iter()
        .map(|r| r.replace(r#""Ankle_Tone":"#, r#""Tail_Length":"#))
        .collect();
    let error = read(&records, params, &columns).unwrap_err().to_string();
    assert!(
        error.contains(
            "row_enum: `EMorfKey::Tail_Length` is not a member of the catalog enum EMorfKey"
        ),
        "{error}"
    );

    let error = refusal(GATE_PARAMS, |r| {
        r.replace("Human_Warrior_Female", "Human_Ranger_Female")
    });
    assert!(
        error.contains(
            "`ClassRace::Human_Ranger_Female` is not a member of the catalog enum ClassRace"
        ),
        "{error}"
    );
}

// --- copies (`identical`, `identical_to`) -----------------------------------------------------------

const RUNE_MAPPING: &str = r#"
target = "content.rune"
kind = "imported"
status = "verified"
basis = "fixture"
key = ["rune"]

[[source]]
file = "data/database/pak_mmo_datatables.jsonl"
no_table_reason = "fixture"
extractor = "pak_datatable"
params = { path = "/Game/T/DT_Rune", row_struct = "RuneRow", identical = "/Game/T/DT_Boot|/Game/T/DT_Glove", identical_to = "/Game/T/DT_Rune" }

[[column]]
target = "rune"
source = "_row"
ty = "text"

[[column]]
target = "rate"
source = "Rate"
ty = "integer"
"#;

const TWO_RUNES: &str = r#""A":{"Rate":10},"B":{"Rate":20}"#;

fn rune_records(glove: &str) -> Vec<String> {
    vec![
        record("/Game/T/DT_Boot", "RuneRow", TWO_RUNES),
        record("/Game/T/DT_Rune", "RuneRow", TWO_RUNES),
        record("/Game/T/DT_Glove", "RuneRow", glove),
    ]
}

/// The row count of reading `records` and how many tables' `Rows` are on the dropped list, or the error
/// text.
fn read_runes(records: &[String], mapping_text: &str) -> Result<(usize, u64), String> {
    let mut fixture = Fixture::new();
    fixture.file(FILE, format!("{}\n", records.join("\n")));
    let registry = ExtractorRegistry::builtin();
    let mapping = parse(mapping_text, &registry);
    let mut rows = 0;
    let facts = read_table(
        &mapping,
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |_| {
            rows += 1;
            Ok(())
        },
    )
    .map_err(|e| e.to_string())?;
    let copies = facts
        .dropped
        .iter()
        .filter(|d| d.path == "exports[*].Rows" && d.reason.contains("identical"))
        .map(|d| d.count)
        .sum();
    Ok((rows, copies))
}

#[test]
fn identical_tables_are_compared_and_not_output() {
    // the two rows of the original, and both copies on the dropped list
    assert_eq!(
        read_runes(&rune_records(TWO_RUNES), RUNE_MAPPING),
        Ok((2, 2))
    );
}

#[test]
fn a_copy_that_differs_or_is_missing_stops_the_import() {
    // another value, a missing row, a row more, another row name
    for glove in [
        r#""A":{"Rate":10},"B":{"Rate":21}"#,
        r#""A":{"Rate":10}"#,
        r#""A":{"Rate":10},"B":{"Rate":20},"C":{"Rate":30}"#,
        r#""A":{"Rate":10},"X":{"Rate":20}"#,
    ] {
        let error = read_runes(&rune_records(glove), RUNE_MAPPING).unwrap_err();
        assert!(error.contains("DT_Glove is no copy of"), "{glove}: {error}");
    }
    let error = read_runes(&rune_records(TWO_RUNES)[..2], RUNE_MAPPING).unwrap_err();
    assert!(error.contains("no DataTable /Game/T/DT_Glove"), "{error}");
}

#[test]
fn a_copy_needs_an_original_that_is_output() {
    let no_original = RUNE_MAPPING.replace(r#", identical_to = "/Game/T/DT_Rune""#, "");
    let error = read_runes(&rune_records(TWO_RUNES), &no_original).unwrap_err();
    assert!(error.contains("identical_to"), "{error}");
    let not_output = RUNE_MAPPING.replace(
        r#"identical_to = "/Game/T/DT_Rune""#,
        r#"identical_to = "/Game/T/DT_Boot""#,
    );
    let error = read_runes(&rune_records(TWO_RUNES), &not_output).unwrap_err();
    assert!(error.contains("is not in `path`"), "{error}");
}
