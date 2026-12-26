//! The `level_actor` parts `replicated_actor` (group 14j, `map_replicated_actor.md`) and `anvil`
//! (Phase 4 Task 26, `map_anvil.md`) on hand-written
//! level lines through the real mapping, without a database: the rows it emits, the composition of an
//! attached root (section 2c), the normalisation of every rotation axis, and each refusal.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod common;

use std::fs;
use std::path::PathBuf;

use common::Fixture;
use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::{Mapping, parse_mapping};
use ro_import::source::{IdMaps, read_table};
use ro_import::value::Cell;
use serde_json::{Value, json};

const LEVELS: &str = "data/levels/level-actors.jsonl";
const LEVEL: &str = "/Game/Maps/Test/L_Test";

fn mapping() -> Mapping {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/data/mapping/map_replicated_actor.toml");
    let text = fs::read_to_string(path).unwrap();
    parse_mapping("map_replicated_actor", &text, &ExtractorRegistry::builtin()).unwrap()
}

/// An object reference to export `index` of the test level.
fn reference(index: i64) -> Value {
    json!({ "ObjectName": format!("Object'L_Test:PersistentLevel.{index}'"), "ObjectPath": format!("{LEVEL}.{index}") })
}

fn export(index: i64, class: &str, name: &str, outer: i64, properties: Value) -> Value {
    let top = outer == 0;
    json!({
        "index": index, "class": class, "classChain": [class], "name": name,
        "outer": if top { "PersistentLevel" } else { "Actor" }, "outerIndex": outer,
        "outerClass": if top { "Level" } else { "NPC_C" }, "template": "/Script/Test.Default__X",
        "properties": properties, "origins": {}
    })
}

/// A placed NPC (`index`) with its root component (`index + 1`).
fn npc(index: i64, name: &str, ssid: Option<i64>, root: Value) -> [Value; 2] {
    let mut properties = json!({ "RootComponent": reference(index + 1), "bReplicates": true });
    if let Some(ssid) = ssid {
        properties["SSid"] = json!(ssid);
    }
    [
        export(index, "NPC_C", name, 0, properties),
        export(
            index + 1,
            "CapsuleComponent",
            "CollisionCylinder",
            index,
            root,
        ),
    ]
}

fn component(location: [f64; 3], yaw: f64, scale: f64) -> Value {
    json!({
        "RelativeLocation": {"X": location[0], "Y": location[1], "Z": location[2]},
        "RelativeRotation": {"Pitch": 0.0, "Yaw": yaw, "Roll": 0.0},
        "RelativeScale3D": {"X": scale, "Y": scale, "Z": scale},
        "CapsuleHalfHeight": 88.0
    })
}

/// `component` attached to export `parent`.
fn attached(location: [f64; 3], yaw: f64, parent: i64) -> Value {
    let mut c = component(location, yaw, 1.0);
    c["AttachParent"] = reference(parent);
    c
}

fn level(exports: Vec<Value>) -> Value {
    json!({ "path": "RiseOnline/Content/Maps/Test/L_Test.umap", "exports": exports })
}

fn rows(level: &Value) -> Result<Vec<Vec<Cell>>, ImportError> {
    let mut fixture = Fixture::new();
    fixture.file(LEVELS, format!("{level}\n"));
    let mut rows = Vec::new();
    read_table(
        &mapping(),
        &fixture.snapshot(),
        &ExtractorRegistry::builtin(),
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok(rows)
}

fn error(level: &Value) -> String {
    match rows(level) {
        Ok(rows) => panic!("expected an error, got {rows:?}"),
        Err(e) => e.to_string(),
    }
}

fn text(s: &str) -> Cell {
    Cell::Text(s.to_owned())
}

/// The row of `name`: actor class, npc id, then location and rotation.
fn row<'r>(rows: &'r [Vec<Cell>], name: &str) -> &'r [Cell] {
    let row = rows
        .iter()
        .find(|r| r[1] == text(name))
        .unwrap_or_else(|| panic!("no row {name}: {rows:?}"));
    &row[2..]
}

fn doubles(values: [f64; 6]) -> Vec<Cell> {
    values.into_iter().map(Cell::Double).collect()
}

#[test]
fn an_attached_root_is_composed_with_its_parent_and_every_rotation_is_normalised() {
    let mut exports = Vec::new();
    // parent: location (100, 200, 300), yaw 90, scale 2; stored yaw 450 normalises to 90
    exports.extend(npc(
        10,
        "Parent",
        Some(7111),
        component([100.0, 200.0, 300.0], 450.0, 2.0),
    ));
    // child: (10, 0, 0) relative to the parent's root, yaw 100 -> world yaw 190 -> -170
    exports.extend(npc(
        20,
        "Child",
        Some(7112),
        attached([10.0, 0.0, 0.0], 100.0, 11),
    ));
    let rows = rows(&level(exports)).unwrap();
    assert_eq!(rows.len(), 2);
    let mut parent = vec![text("NPC_C"), Cell::Integer(7111)];
    parent.extend(doubles([100.0, 200.0, 300.0, 0.0, 90.0, 0.0]));
    assert_eq!(row(&rows, "Parent"), parent.as_slice());
    // parent + R_yaw(90) (2 x (10, 0, 0)) = (100, 200, 300) + (0, 20, 0); +X turns towards +Y
    let mut child = vec![text("NPC_C"), Cell::Integer(7112)];
    child.extend(doubles([100.0, 220.0, 300.0, 0.0, -170.0, 0.0]));
    assert_eq!(row(&rows, "Child"), child.as_slice());
}

#[test]
fn a_plain_attachment_written_out_in_full_is_composed() {
    // G-Q-36: the export may write the plain attachment's defaults out: no socket ("None") and no
    // absolute location, rotation or scale (false). They are accepted, and the child is composed
    // exactly as when they are absent.
    let mut exports = Vec::new();
    exports.extend(npc(
        10,
        "Parent",
        Some(7111),
        component([100.0, 200.0, 300.0], 90.0, 2.0),
    ));
    let mut child = attached([10.0, 0.0, 0.0], 100.0, 11);
    child["AttachSocketName"] = json!("None");
    child["bAbsoluteLocation"] = json!(false);
    child["bAbsoluteRotation"] = json!(false);
    child["bAbsoluteScale"] = json!(false);
    exports.extend(npc(20, "Child", Some(7112), child));
    let rows = rows(&level(exports)).unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let mut expected = vec![text("NPC_C"), Cell::Integer(7112)];
    expected.extend(doubles([100.0, 220.0, 300.0, 0.0, -170.0, 0.0]));
    assert_eq!(row(&rows, "Child"), expected.as_slice());
}

#[test]
fn rotations_are_normalised_to_the_half_open_range() {
    let mut exports = Vec::new();
    for (i, yaw) in [180.0, -180.0, 540.0, -179.5, 360.0]
        .into_iter()
        .enumerate()
    {
        let index = 10 * (i64::try_from(i).unwrap() + 1);
        exports.extend(npc(
            index,
            &format!("N{i}"),
            Some(7111),
            component([0.0, 0.0, 0.0], yaw, 1.0),
        ));
    }
    let rows = rows(&level(exports)).unwrap();
    let yaws: Vec<Cell> = (0..5)
        .map(|i| row(&rows, &format!("N{i}"))[6].clone())
        .collect();
    assert_eq!(
        yaws,
        [180.0, 180.0, 180.0, -179.5, 0.0]
            .map(Cell::Double)
            .to_vec()
    );
}

#[test]
fn world_settings_and_chat_areas_follow_their_class_rules() {
    let exports = vec![
        export(
            1,
            "WorldSettings",
            "WorldSettings_1",
            0,
            json!({ "DefaultGameMode": null }),
        ),
        export(
            2,
            "ChatAreaMaradon_C",
            "ChatAreaMaradon_2",
            0,
            json!({ "RootComponent": reference(3), "bReplicates": true, "AreaName": "Test" }),
        ),
        export(
            3,
            "BoxComponent",
            "Volume",
            2,
            component([1.0, 2.0, 3.0], 0.0, 1.0),
        ),
        // a chat area that does not replicate gets no channel and no row
        export(
            4,
            "ChatAreaMaradon_C",
            "ChatAreaMaradon_3",
            0,
            json!({ "RootComponent": reference(5), "bReplicates": false }),
        ),
        export(
            5,
            "BoxComponent",
            "Volume",
            4,
            component([4.0, 5.0, 6.0], 0.0, 1.0),
        ),
    ];
    let rows = rows(&level(exports)).unwrap();
    assert_eq!(rows.len(), 2, "{rows:?}");
    let mut settings = vec![text("WorldSettings"), Cell::Null];
    settings.extend([
        Cell::Null,
        Cell::Null,
        Cell::Null,
        Cell::Null,
        Cell::Null,
        Cell::Null,
    ]);
    assert_eq!(row(&rows, "WorldSettings_1"), settings.as_slice());
    let mut chat = vec![text("ChatAreaMaradon_C"), Cell::Null];
    chat.extend(doubles([1.0, 2.0, 3.0, 0.0, 0.0, 0.0]));
    assert_eq!(row(&rows, "ChatAreaMaradon_2"), chat.as_slice());
    assert!(rows.iter().all(|r| r[1] != text("ChatAreaMaradon_3")));
}

#[test]
fn the_way_out_of_the_jail_is_a_row_without_an_npc() {
    // the values of L_JailIsland, build 2026-12-17
    let exports = vec![
        export(
            1,
            "BP_JailEscape_C",
            "BP_JailEscape_2",
            0,
            json!({ "RootComponent": reference(2), "bReplicates": true, "Tags": ["BP_JailEscapeObje"] }),
        ),
        export(
            2,
            "SceneComponent",
            "DefaultSceneRoot",
            1,
            component([260_165.1, -125_634.445, 1_166.753_8], 0.0, 1.0),
        ),
    ];
    let rows = rows(&level(exports)).unwrap();
    assert_eq!(rows.len(), 1, "{rows:?}");
    let mut exit = vec![text("BP_JailEscape_C"), Cell::Null];
    exit.extend(doubles([
        260_165.1,
        -125_634.445,
        1_166.753_8,
        0.0,
        0.0,
        0.0,
    ]));
    assert_eq!(row(&rows, "BP_JailEscape_2"), exit.as_slice());
}

#[test]
fn an_attachment_the_composition_does_not_cover_is_refused() {
    // a pitch or roll on a chain member
    let mut exports = Vec::new();
    exports.extend(npc(
        10,
        "Parent",
        Some(7111),
        component([0.0, 0.0, 0.0], 0.0, 1.0),
    ));
    let mut child = attached([1.0, 0.0, 0.0], 0.0, 11);
    child["RelativeRotation"]["Pitch"] = json!(10.0);
    exports.extend(npc(20, "Child", Some(7111), child));
    assert!(error(&level(exports)).contains("rotates about pitch or roll"));

    // an uneven X/Y scale of the parent
    let mut parent = component([0.0, 0.0, 0.0], 0.0, 1.0);
    parent["RelativeScale3D"]["Y"] = json!(2.0);
    let mut exports = Vec::new();
    exports.extend(npc(10, "Parent", Some(7111), parent));
    exports.extend(npc(
        20,
        "Child",
        Some(7111),
        attached([1.0, 0.0, 0.0], 0.0, 11),
    ));
    assert!(error(&level(exports)).contains("different X and Y scale"));

    // a socket, or an absolute location, rotation or scale
    for (key, value) in [
        ("AttachSocketName", json!("hand_r")),
        ("bAbsoluteLocation", json!(true)),
        ("bAbsoluteRotation", json!(true)),
        ("bAbsoluteScale", json!(true)),
    ] {
        let mut child = attached([1.0, 0.0, 0.0], 0.0, 11);
        child[key] = value;
        let mut exports = Vec::new();
        exports.extend(npc(
            10,
            "Parent",
            Some(7111),
            component([0.0, 0.0, 0.0], 0.0, 1.0),
        ));
        exports.extend(npc(20, "Child", Some(7111), child));
        let message = error(&level(exports));
        assert!(message.contains(key), "{key}: {message}");
    }

    // a cycle: two roots attached to each other
    let mut exports = Vec::new();
    exports.extend(npc(10, "A", Some(7111), attached([0.0, 0.0, 0.0], 0.0, 21)));
    exports.extend(npc(20, "B", Some(7111), attached([0.0, 0.0, 0.0], 0.0, 11)));
    assert!(error(&level(exports)).contains("attach chain is longer than 16"));
}

#[test]
fn class_rules_that_the_part_relies_on_are_refused_when_broken() {
    // a placed NPC without SSid (K106: stop and ask)
    let message = error(&level(
        npc(10, "NoId", None, component([0.0, 0.0, 0.0], 0.0, 1.0)).to_vec(),
    ));
    assert!(message.contains("SSid"), "{message}");

    // WorldSettings with a root component
    let exports = vec![
        export(
            1,
            "WorldSettings",
            "WorldSettings_1",
            0,
            json!({ "RootComponent": reference(2) }),
        ),
        export(
            2,
            "SceneComponent",
            "Root",
            1,
            component([0.0, 0.0, 0.0], 0.0, 1.0),
        ),
    ];
    assert!(error(&level(exports)).contains("WorldSettings has a RootComponent"));

    // a chat area whose bReplicates is not a boolean
    let exports = vec![
        export(
            2,
            "ChatAreaMaradon_C",
            "ChatAreaMaradon_2",
            0,
            json!({ "RootComponent": reference(3), "bReplicates": "yes" }),
        ),
        export(
            3,
            "BoxComponent",
            "Volume",
            2,
            component([1.0, 2.0, 3.0], 0.0, 1.0),
        ),
    ];
    assert!(error(&level(exports)).contains("bReplicates is not a boolean"));
}

// --- the part `anvil` (Phase 4 Task 26, map_anvil.md) ------------------------------------------------

fn anvil_rows(level: &Value) -> Vec<Vec<Cell>> {
    rows_of("map_anvil", level).unwrap()
}

/// The rows of the mapping `table` for one level line.
fn rows_of(table: &str, level: &Value) -> Result<Vec<Vec<Cell>>, String> {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../docs/data/mapping")
        .join(format!("{table}.toml"));
    let text = fs::read_to_string(path).unwrap();
    let mapping = parse_mapping(table, &text, &ExtractorRegistry::builtin()).unwrap();
    let mut fixture = Fixture::new();
    fixture.file(LEVELS, format!("{level}\n"));
    let mut rows = Vec::new();
    read_table(
        &mapping,
        &fixture.snapshot(),
        &ExtractorRegistry::builtin(),
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )
    .map_err(|e| e.to_string())?;
    Ok(rows)
}

/// An anvil (`index`) of `class` with its root component (`index + 1`).
fn anvil(index: i64, class: &str, name: &str, root: Value) -> [Value; 2] {
    [
        export(
            index,
            class,
            name,
            0,
            json!({ "RootComponent": reference(index + 1), "IsSlected": false }),
        ),
        export(index + 1, "SceneComponent", "DefaultSceneRoot", index, root),
    ]
}

#[test]
fn every_anvil_class_gives_its_name_and_world_location_and_nothing_else_is_read() {
    let mut exports = Vec::new();
    exports.extend(anvil(
        2,
        "DorionAnvil_C",
        "DorionAnvil_2",
        component([-89_691.742, -3_446.05, -308.039], 30.0, 1.0),
    ));
    exports.extend(anvil(
        4,
        "Bp_Anvil_C",
        "Bp_Anvil_1",
        component([10.0, 20.0, 30.0], 0.0, 1.0),
    ));
    // An NPC is another part's: no anvil row.
    exports.extend(npc(
        6,
        "Thoren",
        Some(7104),
        component([1.0, 2.0, 3.0], 0.0, 1.0),
    ));
    let rows = anvil_rows(&level(exports));
    assert_eq!(
        rows,
        vec![
            vec![
                text(LEVEL),
                text("DorionAnvil_2"),
                Cell::Double(-89_691.742),
                Cell::Double(-3_446.05),
                Cell::Double(-308.039),
                Cell::Null,
            ],
            vec![
                text(LEVEL),
                text("Bp_Anvil_1"),
                Cell::Double(10.0),
                Cell::Double(20.0),
                Cell::Double(30.0),
                Cell::Null,
            ],
        ]
    );
}

/// `exports` with the `package` of export v7 (K297): each export's own, by index.
fn stored_in(exports: Vec<Value>, package: impl Fn(i64) -> String) -> Vec<Value> {
    exports
        .into_iter()
        .map(|mut e| {
            e["package"] = json!(package(e["index"].as_i64().unwrap()));
            e
        })
        .collect()
}

/// Export v7 (K297): an anvil stored in a World Partition cell of the level gets the cell's name; one
/// in the level's own package, and every anvil of an export before v7 (above), no cell.
#[test]
fn an_anvil_in_a_cell_of_the_level_gets_its_cell() {
    let cell = format!("{LEVEL}/_Generated_/CQ9638SQU9EVWAMYF7597TGU7");
    let mut exports = Vec::new();
    exports.extend(anvil(
        2,
        "DorionAnvil_C",
        "DorionAnvil_2",
        component([1.0, 2.0, 3.0], 0.0, 1.0),
    ));
    exports.extend(anvil(
        4,
        "Bp_Anvil_C",
        "Bp_Anvil_1",
        component([4.0, 5.0, 6.0], 0.0, 1.0),
    ));
    let exports = stored_in(exports, |index| {
        if index < 4 {
            cell.clone()
        } else {
            LEVEL.to_owned()
        }
    });
    let cells: Vec<Cell> = anvil_rows(&level(exports))
        .into_iter()
        .map(|row| row[5].clone())
        .collect();
    assert_eq!(cells, [text("CQ9638SQU9EVWAMYF7597TGU7"), Cell::Null]);
}

/// A `package` that is neither the level nor one of its cells, and a line where only some exports
/// name their package, are refused.
#[test]
fn a_package_outside_the_level_or_on_some_exports_only_is_refused() {
    let one = || {
        anvil(
            2,
            "DorionAnvil_C",
            "DorionAnvil_2",
            component([1.0, 2.0, 3.0], 0.0, 1.0),
        )
        .to_vec()
    };
    for package in [
        "/Game/Maps/Other/L_Other/_Generated_/A".to_owned(),
        format!("{LEVEL}2/_Generated_/A"),
        format!("{LEVEL}/_Generated_/"),
        format!("{LEVEL}/_Generated_/A/B"),
        format!("{LEVEL}/A"),
    ] {
        let message =
            rows_of("map_anvil", &level(stored_in(one(), |_| package.clone()))).unwrap_err();
        assert!(
            message.contains("is neither the level"),
            "{package}: {message}"
        );
    }
    let mut some = one();
    some[0]["package"] = json!(LEVEL);
    let message = rows_of("map_anvil", &level(some)).unwrap_err();
    assert!(message.contains("an export names all or none"), "{message}");
}

// --- the part `npc_presentation` (map_npc_presentation.md) -----------------------------------------------

/// A placed NPC with `values` beside its required properties.
fn shown_npc(index: i64, name: &str, values: Value) -> [Value; 2] {
    let mut parts = npc(index, name, Some(7101), component([0.0; 3], 0.0, 1.0));
    let properties = parts[0]["properties"].as_object_mut().unwrap();
    properties.insert("NpcNation".to_owned(), json!("Nation::ALL"));
    properties.insert("isTutorialNpc".to_owned(), json!(false));
    for (key, value) in values.as_object().unwrap() {
        properties.insert(key.clone(), value.clone());
    }
    parts
}

#[test]
fn an_npc_with_a_window_a_nation_or_a_description_gives_a_row_and_a_plain_one_none() {
    let window = "/Game/UI/WBP_List.WBP_List_C";
    let mut exports = Vec::new();
    exports.extend(shown_npc(2, "Plain", json!({ "NpcWidget": null })));
    exports.extend(shown_npc(
        4,
        "Window",
        json!({
            "NpcWidget": {"AssetPathName": window, "SubPathString": ""},
            "NpcNation": "Nation::ELMORAD",
        }),
    ));
    exports.extend(shown_npc(
        6,
        "Guide",
        json!({
            "NpcDescriptionMsg": {
                "Namespace": "", "Key": "0A1B", "SourceString": "Welcome", "LocalizedString": "Welcome"
            },
            "isTutorialNpc": true,
        }),
    ));
    let rows = rows_of("map_npc_presentation", &level(exports)).unwrap();
    assert_eq!(
        rows,
        vec![
            vec![
                text(LEVEL),
                text("Window"),
                text(window),
                Cell::SmallInt(2),
                Cell::Null,
                Cell::Null,
                Cell::Boolean(false),
            ],
            vec![
                text(LEVEL),
                text("Guide"),
                Cell::Null,
                Cell::Null,
                text("0A1B"),
                text("Welcome"),
                Cell::Boolean(true),
            ],
        ]
    );
}

#[test]
fn an_npc_value_without_a_column_stops_the_import() {
    let refused = |values: Value| {
        rows_of(
            "map_npc_presentation",
            &level(shown_npc(2, "Guide", values).to_vec()),
        )
        .unwrap_err()
    };
    let text = |namespace: &str| json!({"Namespace": namespace, "Key": "K", "SourceString": "S"});
    assert!(
        refused(json!({ "NpcDescriptionEmptyMsg": text("") })).contains("NpcDescriptionEmptyMsg")
    );
    assert!(refused(json!({ "NpcDescriptionMsg": text("Npc") })).contains("Namespace"));
    let part = json!({"AssetPathName": "/Game/A.A_C", "SubPathString": "Part"});
    assert!(refused(json!({ "NpcWidget": part })).contains("SubPathString"));
}
