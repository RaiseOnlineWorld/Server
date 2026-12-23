//! The extractors of group 14f on small fixtures: the region parts of `level_actor` with resolved
//! values, their stop on every value the export could leave unresolved (the real snapshot resolves
//! them all since task 14E-2), and the errors of `level_actor` and `monster_info`.

use std::collections::BTreeMap;
use std::fs;

use ro_import::ImportError;
use ro_import::extract::ExtractorRegistry;
use ro_import::source::{IdMaps, read_table};
use ro_import::value::Cell;
use serde_json::{Value, json};

use super::common::Fixture;
use super::{mapping, repository};

const LEVELS: &str = "data/levels/level-actors.jsonl";
const LEVEL: &str = "/Game/Maps/Test/L_Test";

/// An object reference to export `index` of the test level.
fn reference(index: i64) -> Value {
    json!({ "ObjectName": format!("Object'L_Test:PersistentLevel.{index}'"), "ObjectPath": format!("{LEVEL}.{index}") })
}

fn export(index: i64, class: &str, name: &str, outer: i64, properties: Value) -> Value {
    let top = outer == 0;
    json!({
        "index": index, "class": class, "classChain": [class], "name": name,
        "outer": if top { "PersistentLevel" } else { "Actor" }, "outerIndex": outer,
        "outerClass": if top { "Level" } else { "Actor_C" }, "template": "/Script/Test.Default__X",
        "properties": properties, "origins": {}
    })
}

fn root(index: i64, outer: i64, x: f64) -> Value {
    export(
        index,
        "SceneComponent",
        "Root",
        outer,
        json!({ "RelativeLocation": {"X": x, "Y": 2.0, "Z": 3.0}, "RelativeRotation": {"Pitch": 0.0, "Yaw": 90.0, "Roll": 0.0}, "RelativeScale3D": {"X": 1.0, "Y": 1.0, "Z": 1.0}, "AttachParent": null }),
    )
}

fn point(in_val: f64, quaternion: bool) -> Value {
    let vector = |v: f64| {
        if quaternion {
            json!({"X": v, "Y": 0.0, "Z": 0.0, "W": 1.0, "IsNormalized": true, "Size": 1.0, "SizeSquared": 1.0})
        } else {
            json!({"X": v, "Y": 0.0, "Z": 0.0})
        }
    };
    json!({ "InVal": in_val, "OutVal": vector(in_val), "ArriveTangent": vector(0.5), "LeaveTangent": vector(0.5), "InterpMode": "EInterpCurveMode::CIM_CurveAuto" })
}

fn spline(index: i64, outer: i64, position_points: usize) -> Value {
    let positions: Vec<Value> = (0..position_points)
        .map(|i| point(f64::from(u32::try_from(i).unwrap()), false))
        .collect();
    export(
        index,
        "SplineComponent",
        "Spline",
        outer,
        json!({ "SplineCurves": { "position": {"Points": positions}, "Rotation": {"Points": [point(0.0, true)]}, "Scale": {"Points": [point(0.0, false)]}, "ReparamTable": {"Points": []} }, "bSplineHasBeenEdited": true }),
    )
}

/// A level with a box region, a special region area (and the location point it names) and a special
/// skill area, every value resolved.
fn level() -> Value {
    let wiring = json!({ "Components": [], "OnActorBeginOverlap": {}, "OnActorEndOverlap": {}, "UberGraphFrame": {}, "mesh": null, "Material": null });
    let mut special = json!({
        "RootComponent": reference(11), "SplineComponent": reference(12),
        "AreaName": "Arena", "AreaInMessage": "in", "AreaOutMessage": "out",
        "RegionInfo": [{"AreaInfoFlag": "SpecialAreaInfo::Arena", "AreaNation": "Nation::ALL"}],
        "ProteanBasePoint": reference(40), "LunaskarBasePoint": reference(40),
        "ProteanBaseRadius": 500.0, "LunaskarBaseRadius": 600.0, "RoomNumber": 2
    });
    let mut skill = json!({
        "RootComponent": reference(21), "SplineComponent": reference(22),
        "AreaName": "Blocked", "AreaInMessage": "in", "AreaOutMessage": "out",
        "BlockedSkillList": {"WarriorSkillList": [], "RogueSkillList": [30326358, 30325374], "MageSkillList": [], "PriestSkillList": []},
        "EnabledSkillList": {"WarriorSkillList": [], "RogueSkillList": [], "MageSkillList": [30320522], "PriestSkillList": []},
        "OverrideSkillInfoList": []
    });
    for target in [&mut special, &mut skill] {
        for (k, v) in wiring.as_object().unwrap() {
            target[k] = v.clone();
        }
    }
    json!({ "path": "RiseOnline/Content/Maps/Test/L_Test.umap", "exports": [
        export(1, "Region_C", "Region1", 0, json!({
            "RootComponent": reference(2), "Volume": reference(2), "Billboard": null, "RegionName": "Forest",
            "isFastRegion": true, "CheckRegion": true, "BlueprintCreatedComponents": [], "UberGraphFrame": {},
            "PrimaryActorTick": {}, "bGenerateOverlapEventsDuringLevelStreaming": true
        })),
        export(2, "BoxComponent", "Volume", 1, json!({
            "RelativeLocation": {"X": 10.0, "Y": 20.0, "Z": 30.0}, "RelativeRotation": {"Pitch": 0.0, "Yaw": 0.0, "Roll": 0.0},
            "RelativeScale3D": {"X": 2.0, "Y": 2.0, "Z": 2.0}, "BoxExtent": {"X": 100.0, "Y": 200.0, "Z": 300.0}
        })),
        export(10, "BP_SpecialRegionArea_C", "Arena1", 0, special),
        root(11, 10, 1.0),
        spline(12, 10, 2),
        export(20, "BP_SpecialSkillArea_C", "Skill1", 0, skill),
        root(21, 20, 5.0),
        spline(22, 20, 1),
        export(40, "LocationPoint_C", "LocationPoint2", 0, json!({"Juraid_DoorNum": 1})),
        root(41, 40, 7.0),
    ]})
}

fn rows(table: &str, level: &Value) -> Result<Vec<Vec<Cell>>, ImportError> {
    let mut fixture = Fixture::new();
    fixture.file(LEVELS, format!("{level}\n"));
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    read_table(
        &mapping(table),
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok(rows)
}

fn text(s: &str) -> Cell {
    Cell::Text(s.to_owned())
}

#[test]
fn the_region_parts_emit_resolved_regions_points_and_skill_rules() {
    let level = level();
    let regions = rows("map_region", &level).unwrap();
    assert_eq!(regions.len(), 3);
    // box region: transform of its root (the Volume), box extent, name, fast flag; the rest NULL
    let box_region = &regions[0];
    assert_eq!(
        box_region[..3],
        [text(LEVEL), text("Region1"), text("Region_C")]
    );
    assert_eq!(
        box_region[3..6],
        [Cell::Double(10.0), Cell::Double(20.0), Cell::Double(30.0)]
    );
    assert_eq!(
        box_region[12..15],
        [
            Cell::Double(100.0),
            Cell::Double(200.0),
            Cell::Double(300.0)
        ]
    );
    assert_eq!(box_region[15..17], [text("Forest"), Cell::Boolean(true)]);
    assert!(box_region[17..].iter().all(|c| *c == Cell::Null));
    // special region area: base points by actor name, radii, room
    let arena = &regions[1];
    assert_eq!(arena[3], Cell::Double(1.0));
    assert_eq!(arena[12..15], [Cell::Null, Cell::Null, Cell::Null]);
    assert_eq!(arena[15], text("Arena"));
    assert_eq!(arena[18..20], [Cell::SmallInt(8), Cell::SmallInt(0)]);
    assert_eq!(arena[27..29], [text("in"), text("out")]);
    assert_eq!(
        arena[29..],
        [
            text("LocationPoint2"),
            text("LocationPoint2"),
            Cell::Real(500.0),
            Cell::Real(600.0),
            Cell::Integer(2)
        ]
    );

    let points = rows("map_region_point", &level).unwrap();
    // 2 + 1 + 1 points of the arena, 1 + 1 + 1 of the skill area
    assert_eq!(points.len(), 7);
    let curves: Vec<_> = points
        .iter()
        .map(|p| (p[1].clone(), p[2].clone(), p[3].clone()))
        .collect();
    assert_eq!(
        curves[0],
        (text("Arena1"), text("Position"), Cell::SmallInt(0))
    );
    assert_eq!(
        curves[2],
        (text("Arena1"), text("Rotation"), Cell::SmallInt(0))
    );
    // a position point has no W; a rotation point has the W of its quaternions
    assert_eq!(points[1][9], Cell::Null);
    assert_eq!(points[2][9], Cell::Double(1.0));
    assert_eq!(points[2][16..], [Cell::Double(1.0), Cell::Double(1.0)]);
    assert_eq!(points[0][5], Cell::SmallInt(1));

    let rules = rows("map_region_skill_rule", &level).unwrap();
    assert_eq!(
        rules,
        [
            vec![
                text(LEVEL),
                text("Skill1"),
                text("BlockedSkillList"),
                text("RogueSkillList"),
                Cell::SmallInt(0),
                Cell::Integer(30_326_358)
            ],
            vec![
                text(LEVEL),
                text("Skill1"),
                text("BlockedSkillList"),
                text("RogueSkillList"),
                Cell::SmallInt(1),
                Cell::Integer(30_325_374)
            ],
            vec![
                text(LEVEL),
                text("Skill1"),
                text("EnabledSkillList"),
                text("MageSkillList"),
                Cell::SmallInt(0),
                Cell::Integer(30_320_522)
            ],
        ]
    );
}

#[test]
fn an_unmapped_property_of_an_owned_actor_is_an_error() {
    let mut level = level();
    level["exports"][0]["properties"]["NewSetting"] = json!(1);
    match rows("map_region", &level) {
        Err(ImportError::UnknownInputPath { paths, .. }) => {
            assert_eq!(paths, ["exports[*].properties.NewSetting"]);
        }
        other => panic!("{:?}", other.map(|r| r.len())),
    }
    // the same property of an actor another part reads is dropped with it
    let mut level = self::level();
    level["exports"][8]["properties"]["NewSetting"] = json!(1);
    assert_eq!(rows("map_region", &level).unwrap().len(), 3);
}

#[test]
fn a_value_absent_after_resolution_stops_the_extractor() {
    for (export, property, table) in [
        (2, "RoomNumber", "map_region"),
        (2, "ProteanBaseRadius", "map_region"),
        (2, "LunaskarBaseRadius", "map_region"),
        (0, "isFastRegion", "map_region"),
        (5, "EnabledSkillList", "map_region_skill_rule"),
        // a spline that stores no SplineCurves at all
        (4, "SplineCurves", "map_region_point"),
    ] {
        let mut level = level();
        level["exports"][export]["properties"]
            .as_object_mut()
            .unwrap()
            .remove(property);
        match rows(table, &level) {
            Err(ImportError::Row { msg, .. }) => {
                assert!(
                    msg.contains(&format!(".{property}` is unresolved")),
                    "{msg}"
                );
                assert!(msg.starts_with(LEVEL), "{msg}");
            }
            other => panic!("{property}: {:?}", other.map(|r| r.len())),
        }
    }
    // a class list the SkillDataWithClasses struct does not store is unresolved, not empty
    let mut level = self::level();
    level["exports"][5]["properties"]["BlockedSkillList"]
        .as_object_mut()
        .unwrap()
        .remove("PriestSkillList");
    match rows("map_region_skill_rule", &level) {
        Err(ImportError::Row { msg, .. }) => {
            assert!(
                msg.contains("`BlockedSkillList.PriestSkillList` is unresolved"),
                "{msg}"
            );
        }
        other => panic!("{:?}", other.map(|r| r.len())),
    }
    // a member that is not in the SDK struct is an unmapped input path
    let mut level = self::level();
    level["exports"][5]["properties"]["EnabledSkillList"]["KurianSkillList"] = json!([1]);
    assert!(matches!(
        rows("map_region_skill_rule", &level),
        Err(ImportError::UnknownInputPath { paths, .. }) if paths == ["exports[*].properties.EnabledSkillList.KurianSkillList[*]"]
    ));
    // OverrideSkillInfoList must be resolved, and empty
    let mut level = self::level();
    level["exports"][5]["properties"]
        .as_object_mut()
        .unwrap()
        .remove("OverrideSkillInfoList");
    assert!(
        matches!(rows("map_region", &level), Err(ImportError::Row { msg, .. }) if msg.contains("`BP_SpecialSkillArea_C.OverrideSkillInfoList` is unresolved"))
    );
    let mut level = self::level();
    level["exports"][5]["properties"]["OverrideSkillInfoList"] = json!([{"Skill": 1}]);
    assert!(
        matches!(rows("map_region", &level), Err(ImportError::Row { msg, .. }) if msg.contains("has entries"))
    );
    // a curve the spline does not store
    let mut level = self::level();
    level["exports"][4]["properties"]["SplineCurves"]
        .as_object_mut()
        .unwrap()
        .remove("Rotation");
    match rows("map_region_point", &level) {
        Err(ImportError::Row { msg, .. }) => assert!(msg.contains("Rotation curve"), "{msg}"),
        other => panic!("{:?}", other.map(|r| r.len())),
    }
    // more than one RegionInfo entry, an unknown enum member
    let mut level = self::level();
    level["exports"][2]["properties"]["RegionInfo"] = json!([
        {"AreaInfoFlag": "SpecialAreaInfo::Arena", "AreaNation": "Nation::ALL"},
        {"AreaInfoFlag": "SpecialAreaInfo::Arena", "AreaNation": "Nation::ALL"}
    ]);
    assert!(
        matches!(rows("map_region", &level), Err(ImportError::Row { msg, .. }) if msg.contains("exactly 1"))
    );
    let mut level = self::level();
    level["exports"][2]["properties"]["RegionInfo"][0]["AreaNation"] = json!("Nation::MARS");
    assert!(
        matches!(rows("map_region", &level), Err(ImportError::Row { msg, .. }) if msg.contains("Nation::MARS"))
    );
}

/// The second line of the real `monster-info.jsonl` (a row without a key suffix; the first is
/// `5605_0`), changed by `change`, as the only line.
fn monster_rows(table: &str, change: impl Fn(&mut Value)) -> Result<Vec<Vec<Cell>>, ImportError> {
    let path = repository().join("data/builds/2026-12-04/data/database/monster-info.jsonl");
    let text = fs::read_to_string(path).unwrap();
    let mut line: Value = serde_json::from_str(text.lines().nth(1).unwrap()).unwrap();
    change(&mut line);
    let mut fixture = Fixture::new();
    fixture.file("data/database/monster-info.jsonl", format!("{line}\n"));
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    read_table(
        &mapping(table),
        &fixture.snapshot(),
        &registry,
        &IdMaps::default(),
        &mut |row| {
            rows.push(row);
            Ok(())
        },
    )?;
    Ok(rows)
}

#[test]
fn monster_info_refuses_unknown_shapes_and_members() {
    // unchanged: one template row
    assert_eq!(monster_rows("npc_template", |_| {}).unwrap().len(), 1);
    let error = |table: &str, change: &dyn Fn(&mut Value)| match monster_rows(table, change) {
        Err(ImportError::Row { msg, .. }) => msg,
        other => panic!("{table}: {:?}", other.map(|r| r.len())),
    };
    let msg = error("npc_template", &|l| {
        l["newKey"] = json!(1);
    });
    assert!(msg.contains("newKey"), "{msg}");
    let msg = error("npc_template", &|l| l["rowKey"] = json!("12a"));
    assert!(msg.contains("12a"), "{msg}");
    let msg = error("npc_template", &|l| l["meleeSkillWaitDelay"] = json!([1.0]));
    assert!(msg.contains("2 values"), "{msg}");
    let msg = error("npc_ai_setting", &|l| {
        l["ai"]["InitialBehavior"] = json!("Enum_BehaviorType::NewEnumerator99");
    });
    assert!(msg.contains("NewEnumerator99"), "{msg}");
    let msg = error("npc_ai_trigger", &|l| {
        l["ai"]["IdleSetting"]["IdleBehaviorConfig"]["HealthTriggers"] = json!([{"Health": 1}]);
    });
    assert!(msg.contains("HealthTriggers"), "{msg}");
    let msg = error("npc_ai_behavior", &|l| {
        l["ai"]["IdleSetting"]["IdleBehaviorConfig"]["TargetTags"] = json!(["a", "b", "c"]);
    });
    assert!(msg.contains("3 target tags"), "{msg}");
    let msg = error("npc_ai_behavior", &|l| {
        l["ai"]["HitSetting"]["HitBehaviorConfig"]["Extra"] = json!(1);
    });
    assert!(msg.contains("Extra"), "{msg}");
}

#[test]
fn monster_info_drops_the_melee_attack_speed_of_client_17() {
    // `AttackSetting.Melee.MeleAtackSpeed` exists since 17.0.0 and its meaning is not resolved: the
    // rows are the same with and without it. Any other new member of the struct still stops the import.
    let speed = |l: &mut Value| l["ai"]["AttackSetting"]["Melee"]["MeleAtackSpeed"] = json!(0.8);
    for part in ["npc_ai_setting", "npc_ai_behavior", "npc_ai_trigger"] {
        let before = monster_rows(part, |_| {}).unwrap();
        assert!(!before.is_empty(), "vacuum guard: {part}");
        assert_eq!(monster_rows(part, speed).unwrap(), before, "{part}");
        assert!(
            monster_rows(part, |l| {
                l["ai"]["AttackSetting"]["Melee"]["Extra"] = json!(1);
            })
            .is_err(),
            "{part}"
        );
    }
}

#[test]
fn monster_info_imports_the_length_of_each_config_s_montage_list() {
    // G-P3-70: the s2c 0x26 index of a monster's basic swing selects into the AttackMelee
    // configuration's `Animations` list, so the import keeps each list's length
    // (`npc_ai_behavior.animation_count`); the montage assets themselves stay client presentation.
    const MELEE: &str = "AttackSetting.Melee.AttackMeleeBehaviorConfig";
    const RANGED: &str = "AttackSetting.Ranged.AttackRangedBehaviorConfig";
    const IDLE: &str = "IdleSetting.IdleBehaviorConfig";
    let montage = |n: usize| json!({ "ObjectName": format!("AnimMontage'M{n}_Montage'"), "ObjectPath": format!("/Game/M{n}_Montage.0") });
    let rows = monster_rows("npc_ai_behavior", |l| {
        let ai = &mut l["ai"];
        ai["AttackSetting"]["Melee"]["AttackMeleeBehaviorConfig"]["Animations"] =
            json!([montage(0), montage(1), montage(2)]);
        ai["AttackSetting"]["Ranged"]["AttackRangedBehaviorConfig"]["Animations"] =
            json!([montage(3)]);
        ai["IdleSetting"]["IdleBehaviorConfig"]["Animations"] = json!([]);
    })
    .unwrap();
    let m = mapping("npc_ai_behavior");
    let at = |column: &str| m.columns.iter().position(|c| c.target == column).unwrap();
    let counts: BTreeMap<String, Cell> = rows
        .iter()
        .map(|row| {
            let Cell::Text(config) = &row[at("behavior_configuration")] else {
                panic!("{row:?}");
            };
            (config.clone(), row[at("animation_count")].clone())
        })
        .collect();
    // vacuum guard: one row per behaviour configuration
    assert_eq!(counts.len(), 10, "{counts:?}");
    assert_eq!(counts[MELEE], Cell::SmallInt(3));
    assert_eq!(counts[RANGED], Cell::SmallInt(1));
    assert_eq!(counts[IDLE], Cell::SmallInt(0));
    // a montage list that is no list is refused, never counted as empty
    match monster_rows("npc_ai_behavior", |l| {
        l["ai"]["HitSetting"]["HitBehaviorConfig"]["Animations"] = json!("HIT_Montage");
    }) {
        Err(ImportError::Row { msg, .. }) => assert!(msg.contains("list"), "{msg}"),
        other => panic!("{:?}", other.map(|r| r.len())),
    }
}
