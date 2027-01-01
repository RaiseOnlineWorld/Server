//! The events, their rewards and the dungeons of the real snapshot of build 2026-12-04 (Phase 7
//! Task 3): the template clone (K130) holds the import of the item, calendar and dungeon tables and the
//! seed of the event tables (`ro-import level-spawner`). The counts are those of the table documents. Module
//! `dungeon_monsters`: every monster of every dungeon can fight (P11, content 0927).
//! `RO_TEST_DB_URL` is mandatory (heavy category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

#[path = "phase7_events_real/dungeon_monsters.rs"]
mod dungeon_monsters;

use std::collections::BTreeSet;
use std::fs;
use std::num::{NonZeroU8, NonZeroU16};
use std::path::PathBuf;

use ro_content::event::config::{DungeonEntryRule, EventConfig};
use ro_content::event::definition::EventModuleKind;
use ro_content::event::reward::{CERTAIN_BASIS_POINTS, CalendarList, MatchResult, ResultKey};
use ro_content::event::schedule::ScheduleKind;
use ro_content::{Content, load_content};
use ro_db::test_support::{KeyHasher, TestDb};
use ro_import::extract::ExtractorRegistry;
use ro_import::level_spawner::{SpawnerOptions, run_level_spawner};
use ro_import::registry::RegistrySteps;
use ro_import::{ImportOptions, run_import};
use ro_protocol::enums::EDungeonType;
use ro_util::{ClientBuild, EventId, ItemId, ZoneId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-23";
const EXPERIENCE: ItemId = ItemId(900_001_000);

/// The tables the event loader reads or the seed checks against, and what every load needs.
const MAPPINGS: [&str; 12] = [
    "premium_type",
    "premium_exp",
    "item",
    "item_base",
    "npc_template",
    "event_calendar",
    "event_calendar_reward",
    "dungeon",
    "dungeon_difficulty",
    "dungeon_feature",
    "deathmatch_character_data",
    // The fixed skill bar of the mount race (K390 (3)).
    "event_default_skill",
];

fn repository_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..")
}

fn build() -> ClientBuild {
    ClientBuild::new(BUILD).unwrap()
}

/// The import and the seed as a template clone (K130), and its content.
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
    key.feed(b"level_spawner events");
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
            Err(format!("the seed blocked rows: {:#?}", report.blocked))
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
async fn every_event_and_dungeon_of_the_build_is_loaded() {
    let (_db, c) = content().await;
    let n = c.counts();
    // 23 of the seed, the 5 bonus events of migration content/0360, the 7 of New Year (0542), the hunting race
    // (0544), the first Collection Race Plus scenario (0910), the Five Clan crystal (0912, K394) and Death Valley's
    // Deathmatch mode (0971, K410 (16), no schedule); the schedules: 29 of the seed, the two bosses of New Year, the
    // two races, the Five Clan crystal's Sunday (switched off), the death match's level 85 round (0970, K409 (5)) and
    // the castle war every two weeks (0980, K409 (6))
    assert_eq!((n.events, n.event_schedules), (39, 36));
    // 121 of the client's rooms and the three prizes of the race (the 25 researched ones left with K220 (4))
    assert_eq!((n.event_rewards, n.event_calendar_rewards), (124, 51));
    assert_eq!(n.dungeons, 9);
    let difficulties: usize = c.dungeons.iter().map(|d| d.difficulties.len()).sum();
    let closed = c
        .dungeons
        .iter()
        .flat_map(|d| &d.difficulties)
        .filter(|d| d.level_range.is_none())
        .count();
    assert_eq!((difficulties, closed), (38, 4));
    // every module has an event
    let used: BTreeSet<EventModuleKind> = c.events.definitions().map(|e| e.module).collect();
    let unused: Vec<EventModuleKind> = EventModuleKind::ALL
        .into_iter()
        .filter(|module| !used.contains(module))
        .collect();
    assert!(unused.is_empty(), "{unused:?}");
    // nothing starts by itself but the three time bosses (K64, decision 6), the lucky draw (K247 (1)), the
    // hunting race (K233 (1)), the first Collection Race Plus scenario (K391 (1)), the team wars (K409 (4), content
    // 0960), Inferno Temple (K409 (4), content 0966), the Mount Race and the death match (K409 (4), content 0970) and
    // the castle war every two weeks (K409 (6), content 0980)
    let running: BTreeSet<EventId> = c
        .events
        .schedules()
        .iter()
        .filter(|s| s.is_enabled)
        .map(|s| s.event)
        .collect();
    assert_eq!(
        running,
        [-104, -36, -23, -10, -9, -8, -7, -6, -5, -3, -2, -1]
            .map(EventId)
            .into()
    );
    assert_eq!(c.events.rewards().last_paid_place(EventId(-36)), 3);
    let window = c
        .events
        .schedules()
        .iter()
        .find(|s| s.event == EventId(-4))
        .unwrap();
    assert_eq!(window.kind, ScheduleKind::Window(None));
}

#[tokio::test]
async fn kaleb_has_two_active_difficulties() {
    let (_db, c) = content().await;
    let kaleb = c.dungeons.dungeon(ZoneId(9000)).unwrap();
    let ranges: Vec<_> = kaleb.difficulties.iter().map(|d| d.level_range).collect();
    assert_eq!(ranges, [Some((80, 85)), Some((85, 85)), None, None]);
    assert_eq!(kaleb.maximum_players(EDungeonType::Group), 8);
    let bonuses = |zone: i32| -> Vec<(u32, u32)> {
        let dungeon = c.dungeons.dungeon(ZoneId(zone)).unwrap();
        dungeon
            .difficulties
            .iter()
            .map(|d| (d.exp_percent, d.gold_percent))
            .collect()
    };
    // Dragon's Lair and Darkness Cavern
    assert_eq!(
        bonuses(15_500),
        [(100, 100), (120, 100), (160, 100), (200, 100)]
    );
    assert_eq!(
        bonuses(17_000),
        [(100, 100), (111, 100), (122, 100), (133, 100)]
    );
}

/// RE P9-015: the switched-off `2ndBoss` slots load as held (the room brings them), each with the monster of
/// its first difficulty; no other switched-off slot loads.
#[tokio::test]
async fn the_second_boss_slots_load_as_held() {
    let (_db, c) = content().await;
    let held = |level: &str| -> Vec<(String, i32)> {
        c.dungeons
            .monsters(level, 0)
            .filter(|monster| monster.is_held)
            .map(|monster| (monster.point.slot_object_name.clone(), monster.npc.0))
            .collect()
    };
    let slot = |name: &str, npc: i32| (name.to_owned(), npc);
    assert_eq!(
        held("/Game/Maps/KalebDungeon/L_KalebDungeon"),
        [slot("2ndBoss", 95_001), slot("2ndBoss2", 95_221)]
    );
    assert_eq!(
        held("/Game/Maps/Svaland/L_Svaland"),
        [slot("2ndBoss", 97_021)]
    );
    assert_eq!(
        held("/Game/Maps/ClanDungeon/L_ClanDungeon"),
        [slot("2ndBoss", 90_017)]
    );
    // A held slot is never a final boss.
    let levels = [
        "/Game/Maps/KalebDungeon/L_KalebDungeon",
        "/Game/Maps/Svaland/L_Svaland",
        "/Game/Maps/ClanDungeon/L_ClanDungeon",
    ];
    let mut seen = 0_usize;
    for level in levels {
        for monster in c.dungeons.monsters(level, 0) {
            seen += 1;
            assert!(!(monster.is_held && monster.is_final_boss), "{level}");
        }
    }
    assert!(
        seen > 4,
        "vacuum guard: the three levels hold more than their held slots"
    );
}

#[tokio::test]
async fn deathmatch_and_snowball_share_a_zone_and_not_a_level() {
    let (_db, c) = content().await;
    let level = |code: &str| c.events.by_code(code).unwrap().level_path.clone().unwrap();
    assert_eq!(
        level("deathmatch"),
        "/Game/Maps/Deathmatch/MAP/L_DeathMatch"
    );
    assert_eq!(
        level("snowball_war"),
        "/Game/Maps/Deathmatch/MAP/L_SnowBall"
    );
    // the round of level 65 is the one of 17:00
    let deathmatch = c.events.by_code("deathmatch").unwrap();
    let EventConfig::Deathmatch(config) = &deathmatch.config else {
        panic!("no deathmatch")
    };
    let [round] = config.schedule_levels.as_slice() else {
        panic!("not one round")
    };
    let schedule = c
        .events
        .schedules()
        .iter()
        .find(|s| s.event == deathmatch.id && s.number == round.schedule_number)
        .unwrap();
    assert_eq!(schedule.kind, ScheduleKind::Daily { start_minute: 1020 });
    assert_eq!(round.character_level.get(), 65);
    assert!(!config.snow_war);
    // K409 (5): the level 85 round at 18:00 beside it; PN 11.0.0: one class per room (content 0970)
    let late = c
        .events
        .schedules()
        .iter()
        .find(|s| s.event == deathmatch.id && s.number == 4)
        .unwrap();
    assert_eq!(late.kind, ScheduleKind::Daily { start_minute: 1080 });
    assert_eq!(
        config
            .character_level_of(Some(4))
            .map(std::num::NonZeroU8::get),
        Some(85)
    );
    assert!(config.one_class);
    // the Snowball War offers the snowball set (content 0923, C8 sweep)
    let EventConfig::Deathmatch(snow) = &c.events.by_code("snowball_war").unwrap().config else {
        panic!("no snowball war")
    };
    assert!(snow.snow_war);
}

/// The groups of Crystal Fortress are levels: the experience of its nine lists is the official list of
/// PN 5.0.1 (docs/research/web/tables/06-event-rewards.csv).
/// `deathmatch_character_data.md`: 48 rows; the numbers are counted in the snapshot file by a script of its
/// own.
#[tokio::test]
async fn every_preset_has_a_skill_bar() {
    let (_db, c) = content().await;
    assert_eq!(c.counts().deathmatch_characters, 48);
    // What a room offers, by set and level: 14 characters each, and six priests of set 0.
    let offered = |set, level| c.deathmatch.choices(set, level).count();
    assert_eq!(
        [
            (1, 85),
            (2, 65),
            (3, 85),
            (0, 85),
            (0, 65),
            (1, 65),
            (2, 85)
        ]
        .map(|(set, level)| offered(set, level)),
        [14, 14, 14, 3, 3, 0, 0]
    );
    let (mut shortcuts, mut carried, mut worn) = (0, 0, 0);
    for character in c.deathmatch.iter() {
        let name = (character.set, character.job, character.level);
        assert!(!character.skill_bar.is_empty(), "{name:?}");
        shortcuts += character.skill_bar.len();
        carried += character.inventory.len();
        worn += character.equipment.len();
        // All points are spent: 2 x level - 18.
        assert_eq!(
            character.skill_points.iter().sum::<i32>(),
            i32::from(character.level) * 2 - 18,
            "{name:?}"
        );
    }
    assert_eq!((shortcuts, carried, worn), (1473, 723, 840));
}

/// K255 (2): the groups 60-69, 70-79 and 80-85 of PN 3.1.2; Inferno Temple is not among those events.
#[tokio::test]
async fn two_wars_are_matched_by_level_group() {
    let (_db, c) = content().await;
    for (code, groups) in [
        ("crystal_fortress_war", [1, 1, 2, 2, 3, 3]),
        ("blood_valley", [1, 1, 2, 2, 3, 3]),
        ("inferno_temple", [0; 6]),
    ] {
        let EventConfig::TeamWar(config) = &c.events.by_code(code).unwrap().config else {
            panic!("{code} is no team war")
        };
        let of = [60, 69, 70, 79, 80, 85].map(|level| config.match_group(level));
        assert_eq!(of, groups, "{code}");
    }
}

#[tokio::test]
async fn crystal_fortress_pays_the_official_experience_by_level() {
    let (_db, c) = content().await;
    let event = c.events.by_code("crystal_fortress_war").unwrap();
    let EventConfig::TeamWar(config) = &event.config else {
        panic!("no team war")
    };
    let experience = |result: MatchResult, level: u8| -> Vec<u32> {
        let gift_group = config.gift_group(level).map(|g| g.get());
        assert!(gift_group.is_some(), "level {level} has no group");
        let key = ResultKey::Match {
            result,
            gift_group,
            difficulty: None,
            gear_score: 0,
        };
        c.events
            .rewards()
            .for_result(event.id, &key)
            .iter()
            .filter(|line| line.item == EXPERIENCE)
            .map(|line| line.amount)
            .collect()
    };
    for (level, win, draw, lose) in [
        (60, 7_000_000, 6_000_000, 5_000_000),
        (69, 7_000_000, 6_000_000, 5_000_000),
        (70, 25_000_000, 15_000_000, 12_000_000),
        (79, 25_000_000, 15_000_000, 12_000_000),
        (80, 50_000_000, 30_000_000, 25_000_000),
        (85, 50_000_000, 30_000_000, 25_000_000),
    ] {
        assert_eq!(experience(MatchResult::Win, level), [win], "{level}");
        assert_eq!(experience(MatchResult::Draw, level), [draw], "{level}");
        assert_eq!(experience(MatchResult::Lose, level), [lose], "{level}");
    }
}

/// K253 (2): the level group of the official list F 31140 and the gear score at the entry decide what a win pays.
#[tokio::test]
async fn inferno_pays_by_level_group_and_gear_score() {
    const ONYX: ItemId = ItemId(385_064_000);
    const ACTION_POINTS: ItemId = ItemId(900_004_000);
    let (_db, c) = content().await;
    let event = c.events.by_code("inferno_temple").unwrap();
    let EventConfig::TeamWar(config) = &event.config else {
        panic!("no team war")
    };
    let win = |level: u8, gear_score: u32| -> Vec<(ItemId, u32)> {
        let key = ResultKey::Match {
            result: MatchResult::Win,
            gift_group: config.gift_group(level).map(|g| g.get()),
            difficulty: None,
            gear_score,
        };
        let lines = c.events.rewards().for_result(event.id, &key);
        lines.iter().map(|line| (line.item, line.amount)).collect()
    };
    let plain = win(84, 4_999);
    assert_eq!(plain.len(), 2, "{plain:?}");
    assert!(plain.contains(&(ONYX, 2)) && plain.contains(&(ACTION_POINTS, 70)));
    // The extra crystal of 5000 to 6000.
    let geared = win(84, 5_500);
    assert_eq!(geared.len(), 3, "{geared:?}");
    assert_eq!(geared[2].1, 1);
    assert_eq!(win(85, 5_500), geared);
    // Every group has a list of its own.
    let groups = [79, 81, 82, 83].map(|level| win(level, 0));
    assert!(groups.iter().all(|lines| !lines.is_empty()));
    assert_eq!((&groups[0], &groups[2]), (&groups[1], &groups[3]));
    assert!(groups[0] != groups[2] && groups[2] != plain);
}

#[tokio::test]
async fn pools_and_places_are_those_of_the_rooms() {
    let (_db, c) = content().await;
    let mut pools = Vec::new();
    for event in c.events.definitions() {
        let pool = c.events.rewards().pool(event.id);
        let draws = event.config.completion_reward_count();
        assert_eq!(pool.is_empty(), draws.is_none(), "{}", event.code);
        if !pool.is_empty() {
            assert_eq!((pool.len(), draws.unwrap().get()), (5, 3), "{}", event.code);
            assert!(pool.iter().all(|p| p.drop_rate == 2000), "{}", event.code);
            pools.push(event.code.as_str());
        }
    }
    assert_eq!(
        pools,
        [
            "snowball_war",
            "deathmatch",
            "inferno_temple",
            "mount_race",
            "crystal_fortress_war"
        ]
    );
    for code in ["deathmatch", "snowball_war", "mount_race"] {
        let event = c.events.by_code(code).unwrap().id;
        for place in 1..=10 {
            let lines = c
                .events
                .rewards()
                .for_result(event, &ResultKey::Placement(place));
            assert_eq!(lines.len(), 1, "{code} place {place}");
        }
        let eleventh = ResultKey::Placement(11);
        assert!(c.events.rewards().for_result(event, &eleventh).is_empty());
    }
}

/// The ten winner rows of Deathmatch in the calendar count their place, not chests; every other row
/// counts 1. Sevenfold is the one calendar event without a row in the reward table.
#[tokio::test]
async fn deathmatch_calendar_counts_are_places() {
    let (_db, c) = content().await;
    let calendar = c.events.calendar_rewards();
    let counts = |code: &str| -> Vec<u32> {
        let event = c.events.by_code(code).unwrap().id;
        let gifts = calendar.for_event(event, CalendarList::Winner);
        assert!(
            gifts
                .iter()
                .all(|g| g.ranks.is_none() && g.chance_basis_points == CERTAIN_BASIS_POINTS)
        );
        gifts.iter().map(|g| g.count).collect()
    };
    assert_eq!(counts("deathmatch"), (1..=10).collect::<Vec<u32>>());
    for code in ["crystal_fortress_war", "blood_valley", "sevenfold"] {
        assert_eq!(counts(code), [1], "{code}");
    }
    let only_calendar: Vec<&str> = c
        .events
        .definitions()
        .filter(|e| !calendar.for_event(e.id, CalendarList::Winner).is_empty())
        .filter(|e| !c.events.rewards().pays(e.id))
        .map(|e| e.code.as_str())
        .collect();
    assert_eq!(only_calendar, ["sevenfold"]);
}

#[tokio::test]
async fn entry_rules_match_the_table() {
    let (_db, c) = content().await;
    let mut rules = Vec::new();
    for event in c.events.definitions() {
        let EventConfig::Dungeon(config) = event.config else {
            continue;
        };
        let entry = match config.entry {
            DungeonEntryRule::Daily(count) => format!("{count} a day"),
            DungeonEntryRule::Key {
                item_id: None,
                price_gold: Some(price_gold),
            } => format!("key for {price_gold}"),
            DungeonEntryRule::Key {
                item_id: Some(item_id),
                price_gold: None,
            } => format!("key {item_id}"),
            DungeonEntryRule::Key { item_id, .. } => panic!("a key number: {item_id:?}"),
        };
        rules.push(format!(
            "{} {}: {entry}, {}",
            event.zone.unwrap().0,
            event.code,
            config.minimum_players
        ));
    }
    assert_eq!(
        rules,
        [
            "8500 svaland_dungeon: 1 a day, 1",
            // K411 (19): two a day (F 16724, F 16764).
            "15000 solo_dungeon: 2 a day, 1",
            // Kaleb's Dungeon Pass (Group), from the quest Kaleb's Trial (F 18270, F 3398).
            "9000 kaleb_dungeon: key 509110002, 8",
            "15500 clan_dungeon: 1 a day, 8",
            "8000 clan_boss: 1 a day, 8",
            "17000 swamp_dungeon: 1 a day, 1",
            "16500 lava_dungeon: key for 15000000, 1",
            "17500 abandoners_cave_dungeon: key for 10000000, 1",
        ]
    );
}

/// `rune_details` is not loaded, because every row holds what a created item has anyway: four locked
/// slots without a value.
#[tokio::test]
async fn pool_rows_hold_locked_rune_slots_only() {
    let (db, _c) = content().await;
    let slots: Vec<String> = sqlx::query_scalar(AssertSqlSafe(
        "SELECT concat_ws(' ', count(*), slot.value ->> 'SlotType', slot.value ->> 'SlotValue') \
         FROM content.event_completion_reward r, jsonb_each(r.rune_details) slot \
         GROUP BY slot.value ->> 'SlotType', slot.value ->> 'SlotValue'"
            .to_owned(),
    ))
    .fetch_all(db.pool())
    .await
    .unwrap();
    assert_eq!(slots, ["100 ERuinType::LOCK 0"]);
}

/// Phase 7 Task 27 (K217): the list of the migration is the captured one, and every gift can be given.
#[tokio::test]
async fn the_sign_in_list_is_the_captured_one_and_every_reward_is_a_known_item() {
    let (_db, c) = content().await;
    assert!(c.gaps().iter().all(|gap| gap.table != "sign_in_event"));
    let event = c.sign_ins.running(0).expect("the seeded event runs");
    assert_eq!((event.id, event.event_hash), (1, 0));
    let csv =
        fs::read_to_string(repository_root().join("docs/phase-7/sign-in-rewards.csv")).unwrap();
    // day,item_id,name,amount,duration,expiration_minutes,item_flag
    let captured: Vec<(i32, i32, i32, i32)> = csv
        .lines()
        .skip(1)
        .map(|line| {
            let cells: Vec<&str> = line.split(',').collect();
            let number = |i: usize| cells[i].parse::<i32>().unwrap();
            (number(1), number(3), number(4), number(5))
        })
        .collect();
    let stored: Vec<(i32, i32, i32, i32)> = event
        .rewards()
        .iter()
        .map(|gift| {
            (
                gift.item.0,
                i32::try_from(gift.count).unwrap(),
                gift.duration,
                gift.unused_expiry_minutes.unwrap(),
            )
        })
        .collect();
    assert_eq!(stored.len(), 28);
    assert_eq!(stored, captured);
}

/// K247 (1) and (2): the prices, prizes and chances the user decided, and that every item can be given: the
/// loader refuses any other.
#[tokio::test]
async fn the_lucky_draw_and_the_spin_board_are_as_decided() {
    const CONTAINER: i32 = 385_166_000;
    const KILL_COIN: i32 = 508_210_007;
    let (_db, c) = content().await;
    let hours: Vec<(i16, Option<u32>)> = c
        .events
        .schedules()
        .iter()
        .filter(|s| s.event == EventId(-7) && s.is_enabled)
        .map(|s| match s.kind {
            ScheduleKind::Daily { start_minute } => (s.number, Some(u32::from(start_minute))),
            _ => (s.number, None),
        })
        .collect();
    let of = |minute: u32| {
        let (number, _) = hours.iter().find(|(_, m)| *m == Some(minute)).unwrap();
        c.lucky_draws.of_schedule(*number).unwrap()
    };
    assert_eq!(hours.len(), 4);
    for (minute, gold, coins, prizes) in [
        (60, 10_000, None, 10),
        // K302 (4): 14:00, not the client's 14:30
        (14 * 60, 10_000, None, 10),
        (19 * 60, 100_000, None, 30),
        (21 * 60, 500_000, Some(50), 70),
    ] {
        let draw = of(minute);
        assert_eq!(draw.price.gold, gold, "{minute}");
        assert_eq!(draw.price.items.get(&ItemId(KILL_COIN)).copied(), coins);
        assert_eq!(draw.prizes.len(), prizes, "{minute}");
        for lines in &draw.prizes {
            let lines: Vec<_> = lines.iter().map(|l| (l.item.0, l.count.get())).collect();
            assert_eq!(lines, [(CONTAINER, 1)]);
        }
        assert_eq!(
            (draw.maximum_tickets_per_player, draw.duration_minutes),
            (10, 60)
        );
    }
    let wheels: Vec<_> = c.spin_board.offered().collect();
    let [wheel] = wheels[..] else {
        panic!("one wheel is on: {wheels:?}")
    };
    assert_eq!(
        (wheel.group_type, wheel.price, wheel.required_level),
        (5, 5_000_000, 80)
    );
    assert_eq!(wheel.daily_spin_limit, Some(50));
    let weights: Vec<u32> = wheel.items.iter().map(|i| i.weight.get()).collect();
    let sum = |range: std::ops::Range<usize>| weights[range].iter().sum::<u32>();
    assert_eq!(
        [sum(0..4), sum(4..9), sum(9..11), sum(11..14)],
        [6_000, 2_500, 1_000, 500]
    );
    assert!(wheel.items.iter().all(|i| i.count.get() == 1));
}

/// The New Year event (`docs/data/new-year-event.md`): nothing of it starts by itself, what misses its spawn
/// group cannot be started either, and the seeded prizes of the snowball mode are the official ones.
#[tokio::test]
async fn new_year_waits_for_the_operator() {
    let (db, c) = content().await;
    let mut startable = Vec::new();
    for code in [
        "christmas",
        "santa_death_valley",
        "santa_narungard",
        "new_year_experience",
        "new_year_battle_points",
        "new_year_gathering",
        "new_year_crafting",
        "snowball_war",
    ] {
        let event = c.events.by_code(code).unwrap();
        startable.push(event.is_enabled);
        assert!(
            c.events
                .schedules()
                .iter()
                .all(|s| s.event != event.id || !s.is_enabled),
            "{code} starts by itself"
        );
    }
    // Narungard's Ayaz Ata has his group since K331 (content 0552): the operator may start him.
    assert_eq!(startable, [true, false, true, true, true, true, true, true]);
    let EventConfig::Seasonal(config) = &c.events.by_code("christmas").unwrap().config else {
        panic!("not seasonal")
    };
    assert_eq!(config.basic_attack_only, [62_002, 62_006]);
    assert_eq!(config.basic_attack_damage, NonZeroU16::new(20));
    assert_eq!(config.gathering_nodes, ["Lv_1_XmasTree_C"]);
    let snowball = c.events.by_code("snowball_war").unwrap().id;
    let hours: Vec<ScheduleKind> = c
        .events
        .schedules()
        .iter()
        .filter(|s| s.event == snowball)
        .map(|s| s.kind)
        .collect();
    assert_eq!(hours, [ScheduleKind::Daily { start_minute: 1140 }]);
    let prizes: Vec<(i32, i32)> = sqlx::query_as(
        "SELECT item_id, amount FROM content.event_completion_reward \
         WHERE event_id = $1 AND minimum_rank IS NOT NULL ORDER BY minimum_rank",
    )
    .bind(snowball.0)
    .fetch_all(db.pool())
    .await
    .unwrap();
    let chest = 385_068_000;
    let present = 385_163_000;
    let mut official = vec![
        (chest, 2),
        (chest, 1),
        (chest, 1),
        (present, 2),
        (present, 2),
    ];
    official.extend([(present, 1); 5]);
    assert_eq!(prizes, official);
}

/// Plan Phase 7 Task 7 (P9-486): one table pays an event, over the seeded tables. An event with completion
/// rows is paid from them; the ones that have calendar gifts as well are pinned, so an import that adds
/// completion rows to an event the calendar pays (and so silently stops its calendar gifts) is reported here.
#[tokio::test]
async fn no_event_pays_from_two_tables() {
    use ro_content::event::PayingTable;

    let (_db, c) = content().await;
    let mut completion = Vec::new();
    let mut calendar = Vec::new();
    let mut in_both = Vec::new();
    for event in c.events.definitions() {
        let has_completion = c.events.rewards().pays(event.id);
        let has_calendar = c.events.has_calendar_gifts(event.id);
        let is_lucky_draw = matches!(event.config, EventConfig::LuckyDraw);
        let code = event.code.as_str();
        match c.events.paying_table(event.id) {
            PayingTable::Completion => {
                assert!(has_completion && !is_lucky_draw, "{code}");
                completion.push(code);
            }
            PayingTable::Calendar => {
                assert!(has_calendar && !has_completion && !is_lucky_draw, "{code}");
                calendar.push(code);
            }
            PayingTable::None => {
                assert!(
                    is_lucky_draw || (!has_completion && !has_calendar),
                    "{code}"
                );
            }
        }
        if has_completion && has_calendar && !is_lucky_draw {
            in_both.push(code);
        }
    }
    // Vacuum guard: the seven room events of the plan and the dungeons pay from the completion rows.
    for code in [
        "crystal_fortress_war",
        "blood_valley",
        "inferno_temple",
        "deathmatch",
        "snowball_war",
        "mount_race",
    ] {
        assert!(completion.contains(&code), "{code} in {completion:?}");
    }
    assert!(completion.len() >= 6, "{completion:?}");
    assert_eq!(calendar, ["sevenfold"]);
    // DT_EventCalender of build 2026-12-04 lists gifts for these three too; their completion rows pay
    // (K69: what the server grants for a room event, e.g. Blood Valley's 2 in the room against 1 in the
    // calendar).
    in_both.sort_unstable();
    assert_eq!(
        in_both,
        ["blood_valley", "crystal_fortress_war", "deathmatch"]
    );
}

/// K390 (3), official guide F 16917: the mount race takes 20 riders, waits 30 s at the gate, ends in the 64 cm
/// finish box of `MountRace_EndPoint`, and its level has the nine race skills, Blink first.
#[tokio::test]
async fn the_mount_race_has_its_rules_and_its_nine_skills() {
    let (_db, c) = content().await;
    let race = c.events.by_code("mount_race").unwrap();
    let EventConfig::MountRace(config) = &race.config else {
        panic!("not a mount race")
    };
    assert_eq!(config.maximum_players.map(NonZeroU8::get), Some(20));
    assert_eq!(config.gate_wait_s.map(NonZeroU16::get), Some(30));
    let finish = config.finish.expect("the finish box");
    assert_eq!(finish.half_extent_cm.map(NonZeroU16::get), [32; 3]);
    assert_eq!(
        config.gift_items.len(),
        8,
        "the race skill items of the check points"
    );
    assert!(config.gift_items.contains(&660_001_110), "Massive Slow");
    // The 12 GiftBox_C of L_MountRace (level export v11), each with the Sphere's 247 cm.
    assert_eq!(config.gift_boxes.len(), 12);
    assert!(config.gift_boxes.iter().all(|b| b.radius_cm.get() == 247));
    assert_eq!(
        config.gift_boxes[0].center_cm,
        [-19_758, -16_918, 221],
        "GiftBox_5"
    );
    let skills = c.events.default_skills("L_MountRace");
    assert_eq!(skills.len(), 9, "{skills:?}");
    assert_eq!(skills[0], ro_content::MagicId(29_960_744), "Blink");
}

/// P11-055, content 0926: the castle's tax balance stops at the 4,000,000,000 gold the official castle window shows
/// (`MaxTaxGoldBalanceValue` of every recorded session, 2026-12-10 to 2026-12-26); the share stays K229 (3)'s.
#[tokio::test]
async fn the_castle_tax_balance_has_the_official_cap() {
    let (_db, c) = content().await;
    let war = c.events.by_code("castle_defence_war").unwrap();
    let EventConfig::CastleWar(config) = &war.config else {
        panic!("not a castle war")
    };
    assert_eq!(
        config.tax_share_percent, 3,
        "vacuum guard: the war's settings"
    );
    assert_eq!(
        config.maximum_tax_balance.map(std::num::NonZeroU64::get),
        Some(4_000_000_000)
    );
}
