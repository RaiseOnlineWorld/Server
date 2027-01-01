//! The guard towers (Phase 11 BATCH21-M; user report 2026-12-31: the enemy nation's towers of Death Valley did not
//! shoot): a tower stands with its level, takes the nearest player of the other nation inside its area and swings at
//! it on its attack clock; it never takes a player of its own nation, nor one outside its area, and its think changes
//! nothing before the apply phase (R-ARCH-2).

use super::*;
use ro_content::{GuardTower, Nation, NpcTemplate, RawBoxLife};
use ro_game::effect::Effect;
use ro_game::unit::{ActorId, Faction};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::ActorSpawnFullList;

/// The guard tower's NPC (the level's `SSid` of every `AICharacter_ChildKule_C`).
const TOWER: NpcId = NpcId(100_000);
/// The area of the Death Valley towers (`TargetAlan` 2359.994140625 of 36 of its 44).
const AREA_CM: f32 = 2359.994;
/// The tower's attack interval in these tests.
const TOWER_DELAY_MS: u32 = 1240;

/// A guard tower of Karus at point 1: one body, no slot (`is_map_npc` false), corpse 60 s.
fn tower_point() -> SpawnPointDef {
    SpawnPointDef {
        id: SpawnPointId {
            level_path: crate::common::DORION_LEVEL.to_owned(),
            slot_object_name: "HumanKule14_31".to_owned(),
        },
        class: SpawnerClass::Tower,
        is_map_npc: false,
        entries: vec![SpawnEntryDef {
            npc: TOWER,
            count: 1,
            respawn_min_ms: 20_000,
            respawn_max_ms: 20_000,
            corpse_ms: 60_000,
        }],
        ..point(1, TOWER, 1, 0.0)
    }
}

/// The tower's stat row: the recorded name, level, HP and MP (D6A-V; content 1040), the interval of these tests.
fn tower_stat() -> NpcStat {
    let guessed = |value| {
        Some(Stat {
            value,
            status: ValueStatus::Guessed,
        })
    };
    NpcStat {
        name: Some(Stat {
            value: "Tower".to_owned(),
            status: ValueStatus::Observed,
        }),
        level: guessed(70),
        maximum_health: guessed(1_000_000),
        maximum_mana: guessed(2000),
        damage: guessed(20),
        defense: guessed(15),
        attack_delay: Some(Stat {
            value: RawAttackDelay(TOWER_DELAY_MS as f32),
            status: ValueStatus::Guessed,
        }),
        ..NpcStat::empty(TOWER)
    }
}

/// A world with one Karus guard tower, spawned: the world, its key and its place.
fn karus_tower() -> (World, NpcKey, Vec3) {
    let point = tower_point();
    let id = point.id.clone();
    let builder = content(vec![point], Vec::new())
        .npc_stat(tower_stat())
        .guard_tower(
            id,
            GuardTower {
                nation: Nation::Karus,
                target_area_radius_cm: AREA_CM,
            },
        );
    let w = World::spawned(builder);
    let tower = w.the_npc();
    let at = w.npc(tower).unit.position;
    (w, tower, at)
}

/// Adds player `c` of `nation` at `at` (see [`World::add_player`]).
fn add_of(w: &mut World, c: i64, nation: Nation, at: Vec3) -> PlayerId {
    let id = w.add_player(c, at);
    w.instance.player_mut(id).unwrap().unit.faction = Faction(nation);
    id
}

#[test]
fn a_tower_stands_for_its_nation() {
    let (w, tower, at) = karus_tower();
    let npc = w.npc(tower);
    assert_eq!(npc.template, TOWER);
    assert_eq!(at, position(1), "on its point");
    assert_eq!(
        npc.guard,
        Some(GuardTower {
            nation: Nation::Karus,
            target_area_radius_cm: AREA_CM,
        })
    );
    assert_eq!(npc.unit.faction, Faction(Nation::Karus));
    assert_eq!(npc.unit.max_health, 1_000_000);
}

/// The official entry of a Karus tower (D6A-V, zone TCP port 26000, the `Tower` entry of actor 271): our body writes
/// the same bytes, its nation 1 and its stat row's name `Tower` included (K420), over the client template's `Oracle`.
#[test]
fn a_towers_entry_carries_its_nation_and_its_server_name() {
    let (mut w, tower, _) = karus_tower();
    w.npc_mut(tower).actor_id = ActorId::new(271).unwrap();
    let template = NpcTemplate {
        npc_id: TOWER,
        name: "Oracle".to_owned(),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: 0.0,
        capsule_radius_cm: 0.0,
        pawn_capsule_height_cm: 0.0,
        pawn_capsule_radius_cm: 0.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 23,
        npc_title: 0,
        is_target_select_disabled: true,
        box_life: RawBoxLife(0.0),
    };
    let entry = w
        .npc(tower)
        .spawn_list_entry(&template, &tower_stat())
        .unwrap();
    assert_eq!(entry.character.nation, Nation::Karus);
    let mut written = Vec::new();
    TcpMessage::ActorSpawnFullList(ActorSpawnFullList {
        entries: vec![entry],
    })
    .encode(&mut written)
    .unwrap();
    let official = bytes(
        // The name tail is every monster entry's (`tcp.actor.monster_list_tail_kind` 3 with an empty name, 734 of 734
        // captured entries); the D6A-V entry's own tail bytes are not on file.
        "030501000000010f0100000000000040420f0040420f00d0070000d007000001020500546f77657246000040420f0040420f00ffffffff0300000000",
    );
    assert_eq!(written, official);
    // A stat row without a name sends the template's (every monster of the captures).
    let unnamed = NpcStat {
        name: None,
        ..tower_stat()
    };
    let entry = w.npc(tower).spawn_list_entry(&template, &unnamed).unwrap();
    let short = entry.character.short_body.unwrap();
    assert_eq!(short.player_name.to_ascii(), Some("Oracle"));
}

#[test]
fn a_tower_attacks_an_enemy_nation_player_in_its_area() {
    let (mut w, tower, at) = karus_tower();
    let enemy = add_of(&mut w, 1, Nation::Elmorad, east(at, 1500.0));
    let taken = w.run_until(SCAN + TICK, |w| {
        w.target(tower) == Some(UnitRef::Player(enemy))
    });
    assert!(taken, "{:?}", w.npc(tower).ai);
    assert!(matches!(w.npc(tower).ai, AiState::Attack { .. }));
    // Its first swing comes with the think that takes the target: the monster hit's apply ran (a miss included).
    assert_eq!(
        w.npc(tower).unit.combat.target,
        Some(UnitRef::Player(enemy))
    );
    let first = w.npc(tower).unit.combat.last_basic_hit_at.unwrap();
    // One swing per interval: the next one lands one interval later, not sooner.
    w.run_until(
        Duration::from_millis(u64::from(TOWER_DELAY_MS)) + SCAN,
        |w| w.npc(tower).unit.combat.last_basic_hit_at != Some(first),
    );
    let second = w.npc(tower).unit.combat.last_basic_hit_at.unwrap();
    assert!(second > first, "a second swing");
    assert!(
        second - first >= Duration::from_millis(u64::from(TOWER_DELAY_MS)),
        "{:?}",
        second - first
    );
    // It never moved.
    assert_eq!(w.npc(tower).unit.position, at);
}

#[test]
fn a_tower_ignores_its_own_nation_and_players_outside_its_area() {
    let (mut w, tower, at) = karus_tower();
    let friend = add_of(&mut w, 1, Nation::Karus, east(at, 300.0));
    // Just outside the area.
    let far = add_of(&mut w, 2, Nation::Elmorad, east(at, AREA_CM + 50.0));
    w.run(secs(10));
    assert!(
        matches!(w.npc(tower).ai, AiState::Idle { .. }),
        "{:?}",
        w.npc(tower).ai
    );
    assert_eq!(w.npc(tower).unit.combat.target, None, "no swing at all");
    for p in [friend, far] {
        assert_eq!(
            w.instance.player(p).unwrap().player.unit.health,
            PLAYER_HEALTH
        );
    }
    // The enemy steps inside: taken; it steps out again: dropped, and the friend is still never taken.
    w.move_player(far, east(at, AREA_CM - 50.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(tower)
        == Some(UnitRef::Player(far))));
    w.move_player(far, east(at, AREA_CM + 500.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(tower).is_none()));
    assert_ne!(w.target(tower), Some(UnitRef::Player(friend)));
}

#[test]
fn a_tower_takes_the_nearest_enemy() {
    let (mut w, tower, at) = karus_tower();
    let _farther = add_of(&mut w, 1, Nation::Elmorad, east(at, 2000.0));
    let nearer = add_of(&mut w, 2, Nation::Elmorad, east(at, -900.0));
    let _friend = add_of(&mut w, 3, Nation::Karus, east(at, 100.0));
    assert!(w.run_until(SCAN + TICK, |w| w.target(tower).is_some()));
    assert_eq!(w.target(tower), Some(UnitRef::Player(nearer)));
}

/// R-ARCH-2: the tower's think is part of compute: it proposes the swing as an effect and changes neither the tower
/// nor its target until the apply phase.
#[test]
fn a_towers_think_changes_nothing_before_the_apply() {
    let (mut w, tower, at) = karus_tower();
    let enemy = add_of(&mut w, 1, Nation::Elmorad, east(at, 1000.0));
    // Run up to the tick before the first think that sees the enemy.
    let mut proposed = Vec::new();
    for _ in 0..40 {
        proposed = w.peek();
        if proposed
            .iter()
            .any(|e| matches!(e, Effect::NpcAttack { npc, .. } if *npc == tower))
        {
            break;
        }
        w.step();
    }
    let attack = proposed
        .iter()
        .find(|e| matches!(e, Effect::NpcAttack { npc, .. } if *npc == tower));
    assert!(
        matches!(attack, Some(Effect::NpcAttack { target, .. }) if *target == UnitRef::Player(enemy)),
        "{proposed:?}"
    );
    // Compute again from the same state: the same proposal, and the state is untouched.
    let before = (w.npc(tower).ai, w.npc(tower).memory.clone());
    let again = w.peek();
    assert_eq!(again.len(), proposed.len());
    assert_eq!((w.npc(tower).ai, w.npc(tower).memory.clone()), before);
    assert_eq!(w.npc(tower).unit.combat.target, None);
    assert_eq!(
        w.instance.player(enemy).unwrap().player.unit.health,
        PLAYER_HEALTH
    );
    // The tick applies it.
    w.step();
    assert_eq!(w.target(tower), Some(UnitRef::Player(enemy)));
    assert_eq!(
        w.npc(tower).unit.combat.target,
        Some(UnitRef::Player(enemy))
    );
}

/// A hex text as bytes.
fn bytes(hex: &str) -> Vec<u8> {
    (0..hex.len())
        .step_by(2)
        .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap())
        .collect()
}
