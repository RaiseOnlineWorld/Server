//! The 14i parts of `level_actor` on a small fixture level: a gathering node, a fishing area and a
//! random point with resolved values, and the stops on every check of `profession.rs` that the real
//! snapshot never trips (node class guard, native-default origins, ambiguous enum member, the values no
//! column maps because they are the same everywhere, the FishPoint reference).

use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::source::{IdMaps, read_table};
use ro_import::value::Cell;
use serde_json::{Value, json};

use super::common::Fixture;
use super::mapping;

pub(super) const LEVELS: &str = "data/levels/level-actors.jsonl";
const LEVEL: &str = "/Game/Maps/Test/L_Test";
const SILVER_CLASS: &str = "/Game/MMO/MMOObje/MineObjects/Silver.Default__Silver_C";

/// A reference to export `index` of the test level, named as the export names a subobject of `actor`
/// (`<Class>'L_Test:PersistentLevel.<actor>.<name>'`) or a top-level actor (`actor` empty).
fn reference(class: &str, actor: &str, name: &str, index: i64) -> Value {
    let object = if actor.is_empty() {
        format!("{class}'L_Test:PersistentLevel.{name}'")
    } else {
        format!("{class}'L_Test:PersistentLevel.{actor}.{name}'")
    };
    json!({ "ObjectName": object, "ObjectPath": format!("{LEVEL}.{index}") })
}

fn asset(class: &str, package: &str, name: &str) -> Value {
    json!({ "ObjectName": format!("{class}'{name}'"), "ObjectPath": format!("{package}/{name}.0") })
}

fn export(
    index: i64,
    class: &str,
    chain: &[&str],
    name: &str,
    outer: i64,
    properties: Value,
) -> Value {
    let top = outer == 0;
    json!({
        "index": index, "class": class, "classChain": chain, "name": name,
        "outer": if top { "PersistentLevel" } else { "Actor" }, "outerIndex": outer,
        "outerClass": if top { "Level" } else { class }, "template": "/Script/Test.Default__X",
        "properties": properties, "origins": {}
    })
}

fn component(index: i64, class: &str, name: &str, outer: i64, extra: Value) -> Value {
    let mut properties = json!({
        "RelativeLocation": {"X": 1.0, "Y": 2.0, "Z": 3.0},
        "RelativeRotation": {"Pitch": 0.0, "Yaw": 90.0, "Roll": 0.0},
        "RelativeScale3D": {"X": 1.0, "Y": 1.0, "Z": 1.0}
    });
    for (k, v) in extra.as_object().unwrap() {
        properties[k] = v.clone();
    }
    export(index, class, &[class], name, outer, properties)
}

/// A level with one ore node (`Silver_C`), one fishing area and one random point, every value as the
/// real export writes it.
pub(super) fn level() -> Value {
    let mut node = export(
        1,
        "Silver_C",
        &[
            "Silver_C",
            "NativeObjectBaseActor_C",
            "/Script/RiseOnline.NativeObjeActor",
        ],
        "Silver_C_1",
        0,
        json!({
            "RootComponent": reference("StaticMeshComponent", "Silver_C_1", "StaticMeshComponent0", 2),
            "StaticMeshComponent": reference("StaticMeshComponent", "Silver_C_1", "StaticMeshComponent0", 2),
            "ActorDropData": [], "IsEquipItem": true, "PlayerEquipItems": [],
            "ObjectDropID": 6006, "ObjectDropZone": 9000, "CraftingType": "CraftSytemType::MineCraft",
            "CraftLevelInfo": asset("MMOCraftInfoLevel", "/Game/MMO/MMOObje/CareerDatabase", "Mining"),
            "ObjectLevel": 3, "GameObjectType": "MMOObjeType::Mine",
            "GameObjectSpawnType": "MMOObjeSpawnType::Mining",
            "AnimType": "PlayerResHpType::Player_USER_IS_FARM_5", "IsReSpawn": true, "SpawnTime": 3600.0,
            "TurnItemMaxCount": 3, "MaxPlayerPosses": 4, "MinGearScoreForPosses": 0,
            "MaxGearScoreForPosses": 0, "MinActionPointsForPosses": 0, "MaxActionPointsForPosses": 0,
            "MinGrandMasterLevelForPosses": 0, "MaxGrandMasterLevelForPosses": 0, "IsServer": false
        }),
    );
    node["origins"] = json!({ "ObjectDropID": [SILVER_CLASS], "CraftingType": [SILVER_CLASS] });
    let fishing = "/Game/MMO/MMOObje/FishSystem/FishAsset";
    let area = export(
        10,
        "FishArea_C",
        &["FishArea_C", "/Script/RiseOnline.MMOFishingArea"],
        "FishArea1",
        0,
        json!({
            "RootComponent": reference("SceneComponent", "FishArea1", "Root", 11),
            "SplineComponent": reference("SplineComponent", "FishArea1", "Spline", 12),
            "SegmentLength": 300.0, "UseItem": 650_004_160, "MaxPlayerPosses": 100,
            "FishPoint": reference("FishPoint_C", "", "FishPoint2", 99),
            "Level1Shuffle": 1, "Level2Shuffle": 1, "Level3Shuffle": 1, "Level4Shuffle": 1,
            "CraftLevelInfo": asset("MMOCraftInfoLevel", fishing, "FishCrafting"),
            "Level1Drop": [], "Level2Drop": [], "Level3Drop": [], "Level4Drop": [], "EquipItem": []
        }),
    );
    let point = export(
        20,
        "ObjetRandomPoint_C",
        &["ObjetRandomPoint_C"],
        "ObjetRandomPoint1",
        0,
        json!({
            "RootComponent": reference("SceneComponent", "ObjetRandomPoint1", "DefaultSceneRoot", 21),
            "Sphere": reference("SphereComponent", "ObjetRandomPoint1", "Sphere", 22),
            "ObjeList": [], "ObjeType": "MMOObjeType::Farm",
            "ObjeSpawnType": "MMOObjeSpawnType::Herbalism1", "MaxObjeSpawn": 1
        }),
    );
    json!({ "path": "RiseOnline/Content/Maps/Test/L_Test.umap", "exports": [
        node,
        component(2, "StaticMeshComponent", "StaticMeshComponent0", 1, json!({})),
        area,
        component(11, "SceneComponent", "Root", 10, json!({})),
        component(12, "SplineComponent", "Spline", 10, json!({ "SplineCurves": { "position": {"Points": []} } })),
        point,
        component(21, "SceneComponent", "DefaultSceneRoot", 20, json!({})),
        component(22, "SphereComponent", "Sphere", 20, json!({ "SphereRadius": 1000.0 })),
    ]})
}

fn rows(table: &str, level: &Value) -> Result<Vec<Vec<Cell>>, ImportError> {
    let mut fixture = Fixture::new();
    fixture.file(LEVELS, format!("{level}\n"));
    let mut rows = Vec::new();
    read_table(
        &mapping(table),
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

/// The error text of reading `table` from the fixture level changed by `edit`.
fn refusal(table: &str, edit: impl Fn(&mut Value)) -> String {
    let mut level = level();
    edit(&mut level);
    match rows(table, &level) {
        Ok(rows) => panic!("{table}: accepted {} rows", rows.len()),
        Err(e) => e.to_string(),
    }
}

/// The export at `position` in the fixture level.
pub(super) fn at(level: &mut Value, position: usize) -> &mut Value {
    &mut level["exports"][position]
}

#[test]
fn the_fixture_level_gives_one_node_one_area_and_one_point() {
    let level = level();
    let nodes = rows("map_gathering_node", &level).unwrap();
    assert_eq!(nodes.len(), 1);
    // AnimType PlayerResHpType::Player_USER_IS_FARM_5 (ore mine) = 10 (mapping column 16, 0-based)
    assert_eq!(nodes[0][16], Cell::SmallInt(10));
    assert_eq!(nodes[0][9], Cell::Integer(6006));
    assert_eq!(rows("map_fishing_area", &level).unwrap().len(), 1);
    let areas = rows("map_fishing_area", &level).unwrap();
    assert_eq!(areas[0][13], Cell::Text("FishPoint2".to_owned()));
    assert_eq!(rows("map_gathering_point", &level).unwrap().len(), 1);
}

/// Build 2026-12-23 stores two different random points of one name in two World Partition cells
/// (`ObjetRandomPoint65_0` of L_LunaskarKingdomNew, 3,000 units apart): `package_path`, the last column
/// and part of the key, tells them apart; a point of the level's own package has the level path.
#[test]
fn two_points_of_one_name_in_two_cells_are_two_rows() {
    let mut cells = level();
    let mut second: Vec<Value> = (5..8).map(|p| at(&mut cells, p).clone()).collect();
    for (offset, export) in second.iter_mut().enumerate() {
        export["index"] = json!(30 + offset as i64);
        if offset > 0 {
            export["outerIndex"] = json!(30);
        }
    }
    second[0]["properties"]["RootComponent"] = reference(
        "SceneComponent",
        "ObjetRandomPoint1",
        "DefaultSceneRoot",
        31,
    );
    second[0]["properties"]["Sphere"] =
        reference("SphereComponent", "ObjetRandomPoint1", "Sphere", 32);
    second[1]["properties"]["RelativeLocation"] = json!({"X": 4.0, "Y": 5.0, "Z": 6.0});
    let cell = format!("{LEVEL}/_Generated_/CELLB");
    for export in &mut second {
        export["package"] = json!(cell);
    }
    // export v7: every export names its package; the first point stays in the level's own package
    for export in cells["exports"].as_array_mut().unwrap() {
        export["package"] = json!(LEVEL);
    }
    cells["exports"].as_array_mut().unwrap().extend(second);
    let points = rows("map_gathering_point", &cells).unwrap();
    assert_eq!(points.len(), 2);
    let last = |row: &Vec<Cell>| row.last().cloned().unwrap();
    let mut packages: Vec<Cell> = points.iter().map(last).collect();
    packages.sort_by_key(|c| format!("{c:?}"));
    assert_eq!(
        packages,
        vec![Cell::Text(LEVEL.to_owned()), Cell::Text(cell.clone())]
    );
    // the fixture level names no package (an export before v7): its point is in the level itself
    assert_eq!(
        rows("map_gathering_point", &level())
            .unwrap()
            .iter()
            .map(last)
            .collect::<Vec<_>>(),
        vec![Cell::Text(LEVEL.to_owned())]
    );
}

/// The columns of `content.map_fishing_area` that K264 added for the official FISH_AREA layout: area
/// type, Status, ServerId (the last three of the mapping, in this order).
const AREA_TYPE: usize = 15;
const AREA_STATUS: usize = 16;
const AREA_SERVER_ID: usize = 17;
/// The tier column of `content.map_fishing_area_fish`.
const FISH_TIER: usize = 2;

/// The fixture area as build 2026-12-17 stores it: an area type, and the catch tiers 5 and 6 (K264).
fn area_of_build_2026_12_17(level: &mut Value, area_type: i64, tier_5: Value) {
    let area = &mut at(level, 2)["properties"];
    area["AreaTypeIdentity"] = json!(area_type);
    area["Level5Drop"] = tier_5;
    area["Level6Drop"] = json!([]);
    area["Level5_Fish"] = json!([]);
    area["Level6_Fish"] = json!([]);
    area["Level5Shuffle"] = json!(1);
    area["Level6Shuffle"] = json!(1);
}

#[test]
fn an_area_of_a_build_without_area_types_has_none_and_no_status_or_server() {
    let areas = rows("map_fishing_area", &level()).unwrap();
    assert_eq!(areas.len(), 1);
    assert_eq!(
        areas[0][AREA_TYPE..=AREA_SERVER_ID],
        [Cell::Null, Cell::Null, Cell::Null]
    );
}

#[test]
fn the_area_type_and_the_catch_tiers_5_and_6_of_build_2026_12_17_are_imported() {
    let mut level = level();
    let catch = json!([{
        "FishInfo": asset("MMOFishInfo", "/Game/MMO/MMOObje/FishSystem/FishAsset/Baliklar", "Fishbone"),
        "DropCount": 3
    }]);
    area_of_build_2026_12_17(&mut level, 1, catch);
    let areas = rows("map_fishing_area", &level).unwrap();
    assert_eq!(areas[0][AREA_TYPE], Cell::Integer(1));
    // the client holds no Status and no ServerId: they stay empty (null_reason)
    assert_eq!(
        areas[0][AREA_STATUS..=AREA_SERVER_ID],
        [Cell::Null, Cell::Null]
    );
    let fish = rows("map_fishing_area_fish", &level).unwrap();
    assert_eq!(fish.len(), 1, "{fish:?}");
    assert_eq!(fish[0][FISH_TIER], Cell::SmallInt(5));
    // -1, the native default of build 2026-12-17, is stored as it is
    let mut unset = self::level();
    area_of_build_2026_12_17(&mut unset, -1, json!([]));
    assert_eq!(
        rows("map_fishing_area", &unset).unwrap()[0][AREA_TYPE],
        Cell::Integer(-1)
    );
}

#[test]
fn a_shuffle_of_the_tiers_5_and_6_other_than_the_native_default_stops_the_import() {
    for key in ["Level5Shuffle", "Level6Shuffle"] {
        let error = refusal("map_fishing_area", |level| {
            area_of_build_2026_12_17(level, 1, json!([]));
            at(level, 2)["properties"][key] = json!(2);
        });
        assert!(error.contains(key), "{error}");
    }
}

/// Build 2026-12-17 stores more properties and has one more node class; the other rows stay the same.
#[test]
fn the_additions_of_build_2026_12_17_change_no_row_of_nodes_and_points() {
    let old = level();
    let mut new = level();
    at(&mut new, 0)["properties"]["bNetLoadOnClient"] = json!(false);
    at(&mut new, 5)["properties"]["Tags"] = json!(["ObjetRandomPoint"]);
    for table in ["map_gathering_node", "map_gathering_point"] {
        let rows_of_old = rows(table, &old).unwrap();
        assert_eq!(rows_of_old.len(), 1, "{table}");
        assert_eq!(rows(table, &new).unwrap(), rows_of_old, "{table}");
    }
    at(&mut new, 0)["class"] = json!("Lv_1_XmasTree_C");
    at(&mut new, 0)["classChain"][0] = json!("Lv_1_XmasTree_C");
    assert_eq!(rows("map_gathering_node", &new).unwrap().len(), 1);
}

#[test]
fn an_attached_root_stops_the_import_and_a_null_attach_parent_does_not() {
    // G-Q-36: `Actor::transform` reads the root's relative transform as the actor's place in the
    // level; that holds only for a root attached to nothing.
    let mut level = level();
    at(&mut level, 3)["properties"]["AttachParent"] = json!(null);
    // vacuum guard: the area whose root was read gives its row
    assert_eq!(rows("map_fishing_area", &level).unwrap().len(), 1);
    let error = refusal("map_fishing_area", |level| {
        at(level, 3)["properties"]["AttachParent"] =
            reference("SplineComponent", "FishArea1", "Spline", 12);
    });
    assert!(
        error.contains("FishArea1")
            && error.contains("the root component is attached to another component"),
        "{error}"
    );
}

#[test]
fn a_placed_node_class_that_is_not_listed_stops_the_import() {
    let error = refusal("map_gathering_node", |level| {
        at(level, 0)["class"] = json!("NewNode_C");
        at(level, 0)["classChain"][0] = json!("NewNode_C");
    });
    assert!(
        error.contains("NewNode_C") && error.contains("NODE_CLASSES"),
        "{error}"
    );
}

#[test]
fn an_object_id_or_profession_from_a_native_default_stops_the_import() {
    for key in ["ObjectDropID", "CraftingType"] {
        let error = refusal("map_gathering_node", |level| {
            at(level, 0)["origins"][key] =
                json!(["native:/Script/RiseOnline.Default__NativeObjeActor"]);
        });
        assert!(
            error.contains(key) && error.contains("native default"),
            "{error}"
        );
    }
    let error = refusal("map_gathering_node", |level| {
        at(level, 0)["origins"]["ObjectDropID"] =
            json!(["type-default:/Script/RiseOnline.Default__NativeObjeActor"]);
    });
    assert!(error.contains("ObjectDropID"), "{error}");
}

#[test]
fn an_enum_member_without_its_fname_number_stops_the_import() {
    let error = refusal("map_gathering_node", |level| {
        at(level, 0)["properties"]["AnimType"] = json!("PlayerResHpType::Player_USER_IS_FARM");
    });
    assert!(
        error.contains("ambiguous") && error.contains("Player_USER_IS_FARM_1"),
        "{error}"
    );
}

#[test]
fn values_no_column_maps_must_keep_their_single_value() {
    // IsEquipItem: true on every node (meaning unresolved)
    let error = refusal("map_gathering_node", |level| {
        at(level, 0)["properties"]["IsEquipItem"] = json!(false);
    });
    assert!(
        error.contains("`IsEquipItem` is Bool(false), not Bool(true)"),
        "{error}"
    );
    // the shuffle flags keep their native default
    let error = refusal("map_fishing_area", |level| {
        at(level, 2)["properties"]["Level2Shuffle"] = json!(false);
    });
    assert!(
        error.contains("`Level2Shuffle` differs from the native default true"),
        "{error}"
    );
    // every area belongs to the FishCrafting career
    let error = refusal("map_fishing_area", |level| {
        at(level, 2)["properties"]["CraftLevelInfo"] = asset(
            "MMOCraftInfoLevel",
            "/Game/MMO/MMOObje/CareerDatabase",
            "Mining",
        );
    });
    assert!(
        error.contains("Mining.Mining")
            && error
                .contains("not /Game/MMO/MMOObje/FishSystem/FishAsset/FishCrafting.FishCrafting"),
        "{error}"
    );
    // the editor sphere of a random point keeps the Blueprint radius
    let error = refusal("map_gathering_point", |level| {
        at(level, 7)["properties"]["SphereRadius"] = json!(500.0);
    });
    assert!(
        error.contains("`SphereRadius` is Number(\"500.0\"), not Number(\"1000.0\")"),
        "{error}"
    );
}

#[test]
fn a_null_member_of_a_node_that_holds_a_value_stops_the_import() {
    for key in ["Arrow", "Billboard2", "CrystalDynMatNoDissolve"] {
        let error = refusal("map_gathering_node", |level| {
            at(level, 0)["properties"][key] = reference("ArrowComponent", "Silver_C_1", "Arrow", 2);
        });
        assert!(
            error.contains("Silver_C_1") && error.contains(&format!("`{key}` is not null")),
            "{error}"
        );
    }
    // null members are dropped with their reason
    let mut level = level();
    at(&mut level, 0)["properties"]["Billboard1"] = Value::Null;
    assert_eq!(rows("map_gathering_node", &level).unwrap().len(), 1);
}

#[test]
fn a_fish_point_reference_must_name_a_fish_point_of_the_same_level() {
    let error = refusal("map_fishing_area", |level| {
        at(level, 2)["properties"]["FishPoint"] = reference("TargetPoint_C", "", "Target1", 99);
    });
    assert!(error.contains("FishPoint_C"), "{error}");
    let error = refusal("map_fishing_area", |level| {
        at(level, 2)["properties"]["FishPoint"]["ObjectPath"] =
            json!("/Game/Maps/Other/L_Other.99");
    });
    assert!(error.contains("is not an export of"), "{error}");
}
