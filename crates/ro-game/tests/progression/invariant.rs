//! The skill and stat point rules of K184 (`docs/phase-4/skill-points.md` §7, items 1–3, 5 and 8;
//! the bodies `0x1457C24B0` and `0x145777380`, `docs/phase-4/re-skill-points.md`): the totals at the
//! listed levels, the captured anchors, the 48 death-match presets, the load-time check and repair,
//! and the spend gates of the "+" button's body.

use ro_content::PlayerClass;
use ro_game::player::Stats;
use ro_game::progression::points::{
    PointRefusal, SkillResetCode, category_limit_of, class_base_stats, free_skill_points,
    free_stat_points, spend_skill,
};
use ro_game::progression::repair::{PointsCheck, StoredPoints, repair, skill_check, stat_check};
use ro_protocol::enums::SkillPointCategory;

use crate::ports::player_at;

/// `LevelCap` (K139).
const LEVEL_CAP: i64 = 85;

/// The eleven entries of free points `free` and the trees 5 … 8.
fn tree(free: i32, cat1: i32, cat2: i32, cat3: i32, master: i32) -> [i32; 11] {
    [free, 0, 0, 0, 0, cat1, cat2, cat3, master, 0, 0]
}

fn stats(s: [i32; 5]) -> Stats {
    Stats {
        strength: s[0],
        stamina: s[1],
        dexterity: s[2],
        intelligence: s[3],
        charisma: s[4],
    }
}

/// §7 item 1: the totals `2·L − 18` from level 10.
#[test]
fn the_skill_point_totals_of_the_listed_levels() {
    let levels = [9, 10, 11, 60, 61, 80, 82, 85];
    let totals: Vec<u8> = levels.iter().map(|l| free_skill_points(*l)).collect();
    assert_eq!(totals, [0, 2, 4, 102, 104, 142, 146, 152]);
    // Vacuum guard: level 80 has points (the dev characters showed 0).
    assert_eq!(free_skill_points(80), 142);
    // The stat totals of the same levels (3·L + 7 to 60, 5·L − 113 above).
    let stat_totals: Vec<i32> = levels.iter().map(|l| free_stat_points(*l)).collect();
    assert_eq!(stat_totals, [34, 37, 40, 187, 192, 287, 297, 312]);
}

/// §7 item 2: the official characters' stored entries hold their level's total.
#[test]
fn the_captured_characters_hold_their_level_total() {
    // The observation Priest, level 82: free 6; 60, 68, 2, 10 (sum 146).
    assert_eq!(
        skill_check(82, &tree(6, 60, 68, 2, 10)),
        PointsCheck::Consistent
    );
    // P57, level 57: 0; 40, 56 (sum 96).
    assert_eq!(
        skill_check(57, &tree(0, 40, 56, 0, 0)),
        PointsCheck::Consistent
    );
    // Vacuum guard: one point more or less is broken.
    assert!(skill_check(82, &tree(7, 60, 68, 2, 10)).is_broken());
    assert!(skill_check(57, &tree(0, 40, 55, 0, 0)).is_broken());
}

/// `content.deathmatch_character_data` (build 2026-12-04, `live_ram_DMCharacterData.jsonl`, 48
/// rows): event, job, level, `Skill_Point0` … `Skill_Point10`, STR STA DEX INT CHA.
type DeathMatchRow = (i32, i32, i32, [i32; 11], [i32; 5]);
const DEATH_MATCH: [DeathMatchRow; 48] = [
    (
        1,
        1001,
        85,
        [0, 0, 0, 0, 0, 85, 50, 0, 17, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        1,
        1003,
        85,
        [0, 0, 0, 0, 0, 52, 85, 0, 15, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        1,
        2001,
        85,
        [0, 0, 0, 0, 0, 0, 85, 52, 15, 0, 0],
        [60, 182, 255, 55, 50],
    ),
    (
        1,
        1002,
        85,
        [0, 0, 0, 0, 0, 0, 50, 85, 17, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        1,
        2002,
        85,
        [0, 0, 0, 0, 0, 85, 0, 52, 15, 0, 0],
        [60, 182, 255, 55, 50],
    ),
    (
        1,
        4001,
        85,
        [0, 0, 0, 0, 0, 57, 0, 75, 20, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        1,
        4002,
        85,
        [0, 0, 0, 0, 0, 85, 0, 42, 25, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        1,
        4004,
        85,
        [0, 0, 0, 0, 0, 55, 77, 0, 20, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        0,
        4005,
        85,
        [0, 0, 0, 0, 0, 60, 0, 80, 12, 0, 0],
        [108, 215, 55, 174, 50],
    ),
    (
        0,
        4006,
        85,
        [0, 0, 0, 0, 0, 85, 57, 0, 10, 0, 0],
        [108, 215, 55, 174, 50],
    ),
    (
        0,
        4007,
        85,
        [0, 0, 0, 0, 0, 60, 80, 0, 12, 0, 0],
        [108, 215, 55, 174, 50],
    ),
    (
        1,
        3001,
        85,
        [0, 0, 0, 0, 0, 85, 42, 0, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        1,
        3002,
        85,
        [0, 0, 0, 0, 0, 0, 42, 85, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        1,
        3003,
        85,
        [0, 0, 0, 0, 0, 0, 85, 42, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        1,
        3004,
        85,
        [0, 0, 0, 0, 0, 85, 42, 0, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
    (
        1,
        3005,
        85,
        [0, 0, 0, 0, 0, 0, 42, 85, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
    (
        1,
        3006,
        85,
        [0, 0, 0, 0, 0, 0, 85, 42, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
    (
        2,
        1001,
        65,
        [0, 0, 0, 0, 0, 64, 43, 0, 5, 0, 0],
        [255, 97, 60, 50, 40],
    ),
    (
        2,
        1003,
        65,
        [0, 0, 0, 0, 0, 43, 64, 0, 5, 0, 0],
        [255, 97, 60, 50, 40],
    ),
    (
        2,
        2001,
        65,
        [0, 0, 0, 0, 0, 0, 64, 43, 5, 0, 0],
        [60, 96, 241, 55, 50],
    ),
    (
        2,
        1002,
        65,
        [0, 0, 0, 0, 0, 0, 47, 60, 5, 0, 0],
        [255, 97, 60, 50, 40],
    ),
    (
        2,
        2002,
        65,
        [0, 0, 0, 0, 0, 64, 0, 43, 5, 0, 0],
        [60, 96, 241, 55, 50],
    ),
    (
        2,
        4001,
        65,
        [0, 0, 0, 0, 0, 43, 0, 64, 5, 0, 0],
        [255, 67, 55, 75, 50],
    ),
    (
        2,
        4002,
        65,
        [0, 0, 0, 0, 0, 60, 0, 47, 5, 0, 0],
        [255, 67, 55, 75, 50],
    ),
    (
        2,
        4004,
        65,
        [0, 0, 0, 0, 0, 45, 60, 2, 5, 0, 0],
        [255, 67, 55, 75, 50],
    ),
    (
        0,
        4005,
        65,
        [0, 0, 0, 0, 0, 43, 0, 64, 5, 0, 0],
        [102, 135, 55, 160, 50],
    ),
    (
        0,
        4006,
        65,
        [0, 0, 0, 0, 0, 60, 0, 47, 5, 0, 0],
        [102, 135, 55, 160, 50],
    ),
    (
        0,
        4007,
        65,
        [0, 0, 0, 0, 0, 45, 60, 2, 5, 0, 0],
        [102, 135, 55, 160, 50],
    ),
    (
        2,
        3001,
        65,
        [0, 0, 0, 0, 0, 65, 42, 0, 5, 0, 0],
        [50, 40, 50, 136, 226],
    ),
    (
        2,
        3002,
        65,
        [0, 0, 0, 0, 0, 0, 42, 65, 5, 0, 0],
        [50, 40, 50, 136, 226],
    ),
    (
        2,
        3003,
        65,
        [0, 0, 0, 0, 0, 0, 65, 42, 5, 0, 0],
        [50, 40, 50, 136, 226],
    ),
    (
        2,
        3004,
        65,
        [0, 0, 0, 0, 0, 65, 42, 0, 5, 0, 0],
        [50, 134, 50, 144, 124],
    ),
    (
        2,
        3005,
        65,
        [0, 0, 0, 0, 0, 0, 42, 65, 5, 0, 0],
        [50, 134, 50, 144, 124],
    ),
    (
        2,
        3006,
        65,
        [0, 0, 0, 0, 0, 0, 65, 42, 5, 0, 0],
        [50, 134, 50, 144, 124],
    ),
    (
        3,
        1001,
        85,
        [0, 0, 0, 0, 0, 85, 50, 0, 17, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        3,
        1003,
        85,
        [0, 0, 0, 0, 0, 52, 85, 0, 15, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        3,
        2001,
        85,
        [0, 0, 0, 0, 0, 0, 85, 52, 15, 0, 0],
        [60, 182, 255, 55, 50],
    ),
    (
        3,
        1002,
        85,
        [0, 0, 0, 0, 0, 0, 50, 85, 17, 0, 0],
        [255, 197, 60, 50, 40],
    ),
    (
        3,
        2002,
        85,
        [0, 0, 0, 0, 0, 85, 0, 52, 15, 0, 0],
        [60, 182, 255, 55, 50],
    ),
    (
        3,
        4001,
        85,
        [0, 0, 0, 0, 0, 57, 0, 75, 20, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        3,
        4002,
        85,
        [0, 0, 0, 0, 0, 85, 0, 42, 25, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        3,
        4004,
        85,
        [0, 0, 0, 0, 0, 55, 77, 0, 20, 0, 0],
        [255, 167, 55, 75, 50],
    ),
    (
        3,
        3001,
        85,
        [0, 0, 0, 0, 0, 85, 42, 0, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        3,
        3002,
        85,
        [0, 0, 0, 0, 0, 0, 42, 85, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        3,
        3003,
        85,
        [0, 0, 0, 0, 0, 0, 85, 42, 25, 0, 0],
        [50, 107, 50, 140, 255],
    ),
    (
        3,
        3004,
        85,
        [0, 0, 0, 0, 0, 85, 42, 0, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
    (
        3,
        3005,
        85,
        [0, 0, 0, 0, 0, 0, 42, 85, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
    (
        3,
        3006,
        85,
        [0, 0, 0, 0, 0, 0, 85, 42, 25, 0, 0],
        [96, 156, 50, 154, 146],
    ),
];

/// §7 item 3: every death-match preset holds its level's skill and stat totals, its trees hold at
/// most the level and its master tree at most `min(LevelCap − 60, level − 60)`.
#[test]
fn the_death_match_presets_obey_the_invariants_and_the_limits() {
    assert_eq!(DEATH_MATCH.len(), 48, "vacuum guard: the 48 rows");
    let mut levels = std::collections::BTreeSet::new();
    for (event, job, level, skill, stat) in DEATH_MATCH {
        let row = format!("event {event} job {job} level {level}");
        levels.insert(level);
        assert_eq!(skill_check(level, &skill), PointsCheck::Consistent, "{row}");
        // No free stat point is stored: the five stats spend the level's whole total.
        assert_eq!(
            stat_check(level, PlayerClass::Warlord, &stats(stat), 0),
            PointsCheck::Consistent,
            "{row}"
        );
        for category in [
            SkillPointCategory::SkillPointCat1,
            SkillPointCategory::SkillPointCat2,
            SkillPointCategory::SkillPointCat3,
            SkillPointCategory::SkillPointMaster,
        ] {
            let limit =
                category_limit_of(PlayerClass::Warlord, level, category, LEVEL_CAP).unwrap();
            let held = skill[usize::from(u8::from(category))];
            assert!(held <= limit, "{row}: {category:?} {held} > {limit}");
        }
    }
    assert_eq!(levels.into_iter().collect::<Vec<_>>(), [65, 85]);
}

/// §7 item 8: a level-80 row with every entry 0 and the level-1 stat points loads as the reset
/// values: free 142, trees 0, free stat points 287 with the class's base stats.
#[test]
fn a_broken_row_is_repaired_to_the_reset_values() {
    let warrior = class_base_stats(PlayerClass::Warlord).unwrap();
    let stored = StoredPoints {
        stats: warrior,
        stat_points: 10,
        skill_points: [0; 11],
    };
    let r = repair(80, PlayerClass::Warlord, LEVEL_CAP, stored);
    assert_eq!(
        r.skill,
        PointsCheck::Broken {
            held: 0,
            expected: 142
        }
    );
    assert_eq!(
        r.stat,
        PointsCheck::Broken {
            held: 10,
            expected: 287
        }
    );
    assert_eq!(r.points.skill_points, tree(142, 0, 0, 0, 0));
    assert_eq!(r.points.stat_points, 287);
    assert_eq!(r.points.stats, warrior);

    // A Protean class-206 (Knight) row and a Lunaskar class-108 (Bounty Hunter) row, as the two
    // test characters: each gets its own class's base block.
    for class in [PlayerClass::ProteanKnight, PlayerClass::BountyHunter] {
        let base = class_base_stats(class).unwrap();
        let r = repair(
            80,
            class,
            LEVEL_CAP,
            StoredPoints {
                stats: stats([100, 100, 100, 100, 100]),
                stat_points: 10,
                skill_points: [0; 11],
            },
        );
        assert_eq!(r.points.stats, base, "{class:?}");
        assert_eq!(r.points.stat_points, 287, "{class:?}");
        assert_eq!(r.points.skill_points[0], 142, "{class:?}");
    }
}

/// §7 item 8: a consistent row loads unchanged, the stat side checked by the sum only (a mage's
/// creation spread differs from the reset's base block).
#[test]
fn a_consistent_row_is_kept() {
    let priest = StoredPoints {
        // The priest base 50 60 55 75 50 (290) plus 291 spent: 297 − 6 free.
        stats: stats([50, 210, 55, 216, 50]),
        stat_points: 6,
        skill_points: tree(6, 60, 68, 2, 10),
    };
    let spent: i32 = [50, 210, 55, 216, 50].iter().sum::<i32>() - 290;
    assert_eq!(spent + 6, free_stat_points(82), "the fixture is consistent");
    let r = repair(82, PlayerClass::Paladin, LEVEL_CAP, priest);
    assert_eq!(
        (r.skill, r.stat),
        (PointsCheck::Consistent, PointsCheck::Consistent)
    );
    assert_eq!(r.points, priest);
    // A new mage: 50 40 50 75 75 and 10 free points at level 1.
    let mage = StoredPoints {
        stats: stats([50, 40, 50, 75, 75]),
        stat_points: 10,
        skill_points: [0; 11],
    };
    let r = repair(1, PlayerClass::Archmage, LEVEL_CAP, mage);
    assert_eq!(r.points, mage);
    assert_eq!(r.stat, PointsCheck::Consistent);
}

/// §7 item 8: entries outside the four trees, a negative entry, a stat above 255 or a negative free
/// stat point are broken even when the sums match.
#[test]
fn out_of_range_entries_are_repaired() {
    for index in [1, 2, 3, 4, 9, 10] {
        let mut entries = tree(141, 0, 0, 0, 0);
        entries[index] = 1;
        assert!(skill_check(80, &entries).is_broken(), "entry {index}");
        let r = repair(
            80,
            PlayerClass::Warlord,
            LEVEL_CAP,
            StoredPoints {
                stats: class_base_stats(PlayerClass::Warlord).unwrap(),
                stat_points: 287,
                skill_points: entries,
            },
        );
        assert_eq!(
            r.points.skill_points,
            tree(142, 0, 0, 0, 0),
            "entry {index}"
        );
        assert_eq!(
            r.stat,
            PointsCheck::Consistent,
            "the stat side is untouched"
        );
    }
    assert!(skill_check(80, &tree(144, -2, 0, 0, 0)).is_broken());
    assert!(skill_check(80, &tree(-1, 143, 0, 0, 0)).is_broken());
    let base = [70, 70, 60, 50, 40];
    assert!(stat_check(80, PlayerClass::Warlord, &stats([256, 70, 60, 50, 40]), 101).is_broken());
    assert!(stat_check(80, PlayerClass::Warlord, &stats([70, 70, 60, 50, 41]), -1).is_broken());
    // Mutation guard on the stat sum: one point more or less is broken, the exact sum is not.
    assert_eq!(
        stat_check(80, PlayerClass::Warlord, &stats(base), 287),
        PointsCheck::Consistent
    );
    assert!(stat_check(80, PlayerClass::Warlord, &stats(base), 286).is_broken());
    assert!(stat_check(80, PlayerClass::Warlord, &stats(base), 288).is_broken());
    // Below level 10 the skill total is 0: one stored point is broken.
    assert_eq!(skill_check(9, &[0; 11]), PointsCheck::Consistent);
    assert!(skill_check(9, &tree(1, 0, 0, 0, 0)).is_broken());
    // A level outside the u8 formula is not checked.
    assert_eq!(skill_check(300, &[0; 11]), PointsCheck::OutsideFormula);
}

/// Review M-1: a level above `LevelCap` is outside the formulas and left as it is: the client's
/// `u8` doubling wraps from level 128 (`free_skill_points(128)` is 238, not 2·128 − 18), so no total
/// exists to repair the row to. The cap itself is checked.
#[test]
fn a_level_above_the_cap_is_not_repaired() {
    let stored = StoredPoints {
        stats: stats([100, 100, 100, 100, 100]),
        stat_points: 0,
        skill_points: tree(5, 1, 0, 0, 0),
    };
    for level in [86, 128, 200, 255, 300, -1] {
        let r = repair(level, PlayerClass::Warlord, LEVEL_CAP, stored);
        assert_eq!(r.points, stored, "level {level}");
        assert_eq!(
            (r.skill, r.stat),
            (PointsCheck::OutsideFormula, PointsCheck::OutsideFormula),
            "level {level}"
        );
    }
    assert_eq!(free_skill_points(128), 238, "the wrap the guard avoids");
    // At the cap the row is checked and repaired.
    let r = repair(85, PlayerClass::Warlord, LEVEL_CAP, stored);
    assert_eq!(r.points.skill_points, tree(152, 0, 0, 0, 0));
    assert_eq!(r.points.stat_points, 312);
    // A raised cap lets level 86 through.
    let r = repair(86, PlayerClass::Warlord, 100, stored);
    assert_eq!(r.points.skill_points, tree(154, 0, 0, 0, 0));
}

/// §7 item 5: the gates of `0x1457C24B0` on a level-80 Warlord with 142 free points.
#[test]
fn the_spend_gates_follow_the_plus_button_body() {
    let mut p = player_at(80, 0);
    p.class = PlayerClass::Warlord;
    p.skill_points = tree(142, 0, 0, 0, 0);
    let spend = spend_skill(&p, 5, LEVEL_CAP, false).unwrap();
    assert_eq!((spend.points, spend.free), (1, 141));
    // Not a tree: no answer (a violation).
    for code in [0, 1, 4, 9, 10, 255] {
        assert_eq!(
            spend_skill(&p, code, LEVEL_CAP, false),
            Err(PointRefusal::UnknownCategory(code)),
            "{code}"
        );
    }
    // A death match or a snow war: refused.
    assert_eq!(
        spend_skill(&p, 5, LEVEL_CAP, true),
        Err(PointRefusal::SpecialMode)
    );
    // A tree at the level is full; one below takes the point.
    p.skill_points = tree(62, 80, 0, 0, 0);
    assert_eq!(
        spend_skill(&p, 5, LEVEL_CAP, false),
        Err(PointRefusal::CategoryFull)
    );
    p.skill_points = tree(63, 79, 0, 0, 0);
    assert_eq!(spend_skill(&p, 5, LEVEL_CAP, false).unwrap().points, 80);
    // The master tree: min(85 − 60, 80 − 60) = 20 at level 80.
    p.skill_points = tree(122, 0, 0, 0, 20);
    assert_eq!(
        spend_skill(&p, 8, LEVEL_CAP, false),
        Err(PointRefusal::CategoryFull)
    );
    p.skill_points = tree(123, 0, 0, 0, 19);
    assert_eq!(spend_skill(&p, 8, LEVEL_CAP, false).unwrap().points, 20);
    // At level 60 the master tree takes nothing; at 61 one point.
    p.level = 60;
    p.skill_points = tree(102, 0, 0, 0, 0);
    assert_eq!(
        spend_skill(&p, 8, LEVEL_CAP, false),
        Err(PointRefusal::CategoryFull)
    );
    p.level = 61;
    p.skill_points = tree(104, 0, 0, 0, 0);
    assert_eq!(spend_skill(&p, 8, LEVEL_CAP, false).unwrap().points, 1);
    p.skill_points = tree(103, 0, 0, 0, 1);
    assert_eq!(
        spend_skill(&p, 8, LEVEL_CAP, false),
        Err(PointRefusal::CategoryFull)
    );
    // The cap side of the master limit: LevelCap 70 holds the tree at 10 at level 80.
    p.level = 80;
    p.skill_points = tree(132, 0, 0, 0, 10);
    assert_eq!(
        spend_skill(&p, 8, 70, false),
        Err(PointRefusal::CategoryFull)
    );
    p.skill_points = tree(133, 0, 0, 0, 9);
    assert_eq!(spend_skill(&p, 8, 70, false).unwrap().points, 10);
    // No free point.
    p.skill_points = tree(0, 80, 62, 0, 0);
    assert_eq!(
        spend_skill(&p, 6, LEVEL_CAP, false),
        Err(PointRefusal::NoFreePoint)
    );
    // The master tree only for class % 100 in 6, 8, 10, 12: every master class passes, every
    // first-job class is closed.
    p.skill_points = tree(142, 0, 0, 0, 0);
    for class in [
        PlayerClass::Warlord,
        PlayerClass::BountyHunter,
        PlayerClass::Archmage,
        PlayerClass::Paladin,
        PlayerClass::ProteanKnight,
        PlayerClass::ProteanPaladin,
    ] {
        p.class = class;
        assert!(spend_skill(&p, 8, LEVEL_CAP, false).is_ok(), "{class:?}");
    }
    for class in [
        PlayerClass::Warrior,
        PlayerClass::Rogue,
        PlayerClass::Magician,
        PlayerClass::Priest,
        PlayerClass::ProteanWarriorNormal,
    ] {
        p.class = class;
        assert_eq!(
            spend_skill(&p, 8, LEVEL_CAP, false),
            Err(PointRefusal::CategoryClosed),
            "{class:?}"
        );
        assert!(
            spend_skill(&p, 7, LEVEL_CAP, false).is_ok(),
            "{class:?} has its trees"
        );
    }
    // A base class (class % 100 in 1 … 4) has no tree.
    for class in [
        PlayerClass::LunaskarWarrior,
        PlayerClass::LunaskarRogue,
        PlayerClass::LunaskarMage,
        PlayerClass::ProteanPriest,
    ] {
        p.class = class;
        for code in 5..=8 {
            assert_eq!(
                spend_skill(&p, code, LEVEL_CAP, false),
                Err(PointRefusal::CategoryClosed),
                "{class:?} {code}"
            );
        }
    }
}

/// The skill reset's codes (`0x145777380`).
#[test]
fn the_skill_reset_codes_are_the_body_values() {
    let codes: Vec<u8> = [
        SkillResetCode::Done,
        SkillResetCode::BelowSkillLevel,
        SkillResetCode::NothingToReset,
        SkillResetCode::PaymentRefused,
        SkillResetCode::Disabled,
    ]
    .iter()
    .map(|c| c.code())
    .collect();
    assert_eq!(codes, [0, 1, 2, 3, 4]);
}
