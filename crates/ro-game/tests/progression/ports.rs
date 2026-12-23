//! The ports of the client's bodies (`fpl` §1.2, §1.4, §3) against the specification's vectors.

use ro_content::{DropLevelLimit, NpcStat, PlayerClass, Stat, ValueStatus};
use ro_game::player::Stats;
use ro_game::progression::points::{
    ResetCheck, ResetCode, class_base_stats, free_skill_points, free_stat_points, reset_cost,
    stat_reset_gate,
};
use ro_game::progression::{exp, level};
use ro_util::{Exp, Gold, NpcId};

use crate::{AWAKE_1, common, max_exp, with_levels};

fn stat<T>(value: T) -> Option<Stat<T>> {
    Some(Stat {
        value,
        status: ValueStatus::Guessed,
    })
}

/// A monster row of level 82, as most players here (no cut by the level difference), with `experience`
/// and the drop-level column `drop_level` (absent: `None`).
pub fn monster(experience: f32, drop_level: Option<i32>) -> NpcStat {
    NpcStat {
        level: stat(82),
        experience: stat(experience),
        maximum_experience_drop_level: drop_level.map(|v| Stat {
            value: DropLevelLimit::from_stored(v),
            status: ValueStatus::Guessed,
        }),
        ..NpcStat::empty(NpcId(16_480))
    }
}

/// A warrior of `level` with `exp`.
pub fn player_at(level: i32, exp: i64) -> ro_game::player::Player {
    let mut p = common::player(&common::warrior_row(), 1);
    p.level = level;
    p.exp = Exp(exp);
    p
}

#[test]
fn free_stat_points_match_the_captured_anchors() {
    // fpl §3.1: P57 and P82 (both class 112), then the specification's vectors.
    assert_eq!(free_stat_points(57), 178);
    assert_eq!(free_stat_points(82), 297);
    for (level, points) in [(1, 10), (10, 37), (60, 187), (61, 192), (85, 312)] {
        assert_eq!(free_stat_points(level), points, "level {level}");
    }
}

#[test]
fn free_skill_points_follow_the_client() {
    // fpl §3.2: 0 below level 10, then 2 per level.
    for level in [0, 1, 5, 9] {
        assert_eq!(free_skill_points(level), 0, "level {level}");
    }
    for (level, points) in [(10, 2), (57, 96), (82, 146), (85, 152)] {
        assert_eq!(free_skill_points(level), points, "level {level}");
    }
}

#[test]
fn reset_sets_the_class_category_stats() {
    let stats = |s: [i32; 5]| Stats {
        strength: s[0],
        stamina: s[1],
        dexterity: s[2],
        intelligence: s[3],
        charisma: s[4],
    };
    // fpl §3.1, by class category (class % 100).
    for (class, expected) in [
        (PlayerClass::LunaskarWarrior, [70, 70, 60, 50, 40]),
        (PlayerClass::Warlord, [70, 70, 60, 50, 40]),
        (PlayerClass::ProteanKnight, [70, 70, 60, 50, 40]),
        (PlayerClass::Rogue, [60, 55, 70, 55, 50]),
        (PlayerClass::BountyHunter, [60, 55, 70, 55, 50]),
        (PlayerClass::Magician, [50, 40, 50, 80, 70]),
        (PlayerClass::ProteanArchmage, [50, 40, 50, 80, 70]),
        (PlayerClass::Priest, [50, 60, 55, 75, 50]),
        (PlayerClass::Paladin, [50, 60, 55, 75, 50]),
    ] {
        let base = class_base_stats(class).unwrap();
        assert_eq!(base, stats(expected), "{class:?}");
        let sum = base.strength + base.stamina + base.dexterity + base.intelligence + base.charisma;
        assert_eq!(sum, 290);
    }
    // P57's untouched stats are the priest values exactly (fpl §3.1 table).
    let priest = class_base_stats(PlayerClass::Paladin).unwrap();
    assert_eq!(
        (priest.dexterity, priest.intelligence, priest.charisma),
        (55, 75, 50)
    );
}

#[test]
fn reset_gates_answer_the_client_codes() {
    let open = ResetCheck {
        disabled: false,
        worn_requires_stats: false,
        level: 85,
        level_cap: 85,
    };
    assert_eq!(stat_reset_gate(open), Ok(()));
    // The body's order: disabled (5) before the items (1) before the level (2).
    let all = ResetCheck {
        disabled: true,
        worn_requires_stats: true,
        level: 86,
        ..open
    };
    assert_eq!(stat_reset_gate(all), Err(ResetCode::Disabled));
    let items_and_level = ResetCheck {
        disabled: false,
        ..all
    };
    assert_eq!(
        stat_reset_gate(items_and_level),
        Err(ResetCode::RequiredStats)
    );
    let level = ResetCheck {
        worn_requires_stats: false,
        ..items_and_level
    };
    assert_eq!(stat_reset_gate(level), Err(ResetCode::AboveLevelCap));
    // The level gate reads the setting: a raised cap lets level 86 through.
    assert_eq!(
        stat_reset_gate(ResetCheck {
            level_cap: 100,
            ..level
        }),
        Ok(())
    );
    let codes: Vec<u8> = [
        ResetCode::Done,
        ResetCode::RequiredStats,
        ResetCode::AboveLevelCap,
        ResetCode::PaymentRefused,
        ResetCode::Disabled,
    ]
    .iter()
    .map(|c| c.code())
    .collect();
    assert_eq!(codes, [0, 1, 2, 4, 5]);
}

#[test]
fn reset_cost_matches_the_client_form() {
    // fpl §3.3. The specification computed these with a double `pow`; the port uses `f32::powf`
    // as the body does, and these are its results (they agree with the specification's here).
    for (level, cost) in [
        (1, 0),
        (44, 0),
        (45, 3_661_745),
        (59, 8_712_335),
        (60, 14_709_981),
        (82, 39_969_844),
    ] {
        assert_eq!(reset_cost(level, false), Gold(cost), "level {level}");
    }
    // A premium with a free redistribution: nothing (D-9: none in Phase 3, the branch is built).
    assert_eq!(reset_cost(82, true), Gold(0));
}

#[test]
fn level_maximum_follows_init_max_exp_value() {
    let content = with_levels(common::content_builder(common::dorion()))
        .build()
        .unwrap();
    let levels = &content.levels;
    let cap = 85;
    // fpl §1.4 worked examples.
    assert_eq!(levels.maximum_experience(57, 0, cap), Some(Exp(53_177_947)));
    assert_eq!(
        levels.maximum_experience(82, 0, cap),
        Some(Exp(5_532_899_200))
    );
    assert_eq!(
        levels.maximum_experience(85, 0, cap),
        Some(Exp(7_987_211_031))
    );
    assert_eq!(levels.maximum_experience(85, 1, cap), Some(Exp(AWAKE_1)));
    assert_eq!(AWAKE_1, 8_865_804_244);
    // The awake row is read only at the cap: below it the level's row.
    assert_eq!(
        levels.maximum_experience(84, 1, cap),
        Some(Exp(max_exp(84)))
    );
    // A missing awake row falls back to the level's row.
    assert_eq!(
        levels.maximum_experience(85, 2, cap),
        Some(Exp(7_987_211_031))
    );
}

#[test]
fn experience_eligibility_follows_the_kept_gates() {
    let harpie = monster(4692.0, None);
    let p82 = player_at(82, 0);
    assert!(exp::eligible(&p82, &harpie, 100, 100, 1.0));
    // The damage and the total must be positive.
    assert!(!exp::eligible(&p82, &harpie, 0, 100, 1.0));
    assert!(!exp::eligible(&p82, &harpie, 100, 0, 1.0));
    // A solo player within 50.0 m (the constant of RecvUserExpServer).
    assert!(exp::eligible(&p82, &harpie, 100, 100, 50.0));
    assert!(!exp::eligible(&p82, &harpie, 100, 100, 50.01));
    assert!(!exp::eligible(&p82, &harpie, 100, 100, f32::NAN));
    // The drop-level column: a level-82 player above it gets nothing (Poisonous Rock), at it or
    // below it, or with the column below 1, it does.
    let rock = monster(4692.0, Some(81));
    assert!(!exp::eligible(&p82, &rock, 100, 100, 1.0));
    assert!(exp::eligible(
        &p82,
        &monster(4692.0, Some(82)),
        100,
        100,
        1.0
    ));
    assert!(exp::eligible(
        &p82,
        &monster(4692.0, Some(0)),
        100,
        100,
        1.0
    ));
    // A monster with no experience, loyalty or action points rewards nothing.
    assert!(!exp::eligible(&p82, &monster(0.0, None), 100, 100, 1.0));
    let loyal = NpcStat {
        loyalty: stat(3.0),
        ..monster(0.0, None)
    };
    assert!(exp::eligible(&p82, &loyal, 100, 100, 1.0));
    // The dead get nothing.
    let mut dead = player_at(82, 0);
    dead.unit.life = ro_game::unit::Life::Dead {
        since: std::time::Instant::now(),
    };
    assert!(!exp::eligible(&dead, &harpie, 100, 100, 1.0));
}

#[test]
fn kill_experience_is_the_truncated_value_shared_by_damage() {
    let harpie = monster(4692.0, None);
    assert_eq!(exp::npc_experience(&harpie), 4692);
    assert_eq!(exp::npc_experience(&monster(11_956.9, None)), 11_956);
    assert_eq!(exp::npc_experience(&monster(f32::NAN, None)), 0);
    assert_eq!(exp::npc_experience(&monster(3.0e10, None)), 0);
    // A solo killer takes it whole; two damagers in proportion (D-4 point 1), truncated.
    assert_eq!(exp::for_kill(&harpie, 16_480, 16_480), Exp(4692));
    assert_eq!(exp::for_kill(&harpie, 1, 3), Exp(1564));
    assert_eq!(exp::for_kill(&harpie, 2, 3), Exp(3128));
    assert_eq!(exp::for_kill(&harpie, 0, 3), Exp(0));
}

#[test]
fn death_loss_lowers_the_counter_and_never_a_level() {
    // K142: the official death at level 82: 4,133,322,085 − 221,315,968 = 3,912,006,117.
    assert_eq!(
        level::lose(Exp(4_133_322_085), Exp(221_315_968)),
        Exp(3_912_006_117)
    );
    // Never below 0, so never a level.
    assert_eq!(level::lose(Exp(100), Exp(300)), Exp(0));
    assert_eq!(level::lose(Exp(100), Exp(-5)), Exp(100));
}

#[test]
fn a_gain_at_the_cap_never_lowers_a_counter_above_the_maximum() {
    // Review m-1: a counter above the cap's maximum (here the awake row's 8,865,804,244 with the
    // awake level back at 0, whose maximum is LEVEL_UP[85]) keeps its value, and the credited part
    // of the gain is 0, never negative.
    let content = with_levels(common::content_builder(common::dorion()))
        .build()
        .unwrap();
    let held = player_at(85, AWAKE_1);
    let outcome = level::apply(&held, Exp(50), &content.levels, 85);
    assert_eq!((outcome.level, outcome.exp), (85, Exp(AWAKE_1)));
    assert_eq!(outcome.credited, Exp(0));
    // Below the maximum the gain fills up to it and the rest is discarded.
    let near = player_at(85, 7_987_211_000);
    let outcome = level::apply(&near, Exp(50), &content.levels, 85);
    assert_eq!(
        (outcome.exp, outcome.credited),
        (Exp(7_987_211_031), Exp(31))
    );
}

/// Review M-2: a gain that reaches the cap ends with at most the cap's maximum, also when the level below
/// carried a rest above both maxima (one gain raises one level).
#[test]
fn a_gain_that_reaches_the_cap_cuts_the_whole_rest() {
    let content = with_levels(common::content_builder(common::dorion()))
        .build()
        .unwrap();
    let held = max_exp(84) + max_exp(85) + 1000;
    let outcome = level::apply(&player_at(84, held), Exp(50), &content.levels, 85);
    assert_eq!((outcome.level, outcome.exp), (85, Exp(max_exp(85))));
    assert_eq!(outcome.credited, Exp(0));
    // A part of the gain fills up to the maximum.
    let held = max_exp(84) + max_exp(85) - 20;
    let outcome = level::apply(&player_at(84, held), Exp(50), &content.levels, 85);
    assert_eq!((outcome.exp, outcome.credited), (Exp(max_exp(85)), Exp(20)));
}

#[test]
fn experience_math_never_overflows() {
    let content = with_levels(common::content_builder(common::dorion()))
        .build()
        .unwrap();
    let rich = player_at(84, i64::MAX - 10);
    let outcome = level::apply(&rich, Exp(i64::MAX), &content.levels, 85);
    assert_eq!(outcome.level, 85);
    assert!(outcome.exp.0 >= 0 && outcome.exp.0 <= 7_987_211_031);
    let huge = monster(f32::MAX, None);
    assert_eq!(exp::for_kill(&huge, i32::MAX, i32::MAX), Exp(0));
    let big = monster(2.0e9, None);
    assert_eq!(exp::for_kill(&big, i32::MAX, i32::MAX), Exp(2_000_000_000));
    assert_eq!(level::lose(Exp(0), Exp(i64::MAX)), Exp(0));
}
