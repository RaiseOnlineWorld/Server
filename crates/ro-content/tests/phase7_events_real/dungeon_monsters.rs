//! Every monster a dungeon of the dungeon window spawns can fight (P11, user report 2026-12-30: Land of Despair 15000
//! opened without a monster, every point "without combat values: left out"). Content 0927
//! (`tools/monster-calibration/dungeon_rows.py`) gives each monster of the selectable difficulties the row of
//! `npc_stat.md` section 7 with the level rule r1d (section 11); the generated migrations put the measured EASY values
//! of the official run of 2026-12-26 over them (K357) and the K400 calibration fits the rest.

use std::collections::BTreeMap;
use std::fs;

use ro_content::ValueStatus;
use ro_util::{NpcId, ZoneId};

use super::{content, repository_root};

/// The values `data/official-values/monster-values.csv` stores (status observed or guessed), by monster and column.
fn official() -> BTreeMap<(i32, String), i32> {
    let text =
        fs::read_to_string(repository_root().join("data/official-values/monster-values.csv"))
            .unwrap();
    let written: BTreeMap<(i32, String), i32> = text
        .lines()
        .skip(1)
        .filter_map(|line| {
            let mut cells = line.splitn(5, ',');
            let (npc, column, value, status) =
                (cells.next()?, cells.next()?, cells.next()?, cells.next()?);
            ["observed", "guessed"].contains(&status).then(|| {
                (
                    (npc.parse().unwrap(), column.to_owned()),
                    value.parse().unwrap(),
                )
            })
        })
        .collect();
    // vacuum guard
    assert!(written.len() > 100, "{}", written.len());
    written
}

const LAND_OF_DESPAIR: ZoneId = ZoneId(15_000);
const SOLO_LEVEL: &str = "/Game/Maps/L_SoloDungeon";
/// The points of `L_SoloDungeon` (`closed_zones::PREPARED`) and the difficulties its window offers (DT_DungeonInfoDB:
/// 55-85, 60-85, 65-85, 70-85).
const SOLO_POINTS: usize = 33;
const SOLO_DIFFICULTIES: usize = 4;

#[tokio::test]
async fn every_point_of_land_of_despair_brings_a_monster_that_can_fight() {
    let (_db, c) = content().await;
    let level = &c.zones.default_level(LAND_OF_DESPAIR).unwrap().level_path;
    assert_eq!(level, SOLO_LEVEL);
    let dungeon = c.dungeons.dungeon(LAND_OF_DESPAIR).unwrap();
    let difficulties: Vec<u8> = dungeon
        .difficulties
        .iter()
        .filter(|d| d.level_range.is_some())
        .map(|d| d.index)
        .collect();
    assert_eq!(difficulties.len(), SOLO_DIFFICULTIES);
    let mut points = 0;
    let mut bosses = 0;
    let mut left_out = Vec::new();
    for &difficulty in &difficulties {
        for monster in c.dungeons.monsters(level, difficulty) {
            points += 1;
            bosses += usize::from(monster.is_final_boss);
            if !c.npc_stats.is_combat_ready(monster.npc) {
                left_out.push((difficulty, monster.point.to_string(), monster.npc.0));
            }
        }
    }
    assert_eq!(left_out, Vec::new(), "monsters without combat values");
    // vacuum guard: every point in every difficulty, one final boss each
    assert_eq!(
        (points, bosses),
        (SOLO_POINTS * SOLO_DIFFICULTIES, SOLO_DIFFICULTIES)
    );
}

/// The EASY monsters carry what the official server sent on 2026-12-26 (K357 (9)): level, HP and MP observed, the rest
/// as the generators wrote it; the boss Lizard Dragon 91033 among them.
#[tokio::test]
async fn the_easy_monsters_of_land_of_despair_hold_the_measured_values() {
    let (_db, c) = content().await;
    let official = official();
    let easy = [
        (91_001, 44, 7_011),
        (91_005, 48, 8_999),
        (91_009, 49, 9_304),
        (91_013, 50, 10_416),
        (91_017, 52, 10_732),
        (91_021, 54, 10_990),
        (91_025, 58, 14_084),
        (91_029, 60, 18_718),
        (91_033, 64, 46_085),
    ];
    for (npc, level, health) in easy {
        let s = c.npc_stats.get(NpcId(npc)).unwrap();
        assert_eq!(s.level.unwrap().value, level, "{npc}");
        assert_eq!(s.level.unwrap().status, ValueStatus::Observed, "{npc}");
        assert_eq!(s.maximum_health.unwrap().value, health, "{npc}");
        assert_eq!(
            s.maximum_health.unwrap().status,
            ValueStatus::Observed,
            "{npc}"
        );
        assert_eq!(s.maximum_mana.unwrap().value, 5_492, "{npc}");
        for column in ["damage", "defense", "attack_delay"] {
            assert!(
                official.contains_key(&(npc, column.to_owned())),
                "{npc} {column}: written by a generator"
            );
        }
        assert_eq!(
            s.damage.unwrap().value,
            official[&(npc, "damage".to_owned())],
            "{npc}"
        );
        assert_eq!(
            s.defense.unwrap().value,
            official[&(npc, "defense".to_owned())],
            "{npc}"
        );
    }
    // HARD steps the EASY level of the same slot by five (rule r1d): Ogre 91002, Lizard Dragon 91036 of DEATH
    assert_eq!(
        c.npc_stats.get(NpcId(91_002)).unwrap().level.unwrap().value,
        49
    );
    assert_eq!(
        c.npc_stats.get(NpcId(91_036)).unwrap().level.unwrap().value,
        79
    );
}

/// The same for every dungeon of the window: every monster of a selectable difficulty (dungeon slots, the held
/// 2ndBoss slots, the final bosses and Kaleb's waves) can fight.
#[tokio::test]
async fn every_monster_of_every_dungeon_can_fight() {
    let (_db, c) = content().await;
    let mut points = 0;
    let mut dungeons = 0;
    let mut left_out = Vec::new();
    for dungeon in c.dungeons.iter() {
        let Some(level) = c.zones.default_level(dungeon.zone) else {
            panic!("dungeon {}: no default level", dungeon.zone.0)
        };
        let level = level.level_path.as_str();
        dungeons += 1;
        for difficulty in dungeon
            .difficulties
            .iter()
            .filter(|d| d.level_range.is_some())
        {
            let waves = c
                .dungeons
                .waves(level)
                .into_iter()
                .flat_map(|w| w.of(difficulty.index));
            for monster in c.dungeons.monsters(level, difficulty.index).chain(waves) {
                points += 1;
                if !c.npc_stats.is_combat_ready(monster.npc) {
                    left_out.push((dungeon.zone.0, difficulty.index, monster.npc.0));
                }
            }
        }
    }
    assert_eq!(
        left_out,
        Vec::new(),
        "dungeon monsters without combat values"
    );
    // vacuum guard: the nine dungeons of DT_DungeonInfoDB, Land of Despair's points alone are 132
    assert_eq!(dungeons, 9);
    assert!(points > 500, "{points}");
}

/// K414 (6): a HARD, HELL or DEATH monster of Land of Despair is never weaker than its EASY twin (the EASY monster of
/// the same point): its HP, attack and defence are the twin's measured values times the K400 curve ratio (content
/// 0927), or the fit where the twin's value was only seen.
#[tokio::test]
async fn a_harder_land_of_despair_monster_is_never_weaker_than_its_easy_twin() {
    let (_db, c) = content().await;
    let stats = |npc: NpcId| {
        let s = c.npc_stats.get(npc).unwrap();
        [
            s.maximum_health.unwrap().value,
            s.damage.unwrap().value,
            s.defense.unwrap().value,
        ]
    };
    let mut compared = 0;
    let mut weaker = Vec::new();
    for easy in c.dungeons.monsters(SOLO_LEVEL, 0) {
        let twin = stats(easy.npc);
        for difficulty in 1..u8::try_from(SOLO_DIFFICULTIES).unwrap() {
            let harder = c
                .dungeons
                .monsters(SOLO_LEVEL, difficulty)
                .find(|m| m.point == easy.point)
                .unwrap();
            for (column, (value, easy_value)) in ["HP", "attack", "defence"]
                .into_iter()
                .zip(stats(harder.npc).into_iter().zip(twin))
            {
                compared += 1;
                if value < easy_value {
                    weaker.push(format!(
                        "{} {}: {column} {value} < {easy_value} of {}",
                        easy.point, harder.npc.0, easy.npc.0
                    ));
                }
            }
        }
    }
    assert_eq!(weaker, Vec::<String>::new());
    // vacuum guard: 33 points x 3 harder difficulties x 3 values
    assert_eq!(compared, SOLO_POINTS * 3 * 3);
}

/// RE A1: Kaleb's final boss slot `1Goblinler` is switched off in the level, yet it loads as the final boss of each
/// selectable difficulty (the room force-spawns it once the `2ndBoss2` stage is cleared), after the two held slots,
/// and its monster can fight (content 0927).
#[tokio::test]
async fn kalebs_switched_off_final_boss_loads_and_can_fight() {
    let (_db, c) = content().await;
    let kaleb = c.dungeons.dungeon(ZoneId(9_000)).unwrap();
    let level = c
        .zones
        .default_level(ZoneId(9_000))
        .unwrap()
        .level_path
        .as_str();
    let mut bosses = Vec::new();
    for difficulty in kaleb
        .difficulties
        .iter()
        .filter(|d| d.level_range.is_some())
    {
        let monsters: Vec<_> = c.dungeons.monsters(level, difficulty.index).collect();
        let held: Vec<&str> = monsters
            .iter()
            .filter(|m| m.is_held)
            .map(|m| m.point.slot_object_name.as_str())
            .collect();
        assert_eq!(
            held,
            ["2ndBoss", "2ndBoss2"],
            "difficulty {}",
            difficulty.index
        );
        for boss in monsters.iter().filter(|m| m.is_final_boss) {
            assert!(!boss.is_held);
            assert!(c.npc_stats.is_combat_ready(boss.npc), "{}", boss.npc.0);
            bosses.push((
                difficulty.index,
                boss.point.slot_object_name.clone(),
                boss.npc.0,
            ));
        }
    }
    // vacuum guard: the two difficulties the window offers (80-85, 85-85), one final boss each
    assert_eq!(
        bosses,
        [
            (0, "1Goblinler".to_owned(), 95_301),
            (1, "1Goblinler".to_owned(), 95_302)
        ]
    );
}
