//! The committed ground grids (`data/zones/2026-12-04`) under the real spawns and under walking
//! monsters (Phase 4 Task 4b and its fix round 1; `docs/phase-4/ground-height.md` sections 6c, 7c).

use std::collections::{BTreeMap, BTreeSet};

use glam::Vec3;
use ro_content::ground::GridSpec;
use ro_content::{
    ClassVerdict, Content, GroundGrids, LevelGround, NpcTemplate, RawBoxLife, SpawnPointDef,
    load_content,
};
use ro_game::effect::Effect;
use ro_game::npc::NpcKey;
use ro_util::{NpcId, ZoneId};

use super::world::{self, World};
use super::{
    BUILD, DEATH_VALLEY_ZONE, DORION_ZONE, HADDAR_ZONE, HAGARD_ZONE, LUNASKAR_ZONE,
    NARUN_TOWER_ZONE, PROTEAN_ZONE, build, default_level, imported, repository_root, served_level,
};

/// Heights are stored in whole cm: half a step of rounding.
const ROUNDING_CM: f64 = 0.5;

/// The off-ground spawns (see the header of the file).
const OFF_GROUND: &str = include_str!("off-ground-spawns.txt");

/// The zones Phase 5 Task 5b opened beside Narun Tower (`docs/phase-5/maps.md` sections 6 and 8).
const NARUNGARD_ZONE: ZoneId = ZoneId(5000);
const ARDEN_VALLEY_ZONE: ZoneId = ZoneId(3500);
const SEVENFOLD_ZONE: ZoneId = ZoneId(7500);
const TITANS_ARENA_ZONE: ZoneId = ZoneId(2500);

/// Every served zone whose level has points that spawn ([`spawned_points`]), each with their number:
/// the level it loaded with build 2026-12-04 ([`served_level`]). The counts are the field slots and
/// boss points of the level group in the level export, a vacuum guard of the ground check.
const SPAWNING: [(ZoneId, usize); 9] = [
    (DORION_ZONE, 325),
    (LUNASKAR_ZONE, 192),
    (PROTEAN_ZONE, 192),
    // 92 field slots and 15 boss points
    (DEATH_VALLEY_ZONE, 107),
    (HADDAR_ZONE, 133),
    (HAGARD_ZONE, 133),
    // all twenty floors (content 0280)
    (NARUN_TOWER_ZONE, 61),
    (ARDEN_VALLEY_ZONE, 7),
    (SEVENFOLD_ZONE, 47),
];
// Dragon's Lair 15500 serves L_ClanDungeon since K316 (content 0550): its ten boss points were placed for zone 9000
// (`IsLoadDB` false), up to 11 m above the ground, and their Scared Rae 90027 and 90028 have no stat row, so they never
// spawn. It stands in neither list until the dungeon's own spawns are built (p7-test17).

/// The served zones of Phase 5 Task 5b whose level has no point that spawns: Exile Island, the
/// dungeons and the arenas (`docs/phase-5/maps.md` sections 6 and 8). Their spawners are Phase 7's. Narungard's one
/// boss point waits in the group of its 23:00 event (K331, content 0552), and Titan's Arena's Balrog 21005 in the group
/// its fight brings (content 0985; F20957: it appears 5 to 7 minutes after the map opens).
const WITHOUT_SPAWNS: [ZoneId; 15] = [
    NARUNGARD_ZONE,
    TITANS_ARENA_ZONE,
    ZoneId(5500),
    ZoneId(8000),
    ZoneId(8500),
    ZoneId(9000),
    // Land of Despair on L_SoloDungeon, the level of zone 16000 before K316
    ZoneId(15000),
    ZoneId(16500),
    ZoneId(17000),
    ZoneId(17500),
    ZoneId(10000),
    ZoneId(11000),
    ZoneId(12000),
    ZoneId(13000),
    ZoneId(18000),
];

/// The spots of the served levels over no ground data, by [`key`]: Sevenfold's slot Turtle112_8
/// stands 111 m east of the level's grid (X 209,087 cm; the grid ends at 98,200 cm).
const NO_GROUND: [&str; 1] = ["/Game/Maps/SevenFold/L_SevenFold 209087 14434"];

/// The points of `level` whose monsters spawn: the field slots and boss points of its level group. The
/// towers, portals and event bosses of Death Valley, Haddar and Hagard wait for Phase 7.
fn spawned_points<'c>(content: &'c Content, level: &str) -> Vec<&'c SpawnPointDef> {
    content
        .spawns
        .for_level(level)
        .iter()
        .filter(|p| p.group.is_level_group && p.class.phase3_verdict() == ClassVerdict::Spawned)
        .collect()
}

/// The committed grids; none is refused.
fn grids() -> GroundGrids {
    let dir = repository_root().join("data/zones").join(BUILD);
    let (grids, report) = GroundGrids::load_dir(&dir, &build()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    grids
}

/// `navmeshCellHeight` of `level` in the manifest.
fn navmesh_cell_height(level: &str) -> f64 {
    let path = repository_root()
        .join("data/zones")
        .join(BUILD)
        .join("manifest.json");
    let manifest: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(path).unwrap()).unwrap();
    manifest["levels"]
        .as_array()
        .unwrap()
        .iter()
        .find(|l| l["level"] == level)
        .unwrap()["navmeshCellHeight"]
        .as_f64()
        .unwrap()
}

/// How far the surface under a point of cell `(gx, gy)` may lie from the cell's layer `ground`
/// (section 6c): half a cell diagonal times the steepest way to the layer the rule picks in the
/// eight neighbouring cells, the rounding, and the navmesh's cell height. A `.rozh` file does not
/// say whether a layer has a landscape sample, so the cell height is allowed on every layer.
fn tolerance(level: &LevelGround, at: (f64, f64), ground: i32, cell_height: f64) -> f64 {
    let spec: &GridSpec = level.grid().spec();
    let cell = spec.cell_size();
    let mut gradient = 0.0_f64;
    for dy in [-1.0, 0.0, 1.0_f64] {
        for dx in [-1.0, 0.0, 1.0_f64] {
            if dx == 0.0 && dy == 0.0 {
                continue;
            }
            let next = level.ground_at(at.0 + dx * cell, at.1 + dy * cell, f64::from(ground));
            if let Some(next) = next {
                let rise = f64::from(next.abs_diff(ground));
                gradient = gradient.max(rise / (cell * dx.hypot(dy)));
            }
        }
    }
    gradient * cell / std::f64::consts::SQRT_2 + ROUNDING_CM + cell_height
}

/// `level x y` (whole cm) of a spot: the key of the pinned list.
fn key(level: &str, at: Vec3) -> String {
    format!("{level} {:.0} {:.0}", at.x, at.y)
}

/// The pinned spots: key, then actor name and offset.
fn pinned() -> BTreeMap<String, (String, i64)> {
    let rows: Vec<(String, (String, i64))> = OFF_GROUND
        .lines()
        .filter(|l| !l.is_empty() && !l.starts_with('#'))
        .map(|line| {
            let f: Vec<&str> = line.split(' ').collect();
            assert_eq!(f.len(), 5, "{line}");
            (
                format!("{} {} {}", f[0], f[2], f[3]),
                (f[1].to_owned(), f[4].parse().unwrap()),
            )
        })
        .collect();
    let count = rows.len();
    let map: BTreeMap<_, _> = rows.into_iter().collect();
    assert_eq!(map.len(), count, "each pinned spot once");
    map
}

/// Every spawn point and boss location of the served levels lies within the cell-derived
/// tolerance of the layer the rule of section 7c picks, or is pinned by name with its offset, or
/// stands over no ground data and is named in [`NO_GROUND`]. A change of a grid, of the level export
/// or of the rule shows here. The served zones of [`WITHOUT_SPAWNS`] have no such point.
#[tokio::test]
async fn every_served_spawn_lies_on_its_ground_or_is_a_pinned_marker() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let grids = grids();
    let pinned = pinned();
    let mut off = BTreeMap::new();
    let mut without_ground = BTreeSet::new();
    let mut on = 0_usize;
    for (zone, count) in SPAWNING {
        let level = served_level(&content, zone);
        let ground = grids.level(&level).unwrap();
        let cell_height = navmesh_cell_height(&level);
        assert!(cell_height > 0.0, "vacuum guard: {level}");
        let points = spawned_points(&content, &level);
        assert_eq!(points.len(), count, "vacuum guard: {level}");
        let mut spots = 0_usize;
        for point in &points {
            let at = std::iter::once(point.placement.location_cm)
                .chain(point.locations.iter().map(|l| l.placement.location_cm));
            for spot in at {
                spots += 1;
                let (x, y, z) = (f64::from(spot.x), f64::from(spot.y), f64::from(spot.z));
                let Some(picked) = ground.ground_at(x, y, z) else {
                    without_ground.insert(key(&level, spot));
                    continue;
                };
                let offset = z - f64::from(picked);
                if offset.abs() <= tolerance(ground, (x, y), picked, cell_height) {
                    on += 1;
                } else {
                    off.insert(key(&level, spot), (point.id.to_string(), offset));
                }
            }
        }
        assert!(spots >= points.len(), "{level}: {spots}");
    }
    // Vacuum guard: the rule is met somewhere (all of Arden Valley's and Sevenfold's slots hang in the air).
    assert!(on > 0, "no spot lies on its ground");
    let expected: BTreeSet<String> = NO_GROUND.iter().map(|s| (*s).to_owned()).collect();
    assert_eq!(without_ground, expected);
    for zone in WITHOUT_SPAWNS {
        let level = served_level(&content, zone);
        assert!(spawned_points(&content, &level).is_empty(), "{level}");
    }
    let mut wrong = Vec::new();
    for (spot, (id, offset)) in &off {
        match pinned.get(spot) {
            // The offset is compared at the list's whole-cm resolution.
            Some((_, at)) if (f64::from(i32::try_from(*at).unwrap()) - offset).abs() <= 1.0 => {}
            other => wrong.push(format!("{spot} {id}: {offset:.1} cm, pinned {other:?}")),
        }
    }
    for (spot, (name, at)) in &pinned {
        if !off.contains_key(spot) {
            wrong.push(format!(
                "{spot} {name}: pinned at {at} cm, not off the ground"
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "{} differ:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
}

/// The half height of the walking body's template (`pawn_capsule_height`), cm.
const HALF_HEIGHT_CM: f32 = 90.0;
/// The template of the bodies these tests spawn.
fn template() -> NpcTemplate {
    NpcTemplate {
        npc_id: world::MONSTER,
        name: "Manki".to_owned(),
        actor_class_path: String::new(),
        skeletal_mesh_path: String::new(),
        animation_instance_path: String::new(),
        capsule_height_cm: HALF_HEIGHT_CM,
        capsule_radius_cm: 90.0,
        pawn_capsule_height_cm: HALF_HEIGHT_CM,
        pawn_capsule_radius_cm: 40.0,
        scale_x: 1.0,
        scale_y: 1.0,
        scale_z: 1.0,
        family_type: 0,
        npc_title: 0,
        is_target_select_disabled: false,
        box_life: RawBoxLife(0.0),
    }
}

/// The walk: 30 m at the wander speed, in ticks of 15 cm.
const WALK_CM: f32 = 3000.0;
const SPEED_CM_S: u32 = 300;
const TICKS: u32 = 200;
/// The directions walked from every slot.
const DIRECTIONS: u8 = 8;

/// The layer nearest to `feet`, the lower one on a tie: the rule of a step, by hand.
fn nearest(layers: &[i32], feet: f64) -> i32 {
    let mut sorted = layers.to_vec();
    sorted.sort_unstable();
    sorted
        .into_iter()
        .reduce(|best, l| {
            let closer = (f64::from(l) - feet).abs() < (f64::from(best) - feet).abs();
            if closer { l } else { best }
        })
        .unwrap()
}

/// The defect of fix round 1 on the real grid: a body walks 30 m from each Dorion slot in eight
/// directions, through the instance's own move effect, and every step lands on the layer nearest to
/// its feet. No step leaves the surface it walks on for another while a nearer one exists.
#[tokio::test]
async fn no_walk_from_a_dorion_slot_falls_through_the_terrain() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let level = default_level(&content, DORION_ZONE);
    assert_eq!(level, super::common::DORION_LEVEL);
    let points: Vec<_> = content
        .spawns
        .for_level(&level)
        .iter()
        .enumerate()
        .map(|(n, p)| {
            let n = u16::try_from(n).unwrap();
            world::point_at(n, p.placement.location_cm, world::MONSTER, 1, 0.0)
        })
        .collect();
    let slots = points.len();
    let builder = world::content(points, vec![(world::MONSTER, world::passive())])
        .npc(template())
        .ground(grids());
    let mut w = World::spawned(builder);
    let keys: Vec<NpcKey> = w.keys();
    assert_eq!(keys.len(), slots, "every slot has its body");
    let homes: Vec<Vec3> = keys.iter().map(|k| w.npc(*k).unit.position).collect();

    let reference = grids();
    let ground = reference.level(&level).unwrap();
    let (mut steps, mut would_fall) = (0_u64, 0_u64);
    let mut left = Vec::new();
    for direction in 0..DIRECTIONS {
        let way = f32::from(direction) * std::f32::consts::TAU / f32::from(DIRECTIONS);
        let way = Vec3::new(way.cos(), way.sin(), 0.0) * WALK_CM;
        for (key, home) in keys.iter().zip(&homes) {
            w.place_npc(*key, *home);
        }
        for _ in 0..TICKS {
            w.step();
            let before: Vec<Vec3> = keys.iter().map(|k| w.npc(*k).unit.position).collect();
            let mut moves: Vec<Effect> = keys
                .iter()
                .zip(&homes)
                .map(|(npc, home)| Effect::NpcMove {
                    npc: *npc,
                    to: *home + way,
                    speed_cm_s: SPEED_CM_S,
                })
                .collect();
            w.instance.apply(&mut moves);
            for (key, from) in keys.iter().zip(&before) {
                let at = w.npc(*key).unit.position;
                let (x, y) = (f64::from(at.x), f64::from(at.y));
                let layers: Vec<i32> = ground.grid().layers_at(x, y).unwrap().iter().collect();
                if layers.is_empty() || at.truncate() == from.truncate() {
                    continue;
                }
                steps += 1;
                let feet = f64::from(from.z - HALF_HEIGHT_CM);
                let expected = nearest(&layers, feet);
                let stands = f64::from(at.z - HALF_HEIGHT_CM);
                if (stands - f64::from(expected)).abs() > f64::from(f32::EPSILON) {
                    left.push(format!("{from} -> {at}: {layers:?}, expected {expected}"));
                }
                // The rule of a spawn would have left the surface here.
                if ground.ground_at(x, y, feet) != Some(expected) {
                    would_fall += 1;
                }
            }
        }
    }
    assert!(
        left.is_empty(),
        "{} steps left the surface, first {:?}",
        left.len(),
        left[0]
    );
    // Vacuum guards: the bodies walked, and over the places where the spawn rule falls.
    assert!(
        steps > u64::try_from(slots).unwrap() * 1000,
        "{steps} steps"
    );
    assert!(would_fall > 0, "no step met a rise over a deeper layer");
}

/// The rows the capsule question was settled on (`docs/phase-4/ground-height.md` section 8): the
/// Gloomgong of L_HaddarLighlands, whose official states stand 92 cm above the grid, and the
/// humanoid town NPC Althea. A spawned body follows the second column of both.
#[tokio::test]
async fn the_differing_capsule_rows_are_the_measured_ones() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    for (npc, name, capsule, pawn) in [
        (70_009, "Gloomgong", 110.0, 90.0),
        (7111, "[Potion Merchant] Althea", 120.0, 90.0),
    ] {
        let row = content.npcs.template(NpcId(npc)).unwrap();
        assert_eq!(row.name, name);
        assert_eq!(
            (row.capsule_height_cm, row.pawn_capsule_height_cm),
            (capsule, pawn)
        );
        assert_eq!(ro_game::npc::half_height_cm(row), pawn, "{name}");
    }
}

/// The bodies of one slot and their radius: five times the usual field slot's bodies, within 15 m.
const BODIES: u16 = 8;
const RADIUS_CM: f32 = 1500.0;
/// The seeds the spots are drawn with.
const SEEDS: std::ops::Range<u64> = 0..5;
/// A fall: more than 3 m under the slot's ground while a nearer layer exists.
const FALL_CM: f64 = 300.0;

/// Fix round 2 on the real grids: the spots drawn within 15 m of every slot of the served levels
/// stand on the layer nearest to the slot's own ground, through the instance's own spawn. On
/// Dorion some spots lie on a slope over a deeper layer, where the placement rule at the spot falls.
/// The levels are every zone of [`SPAWNING`] with the level it loaded with build 2026-12-04
/// ([`served_level`]): Narun Tower (floors over pits at -960 cm, where a fall to a deeper layer is
/// likeliest) and the zones of Phase 5 Task 5b included (the Phase 5 close audit B-7).
#[tokio::test]
async fn no_spawn_in_a_slots_radius_falls_to_a_deeper_layer() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let grids = grids();
    let mut would_fall = BTreeMap::new();
    let mut wrong = Vec::new();
    for (zone, _) in SPAWNING {
        let level = served_level(&content, zone);
        let ground = grids.level(&level).unwrap();
        let step = ground.merge_distance_cm();
        let slots: Vec<Vec3> = spawned_points(&content, &level)
            .into_iter()
            .map(|p| p.placement.location_cm)
            .collect();
        // The test world is Dorion's: it gets this level's grid and slots under Dorion's path.
        let mut here = GroundGrids::new();
        here.insert(super::common::DORION_LEVEL, ground.grid().clone(), step)
            .unwrap();
        let mut spots = 0_usize;
        for seed in SEEDS {
            let points = (0_u16..)
                .zip(&slots)
                .map(|(n, at)| world::point_at(n, *at, world::MONSTER, BODIES, RADIUS_CM))
                .collect();
            let builder = world::content(points, vec![(world::MONSTER, world::passive())])
                .npc(template())
                .ground(here.clone());
            let mut w = World::new(builder, seed);
            w.tick_at(world::FIRST_DELAY);
            for npc_key in w.keys() {
                let npc = w.npc(npc_key);
                let slot: usize = npc.spawn.point.slot_object_name["Slot".len()..]
                    .parse()
                    .unwrap();
                let slot = slots[slot];
                let (x, y) = (f64::from(slot.x), f64::from(slot.y));
                // A slot over no ground data is named in NO_GROUND (Sevenfold's Turtle112_8): nothing to compare.
                let Some(own) = ground.grid().layers_at(x, y) else {
                    assert!(
                        NO_GROUND.contains(&key(&level, slot).as_str()),
                        "{level}: {slot}"
                    );
                    continue;
                };
                let own: Vec<i32> = own.iter().collect();
                let z = f64::from(slot.z);
                // The placement rule at the slot's own point, by hand.
                let own = own
                    .iter()
                    .copied()
                    .filter(|l| f64::from(*l) <= z + step)
                    .max()
                    .unwrap_or_else(|| nearest(&own, z));
                let at = npc.unit.position;
                let (x, y) = (f64::from(at.x), f64::from(at.y));
                let Some(layers) = ground.grid().layers_at(x, y).filter(|l| !l.is_empty()) else {
                    continue;
                };
                spots += 1;
                let layers: Vec<i32> = layers.iter().collect();
                let expected = nearest(&layers, f64::from(own));
                let feet = f64::from(at.z - HALF_HEIGHT_CM);
                if (feet - f64::from(expected)).abs() > f64::from(f32::EPSILON) {
                    wrong.push(format!(
                        "{level} slot {slot}, ground {own}: {at} over {layers:?}"
                    ));
                }
                let there = f64::from(ground.ground_at(x, y, z).unwrap());
                if f64::from(own) - there > FALL_CM && f64::from(expected) > there {
                    *would_fall.entry(level.clone()).or_insert(0_u32) += 1;
                }
            }
        }
        assert!(
            spots > slots.len() * usize::from(BODIES) * 4,
            "vacuum guard: {spots} spots of {level}"
        );
    }
    assert!(
        wrong.is_empty(),
        "{} spots are not on the slot's surface, first {}",
        wrong.len(),
        wrong[0]
    );
    // Vacuum guard: the spots cover the places where the rule of fix round 1 fell.
    let dorion = would_fall.get(super::common::DORION_LEVEL).copied();
    assert!(dorion >= Some(10), "{would_fall:?}");
}
