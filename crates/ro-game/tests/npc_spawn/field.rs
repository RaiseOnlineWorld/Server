//! Field slots: the first spawn, the counts, the placement, what never spawns, the clocks.

use super::*;

#[test]
fn every_spawnable_field_entry_is_populated_after_the_first_delay() {
    let mut w = World::of(content(
        vec![
            field("Azurak", 0, vec![entry(MONSTER, 1, 20, 0, 60)]),
            field(
                "Mixed",
                1,
                vec![
                    entry(MONSTER, 2, 20, 0, 60),
                    entry(OTHER_MONSTER, 1, 30, 40, 10),
                ],
            ),
        ],
        &[MONSTER, OTHER_MONSTER],
    ));
    // Nothing at the start, nothing one tick before the first delay (Rise: 15 s after the level
    // begins, SpawnFirstDelayMs).
    assert!(w.npcs().is_empty());
    w.tick_at(FIRST_DELAY - ms(1));
    assert!(w.npcs().is_empty(), "spawned before SpawnFirstDelayMs");
    w.tick_at(FIRST_DELAY);
    let spawned: Vec<(String, u16, NpcId)> = w
        .npcs()
        .iter()
        .map(|(_, n)| {
            (
                n.spawn.point.slot_object_name.clone(),
                n.spawn.entry,
                n.template,
            )
        })
        .collect();
    assert_eq!(
        spawned,
        [
            ("Azurak".to_owned(), 0, MONSTER),
            ("Mixed".to_owned(), 0, MONSTER),
            ("Mixed".to_owned(), 0, MONSTER),
            ("Mixed".to_owned(), 1, OTHER_MONSTER),
        ]
    );
    for (_, npc) in w.npcs() {
        assert_eq!(npc.life, NpcLife::Alive);
        assert_eq!(npc.unit.life, ro_game::unit::Life::Alive);
        assert_eq!(
            (npc.unit.health, npc.unit.max_health),
            (MAX_HEALTH, MAX_HEALTH)
        );
        assert_eq!((npc.unit.mana, npc.unit.max_mana), (MAX_MANA, MAX_MANA));
        assert_eq!(npc.unit.faction, ro_game::unit::Faction::MONSTER);
    }
    // Every body has its own actor id from the spawned range, and nothing is left to schedule.
    let mut ids: Vec<u64> = w.npcs().iter().map(|(_, n)| n.actor_id.get()).collect();
    ids.sort_unstable();
    ids.dedup();
    assert_eq!(ids.len(), 4);
    assert!(
        ids.iter()
            .all(|id| (SPAWNED_IDS.first..=SPAWNED_IDS.last).contains(id))
    );
    assert_eq!(w.instance.spawns().pending(), 0);
    // A later tick spawns nothing more.
    w.tick_at(secs(600));
    assert_eq!(w.npcs().len(), 4);
}

#[test]
fn entry_count_is_respected_per_point() {
    let mut w = World::of(content(
        vec![
            field("Three", 0, vec![entry(MONSTER, 3, 20, 0, 60)]),
            field(
                "TwoAndFive",
                1,
                vec![
                    entry(MONSTER, 2, 20, 0, 60),
                    entry(OTHER_MONSTER, 5, 20, 0, 60),
                ],
            ),
        ],
        &[MONSTER, OTHER_MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    let count = |name: &str, entry: u16| {
        w.npcs()
            .iter()
            .filter(|(_, n)| n.spawn.point.slot_object_name == name && n.spawn.entry == entry)
            .count()
    };
    assert_eq!(count("Three", 0), 3);
    assert_eq!(count("TwoAndFive", 0), 2);
    assert_eq!(count("TwoAndFive", 1), 5);
    assert_eq!(w.npcs().len(), 10);
}

#[test]
fn placement_is_inside_the_radius_and_repeatable_with_a_seed() {
    let points = || {
        vec![
            field("Wide", 0, vec![entry(MONSTER, 50, 20, 0, 60)]),
            SpawnPointDef {
                radius_cm: 0.0,
                ..field("Exact", 1, vec![entry(MONSTER, 2, 20, 0, 60)])
            },
        ]
    };
    let placements = |seed| {
        let mut w = World::new(content(points(), &[MONSTER]), 1, seed);
        w.tick_at(FIRST_DELAY);
        w.npcs()
            .iter()
            .map(|(_, n)| {
                (
                    n.spawn.point.slot_object_name.clone(),
                    n.unit.position,
                    n.unit.yaw_deg,
                )
            })
            .collect::<Vec<_>>()
    };
    let first = placements(7);
    assert_eq!(first.len(), 52);
    // One f32 rounding per coordinate sum (spec 6.4), as the content's placement test allows.
    let rounding = 2.0 * position(1).abs().max_element() * f32::EPSILON;
    for (name, at, yaw) in &first {
        let center = if name == "Wide" {
            position(0)
        } else {
            position(1)
        };
        let radius = if name == "Wide" { 200.0 } else { 0.0 };
        assert!(horizontal(*at, center) <= radius + rounding, "{name} {at}");
        assert_eq!(at.z, center.z, "the point's height (D-5: no navmesh)");
        // G-P3-05 (guessed): a field-slot body faces the point's yaw.
        assert_eq!(*yaw, 37.5);
    }
    // The 50 bodies of the wide point do not stand on one spot.
    let mut spots: Vec<(u32, u32)> = first
        .iter()
        .filter(|(name, ..)| name == "Wide")
        .map(|(_, at, _)| (at.x.to_bits(), at.y.to_bits()))
        .collect();
    spots.sort_unstable();
    spots.dedup();
    assert_eq!(spots.len(), 50);
    // The same seed draws the same spots; another seed others.
    assert_eq!(placements(7), first);
    assert_ne!(placements(8), first);
}

#[test]
fn disabled_point_never_spawns() {
    let mut w = World::of(content(
        vec![
            SpawnPointDef {
                is_enabled: false,
                ..field("Disabled", 0, vec![entry(MONSTER, 2, 20, 0, 60)])
            },
            SpawnPointDef {
                group: SpawnGroupRef {
                    code: "L_Dorion/off".to_owned(),
                    is_enabled: false,
                    is_level_group: true,
                },
                ..field("DisabledGroup", 1, vec![entry(MONSTER, 2, 20, 0, 60)])
            },
            field("Enabled", 2, vec![entry(MONSTER, 1, 20, 0, 60)]),
        ],
        &[MONSTER],
    ));
    w.tick_at(FIRST_DELAY);
    w.tick_at(secs(36_000));
    let names: Vec<String> = w
        .npcs()
        .iter()
        .map(|(_, n)| n.spawn.point.slot_object_name.clone())
        .collect();
    assert_eq!(names, ["Enabled"]);
}

#[test]
fn monster_without_stats_is_never_spawned() {
    // OTHER_MONSTER has no npc_stat row; a third one has a row without combat values.
    let no_values = NpcId(55006);
    let mut w = World::of(
        content(
            vec![
                field(
                    "Mixed",
                    0,
                    vec![
                        entry(OTHER_MONSTER, 2, 20, 0, 60),
                        entry(MONSTER, 1, 20, 0, 60),
                    ],
                ),
                field("Seedless", 1, vec![entry(no_values, 3, 20, 0, 60)]),
            ],
            &[MONSTER],
        )
        .npc_stat(NpcStat::empty(no_values)),
    );
    w.tick_at(FIRST_DELAY);
    w.tick_at(secs(36_000));
    let templates: Vec<NpcId> = w.npcs().iter().map(|(_, n)| n.template).collect();
    assert_eq!(templates, [MONSTER]);
}

#[test]
fn time_bosses_and_hour_windows_are_not_spawned_but_monuments_portals_and_towers_are() {
    // D-10 as ruled: the time bosses stand in event groups (no zone_spawn_group row); hour-window bosses are Phase 7;
    // dungeon slots are listed only. K415 (10): a monument and a portal stand with their level like a field slot of
    // one body; Phase 11 BATCH21-M: so does a guard tower.
    let event_group = SpawnGroupRef {
        code: "L_Dorion/time_boss_09".to_owned(),
        is_enabled: true,
        is_level_group: false,
    };
    let mut points = vec![SpawnPointDef {
        group: event_group,
        ..boss_point("TimeBoss_1", 0, vec![entry(BOSS, 1, 9, 10, 10)], 4, 0.0)
    }];
    for (n, class) in [
        SpawnerClass::Tower,
        SpawnerClass::Monument,
        SpawnerClass::Portal,
        SpawnerClass::BossHourWindow,
        SpawnerClass::Dungeon,
    ]
    .into_iter()
    .enumerate()
    {
        let n = u16::try_from(n).unwrap() + 1;
        points.push(SpawnPointDef {
            class,
            ..field(
                &format!("{class}_{n}"),
                n,
                vec![entry(MONSTER, 1, 20, 0, 60)],
            )
        });
    }
    points.push(field("Field", 9, vec![entry(MONSTER, 1, 20, 0, 60)]));
    let mut w = World::of(content(points, &[MONSTER, BOSS]));
    w.tick_at(FIRST_DELAY);
    w.tick_at(secs(48 * 3600));
    let names: std::collections::BTreeSet<String> = w
        .npcs()
        .iter()
        .map(|(_, n)| n.spawn.point.slot_object_name.clone())
        .collect();
    assert_eq!(
        names,
        [
            "AICharacter_ChildKule_C_1",
            "Field",
            "monomentSpawner_C_2",
            "PortalTimeSpawner_C_3"
        ]
        .map(str::to_owned)
        .into(),
        "the field slot, the tower, the monument and the portal spawn"
    );
}

#[test]
fn new_bodies_start_their_clocks_with_a_random_phase() {
    let phases = |seed| {
        let mut w = World::new(
            content(
                vec![field("Pack", 0, vec![entry(MONSTER, 20, 20, 0, 5)])],
                &[MONSTER],
            ),
            1,
            seed,
        );
        w.tick_at(FIRST_DELAY);
        let first: Vec<(f32, f32)> = w
            .npcs()
            .iter()
            .map(|(_, n)| (n.clocks.think_phase, n.clocks.wander_phase))
            .collect();
        // A revived body draws new phases too.
        let key = w.alive()[0];
        let before = w.npc(key).clocks;
        w.kill(key);
        w.tick_at(FIRST_DELAY + secs(25));
        assert_eq!(w.npc(key).life, NpcLife::Alive);
        assert_ne!(w.npc(key).clocks, before, "the respawn draws new phases");
        first
    };
    let first = phases(3);
    assert_eq!(first.len(), 20);
    for (think, wander) in &first {
        assert!((0.0..1.0).contains(think) && (0.0..1.0).contains(wander));
    }
    // Twenty bodies spawned in one tick do not share one think phase (the boot spike of HDKO).
    let mut thinks: Vec<u32> = first.iter().map(|(t, _)| t.to_bits()).collect();
    thinks.sort_unstable();
    thinks.dedup();
    assert_eq!(thinks.len(), 20);
    assert_eq!(phases(3), first, "the phases repeat with the seed");
}
