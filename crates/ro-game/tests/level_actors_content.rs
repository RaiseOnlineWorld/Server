//! The Dorion seeds of the content against the captured answers (Task 35, R-PROTO-8): the real
//! snapshot of build 2026-12-04 is imported into a test database (the level actors of
//! `map_replicated_actor`; the `npc_stat` seed is content migration 0014), the zone's setup is built
//! with `ZoneSetup::from_content`, and the instance answers the client's captured
//! `ServerGetNpcClinet` requests of the reference session (`common/level_golden.rs`). Every one of the
//! 47 `InitNpcClinet` contents must be the captured one bit for bit: the actor → NPC id mapping of
//! the level export and the seven init values of every seed row. The same content answers the
//! client's captured TCP actor list requests (c2s 0x03/0x05, Task 38a,
//! `common/actor_list_golden.rs`): the 10 captured NPC entries (7 NPC actors) must be the captured ones (HP and MP of
//! the seed rows, the entry form of the catalog facts). `RO_TEST_DB_URL` is mandatory (db
//! category, never skipped).
//!
//! The same import also checks every `class_start` row against the load-time stat check of K184
//! (Phase 4 Task 21b).

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::cast_possible_truncation
)]

#[path = "common/actor_list_golden.rs"]
mod actor_list_golden;
mod common;
#[path = "common/level_golden.rs"]
mod level_golden;
#[path = "common/ue_client.rs"]
mod ue_client;
#[path = "common/zone_join.rs"]
mod zone_join;

use glam::Vec3;
use level_golden::{
    FIRST_ACTOR_ID, FIRST_NPC_ID, Level, WORLD_SETTINGS, answers, export_names, logicals,
    npc_opens, records, run,
};
use ro_content::load_content;
use ro_db::test_support::TestDb;
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::instance::{Instance, InstanceDef, InstanceId, OpenBudget};
use ro_game::interest::InterestConfig;
use ro_game::unit::UnitRef;
use ro_game::world::AdmissionId;
use ro_game::zone::remote_actors::InterestTuning;
use ro_game::zone::world_actors::ZoneSetup;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_net_ue::replication::{SpawnVector, read_new_actor};
use ro_pcap::{Fixture, assert_non_vacuous};
use ro_util::{ClientBuild, ZoneId};
use ro_util::{Clock, ManualClock};
use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use ue_client::AnyRefs;

const BUILD: &str = "2026-12-04";

/// The mappings of the tables the content loader reads (as `ro-content/tests/load.rs`).
const MAPPINGS: [&str; 13] = [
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
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// A migrated database with [`MAPPINGS`] imported from the real snapshot.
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
    ro_import::test_support::imported(&options).await
}

#[tokio::test]
async fn the_content_seeds_answer_every_npc_as_the_capture() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: FIRST_NPC_ID,
            last: FIRST_ACTOR_ID - 1,
        },
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    assert_eq!(setup.world_settings.as_deref(), Some(WORLD_SETTINGS));
    assert!(
        setup
            .level_actors
            .iter()
            .all(|a| a.seed.is_some() || a.actor.npc_id.is_none()),
        "every Dorion NPC has its seed"
    );
    let (recs, min_samples) = records();
    let run = run(Level::Content(setup.level_actors)).await;
    let theirs = answers(&recs);
    assert_eq!(theirs.len(), 47);
    let mut compared = 0;
    let mut failures = Vec::new();
    for (npc, (logical, init)) in &theirs {
        let name = &run.cache_names[npc];
        match run.answers.get(npc) {
            Some(ours) if &ours.content == logical.content.bunch.data() => compared += 1,
            Some(_) => failures.push(format!("{name}: content differs, captured {init:?}")),
            None => failures.push(format!("{name}: no answer")),
        }
    }
    assert!(failures.is_empty(), "{failures:#?}");
    assert_eq!(compared, 47);
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(47),
        },
    );
}

#[tokio::test]
async fn the_content_seeds_answer_the_captured_actor_lists() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: actor_list_golden::FIRST_NPC_ID,
            last: actor_list_golden::FIRST_ACTOR_ID - 1,
        },
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    let (_, _, min_samples) = actor_list_golden::exchanges();
    let mut compared = 0;
    let mut failures = Vec::new();
    for (i, c) in actor_list_golden::run(setup.level_actors)
        .await
        .iter()
        .enumerate()
    {
        if c.ours != c.captured {
            failures.push(format!(
                "answer {i}: ours {:?}, captured {:?}",
                c.ours, c.captured
            ));
        }
        compared += c.captured.len();
    }
    assert!(failures.is_empty(), "{failures:#?}");
    // 10 entries of the 7 captured NPC actors (three requested twice)
    assert_eq!(compared, 10);
    assert_non_vacuous(
        compared,
        &Fixture {
            records: Vec::new(),
            min_samples: min_samples.min(10),
        },
    );
}

/// Phase 2 Task 19 (plan addition T19-2, R-TEST-5): with the content's Dorion placements, the
/// registered `[interest]` values and the relevancy facts, a player standing where the official
/// player's pawn spawned (its open in the reference capture) sees exactly the 7 `NPC_C` the
/// official server opened for it, of the level's 47 (`docs/data/tables/map_replicated_actor.md`
/// decision 1). The failure message lists every NPC's distance (sample count and spread).
#[tokio::test]
async fn official_join_opens_the_seven_nearby_npcs() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let setup = ZoneSetup::from_content(
        &content,
        ZoneId(common::DORION),
        1,
        None,
        ActorIdRange {
            first: FIRST_NPC_ID,
            last: FIRST_ACTOR_ID - 1,
        },
        ro_game::instance::ActorIdRange {
            first: 1_000_000,
            last: 1_000_999,
        },
    )
    .unwrap();
    let tuning = InterestTuning {
        grid: InterestConfig {
            cell_size_cm: 8000,
            hysteresis_pct: 10,
            max_visible: 128,
            update_every_ticks: 6,
        },
        budget: OpenBudget {
            per_connection_per_tick: 4,
        },
        relevant_timeout_ms: 5000,
        join_classes: vec!["ChatAreaMaradon_C".to_owned(), "ChatArea_Base_C".to_owned()],
    };
    let interest = tuning.setup(setup.level_classes()).unwrap();

    // The capture: the NPCs the official server opened, and where the player's pawn spawned.
    let (recs, _) = records();
    let names = export_names(&recs);
    let mut captured: Vec<String> = npc_opens(&recs)
        .iter()
        .map(|open| names[&open.actor].0.clone())
        .collect();
    captured.sort();
    captured.dedup();
    assert_eq!(captured.len(), 7, "the 7 captured NPC opens");
    let pawn = logicals(&recs, "actor_open")
        .into_iter()
        .find(|l| l.content.class == "ModularPlayerCharacter_C")
        .unwrap();
    let actor =
        read_new_actor(&mut pawn.content.bunch.data().reader(), true, &mut AnyRefs).unwrap();
    let Some(SpawnVector::Quantized(location)) = actor.spawn.unwrap().location else {
        panic!("the pawn's spawn location");
    };
    let [x, y, z] = location.to_vector();
    #[expect(
        clippy::cast_possible_truncation,
        reason = "world coordinates in f32 (spec 6.4)"
    )]
    let at = Vec3::new(x as f32, y as f32, z as f32);

    let clock = Arc::new(ManualClock::new(1_796_000_000_000));
    let (_inbound, rx) = tokio::sync::mpsc::channel(16);
    let mut instance = Instance::new(
        InstanceId(1),
        InstanceDef {
            name: "Dorion 1".to_owned(),
            zone: ZoneId(common::DORION),
            channel: 1,
        },
        zone_join::instance_deps(clock.clone() as Arc<dyn Clock>, FIRST_ACTOR_ID),
        rx,
    );
    instance.set_zone(setup).unwrap();
    instance.set_interest(interest).unwrap();
    let mut player = common::player(&common::warrior_row(), 1);
    player.unit.position = at;
    let id = instance.add_player(player, AdmissionId::new(1)).unwrap();
    instance.apply(&mut vec![Effect::ViewReady { viewer: id }]);
    for _ in 0..3 * 6 {
        instance.tick(clock.now());
    }

    let zone = instance.zone().unwrap();
    let mut seen: Vec<String> = instance
        .player(id)
        .unwrap()
        .visible()
        .iter()
        .filter_map(|unit| match unit {
            UnitRef::Level(index) => zone.level_actor_name(index).map(str::to_owned),
            UnitRef::Player(_)
            | UnitRef::Npc(_)
            | UnitRef::LootBox(_)
            | UnitRef::Merchant(_)
            | UnitRef::Pet(_) => None,
        })
        .collect();
    seen.sort();
    let mut spread: Vec<(String, f32)> = zone
        .placed_level_actors()
        .filter(|(_, class, _)| *class == "NPC_C")
        .map(|(index, _, position)| {
            (
                zone.level_actor_name(index).unwrap().to_owned(),
                position.distance(at) / 100.0,
            )
        })
        .collect();
    spread.sort_by(|a, b| a.1.total_cmp(&b.1));
    assert_eq!(spread.len(), 47, "the level's NPCs");
    assert_eq!(seen, captured, "distances in m: {spread:?}");
    assert_non_vacuous(
        seen.len(),
        &Fixture {
            records: Vec::new(),
            min_samples: 7,
        },
    );
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own (`scripts/ci.ps1` / `ci.sh`, categories `heavy` and `all`), so the template is built
/// before the other tests start and no test thread waits for another test's build.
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

/// Task 21b review I-1 (K184): every real `content.class_start` row is consistent at level 1 under
/// the load-time stat check (free stat points plus the five stats less the class's base block equal
/// `free_stat_points(1)`), so no new character is repaired at its first login. A corrected start
/// spread that no longer sums to the base block's 290 fails here, not silently at the login.
#[tokio::test]
async fn every_class_start_row_is_consistent_at_level_1() {
    use ro_game::player::Stats;
    use ro_game::progression::repair::{PointsCheck, stat_check};

    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let rows: Vec<_> = content.classes.starts().collect();
    assert_eq!(rows.len(), 16, "vacuum guard: the 16 creatable races");
    for start in rows {
        let stats = Stats {
            strength: start.strength,
            stamina: start.stamina,
            dexterity: start.dexterity,
            intelligence: start.intelligence,
            charisma: start.charisma,
        };
        assert_eq!(
            stat_check(1, start.class, &stats, start.stat_points),
            PointsCheck::Consistent,
            "{:?} {:?}: {stats:?} + {}",
            start.race,
            start.class,
            start.stat_points
        );
    }
}
