//! The quests of the real snapshot of build 2026-12-23 (Phase 5 Task 2; P9-460 moved the heavy tests from
//! 2026-12-04): the counts of the table documents, the two known mistakes of the data and nothing else
//! broken, and the quests of Dorion whose NPC stands nowhere. `RO_TEST_DB_URL` is mandatory (heavy
//! category, never skipped).
//!
//! **What 17.0.0 and 17.0.1 changed** (counted in `data/builds/2026-12-23`: the `Quest` exports of
//! `data/quests/pak_quest_assets.jsonl` and `dump_ram_QUEST_MANAGER.jsonl`, against 2026-12-04):
//! - 128 quests more (727 to 855): the remade Lunaskar and Protean (`LunaskarQuest2026`,
//!   `ProteanQuest2026`, 60 each) and 8 of Haddar and Hagard (the two `HolyWeaponsI` of 17.0.1 among
//!   them); 128 `QUEST_MANAGER` rows more (671 to 799);
//! - 66 quests fewer offered (516 to 450): 170 registrations switched off (the old
//!   `LunaskarQuest/NewQuest` and `ProteankQuest/NewQuest` quests, 124; Narungard's dungeon, 34; 12 of
//!   Haddar and Hagard) and 104 switched on (94 of the new quests and the 10 New Year quests of
//!   `DorionQuest/Chat/Xmass`, whose NPC 62019 `AgathaQuest_0` stands in `L_Dorion` from 17.0.0 on).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use std::collections::BTreeSet;
use std::fs;
use std::path::PathBuf;

use ro_content::quest::{
    KillTarget, MAXIMUM_KILL_TASKS, QuestNotice, QuestProblem, QuestTasks, QuestZone, ZoneBase,
};
use ro_content::{Content, Nation, Quest, load_content};
use ro_db::test_support::TestDb;
use ro_import::ImportOptions;
use ro_import::extract::ExtractorRegistry;
use ro_import::quest_decisions::seed_quest_decisions;
use ro_import::registry::RegistrySteps;
use ro_util::{ClientBuild, ItemId, NpcId, QuestId, ZoneId};
use tempfile::TempDir;

const BUILD: &str = "2026-12-23";

/// The quest tables with what they refer to (items, skills, monsters), the placed NPCs, and the
/// premiums that every load needs.
const MAPPINGS: [&str; 23] = [
    "premium_type",
    "premium_exp",
    "item",
    "item_base",
    "magic",
    "npc_template",
    "map_replicated_actor",
    // The quest areas: regions of the levels with a quest area type (Phase 5 Task 10).
    "map_region",
    "map_region_point",
    "quest_map",
    "quest_map_former_path",
    "quest",
    "quest_registration",
    "quest_kill_task",
    "quest_kill_task_slot",
    "quest_bring_task",
    "quest_bring_task_slot",
    "quest_reward_item",
    "quest_required_equipment",
    "quest_required_premium",
    "quest_required_zone",
    "skill_quest",
    "skill_quest_cost_item",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The import of the snapshot with [`MAPPINGS`]; the folder lives as long as the options are used.
fn import_options() -> (TempDir, ImportOptions) {
    let mapping_dir = tempfile::tempdir().unwrap();
    for name in MAPPINGS {
        let file = format!("{name}.toml");
        fs::copy(
            repository_root().join("docs/data/mapping").join(&file),
            mapping_dir.path().join(&file),
        )
        .unwrap_or_else(|e| panic!("{file}: {e}"));
    }
    let options = options_of(mapping_dir.path().to_owned());
    (mapping_dir, options)
}

fn options_of(mapping_dir: PathBuf) -> ImportOptions {
    ImportOptions {
        builds_dir: repository_root().join("data/builds"),
        build: ClientBuild::new(BUILD).unwrap(),
        mapping_dir,
        only: None,
        registry: ExtractorRegistry::builtin(),
        registries: RegistrySteps::builtin(),
        repository_root: repository_root(),
    }
}

/// The snapshot import as a template clone (K130), and its content.
async fn content() -> (TestDb, Content) {
    let (_mapping_dir, options) = import_options();
    let db = ro_import::test_support::imported(&options).await;
    ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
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
async fn every_quest_of_the_build_is_loaded() {
    let (_db, c) = content().await;
    let q = &c.quests;
    let n = c.counts();
    assert_eq!((n.quests, n.quest_registrations), (855, 799));
    assert_eq!((n.quests_offered, n.skill_quests), (450, 140));
    assert_eq!((q.wheel(false).len(), q.wheel(true).len()), (20, 20));

    let sum = |count: fn(&Quest) -> usize| q.iter().map(count).sum::<usize>();
    // 2026-12-04: 626 kill tasks, 646 bring tasks, 1275 reward items; the 128 new quests bring 88, 46 and
    // 282 more.
    assert_eq!(sum(|quest| quest.tasks.kill_tasks().count()), 714);
    assert_eq!(sum(|quest| quest.tasks.bring_tasks().len()), 692);
    assert_eq!(sum(|quest| quest.rewards.items.len()), 1557);
    let kill = |quest: &&Quest| matches!(quest.tasks, QuestTasks::Kill(_));
    // 448 in 2026-12-04; 82 of the new quests kill.
    assert_eq!(q.iter().filter(kill).count(), 530);
    let slots = |quest: &Quest| -> usize {
        let kills: usize = quest
            .tasks
            .kill_tasks()
            .map(|(_, task)| task.slot_names.len())
            .sum();
        let brings = quest.tasks.bring_tasks().iter();
        kills + brings.map(|task| task.slot_names.len()).sum::<usize>()
    };
    // 1606 and 629 rows (1391 and 522 in 2026-12-04), two of them with an empty name (the bring tasks of
    // `DorionQuest/Toplama/MysteriousWitchsNeeds` and `Skullwings`).
    assert_eq!(sum(slots), 1606 + 629 - 2);

    // Every quest has its own key and path, and both find it.
    let keys: BTreeSet<&str> = q.iter().map(|quest| quest.key.as_str()).collect();
    assert_eq!(keys.len(), 855);
    for quest in q.iter() {
        assert_eq!(q.by_key(quest.key.as_str()), Some(quest.id));
        assert_eq!(q.by_path(&quest.asset_path), Some(quest.id));
        assert_eq!(quest.key.asset_path(), quest.asset_path);
        assert!(q.by_hash(quest.hash).contains(&quest.id));
        assert!(quest.tasks.kill_tasks().count() <= MAXIMUM_KILL_TASKS);
    }
    // The sample row of quest.md section 6.
    let sample = q.by_key("DeathValleyQuest/Lunaskar/50KillDevelop").unwrap();
    assert_eq!(sample, QuestId(1));
    let sample = q.quest(sample).unwrap();
    assert_eq!(sample.hash.0, 2_003_522_335);
    assert_eq!(
        (sample.nation, sample.repeat_hours),
        (Nation::Karus, Some(9))
    );
    assert!(sample.rewards.gives_all_items && !sample.is_party);
}

/// Every delivery takes one item to an NPC; 16 of the 33 can be taken (18 in 2026-12-04: 17.0.0 switched off
/// both `NewQuest/Chat/ForThePeaceOfTheKingdom` of Lunaskar and Protean).
#[tokio::test]
async fn a_delivery_has_one_item_and_ends_at_the_other_npc() {
    let (_db, c) = content().await;
    let deliveries: Vec<&Quest> = c
        .quests
        .iter()
        .filter(|quest| quest.ends_at_other_npc)
        .collect();
    assert_eq!(deliveries.len(), 33);
    assert!(deliveries.iter().all(|q| q.tasks.bring_tasks().len() == 1));
    let offered = deliveries.iter().filter(|q| c.quests.is_offered(q.id));
    assert_eq!(offered.count(), 16);
    // quest_registration.md section 6: the NPC 7102 ends ChampionsAscent.
    let quest = c
        .quests
        .by_key("DorionRework/ProteanChats/ChampionsAscent")
        .unwrap();
    assert!(c.quests.ends_at(quest, NpcId(7102), ZoneId(7001)));
}

/// G-P5-07: the known mistakes of the official data. A new one stops the load, so this list is all of
/// them.
#[tokio::test]
async fn only_the_known_mistakes_are_in_the_data() {
    let (_db, c) = content().await;
    let q = &c.quests;
    let named = |key: &str| q.by_key(key).unwrap();
    let weapon = named("DorionQuest/Toplama/Buy_a_weapon");
    let medusa = named("Haggard/85Quest/Kesme/SweepingMythicalCreatures");
    let mut expected = vec![
        (
            weapon,
            QuestNotice::KnownError(QuestProblem::UnknownBringItem {
                task: 0,
                item: ItemId(120_110_001),
            }),
        ),
        (
            medusa,
            QuestNotice::KnownError(QuestProblem::UnknownMonster {
                task: 0,
                npc: NpcId(900_554),
            }),
        ),
        // Haggard/Kesme/DefeatTrollBeasts: a path that only its disabled registration names. Its id is its
        // place in byte order among the 856 paths of the build (`quest_map.md` section 4, rule 8): 524 in
        // 2026-12-04, 529 since five new paths sort before it (the four of `Haddar` and
        // `Haggard/Kesme/DefeatGloomgongs`).
        (QuestId(529), QuestNotice::RegistrationWithoutQuest(392)),
    ];
    expected.sort_by_key(|(quest, _)| *quest);
    let found: Vec<(QuestId, QuestNotice)> = q
        .notices()
        .map(|(quest, notice)| (quest, notice.clone()))
        .collect();
    assert_eq!(found, expected);

    assert!(!q.is_offered(weapon));
    // Three of the four Medusas are left, so the quest can be finished and stays offered.
    assert!(q.is_offered(medusa));
    let quest = q.quest(medusa).unwrap();
    let (_, task) = quest.tasks.kill_tasks().next().unwrap();
    assert_eq!(
        task.targets,
        [90055, 90052, 90053].map(|npc| KillTarget::Monster(NpcId(npc)))
    );
}

/// K219 (4): the event NPCs 8100 and 8325 stand in no level. 21 quests can start only with them.
#[tokio::test]
async fn the_quests_of_dorions_two_event_npcs_are_named() {
    let (_db, c) = content().await;
    let report = c.quest_report();
    let dorion = &report.zones[&QuestZone::Zone(ZoneBase(7000))];
    // 107 startable and 65 disabled ones: 97 and 75 in 2026-12-04, and the 10 New Year quests of
    // `DorionQuest/Chat/Xmass` are on in 2026-12-23 (their NPC 62019 stands in L_Dorion).
    assert_eq!((dorion.quests, dorion.offered), (107 + 65, 107));
    let mut waiting = [0, 0];
    for finding in dorion.findings.iter().filter(|finding| finding.is_offered) {
        for notice in &finding.notices {
            match notice {
                QuestNotice::StartNpcMissing(npcs) if *npcs == [NpcId(8100)] => waiting[0] += 1,
                QuestNotice::StartNpcMissing(npcs) if *npcs == [NpcId(8325)] => waiting[1] += 1,
                QuestNotice::StartNpcMissing(_)
                | QuestNotice::EndNpcMissing(_)
                | QuestNotice::NoEndNpc => panic!("{}: {notice}", finding.key),
                _ => {}
            }
        }
    }
    assert_eq!(waiting, [18, 3]);
    assert_eq!(report.zones[&QuestZone::Unregistered].quests, 98);
    assert_eq!(report.zones[&QuestZone::Wheel].quests, 40);
}

/// K219 (4), K236 (2): with both event NPCs on, Ramazan offers the three cooking quests and Darcia none, for
/// the 18 sponsor quests of that NPC cannot be finished; and nothing that is offered waits for an NPC any more.
#[tokio::test]
async fn the_sponsor_quests_stay_off_with_npc_8100_on() {
    let (_mapping_dir, options) = import_options();
    let db = ro_import::test_support::imported(&options).await;
    ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
    seed_quest_decisions(db.pool()).await.unwrap();
    let (darcia, ramazan) = (NpcId(8100), NpcId(8325));
    let standing = |c: &Content| -> Vec<NpcId> {
        let events = c.spawns.event_npcs("/Game/Maps/Dorion/L_Dorion");
        events.map(|(_, npc)| npc).collect()
    };
    let waiting = |c: &Content| -> Vec<QuestId> {
        let report = c.quest_report();
        let offered = report.findings().filter(|finding| finding.is_offered);
        let without_npc = offered.filter(|finding| {
            let mut notices = finding.notices.iter();
            notices.any(|notice| matches!(notice, QuestNotice::StartNpcMissing(_)))
        });
        without_npc.map(|finding| finding.quest).collect()
    };
    let cooking = [272, 273, 274].map(QuestId);
    let off = load_content(db.pool()).await.unwrap();
    assert_eq!(standing(&off), []);
    assert_eq!(waiting(&off), cooking, "vacuum guard");

    sqlx::query("UPDATE content.spawn_point SET is_enabled = true WHERE spawner_class = 'server'")
        .execute(db.pool())
        .await
        .unwrap();
    let on = load_content(db.pool()).await.unwrap();
    assert_eq!(standing(&on), [darcia, ramazan]);
    for npc in [darcia, ramazan] {
        let seed = on.npcs.init_seed(npc).unwrap();
        assert_eq!((seed.npc_type, seed.selling_group), (0, 0));
        assert!(on.npcs.template(npc).is_some());
    }
    assert_eq!(waiting(&on), []);
    assert_eq!(on.quests.offered_by(ramazan, ZoneId(7000)), cooking);
    assert_eq!(on.quests.offered_by(darcia, ZoneId(7000)), []);
}

/// The rows the import command writes after the import ([`seed_quest_decisions`]): 42 start rows of
/// the 33 sponsor quests (K230 (2), K236 (2)) and the 2 weekly quests (K228 (3)); the New Year quests follow the
/// build (K342 (1)), and no switch says the opposite of this build's registrations but the sponsors'.
#[tokio::test]
async fn the_decided_rows_switch_the_sponsor_quests_off() {
    let (_mapping_dir, options) = import_options();
    let db = ro_import::test_support::imported(&options).await;
    ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
    let seeded = seed_quest_decisions(db.pool()).await.unwrap();
    assert_eq!((seeded.switches, seeded.overrides), (42, 2));
    assert_eq!(seeded.unknown, Vec::<String>::new());
    assert_eq!(
        seeded.contrary.len(),
        42,
        "the sponsors' rows, which this build offers"
    );
    assert!(seeded.contrary.iter().all(|row| !row.4));
    let c = load_content(db.pool()).await.unwrap();
    let q = &c.quests;
    // 450 offered by the build (516 in 2026-12-04), less the 33 sponsor quests.
    assert_eq!(q.offered_count(), 450 - 33);
    let of_the_placed_npc = [
        126, 128, 129, 132, 134, 135, 147, 148, 149, 155, 157, 158, 181, 183, 184,
    ];
    let of_the_event_npc = [
        115, 117, 118, 119, 120, 121, 123, 124, 125, 127, 130, 131, 133, 136, 152, 153, 154, 156,
    ];
    let mut sponsors = of_the_placed_npc.iter().chain(&of_the_event_npc);
    assert!(sponsors.all(|id| !q.is_offered(QuestId(*id))));
    // K342 (1): a switch against this build's registrations is one of the sponsors' rows, and off.
    let sponsor_ids: Vec<i32> = of_the_placed_npc
        .iter()
        .chain(&of_the_event_npc)
        .copied()
        .collect();
    assert!(
        !seeded.contrary.is_empty(),
        "vacuum guard: the sponsors' rows"
    );
    for row in &seeded.contrary {
        assert!(sponsor_ids.contains(&row.0) && !row.4, "{row:?}");
    }
    assert_eq!(q.offered_by(NpcId(8100), ZoneId(7000)), []);
    assert_eq!(c.quests.notices().count(), 3, "every row has its effect");
}

/// K228 (3): the data says 1 hour, the titles say once a week.
#[tokio::test]
async fn the_two_elite_quests_repeat_weekly() {
    let (_mapping_dir, options) = import_options();
    let db = ro_import::test_support::imported(&options).await;
    ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
    let hours = |c: &Content| {
        ["I", "II"].map(|part| {
            let key = format!("DorionQuest/85Quest/DefeatingEliteMonsters{part}");
            let id = c.quests.by_key(&key).unwrap();
            c.quests.quest(id).unwrap().repeat_hours
        })
    };
    let before = load_content(db.pool()).await.unwrap();
    assert_eq!(hours(&before), [Some(1); 2], "vacuum guard");
    seed_quest_decisions(db.pool()).await.unwrap();
    let after = load_content(db.pool()).await.unwrap();
    assert_eq!(hours(&after), [Some(168); 2]);
}

/// K219 (3): the quests and registrations come from the import, the two tables do not, and what the
/// operator has changed there stays, whether the import or its decided rows run again.
#[tokio::test]
async fn an_import_keeps_the_switch_and_the_override() {
    let (_mapping_dir, options) = import_options();
    let db = ro_import::test_support::imported(&options).await;
    ro_import::test_support::serve_levels_of_2026_12_04(&db).await;
    seed_quest_decisions(db.pool()).await.unwrap();
    // The operator: 113, which has no registration, is on; 126 is on again; the weekly quest 110 is
    // daily. The imported tables are changed too, and that does not stay.
    sqlx::raw_sql(
        "INSERT INTO content.quest_offer_switch (quest_id, quest_type, npc_id, zone_base_id, is_offered) \
         VALUES (113, 1, 7114, 7000, true); \
         UPDATE content.quest_offer_switch SET is_offered = true WHERE quest_id = 126 AND npc_id = 7114; \
         UPDATE content.quest_rule_override SET repeat_hours = 24 WHERE quest_id = 110; \
         UPDATE content.quest_registration SET status = 0 WHERE quest_id = 109; \
         UPDATE content.quest SET repeat_hours = 5 WHERE quest_id = 109",
    )
    .execute(db.pool())
    .await
    .unwrap();
    let state = |c: &Content| {
        let offered = [109, 113, 126, 128].map(|quest| c.quests.is_offered(QuestId(quest)));
        let hours = [109, 110, 111].map(|id| c.quests.quest(QuestId(id)).unwrap().repeat_hours);
        (offered, hours)
    };
    let changed = load_content(db.pool()).await.unwrap();
    let (offered, hours) = state(&changed);
    assert_eq!(offered, [false, true, true, false], "vacuum guard");
    assert_eq!(hours, [Some(5), Some(24), Some(168)], "vacuum guard");
    for table in ["quest", "quest_registration"] {
        let again = ImportOptions {
            only: Some(table.to_owned()),
            ..options_of(options.mapping_dir.clone())
        };
        ro_import::run_import(db.pool(), &again).await.unwrap();
    }
    let seeded = seed_quest_decisions(db.pool()).await.unwrap();
    assert_eq!((seeded.switches, seeded.overrides), (0, 0));
    let (offered, hours) = state(&load_content(db.pool()).await.unwrap());
    assert_eq!(offered, [true, true, true, false]);
    assert_ne!(hours[0], Some(5));
    assert_eq!(hours[1..], [Some(24), Some(168)]);
}

/// The five quest areas of the levels and the 20 quests that need one (Phase 5 Task 10).
#[tokio::test]
async fn the_quest_areas_are_loaded_with_their_shapes() {
    use glam::Vec3;
    use ro_protocol::enums::EQuestAreaType;
    let (_db, c) = content().await;
    assert_eq!(c.quest_areas.len(), 5);
    let kind = EQuestAreaType::EnemyPlayerKillArea;
    let bound = c.quests.iter().filter(|q| q.conditions.area == kind);
    assert_eq!(bound.count(), 20);
    // A point of the level's area, how far north of it the area still reaches, and where it ends.
    for (level, inside, north, beyond) in [
        (
            "/Game/Maps/DeathValley/L_IsleOfConquest_Revize",
            Vec3::new(100_664.0, 87_906.0, -15_400.0),
            21_000.0,
            24_000.0,
        ),
        (
            "/Game/Maps/Narungard/L_Narungard",
            Vec3::new(2_777.0, 24_259.0, 1_622.0),
            14_500.0,
            15_500.0,
        ),
    ] {
        let [area] = c.quest_areas.areas_in(level) else {
            panic!("{level}: one area");
        };
        assert_eq!(area.kind, kind);
        assert!(area.contains(inside), "{level}");
        assert!(area.contains(inside + Vec3::Y * north), "{level}");
        assert!(!area.contains(inside + Vec3::Y * beyond), "{level}");
    }
    assert!(
        c.quest_areas
            .areas_in("/Game/Maps/Dorion/L_Dorion")
            .is_empty()
    );
}

/// The teleport-closed areas (Phase 11 BATCH17-A, RE A5/E5): the 33 `RegionAreaEvent_C` of build 2026-12-23 whose
/// `RegionInfo` is `RegionTeleportDisbaled` load with their spline: Inferno Temple's six door areas (not its
/// `BossArea`), Mount Race's three, the castle war's nineteen, two each of the 8v8 arena and the mage tournament, one of
/// Dorion. Each area holds a point of its own and not the same point 1 km above.
#[tokio::test]
async fn the_teleport_closed_areas_load_from_the_regions() {
    use glam::Vec3;
    let (_db, c) = content().await;
    // vacuum guard (R-TEST-3)
    assert_eq!(c.teleport_blocks.len(), 33);
    for (level, count) in [
        ("/Game/Maps/Inferno/L_InfernoTemple", 6),
        ("/Game/Maps/MountRace/L_MountRace", 3),
        ("/Game/Maps/CastleDefenceWar/L_CastleDefenceWar", 19),
        ("/Game/Maps/Dorion/L_Dorion", 1),
    ] {
        let areas = c.teleport_blocks.areas_in(level);
        assert_eq!(areas.len(), count, "{level}");
        for area in areas {
            let inside = area
                .a_point_inside()
                .unwrap_or_else(|| panic!("{level} {}: no spline", area.actor_name));
            assert!(
                c.teleport_blocks.blocks(level, inside),
                "{}",
                area.actor_name
            );
            assert!(
                !area.contains(inside + Vec3::Z * 100_000.0),
                "{} reaches 1 km up",
                area.actor_name
            );
        }
    }
    let inferno = c
        .teleport_blocks
        .areas_in("/Game/Maps/Inferno/L_InfernoTemple");
    assert!(inferno.iter().all(|a| a.actor_name.contains("TP_Block")));
}

/// The Skill Recovery Scroll moves every opened skill, so each of the 140 needs its counterpart (K232 (1)).
#[tokio::test]
async fn every_skill_quest_has_its_counterpart_in_the_other_nation() {
    let (_db, c) = content().await;
    let q = &c.quests;
    let mut pairs = 0;
    for skill in q.skill_quests() {
        let other = q.skill_of_other_nation(skill.magic);
        let other = other.and_then(|magic| q.skill_quest(magic));
        let other = other.unwrap_or_else(|| panic!("{} has none", skill.asset_path));
        assert_eq!(q.skill_of_other_nation(other.magic), Some(skill.magic));
        // P9-008: the client's table names every skill quest, with this counterpart.
        assert_eq!(
            ro_content::quest::opposite_quested_skill(skill.magic),
            Some(other.magic),
            "{}",
            skill.asset_path
        );
        assert_ne!(skill.nation, other.nation);
        assert_eq!(skill.primary, other.primary, "{}", skill.asset_path);
        assert_eq!(skill.secondary, other.secondary, "{}", skill.asset_path);
        let page = |magic| {
            let base = &c.magic.get(magic).unwrap().base;
            (base.skill_page_id % 10, base.required_skill_points)
        };
        assert_eq!(page(skill.magic), page(other.magic), "{}", skill.asset_path);
        pairs += 1;
    }
    assert_eq!(pairs, 140, "vacuum guard");
}
