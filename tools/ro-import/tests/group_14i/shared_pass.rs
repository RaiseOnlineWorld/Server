//! The `level_actor` parts of groups 14f and 14i read in one shared pass over the level file (task
//! level-read-once, gap list G-P0-06, K86): every part gets exactly what its own pass gives — the same
//! rows, the same dropped list, the same error — and a value one part reads or drops never counts for
//! another part of the same pass. On fixtures (fast) and on the real level file (ignored: slow).

use std::time::Instant;

use ro_import::extract::{DroppedPath, ExtractorRegistry, SharedPasses};
use ro_import::mapping::{Mapping, Param};
use ro_import::snapshot::Snapshot;
use ro_import::source::{IdMaps, read_table, read_table_shared};
use ro_import::value::Cell;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};

use super::common::{BUILD, Fixture, build};
use super::extractor::{LEVELS, at, level};
use super::{mapping, repository};

/// Every mapping whose source is the `level_actor` extractor (14f: 6 parts, 14i: 9 parts).
const LEVEL_ACTOR_MAPPINGS: [&str; 15] = [
    "map_start_point",
    "map_gate",
    "map_gate_destination",
    "map_region",
    "map_region_point",
    "map_region_skill_rule",
    "map_gathering_node",
    "map_gathering_node_tool",
    "map_gathering_node_drop",
    "map_gathering_point",
    "map_gathering_spawner",
    "map_fishing_area",
    "map_fishing_area_fish",
    "map_fishing_area_rod",
    "map_fishing_area_spline_point",
];

/// The rows of each mapping of [`LEVEL_ACTOR_MAPPINGS`] in the real level file of the served build
/// [`BUILD`] (2026-12-23, P9-460; 176,105 in all). They are the counts group_14f and group_14i expect
/// of the imported tables of that build; the 12-04 file gave 130,057 (188, 56, 140, 349, 588, 8, 3,387,
/// 17,221, 98,101, 4,593, 8, 148, 2,361, 2,398, 511).
const LEVEL_ACTOR_ROWS: [usize; 15] = [
    190, 57, 165, 354, 588, 8, 4_519, 22_775, 130_831, 5_935, 8, 197, 3_139, 6_744, 595,
];

/// What one part read: its rows (also those before an error), its dropped list, or its error.
#[derive(Debug, PartialEq)]
struct Read {
    rows: Vec<Vec<Cell>>,
    dropped: Vec<DroppedPath>,
    error: Option<String>,
}

impl Read {
    fn digest(&self) -> String {
        let text = format!("{:?}\n{:?}\n{:?}", self.rows, self.dropped, self.error);
        hex::encode(Sha256::digest(text.as_bytes()))
    }

    fn dropped(&self, path: &str) -> Option<u64> {
        self.dropped
            .iter()
            .find(|d| d.path == path)
            .map(|d| d.count)
    }
}

/// Reads the table of `mapping`, alone (`shared` `None`: one pass of its own) or as a table of the run
/// that `shared` knows.
fn read(snapshot: &Snapshot, mapping: &Mapping, shared: Option<&SharedPasses>) -> Read {
    let registry = ExtractorRegistry::builtin();
    let mut rows = Vec::new();
    let mut sink = |row| {
        rows.push(row);
        Ok(())
    };
    let ids = IdMaps::default();
    let result = match shared {
        None => read_table(mapping, snapshot, &registry, &ids, &mut sink),
        Some(shared) => read_table_shared(mapping, snapshot, &registry, &ids, shared, &mut sink),
    };
    match result {
        Ok(facts) => Read {
            rows,
            dropped: facts.dropped,
            error: None,
        },
        Err(e) => Read {
            rows,
            dropped: Vec::new(),
            error: Some(e.to_string()),
        },
    }
}

/// Reads every mapping alone.
fn read_alone(snapshot: &Snapshot, mappings: &[Mapping]) -> Vec<Read> {
    mappings.iter().map(|m| read(snapshot, m, None)).collect()
}

/// Reads the mappings as the tables of one run, in the given order.
fn read_as_one_run(snapshot: &Snapshot, mappings: &[Mapping]) -> Vec<Read> {
    let shared = SharedPasses::new(mappings);
    mappings
        .iter()
        .map(|m| read(snapshot, m, Some(&shared)))
        .collect()
}

fn fixture_snapshot(fixture: &mut Fixture, level: &Value) -> Snapshot {
    fixture.file(LEVELS, format!("{level}\n"));
    fixture.snapshot()
}

/// A reference to the asset `name` in `package`, as the export writes it.
fn asset(class: &str, package: &str, name: &str) -> Value {
    json!({ "ObjectName": format!("{class}'{name}'"), "ObjectPath": format!("{package}/{name}.0") })
}

/// The fixture level of `extractor.rs` with a tool and two drop entries on the node, and a catch, an
/// empty catch slot and a rod in the fishing area, so every 14i part of the node and the area emits.
fn rich_level() -> Value {
    let mut level = level();
    let drop = |item: i64, flag: &str| json!({ "ItemId": item, "FlagItem": flag, "Duration": 0, "ExpirationTime": 0, "RentalTime": 0 });
    at(&mut level, 0)["properties"]["PlayerEquipItems"] = json!([{
        "EquipItemID": asset("MMOEquipItem", "/Game/MMO/MMOObje/MineObjects/MineItemsDataAsset", "Kazma3"),
        "UseItemID": 0, "GainXP": 3600, "DropTime": 15.0,
        "DropItem": [
            drop(650_007_010, "ItemFlag::ITEM_FLAG_NONE"),
            drop(0, "ItemFlag::ITEM_FLAG_NOT_TRADEMERCHANT"),
        ]
    }]);
    let fishing = "/Game/MMO/MMOObje/FishSystem/FishAsset";
    at(&mut level, 2)["properties"]["Level1Drop"] = json!([
        { "FishInfo": asset("MMOFishInfo", fishing, "BloodStar"), "DropCount": 5 },
        { "FishInfo": null, "DropCount": 0 },
    ]);
    at(&mut level, 2)["properties"]["EquipItem"] =
        json!([asset("MMOFishRod", fishing, "BasicRodLevel1")]);
    level
}

fn mappings(names: &[&str]) -> Vec<Mapping> {
    names.iter().map(|name| mapping(name)).collect()
}

#[test]
fn a_shared_pass_gives_every_part_what_its_own_pass_gives() {
    let mut fixture = Fixture::new();
    let snapshot = fixture_snapshot(&mut fixture, &rich_level());
    let forward = mappings(&LEVEL_ACTOR_MAPPINGS);
    let alone = read_alone(&snapshot, &forward);
    // vacuum guard: a node with one tool and two drop entries, a point, an area with one catch and
    // one rod (no 14f actors, no spline points: those parts drop every export)
    let rows: Vec<usize> = alone.iter().map(|r| r.rows.len()).collect();
    assert_eq!(
        rows,
        [0, 0, 0, 0, 0, 0, 1, 1, 2, 1, 0, 1, 1, 1, 0],
        "{alone:?}"
    );
    // a part without rows ends with the coverage error of an empty block; the others with their
    // dropped lists
    for read in &alone {
        match &read.error {
            Some(error) => {
                assert!(
                    read.rows.is_empty() && error.contains("EmptySource"),
                    "{error}"
                );
            }
            None => assert!(
                !read.rows.is_empty() && !read.dropped.is_empty(),
                "{read:?}"
            ),
        }
    }
    assert_eq!(read_as_one_run(&snapshot, &forward), alone);
    // another order: other parts read first and keep the results of the others
    let mut backward = forward.clone();
    backward.reverse();
    let mut alone_backward = alone;
    alone_backward.reverse();
    assert_eq!(read_as_one_run(&snapshot, &backward), alone_backward);
}

/// The tool part drops every node value it does not map (`finish_all`); the node part reads some and
/// fails on an actor value no rule names. In a shared pass the marks of one part are cleared before
/// the next part's turn: a drop of the tool part must not hide the unknown value from the node part,
/// and a value the node part reads must still be dropped (and counted) by the tool part.
#[test]
fn a_value_one_part_reads_or_drops_never_counts_for_another_part() {
    let order = mappings(&[
        "map_gathering_node_tool",
        "map_gathering_node",
        "map_gathering_node_drop",
    ]);
    // an actor value no rule of the node part names
    let mut unknown = rich_level();
    at(&mut unknown, 0)["properties"]["UnlistedValue"] = json!(7);
    let mut fixture = Fixture::new();
    let snapshot = fixture_snapshot(&mut fixture, &unknown);
    let alone = read_alone(&snapshot, &order);
    let node_error = alone[1].error.clone().unwrap_or_default();
    assert!(node_error.contains("UnlistedValue"), "{node_error}");
    assert_eq!(alone[0].error, None);
    assert_eq!(
        alone[0].dropped("exports[*].properties.UnlistedValue"),
        Some(1)
    );
    assert_eq!(read_as_one_run(&snapshot, &order), alone);

    // a value the node part reads (SpawnTime) is dropped by the tool and drop parts after it
    let order = mappings(&[
        "map_gathering_node",
        "map_gathering_node_tool",
        "map_gathering_node_drop",
    ]);
    let mut fixture = Fixture::new();
    let snapshot = fixture_snapshot(&mut fixture, &rich_level());
    let shared = read_as_one_run(&snapshot, &order);
    assert_eq!(shared[0].error, None);
    assert_eq!(
        shared[1].dropped("exports[*].properties.SpawnTime"),
        Some(1)
    );
    assert_eq!(
        shared[2].dropped("exports[*].properties.SpawnTime"),
        Some(1)
    );
    assert_eq!(shared, read_alone(&snapshot, &order));
}

/// The block that starts the shared pass fails in the extractor: the pass ends, nothing is kept, and
/// the other blocks are read at their own turn (alone, or sharing a pass among themselves) with their
/// own results.
#[test]
fn when_the_block_that_starts_the_pass_fails_the_others_read_at_their_own_turn() {
    let order = mappings(&[
        "map_gathering_node",
        "map_gathering_node_tool",
        "map_gathering_node_drop",
    ]);
    let mut unknown = rich_level();
    at(&mut unknown, 0)["properties"]["UnlistedValue"] = json!(7);
    let mut fixture = Fixture::new();
    let snapshot = fixture_snapshot(&mut fixture, &unknown);
    let alone = read_alone(&snapshot, &order);
    let shared = SharedPasses::new(&order);
    let node = read(&snapshot, &order[0], Some(&shared));
    let node_error = node.error.clone().unwrap_or_default();
    assert!(node_error.contains("UnlistedValue"), "{node_error}");
    assert_eq!(shared.kept(), 0, "the failed pass kept results");
    let tool = read(&snapshot, &order[1], Some(&shared));
    // the tool block starts a new pass and keeps the drop block's result
    assert_eq!(shared.kept(), 1);
    let drop = read(&snapshot, &order[2], Some(&shared));
    assert_eq!(shared.kept(), 0);
    assert_eq!(tool.rows.len(), 1);
    assert_eq!(drop.rows.len(), 2);
    assert_eq!(vec![node, tool, drop], alone);
}

/// A block of the run whose part is unknown is not read by another part's pass; its own turn gives the
/// error of its own pass.
#[test]
fn a_block_with_an_unknown_part_gets_its_own_error_in_a_shared_run() {
    let mut unknown = mapping("map_gate");
    for source in &mut unknown.sources {
        source
            .params
            .insert("part".to_owned(), Param::Text("no_such_part".to_owned()));
    }
    let order = vec![mapping("map_gathering_node"), unknown];
    let mut fixture = Fixture::new();
    let snapshot = fixture_snapshot(&mut fixture, &level());
    let alone = read_alone(&snapshot, &order);
    let error = alone[1].error.clone().unwrap_or_default();
    assert!(error.contains("unknown part `no_such_part`"), "{error}");
    assert_eq!(read_as_one_run(&snapshot, &order), alone);
}

#[allow(
    clippy::print_stdout,
    reason = "the digests and times are the recorded comparison"
)]
#[test]
#[ignore = "reads the 359 MB level file once per part and once shared: 16 passes, several minutes (category full)"]
fn every_level_actor_part_reads_the_same_in_a_shared_pass_on_the_real_level_file() {
    let snapshot =
        Snapshot::open(&repository().join("data/builds").join(BUILD), &build(BUILD)).unwrap();
    let all = mappings(&LEVEL_ACTOR_MAPPINGS);
    let started = Instant::now();
    let shared = read_as_one_run(&snapshot, &all);
    println!(
        "shared: all 15 parts in {:.1} s",
        started.elapsed().as_secs_f64()
    );
    let mut compared = 0;
    for (((name, mapping), shared), expected_rows) in LEVEL_ACTOR_MAPPINGS
        .iter()
        .zip(&all)
        .zip(&shared)
        .zip(LEVEL_ACTOR_ROWS)
    {
        let started = Instant::now();
        let alone = read(&snapshot, mapping, None);
        // short lines: the test log cuts long ones
        println!(
            "{name}: rows {}, dropped {}, alone {:.1} s",
            alone.rows.len(),
            alone.dropped.len(),
            started.elapsed().as_secs_f64()
        );
        println!("  alone  sha256 {}", alone.digest());
        println!("  shared sha256 {}", shared.digest());
        assert_eq!(alone.error, None, "{name}");
        assert!(
            *shared == alone,
            "{name}: the shared pass read other rows or drops"
        );
        // vacuum guard: the exact rows of every mapping
        assert_eq!(alone.rows.len(), expected_rows, "{name}");
        compared += alone.rows.len();
    }
    assert_eq!(compared, 176_105);
}
