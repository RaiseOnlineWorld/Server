//! Reading spawner actors from level-export lines (`export.rs`), on small hand-written lines in the
//! shape `ro-uexport` writes (`docs/data/level-export.md` section 3).
#![allow(clippy::unwrap_used, clippy::panic, reason = "test")]

use std::sync::Arc;

use serde_json::{Value, json};

use super::export::{BossPoint, LevelSpawners, SlotEntry, SpawnerClass, Spawns, read_line};
use super::slots::blueprint_member;

const LEVEL: &str = "/Game/Maps/Test/L_Test";

fn reference(index: i64) -> Value {
    json!({"ObjectName": "SceneComponent'L_Test:PersistentLevel.X.Root'", "ObjectPath": format!("{LEVEL}.{index}")})
}

fn root(index: i64, outer: i64, location: [f64; 3], yaw: Option<f64>) -> Value {
    let mut properties =
        json!({"RelativeLocation": {"X": location[0], "Y": location[1], "Z": location[2]}});
    if let Some(yaw) = yaw {
        properties["RelativeRotation"] = json!({"Pitch": 0.0, "Yaw": yaw, "Roll": 0.0});
    }
    json!({"index": index, "class": "SceneComponent", "name": "SceneComp", "outer": "X",
        "outerIndex": outer, "outerClass": "BP_SpawnerSlot_C", "properties": properties})
}

fn actor(index: i64, class: &str, name: &str, properties: Value) -> Value {
    json!({"index": index, "class": class, "name": name, "outer": "PersistentLevel",
        "outerIndex": 9999, "outerClass": "Level", "properties": properties})
}

fn slot_info(ssid: i64, count: i64, reg: f64, max: f64, disappear: f64) -> Value {
    json!({
        "SSid_2_380CE2B8467A4A8C7CCF0899ED3BB042": ssid,
        "Count_4_CD99B8314C8AD31FCE7F8D8DBA4A21FE": count,
        "Name_7_EE4816B948CBA8D999E9DAAD02D866C3": "label",
        "RegTime_10_A64A898E4A3C4610BEFB27A9FC7E804A": reg,
        "DisappearTime_12_30092E3145937A8C34494FAFF2759F1C": disappear,
        "MaxRegTime_15_5860AEB1498418B5354E6D8C7B876CA4": max
    })
}

/// The properties every spawner below TargetPoint has, for actor `name` with root export `root`.
fn slot_properties(name: &str, root_index: i64, slots: Value) -> Value {
    json!({
        "SlotName": {"CultureInvariantString": name},
        "MapName": {"CultureInvariantString": "Test"},
        "SIDSlotAIList": slots,
        "Radius": 200.0,
        "ZoneID": 7000,
        "SlotObjeName": name,
        "RootComponent": reference(root_index),
        "Map Npc": true,
        "EnableSlot": true,
        "IsLoadDB": true,
    })
}

fn field_slot(index: i64, name: &str, root_index: i64) -> Value {
    let mut properties = slot_properties(
        name,
        root_index,
        json!([slot_info(52021, 1, 20.0, 0.0, 60.0)]),
    );
    properties["BigMapHide"] = json!(false);
    properties["DropPremiumLimit"] = json!([]);
    properties["Filter Class"] = json!({"ObjectName": "Class'RecastFilter_UseDefaultArea'", "ObjectPath": "/Script/NavigationSystem"});
    actor(index, "BP_SpawnerSlot_C", name, properties)
}

fn line(exports: Vec<Value>) -> Vec<u8> {
    json!({"path": "RiseOnline/Content/Maps/Test/L_Test.umap", "exports": exports})
        .to_string()
        .into_bytes()
}

fn read(exports: Vec<Value>) -> LevelSpawners {
    read_line(&Arc::from("level-actors.jsonl"), 1, &line(exports))
        .unwrap()
        .unwrap()
}

fn read_error(exports: Vec<Value>) -> String {
    match read_line(&Arc::from("level-actors.jsonl"), 1, &line(exports)) {
        Err(e) => e.to_string(),
        Ok(other) => panic!("expected an error, read {other:?}"),
    }
}

#[test]
fn a_field_slot_gives_its_root_location_switches_entries_and_parameters() {
    let level = read(vec![
        field_slot(1, "Azurak", 2),
        root(2, 1, [-203_618.72, -42_829.4, -1_305.841_7], None),
    ]);
    assert_eq!(level.level_path, LEVEL);
    assert!(level.unknown_classes.is_empty());
    let [spawner] = level.spawners.as_slice() else {
        panic!("{level:?}")
    };
    assert_eq!(spawner.class, SpawnerClass::FieldSlot);
    assert_eq!(spawner.source_reference, "L_Test:PersistentLevel.Azurak");
    // the f32 the level holds, not the nearest f64
    assert_eq!(spawner.position, [-203_618.72_f32, -42_829.4, -1_305.841_7]);
    assert_eq!(spawner.yaw, None);
    let slot = spawner.slot.as_ref().unwrap();
    assert_eq!(
        (
            slot.slot_name.as_str(),
            slot.map_label.as_deref(),
            slot.zone_id
        ),
        ("Azurak", Some("Test"), 7000)
    );
    assert!(slot.is_enabled && slot.is_load_db && slot.is_map_npc && !slot.is_time_boss);
    assert_eq!(slot.radius, 200.0);
    assert_eq!(
        spawner.spawns,
        Spawns::Slots(vec![vec![SlotEntry {
            npc_id: 52021,
            count: 1,
            respawn_time_seconds: 20.0,
            maximum_respawn_time_seconds: 0.0,
            disappear_time_seconds: 60.0,
        }]])
    );
    // an empty DropPremiumLimit is no key
    assert_eq!(
        Value::Object(spawner.parameters.clone()),
        json!({"navigation_filter_class": "RecastFilter_UseDefaultArea"})
    );
}

#[test]
fn a_boss_spawner_resolves_its_point_list_to_boss_points() {
    let mut properties = slot_properties("Boss", 2, slot_info(20105, 1, 3600.0, 14400.0, 10.0));
    for (key, value) in [
        ("IsFinalBoss", json!(false)),
        ("Is Dungeon", json!(false)),
        ("TimeBos", json!(false)),
    ] {
        properties[key] = value;
    }
    properties["pointList"] = json!([reference(3), reference(5)]);
    let point = |index: i64, name: &str, root_index: i64, radius: f64| {
        let mut point = actor(
            index,
            "bossPoint_C",
            name,
            json!({"RootComponent": reference(root_index), "Radius": radius}),
        );
        point["outerClass"] = json!("Level");
        point
    };
    let level = read(vec![
        actor(1, "bossSpawner_C", "Boss", properties),
        root(2, 1, [1.0, 2.0, 3.0], Some(90.0)),
        point(3, "bossPoint_A", 4, 0.0),
        root(4, 3, [20.0, 101_810.0, 20.0], None),
        point(5, "bossPoint_B", 6, 48.127_431),
        root(6, 5, [5.0, 6.0, 7.0], None),
    ]);
    let [spawner] = level.spawners.as_slice() else {
        panic!("{level:?}")
    };
    assert_eq!(spawner.yaw, Some(90.0));
    assert_eq!(
        spawner.points,
        vec![
            BossPoint {
                name: "bossPoint_A".to_owned(),
                position: [20.0, 101_810.0, 20.0],
                radius: 0.0,
            },
            BossPoint {
                name: "bossPoint_B".to_owned(),
                position: [5.0, 6.0, 7.0],
                radius: 48.127_431,
            },
        ]
    );
    assert!(spawner.parameters.is_empty());
}

#[test]
fn a_wave_spawner_reads_its_five_lists_by_difficulty() {
    let mut properties = slot_properties("Wave", 2, json!([slot_info(95011, 20, 0.0, 0.0, 5.0)]));
    properties.as_object_mut().unwrap().remove("MapName");
    for (key, members) in [
        (
            "SIDSlotAIList_Hard",
            json!([slot_info(95025, 20, 0.0, 0.0, 5.0)]),
        ),
        ("SIDSlotAIList_Hell", json!([])),
        (
            "SIDSlotAIList_Death",
            json!([slot_info(12037, 10, 0.0, 0.0, 5.0)]),
        ),
        (
            "SIDSlotAIList_Hero",
            json!([slot_info(12039, 5, 0.0, 0.0, 5.0)]),
        ),
    ] {
        properties[key] = members;
    }
    for (key, value) in [
        ("NewMonsterSpawnTime (SEC)", json!(30)),
        ("MolaEvery(SEC)", json!(60)),
        ("MolaSuresi(SEC)", json!(10)),
        ("DoorOpenAfter(sec)", json!(230.0)),
    ] {
        properties[key] = value;
    }
    let level = read(vec![
        actor(1, "EgyptionEventSpawner_C", "Wave", properties),
        root(2, 1, [0.0, 0.0, 0.0], None),
    ]);
    let spawner = &level.spawners[0];
    let Spawns::Slots(lists) = &spawner.spawns else {
        panic!()
    };
    let lengths: Vec<usize> = lists.iter().map(Vec::len).collect();
    assert_eq!(lengths, [1, 1, 0, 1, 1]);
    assert_eq!(spawner.slot.as_ref().unwrap().map_label, None);
    assert_eq!(
        Value::Object(spawner.parameters.clone()),
        json!({"wave_interval_seconds": 30, "wave_break_every_seconds": 60, "wave_break_seconds": 10, "door_open_after_seconds": 230.0})
    );
}

#[test]
fn towers_and_event_room_actors_have_one_spawn_and_their_parameters() {
    let tower = actor(
        1,
        "AICharacter_ChildKule_C",
        "Kule",
        json!({"RootComponent": reference(2), "SSid": 100000, "Kulessid": 100000, "KuleNation": "Nation::KARUS", "TargetAlan": 2359.994141,
            "RespawnTime": 20.0, "OnDeathDisappearTime": 60.0}),
    );
    let room_actor = actor(
        3,
        "EvennRoomActorSpawner_C",
        "Crystal",
        json!({"RootComponent": reference(4), "SpawnSId": 4321, "ActorRespawnTime": 600.0,
            "ActorDisappearTime": 5.0, "KillPoint": 100, "Nation": "Nation::NONE",
            "ObjeType": "EventObjeType::NewEnumerator0", "SpawnSId_Mage": 0, "IsTeamMode": false, "TeamId": 0}),
    );
    let level = read(vec![
        tower,
        root(2, 1, [1.0, 1.0, 1.0], Some(45.0)),
        room_actor,
        root(4, 3, [2.0, 2.0, 2.0], Some(0.0)),
    ]);
    let [tower, room_actor] = level.spawners.as_slice() else {
        panic!("{level:?}")
    };
    assert_eq!(
        tower.spawns,
        Spawns::Tower {
            npc_id: 100_000,
            respawn_time_seconds: 20.0,
            disappear_time_seconds: 60.0,
        }
    );
    assert!(tower.slot.is_none());
    // 2359.994141 is written for the f32 2359.994140625
    assert_eq!(
        Value::Object(tower.parameters.clone()),
        json!({"tower_nation": "KARUS", "target_area_radius": 2359.994140625})
    );
    assert_eq!(
        room_actor.spawns,
        Spawns::EventRoomActor {
            npc_id: 4321,
            respawn_time_seconds: 600.0,
            disappear_time_seconds: 5.0,
        }
    );
    assert_eq!(
        Value::Object(room_actor.parameters.clone()),
        json!({"kill_point": 100, "nation": "NONE", "object_type": "NewEnumerator0",
            "mage_npc_id": 0, "is_team_mode": false, "team_id": 0})
    );
}

#[test]
fn an_unresolved_property_names_the_level_actor_and_property() {
    let mut slot = field_slot(1, "Azurak", 2);
    slot["properties"]
        .as_object_mut()
        .unwrap()
        .remove("EnableSlot");
    let error = read_error(vec![slot, root(2, 1, [0.0, 0.0, 0.0], None)]);
    assert!(
        error.contains("/Game/Maps/Test/L_Test:Azurak: `EnableSlot` is unresolved"),
        "{error}"
    );
}

#[test]
fn every_member_is_read_or_dropped_with_a_reason() {
    let mut slot = field_slot(1, "Azurak", 2);
    slot["properties"]["OldSlotname"] = json!("");
    let mut scaled = root(2, 1, [0.0, 0.0, 0.0], None);
    scaled["properties"]["RelativeScale3D"] = json!({"X": 2.0, "Y": 2.0, "Z": 2.0});
    let level = read(vec![slot.clone(), scaled]);
    let dropped: Vec<(&str, &str)> = level.spawners[0]
        .dropped
        .iter()
        .map(|d| (d.owner.as_str(), d.member.as_str()))
        .collect();
    assert_eq!(
        dropped,
        [
            ("BP_SpawnerSlot_C root component", "RelativeScale3D"),
            ("BP_SpawnerSlot_C", "OldSlotname"),
        ]
    );
    // a member a client patch adds stops the seed instead of being lost
    slot["properties"]["NewSwitch"] = json!(true);
    let error = read_error(vec![slot, root(2, 1, [0.0, 0.0, 0.0], None)]);
    assert!(
        error.contains("Azurak: member `NewSwitch` is neither read nor dropped"),
        "{error}"
    );
    // a tower whose two copies of its SSID differ is not guessed at
    let tower = actor(
        3,
        "AICharacter_ChildKule_C",
        "Kule",
        json!({"RootComponent": reference(4), "SSid": 100000, "Kulessid": 100001, "KuleNation": "Nation::KARUS", "TargetAlan": 1.0}),
    );
    let error = read_error(vec![tower, root(4, 3, [0.0, 0.0, 0.0], None)]);
    assert!(
        error.contains("Kulessid 100001 differs from SSid 100000"),
        "{error}"
    );
}

#[test]
fn a_point_list_must_refer_to_boss_points_and_a_root_must_not_be_attached() {
    let mut properties = slot_properties("Boss", 2, slot_info(20105, 1, 1.0, 1.0, 1.0));
    for key in ["IsFinalBoss", "Is Dungeon", "TimeBos"] {
        properties[key] = json!(false);
    }
    properties["pointList"] = json!([reference(3)]);
    let error = read_error(vec![
        actor(1, "bossSpawner_C", "Boss", properties),
        root(2, 1, [0.0, 0.0, 0.0], None),
        field_slot(3, "Other", 4),
        root(4, 3, [0.0, 0.0, 0.0], None),
    ]);
    assert!(
        error.contains("pointList refers to a BP_SpawnerSlot_C"),
        "{error}"
    );
    let mut attached = root(2, 1, [0.0, 0.0, 0.0], None);
    attached["properties"]["AttachParent"] = reference(5);
    let error = read_error(vec![field_slot(1, "Azurak", 2), attached]);
    assert!(error.contains("attached to another component"), "{error}");
}

#[test]
fn unknown_spawner_classes_are_listed_and_class_default_lines_skipped() {
    let level = read(vec![
        actor(1, "NewBossSpawner_C", "Strange", json!({})),
        actor(2, "ObjectSpawner_C", "Pearls", json!({})),
        actor(3, "NPC_C", "Merchant", json!({})),
    ]);
    assert!(level.spawners.is_empty());
    assert_eq!(
        level.unknown_classes,
        vec![("Strange".to_owned(), "NewBossSpawner_C".to_owned())]
    );
    let defaults = json!({"path": "x", "classDefaults": {}}).to_string();
    assert_eq!(
        read_line(&Arc::from("f"), 1, defaults.as_bytes()).unwrap(),
        None
    );
}

#[test]
fn blueprint_member_names_lose_their_suffix() {
    assert_eq!(
        blueprint_member("RegTime_10_A64A898E4A3C4610BEFB27A9FC7E804A"),
        "RegTime"
    );
    assert_eq!(
        blueprint_member("MaxRegTime_15_5860AEB1498418B5354E6D8C7B876CA4"),
        "MaxRegTime"
    );
    assert_eq!(
        blueprint_member("Dissolve__Direction_9156"),
        "Dissolve__Direction_9156"
    );
    assert_eq!(blueprint_member("SSid"), "SSid");
}

// K390 (3), RE G5E-Q1: the castle war's crystal and doors and the Sevenfold monument are placed pawns with one spawn.
#[test]
fn the_pawns_of_the_world_events_have_one_spawn_and_their_nation() {
    let crystal = actor(
        1,
        "BP_CastleDefenseWarCrystal_C",
        "BP_CastleDefenseWarCrystal_C_1",
        json!({"RootComponent": reference(2), "SSid": 200002, "SpawnSSid": 200002, "SpawnNation": "Nation::KARUS",
            "ActorRespawnTime": 0.0, "ActorDisappearTime": 0.0, "ReSpawn": true, "RespawnTime": 20.0,
            "OnDeathDisappearTime": 60.0,
            "Tags": ["PawnAtack"], "m_unitType": "UnitType::UnitMonster", "m_bNation": "Nation::NONE"}),
    );
    let door = actor(
        3,
        "BP_CastleDefenseWarInteractableDoor_C",
        "BP_CastleDefenseWarInteractableDoor_C_1",
        json!({"RootComponent": reference(4), "SSid": 200000, "SpawnSSid": 200000, "SpawnNation": "Nation::KARUS",
            "ActorRespawnTime": 3600.0, "RespawnTime": 20.0, "OnDeathDisappearTime": 60.0,
            "DoorStatus": false, "DoorControl": false}),
    );
    let level = read(vec![
        crystal,
        root(2, 1, [1.0, 1.0, 1.0], Some(0.0)),
        door,
        root(4, 3, [2.0, 2.0, 2.0], Some(90.0)),
    ]);
    let [crystal, door] = level.spawners.as_slice() else {
        panic!("{level:?}")
    };
    assert_eq!(crystal.class, SpawnerClass::CastleWarCrystal);
    assert_eq!(
        crystal.spawns,
        Spawns::Pawn {
            npc_id: 200_002,
            respawn_time_seconds: 20.0,
            disappear_time_seconds: 60.0
        }
    );
    assert!(crystal.slot.is_none());
    assert_eq!(
        Value::Object(crystal.parameters.clone()),
        json!({"spawn_nation": "KARUS"})
    );
    assert_eq!(door.class, SpawnerClass::CastleWarDoor);
    assert_eq!(
        door.spawns,
        Spawns::Pawn {
            npc_id: 200_000,
            respawn_time_seconds: 3600.0,
            disappear_time_seconds: 60.0
        }
    );
}

#[test]
fn a_pawn_whose_two_npc_numbers_differ_is_refused() {
    let monument = actor(
        1,
        "BP_SevenfoldMonument_C",
        "BP_SevenfoldMonument_C_3",
        json!({"RootComponent": reference(2), "SSid": 65002, "SpawnSSid": 65003, "SpawnNation": "Nation::NONE",
            "ActorRespawnTime": 0.0, "RespawnTime": 20.0, "OnDeathDisappearTime": 60.0}),
    );
    let error = read_error(vec![monument, root(2, 1, [1.0, 1.0, 1.0], Some(0.0))]);
    assert!(
        error.contains("SSid 65002 differs from SpawnSSid 65003"),
        "{error}"
    );
}

// Export v10 (K390 (3)): a Five Clan crystal of Titan's Arena is a placed pawn with its NPC and kill points.
#[test]
fn a_five_clan_crystal_has_one_spawn_its_nation_and_kill_points() {
    let crystal = actor(
        1,
        "ATeam_Kristal_C",
        "ATeam_Kristal_C_1",
        json!({"RootComponent": reference(2), "SSid": 4317, "SpawnSSid": 4317, "SpawnSSid_Mage": 4317,
            "SpawnNation": "Nation::NONE", "KillPoint": 25, "ActorRespawnTime": 30.0, "RespawnTime": 20.0,
            "OnDeathDisappearTime": 60.0, "bHidden": true, "MapName": "", "RoomActor": null}),
    );
    // Its base names it: `PlayerTown_C.FiveClanCrystal` (export v10), which ties the crystal to the base.
    let base = actor(
        3,
        "PlayerTown_C",
        "PlayerTown_C_1",
        json!({"FiveClanCrystal": {"ObjectName": "ATeam_Kristal_C'L_Test:PersistentLevel.ATeam_Kristal_C_1'",
            "ObjectPath": format!("{LEVEL}.1")}}),
    );
    let level = read(vec![crystal, root(2, 1, [1.0, 1.0, 1.0], Some(0.0)), base]);
    let [crystal] = level.spawners.as_slice() else {
        panic!("{level:?}")
    };
    assert_eq!(crystal.class, SpawnerClass::FiveClanCrystal);
    assert_eq!(
        crystal.spawns,
        Spawns::Pawn {
            npc_id: 4317,
            respawn_time_seconds: 30.0,
            disappear_time_seconds: 60.0
        }
    );
    assert_eq!(
        Value::Object(crystal.parameters.clone()),
        json!({"spawn_nation": "NONE", "kill_points": 25, "base_actor": "PlayerTown_C_1"})
    );
}
