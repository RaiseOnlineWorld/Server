//! The spawn manager on the real snapshot of build 2026-12-04 (Phase 3 Task 18): the template clone
//! (K130) holds the import of the NPC, AI, magic, class and region tables and the seed of the spawn
//! tables (`ro-import level-spawner`), as `ro-content::phase3_npc_magic_real` builds it, over every
//! content migration, the approved `npc_stat` rows of the Phase 3 monsters included (Task 35, K161,
//! content 0035). The tests count what the served levels schedule (spawn points, bodies, templates)
//! and recompute Mountain Harpie's fitted defence with the ported damage bodies (protocol §8.3 as
//! amended by K161). The expected numbers are computed by SQL over the seeded rows, independently of
//! the loader and the manager. `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "npc_spawn_real/channels.rs"]
mod channels;
#[path = "common/mod.rs"]
mod common;
#[path = "npc_spawn_real/ground.rs"]
mod ground;
#[path = "npc_spawn_real/profession_foods.rs"]
mod profession_foods;
#[path = "npc_spawn_real/shop_items.rs"]
mod shop_items;
#[path = "npc_spawn_real/skill_quests.rs"]
mod skill_quests;
#[path = "npc_spawn_real/unassigned_skills.rs"]
mod unassigned_skills;
#[path = "ai/world.rs"]
mod world;

use std::collections::BTreeSet;
use std::fs;
use std::num::NonZeroU32;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use rand::SeedableRng;
use rand::rngs::StdRng;
use ro_content::{Content, DamageReaction, MagicId, load_content};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_game::ai::{AiSettings, Limits};
use ro_game::combat::stats::{CombatFields, WornItem};
use ro_game::combat::{CombatSettings, HitBand, get_damage};
use ro_game::effect::Effect;
use ro_game::instance::ActorIdRange;
use ro_game::magic::type1::{hit, skill_rows};
use ro_game::npc::{NpcConfig, SpawnManager};
use ro_game::random_stream::UnitStreams;
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_protocol::enums::UnitType;
use ro_util::{ClientBuild, ItemId, NpcId, ZoneId};

/// The (min, max) landed damage of a hit.
type DamageRange = (i32, i32);

const BUILD: &str = "2026-12-23";
const DORION_ZONE: ZoneId = ZoneId(7000);
/// The other zones Phase 2 serves (K113 Q6).
const LUNASKAR_ZONE: ZoneId = ZoneId(2000);
const PROTEAN_ZONE: ZoneId = ZoneId(1000);
const DEATH_VALLEY_ZONE: ZoneId = ZoneId(6000);
/// The zones Phase 5 opened (K219).
const HADDAR_ZONE: ZoneId = ZoneId(3000);
const HAGARD_ZONE: ZoneId = ZoneId(4000);
const NARUN_TOWER_ZONE: ZoneId = ZoneId(19000);

/// The tables the content loader reads for the NPCs, as `ro-content::phase3_npc_magic_real`.
const MAPPINGS: [&str; 31] = [
    "premium_type",
    "premium_exp",
    "npc_template",
    "npc_template_variant",
    "npc_ai_setting",
    "npc_ai_behavior",
    "npc_ai_trigger",
    "npc_agree_mode",
    "npc_agree_spawn",
    "magic",
    "magic_type_1",
    "magic_type_2",
    "magic_type_3",
    "magic_type_4",
    "magic_type_5",
    "magic_type_6",
    "magic_type_7",
    "magic_type_8",
    "magic_type_9",
    "magic_type_18",
    "magic_trigger",
    "skill_tree_page",
    "skill_tree_page_skill",
    "class_reduce",
    "bonus_max_limit",
    "map_region",
    "map_region_point",
    "map_region_skill_rule",
    "item_base",
    // The skill quests, for the cast gate of the quest skills (`skill_quests.rs`, Phase 5 Task 16).
    "skill_quest",
    "skill_quest_cost_item",
];

/// Imported for the spawn seed only.
const SEED_MAPPINGS: [&str; 2] = ["item", "event_calendar"];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

/// The import of [`MAPPINGS`] and the spawn seed as a template clone (K130).
async fn imported() -> TestDb {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS.iter().chain(SEED_MAPPINGS.iter()) {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build(),
        mapping_dir: mapping_dir.path().to_owned(),
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    };
    let spawner = SpawnerOptions {
        builds_dir: repository_root().join("data/builds"),
        build: build(),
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

/// The default level of `zone` (`content.zone_map`).
fn default_level(content: &Content, zone: ZoneId) -> String {
    content
        .zones
        .default_level(zone)
        .unwrap_or_else(|| panic!("zone {zone:?} has a default level"))
        .level_path
        .clone()
}

/// The levels the nation zones loaded with client build 2026-12-04, the build this binary imports.
/// Content 0171 (the switch to client 17.0.0, K248) made the renewed levels of build 2026-12-17 the
/// defaults of these zones; the older levels stay candidates of their zones, so the spawn seed still
/// attaches their level groups and their data is checked here. Two renewed levels are not in this
/// snapshot at all (`REMAKE/LunaskarKingdom/L_LunaskarKingdomNew`,
/// `REMAKE/HaddarHagard/L_HaddarLighlandsNew`).
const LEVELS_OF_THE_BUILD: [(ZoneId, &str); 4] = [
    (PROTEAN_ZONE, "/Game/Maps/ProteanKingdom/L_ProteanKingdom"),
    (
        LUNASKAR_ZONE,
        "/Game/Maps/LunaskarKingdom/L_LunaskarKingdom",
    ),
    (HADDAR_ZONE, "/Game/Maps/HaddarLighlands/L_HaddarLighlands"),
    (HAGARD_ZONE, "/Game/Maps/HagardCastle/L_HagardCastle"),
];

/// The level `zone` loaded with client build 2026-12-04: for a nation zone its older level of
/// [`LEVELS_OF_THE_BUILD`], which must still be one of the zone's levels, otherwise its default.
fn served_level(content: &Content, zone: ZoneId) -> String {
    let Some((_, level)) = LEVELS_OF_THE_BUILD.iter().find(|(z, _)| *z == zone) else {
        return default_level(content, zone);
    };
    let bound = content.zones.levels(zone).any(|l| l.level_path == *level);
    assert!(bound, "zone {zone:?} still has its level {level}");
    assert_ne!(
        default_level(content, zone),
        *level,
        "content 0171 moved the default of {zone:?}"
    );
    (*level).to_owned()
}

/// Dorion's default level.
fn dorion_level(content: &Content) -> String {
    default_level(content, DORION_ZONE)
}

/// A manager of Dorion channel 1, populated from `content` at `now`.
fn populate(content: &Content, now: Instant) -> SpawnManager {
    populate_zone(content, DORION_ZONE, now)
}

/// A manager of channel 1 of `zone` in the level it loaded with the imported build ([`served_level`]), populated
/// from `content` at `now`.
fn populate_zone(content: &Content, zone: ZoneId, now: Instant) -> SpawnManager {
    let level = served_level(content, zone);
    let mut manager = SpawnManager::new(
        1,
        false,
        ActorIdRange {
            first: 304,
            last: 1_000_000,
        },
        NpcConfig {
            max_per_instance: NonZeroU32::new(2000).unwrap(),
        },
    );
    let at_once = manager.populate(zone, &level, content, &mut StdRng::seed_from_u64(18), now);
    assert!(at_once.is_empty(), "{level} has no dungeon boss");
    manager
}

/// What the seeded rows say a level schedules (SQL, independent of the loader and the manager).
struct Expected {
    /// Bodies of the field slots.
    field_bodies: i64,
    /// Bodies of the boss points with map npc or dungeon.
    boss_bodies: i64,
    /// Distinct monsters of the scheduled entries.
    templates: i64,
    /// The monsters of the level's boss points.
    bosses: Vec<i32>,
}

/// The bodies of the timed entries of the enabled field slots and boss points (a boss with map npc
/// or dungeon) of the level's enabled level groups, and their distinct monsters.
async fn expected(db: &TestDb, level: &str) -> Expected {
    let row: (i64, i64, i64) = sqlx::query_as(
        "SELECT \
           coalesce(sum(e.count) FILTER (WHERE p.spawner_class = 'BP_SpawnerSlot_C'), 0)::bigint, \
           coalesce(sum(e.count) FILTER (WHERE p.spawner_class = 'bossSpawner_C' \
             AND (p.is_map_npc OR p.is_dungeon)), 0)::bigint, \
           count(DISTINCT e.npc_id) FILTER (WHERE p.spawner_class = 'BP_SpawnerSlot_C' \
             OR p.is_map_npc OR p.is_dungeon)::bigint \
         FROM content.spawn_point_entry e \
         JOIN content.spawn_point p USING (level_path, slot_object_name) \
         JOIN content.spawn_group g ON g.spawn_group_code = p.spawn_group_code \
         WHERE p.level_path = $1 AND p.is_enabled AND g.is_enabled \
           AND p.spawner_class IN ('BP_SpawnerSlot_C', 'bossSpawner_C') \
           AND EXISTS (SELECT 1 FROM content.zone_spawn_group z \
                       WHERE z.spawn_group_code = g.spawn_group_code) \
           AND e.respawn_time_seconds IS NOT NULL \
           AND e.maximum_respawn_time_seconds IS NOT NULL \
           AND e.disappear_time_seconds IS NOT NULL",
    )
    .bind(level)
    .fetch_one(db.pool())
    .await
    .unwrap();
    let bosses: Vec<i32> = sqlx::query_scalar(
        "SELECT DISTINCT e.npc_id FROM content.spawn_point_entry e \
         JOIN content.spawn_point p USING (level_path, slot_object_name) \
         WHERE p.level_path = $1 AND p.spawner_class = 'bossSpawner_C' ORDER BY 1",
    )
    .bind(level)
    .fetch_all(db.pool())
    .await
    .unwrap();
    Expected {
        field_bodies: row.0,
        boss_bodies: row.1,
        templates: row.2,
        bosses,
    }
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own, so the template is built before the other tests start.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let db = imported().await;
    let c = load_content(db.pool()).await.unwrap();
    assert_eq!(c.build.as_str(), BUILD);
    // Task 38c: the eight skills only a fired trigger casts; none holds a trigger itself.
    let executed: Vec<i32> = c.magic_triggers.executed().map(|magic| magic.0).collect();
    assert_eq!(
        executed,
        [
            30_156_903, 30_158_986, 30_159_198, 30_161_089, 30_322_567, 30_324_266, 30_324_990,
            30_326_369,
        ]
    );
    assert!(executed.iter().all(|magic| {
        let base = ro_content::MagicTriggerId(*magic);
        c.magic_triggers.get(base).is_none()
    }));
}

/// The monster AI's reading of the real profiles (Task 21; no combat values are needed): the seeded
/// AI keys (content 0026, K146) load, no profile of the build falls back to `AiLeashCm` (the 73 rows
/// without an AttackMelee give-up all have their own slot distance, the controller's ruling on the
/// Task 14 re-review), and the data facts the think pass handles: the three rows whose aggro
/// exceeds their give-up, and Cunning Harpie without an AttackMelee give-up.
#[tokio::test]
async fn real_ai_profiles_need_no_fallback_leash() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let settings = AiSettings::from_mechanics(&content.mechanics);
    assert_eq!(settings.scan_interval, Duration::from_millis(300));
    assert_eq!(settings.leash_fallback_cm, 8000.0);
    assert_eq!(settings.activity_margin_cm, 4800.0);
    assert_eq!(
        (
            settings.arms.harder_hit,
            settings.arms.farther_striker,
            settings.arms.lower_defence
        ),
        (50, 80, 95)
    );
    let mut profiles = 0;
    let mut without_melee_give_up = 0;
    let mut without_slot_distance = 0;
    for profile in content.ai.iter() {
        profiles += 1;
        without_slot_distance += usize::from(profile.leash_cm.is_none());
        let limits = Limits::of(profile, &settings);
        if profile.give_up.is_none() {
            without_melee_give_up += 1;
            assert!(profile.leash_cm.is_some(), "{}", profile.row_name);
        }
        assert_eq!(
            limits.leash_cm,
            profile.leash_cm.map(|cm| cm as f32),
            "{}: the fallback leash is never used",
            profile.row_name
        );
        assert!(limits.activity_radius_cm >= settings.activity_margin_cm);
    }
    // Build 2026-12-23 (P9-460): the Hexcaller 70037 is the 1105th row; it has a give-up and a slot distance.
    assert_eq!(profiles, 1105);
    assert_eq!(without_melee_give_up, 73);
    // Every profile of the build has its own slot distance, so `AiLeashCm` (a fallback for a
    // profile with neither a reachable give-up nor a slot distance) is never needed here, and the
    // leash of every profile is its own `idle_maximum_slot_distance` (asserted above).
    assert_eq!(without_slot_distance, 0);
    for id in [11020, 11023, 11027] {
        let profile = content.ai.get(NpcId(id)).unwrap();
        assert!(profile.aggro_exceeds_give_up(), "{id}");
        let limits = Limits::of(profile, &settings);
        assert_eq!(limits.melee_give_up_cm, Some(5000.0), "{id}");
        assert_eq!(
            profile.aggro.as_ref().map(|a| a.distance_cm),
            Some(10_000.0)
        );
        assert_eq!(limits.activity_radius_cm, 10_000.0 + 4800.0, "{id}");
    }
    let harpie = Limits::of(content.ai.get(NpcId(11026)).unwrap(), &settings);
    assert_eq!(
        (
            harpie.melee_give_up_cm,
            harpie.ranged_switch_cm,
            harpie.leash_cm
        ),
        (None, None, Some(11_000.0))
    );
}

#[tokio::test]
async fn dorion_schedules_its_points_bodies_and_templates() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let level = dorion_level(&content);
    // Vacuum guard: Dorion's 325 spawners (323 field slots, Ent and Wraith; event-spawn-model.md
    // Case 1) are loaded, the 30 New Year slots `Manki111_*` of build 2026-12-23 (group `L_Dorion/christmas`,
    // content 0542: only its event brings them, so nothing below schedules them), and the two points of its event
    // NPCs (content 0240, switched off).
    assert_eq!(content.spawns.for_level(&level).len(), 325 + 30 + 2);
    // Every Dorion monster has its approved, combat-ready row (content 0035, K161).
    let start = Instant::now();
    let Expected {
        field_bodies,
        boss_bodies,
        templates,
        bosses: boss_templates,
    } = expected(&db, &level).await;
    assert_eq!(boss_templates, [20116, 20117], "Ent and Wraith");
    // Every Dorion field slot spawns one body (the level export: 323 entries, count 1 each).
    assert_eq!(field_bodies, 323);
    assert_eq!(boss_bodies, 2);

    let manager = populate(&content, start);
    assert_eq!(
        i64::try_from(manager.pending()).unwrap(),
        field_bodies + boss_bodies
    );
    // The field slots are due 15 s after the start, all of them, the bosses not yet.
    let first = manager.due(start + Duration::from_secs(15));
    assert_eq!(i64::try_from(first.len()).unwrap(), field_bodies);
    let mut points = BTreeSet::new();
    let mut monsters = BTreeSet::new();
    for effect in &first {
        let Effect::SpawnNpc { point, npc, .. } = effect else {
            panic!("{effect:?}");
        };
        points.insert(point.slot_object_name.clone());
        monsters.insert(*npc);
    }
    assert_eq!(points.len(), 323, "every field slot of Dorion spawns");
    assert!(
        manager
            .due(start + Duration::from_secs(15) - Duration::from_millis(1))
            .is_empty()
    );
    // The bosses wait their corpse time (at most 60 s, the largest DisappearTime of the data) and
    // their delay: Ent and Wraith, 18000 to 21600 s (level values, guessed).
    let all = manager.due(start + Duration::from_secs(21_660));
    let bosses: BTreeSet<NpcId> = all
        .iter()
        .filter_map(|e| match e {
            Effect::SpawnNpc { npc, .. } if !monsters.contains(npc) => Some(*npc),
            _ => None,
        })
        .collect();
    assert_eq!(bosses, BTreeSet::from([NpcId(20116), NpcId(20117)]));
    assert!(
        manager
            .due(start + Duration::from_secs(18_000) - Duration::from_millis(1))
            .len()
            == first.len(),
        "no boss before its RegTime"
    );
    assert_eq!(all.len(), first.len() + 2);
    // The distinct templates of the schedule are the level's (Task 14 report: 28 monsters).
    monsters.extend(bosses);
    assert_eq!(i64::try_from(monsters.len()).unwrap(), templates);
    assert_eq!(monsters.len(), 28);
}

/// With the rows of content 0035 … 0037 and 0111 and nothing else, the level every served zone loaded
/// with client build 2026-12-04 ([`served_level`]) schedules every timed field slot and boss point of
/// its level group, and every monster of those entries has a combat-ready row with an attack delay (Task 35, K161, K162; Phase 5 Tasks 5 and 6, K219).
#[tokio::test]
async fn served_zones_schedule_their_monsters() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let start = Instant::now();
    for (zone, points, bodies, monsters) in [
        // with the 30 New Year slots of build 2026-12-23 (no zone group: not scheduled) and the two switched-off
        // points of the event NPCs (content 0240)
        (DORION_ZONE, 325 + 30 + 2, 325, 28),
        (LUNASKAR_ZONE, 192, 769, 70),
        (PROTEAN_ZONE, 192, 762, 71),
        // 92 field slots and 15 boss points of 157 spawners: towers, portals, monuments and events wait
        // for Phase 7 (K219 (1), content 0111); export v9 adds the Sevenfold monument, a placed pawn (K390 (3))
        (DEATH_VALLEY_ZONE, 164 + 1, 415, 38),
        // 133 field slots and the two portals of Phase 7 (content 0110, 0111)
        (HADDAR_ZONE, 135, 432, 40),
        (HAGARD_ZONE, 135, 432, 40),
        // all twenty floors at once (content 0280)
        (NARUN_TOWER_ZONE, 61, 251, 18),
    ] {
        let level = served_level(&content, zone);
        // Vacuum guard: the level's spawners and the level export's bodies (approval table §1).
        assert_eq!(content.spawns.for_level(&level).len(), points, "{level}");
        let Expected {
            field_bodies,
            boss_bodies,
            templates,
            ..
        } = expected(&db, &level).await;
        assert_eq!(field_bodies + boss_bodies, bodies, "{level}");
        assert_eq!(templates, monsters, "{level}");
        // The placed pawns of the world events spawn too (K390 (3)), and the monuments and portals (K415 (10): Death
        // Valley's four, content 1032; Haddar's and Hagard's portals have no row), when their NPC can fight.
        let pawns: i64 = content
            .spawns
            .for_level(&level)
            .iter()
            .filter(|p| p.class.is_event_pawn() || p.class.stands_with_its_level())
            .flat_map(|p| p.entries.iter())
            .filter(|e| content.npc_stats.is_combat_ready(e.npc))
            .map(|e| i64::from(e.count))
            .sum();
        let manager = populate_zone(&content, zone, start);
        assert_eq!(
            i64::try_from(manager.pending()).unwrap(),
            field_bodies + boss_bodies + pawns,
            "{level}"
        );
        let entries: Vec<i32> = sqlx::query_scalar(
            "SELECT DISTINCT e.npc_id FROM content.spawn_point_entry e \
             JOIN content.spawn_point p USING (level_path, slot_object_name) \
             JOIN content.zone_spawn_group z USING (spawn_group_code) \
             WHERE p.level_path = $1 AND p.spawner_class IN ('BP_SpawnerSlot_C', 'bossSpawner_C')",
        )
        .bind(&level)
        .fetch_all(db.pool())
        .await
        .unwrap();
        assert_eq!(i64::try_from(entries.len()).unwrap(), monsters, "{level}");
        for npc in entries {
            assert!(
                content.npc_stats.is_combat_ready(NpcId(npc)),
                "{level}: {npc}"
            );
            // K162 (content 0036): every scheduled monster swings; the AI reads the attack delay as
            // milliseconds and needs at least 1 (the cadence: `ro-game::ai`, module `cadence`).
            let delay = content
                .npc_stats
                .get(NpcId(npc))
                .and_then(|s| s.attack_delay)
                .map(|d| d.value.0);
            assert!(
                delay.is_some_and(|ms| ms >= 1.0),
                "{level}: {npc} {delay:?}"
            );
        }
    }
}

/// The training dummies never attack (K161, review m-2): their client AI row gives no aggro and
/// answers damage with `SleepNpc` (`DamageReaction::None`), so they never take a target, whatever
/// their stat row's attack delay (1240 ms, K162); `ro-game::ai` shows the struck dummy never swings.
#[tokio::test]
async fn training_dummies_never_take_a_target() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    for id in [505_050, 505_051, 505_052] {
        let profile = content.ai.get(NpcId(id)).unwrap();
        assert_eq!(profile.aggro, None, "{id}");
        assert_eq!(profile.on_damage, DamageReaction::None, "{id}");
        let stat = content.npc_stats.get(NpcId(id)).unwrap();
        assert_eq!(stat.damage.map(|d| d.value), Some(4), "{id}");
    }
}

/// K267 (after K161 and K224): Θ of Mountain Harpie (M1) under the ported `GetDamage` (`fad` §2, `fsd`
/// §4, §6.2) and the stripped apply of the type-1 row (`magic::type1`, the flat `AddDamage` 50 of
/// `Superior Impact`) is the set of (defence, poison resistance) pairs for which every recorded hit
/// group on it lies inside our range: the level-82 priest with `Earthshaker (+7)`; R hits 499 … 508 at
/// attack 1332 (lethal 63) and the five `Superior Impact` groups of official-session-mining §3 (attack
/// 1332: 1432 … 1498, n 26, lethal 665; 1451: 1545 … 1596, n 12; 2176: 2220 … 2342, n 72; with `Torture`,
/// 70 percent of the defence: 1451: 1857 … 1931, n 7; 2176: 2691 … 2827, n 24), 144 hits. The approved
/// row holds its middle: the middle defence, then the middle resistance at that defence (both the lower
/// one of an even count). The scanned box contains Θ: the analytic scan of K267 (defences 0 … 1499,
/// resistances −249 … 1499) found its 49 pairs at defences 375 … 379. The [minimum, maximum] of each pair
/// is taken from 2500 (R) and 6000 (each `Superior Impact` group) seeded draws rather than computed; the
/// seeds are fixed, so the result is deterministic.
#[tokio::test]
async fn the_middle_of_m1_theta_is_the_stored_row() {
    let db = imported().await;
    let content = load_content(db.pool()).await.unwrap();
    let m1 = content.npc_stats.get(NpcId(70_002)).unwrap();
    let settings = CombatSettings::from_mechanics(&content.mechanics);
    let superior_impact = content.magic.get(MagicId(30_156_912)).unwrap();
    let si = skill_rows(superior_impact, &content.magic);
    let earthshaker = WornItem::of(content.items.get(ItemId(146_110_047)).unwrap(), 10_534);
    assert_eq!((earthshaker.row.kind, earthshaker.row.bonus[4]), (42, 70));
    let mut priest = CombatFields {
        unit_type: UnitType::UnitPlayer,
        class_id: 112,
        level: 82,
        hp: 4154,
        max_hp: 4154,
        mana: 3336,
        max_mana: 3336,
        total_hit: 1332,
        total_ac: 341,
        hit_rate: 52.3,
        evasion_rate: 52.3,
        ..CombatFields::default()
    };
    priest.equipment.right = earthshaker;
    let landed = |results: Vec<(i32, Option<HitBand>)>| {
        let hits: Vec<i32> = results
            .into_iter()
            .filter(|(_, band)| band.is_some_and(HitBand::lands))
            .map(|(d, _)| d)
            .collect();
        assert!(
            hits.len() > 1000,
            "vacuum guard: {} landed hits",
            hits.len()
        );
        (*hits.iter().min().unwrap(), *hits.iter().max().unwrap())
    };
    // The recorded Superior Impact groups: attack, percent of the defence left by Torture, least and
    // largest hit (official-session-mining §3).
    const SUPERIOR_IMPACT: [(i32, i32, i32, i32); 5] = [
        (1332, 100, 1432, 1498),
        (1451, 100, 1545, 1596),
        (2176, 100, 2220, 2342),
        (1451, 70, 1857, 1931),
        (2176, 70, 2691, 2827),
    ];
    let mut theta: Vec<(i32, i32)> = Vec::new();
    // The (min, max) landed damage of the basic hit and of Superior Impact at attack 1332 at the stored
    // row, named by the assert below when the fit does not hold.
    let stored = (
        m1.defense.unwrap().value,
        m1.resistances.poison.unwrap().value,
    );
    let mut at_stored_row: (Option<DamageRange>, Option<DamageRange>) = (None, None);
    for defence in 370..=385 {
        for resistance in 115..=180 {
            let mut target = CombatFields::monster(m1, 16_480, 16_480, 5492, 5492);
            target.total_ac = defence;
            target.resistances[5] = resistance;
            priest.total_hit = 1332;
            let r = landed(
                (0..2500)
                    .map(|seed| {
                        let mut streams = UnitStreams::seeded(seed);
                        let out = get_damage(
                            &priest,
                            &target,
                            None,
                            &mut streams,
                            &settings,
                            Instant::now(),
                        )
                        .unwrap();
                        (out.damage, out.band)
                    })
                    .collect(),
            );
            if (defence, resistance) == stored {
                at_stored_row.0 = Some(r);
            }
            if !(r.0 <= 499 && r.1 >= 508 && r.1 >= 63) {
                continue;
            }
            let mut fits = true;
            for (attack, percent, least, largest) in SUPERIOR_IMPACT {
                priest.total_hit = attack;
                target.ac_percent = percent;
                let s = landed(
                    (0..6000)
                        .map(|seed| {
                            let mut streams = UnitStreams::seeded(seed);
                            let out = hit(
                                &priest,
                                &target,
                                &si,
                                &mut streams,
                                &settings,
                                Instant::now(),
                            )
                            .unwrap();
                            (out.damage, out.band)
                        })
                        .collect(),
                );
                if (defence, resistance) == stored && attack == 1332 && percent == 100 {
                    at_stored_row.1 = Some(s);
                }
                if !(s.0 <= least && s.1 >= largest && s.1 >= 665) {
                    fits = false;
                    break;
                }
            }
            if fits {
                theta.push((defence, resistance));
            }
        }
    }
    // 49 pairs over 5 defences (K267, the analytic scan agrees).
    let defence_range = (
        theta.iter().map(|p| p.0).min(),
        theta.iter().map(|p| p.0).max(),
    );
    assert_eq!(
        theta.len(),
        49,
        "defences {defence_range:?}; at {stored:?} basic hit {:?}, Superior Impact at 1332 {:?}",
        at_stored_row.0,
        at_stored_row.1
    );
    let defences: BTreeSet<i32> = theta.iter().map(|p| p.0).collect();
    assert_eq!(defences, (375..=379).collect());
    let defences: Vec<i32> = defences.into_iter().collect();
    let middle = defences[(defences.len() - 1) / 2];
    let resistances: Vec<i32> = theta
        .iter()
        .filter(|p| p.0 == middle)
        .map(|p| p.1)
        .collect();
    assert_eq!(resistances, (143..=152).collect::<Vec<_>>());
    let resistance = resistances[(resistances.len() - 1) / 2];
    assert_eq!((middle, resistance), (377, 147));
    assert_eq!(stored, (middle, resistance));
}
