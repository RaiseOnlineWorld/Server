//! The Phase 2 zones of the imported content (Task 24, K113 Q6, K122): the real snapshot of build
//! 2026-12-04 is imported into a test database, and every zone the development game-server rows
//! serve (`ro-import`'s seed, K116) builds its world from the content as the boot does
//! (`ZoneSetup::from_content`, then `ZoneNet::new` with the development `[instance]` ranges): its
//! default level (Task 9: L_Dorion, L_LunaskarKingdom, L_ProteanKingdom, L_IsleOfConquest_Revize),
//! the level's WorldSettings actor and its placed actors. The wire zone number of Dorion channel 2
//! (7001) names no zone of the content (K119 (1)). `RO_TEST_DB_URL` is mandatory (heavy: the import
//! takes minutes; never skipped).

#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]

use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::path::PathBuf;

use ro_content::load_content;
use ro_db::test_support::TestDb;
use ro_game::instance::ActorIdRange;
use ro_game::world::{ChannelNo, wire_zone_number};
use ro_game::zone::world_actors::{ZoneNet, ZoneSetup};
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::registry::RegistrySteps;
use ro_import::seed::DEVELOPMENT_ZONES;
use ro_util::{ClientBuild, Clock, ManualClock, ZoneId};

const BUILD: &str = "2026-12-04";

/// The mappings of the tables the content loader reads (as `level_actors_content.rs`); the zone
/// definitions and levels are server-owned rows of the content migrations.
const MAPPINGS: [&str; 12] = [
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
];

/// The default level of each Phase 2 zone (Task 9, content migration 0016; Dorion's since Phase 1).
const DEFAULT_LEVELS: [(i32, &str); 4] = [
    (1000, "L_ProteanKingdom"),
    (2000, "L_LunaskarKingdom"),
    (6000, "L_IsleOfConquest_Revize"),
    (7000, "L_Dorion"),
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

/// The `tick_hz` and the `[instance]` actor id ranges of the committed development configuration.
fn development_instance() -> (u32, ActorIdRange, ActorIdRange, ActorIdRange) {
    let text = fs::read_to_string(repository_root().join("config/development.toml")).unwrap();
    let config: toml::Table = toml::from_str(&text).unwrap();
    let range = |key: &str| {
        let range = &config["instance"][key];
        ActorIdRange {
            first: u64::try_from(range["first"].as_integer().unwrap()).unwrap(),
            last: u64::try_from(range["last"].as_integer().unwrap()).unwrap(),
        }
    };
    let tick_hz = u32::try_from(config["tick_hz"].as_integer().unwrap()).unwrap();
    (
        tick_hz,
        range("npc_actor_ids"),
        range("spawned_actor_ids"),
        range("player_actor_ids"),
    )
}

#[tokio::test]
async fn level_actors_load_for_each_phase_two_zone() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let (tick_hz, npc_ids, spawned_ids, player_ids) = development_instance();
    let clock = ManualClock::new(1_765_000_000_000);

    // The zones the development rows serve, with their channels.
    let mut served: BTreeMap<i32, Vec<u16>> = BTreeMap::new();
    for zone in DEVELOPMENT_ZONES {
        served.entry(zone.zone_id).or_default().push(zone.channel);
    }
    assert_eq!(
        served.keys().copied().collect::<Vec<_>>(),
        DEFAULT_LEVELS.map(|(zone, _)| zone),
        "the development rows serve exactly the Phase 2 zones"
    );

    let mut actors = BTreeMap::new();
    for (zone, level) in DEFAULT_LEVELS {
        for &channel in &served[&zone] {
            let setup = ZoneSetup::from_content(
                &content,
                ZoneId(zone),
                u32::from(channel),
                None,
                npc_ids,
                spawned_ids,
            )
            .unwrap_or_else(|e| panic!("zone {zone} channel {channel}: {e}"));
            assert!(
                setup.level_path.ends_with(&format!("/{level}")),
                "zone {zone}: {}",
                setup.level_path
            );
            assert!(
                setup.world_settings.is_some(),
                "zone {zone}: the level's WorldSettings actor"
            );
            assert!(!setup.level_actors.is_empty(), "zone {zone}: placed actors");
            actors.insert(zone, setup.level_actors.len());
            // The world builds as in the boot: NetGUIDs, the NPCs' actor ids in their range.
            let net = ZoneNet::new(setup, clock.now(), tick_hz, player_ids)
                .unwrap_or_else(|e| panic!("zone {zone} channel {channel}: {e}"));
            let wire = wire_zone_number(ZoneId(zone), ChannelNo::new(channel).unwrap()).unwrap();
            assert_eq!(net.wire_zone(), wire);
            if channel >= 2 {
                // K119 (1): channel n's wire number is no zone of the content
                assert!(
                    content.zones.definition(wire).is_none(),
                    "zone {zone} channel {channel}: {} is a content zone",
                    wire.0
                );
            }
        }
    }
    // vacuum guard: four zones built, each with its placed actors (L_Dorion's 48 besides its
    // WorldSettings: map_replicated_actor.md)
    assert_eq!(actors.len(), 4);
    assert_eq!(actors[&7000], 48);
}

/// Every placed NPC of every level has its init seed (`npc_init_seed.md` section 7, K187), the levels
/// that are not served yet included. Without one the server answers neither `ServerGetNpcClinet` nor
/// the client's actor list request (s2c 0x03/0x05), and a client without that entry never shows the
/// NPC (Phase 1 E2E2-1; the Lunaskar merchants of the Phase 4 test run).
#[tokio::test]
async fn every_placed_npc_of_every_level_has_an_init_seed() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let levels: Vec<String> = sqlx::query_scalar(
        "SELECT DISTINCT level_path FROM content.map_replicated_actor ORDER BY level_path",
    )
    .fetch_all(db.pool())
    .await
    .unwrap();
    let mut placed = BTreeMap::new();
    let mut unseeded = Vec::new();
    for level in &levels {
        for npc in content
            .npcs
            .level_actors(level)
            .iter()
            .filter(|a| a.actor_class == "NPC_C")
        {
            *placed.entry(level.as_str()).or_insert(0) += 1;
            let id = npc.npc_id.unwrap();
            assert!(content.npcs.template(id).is_some(), "{level}: {id:?}");
            assert!(npc.placement.is_some(), "{level}: {}", npc.actor_name);
            match content.npcs.init_seed(id) {
                // it can be shown: it has hit points and a name
                Some(seed) => {
                    assert!(seed.maximum_health > 0, "{level}: {id:?}");
                    assert!(!seed.name.is_empty(), "{level}: {id:?}");
                }
                None => unseeded.push(format!("{level}: {} ({})", npc.actor_name, id.0)),
            }
        }
    }
    assert!(unseeded.is_empty(), "{unseeded:#?}");
    // vacuum guards (map_replicated_actor.md): the 394 placed NPC_C of 29 levels, and those of the
    // served levels
    assert_eq!((placed.len(), placed.values().sum::<i32>()), (29, 394));
    for (level, count) in [
        ("/Game/Maps/ProteanKingdom/L_ProteanKingdom", 40),
        ("/Game/Maps/LunaskarKingdom/L_LunaskarKingdom", 38),
        ("/Game/Maps/DeathValley/L_IsleOfConquest_Revize", 8),
        ("/Game/Maps/Dorion/L_Dorion", 47),
    ] {
        assert_eq!(placed[level], count, "{level}");
    }
    // Every level a zone can open is in the level export; these five place no NPC.
    let zone_levels: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT level_path FROM content.zone_map ORDER BY level_path")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let missing: Vec<_> = zone_levels.iter().filter(|l| !levels.contains(l)).collect();
    assert!(missing.is_empty(), "no placement data: {missing:?}");
    let without_npc: BTreeSet<_> = zone_levels
        .iter()
        .filter(|l| !placed.contains_key(l.as_str()))
        .filter_map(|l| l.rsplit('/').next())
        .collect();
    assert_eq!(
        without_npc,
        BTreeSet::from([
            "L_8v8Arena",
            "L_DeathMatch",
            "L_MageTournement",
            "L_MountRace",
            "L_SnowBall",
        ])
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
