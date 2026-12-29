//! Haddar (3000) and Hagard (4000) as ordinary zones (Phase 5 Task 5, K190, K219 (2), K263 (2); content
//! migrations 0110 and 0171), the monsters of every served zone (Task 6, K219 (1); content 0111, module
//! `monsters`), Narun Tower (Task 5c; content 0280, module `narun_tower`), the packages 0 to 2 of Task 5b
//! (content 0300 to 0304, module `maps`: the landing rule, Narungard, Arden Valley, Exile Island, Sevenfold) and
//! the closed dungeons, arenas and provisional zones (Task 5b; content 0310 to 0319, module `closed_zones`), the K400
//! calibration of the monsters every served zone spawns (module `calibration`), on
//! the real snapshot of client build 2026-12-17, which the server serves since the switch (K248), with the spawn
//! seed: default level and rules, ground (`data/zones/2026-12-17`), spawns, placed NPCs, gates, and a landing on
//! the ground at every town point. Since content 0171 the nation zones load the renewed levels
//! (`docs/tools/level-data-17.0.0.md` section 1); the older ones stay candidates. `RO_TEST_DB_URL` is
//! mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "phase5_zones/calibration.rs"]
mod calibration;
#[path = "phase5_zones/closed_zones.rs"]
mod closed_zones;
#[path = "phase5_zones/maps.rs"]
mod maps;
#[path = "phase5_zones/monsters.rs"]
mod monsters;
#[path = "phase5_zones/narun_tower.rs"]
mod narun_tower;

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use ro_content::{Arrival, Content, GroundGrids, Nation, SpawnerClass, ValueStatus, load_content};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_util::{ClientBuild, Gold, ZoneId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-23";
const HADDAR: ZoneId = ZoneId(3000);
const HAGARD: ZoneId = ZoneId(4000);
/// The levels the zones load (content 0171).
const HADDAR_LEVEL: &str = "/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew";
const HAGARD_LEVEL: &str = "/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew";
const DORION_LEVEL: &str = "/Game/Maps/Dorion/L_Dorion";
const LUNASKAR_LEVEL: &str = "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew";
const PROTEAN_LEVEL: &str = "/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew";
/// The older levels, candidates of the same zones; the client of 2026-12-17 still has their packages.
const HADDAR_OLD_LEVEL: &str = "/Game/Maps/HaddarLighlands/L_HaddarLighlands";
const HAGARD_OLD_LEVEL: &str = "/Game/Maps/HagardCastle/L_HagardCastle";

/// The tables of the loader these tests read, the quests, and those the spawn seed needs.
const MAPPINGS: [&str; 34] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    // The items of the lucky draws and the spin board (Phase 7, content 0543) are known by their base.
    "item_base",
    "npc_template",
    "npc_template_variant",
    "npc_ai_setting",
    "npc_ai_behavior",
    "npc_ai_trigger",
    "npc_agree_mode",
    "npc_agree_spawn",
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "map_start_point",
    "map_replicated_actor",
    "map_gate",
    "map_gate_destination",
    "map_level_setting",
    "teleport_gate",
    "quest_map",
    "quest",
    "quest_kill_task",
    // Quests that ask for items have bring tasks only (49, 103, 109 of the snapshot): without them they
    // have no task and the load refuses them.
    "quest_bring_task",
    "quest_bring_task_slot",
    "quest_registration",
    "event_calendar",
    // The display lists `ro-import copy-drops` copies into the drop tables (K400: every spawnable monster drops,
    // module `calibration`).
    "monster_drop_info",
    "monster_drop_pool_item",
    "exchange_reward_info",
    "exchange_pool_item",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The import of [`MAPPINGS`] and the spawn seed as a template clone (K130).
async fn imported() -> TestDb {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let build = ClientBuild::new(BUILD).unwrap();
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build.clone(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    let spawner = SpawnerOptions {
        builds_dir: repository_root().join("data/builds"),
        build,
    };
    let mut key = KeyHasher::new();
    key.feed(ro_import::test_support::snapshot_key(&options).as_bytes());
    key.feed(b"level_spawner");
    let (db, _) = TestDb::from_template(&key.finish(), |pool| async move {
        run_import(&pool, &options)
            .await
            .map_err(|e| e.to_string())?;
        let report = run_level_spawner(&pool, &spawner)
            .await
            .map_err(|e| e.to_string())?;
        if report.blocked.is_empty() {
            Ok(String::new())
        } else {
            Err(format!(
                "the spawn seed blocked rows: {:#?}",
                report.blocked
            ))
        }
    })
    .await;
    db
}

async fn content() -> (TestDb, Content) {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

fn grids() -> GroundGrids {
    let dir = repository_root().join("data/zones").join(BUILD);
    let (grids, report) = GroundGrids::load_dir(&dir, &ClientBuild::new(BUILD).unwrap()).unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    grids
}

/// The rules the official server sent for Haddar (s2c 0x35, session 2026-12-12), which Hagard takes too.
fn assert_rules_of_haddar(content: &Content, zone: ZoneId) {
    let z = content.zones.definition(zone).unwrap();
    assert_eq!((z.minimum_level, z.maximum_level), (59, 85), "{zone:?}");
    assert_eq!((z.general_chat_id, z.trade_chat_id), (zone.0, zone.0));
    assert_eq!((z.loyalty_source, z.loyalty_target), (0, 0), "{zone:?}");
    assert!(
        !z.is_attack_other_nation,
        "{zone:?}: no fight of the nations"
    );
    assert!(!z.is_attack_same_nation, "{zone:?}");
    assert!(!z.is_player_kill_zone, "{zone:?}");
    assert!(!z.is_add_loyalty_monthly, "{zone:?}");
    assert!(z.is_blink_enabled, "{zone:?}");
    assert!(z.is_trade_same_nation, "{zone:?}");
}

#[tokio::test]
async fn haddar_is_zone_3000_with_its_level() {
    let (_db, c) = content().await;
    let level = c.zones.default_level(HADDAR).expect("a default level");
    assert_eq!(level.level_path, HADDAR_LEVEL);
    // the zone: observed (K190); the level: the world map HaddarLighlands of the client (content 0171)
    assert_eq!(level.row_status, ValueStatus::Verified);
    let levels: BTreeSet<(&str, bool)> = c
        .zones
        .levels(HADDAR)
        .map(|l| (l.level_path.as_str(), l.is_default))
        .collect();
    assert_eq!(
        levels,
        BTreeSet::from([(HADDAR_OLD_LEVEL, false), (HADDAR_LEVEL, true)])
    );
    let zone = c.zones.definition(HADDAR).unwrap();
    assert_eq!(zone.zone_name, "Haddar Lighlands");
    assert_eq!(zone.zone_packet_name, "Eslant_Karuss");
    assert_rules_of_haddar(&c, HADDAR);
}

/// Z2 (RE 4290f1cee): Haddar is zone 3000 and Hagard 4000 (`DT_TeleportGateInfoDB`). The official 17.0.0 data
/// gives the town points of the renewed Haddar level `LevelNumber` 4000, copied from Hagard: a quirk of the
/// client's data, not of ours, and the imported rows keep it. Zone 3000 lands on them through its landing
/// number (content 0331), so a player who enters zone 3000 lands in Haddar, never in Hagard's level.
#[tokio::test]
async fn haddar_lands_in_zone_3000_although_its_imported_points_say_4000() {
    let (_db, c) = content().await;
    let level = c.zones.default_level(HADDAR).expect("a default level");
    assert_eq!(
        level.level_path, HADDAR_LEVEL,
        "zone 3000 loads the Haddar level"
    );
    // The landing of zone 3000 follows the imported points, inside its own level: each town point carries
    // Hagard's number as the official data does (the quirk), and is Haddar's.
    assert_eq!(level.landing_number(), HAGARD.0);
    for nation in [Nation::Karus, Nation::Elmorad] {
        let town = c.zones.town_points(HADDAR_LEVEL, nation);
        assert_eq!(town.len(), 1, "{nation:?}: one town point (vacuum guard)");
        for point in town {
            assert_eq!(
                point.level_number, HAGARD.0,
                "{nation:?}: the imported 4000"
            );
            assert_eq!(
                point.level_path, HADDAR_LEVEL,
                "{nation:?}: in Haddar's level"
            );
        }
    }
    // Hagard keeps its own level and points.
    assert_eq!(
        c.zones.default_level(HAGARD).map(|l| l.level_path.as_str()),
        Some(HAGARD_LEVEL)
    );
}

#[tokio::test]
async fn hagard_is_zone_4000_with_its_level() {
    let (_db, c) = content().await;
    let level = c.zones.default_level(HAGARD).expect("a default level");
    assert_eq!(level.level_path, HAGARD_LEVEL);
    // the renewed level's own numbers say 3000 as Haddar's do (K263 (2)): guessed until a recording
    assert_eq!(level.row_status, ValueStatus::Guessed);
    // the older level: verified by the client's gate table and its town points; a candidate now
    let levels: BTreeSet<(&str, bool)> = c
        .zones
        .levels(HAGARD)
        .map(|l| (l.level_path.as_str(), l.row_status == ValueStatus::Verified))
        .collect();
    assert_eq!(
        levels,
        BTreeSet::from([(HAGARD_OLD_LEVEL, true), (HAGARD_LEVEL, false)])
    );
    let zone = c.zones.definition(HAGARD).unwrap();
    assert_eq!(zone.zone_name, "Hagard Castle");
    assert_eq!(zone.zone_packet_name, "Eslant_Human");
    assert_rules_of_haddar(&c, HAGARD);
}

#[tokio::test]
async fn both_zones_have_ground_spawns_npcs_and_a_gate() {
    let (_db, c) = content().await;
    let grids = grids();
    let report = c.spawns.spawnable(&c.npc_stats);
    // The renewed levels (snapshot 2026-12-17, BP_SpawnerSlot_C actors): 131 field slots with 426 bodies
    // each, 10 of them the new Hexcaller 70037; 8 NPCs; one gate, since 2026-12-17 also to Dorion and
    // Death Valley.
    for (zone, home) in [(HADDAR, 2000), (HAGARD, 1000)] {
        let level = &c.zones.default_level(zone).unwrap().level_path;
        assert!(grids.level(level).is_some(), "{level}: ground");
        let spawnable = &report.level(level).unwrap().spawnable;
        assert_eq!(spawnable.len(), 131, "{level}: every field slot");
        assert!(spawnable.iter().all(|p| p.class == SpawnerClass::FieldSlot));
        let bodies: u32 = spawnable
            .iter()
            .flat_map(|p| p.entries.iter().map(|e| u32::from(e.count)))
            .sum();
        assert_eq!(bodies, 426, "{level}");
        let npcs = c.npcs.level_actors(level);
        let npcs: Vec<_> = npcs.iter().filter(|a| a.actor_class == "NPC_C").collect();
        assert_eq!(npcs.len(), 8, "{level}");
        // one gate: the kingdom of its nation, Dorion, Death Valley
        let gates: Vec<_> = c.gates.gates_of_level(level).collect();
        assert_eq!(gates.len(), 1, "{level}");
        let to: Vec<i32> = gates[0]
            .destinations
            .iter()
            .map(|&id| c.gates.destination(id).unwrap().zone.0)
            .collect();
        assert_eq!(to, [home, 7000, 6000], "{level}");
    }
}

/// Steps from the centre to the rim of a town point's disk, in each direction.
const DISK_STEPS: i16 = 25;

/// A player lands at a spot drawn in the RandomRadius of a town point, put on the ground (K306,
/// `GroundGrids::player_landing`): every spot of the disk lands on a surface, the player's half height above
/// it, and the point itself has ground under it. Checked in both zones for both nations, and at the kingdom
/// gates that lead there (`HaddarGates`, `HagardGates`; the latter's spots rise up to 10 cm above the point's
/// height, which the landing takes). Each renewed castle level has one town point
/// per nation (`PlayerTown2`, `PlayerTown_2`); in the Haddar level both say `LevelNumber` 4000, copied from
/// the Hagard level (`docs/tools/level-data-17.0.0.md` section 1).
#[tokio::test]
async fn every_arrival_spot_has_ground_under_it() {
    let (_db, c) = content().await;
    let grids = grids();
    let mut points = Vec::new();
    for level in [HADDAR_LEVEL, HAGARD_LEVEL] {
        for nation in [Nation::Karus, Nation::Elmorad] {
            let town = c.zones.town_points(level, nation);
            assert_eq!(town.len(), 1, "{level} {nation:?}");
            points.extend(town);
        }
    }
    for (level, nation, name) in [
        (LUNASKAR_LEVEL, Nation::Karus, "HaddarGates"),
        (PROTEAN_LEVEL, Nation::Elmorad, "HagardGates"),
    ] {
        let gate = c.zones.gate_arrival_points(level, nation, name);
        assert_eq!(gate.len(), 1, "{level} {name}");
        points.extend(gate);
    }
    let mut spots = 0;
    for p in &points {
        let ground = grids.level(&p.level_path).unwrap();
        let (x, y, z) = (
            f64::from(p.location_cm.x),
            f64::from(p.location_cm.y),
            f64::from(p.location_cm.z),
        );
        let own = f64::from(ground.ground_at(x, y, z).expect("ground at the centre"));
        assert!(own <= z, "{}: {own} above {z}", p.actor_name);
        let radius = f64::from(p.random_radius_cm);
        for i in -DISK_STEPS..=DISK_STEPS {
            for j in -DISK_STEPS..=DISK_STEPS {
                let step = radius / f64::from(DISK_STEPS);
                let (dx, dy) = (f64::from(i) * step, f64::from(j) * step);
                if dx.hypot(dy) > radius {
                    continue;
                }
                spots += 1;
                #[allow(
                    clippy::cast_possible_truncation,
                    reason = "within the point's f32 radius"
                )]
                let spot = p.location_cm + glam::Vec3::new(dx as f32, dy as f32, 0.0);
                let landing = grids
                    .player_landing(Some(&p.level_path), p.location_cm, p.random_radius_cm, spot)
                    .unwrap_or_else(|| {
                        panic!("{} {}: no landing at {dx} {dy}", p.level_path, p.actor_name)
                    });
                let feet = landing.z - ro_content::ground::PLAYER_HALF_HEIGHT_CM;
                let under =
                    ground.step_at(f64::from(landing.x), f64::from(landing.y), f64::from(feet));
                assert_eq!(
                    under.map(f64::from),
                    Some(f64::from(feet)),
                    "{} {}: the landing at {dx} {dy} stands on no surface",
                    p.level_path,
                    p.actor_name
                );
            }
        }
    }
    // vacuum guard: four town points and two gate exits, about 1950 spots each
    assert_eq!(points.len(), 6);
    assert!(spots > 6 * 1900, "{spots}");
}

/// Every town point of the served zones has ground under its centre and in its disk: 2 in Dorion, 2 in each
/// kingdom and castle, 4 in Death Valley. Which of them hold terrain above their own height (a landing there is
/// lifted onto it, `ro_game::teleport::town::TownPoint::of`) was measured on the grids of build 2026-12-04
/// only (Death Valley's `CzHumanGate2`); it is not asserted for the grids of 2026-12-17.
#[tokio::test]
async fn every_served_town_point_has_ground_in_its_disk() {
    let (_db, c) = content().await;
    let grids = grids();
    let mut checked = 0;
    for level in [
        DORION_LEVEL,
        LUNASKAR_LEVEL,
        PROTEAN_LEVEL,
        HADDAR_LEVEL,
        HAGARD_LEVEL,
        "/Game/Maps/DeathValley/L_IsleOfConquest_Revize",
    ] {
        for nation in [Nation::Karus, Nation::Elmorad] {
            for p in c.zones.town_points(level, nation) {
                let at = p.location_cm;
                grids
                    .level(level)
                    .unwrap()
                    .highest_within(
                        f64::from(at.x),
                        f64::from(at.y),
                        f64::from(at.z),
                        f64::from(p.random_radius_cm),
                    )
                    .unwrap_or_else(|| panic!("{}: no ground", p.actor_name));
                checked += 1;
            }
        }
    }
    assert_eq!(checked, 14);
}

/// The destinations with `zone` over every gate of `level`: gate nation, level range, cost.
fn ways(c: &Content, level: &str, zone: ZoneId) -> Vec<(Nation, i32, i32, Gold, bool)> {
    c.gates
        .gates_of_level(level)
        .flat_map(|g| g.destinations.iter().map(move |&id| (g.nation, id)))
        .map(|(nation, id)| (nation, id, c.gates.destination(id).unwrap()))
        .filter(|(_, _, d)| d.zone == zone)
        .map(|(nation, id, d)| {
            assert_eq!(d.arrival, Arrival::ZoneStart);
            let lands = !c.gates.arrival_points(&c.zones, id, nation).is_empty();
            (nation, d.minimum_level, d.maximum_level, d.cost, lands)
        })
        .collect()
}

#[tokio::test]
async fn the_lunaskar_gate_leads_to_haddar() {
    let (_db, c) = content().await;
    let way = (Nation::Karus, 59, 85, Gold(12_000), true);
    assert_eq!(ways(&c, LUNASKAR_LEVEL, HADDAR), [way]);
    assert_eq!(ways(&c, DORION_LEVEL, HADDAR), [way]);
}

#[tokio::test]
async fn the_protean_gate_leads_to_hagard() {
    let (_db, c) = content().await;
    let way = (Nation::Elmorad, 59, 85, Gold(12_000), true);
    assert_eq!(ways(&c, PROTEAN_LEVEL, HAGARD), [way]);
    assert_eq!(ways(&c, DORION_LEVEL, HAGARD), [way]);
}

/// A kingdom gate of Dorion leads into the kingdom's default level, since content 0171 the renewed one: Karus
/// arrives at `LunaskarTown`, El Morad at `HumanTown`, the town points whose `LevelNumber` is the zone.
#[tokio::test]
async fn the_dorion_gates_arrive_in_the_renewed_kingdoms() {
    let (_db, c) = content().await;
    for (guid, nation, zone, level, town) in [
        (
            // GateActor_Child5_1; build 2026-12-23 gave the four Dorion gates new GateGUIDs (DE68BC06-... before)
            "7C6008E0-414266AE-58FF2B89-E8DBA077",
            Nation::Karus,
            ZoneId(2000),
            LUNASKAR_LEVEL,
            "LunaskarTown",
        ),
        (
            // GateActor_Child4 (92F5E533-... before build 2026-12-23)
            "99739987-4D73B558-6CDD359D-184118BE",
            Nation::Elmorad,
            ZoneId(1000),
            PROTEAN_LEVEL,
            "HumanTown",
        ),
    ] {
        let gate = c.gates.gate(DORION_LEVEL, guid).unwrap();
        assert_eq!(gate.nation, nation, "{guid}");
        let kingdom = gate.destinations[0];
        let row = c.gates.destination(kingdom).unwrap();
        assert_eq!(
            (row.zone, &row.arrival),
            (zone, &Arrival::ZoneStart),
            "{guid}"
        );
        let points = c.gates.arrival_points(&c.zones, kingdom, nation);
        let landing: Vec<(&str, &str)> = points
            .iter()
            .map(|p| (p.level_path.as_str(), p.actor_name.as_str()))
            .collect();
        assert_eq!(landing, [(level, town)], "{guid}");
    }
}

/// Every gate of every level to one of the two zones belongs to one nation, and a gate refuses the other
/// one (s2c 0x38 Err-10: `ro-game::gate`, `other_nation_and_unserved_zone_are_refused_with_their_codes`).
#[tokio::test]
async fn the_other_nation_is_refused() {
    let (db, c) = content().await;
    let levels: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT level_path FROM content.map_gate ORDER BY 1")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let nations = |zone| -> Vec<Nation> {
        levels
            .iter()
            .flat_map(|level| ways(&c, level, zone))
            .map(|(nation, ..)| nation)
            .collect()
    };
    // Dorion, the older L_LunaskarKingdom and the renewed Lunaskar level; Dorion, the older
    // L_ProteanKingdom and the renewed Protean level (the snapshot of 2026-12-17 holds both versions)
    assert_eq!(nations(HADDAR), [Nation::Karus; 3]);
    assert_eq!(nations(HAGARD), [Nation::Elmorad; 3]);
}

/// Content 0110 on a database that was imported before it: the Hagard levels and the spawn groups the seed
/// attached to zone 3000 move to 4000, and nothing of them stays behind.
#[tokio::test]
async fn the_hagard_binding_moves_with_its_spawn_groups() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let mut old = String::from(
        "DELETE FROM content.zone_map WHERE zone_id = 4000;
         UPDATE content.zone_map SET is_default = false, level_selection = 'candidate' WHERE zone_id = 3000;",
    );
    for (level, name) in [
        (HAGARD_OLD_LEVEL, "L_HagardCastle"),
        (HAGARD_LEVEL, "L_HagardCastleNew"),
    ] {
        old.push_str(&format!(
            "INSERT INTO content.zone_map (zone_id, level_path, level_selection, is_default, row_status, row_basis)
             VALUES (3000, '{level}', 'candidate', false, 'guessed', 'as the baseline');
             INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis)
             VALUES ('{name}/level', '{level}', 'level', 'guessed', 'test');
             INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis)
             VALUES (3000, '{name}/level', '{level}', 'guessed', 'test');"
        ));
    }
    for sql in [
        old.as_str(),
        include_str!("../../../migrations/content/0110_haddar_hagard_zones.sql"),
    ] {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await
            .unwrap();
    }
    for table in ["zone_map", "zone_spawn_group"] {
        let bound: Vec<(i32, String)> = sqlx::query_as(AssertSqlSafe(format!(
            "SELECT zone_id, level_path FROM content.{table} WHERE level_path LIKE '%/L_Hagard%' ORDER BY 2"
        )))
        .fetch_all(pool)
        .await
        .unwrap();
        assert_eq!(
            bound,
            [
                (4000, HAGARD_OLD_LEVEL.to_owned()),
                (4000, HAGARD_LEVEL.to_owned())
            ],
            "{table}"
        );
    }
}

/// K130: this binary's import as a clone of its snapshot template; the CI runs it first, on its own.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let db = imported().await;
    let build: String =
        sqlx::query_scalar("SELECT client_build FROM content.build_info WHERE id = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(build, BUILD);
}
