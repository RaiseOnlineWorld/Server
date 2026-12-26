//! The served zones of the imported content (Task 24, K113 Q6, K122): the real snapshot of build
//! 2026-12-17 (client 17.0.0, the build the server serves since the switch, K248) is imported into a
//! test database, and every zone the development game-server rows serve (`ro-import`'s seed, K116)
//! builds its world from the content as the boot does (`ZoneSetup::from_content`, then `ZoneNet::new`
//! with the development `[instance]` ranges): its default level (content 0171: the renewed levels of
//! 1000, 2000, 3000 and 4000; L_IsleOfConquest_Revize, L_Dorion and L_NarunTower as before), the
//! level's WorldSettings actor and its placed actors. The snapshot of 2026-12-04 has neither
//! `REMAKE/LunaskarKingdom/L_LunaskarKingdomNew` nor `REMAKE/HaddarHagard/L_HaddarLighlandsNew`, so these
//! zones cannot be built from it any more. The wire zone number of Dorion channel 2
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

const BUILD: &str = "2026-12-17";

/// The mappings of the tables the content loader reads (as `level_actors_content.rs`); the zone
/// definitions and levels are server-owned rows of the content migrations.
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

/// The default level of each served zone (Phase 2 Task 9, content migration 0016; Dorion's since Phase 1;
/// Haddar and Hagard: Phase 5 Task 5, content migration 0110; the renewed nation levels of client build
/// 2026-12-17: content migration 0171; Arden Valley and Narungard: Task 5b, their baseline rows; the closed
/// dungeons and arenas: Phase 5 Task 5b, content 0312 gives 18000 its default).
const DEFAULT_LEVELS: [(i32, &str); 26] = [
    (1000, "REMAKE/ProteanKingdom/L_ProteanKingdomNew"),
    (2000, "REMAKE/LunaskarKingdom/L_LunaskarKingdomNew"),
    (2500, "L_ClanBoss_5v5"),
    (3000, "REMAKE/HaddarHagard/L_HaddarLighlandsNew"),
    (3500, "L_ArdenValley"),
    (4000, "REMAKE/HaddarHagard/L_HagardCastleNew"),
    (5000, "L_Narungard"),
    (5500, "L_JailIsland"),
    (6000, "L_IsleOfConquest_Revize"),
    (7000, "L_Dorion"),
    (7500, "L_SevenFold"),
    (8000, "L_ClanBoss"),
    (8500, "L_Svaland"),
    (9000, "L_KalebDungeon"),
    (10_000, "L_CrystalFortress"),
    (11_000, "L_MountRace"),
    (12_000, "L_InfernoTemple"),
    (13_000, "L_8v8Arena"),
    (15_000, "L_SoloDungeon"),
    (15_500, "ClanDungeon/L_ClanDungeon"),
    (16_500, "L_LavaDungeon"),
    (17_000, "L_SwampDungeon"),
    (17_500, "L_AbondenersCaveDungeon"),
    (18_000, "L_DeathMatch"),
    // K349 (content 0553): the Snowball War's own zone, its row channel 6
    (18_501, "Deathmatch/MAP/L_SnowBall"),
    (19_000, "L_NarunTower"),
];

/// The level of zone 2000 that only the older build has (content 0171 keeps its `content.zone_map` row).
const OLDER_LUNASKAR_REMAKE: &str = "/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew";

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
async fn level_actors_load_for_each_served_zone() {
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
        "the development rows serve exactly these zones"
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
    // vacuum guard: twenty-six zones built, each with its placed actors (L_Dorion's 49 besides its
    // WorldSettings in build 2026-12-17: 48 NPC_C, AgathaQuest_0 the new one, and ChatAreaMaradon_2)
    assert_eq!(actors.len(), 26);
    assert_eq!(actors[&7000], 49);
}

/// The zones of Task 5b packages 0 to 2 whose entry is closed (Exile Island 5500, Sevenfold 7500; docs/phase-5/maps.md):
/// served like the other closed zones (K271 (2)), each builds its world from the content as an open one does.
#[tokio::test]
async fn the_closed_zones_build_their_world() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let (tick_hz, npc_ids, spawned_ids, player_ids) = development_instance();
    let clock = ManualClock::new(1_765_000_000_000);
    let mut built = 0;
    for (zone, level) in [(5500, "L_JailIsland"), (7500, "L_SevenFold")] {
        assert!(
            DEVELOPMENT_ZONES.iter().any(|z| z.zone_id == zone),
            "zone {zone} is closed but served (K271 (2))"
        );
        let setup = ZoneSetup::from_content(&content, ZoneId(zone), 1, None, npc_ids, spawned_ids)
            .unwrap_or_else(|e| panic!("zone {zone}: {e}"));
        assert!(
            setup.level_path.ends_with(&format!("/{level}")),
            "zone {zone}"
        );
        assert!(setup.world_settings.is_some(), "zone {zone}");
        assert!(!setup.level_actors.is_empty(), "zone {zone}: placed actors");
        let net = ZoneNet::new(setup, clock.now(), tick_hz, player_ids)
            .unwrap_or_else(|e| panic!("zone {zone}: {e}"));
        assert_eq!(net.wire_zone(), ZoneId(zone));
        built += 1;
    }
    assert_eq!(built, 2);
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
    // vacuum guards (the level export of build 2026-12-17): the 403 placed NPC_C of 30 levels, and
    // those of the served levels (Lunaskar's renewed level lost Nugbu 81024, Dorion gained Ayaz Ata
    // 62019; docs/tools/level-data-17.0.0.md section 2)
    assert_eq!((placed.len(), placed.values().sum::<i32>()), (30, 403));
    for (level, count) in [
        ("/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew", 40),
        ("/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew", 37),
        ("/Game/Maps/REMAKE/HaddarHagard/L_HaddarLighlandsNew", 8),
        ("/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew", 8),
        ("/Game/Maps/DeathValley/L_IsleOfConquest_Revize", 8),
        ("/Game/Maps/Dorion/L_Dorion", 48),
        ("/Game/Maps/NarunTower/L_NarunTower", 9),
    ] {
        assert_eq!(placed[level], count, "{level}");
    }
    // Every level a zone can open is in the level export, but the 2026-12-04 package of the older Lunaskar
    // remake: this build no longer has it, and content 0171 keeps its row as a candidate nothing loads, for
    // the older build (K248). These five place no NPC.
    let zone_levels: Vec<String> =
        sqlx::query_scalar("SELECT DISTINCT level_path FROM content.zone_map ORDER BY level_path")
            .fetch_all(db.pool())
            .await
            .unwrap();
    let missing: Vec<_> = zone_levels.iter().filter(|l| !levels.contains(l)).collect();
    assert_eq!(missing, [OLDER_LUNASKAR_REMAKE], "no placement data");
    let without_npc: BTreeSet<_> = zone_levels
        .iter()
        .filter(|l| levels.contains(l) && !placed.contains_key(l.as_str()))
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
