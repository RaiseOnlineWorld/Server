//! Spawn points and the Phase 3 selection of what spawns (D-10).

use super::*;

#[tokio::test]
async fn monster_without_combat_stats_is_not_spawnable() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    point(pool, "Azurak", LEVEL_GROUP, "BP_SpawnerSlot_C", &[]).await;
    entry(pool, "Azurak", 0, 52021, Some((20.0, 0.0, 60.0))).await;
    entry(pool, "Azurak", 1, 52022, Some((20.0, 0.0, 60.0))).await;
    combat_ready(pool, 52021).await;
    // Level only: not combat-ready.
    npc_stat(pool, 52022, &[("level", "5", "guessed")]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.spawns.for_level(DORION).len(), 1);
    let report = c.spawns.spawnable(&c.npc_stats);
    let level = report.level(DORION).unwrap();
    assert_eq!(level.spawnable.len(), 1);
    let kept: Vec<NpcId> = level.spawnable[0].entries.iter().map(|e| e.npc).collect();
    assert_eq!(kept, [NpcId(52021)]);
    assert!(level.lines.contains(&SpawnReportLine::Entry {
        point: level.spawnable[0].id.clone(),
        npc: NpcId(52022),
        reason: EntryDrop::NotCombatReady,
    }));
    // No combat-ready entry at all: the point does not spawn.
    exec(
        pool,
        "DELETE FROM content.npc_stat_value_status WHERE npc_id = 52021",
    )
    .await;
    exec(pool, "DELETE FROM content.npc_stat WHERE npc_id = 52021").await;
    let c = load_content(pool).await.unwrap();
    let report = c.spawns.spawnable(&c.npc_stats);
    assert!(report.level(DORION).unwrap().spawnable.is_empty());
}

#[tokio::test]
async fn time_bosses_are_not_spawnable_but_monuments_portals_and_towers_are() {
    // D-10 as ruled 2026-12-12; K415 (10): a monument and a portal whose monster has combat values stand with their
    // level (Death Valley's 65001 and 65014 to 65016, content 1032); Phase 11 BATCH21-M: so does a guard tower
    // (content 1040), with its nation and area from its parameters.
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    group(pool, EVENT_GROUP, true, false).await;
    combat_ready(pool, 21001).await;
    let classes = [
        ("Hour", "bossTimeSpawner_C"),
        ("Monument", "monomentSpawner_C"),
        ("Portal", "PortalTimeSpawner_C"),
        ("Tower", "AICharacter_ChildKule_C"),
        ("Room", "EvennRoomActorSpawner_C"),
        ("Wave", "EgyptionEventSpawner_C"),
        ("Dead", "BP_DeadSpawnerSlot_C"),
        ("Dungeon", "dungeonSpawner_C"),
    ];
    // A wave spawner carries its times, as every one of the level export (Phase 7 Task 11a).
    const WAVE_TIMES: &str = r#"'{"wave_interval_seconds": 30, "wave_break_every_seconds": 300, "wave_break_seconds": 60, "door_open_after_seconds": 10}'"#;
    // A tower carries its nation and area, as every one of the level export.
    const TOWER: &str = r#"'{"tower_nation": "ELMORAD", "target_area_radius": 2980.5322265625}'"#;
    for (name, class) in classes {
        let extra: &[(&str, &str)] = match name {
            "Wave" => &[("parameters", WAVE_TIMES)],
            "Tower" => &[("parameters", TOWER)],
            _ => &[],
        };
        point(pool, name, LEVEL_GROUP, class, extra).await;
        entry(pool, name, 0, 21001, Some((20.0, 0.0, 60.0))).await;
    }
    // A time boss: a bossSpawner_C in an event group, entry with NULL times.
    point(pool, "TimeBoss_1", EVENT_GROUP, "bossSpawner_C", &[]).await;
    entry(pool, "TimeBoss_1", 0, 21001, None).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.spawns.for_level(DORION).len(), classes.len() + 1);
    let report = c.spawns.spawnable(&c.npc_stats);
    let level = report.level(DORION).unwrap();
    let standing: Vec<&str> = level
        .spawnable
        .iter()
        .map(|p| p.id.slot_object_name.as_str())
        .collect();
    assert_eq!(
        standing,
        ["Monument", "Portal", "Tower"],
        "{:#?}",
        level.spawnable
    );
    let tower = level
        .spawnable
        .iter()
        .find(|p| p.class == SpawnerClass::Tower)
        .unwrap();
    assert_eq!(
        c.spawns.guard_tower_of(&tower.id),
        Some(ro_content::GuardTower {
            nation: ro_content::Nation::Elmorad,
            target_area_radius_cm: 2980.5322,
        })
    );
    // No other point is a guard tower.
    assert!(
        level
            .spawnable
            .iter()
            .filter(|p| p.class != SpawnerClass::Tower)
            .all(|p| c.spawns.guard_tower_of(&p.id).is_none())
    );
    let verdict = |class: SpawnerClass| {
        level.lines.iter().find_map(|l| match l {
            SpawnReportLine::Class {
                class: c,
                points,
                spawnable,
                verdict,
                ..
            } if *c == class => Some((*points, *spawnable, *verdict)),
            _ => None,
        })
    };
    assert_eq!(
        verdict(SpawnerClass::BossHourWindow),
        Some((1, 0, ClassVerdict::EventPhase7))
    );
    // They keep their event verdict and stand with their level.
    for class in [
        SpawnerClass::Monument,
        SpawnerClass::Portal,
        SpawnerClass::Tower,
    ] {
        assert_eq!(
            verdict(class),
            Some((1, 1, ClassVerdict::EventPhase7)),
            "{class}"
        );
    }
    for class in [
        SpawnerClass::EventRoomActor,
        SpawnerClass::WaveEvent,
        SpawnerClass::DeadSlot,
    ] {
        assert_eq!(
            verdict(class),
            Some((1, 0, ClassVerdict::OutOfPhase3)),
            "{class}"
        );
    }
    assert_eq!(
        verdict(SpawnerClass::Dungeon),
        Some((1, 0, ClassVerdict::ListedNotSpawned))
    );
    assert!(
        level.lines.iter().any(
            |l| matches!(l, SpawnReportLine::DungeonPoint(p) if p.slot_object_name == "Dungeon")
        )
    );
    assert!(level.lines.contains(&SpawnReportLine::EventGroup {
        class: SpawnerClass::Boss,
        points: 1
    }));
    // The time boss keeps its untimed entry as data, never with a default time.
    let time_boss = c
        .spawns
        .for_level(DORION)
        .iter()
        .find(|p| p.id.slot_object_name == "TimeBoss_1")
        .unwrap();
    assert!(time_boss.entries.is_empty());
    assert_eq!(time_boss.untimed_entries, [NpcId(21001)]);
    assert!(!time_boss.group.is_level_group);
}

/// The client looks a slot up by its stored `SlotName` and never by the name of the actor
/// (`docs/phase-5/re-quests.md`, "The name of a slot"). The two differ in 109 slots of build 2026-12-04.
#[tokio::test]
async fn a_slot_is_named_by_its_slot_name_and_not_by_its_actor() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    let field = "BP_SpawnerSlot_C";
    let named = [("slot_name", "'Tyrant2'")];
    point(pool, "Tyrant2_1", LEVEL_GROUP, field, &named).await;
    point(pool, "Nameless", LEVEL_GROUP, field, &[]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.spawns.for_level(DORION).len(), 2, "vacuum guard");
    let slots = c.spawns.named_slots(DORION);
    let names: Vec<&str> = slots.iter().map(|slot| slot.name.as_str()).collect();
    assert_eq!(names, ["Tyrant2"]);
}

#[tokio::test]
async fn boss_points_load_with_their_locations() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    point(
        pool,
        "Ent",
        LEVEL_GROUP,
        "bossSpawner_C",
        &[("radius", "NULL"), ("yaw", "90")],
    )
    .await;
    entry(pool, "Ent", 0, 20116, Some((18000.0, 21600.0, 60.0))).await;
    for (number, (x, radius)) in [(-1000.5_f32, 0.0_f64), (2000.25, 300.0), (3000.0, 48.5)]
        .into_iter()
        .enumerate()
    {
        exec(
            pool,
            &format!(
                "INSERT INTO content.spawn_point_location VALUES ('{DORION}', 'Ent', {number}, \
                 {x}, 10, 20, {radius}, 'verified', 'test')"
            ),
        )
        .await;
    }
    combat_ready(pool, 20116).await;
    let c = load_content(pool).await.unwrap();
    let ent = &c.spawns.for_level(DORION)[0];
    assert_eq!(ent.class, SpawnerClass::Boss);
    assert_eq!(ent.radius_cm, 0.0, "a NULL radius spawns on the point");
    assert_eq!(ent.placement.rotation.yaw_deg, 90.0);
    let xs: Vec<f32> = ent
        .locations
        .iter()
        .map(|l| l.placement.location_cm.x)
        .collect();
    assert_eq!(xs, [-1000.5, 2000.25, 3000.0]);
    let radii: Vec<f32> = ent.locations.iter().map(|l| l.radius_cm).collect();
    assert_eq!(radii, [0.0, 300.0, 48.5]);
    assert_eq!(c.counts().spawn_locations, 3);
    let report = c.spawns.spawnable(&c.npc_stats);
    let level = report.level(DORION).unwrap();
    assert_eq!(level.spawnable.len(), 1);
    assert!(level.lines.contains(&SpawnReportLine::BossPoint {
        point: ent.id.clone(),
        npcs: vec![NpcId(20116)],
        locations: 3,
        spawnable: true,
    }));
}

#[tokio::test]
async fn disabled_points_are_not_spawnable() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    group(pool, "L_Dorion/off", false, true).await;
    combat_ready(pool, 52021).await;
    point(
        pool,
        "Off",
        LEVEL_GROUP,
        "BP_SpawnerSlot_C",
        &[("is_enabled", "false")],
    )
    .await;
    point(pool, "InOffGroup", "L_Dorion/off", "BP_SpawnerSlot_C", &[]).await;
    point(
        pool,
        "On",
        LEVEL_GROUP,
        "BP_SpawnerSlot_C",
        &[("is_map_npc", "true")],
    )
    .await;
    for name in ["Off", "InOffGroup", "On"] {
        entry(pool, name, 0, 52021, Some((20.0, 0.0, 60.0))).await;
    }
    let c = load_content(pool).await.unwrap();
    let report = c.spawns.spawnable(&c.npc_stats);
    let level = report.level(DORION).unwrap();
    let names: Vec<&str> = level
        .spawnable
        .iter()
        .map(|p| p.id.slot_object_name.as_str())
        .collect();
    assert_eq!(names, ["On"]);
    assert!(level.spawnable[0].is_map_npc);
    assert!(level.lines.contains(&SpawnReportLine::Class {
        class: SpawnerClass::FieldSlot,
        points: 3,
        spawnable: 1,
        disabled: 2,
        verdict: ClassVerdict::Spawned,
    }));
}

#[tokio::test]
async fn spawn_entry_delay_bounds_are_one_sided() {
    // BP_NPC_Base LoadMonsterInfo: random(RegTime, MaxRegTime) only when MaxRegTime is larger.
    let db = empty().await;
    let pool = db.pool();
    group(pool, LEVEL_GROUP, true, true).await;
    point(pool, "Slot", LEVEL_GROUP, "BP_SpawnerSlot_C", &[]).await;
    entry(pool, "Slot", 0, 1, Some((20.0, 0.0, 60.0))).await;
    entry(pool, "Slot", 1, 2, Some((20.0, 10.0, 5.0))).await;
    entry(pool, "Slot", 2, 3, Some((3600.0, 14400.0, 10.0))).await;
    entry(pool, "Slot", 3, 4, Some((1.5, 1.5, 6.0))).await;
    let c = load_content(pool).await.unwrap();
    let entries = &c.spawns.for_level(DORION)[0].entries;
    let bounds: Vec<(u32, u32)> = entries.iter().map(|e| e.delay_bounds_ms()).collect();
    assert_eq!(
        bounds,
        [
            (20_000, 20_000),
            (20_000, 20_000),
            (3_600_000, 14_400_000),
            (1_500, 1_500)
        ]
    );
    assert_eq!(entries[1].respawn_max_ms, 10_000, "stored as read");
    assert_eq!(entries[1].corpse_ms, 5_000);
    assert_eq!(entries[2].corpse_ms, 10_000);
    assert!(entries[0].is_fixed_delay() && !entries[2].is_fixed_delay());
}

/// What an event-room actor is worth loads from its parameters (`KillPoint` and `Nation` of `EvennRoomActorSpawner_C`,
/// Phase 11 WP-A): a crystal of a nation has that owner, a crystal of nobody none, and a point of 0 is worth nothing.
#[tokio::test]
async fn event_room_actors_load_what_they_are_worth() {
    let db = empty().await;
    let pool = db.pool();
    group(pool, EVENT_GROUP, true, false).await;
    let actors = [
        ("Balance", r#"'{"kill_point": 5, "nation": "NONE"}'"#),
        ("Order", r#"'{"kill_point": 15, "nation": "KARUS"}'"#),
        ("Chaos", r#"'{"kill_point": 15, "nation": "ELMORAD"}'"#),
        ("Wall", r#"'{"kill_point": 0, "nation": "KARUS"}'"#),
    ];
    for (name, parameters) in actors {
        let extra = [("parameters", parameters)];
        point(pool, name, EVENT_GROUP, "EvennRoomActorSpawner_C", &extra).await;
    }
    // Another class with the same key is no event-room actor (a tower of no nation: since BATCH21-M every placed tower
    // names its `tower_nation`, as the level export does).
    let tower = [(
        "parameters",
        r#"'{"kill_point": 50, "tower_nation": "NONE"}'"#,
    )];
    point(
        pool,
        "Tower",
        EVENT_GROUP,
        "AICharacter_ChildKule_C",
        &tower,
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let worth = |name: &str| {
        c.spawns.objective_of(&ro_content::SpawnPointId {
            level_path: DORION.to_owned(),
            slot_object_name: name.to_owned(),
        })
    };
    let of = |kill_point, owner| Some(ro_content::RoomObjective { kill_point, owner });
    assert_eq!(worth("Balance"), of(5, None));
    assert_eq!(worth("Order"), of(15, Some(ro_content::Nation::Karus)));
    assert_eq!(worth("Chaos"), of(15, Some(ro_content::Nation::Elmorad)));
    assert_eq!(worth("Wall"), None);
    assert_eq!(worth("Tower"), None);
}
