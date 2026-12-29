//! The content of the Phase 2 zones (Dorion 7000, Lunaskar 2000, Protean 1000, Death Valley 6000;
//! K113 Q6, K122) against a migrated test database with the real snapshot of build 2026-12-04
//! imported: the levels the zones load (content migrations 0016, and 0171 of the switch to client
//! build 2026-12-17, which binds 1000 and 2000 to the renewed levels), town points per nation, gates
//! and their destinations, and the placed level actors, all looked up by the level path of the older
//! build. What arrives through a renewed default level is tested on the snapshot of 2026-12-17
//! (`phase5_zones.rs`). `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::fs;
use std::path::PathBuf;

use glam::Vec3;
use ro_content::{Arrival, Content, Nation, StartPoint, ValueStatus, load_content};
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_util::{ClientBuild, Gold, ZoneId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-04";
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
const LUNASKAR: &str = "/Game/Maps/LunaskarKingdom/L_LunaskarKingdom";
const LUNASKAR_NEW: &str = "/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew";
const PROTEAN: &str = "/Game/Maps/ProteanKingdom/L_ProteanKingdom";
const HADDAR_LIGHLANDS: &str = "/Game/Maps/HaddarLighlands/L_HaddarLighlands";
const DEATH_VALLEY: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";

/// The gate GUIDs of the two captured c2s 0x05/0x03 requests (poc
/// `tests/pcap-golden/test_tcp_teleport_request_pcap_exact.js:25-26`): level data, not session data.
const LUNASKAR_CASTLE_GATE: &str = "87799856-43645365-364DDD96-812968C5";
const DEATH_VALLEY_LUNASKAR_GATE: &str = "21358AC8-4B5C5C80-1AF6D29B-F93D23CD";

/// The tables the loader reads (as in `tests/load.rs`) plus the three gate tables.
const MAPPINGS: [&str; 17] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    "item_base",
    "npc_template",
    "map_start_point",
    "race_appearance_option",
    "race_tattoo_option",
    "morph_slider_limit",
    "map_replicated_actor",
    "mount",
    "map_gate",
    "map_gate_destination",
    "teleport_gate",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A migrated database with [`MAPPINGS`] imported from the real snapshot, and its content. The
/// database is returned so that it lives as long as the test.
async fn content() -> (TestDb, Content) {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    // K130: a clone of the template that holds this import (imported once per binary build).
    let db = ro_import::test_support::imported(&options).await;
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

fn names(points: Vec<&StartPoint>) -> Vec<&str> {
    points.into_iter().map(|p| p.actor_name.as_str()).collect()
}

/// Content 0016 chose the default levels of the Phase 2 zones; content 0171 moved those of 2000 and 1000
/// to the renewed levels of client build 2026-12-17 (`docs/tools/level-data-17.0.0.md` section 1).
#[tokio::test]
async fn default_level_is_set_for_the_four_phase_two_zones() {
    let (_db, c) = content().await;
    let c = &c;
    let lunaskar = format!("{REMAKE}/LunaskarKingdom/L_LunaskarKingdomNew");
    let protean = format!("{REMAKE}/ProteanKingdom/L_ProteanKingdomNew");
    for (zone, level, status) in [
        (7000, DORION, ValueStatus::Observed),
        (2000, lunaskar.as_str(), ValueStatus::Verified),
        (1000, protean.as_str(), ValueStatus::Observed),
        (6000, DEATH_VALLEY, ValueStatus::Observed),
    ] {
        let default = c
            .zones
            .default_level(ZoneId(zone))
            .unwrap_or_else(|| panic!("zone {zone} has no default level"));
        assert_eq!(default.level_path, level, "zone {zone}");
        assert_eq!(default.row_status, status, "zone {zone}");
        // The other levels of the zone stay candidates without a default.
        let others = c
            .zones
            .levels(ZoneId(zone))
            .filter(|l| l.level_path != level);
        assert!(others.into_iter().all(|l| !l.is_default), "zone {zone}");
    }
    // Vacuum guard: the candidate zones have their alternatives loaded. Zone 2000 keeps both older
    // levels as candidates: L_LunaskarKingdom and /Game/Maps/LunaskarKingdomNew, a package client build
    // 2026-12-17 no longer has but this snapshot does (content 0171 keeps it for this build, K248).
    assert_eq!(c.zones.levels(ZoneId(6000)).count(), 3);
    assert_eq!(c.zones.levels(ZoneId(2000)).count(), 3);
    assert_eq!(
        c.zones.zones_of_level(LUNASKAR_NEW).collect::<Vec<_>>(),
        [ZoneId(2000)]
    );
}

/// The migration on a database that was imported before it: the spawn groups the importer attached to
/// the old binding move along (they reference the pair of zone and level).
#[tokio::test]
async fn the_haddar_binding_moves_with_its_spawn_groups() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let old_state = format!(
        "DELETE FROM content.zone_map WHERE level_path = '{HADDAR_LIGHLANDS}';
         INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis)
         VALUES (4000, '{HADDAR_LIGHLANDS}', 'HaddarLighlands', 'candidate', false, 'guessed', 'as the baseline');
         INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis)
         VALUES ('L_HaddarLighlands/level', '{HADDAR_LIGHLANDS}', 'level', 'guessed', 'test');
         INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis)
         VALUES (4000, 'L_HaddarLighlands/level', '{HADDAR_LIGHLANDS}', 'guessed', 'test');"
    );
    for sql in [
        old_state.as_str(),
        include_str!("../../../migrations/content/0051_haddar_lighlands_zone.sql"),
    ] {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await
            .unwrap();
    }
    let bound: Vec<i32> =
        sqlx::query_scalar("SELECT zone_id FROM content.zone_map WHERE level_path = $1")
            .bind(HADDAR_LIGHLANDS)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(bound, vec![3000]);
    let groups: Vec<i32> =
        sqlx::query_scalar("SELECT zone_id FROM content.zone_spawn_group WHERE level_path = $1")
            .bind(HADDAR_LIGHLANDS)
            .fetch_all(pool)
            .await
            .unwrap();
    assert_eq!(groups, vec![3000]);
}

const REMAKE: &str = "/Game/Maps/REMAKE";
const HAGARD: &str = "/Game/Maps/HagardCastle/L_HagardCastle";

/// A row of `content.zone_map`: zone, level, world map, default.
type Binding = (i32, String, Option<String>, bool);

/// The rows of the nation zones 1000 to 4000, in byte order of the level path.
async fn nation_zone_levels(pool: &sqlx::PgPool) -> Vec<Binding> {
    sqlx::query_as(
        "SELECT zone_id, level_path, map_name, is_default FROM content.zone_map
         WHERE zone_id IN (1000, 2000, 3000, 4000) ORDER BY zone_id, level_path COLLATE \"C\"",
    )
    .fetch_all(pool)
    .await
    .unwrap()
}

fn renewed(zone: i32, level: &str, map: &str) -> Binding {
    (
        zone,
        format!("{REMAKE}/{level}"),
        Some(map.to_owned()),
        true,
    )
}

fn older(zone: i32, level: &str) -> Binding {
    (zone, level.to_owned(), None, false)
}

/// The nation zones after content 0171 (client build 2026-12-17) ran on what 0110 (Phase 5) left: each zone
/// loads its renewed level and keeps the older ones as candidates without a world map.
fn after_the_switch() -> Vec<Binding> {
    vec![
        older(1000, PROTEAN),
        renewed(
            1000,
            "ProteanKingdom/L_ProteanKingdomNew",
            "ProteanKingdomNew",
        ),
        older(2000, LUNASKAR),
        older(2000, LUNASKAR_NEW),
        renewed(
            2000,
            "LunaskarKingdom/L_LunaskarKingdomNew",
            "LunaskarKingdom",
        ),
        older(3000, HADDAR_LIGHLANDS),
        renewed(3000, "HaddarHagard/L_HaddarLighlandsNew", "HaddarLighlands"),
        older(4000, HAGARD),
        renewed(4000, "HaddarHagard/L_HagardCastleNew", "HagardCastle"),
    ]
}

/// Every database runs content 0110 and then 0171, the order of `migrations/content`: Haddar is 3000 and
/// Hagard 4000 (K263 (2)), and the four nation zones load the renewed levels of client build 2026-12-17.
#[tokio::test]
async fn the_migrations_bind_the_nation_zones_to_the_renewed_levels() {
    let db = TestDb::tx().await;
    assert_eq!(nation_zone_levels(db.pool()).await, after_the_switch());
    let statuses: Vec<(i32, String)> = sqlx::query_as(
        "SELECT zone_id, row_status FROM content.zone_map
         WHERE is_default AND zone_id IN (1000, 2000, 3000, 4000) ORDER BY zone_id",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let statuses: Vec<(i32, &str)> = statuses.iter().map(|(z, s)| (*z, s.as_str())).collect();
    // 1000: recorded on the official server; 2000 and 3000: the world maps of the client; 4000: the
    // gate table against the level's own numbers.
    assert_eq!(
        statuses,
        [
            (1000, "observed"),
            (2000, "verified"),
            (3000, "verified"),
            (4000, "guessed")
        ]
    );
}

/// The rows of the nation zones as content 0110 left them on a database that was imported before content
/// 0171: the older levels are the defaults, and spawn groups of the seed name (2000, the package
/// `/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew`) and (4000, the renewed Hagard level).
fn imported_before_the_switch() -> String {
    let lunaskar_new = LUNASKAR_NEW;
    let hagard_new = format!("{REMAKE}/HaddarHagard/L_HagardCastleNew");
    format!(
        "DELETE FROM content.zone_map
         WHERE (zone_id, level_path) IN ((2000, '{REMAKE}/LunaskarKingdom/L_LunaskarKingdomNew'),
                                         (3000, '{REMAKE}/HaddarHagard/L_HaddarLighlandsNew'));
         UPDATE content.zone_map SET is_default = false, map_name = NULL, level_selection = 'candidate'
         WHERE zone_id IN (1000, 2000, 3000, 4000);
         UPDATE content.zone_map SET is_default = true, map_name = 'ProteanKingdomNew'
         WHERE zone_id = 1000 AND level_path = '{PROTEAN}';
         UPDATE content.zone_map SET is_default = true, map_name = 'LunaskarKingdom'
         WHERE zone_id = 2000 AND level_path = '{LUNASKAR}';
         UPDATE content.zone_map SET is_default = true, map_name = 'HaddarLighlands', level_selection = 'only'
         WHERE zone_id = 3000 AND level_path = '{HADDAR_LIGHLANDS}';
         UPDATE content.zone_map SET is_default = true, map_name = 'HagardCastle'
         WHERE zone_id = 4000 AND level_path = '{HAGARD}';
         INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis)
         VALUES ('L_LunaskarKingdomNew/level', '{lunaskar_new}', 'level', 'guessed', 'test'),
             ('L_HagardCastleNew/level', '{hagard_new}', 'level', 'guessed', 'test');
         INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis)
         VALUES (2000, 'L_LunaskarKingdomNew/level', '{lunaskar_new}', 'guessed', 'test'),
             (4000, 'L_HagardCastleNew/level', '{hagard_new}', 'guessed', 'test');"
    )
}

/// Content 0171 on a database imported before it (the development database of K261): the same bindings as
/// a new database, and the spawn groups the seed attached keep their zones.
#[tokio::test]
async fn the_switch_keeps_what_an_imported_database_refers_to() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    for sql in [
        imported_before_the_switch().as_str(),
        include_str!("../../../migrations/content/0171_zone_levels.sql"),
    ] {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(pool)
            .await
            .unwrap();
    }
    assert_eq!(nation_zone_levels(pool).await, after_the_switch());
    let groups: Vec<(i32, String)> = sqlx::query_as(
        "SELECT zone_id, spawn_group_code FROM content.zone_spawn_group
         WHERE spawn_group_code IN ('L_LunaskarKingdomNew/level', 'L_HagardCastleNew/level') ORDER BY 1",
    )
    .fetch_all(pool)
    .await
    .unwrap();
    assert_eq!(
        groups,
        [
            (2000, "L_LunaskarKingdomNew/level".to_owned()),
            (4000, "L_HagardCastleNew/level".to_owned())
        ]
    );
}

#[tokio::test]
async fn every_phase_two_level_has_start_points_for_both_nations() {
    let (_db, c) = content().await;
    let c = &c;
    for (level, karus, elmorad) in [
        (
            DORION,
            &["LunaskarCastleTown1_0"][..],
            &["ProteanCastleTown1_1"][..],
        ),
        (
            LUNASKAR,
            &["LunaskarTown"][..],
            &["LunarValleyHumanTown"][..],
        ),
        (PROTEAN, &["LunarValleyKarusTown"][..], &["HumanTown"][..]),
        (
            DEATH_VALLEY,
            &["CzKarusTown", "CzKarusTown2"][..],
            &["CzHumanGate", "CzHumanGate2"][..],
        ),
    ] {
        assert_eq!(
            names(c.zones.town_points(level, Nation::Karus)),
            karus,
            "{level}"
        );
        assert_eq!(
            names(c.zones.town_points(level, Nation::Elmorad)),
            elmorad,
            "{level}"
        );
        assert_eq!(
            c.zones
                .start_point(level, Nation::Karus)
                .unwrap()
                .actor_name,
            karus[0],
            "{level}"
        );
    }
}

#[tokio::test]
async fn gate_lookup_by_level_and_guid() {
    let (_db, c) = content().await;
    let c = &c;
    let castle = c.gates.gate(LUNASKAR, LUNASKAR_CASTLE_GATE).unwrap();
    assert_eq!(castle.actor_name, "GateActor_Child3_2");
    assert_eq!(castle.nation, Nation::Karus);
    assert_eq!(castle.click_distance_cm, 2500.0);
    assert_eq!(
        castle.position_cm,
        Vec3::new(178_775.28, 10717.0, 1832.1375)
    );
    let names: Vec<&str> = castle
        .destinations
        .iter()
        .map(|&id| c.gates.destination(id).unwrap().name.as_str())
        .collect();
    assert_eq!(
        names,
        [
            "Dorion",
            "DeathValley",
            "EleniaVillage",
            "VurtonCamp",
            "EdinVillage",
            "HaddarGates"
        ]
    );
    let valley = c
        .gates
        .gate(DEATH_VALLEY, DEATH_VALLEY_LUNASKAR_GATE)
        .unwrap();
    assert_eq!(valley.actor_name, "GateActor_Child2");
    assert_eq!(
        valley.position_cm,
        Vec3::new(95_753.83, 44_612.766, -15_075.968)
    );
    // The castle gate's GUID exists only in the old Lunaskar level.
    assert!(c.gates.gate(LUNASKAR_NEW, LUNASKAR_CASTLE_GATE).is_none());
    assert!(c.gates.gate(DORION, LUNASKAR_CASTLE_GATE).is_none());
    assert!(
        c.gates
            .gate(LUNASKAR, &LUNASKAR_CASTLE_GATE.to_lowercase())
            .is_none()
    );
    // Gates per level of the four zones (vacuum guard and the map_gate.md parity of 56). A level's gates include
    // its floor gates: Death Valley's two gate actors and its two floor gates of client 17.0.1 (Gate3_0, Gate3_1;
    // content 0914, P9-539), which the count of 56 leaves out (`GateTable::gate_count`).
    for (level, count) in [(DORION, 4), (LUNASKAR, 6), (PROTEAN, 6), (DEATH_VALLEY, 4)] {
        assert_eq!(c.gates.gates_of_level(level).count(), count, "{level}");
    }
    assert_eq!(c.counts().gates, 56);
}

#[tokio::test]
async fn gate_destination_carries_level_range_and_cost() {
    let (_db, c) = content().await;
    let c = &c;
    let gate = c
        .gates
        .gate(DORION, "DE68BC06-40C742F3-5E549FAF-1FFC2776")
        .unwrap();
    assert_eq!(gate.actor_name, "GateActor_Child5_1");
    let destinations: Vec<_> = gate
        .destinations
        .iter()
        .map(|&id| (id, c.gates.destination(id).unwrap()))
        .collect();
    let rows: Vec<(&str, i32, i32, i32, Gold)> = destinations
        .iter()
        .map(|(_, d)| {
            (
                d.name.as_str(),
                d.zone.0,
                d.minimum_level,
                d.maximum_level,
                d.cost,
            )
        })
        .collect();
    assert_eq!(
        rows,
        [
            ("LunaskarKingdom", 2000, 25, 85, Gold(7000)),
            ("DeathValley", 6000, 50, 85, Gold(15000)),
            ("Narungard", 5000, 1, 85, Gold(10000)),
            ("NarunDungeons", 19000, 1, 85, Gold(10000)),
            ("Haddar", 3000, 59, 85, Gold(12000)),
            ("OrcCamp", 7000, 1, 85, Gold(0)),
        ]
    );
    // A kingdom arrives at the town points of its zone's default level, since content 0171 the renewed
    // one, which this snapshot does not hold: `phase5_zones.rs` checks that arrival on build 2026-12-17.
    let (_, kingdom_row) = destinations[0];
    assert_eq!(kingdom_row.arrival, Arrival::ZoneStart);
    let (valley, _) = destinations[1];
    assert_eq!(
        names(c.gates.arrival_points(&c.zones, valley, Nation::Karus)),
        ["CzKarusTown", "CzKarusTown2"]
    );
    let (camp, camp_row) = destinations[5];
    assert_eq!(
        camp_row.arrival,
        Arrival::InLevel {
            level_path: DORION.to_owned()
        }
    );
    assert_eq!(
        names(c.gates.arrival_points(&c.zones, camp, Nation::Karus)),
        [
            "LunaskarTown1",
            "LunaskarTown2",
            "LunaskarTown3",
            "LunaskarTown4",
            "LunaskarTown5",
            "LunaskarTown6"
        ]
    );
    // Narungard (5000) has content (its single level is its default); that Phase 2 does not serve it
    // is the gate use's check (K122 G4, Task 27), not the content's.
}

#[tokio::test]
async fn duplicate_gate_guid_resolves_per_level() {
    let (_db, c) = content().await;
    let c = &c;
    let guid = "7D48C18F-41F53B30-C7984FB1-A4DAEF99";
    let old = c.gates.gate(LUNASKAR, guid).unwrap();
    let new = c.gates.gate(LUNASKAR_NEW, guid).unwrap();
    assert_eq!(old.actor_name, "GateActor_Child4_5");
    assert_eq!(new.actor_name, "GateActor_Child4_0");
    assert_eq!(old.position_cm, Vec3::new(177_715.0, -52_924.0, 3054.246));
    assert_eq!(
        new.position_cm,
        Vec3::new(172_329.47, -53_417.773, 3017.7988)
    );
    // The 20 GUIDs of the four Phase 2 levels are distinct: the 18 of their gate actors and the two of Death
    // Valley's floor gates of client 17.0.1 (content 0914, P9-539).
    let mut guids: Vec<&str> = [DORION, LUNASKAR, PROTEAN, DEATH_VALLEY]
        .into_iter()
        .flat_map(|level| c.gates.gates_of_level(level))
        .map(|g| g.gate_guid.as_str())
        .collect();
    assert_eq!(guids.len(), 20);
    guids.sort_unstable();
    guids.dedup();
    assert_eq!(guids.len(), 20);
}

/// The zones other than Dorion that Phase 2 serves (K113 Q6).
const PHASE_TWO_ZONES: [i32; 3] = [1000, 2000, 6000];

#[tokio::test]
async fn gate_chain_from_dorion_reaches_the_three_zones_by_nation() {
    let (_db, c) = content().await;
    let c = &c;
    let reachable = |nation: Nation| -> Vec<i32> {
        let mut zones: Vec<i32> = c
            .gates
            .gates_of_level(DORION)
            .filter(|g| g.nation == nation)
            .flat_map(|g| g.destinations.iter())
            .map(|&id| c.gates.destination(id).unwrap())
            .filter(|d| PHASE_TWO_ZONES.contains(&d.zone.0))
            .map(|d| d.zone.0)
            .collect();
        zones.sort_unstable();
        zones.dedup();
        zones
    };
    assert_eq!(reachable(Nation::Karus), [2000, 6000]);
    assert_eq!(reachable(Nation::Elmorad), [1000, 6000]);
}

#[tokio::test]
async fn level_actors_exist_for_every_phase_two_level() {
    let (_db, c) = content().await;
    let c = &c;
    for (level, count) in [
        (DORION, 49),
        (LUNASKAR, 40),
        (PROTEAN, 42),
        (DEATH_VALLEY, 10),
    ] {
        assert_eq!(c.npcs.level_actors(level).len(), count, "{level}");
    }
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own (`scripts/ci.ps1` / `ci.sh`, categories `heavy` and `all`), so the template is built
/// before the other tests start and no test thread waits for another test's build.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let db = content().await.0;
    let build: String =
        sqlx::query_scalar("SELECT client_build FROM content.build_info WHERE id = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(build, BUILD);
}
