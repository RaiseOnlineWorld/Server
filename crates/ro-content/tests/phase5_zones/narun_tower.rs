//! Narun Tower, zone 19000 (Phase 5 Task 5c; content 0280, `docs/phase-5/narun-tower.md`): its floor gates,
//! the levels they ask for, the ground under every landing, the spawns of the floors, the way in and the
//! sublevels its client reports.

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use ro_content::quest::KillTarget;
use ro_content::{
    Arrival, Content, GateDestination, GroundGrids, Nation, Quest, SpawnerClass, StartPoint,
};
use ro_util::{Gold, NpcId, ZoneId};

use super::{DORION_LEVEL, LUNASKAR_LEVEL, PROTEAN_LEVEL, content, grids, ways};

const TOWER: ZoneId = ZoneId(19000);
const TOWER_LEVEL: &str = "/Game/Maps/NarunTower/L_NarunTower";
/// The levels from which on the floors 2 to 20 let a player in: `LvlMin` of the level's start points.
const FLOOR_LEVELS: [i32; 19] = [
    30, 35, 35, 40, 40, 40, 45, 45, 45, 50, 50, 55, 55, 55, 60, 60, 60, 65, 65,
];

/// The menu of the gate `Gate<floor>`.
fn menu(c: &Content, floor: usize) -> Vec<&GateDestination> {
    let name = format!("Gate{floor}");
    c.gates
        .gates_of_level(TOWER_LEVEL)
        .find(|g| g.actor_name == name)
        .unwrap_or_else(|| panic!("{name}"))
        .destinations
        .iter()
        .map(|&id| c.gates.destination(id).unwrap())
        .collect()
}

/// The one start point a floor destination leads to.
fn landing<'c>(c: &'c Content, destination: &GateDestination) -> &'c StartPoint {
    let Arrival::Floor {
        level_path,
        actor_name,
    } = &destination.arrival
    else {
        panic!("{destination:?}");
    };
    c.zones
        .start_points(level_path)
        .iter()
        .find(|p| p.actor_name == *actor_name)
        .unwrap()
}

/// The start of every floor, 1 to 20: floor 1 by the way down from floor 2, the others by the way up.
fn starts(c: &Content) -> Vec<&StartPoint> {
    let mut starts = vec![landing(c, menu(c, 2)[1])];
    starts.extend((1..=19).map(|floor| landing(c, menu(c, floor)[0])));
    starts
}

/// The floor (1 to 20) whose start is nearest to `at`, and how far that is, cm.
fn floor_of(starts: &[&StartPoint], at: Vec3) -> (usize, f32) {
    starts
        .iter()
        .enumerate()
        .map(|(i, p)| (i + 1, (p.location_cm - at).truncate().length()))
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .unwrap()
}

#[tokio::test]
async fn narun_tower_is_zone_19000_with_its_level() {
    let (_db, c) = content().await;
    let level = c.zones.default_level(TOWER).expect("a default level");
    assert_eq!(level.level_path, TOWER_LEVEL);
    let zone = c.zones.definition(TOWER).unwrap();
    assert_eq!(zone.zone_name, "Narun Tower");
    assert_eq!((zone.minimum_level, zone.maximum_level), (1, 85));
}

#[tokio::test]
async fn the_gate_leads_to_the_tower() {
    let (_db, c) = content().await;
    // One gate per nation in Dorion. The kingdoms' gates do not offer the tower (Narungard's do).
    let dorion = ways(&c, DORION_LEVEL, TOWER);
    let nations: Vec<Nation> = dorion.iter().map(|(nation, ..)| *nation).collect();
    assert_eq!(nations.len(), 2, "{nations:?}");
    assert!(nations.contains(&Nation::Karus) && nations.contains(&Nation::Elmorad));
    for (nation, minimum, maximum, cost, lands) in dorion {
        assert_eq!(
            (minimum, maximum, cost, lands),
            (1, 85, Gold(10_000), true),
            "{nation:?}"
        );
    }
    for level in [LUNASKAR_LEVEL, PROTEAN_LEVEL] {
        assert!(ways(&c, level, TOWER).is_empty(), "{level}");
    }
}

/// Up and down through all twenty floors, and out of the tower from the first.
#[tokio::test]
async fn the_floor_gates_chain_the_twenty_floors() {
    let (_db, c) = content().await;
    assert_eq!(c.gates.gates_of_level(TOWER_LEVEL).count(), 20);
    // Every level: the tower's 20, Death Valley's two of client 17.0.1 (content 0914, P9-539) and Blood Valley's two
    // (content 1030, RE E2/A4).
    assert_eq!(c.gates.floor_gate_count(), 24);
    let starts = starts(&c);
    let names: BTreeSet<&str> = starts.iter().map(|p| p.actor_name.as_str()).collect();
    assert_eq!(names.len(), 20, "twenty different floors: {names:?}");
    for floor in 1..=20_usize {
        let menu = menu(&c, floor);
        assert_eq!(menu.len(), if floor == 20 { 1 } else { 2 }, "Gate{floor}");
        if floor < 20 {
            assert_eq!(menu[0].zone, TOWER);
            assert_eq!(landing(&c, menu[0]).actor_name, starts[floor].actor_name);
        }
        let last = menu[menu.len() - 1];
        if floor == 1 {
            assert_eq!(
                (last.zone, &last.arrival),
                (ZoneId(7000), &Arrival::ZoneStart)
            );
            assert_eq!(
                (last.minimum_level, last.maximum_level),
                (1, 85),
                "the way out"
            );
        } else {
            let below = landing(&c, last);
            assert_eq!(
                below.actor_name,
                starts[floor - 2].actor_name,
                "Gate{floor}"
            );
        }
        assert!(menu.iter().all(|d| d.cost == Gold(0)), "Gate{floor}");
    }
}

#[tokio::test]
async fn every_floor_asks_for_its_level() {
    let (_db, c) = content().await;
    let levels: Vec<(i32, i32)> = (1..=19)
        .map(|floor| menu(&c, floor)[0])
        .map(|up| (up.minimum_level, up.maximum_level))
        .collect();
    // The points say 70 at most; the gates into the tower let in 85.
    let expected: Vec<(i32, i32)> = FLOOR_LEVELS.iter().map(|&level| (level, 85)).collect();
    assert_eq!(levels, expected);
}

/// Every gate stands on its own floor, in reach of that floor's landing and of no other.
#[tokio::test]
async fn every_gate_stands_on_its_floor() {
    let (_db, c) = content().await;
    let starts = starts(&c);
    let mut gates = 0;
    for gate in c.gates.gates_of_level(TOWER_LEVEL) {
        let (floor, away) = floor_of(&starts, gate.position_cm);
        assert_eq!(gate.actor_name, format!("Gate{floor}"));
        assert!(away < gate.click_distance_cm, "{}: {away}", gate.actor_name);
        assert_eq!(gate.nation, Nation::All);
        // The official form of a GateGUID: four groups of eight hexadecimal digits.
        let groups: Vec<&str> = gate.gate_guid.split('-').collect();
        assert_eq!(groups.len(), 4, "{}", gate.gate_guid);
        assert!(
            groups
                .iter()
                .all(|g| g.len() == 8 && g.bytes().all(|b| b.is_ascii_hexdigit())),
            "{}",
            gate.gate_guid
        );
        gates += 1;
    }
    assert_eq!(gates, 20);
    let nearest = starts
        .iter()
        .enumerate()
        .flat_map(|(i, a)| starts[i + 1..].iter().map(move |b| (a, b)))
        .map(|(a, b)| (a.location_cm - b.location_cm).truncate().length())
        .fold(f32::INFINITY, f32::min);
    assert!(nearest > 300_000.0, "two floors {nearest} cm apart");
}

#[tokio::test]
async fn every_floor_has_ground() {
    let (_db, c) = content().await;
    let grids: GroundGrids = grids();
    let ground = grids.level(TOWER_LEVEL).expect("the tower's grid");
    let mut points = starts(&c);
    for nation in [Nation::Karus, Nation::Elmorad] {
        let town = c.zones.town_points(TOWER_LEVEL, nation);
        assert_eq!(town.len(), 1, "{nation:?}: one way in, on floor 1");
        points.extend(town);
    }
    let mut cut = 0;
    for p in &points {
        let (x, y, z) = (
            f64::from(p.location_cm.x),
            f64::from(p.location_cm.y),
            f64::from(p.location_cm.z),
        );
        let own = ground
            .ground_at(x, y, z)
            .unwrap_or_else(|| panic!("{}: no ground", p.actor_name));
        assert!(f64::from(own) <= z, "{}: {own} above {z}", p.actor_name);
        // The landings keep to the part of the disk with ground: never less than 5 m of it.
        let radius = f64::from(p.random_radius_cm);
        let grounded = ground.grounded_radius(x, y, radius);
        assert!(grounded >= 500.0, "{}: {grounded}", p.actor_name);
        if grounded < radius {
            cut += 1;
        }
    }
    // Floors 2, 6, 7, 11, 12, 13, 15, 20, and floor 1 three times: HumanTown as a floor's start and as a
    // town point, KarusTown as a town point.
    assert_eq!(
        cut, 11,
        "vacuum guard: the points whose ground ends inside the radius"
    );
}

/// All floors spawn at boot: 61 slots with 251 bodies of 18 monsters, each floor its own, and no monster
/// below the level its floor asks for.
#[tokio::test]
async fn narun_tower_spawns_on_every_monster_floor() {
    let (_db, c) = content().await;
    let starts = starts(&c);
    let grids = grids();
    let report = c.spawns.spawnable(&c.npc_stats);
    let spawnable = &report.level(TOWER_LEVEL).unwrap().spawnable;
    assert_eq!(spawnable.len(), 61);
    let mut bodies = 0;
    let mut floors: BTreeMap<usize, BTreeSet<i32>> = BTreeMap::new();
    for point in spawnable {
        assert_eq!(point.class, SpawnerClass::FieldSlot);
        let at = point.placement.location_cm;
        let (floor, _) = floor_of(&starts, at);
        let ground = grids.ground_at(
            TOWER_LEVEL,
            f64::from(at.x),
            f64::from(at.y),
            f64::from(at.z),
        );
        assert!(ground.is_some(), "floor {floor}: a slot without ground");
        for entry in &point.entries {
            bodies += u32::from(entry.count);
            floors.entry(floor).or_default().insert(entry.npc.0);
            let stat = c.npc_stats.get(entry.npc).unwrap();
            let level = stat.level.as_ref().unwrap().value;
            let asked = floor.checked_sub(2).map_or(1, |i| FLOOR_LEVELS[i]);
            assert!(
                level >= asked,
                "floor {floor}: monster {} of level {level}",
                entry.npc.0
            );
        }
    }
    assert_eq!(bodies, 251);
    // The floors 7 and 14 are the two with merchants and no monster.
    let with_monsters: Vec<usize> = floors.keys().copied().collect();
    let expected: Vec<usize> = (1..=20).filter(|f| ![7, 14].contains(f)).collect();
    assert_eq!(with_monsters, expected);
    assert!(floors.values().all(|m| m.len() == 1), "{floors:?}");
    // The two monsters that share their names with the quest wheel's targets.
    assert_eq!(floors[&11], BTreeSet::from([30009]), "Frost Fist");
    assert_eq!(floors[&12], BTreeSet::from([30014]), "Fire Fist");
}

#[tokio::test]
async fn the_tower_streams_twenty_sublevels_and_allows_no_teleport_skill() {
    let (_db, c) = content().await;
    let sublevels: BTreeSet<&str> = c
        .level_rules
        .sublevels(TOWER_LEVEL)
        .iter()
        .map(String::as_str)
        .collect();
    assert_eq!(sublevels.len(), 20);
    for n in 1..=20 {
        let package = format!("/Game/Maps/NarunTower/Sublevel/L_NarunTowerKat{n}_P");
        assert!(sublevels.contains(package.as_str()), "{package}");
    }
    assert!(!c.level_rules.allows_teleport_skills(TOWER_LEVEL));
    for level in [DORION_LEVEL, LUNASKAR_LEVEL, PROTEAN_LEVEL] {
        assert!(c.level_rules.sublevels(level).is_empty(), "{level}");
        assert!(c.level_rules.allows_teleport_skills(level), "{level}");
    }
}

/// Two of the ten wheel quests of each nation and kind ask for Frost Fist and Fire Fist, which stand
/// only in Narun Tower (R20): the wheel gives them while that zone is served, and the others always. Here and
/// not with the other quests: the wheel needs the spawns of the zones, which only this import seeds.
#[tokio::test]
async fn the_wheel_gives_the_fist_quests_while_narun_tower_is_served() {
    let (_db, c) = content().await;
    let fists = [20112, 20113].map(|npc| KillTarget::Monster(NpcId(npc)));
    let asks_for_a_fist = |quest: &Quest| {
        let mut targets = quest
            .tasks
            .kill_tasks()
            .flat_map(|(_, task)| task.targets.iter());
        targets.any(|target| fists.contains(target))
    };
    for party in [false, true] {
        for nation in [Nation::Karus, Nation::Elmorad] {
            let given = |tower: bool| -> Vec<&Quest> {
                c.wheel_quests(party, |zone| tower || zone != TOWER)
                    .into_iter()
                    .filter_map(|id| c.quests.quest(id))
                    .filter(|quest| quest.nation == nation)
                    .collect()
            };
            let open = given(true);
            assert_eq!(open.len(), 10, "party {party}, {nation:?}");
            assert_eq!(
                open.iter().filter(|quest| asks_for_a_fist(quest)).count(),
                2
            );
            let closed = given(false);
            assert_eq!(closed.len(), 8, "party {party}, {nation:?}");
            assert!(!closed.iter().any(|quest| asks_for_a_fist(quest)));
        }
    }
}
