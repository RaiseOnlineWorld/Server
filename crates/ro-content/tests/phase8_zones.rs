//! Every zone of `content.zone_definition` on the snapshot the server serves (client build 2026-12-23, K341/K360;
//! Phase 8 Task 29, `docs/phase-8/zones.md`): open, or closed by a user decision that names it (K219 (2): all
//! zones are open; K271 (1): the closed zones, `content.zone_entry_closed`); a start point of every open zone,
//! by the landing rule (K270 (1), `content.zone_map.landing_level_number`), on its level's navmesh
//! (`data/navmesh/2026-12-23`); every gate of a loaded level leads to an open zone or is refused. The database
//! is a template clone (K130) of the import of the real snapshot with the gate tables, on the content
//! migrations (Phase 5's 0171 of the build switch, 0300 to 0319 and 0331 among them). `RO_TEST_DB_URL` is
//! mandatory (heavy category, never skipped).
//!
//! Open and closed come from the data (`ZoneTable::closed_zones`), the start points from Phase 5's landing rule
//! (`ZoneLevel::landing_number`, `ZoneTable::town_points`). The expected values below are exact, computed from
//! the migrations, the level export and `DT_TeleportGateInfoDB` of the snapshot and the navmesh files: a zone,
//! a point or a gate that changes category fails the test, so a later migration updates them on purpose.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use ro_content::{Arrival, Content, Nation, NavMeshes, load_content};
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_util::{ClientBuild, ZoneId};

const BUILD: &str = "2026-12-23";
const DEATH_VALLEY: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const JAIL_ISLAND: &str = "/Game/Maps/JailIsland/L_JailIsland";
/// The user's decisions (K numbers), read to check that each decision a closed zone cites is there.
const DECISION_LOG: &str = "docs/brainstorm/2026-12-06-decision-log.md";

/// The tables the loader reads plus the three gate tables (as `tests/phase2_zones.rs`).
const MAPPINGS: [&str; 17] = [
    "premium_type",
    "premium_exp",
    "level_exp",
    "class_coefficient",
    "class_start",
    "item",
    // The base rows: an item is one a player can hold only beside its base row (`Items::is_reachable`); the
    // content check of Phase 7's lucky draws reads it.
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

/// The open zones: a default level, a positive number, and no row of `content.zone_entry_closed` (K219 (2)).
/// Opened by Phase 2 (7000, 2000, 1000, 6000) and Phase 5 (3000, 4000, 5000, 3500, 19000).
const OPEN: [i32; 9] = [1000, 2000, 3000, 3500, 4000, 5000, 6000, 7000, 19_000];

/// K271 (1) (2026-12-23) approved `content.zone_entry_closed` with this many rows (dungeons, arenas,
/// provisional zones), each naming the task that opens it; the log's row says so. K316 (content 0550) keeps the
/// count: it moves the rows of 16000 and -5 to 15000 and 15500.
const K271_ROWS: usize = 20;

/// K349 (content 0553) adds one more row: the Snowball War's own zone 18501, closed to gates until its event's
/// registration (Phase 7 Task 17), as every event zone.
const K349_ROWS: usize = 1;

/// The task each row of `content.zone_entry_closed` names (`opened_by`, content 0310) and the decisions that
/// close the zone until then. Every row is one of K271 (1)'s; the jail follows K245 (2) as well (only a GM sends
/// players there; K312 points the plan's Q15 to it), the provisional numbers K220 (2) (the recording). K316
/// (content 0550) closes 15000 Land of Despair until Phase 7 Task 10 and 15500 Dragon's Lair until Task 11c in
/// place of 16000 and the provisional -5 (whose opener, Phase 7 Task 4a, is gone with its row).
const OPENERS: [(&str, &str); 10] = [
    ("Phase 7 Task 10", "K271 (1), K316"),
    ("Phase 7 Task 11a", "K271 (1)"),
    ("Phase 7 Task 11b", "K271 (1)"),
    ("Phase 7 Task 11c", "K271 (1)"),
    ("Phase 7 Task 15", "K271 (1)"),
    ("Phase 7 Task 17", "K271 (1), K349"),
    ("Phase 7 Task 18", "K271 (1)"),
    ("Phase 7 Task 22", "K271 (1)"),
    ("Phase 8 Q15", "K271 (1), K245 (2), K312"),
    (
        "the zone number of the recording (K220 (2))",
        "K271 (1), K220 (2)",
    ),
];

/// The zones that load no level and that `content.zone_entry_closed` has no row for: K316 (content 0550) moved
/// their one level each (baseline `content.zone_map`) to the dungeons' numbers, L_SoloDungeon from 16000 to 15000
/// Land of Despair and L_ClanDungeon from the provisional -5 to 15500 Dragon's Lair; their zone rows stay.
const WITHOUT_A_LEVEL: [i32; 2] = [-5, 16_000];

/// The open zones whose landing number is another zone's (`content.zone_map.landing_level_number`): Haddar
/// lands on the points of 4000 its renewed level copied from the Hagard level (content 0331), Arden Valley on
/// the points of 21 (K270 (1), content 0302). Every other open zone lands on its own number.
const OTHER_LANDING: [(i32, i32); 2] = [(3000, 4000), (3500, 21)];

/// The town points of open zones that stand over no polygon of their navmesh; each nation of their zone has
/// another one on it. `CzKarusTown` is the first Karus point by name, so `ZoneTable::start_point` names it;
/// the landing draws among both points (K122 G2).
const OFF_THE_MESH: [(&str, &str); 1] = [(DEATH_VALLEY, "CzKarusTown")];

/// The zones whose default level has no navmesh in the export of 2026-12-23 (manifest reason "no navmesh"; the
/// same list as 2026-12-17's).
const WITHOUT_NAVMESH: [(i32, &str); 1] = [(5500, JAIL_ISLAND)];

/// Why a gate destination refuses a player of the nation.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Refusal {
    /// The zone's entry is closed (`content.zone_entry_closed`): only a full GM passes (s2c 0x38 Err-11).
    Closed,
    /// No arrival point for the nation: `ro-game`'s gate use answers s2c 0x38 Err-11 (`teleport::gate`, K306).
    NoLanding,
}

/// The gate destinations that refuse the gate's nation: (level, gate actor, destination row, nation, why).
/// None since Phase 5: Haddar 3000 lands on its points of 4000 (content 0331), and no gate of a loaded level
/// leads into a closed zone.
const REFUSED: [(&str, &str, &str, Nation, Refusal); 0] = [];

/// The zones whose default level holds a gate: eight open zones with `GateActor_*` actors, Narun Tower with its
/// 20 floor gates only (`AbysActor_C`, content 0280), and three closed zones (-4, 2500, 7500: their gates lead
/// out).
const GATED_ZONES: [i32; 12] = [
    -4, 1000, 2000, 2500, 3000, 3500, 4000, 5000, 6000, 7000, 7500, 19_000,
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A migrated database (content 0171 of the build switch and Phase 5's 0300 to 0331 included) with [`MAPPINGS`] imported from the real
/// snapshot of [`BUILD`], and its content. The database is returned so that it lives as long as the test.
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
    // Content 0171 of the build switch is an ordinary content migration since Phase 5 Task 1c (K248, K261): the
    // migrated database runs it before the import, as `phase5_zones` relies on.
    let db = ro_import::test_support::imported(&options).await;
    let content = load_content(db.pool())
        .await
        .unwrap_or_else(|e| panic!("the content of build {BUILD} does not load: {e}"));
    (db, content)
}

/// Every zone number of `content.zone_definition`, in order.
async fn zone_ids(db: &TestDb) -> Vec<i32> {
    sqlx::query_scalar("SELECT zone_id FROM content.zone_definition ORDER BY zone_id")
        .fetch_all(db.pool())
        .await
        .unwrap()
}

/// The zones that are open on `content`: a default level, a positive number, and an open entry
/// (`ZoneTable::is_entry_closed`, content 0310).
fn open_zones(content: &Content, zones: &[i32]) -> BTreeSet<i32> {
    zones
        .iter()
        .copied()
        .filter(|&zone| {
            zone > 0
                && !content.zones.is_entry_closed(ZoneId(zone))
                && content.zones.default_level(ZoneId(zone)).is_some()
        })
        .collect()
}

/// The row of decision `number` ("K271") in the decision log, if it has one.
fn decision_row<'l>(log: &'l str, number: &str) -> Option<&'l str> {
    let start = format!("| {number} |");
    log.lines().find(|line| line.starts_with(&start))
}

/// The navmeshes of the default levels of `zones`, and the levels the export has none for.
fn navmeshes(content: &Content, zones: &[i32]) -> (NavMeshes, Vec<(String, String)>) {
    let levels: BTreeSet<String> = zones
        .iter()
        .filter_map(|&zone| content.zones.default_level(ZoneId(zone)))
        .map(|level| level.level_path.clone())
        .collect();
    let dir = repository_root().join("data/navmesh").join(BUILD);
    let (meshes, report) = NavMeshes::load_dir(&dir, &ClientBuild::new(BUILD).unwrap(), |level| {
        levels.contains(level)
    })
    .unwrap();
    assert!(report.refused.is_empty(), "{:#?}", report.refused);
    let without = report
        .without_mesh
        .into_iter()
        .map(|level| (level.level, level.reason))
        .collect();
    (meshes, without)
}

#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (db, _) = content().await;
    let build: String =
        sqlx::query_scalar("SELECT client_build FROM content.build_info WHERE id = 1")
            .fetch_one(db.pool())
            .await
            .unwrap();
    assert_eq!(build, BUILD);
}

/// K219 (2): every zone is open unless a row of `content.zone_entry_closed` closes it, and every such row is one of
/// K271 (1)'s (or K349's), naming a task that a decision of the log covers; the zones without a level are listed.
#[tokio::test]
async fn every_zone_is_open_or_closed_by_a_named_decision() {
    let (db, c) = content().await;
    let zones = zone_ids(&db).await;
    // vacuum guard: the 30 rows of the baseline seed (zone_definition.md section 7), 15500 Dragon's Lair, the
    // copy of -5's row that content 0550 (K316) adds, and 18501 SnowWar, the copy of 18000's row that content
    // 0553 (K349) adds; migration rows, not rows of the snapshot
    assert_eq!(zones.len(), 32);
    assert_eq!(c.zones.definition_count(), 32);

    // the decisions the openers cite are rows of the log; K271 (1) approved this many closed zones
    let log = fs::read_to_string(repository_root().join(DECISION_LOG)).unwrap();
    let openers: BTreeMap<&str, &str> = OPENERS.into_iter().collect();
    assert_eq!(openers.len(), OPENERS.len(), "an opener listed twice");
    for decisions in openers.values() {
        assert!(decisions.starts_with("K271 (1)"), "{decisions}");
        for decision in decisions.split(", ") {
            let number = decision.split(' ').next().unwrap();
            assert!(
                decision_row(&log, number).is_some(),
                "{number}: no row in {DECISION_LOG}"
            );
        }
    }
    let k271 = decision_row(&log, "K271").unwrap();
    assert!(
        k271.contains(&format!("`content.zone_entry_closed` ({K271_ROWS} rows")),
        "{k271}"
    );

    // the closed zones of the data (content 0310), each closed until a task a decision names
    let closed: BTreeMap<i32, &str> = c
        .zones
        .closed_zones()
        .map(|z| (z.zone_id.0, z.opened_by.as_str()))
        .collect();
    assert_eq!(closed.len(), K271_ROWS + K349_ROWS);
    for (zone, by) in &closed {
        assert!(zones.contains(zone), "{zone}: a zone row");
        assert!(
            openers.contains_key(by),
            "{zone}: closed until {by:?}, which no decision of OPENERS names"
        );
    }
    let used: BTreeSet<&str> = closed.values().copied().collect();
    let listed: BTreeSet<&str> = openers.keys().copied().collect();
    assert_eq!(used, listed, "an opener that closes no zone");

    let open = open_zones(&c, &zones);
    assert_eq!(open, BTreeSet::from(OPEN));
    for zone in WITHOUT_A_LEVEL {
        assert!(zones.contains(&zone), "{zone}: a zone row");
        assert_eq!(c.zones.levels(ZoneId(zone)).count(), 0, "{zone}: no level");
    }
    // each zone is in exactly one of the three lists
    for &zone in &zones {
        let places = [
            open.contains(&zone),
            closed.contains_key(&zone),
            WITHOUT_A_LEVEL.contains(&zone),
        ];
        assert_eq!(
            places.iter().filter(|&&p| p).count(),
            1,
            "{zone}: {places:?}"
        );
    }
    assert_eq!(
        OPEN.len() + closed.len() + WITHOUT_A_LEVEL.len(),
        zones.len()
    );
    // every open zone has its definition
    for zone in OPEN {
        assert!(c.zones.definition(ZoneId(zone)).is_some(), "{zone}");
    }
}

/// Every open zone has, for each nation, a landing by Phase 5's rule (the town points whose `LevelNumber` is the
/// default level's landing number, `ZoneLevel::landing_number`), and one of them over its level's navmesh. The
/// zones without a navmesh, the zones that land on another zone's number and the points off the mesh are exact
/// lists.
#[tokio::test]
async fn every_open_zone_has_a_start_point_on_its_navmesh() {
    let (db, c) = content().await;
    let zones = zone_ids(&db).await;
    let (meshes, without_mesh) = navmeshes(&c, &zones);

    // the zones whose default level has no navmesh, and why
    let mut missing = Vec::new();
    for &zone in &zones {
        let Some(level) = c.zones.default_level(ZoneId(zone)) else {
            continue;
        };
        if meshes.level(&level.level_path).is_none() {
            missing.push((zone, level.level_path.as_str()));
        }
    }
    assert_eq!(missing, WITHOUT_NAVMESH);
    for (_, level) in WITHOUT_NAVMESH {
        assert!(
            without_mesh
                .iter()
                .any(|(l, reason)| l == level && reason == "no navmesh"),
            "{level}: {without_mesh:?}"
        );
    }

    let open = open_zones(&c, &zones);
    let mut checked = 0;
    let mut off = Vec::new();
    let mut other = Vec::new();
    for &zone in &open {
        let row = c.zones.default_level(ZoneId(zone)).unwrap();
        let level = &row.level_path;
        let landing = row.landing_number();
        if landing != zone {
            other.push((zone, landing));
        }
        let mesh = meshes
            .level(level)
            .unwrap_or_else(|| panic!("{zone}: a navmesh of {level}"));
        for nation in [Nation::Karus, Nation::Elmorad] {
            let towns = c.zones.town_points(level, nation);
            assert!(!towns.is_empty(), "{zone} {nation:?}: a start point");
            assert!(
                towns.iter().all(|p| p.level_number == landing),
                "{zone} {nation:?}: {towns:?}"
            );
            assert_eq!(
                c.zones.start_point(level, nation).map(|p| &p.actor_name),
                towns.first().map(|p| &p.actor_name),
                "{zone} {nation:?}"
            );
            let mut on = 0;
            for point in towns {
                checked += 1;
                if mesh.poly_at(point.location_cm.as_dvec3()).is_some() {
                    on += 1;
                } else {
                    off.push((level.as_str(), point.actor_name.as_str()));
                }
            }
            assert!(on > 0, "{zone} {nation:?}: no start point on the navmesh");
        }
    }
    assert_eq!(other, OTHER_LANDING);
    assert_eq!(off, OFF_THE_MESH);
    // vacuum guard: one town point per nation in eight open zones, two in Death Valley
    assert_eq!(checked, 20);
}

/// Every destination of every gate of a loaded level (the default level of a zone; Narun Tower's floor gates
/// included) leads, for each nation the gate serves, to an open zone with an arrival point, or is refused: a
/// closed zone lets only a full GM through, and a destination without an arrival point refuses everybody (both
/// s2c 0x38 Err-11). No gate leads into a zone that is neither open nor closed.
#[tokio::test]
async fn every_gate_leads_to_an_open_zone_or_is_refused() {
    let (db, c) = content().await;
    let zones = zone_ids(&db).await;
    let open = open_zones(&c, &zones);

    let mut gates = 0;
    let mut gated = BTreeSet::new();
    // destinations per nation by arrival: another zone's landing, a point of the gate's level, a floor
    let (mut to_zone, mut in_level, mut to_floor) = (0, 0, 0);
    let mut led = 0;
    let mut refused = Vec::new();
    for &zone in &zones {
        let Some(level) = c.zones.default_level(ZoneId(zone)) else {
            continue;
        };
        for gate in c.gates.gates_of_level(&level.level_path) {
            gates += 1;
            gated.insert(zone);
            let nations = if gate.nation == Nation::All {
                vec![Nation::Karus, Nation::Elmorad]
            } else {
                vec![gate.nation]
            };
            for &id in &gate.destinations {
                let destination = c.gates.destination(id).unwrap();
                let to = destination.zone;
                for &nation in &nations {
                    match destination.arrival {
                        Arrival::ZoneStart => to_zone += 1,
                        Arrival::InLevel { .. } => in_level += 1,
                        Arrival::Floor { .. } => to_floor += 1,
                    }
                    let arrival = c.gates.arrival_points(&c.zones, id, nation);
                    let why = if c.zones.is_entry_closed(to) {
                        Refusal::Closed
                    } else if arrival.is_empty() {
                        Refusal::NoLanding
                    } else {
                        assert!(
                            open.contains(&to.0),
                            "{} {} -> {} ({nation:?}): zone {} is neither open nor closed",
                            gate.level_path,
                            gate.actor_name,
                            destination.name,
                            to.0
                        );
                        led += 1;
                        continue;
                    };
                    refused.push((
                        gate.level_path.as_str(),
                        gate.actor_name.as_str(),
                        destination.name.as_str(),
                        nation,
                        why,
                    ));
                }
            }
        }
    }
    assert_eq!(refused, REFUSED);
    assert_eq!(gated, BTreeSet::from(GATED_ZONES));
    // vacuum guard: 39 gate actors and 20 floor gates; 109 destinations per nation of the gate actors, 78 of the
    // floor gates (two of them to Dorion's landing)
    assert_eq!(gates, 59);
    assert_eq!((to_zone, in_level, to_floor), (68, 43, 76));
    assert_eq!(led, 187);
}
