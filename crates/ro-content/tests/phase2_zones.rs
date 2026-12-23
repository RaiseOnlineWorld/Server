//! The content of the Phase 2 zones (Dorion 7000, Lunaskar 2000, Protean 1000, Death Valley 6000;
//! K113 Q6, K122) against a migrated test database with the real snapshot of build 2026-12-04
//! imported: default levels (content migration 0016), town points per nation, gates and their
//! destinations, and the placed level actors. `RO_TEST_DB_URL` is mandatory (heavy category, never
//! skipped).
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
const MAPPINGS: [&str; 16] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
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

#[tokio::test]
async fn default_level_is_set_for_the_four_phase_two_zones() {
    let (_db, c) = content().await;
    let c = &c;
    for (zone, level, status) in [
        (7000, DORION, ValueStatus::Observed),
        (2000, LUNASKAR, ValueStatus::Observed),
        (1000, PROTEAN, ValueStatus::Verified),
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
    // Vacuum guard: the candidate zones have their alternatives loaded.
    assert_eq!(c.zones.levels(ZoneId(6000)).count(), 3);
    assert_eq!(c.zones.levels(ZoneId(2000)).count(), 2);
}

/// K190 (content migration 0051): L_HaddarLighlands is a level of zone 3000, observed, beside the two
/// Hagard candidates; zone 4000 has no known level. Neither has a default level, so neither opens.
#[tokio::test]
async fn haddar_lighlands_belongs_to_zone_3000_and_opens_nothing() {
    let (_db, content) = content().await;
    let levels = |zone: i32| -> Vec<(String, ValueStatus, bool)> {
        let mut levels: Vec<_> = content
            .zones
            .levels(ZoneId(zone))
            .map(|m| (m.level_path.clone(), m.row_status, m.is_default))
            .collect();
        levels.sort_by(|a, b| a.0.cmp(&b.0));
        levels
    };
    let guessed = |path: &str| (path.to_owned(), ValueStatus::Guessed, false);
    assert_eq!(
        levels(3000),
        vec![
            (HADDAR_LIGHLANDS.to_owned(), ValueStatus::Observed, false),
            guessed(HAGARD),
            guessed("/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew"),
        ]
    );
    assert!(levels(4000).is_empty());
    for zone in [3000, 4000] {
        let zone = ZoneId(zone);
        assert!(content.zones.definition(zone).is_some(), "{zone:?}");
        assert!(content.zones.default_level(zone).is_none(), "{zone:?}");
    }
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

/// The rows of the nation zones after content 0171, which comes with the switch to client build
/// 2026-12-17 (not in `migrations/content` before it), run on the state `before` makes: zone, level,
/// world map, default.
async fn zone_levels_after_the_build_switch(
    before: &str,
) -> (TestDb, Vec<(i32, String, Option<String>, bool)>) {
    let db = TestDb::tx().await;
    for sql in [
        before,
        include_str!("../../../migrations/build-2026-12-17/content/0171_zone_levels.sql"),
    ] {
        sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
            .execute(db.pool())
            .await
            .unwrap();
    }
    let rows = sqlx::query_as(
        "SELECT zone_id, level_path, map_name, is_default FROM content.zone_map
         WHERE zone_id IN (1000, 2000, 3000, 4000) ORDER BY zone_id, level_path",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    (db, rows)
}

fn renewed(zone: i32, level: &str, map: &str) -> (i32, String, Option<String>, bool) {
    (
        zone,
        format!("{REMAKE}/{level}"),
        Some(map.to_owned()),
        true,
    )
}

fn older(zone: i32, level: &str) -> (i32, String, Option<String>, bool) {
    (zone, level.to_owned(), None, false)
}

/// On the rows every database has now; an imported spawn group of the renewed Hagard level goes with
/// its binding from 3000 to 4000.
#[tokio::test]
async fn the_build_switch_moves_the_nation_zones_to_the_renewed_levels() {
    let hagard = format!("{REMAKE}/HaddarHagard/L_HagardCastleNew");
    let imported = format!(
        "INSERT INTO content.spawn_group (spawn_group_code, level_path, description, row_status, row_basis)
         VALUES ('L_HagardCastleNew/test', '{hagard}', 'level', 'guessed', 'test');
         INSERT INTO content.zone_spawn_group (zone_id, spawn_group_code, level_path, row_status, row_basis)
         VALUES (3000, 'L_HagardCastleNew/test', '{hagard}', 'guessed', 'test');"
    );
    let (db, rows) = zone_levels_after_the_build_switch(&imported).await;
    assert_eq!(
        rows,
        vec![
            older(1000, PROTEAN),
            renewed(
                1000,
                "ProteanKingdom/L_ProteanKingdomNew",
                "ProteanKingdomNew"
            ),
            older(2000, LUNASKAR),
            renewed(
                2000,
                "LunaskarKingdom/L_LunaskarKingdomNew",
                "LunaskarKingdom"
            ),
            older(3000, HADDAR_LIGHLANDS),
            older(3000, HAGARD),
            renewed(3000, "HaddarHagard/L_HaddarLighlandsNew", "HaddarLighlands"),
            renewed(4000, "HaddarHagard/L_HagardCastleNew", "HagardCastle"),
        ]
    );
    let zones: Vec<i32> = sqlx::query_scalar(
        "SELECT zone_id FROM content.zone_spawn_group WHERE spawn_group_code = 'L_HagardCastleNew/test'",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(zones, vec![4000]);
}

/// On the bindings content 0110 (Phase 5) leaves: Haddar 3000 and Hagard 4000 open with their older
/// levels, and the renewed Hagard level is a candidate of 4000 already.
#[tokio::test]
async fn the_build_switch_follows_the_castle_zones_of_phase_5() {
    let opened = format!(
        "DELETE FROM content.zone_map WHERE zone_id IN (3000, 4000);
         INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis)
         VALUES (3000, '{HADDAR_LIGHLANDS}', 'HaddarLighlands', 'only', true, 'observed', 'as 0110'),
             (4000, '{HAGARD}', 'HagardCastle', 'candidate', true, 'verified', 'as 0110'),
             (4000, '{REMAKE}/HaddarHagard/L_HagardCastleNew', NULL, 'candidate', false, 'guessed', 'as 0110');"
    );
    let (_db, rows) = zone_levels_after_the_build_switch(&opened).await;
    let castles: Vec<_> = rows.into_iter().filter(|r| r.0 >= 3000).collect();
    assert_eq!(
        castles,
        vec![
            older(3000, HADDAR_LIGHLANDS),
            renewed(3000, "HaddarHagard/L_HaddarLighlandsNew", "HaddarLighlands"),
            older(4000, HAGARD),
            renewed(4000, "HaddarHagard/L_HagardCastleNew", "HagardCastle"),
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
    // Gates per level of the four zones (vacuum guard and the map_gate.md parity of 56).
    for (level, count) in [(DORION, 4), (LUNASKAR, 6), (PROTEAN, 6), (DEATH_VALLEY, 2)] {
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
    let (kingdom, kingdom_row) = destinations[0];
    assert_eq!(kingdom_row.arrival, Arrival::ZoneStart);
    assert_eq!(
        names(c.gates.arrival_points(&c.zones, kingdom, Nation::Karus)),
        ["LunaskarTown"]
    );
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
    // The 18 GUIDs of the four Phase 2 levels are distinct.
    let mut guids: Vec<&str> = [DORION, LUNASKAR, PROTEAN, DEATH_VALLEY]
        .into_iter()
        .flat_map(|level| c.gates.gates_of_level(level))
        .map(|g| g.gate_guid.as_str())
        .collect();
    assert_eq!(guids.len(), 18);
    guids.sort_unstable();
    guids.dedup();
    assert_eq!(guids.len(), 18);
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
