//! NPC content, spawns, AI profiles and magic of the real snapshot of build 2026-12-04 (Phase 3
//! Task 14): the template clone (K130) holds the import of the NPC, AI, magic, class and region
//! tables and the seed of the spawn tables (`ro-import level-spawner`). The counts are compared with
//! the table documents and the study (`docs/phase-3/hdko-npc-ai.md` §1.3, §2); a difference fails the
//! test and is reported, never papered over. `RO_TEST_DB_URL` is mandatory (heavy category, never
//! skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

use glam::Vec3;
use ro_content::{
    ActorShape, CharacterClass, Content, DamageReaction, EffectSlot, EnumBehaviorType,
    EnumIdleType, MagicEffect, MagicId, MagicTriggerId, SkillRuleList, SpawnReportLine,
    SpawnerClass, load_content,
};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_util::{ClientBuild, NpcId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-23";
const DORION: &str = "/Game/Maps/Dorion/L_Dorion";
const LUNASKAR: &str = "/Game/Maps/LunaskarKingdom/L_LunaskarKingdom";
// Under REMAKE since build 2026-12-17 (the level export of 2026-12-23 holds it there).
const LUNASKAR_NEW: &str = "/Game/Maps/REMAKE/LunaskarKingdom/L_LunaskarKingdomNew";
const DEATH_VALLEY: &str = "/Game/Maps/DeathValley/L_IsleOfConquest_Revize";
const CASTLE_DEFENCE_WAR: &str = "/Game/Maps/CastleDefenceWar/L_CastleDefenceWar";

/// The tables the Task 14 loaders read, plus `item` and `event_calendar` for the spawn seed.
const MAPPINGS: [&str; 32] = [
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
    // The actor of a placed skill (SK-1).
    "skill_actor",
    "magic_trigger",
    // The skill pools of the item triggers (Phase 7 Task 38).
    "trigger_skill_pool",
    "trigger_skill_pool_skill",
    "skill_tree_page",
    "skill_tree_page_skill",
    "class_reduce",
    "bonus_max_limit",
    "map_region",
    "map_region_point",
    "map_region_skill_rule",
    "item_base",
];

/// Imported for the spawn seed only.
const SEED_MAPPINGS: [&str; 2] = ["item", "event_calendar"];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

/// The import of [`MAPPINGS`] and the spawn seed as a template clone (K130), then the content. The
/// database lives as long as the test.
async fn content() -> (TestDb, Content) {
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
    // The template holds the import and the seed: its key is the import's plus the seed step.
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
    let content = load_content(db.pool()).await.unwrap();
    (db, content)
}

/// K130: this binary's import as a clone of its snapshot template. The CI runs this test first, on
/// its own, so the template is built before the other tests start.
#[tokio::test]
async fn the_snapshot_template_is_built() {
    let (_db, c) = content().await;
    assert_eq!(c.build.as_str(), BUILD);
}

#[tokio::test]
async fn dorion_and_lunaskar_spawn_points_load_with_entries() {
    let (_db, c) = content().await;
    // Vacuum guard: the seed counts of `level_spawner` (spawn_point.md, spawn_point_entry.md,
    // spawn_point_location.md rows) and the two event NPCs (content 0240). Build 2026-12-23 (P9-460): the level
    // export holds 2669 spawners (175 more than build 2026-12-04: the 30 New Year slots `Manki111_*` of Dorion, 14
    // more field slots of the remade Lunaskar, now under `REMAKE/`, the remade Haddar's 131 field slots and 2
    // portals, 2 fewer field slots of the remade Hagard), 3636 entries and 2390 locations. Export v9 (K390 (3))
    // adds six placed pawns with one entry each: the castle war's crystal and four doors, the Sevenfold monument;
    // export v10 the five Five Clan crystals of Titan's Arena.
    let counts = c.counts();
    assert_eq!(
        (
            counts.spawn_points,
            counts.spawn_entries,
            counts.spawn_locations
        ),
        (2669 + 6 + 5 + 2, 3636 + 6 + 5 + 2, 2390)
    );
    let class_count = |level: &str, class: SpawnerClass| {
        c.spawns
            .for_level(level)
            .iter()
            .filter(|p| p.class == class)
            .count()
    };
    // event-spawn-model.md Case 1: Dorion has 325 spawners (323 field slots and Ent and Wraith), and the two
    // server points of its event NPCs (content 0240, switched off). Build 2026-12-23 adds the 30 New Year slots
    // `Manki111_*` (15 Snowmen 62002, 15 Chestmunch 62006, one Manki 52009 beside them), which the seed puts into the
    // group `L_Dorion/christmas` (content 0542): 353 field slots. The remade Lunaskar holds 190 field slots (176 in
    // build 2026-12-04).
    for (level, slots, bosses, server) in [
        (DORION, 353, 2, 2),
        (LUNASKAR, 190, 2, 0),
        (LUNASKAR_NEW, 190, 2, 0),
    ] {
        assert_eq!(
            class_count(level, SpawnerClass::FieldSlot),
            slots,
            "{level}"
        );
        assert_eq!(class_count(level, SpawnerClass::Boss), bosses, "{level}");
        assert_eq!(
            c.spawns.for_level(level).len(),
            slots + bosses + server,
            "{level}"
        );
        // Every field slot has the name the quests use (Phase 5 Task 18); a boss is none of them.
        assert_eq!(c.spawns.named_slots(level).len(), slots, "{level}");
        // The New Year's group (content 0542) is no level group: only its event brings it.
        assert!(
            c.spawns
                .for_level(level)
                .iter()
                .filter(|p| p.group.code != "L_Dorion/christmas")
                .all(|p| p.group.is_level_group && p.group.is_enabled),
            "{level}: every point stands in an enabled level group"
        );
    }
    // Sample row (spawn_point.md §6): Azurak, radius 200, 52021 × 1, 20 s, corpse 60 s.
    let azurak = c
        .spawns
        .for_level(DORION)
        .iter()
        .find(|p| p.id.slot_object_name == "Azurak")
        .unwrap();
    assert_eq!(
        azurak.placement.location_cm,
        Vec3::new(-203_618.72, -42_829.4, -1_305.841_7)
    );
    assert_eq!(azurak.radius_cm, 200.0);
    assert!(azurak.is_enabled && azurak.is_map_npc);
    assert_eq!(azurak.entries.len(), 1);
    let entry = azurak.entries[0];
    assert_eq!((entry.npc, entry.count), (NpcId(52021), 1));
    assert_eq!(entry.delay_bounds_ms(), (20_000, 20_000));
    assert_eq!(entry.corpse_ms, 60_000);
    // The bosses of Dorion and Lunaskar with their random locations.
    for (level, boss, npc, locations) in [
        (DORION, "Ent", 20116, 12),
        (DORION, "Wraith", 20117, 12),
        (LUNASKAR, "UndeadChampion", 20114, 18),
        (LUNASKAR, "UndeadSkeleton", 20115, 18),
    ] {
        let point = c
            .spawns
            .for_level(level)
            .iter()
            .find(|p| p.id.slot_object_name == boss)
            .unwrap_or_else(|| panic!("{level} {boss}"));
        assert_eq!(point.class, SpawnerClass::Boss);
        assert_eq!(point.entries[0].npc, NpcId(npc), "{boss}");
        assert_eq!(point.locations.len(), locations, "{boss}");
        assert!(!point.is_dungeon);
    }
}

/// K318, K241 (4), K244 (2): `Dash` of the beginner Rogue of both nations (30154405 of page 1020, 30311877 of
/// page 2020) names a type-4 row the build does not hold; it takes the row of its later copies of the same
/// text, "Increases the target's running speed 50% for 10 minutes" (30159581 of page 1070, 30324861 of page
/// 2070: `BuffType` 6, `Duration` 600, `Speed` 150), through `content.magic_effect_row_copy`, `guessed`.
// covers-skill: missing-row-type-4 buff-6
#[tokio::test]
async fn the_beginner_dash_takes_the_row_of_its_later_copies() {
    let (_db, c) = content().await;
    for (id, twin) in [(30_154_405, 30_159_581), (30_311_877, 30_324_861)] {
        let twin_row = c.magic.type4_row_of(MagicId(twin)).unwrap();
        assert_eq!(
            (
                twin_row.buff_type,
                twin_row.duration_seconds,
                twin_row.movement_speed_percent
            ),
            (6, 600, 150),
            "{twin}: vacuum guard"
        );
        let row = c
            .magic
            .type4_row_of(MagicId(id))
            .unwrap_or_else(|| panic!("{id}: the copied row"));
        assert_eq!(
            (
                row.buff_type,
                row.duration_seconds,
                row.movement_speed_percent
            ),
            (6, 600, 150),
            "{id}"
        );
        let dash = c.magic.get(MagicId(id)).unwrap();
        assert!(
            matches!(&dash.first, Some(MagicEffect::Buff(r)) if r.magic_id.0 == id),
            "{id}: its first effect"
        );
    }
}

#[tokio::test]
async fn every_magic_type_loads() {
    let (_db, c) = content().await;
    // magic.md: 1891 skills; 4.3: the rows per type and the skills without their row. Build 2026-12-23 (P9-460)
    // adds the three `Provoke` rows 30318808 to 30318810 (MAGIC 1894 rows; type 18 with their MAGIC_TYPE18 rows).
    assert_eq!(c.counts().magic, 1894);
    // 740 rows of the build and 17 copies (`content.magic_effect_row_copy`; 2 of content/0180, SK-1; 2 of
    // content/0186, K318).
    assert_eq!(c.magic.type4_row_count(), 757);
    let mut first: BTreeMap<u8, usize> = BTreeMap::new();
    let mut second: BTreeMap<u8, usize> = BTreeMap::new();
    for def in c.magic.defs() {
        if let Some(e) = &def.first {
            *first.entry(e.type_number()).or_default() += 1;
        }
        if let Some(e) = &def.second {
            *second.entry(e.type_number()).or_default() += 1;
        }
    }
    // Named by `first_effect_type` minus the skills without their row (magic.md 4.3).
    assert_eq!(
        first,
        BTreeMap::from([
            (1, 274),
            (2, 82),
            (3, 610),
            (4, 501),
            (5, 24),
            (7, 18),
            (8, 33),
            (9, 15),
            (18, 222)
        ])
    );
    assert_eq!(second, BTreeMap::from([(3, 46), (4, 105), (9, 2)]));
    let missing = c.magic.missing_effect_rows();
    let in_slot = |slot: EffectSlot| missing.iter().filter(|m| m.slot == slot).count();
    // 36 first rows (44 in the build, 8 copied) and 2 second rows (15 in the build, 13 copied) are missing,
    // plus the two skills of type 25.
    assert_eq!(in_slot(EffectSlot::First), 36);
    // `Thunderbolt` of the second job shoots with the row of the master job.
    for id in [30_160_113, 30_325_265] {
        let bolt = c.magic.get(MagicId(id)).unwrap();
        assert!(
            matches!(&bolt.first, Some(MagicEffect::Arrow(r)) if r.magic_id.0 == id),
            "{id}"
        );
    }
    assert_eq!(in_slot(EffectSlot::Second), 4);
    // K244 (1): `Thunder Shock` stuns with 5 %, though its rows hold 100.
    for id in [30_162_008, 30_319_608] {
        let thunder = c.magic.get(MagicId(id)).unwrap();
        assert_eq!(thunder.base.success_rate.0, 5, "{id}");
        assert!(matches!(&thunder.first, Some(MagicEffect::Vital(r)) if r.first_damage == -118));
        let stun = c.magic.type4_row_of(MagicId(id)).unwrap();
        assert_eq!((stun.buff_type, stun.duration_seconds), (47, 3), "{id}");
    }
    // `Superior Impact` (fsd §6.5): type 1, hit rate 100, hit 290.
    let impact = c.magic.get(MagicId(30_156_912)).unwrap();
    let Some(MagicEffect::Melee(melee)) = &impact.first else {
        panic!("{:?}", impact.first)
    };
    assert_eq!(
        (melee.attack_type, melee.hit_rate, melee.hit_percent),
        (1, 100, 290)
    );
    // `Lightning Shock` (plain 109009): type 3 only, with a 3 s stun row it does not name.
    let shock = c.magic.get(MagicId(30_161_166)).unwrap();
    assert!(matches!(shock.first, Some(MagicEffect::Vital(_))));
    assert_eq!(shock.second, None);
    let stun = c.magic.type4_row_of(MagicId(30_161_166)).unwrap();
    assert_eq!((stun.buff_type, stun.duration_seconds), (47, 3));
    assert_eq!(shock.base.cast_range, ro_content::CastRange::Metres(25.0));
    assert_eq!(shock.base.cast_time, ro_content::RawCastTime(15.0));
    // magic_trigger.md: 24 rows; class_reduce.md: rogue 50; bonus_max_limit.md: 60 rows.
    assert_eq!(c.counts().magic_triggers, 24);
    assert!(c.magic_triggers.get(MagicTriggerId(0)).is_none());
    // trigger_skill_pool.md: 13 pools, numbered 1 to 13, each of whose shares sum to 10000.
    assert_eq!(c.counts().trigger_pools, 13);
    for pool in 1..=13 {
        assert_eq!(
            c.trigger_pools.total(ro_content::TriggerPoolId(pool)),
            Some(10_000),
            "pool {pool}"
        );
    }
    assert_eq!(c.counts().class_reduce, 4);
    assert_eq!(
        c.class_reduce
            .shield_defense_rate_percent(CharacterClass::Rogue),
        Some(50)
    );
    assert_eq!(c.counts().bonus_limits, 60);
    // map_region_skill_rule.md §6: one area, four Rogue and four Mage skills blocked.
    let areas = c.skill_areas.areas_in(CASTLE_DEFENCE_WAR);
    assert_eq!(areas.len(), 1);
    assert_eq!(c.counts().skill_area_rules, 8);
    // G-P3-34: its box in the world, one centimetre to each side of the west face.
    assert!(areas[0].contains(glam::Vec3::new(-21_170.0, 17_530.0, 2120.0)));
    assert!(!areas[0].contains(glam::Vec3::new(-21_171.0, 17_530.0, 2120.0)));
    assert_eq!(
        areas[0].skills(SkillRuleList::Blocked, CharacterClass::Rogue),
        [
            MagicId(30_326_358),
            MagicId(30_325_374),
            MagicId(30_160_094),
            MagicId(30_160_694)
        ]
    );
    assert!(
        areas[0]
            .skills(SkillRuleList::Blocked, CharacterClass::Warrior)
            .is_empty()
    );
    // Phase 4 Task 28: the web shop's products (cash_shop_product.md: 373 rows, migrations content
    // 0054 and 0055). Kitty (Siamese) is 500 Rise Cash on the pets page; Craft Premium gives a premium.
    assert_eq!(c.counts().cash_shop_products, 373);
    let kitty = c.cash_shop.get(ro_content::CashShopProductId(54)).unwrap();
    assert_eq!((kitty.name.as_str(), kitty.price), ("Kitty (Siamese)", 500));
    assert_eq!(
        kitty.currency,
        ro_protocol::enums::CashShopCurrency::RiseCash
    );
    assert!(kitty.is_in(ro_protocol::enums::CashShopCategory::Pets));
    assert_eq!(kitty.first_image(), Some("a7-6-min.png"));
    assert!(!kitty.items.is_empty());
    let craft = c.cash_shop.get(ro_content::CashShopProductId(329)).unwrap();
    assert_eq!(craft.premiums.len(), 1);
    assert_eq!(craft.premiums[0].hours, 720);
    // The 370 of content 0054 and 0055 and 548 Watcher, which content/0292 (G-P8-71) puts on sale; that row is a
    // migration's, so this snapshot of 2026-12-04, which lacks the Watcher's item, counts it too.
    assert_eq!(
        c.cash_shop
            .in_list_order()
            .iter()
            .filter(|p| p.is_on_sale)
            .count(),
        371
    );
}

/// Phase 4 Task 20 I-3: which classes of the two nations have one skill tree. The warriors and rogues do;
/// the mages and priests differ in a few skills, so a nation change empties their skill bar.
#[tokio::test]
async fn the_skill_trees_of_the_two_nations_are_compared_by_content() {
    use ro_content::PlayerClass::{
        Archmage, BountyHunter, Paladin, ProteanArchmage, ProteanBountyHunter, ProteanKnight,
        ProteanPaladin, Warlord,
    };
    let (_db, c) = content().await;
    for (karus, elmorad, skills) in [
        (Warlord, ProteanKnight, Some(71)),
        (BountyHunter, ProteanBountyHunter, Some(71)),
        (Archmage, ProteanArchmage, None),
        (Paladin, ProteanPaladin, None),
    ] {
        for (from, to) in [(karus, elmorad), (elmorad, karus)] {
            let pairs = c.magic.tree_counterparts(from, to);
            assert_eq!(pairs.as_ref().map(Vec::len), skills, "{from:?} to {to:?}");
            for (old, new) in pairs.into_iter().flatten() {
                let base = |id| &c.magic.get(id).unwrap().base;
                assert_eq!((base(old).class, base(new).class), (Some(from), Some(to)));
                assert_eq!(base(old).category, base(new).category);
                assert_eq!(base(old).english_name, base(new).english_name);
            }
        }
    }
}

#[tokio::test]
async fn ai_profiles_of_the_real_snapshot_load() {
    let (_db, c) = content().await;
    let counts = c.ai.counts();
    // npcst §1.3 and §2 (computed from monster-info.jsonl, 1104 rows). Build 2026-12-23 (P9-460): 1105 rows, the new
    // Hexcaller 70037 (no aggro, attacks when hit, a Family group, switches to ranged); and the Idle configuration of
    // 77 rows (40001 to 40061, 70001 to 70036) has no within-distance trigger any more, so 735 - 77 = 658 aggro.
    assert_eq!(counts.profiles, 1105);
    assert_eq!(
        counts.aggressive, 658,
        "§2 row 1: 658 rows aggro to AttackMelee"
    );
    assert_eq!(counts.attack_on_damage, 956, "§2 row 8");
    assert_eq!(counts.flee_on_damage, 25, "§1.3, §2 row 8");
    assert_eq!(
        counts.no_reaction, 124,
        "§2 row 8: 11 to Idle, 113 without a Damage trigger"
    );
    assert_eq!(counts.family, 11, "§2 row 13");
    assert_eq!(counts.ranged_switch, 27, "§1.3");
    // Cyclops 11020, Dread Cyclops 11023, Flame Rock 11027: aggro 10000 > give-up 5000.
    assert_eq!(counts.aggro_beyond_give_up, 3);
    // 72 rows without an AttackMelee beyond-distance trigger, and Cunning Harpie 11026, whose only
    // one is an empty slot (actor tag `None`, distance 0).
    assert_eq!(counts.without_give_up, 73);
    let harpie = c.ai.get(NpcId(11026)).unwrap();
    assert_eq!(harpie.give_up, None);
    assert_eq!(harpie.aggro.as_ref().unwrap().distance_cm, 10_000.0);
    assert_eq!(harpie.ranged_give_up.unwrap().distance_cm, 4800.0);
    assert_eq!(harpie.leash_cm, Some(11_000));
    assert_eq!(counts.with_turns, 240, "npc_agree_mode: 240 templates");
    // Phase 4 Task 38c (`docs/phase-4/monster-skills.md` section 1): 304 of the 589 rows cast, by 95
    // monsters, and every other row has its reason.
    use ro_content::HeldTurn as Held;
    let mut held: BTreeMap<Held, usize> = BTreeMap::new();
    let mut casters = 0;
    let mut casts = 0;
    for p in c.ai.iter() {
        casters += usize::from(!p.casts.is_empty());
        casts += p.casts.len();
        for reason in p.turns.iter().filter_map(|t| t.cast().err()) {
            *held.entry(reason).or_default() += 1;
        }
        for cast in &p.casts {
            assert!(
                c.magic.get(cast.magic).is_some(),
                "{}: {:?}",
                p.row_name,
                cast
            );
        }
    }
    assert_eq!((casters, casts), (95, 304));
    assert_eq!(
        held.into_iter().collect::<Vec<_>>(),
        [
            (Held::NotACast, 173),
            (Held::NoSkill, 5),
            (Held::RangeMode, 18),
            (Held::DebuffMode, 35),
            (Held::NoWait, 50),
            (Held::NoRadius, 4),
        ]
    );
    let turns = || c.ai.iter().flat_map(|p| p.turns.iter());
    assert_eq!(turns().filter(|t| t.animation.is_some()).count(), 428);
    assert_eq!(turns().filter(|t| t.mark.is_some()).count(), 66);
    // The two rows the official recording of 2026-12-22 shows: the Snowman's.
    let snowman = c.ai.get(NpcId(62_002)).unwrap();
    let montage = |at: usize| snowman.animation_of(&snowman.casts[at]).unwrap();
    assert!(montage(0).ends_with(".snowman_Attack2_Montage"));
    assert!(montage(1).ends_with(".snowman_Attack1_Montage"));
    // The Lizard Dragon of Protean Kingdom: two areas around itself and its fireball.
    let dragon = c.ai.get(NpcId(20_002)).unwrap();
    let first: Vec<i32> = dragon
        .casts
        .iter()
        .filter(|cast| cast.stage == 0)
        .map(|cast| cast.magic.0)
        .collect();
    assert_eq!(first, [29_951_138, 29_951_137, 29_951_136]);
    // K407 (4), P9-258 (content 0925, guessed): the Snowman's two turns wait their measured medians of the
    // recording of 2026-12-25 instead of their 10 to 20 s columns, which stay as imported; no other turn has a
    // measured wait.
    let waits: Vec<(i32, u128, u128)> = snowman
        .casts
        .iter()
        .map(|cast| {
            (
                cast.magic.0,
                cast.wait_min.as_millis(),
                cast.wait_max.as_millis(),
            )
        })
        .collect();
    assert_eq!(waits, [(29_951_060, 3548, 3548), (29_951_061, 4216, 4216)]);
    assert!(
        snowman
            .turns
            .iter()
            .all(|t| t.numbers.health_waits_s == (10.0, 20.0)),
        "the Snowman's columns stay as imported"
    );
    assert_eq!(
        turns()
            .filter(|t| t.numbers.measured_waits.is_some())
            .count(),
        2,
        "only the Snowman's two turns"
    );
    let mut leash: BTreeMap<Option<u32>, usize> = BTreeMap::new();
    let mut wander: BTreeMap<u8, usize> = BTreeMap::new();
    for p in c.ai.iter() {
        *leash.entry(p.leash_cm).or_default() += 1;
        *wander.entry(u8::from(p.wander.kind)).or_default() += 1;
    }
    // §2 row 11: the slot distance is 7000 in 860 rows, 5000 in 172, 20000 in 24.
    assert_eq!(leash[&Some(7000)], 860);
    assert_eq!(leash[&Some(5000)], 172);
    assert_eq!(leash[&Some(20_000)], 24);
    // npc_ai_setting.md: RandomLocation in 1018 rows, Stationary in 86; the Hexcaller of build 2026-12-23 wanders.
    assert_eq!(wander[&u8::from(EnumIdleType::RandomLocation)], 1019);
    assert_eq!(wander[&u8::from(EnumIdleType::Stationary)], 86);
    // §1.3: the observed monsters.
    let beast = c.ai.get(NpcId(40021)).unwrap();
    // Its aggro of 500 is one of the 77 within-distance triggers build 2026-12-23 no longer holds.
    assert_eq!(beast.aggro, None);
    assert_eq!(beast.on_damage, DamageReaction::Attack);
    assert_eq!(beast.melee_distance_cm, 500.0);
    let give_up = beast.give_up.unwrap();
    assert_eq!(
        (give_up.distance_cm, give_up.to),
        (5000.0, EnumBehaviorType::Idle)
    );
    assert_eq!(beast.speeds.idle.unwrap().0, 300.0);
    assert_eq!(beast.speeds.attack_melee.unwrap().0, 700.0);
    assert_eq!(beast.leash_cm, Some(7000));
    assert_eq!(beast.wander.radius_cm, 1500.0);
    assert_eq!(beast.wander.delay.0, 5.0);
    let manki = c.ai.get(NpcId(52009)).unwrap();
    assert_eq!(manki.aggro, None);
    assert_eq!(manki.on_damage, DamageReaction::Attack);
    assert_eq!(manki.give_up.unwrap().distance_cm, 8000.0);
    let chicken = c.ai.get(NpcId(55006)).unwrap();
    assert_eq!(chicken.aggro, None);
    assert_eq!(chicken.on_damage, DamageReaction::Flee);
    assert_eq!(chicken.leash_cm, Some(20_000));
    // The variants of npc_template_variant have their own profiles.
    assert_eq!(c.ai.len() - c.npcs.len(), 6);
}

/// Phase 4 Task 38c: every row of `content.npc_swing_skill`, on or off, names a monster and a damaging skill of
/// the build (the table has no foreign key).
#[tokio::test]
async fn every_swing_skill_names_a_monster_and_a_skill() {
    let (db, c) = content().await;
    let rows: Vec<(i32, i32)> =
        sqlx::query_as("SELECT npc_id, magic_id FROM content.npc_swing_skill ORDER BY 1, 2")
            .fetch_all(db.pool())
            .await
            .unwrap();
    assert_eq!(rows.len(), 46);
    for (npc, magic) in rows {
        assert!(c.npcs.template(NpcId(npc)).is_some(), "no monster {npc}");
        let def = c.magic.get(ro_content::MagicId(magic));
        let def = def.unwrap_or_else(|| panic!("no skill {magic}"));
        let Some(ro_content::MagicEffect::Vital(row)) = &def.first else {
            panic!("{npc}: {magic} is no type-3 skill");
        };
        assert!(
            row.first_damage < 0 || row.damage_over_time < 0,
            "{npc}: {magic}"
        );
    }
}

#[tokio::test]
async fn melee_montage_counts_of_the_real_snapshot_are_the_peer_table() {
    // G-P3-70: every profile carries the length of its AttackMelee configuration's montage list, the
    // bound of the s2c 0x26 index; the RE peer read the same lists from monster-info.jsonl
    // (`docs/phase-3/npc-attack-montage-count.md`, one line per MonsterInfoDb row).
    let (_db, c) = content().await;
    let path = repository_root().join("docs/phase-3/npc-attack-montage-count.jsonl");
    let mut compared = 0;
    for line in fs::read_to_string(path).unwrap().lines() {
        let peer: serde_json::Value = serde_json::from_str(line).unwrap();
        let key = peer["rowKey"].as_str().unwrap();
        let id = i32::try_from(peer["id"].as_i64().unwrap()).unwrap();
        // A suffixed row ("8325_0") is a variant, found by its row name (`AiProfileTable::new`).
        let profile = if key == id.to_string() {
            c.ai.get(NpcId(id))
        } else {
            c.ai.variant(key)
        }
        .unwrap_or_else(|| panic!("{key}: no profile"));
        assert_eq!(
            Some(i64::from(profile.melee_attack_montage_count)),
            peer["V_melee"].as_i64(),
            "{key}"
        );
        compared += 1;
    }
    // vacuum guard: every MonsterInfoDb row, and every profile (the Hexcaller 70037 of build 2026-12-23 included)
    assert_eq!(compared, 1105);
    assert_eq!(c.ai.len(), compared);
}

/// Every monster of the served test levels gets a combat-ready `npc_stat` row (guessed), so that
/// the report counts over all of them.
async fn make_monsters_combat_ready(db: &TestDb, levels: &[&str]) {
    let list = levels
        .iter()
        .map(|l| format!("'{l}'"))
        .collect::<Vec<_>>()
        .join(", ");
    let sql = format!(
        "INSERT INTO content.npc_stat (npc_id, level, maximum_health, damage, defense) \
         SELECT DISTINCT npc_id, 1, 100, 10, 10 FROM content.spawn_point_entry \
         WHERE level_path IN ({list}) ON CONFLICT (npc_id) DO UPDATE SET level = 1, \
         maximum_health = 100, damage = 10, defense = 10; \
         INSERT INTO content.npc_stat_value_status (npc_id, column_name, value_status, \
         value_basis, recorded_at) SELECT DISTINCT e.npc_id, c.column_name, 'guessed', 'test', now() \
         FROM content.spawn_point_entry e CROSS JOIN (VALUES ('level'), ('maximum_health'), \
         ('damage'), ('defense')) AS c (column_name) WHERE e.level_path IN ({list}) \
         ON CONFLICT DO NOTHING;"
    );
    sqlx::raw_sql(AssertSqlSafe(sql))
        .execute(db.pool())
        .await
        .unwrap();
}

#[tokio::test]
async fn served_levels_report_their_boss_points() {
    let (db, _) = content().await;
    make_monsters_combat_ready(&db, &[DORION, LUNASKAR, LUNASKAR_NEW]).await;
    let c = load_content(db.pool()).await.unwrap();
    let report = c.spawnable_report();
    let boss_points = |level: &str| -> Vec<(String, Vec<NpcId>, usize, bool)> {
        report
            .level(level)
            .unwrap()
            .lines
            .iter()
            .filter_map(|l| match l {
                SpawnReportLine::BossPoint {
                    point,
                    npcs,
                    locations,
                    spawnable,
                } => Some((
                    point.slot_object_name.clone(),
                    npcs.clone(),
                    *locations,
                    *spawnable,
                )),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        boss_points(DORION),
        [
            ("Ent".to_owned(), vec![NpcId(20116)], 12, true),
            ("Wraith".to_owned(), vec![NpcId(20117)], 12, true)
        ]
    );
    assert_eq!(
        boss_points(LUNASKAR),
        [
            ("UndeadChampion".to_owned(), vec![NpcId(20114)], 18, true),
            ("UndeadSkeleton".to_owned(), vec![NpcId(20115)], 18, true)
        ]
    );
    // Every point of the three levels spawns; no dungeon slot stands in them.
    for (level, points) in [(DORION, 325), (LUNASKAR, 192), (LUNASKAR_NEW, 192)] {
        let level_report = report.level(level).unwrap();
        assert_eq!(level_report.spawnable.len(), points, "{level}");
        assert!(
            !level_report
                .lines
                .iter()
                .any(|l| matches!(l, SpawnReportLine::DungeonPoint(_))),
            "{level}"
        );
    }
    // The monster lines, counted from monster-info.jsonl and the level export over the enabled
    // field slots and boss points of each level (tmp computation, Task 14 report).
    for (level, monsters, flee, turns, family, ranged) in [
        (DORION, 28, 0, 0, 0, 1),
        (LUNASKAR, 70, 3, 3, 2, 5),
        // The remade Lunaskar of build 2026-12-23: 190 field slots, one more monster with its flee and its turns.
        (LUNASKAR_NEW, 70, 3, 3, 2, 5),
    ] {
        let m = &report.level(level).unwrap().monsters;
        assert_eq!(m.monsters.len(), monsters, "{level}");
        assert_eq!(m.flee.len(), flee, "{level}");
        assert_eq!(m.turns.len(), turns, "{level}");
        assert_eq!(m.family.len(), family, "{level}");
        assert_eq!(m.ranged_switch.len(), ranged, "{level}");
        assert!(m.aggro_beyond_give_up.is_empty(), "{level}");
        assert!(m.box_life.is_empty(), "{level}");
        assert!(m.without_profile.is_empty(), "{level}");
    }
    // The approved rows alone (content 0035 … 0037 and 0111), without the test rows above: every
    // point of the three levels spawns, and so do Death Valley's 92 field slots and 15 boss points,
    // whose level group content 0037 stored disabled (K161) and content 0111 switched on (K219 (1)).
    let (_db, bare) = content().await;
    let bare = bare.spawnable_report();
    for (level, points) in [(DORION, 325), (LUNASKAR, 192), (LUNASKAR_NEW, 192)] {
        assert_eq!(
            bare.level(level).unwrap().spawnable.len(),
            points,
            "{level}"
        );
    }
    // K415 (10), content 1032: the Monument of Fate and its three portals stand with them; Phase 11 BATCH21-M,
    // content 1040: so do the 44 guard towers of the level (26 of Karus, 18 of El Morad).
    let valley = &bare.level(DEATH_VALLEY).unwrap().spawnable;
    let of = |class| valley.iter().filter(|p| p.class == class).count();
    assert_eq!(
        (
            of(SpawnerClass::FieldSlot),
            of(SpawnerClass::Boss),
            of(SpawnerClass::Monument),
            of(SpawnerClass::Portal),
            of(SpawnerClass::Tower),
            valley.len()
        ),
        (92, 15, 1, 3, 44, 155)
    );
}

#[tokio::test]
async fn placed_skills_link_their_effect_skills() {
    // SK-1 (`docs/phase-4/re-sk1-skill-actors.md`): the effect skill each placed skill's actor casts,
    // by the name rule of `ro_content`'s `skill_actor.rs`, in both nations.
    let (_db, c) = content().await;
    let links = [
        // Poisonous Mushroom → 300505.
        (30_326_371, 29_951_238),
        (30_161_091, 29_951_238),
        // Fire Trail → 300510.
        (30_162_737, 29_951_233),
        (30_320_209, 29_951_233),
        // Icy Trail → 300511.
        (30_320_173, 29_951_232),
        (30_154_893, 29_951_232),
        // Freezing Aura → 210679.
        (30_154_889, 30_320_168),
        (30_320_169, 30_320_168),
        // Vital Touch → 300508.
        (30_157_052, 29_951_235),
        (30_322_204, 29_951_235),
        // Dispelling Aura → 300512.
        (30_156_642, 29_951_295),
        (30_322_306, 29_951_295),
        // Shocking Footsteps → its `Actor Shocking Footsteps` (the plain number of its `action_id`).
        (30_319_550, 29_979_086),
        (30_161_950, 29_923_582),
        (30_320_534, 29_924_566),
        (30_154_870, 29_926_342),
    ];
    for (placed, effect) in links {
        assert_eq!(
            c.magic.actor_effect_of(MagicId(placed)),
            Some(MagicId(effect)),
            "{placed}"
        );
        // Every effect skill holds rows: the two Protean `Actor Shocking Footsteps` by content/0180.
        assert!(
            !c.magic.effect_rows_of(MagicId(effect)).is_empty(),
            "{effect}"
        );
    }
    let linked = c
        .magic
        .defs()
        .filter(|d| c.magic.actor_effect_of(d.base.magic_id).is_some())
        .count();
    assert_eq!(linked, links.len(), "no other placed skill links one");
    // `Healing Circle` links none; `Teleporting Portal`'s actor is a gate (`ActorType` 1).
    assert_eq!(c.magic.actor_effect_of(MagicId(30_156_643)), None);
    assert_eq!(c.magic.skill_actor(110_773).map(|a| a.actor_type), Some(1));
    assert_eq!(c.magic.skill_actor(112_572).map(|a| a.actor_type), Some(0));
    // SK-1b: each actor's area is its blueprint's collision, read from `actor_class`.
    let shape = |action_id: i32| c.magic.skill_actor(action_id).and_then(|a| a.shape);
    let gate = ActorShape::Box {
        forward_cm: 115.4,
        right_cm: 100.0,
    };
    assert_eq!(shape(110_773), Some(gate), "GateSkill");
    assert_eq!(shape(210_773), Some(gate), "ProteanGate");
    assert_eq!(
        shape(110_574),
        Some(ActorShape::Box {
            forward_cm: 44.7,
            right_cm: 685.7
        }),
        "FireTrap"
    );
    assert_eq!(
        shape(110_678),
        Some(ActorShape::Sphere { radius_cm: 850.0 }),
        "AlanICE"
    );
    assert_eq!(
        shape(108_572),
        Some(ActorShape::Sphere { radius_cm: 228.9 }),
        "Mantar"
    );
    assert_eq!(
        shape(112_573),
        Some(ActorShape::Sphere { radius_cm: 600.0 }),
        "AlanDispel"
    );
    assert_eq!(
        shape(112_675),
        Some(ActorShape::Sphere { radius_cm: 320.0 }),
        "AuraHP"
    );
    assert_eq!(
        shape(106_573),
        Some(ActorShape::Sphere { radius_cm: 160.0 }),
        "DonerekVurma"
    );
    assert_eq!(shape(112_572), None, "Aura: not read");
    assert_eq!(shape(300_501), None, "Shield_FX_BP: a visual effect");
}

/// Audit of play rows 17 and 18 (test 1): the class skills that stay closed until their skill quest or
/// skill book unlocks them (`TargetAction` 1, `needs_unlock`; K228, K295) are 144 on the real snapshot:
/// the 145 rows of `TargetAction` 1 counted by SQL over `content.magic`, minus `Mana Infusion` (page 1, no
/// class). Builds 2026-12-04 and 2026-12-17 hold the same 144 (counted over `dump_ram_MAGIC.jsonl`). The
/// names are printed, so the set is visible; skills other play rows expect to work stand in it.
///
/// 140 of them are learnable (each has its skill quest); 4 are fired by an engine and never learned, so
/// they have no skill quest and no unlock row can name them (`docs/phase-4/re-quest-closed-skills-no-skillquest.md`):
/// `Onslaught 2` (30158986, 30324266) is the executed skill of a `MAGIC_TRIGGER` charge on 30158987 /
/// 30324267, `Red Dragon Breath` (30028737) the received-damage proc of its weapon set (`SET_ITEM`), `Red
/// Dragon Pyrestorm` (30028740) an effect bound to its weapon.
#[tokio::test]
async fn the_quest_closed_skills_of_the_real_snapshot_are_144() {
    let (db, c) = content().await;
    let rows: i64 = sqlx::query_scalar(AssertSqlSafe(
        "SELECT count(*) FROM content.magic WHERE target_action = 1".to_owned(),
    ))
    .fetch_one(db.pool())
    .await
    .unwrap();
    let classless: i64 = sqlx::query_scalar(AssertSqlSafe(
        "SELECT count(*) FROM content.magic WHERE target_action = 1 AND skill_page_id < 10"
            .to_owned(),
    ))
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        (rows, classless),
        (145, 1),
        "the stored rows (vacuum guard)"
    );
    let closed: Vec<(i32, String, i32)> = c
        .magic
        .defs()
        .filter(|d| d.base.needs_unlock && d.base.class.is_some())
        .map(|d| {
            (
                d.base.magic_id.0,
                d.base.english_name.clone(),
                d.base.skill_page_id,
            )
        })
        .collect();
    for (id, name, page) in &closed {
        println!("quest-closed: {id} {name} (page {page})");
    }
    assert_eq!(closed.len(), 144);
    let engine_fired = [30_158_986, 30_324_266, 30_028_737, 30_028_740];
    for id in engine_fired {
        assert!(closed.iter().any(|(m, _, _)| *m == id), "engine-fired {id}");
    }
    let learnable = closed
        .iter()
        .filter(|(m, _, _)| !engine_fired.contains(m))
        .count();
    assert_eq!(learnable, 140, "the learnable ones, one skill quest each");
    // `Onslaught 2` is what its trigger executes: the trigger table names both.
    for (base, executed) in [(30_158_987, 30_158_986), (30_324_267, 30_324_266)] {
        assert_eq!(
            c.magic_triggers
                .get(MagicTriggerId(base))
                .and_then(|t| t.executed_magic),
            Some(MagicId(executed)),
            "{base}"
        );
        assert!(c.magic_triggers.is_executed(MagicId(executed)));
    }
    // The skills the audit found in the set; both nations of each.
    for id in [
        30_160_988, 30_326_780, // Slide
        30_160_981, 30_326_773, // Leeching Strike
        30_161_146, 30_326_298, // Explosive Bolt
        30_156_912, 30_322_576, // Superior Impact
        30_158_995, 30_324_275, // Spectral Spear
        30_161_090, 30_326_370, // Fatal Arrow
        30_160_694, 30_326_358, // Stepback
        30_161_295, 30_326_575, // Smoke Bomb
        30_160_990, 30_326_782, // Blinding Thrust
    ] {
        assert!(closed.iter().any(|(m, _, _)| *m == id), "{id}");
    }
}
