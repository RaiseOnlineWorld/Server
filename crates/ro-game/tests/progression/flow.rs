//! The flow through a hand-ticked instance (`tests/combat/world.rs`): a kill's experience, the
//! level-up loop and the cap setting, the death loss and the point requests, checked on the state.

use std::sync::Arc;

use glam::Vec3;
use jiff::Timestamp;
use ro_content::test_support::ContentBuilder;
use ro_content::{MechanicKey, NpcStat, PlayerClass, Stat, ValueStatus};
use ro_db::moderation::{PunishmentOwner, PunishmentRow};
use ro_game::ai::AiState;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::event::collection_race::hunt::{HuntRules, shares};
use ro_game::event::message::{EventInput, EventReport, EventReporter};
use ro_game::instance::InstanceInput;
use ro_game::moderation::punishment::Punishments;
use ro_game::progression::ProgressionRpc;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::EExpChangeProcessTye;
use ro_protocol::enums::EPunishmentTypes as Kind;
use ro_util::{CharacterId, Exp};

#[allow(
    dead_code,
    reason = "the combat tests' world: this binary uses part of it"
)]
#[path = "../combat/world.rs"]
mod world;

use crate::ports::monster;
use crate::{common, max_exp, with_levels};
pub(crate) use world::World;
use world::{HOME, MAX_HEALTH};

/// The content of one monster at [`HOME`] whose stat row is `stat` (its health [`MAX_HEALTH`]),
/// with the client's levels.
pub(crate) fn content_with(stat: NpcStat) -> ContentBuilder {
    let row = NpcStat {
        level: stat.level,
        experience: stat.experience,
        loyalty: stat.loyalty,
        action_point: stat.action_point,
        maximum_experience_drop_level: stat.maximum_experience_drop_level,
        ..world::stat(MAX_HEALTH)
    };
    with_levels(
        common::content_builder(common::dorion())
            .spawn_point(world::slot(HOME))
            .npc_stat(row)
            .npc(world::template()),
    )
}

/// A world of `content`, its player 1 of `level` with `exp`, 2 m from the monster.
pub(crate) fn world_with(content: ContentBuilder, level: i32, exp: i64) -> (World, PlayerId) {
    let mut w = World::new(content, 7);
    let p = w.add_player(1, 200.0);
    let player = w.instance.player_mut(p).unwrap();
    player.level = level;
    player.exp = Exp(exp);
    (w, p)
}

/// Player `p` kills the monster with one blow of its whole health.
fn kill(w: &mut World, p: PlayerId) {
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: MAX_HEALTH,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert!(!w.monster().is_alive(), "the blow kills");
}

fn exp_of(w: &World, p: PlayerId) -> i64 {
    w.instance.player(p).unwrap().player.exp.0
}

pub(crate) fn gain(w: &mut World, p: PlayerId, amount: i64) {
    w.apply(vec![Effect::GainExp {
        player: p,
        amount: Exp(amount),
        reason: EExpChangeProcessTye::GmProcess,
    }]);
}

pub(crate) fn request(w: &mut World, p: PlayerId, request: ProgressionRpc) {
    w.apply(vec![Effect::Progression { player: p, request }]);
}

#[test]
fn kill_grants_the_observed_experience() {
    // Official session 2026-12-12 (`official-session-mining.md` §8): the level-82 priest at
    // 4,133,225,673 took 4692 from a Mountain Harpie (frame 39706: 4,133,230,365) and 11956 from a
    // Cunning Harpie; a Poisonous Rock (L60, its drop-level column below 82) gave nothing.
    // The bases are computed back from the cut by the level difference (22: 25 %, 19: 50 %).
    let mountain = at_level(60, monster(18_768.0, None));
    let (mut w, p) = world_with(content_with(mountain), 82, 4_133_225_673);
    kill(&mut w, p);
    assert_eq!(exp_of(&w, p), 4_133_230_365);
    let cunning = at_level(63, monster(23_912.0, None));
    let (mut w, p) = world_with(content_with(cunning), 82, 4_133_230_365);
    kill(&mut w, p);
    assert_eq!(exp_of(&w, p), 4_133_242_321);
    let (mut w, p) = world_with(content_with(monster(4692.0, Some(60))), 82, 4_133_242_321);
    kill(&mut w, p);
    assert_eq!(exp_of(&w, p), 4_133_242_321);
}

/// K402 (2) (P9-161, G-P3-106): a monster kill gives no loyalty, not even from a row with a
/// `loyalty` value; only a player kill does (`death::pvp`). The row's loyalty is an input of the
/// experience gate only (`exp::eligible`).
#[test]
fn a_monster_kill_gives_experience_but_no_loyalty() {
    let loyal = NpcStat {
        loyalty: Some(Stat {
            value: 3.0,
            status: ValueStatus::Guessed,
        }),
        ..monster(4692.0, None)
    };
    let (mut w, p) = world_with(content_with(loyal), 82, 0);
    let before = &w.instance.player(p).unwrap().player;
    let (loyalty, monthly) = (before.loyalty, before.loyalty_monthly);
    kill(&mut w, p);
    // Vacuum guard: the kill went through the reward funnel.
    assert_eq!(exp_of(&w, p), 4692);
    let after = &w.instance.player(p).unwrap().player;
    assert_eq!(after.loyalty, loyalty, "no loyalty from a monster");
    assert_eq!(after.loyalty_monthly, monthly, "no monthly loyalty either");
}

/// The kill counts for the hunting race, but not for a player whose gifts are forbidden; it keeps its experience.
#[test]
fn a_player_whose_gifts_are_forbidden_hunts_for_no_place() {
    for is_punished in [false, true] {
        let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, 0);
        let (service, mut heard) = EventReporter::channel();
        let rules = HuntRules {
            minimum_level: 1,
            levels_below: 100,
            ..HuntRules::default()
        };
        for input in [EventInput::Connect(service), EventInput::Hunt(Some(rules))] {
            w.inbound.try_send(InstanceInput::Event(input)).unwrap();
        }
        w.step();
        if is_punished {
            let row = PunishmentRow {
                affect_ip: false,
                affect_hardware: false,
                id: 1,
                owner: PunishmentOwner::Character(CharacterId(1)),
                kind: i16::from(u8::from(Kind::EarnEventGiftPunishment)),
                starts_at: Timestamp::UNIX_EPOCH,
                ends_at: None,
            };
            let punishments = Punishments::from_rows(&[row]);
            w.instance.player_mut(p).unwrap().punishments = Arc::new(punishments);
        }
        kill(&mut w, p);
        w.step();
        assert_eq!(exp_of(&w, p), 4692);
        let hunted: Vec<_> = std::iter::from_fn(|| heard.try_recv().ok())
            .filter_map(|report| match report {
                EventReport::Hunted { points, .. } => Some(points),
                _ => None,
            })
            .collect();
        let expected = if is_punished {
            vec![]
        } else {
            vec![vec![(CharacterId(1), shares(1))]]
        };
        assert_eq!(hunted, expected);
    }
}

/// `row` of a monster of `level`.
fn at_level(level: i32, row: NpcStat) -> NpcStat {
    NpcStat {
        level: Some(ro_content::Stat {
            value: level,
            status: ro_content::ValueStatus::Guessed,
        }),
        ..row
    }
}

/// The official recording of 2026-12-22: what a kill gives by how far the player stands above the monster,
/// rounded to a whole number, all of it to a player below the monster (71 and 55 are the measured bases of Manki and Dire Boar).
#[test]
fn a_kill_far_below_the_player_gives_only_a_part() {
    let mut compared = 0;
    for (above, manki, boar) in [
        (-10, 71, 55),
        (0, 71, 55),
        (7, 71, 55),
        (8, 53, 41),
        (9, 53, 41),
        (10, 36, 28),
        (19, 36, 28),
        (20, 18, 14),
        (30, 18, 14),
        (31, 0, 0),
        (60, 0, 0),
    ] {
        for (base, expected) in [(71.0, manki), (55.0, boar)] {
            let row = at_level(20, monster(base, None));
            let (mut w, p) = world_with(content_with(row), 20 + above, 0);
            kill(&mut w, p);
            assert_eq!(exp_of(&w, p), expected, "{above} above, base {base}");
            compared += 1;
        }
    }
    assert_eq!(compared, 22, "vacuum guard");
}

/// The half goes to the even number: 30 at 75 % is 22.5, 50 at 75 % is 37.5.
#[test]
fn a_half_is_rounded_to_the_even_number() {
    for (base, expected) in [(30.0, 22), (50.0, 38)] {
        let row = at_level(20, monster(base, None));
        let (mut w, p) = world_with(content_with(row), 28, 0);
        kill(&mut w, p);
        assert_eq!(exp_of(&w, p), expected);
    }
}

/// Two damagers of one kill: each share is cut by its own player's level. 1000 and 500 of 1500.
#[test]
fn each_damager_is_cut_by_its_own_level() {
    let row = at_level(20, monster(300.0, None));
    let (mut w, p) = world_with(content_with(row), 25, 0);
    let q = w.add_player(2, 300.0);
    w.instance.player_mut(q).unwrap().level = 40;
    strike(&mut w, p, 1000);
    strike(&mut w, q, 500);
    assert!(!w.monster().is_alive(), "vacuum guard");
    assert_eq!((exp_of(&w, p), exp_of(&w, q)), (200, 25));
}

/// The level before the level-up of the same kill decides: 30 above still gives a quarter.
#[test]
fn the_level_before_the_level_up_decides() {
    let row = at_level(26, monster(400.0, None));
    let (mut w, p) = world_with(content_with(row), 56, max_exp(56) - 100);
    kill(&mut w, p);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (57, 0));
}

/// The monster's own column stays a further limit: Poisonous Rock (60) gave a level 82 nothing, where the
/// rule alone leaves a quarter.
#[test]
fn a_monsters_own_limit_ends_it_earlier() {
    for (column, expected) in [(Some(81), 0), (Some(82), 25), (Some(0), 25), (None, 25)] {
        let row = at_level(60, monster(100.0, column));
        let (mut w, p) = world_with(content_with(row), 82, 0);
        kill(&mut w, p);
        assert_eq!(exp_of(&w, p), expected, "{column:?}");
    }
}

#[test]
fn a_monster_gives_its_experience_once_per_life() {
    // Task 26's funnel latches the credit per body life; the experience step runs after the latch
    // (rebase review m-2): a second credit or kill of the same corpse gives nothing.
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, 0);
    kill(&mut w, p);
    assert_eq!(exp_of(&w, p), 4692);
    let npc = w.npc;
    w.apply(vec![
        Effect::KillCredit {
            npc,
            template: world::MONSTER,
            owner: Some(p),
        },
        Effect::Kill {
            unit: UnitRef::Npc(npc),
            killer: Some(UnitRef::Player(p)),
        },
    ]);
    assert_eq!(exp_of(&w, p), 4692);
}

#[test]
fn a_kill_and_a_death_in_one_pass_gain_before_they_lose() {
    // The official death of 2026-12-12 at level 82 (K142: 221,315,968), the kill of a Mountain
    // Harpie (4692) just before it in the same apply pass (rebase review m-2).
    const BEFORE: i64 = 4_133_317_393;
    const LOSS: i64 = 221_315_968;
    let lethal = |from: UnitRef, to: UnitRef, amount: i32| Effect::Damage {
        from,
        to,
        amount,
        kind: DamageKind::Basic,
        magic: None,
    };
    // The player's lethal hit first: the gain is credited inside the kill's apply, then the death
    // takes the loss from the raised counter.
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, BEFORE);
    let (me, npc) = (UnitRef::Player(p), UnitRef::Npc(w.npc));
    let hp = w.instance.player(p).unwrap().player.unit.health;
    w.apply(vec![lethal(me, npc, MAX_HEALTH), lethal(npc, me, hp)]);
    assert!(w.instance.player(p).unwrap().player.is_dead());
    assert_eq!(exp_of(&w, p), BEFORE + 4692 - LOSS);
    assert_eq!(exp_of(&w, p), 3_912_006_117);
    // The death first: a dead player takes nothing from a kill its earlier hit finished (the
    // registered solo gate "the dead get nothing").
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, BEFORE);
    let (me, npc) = (UnitRef::Player(p), UnitRef::Npc(w.npc));
    let hp = w.instance.player(p).unwrap().player.unit.health;
    w.apply(vec![lethal(npc, me, hp), lethal(me, npc, MAX_HEALTH)]);
    assert!(!w.monster().is_alive());
    assert_eq!(exp_of(&w, p), BEFORE - LOSS);
}

#[test]
fn a_kill_beyond_the_solo_range_or_shared_follows_the_gates() {
    // 60 m away: nothing (the solo range is 50.0 m).
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, 0);
    w.instance.player_mut(p).unwrap().unit.position = HOME + Vec3::X * 6000.0;
    kill(&mut w, p);
    assert_eq!(exp_of(&w, p), 0);
    // Two damagers share in proportion to their damage (D-4 point 1): 500 and 1000 of 1500.
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, 0);
    let q = w.add_player(2, 300.0);
    w.instance.player_mut(q).unwrap().level = 82;
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: 500,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(q),
        to: UnitRef::Npc(w.npc),
        amount: 1000,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert!(!w.monster().is_alive());
    assert_eq!(exp_of(&w, p), 1564);
    assert_eq!(exp_of(&w, q), 3128);
}

/// The official recording of 2026-12-22: a quest gave 461,210,719 at level 20, then two kills and a quest
/// followed. Every gain raised one level and kept the rest whole; nothing rose in between.
#[test]
fn a_gain_raises_one_level_and_keeps_the_whole_rest() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 20, 14_783);
    let state = |w: &World| {
        let player = &w.instance.player(p).unwrap().player;
        (player.level, player.exp.0)
    };
    for (amount, level, left) in [
        (461_210_719, 21, 461_190_514),
        (2_304, 22, 461_149_082),
        (2_355, 23, 461_099_940),
        (11_000, 24, 461_050_696),
    ] {
        gain(&mut w, p, amount);
        assert_eq!(state(&w), (level, left));
        w.run(std::time::Duration::from_secs(1));
        assert_eq!(state(&w), (level, left), "nothing between two gains");
    }
}

/// A death with a counter far above the level's maximum takes the share of the maximum (4 % of level 21's
/// 43,736, truncated), no level, and starts no level-up.
#[test]
fn a_death_above_the_maximum_takes_its_share_of_the_maximum() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 21, 461_190_514);
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: Some(UnitRef::Npc(w.npc)),
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert!(player.is_dead(), "vacuum guard");
    assert_eq!((player.level, player.exp.0), (21, 461_190_514 - 1_749));
}

/// The refill of a level-up is no revive.
#[test]
fn a_dead_player_is_not_filled_by_a_level() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 20, 0);
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: None,
    }]);
    gain(&mut w, p, max_exp(20));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.unit.health), (21, 0));
    assert!(player.is_dead());
}

#[test]
fn every_level_adds_its_points() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 10, 0);
    gain(&mut w, p, max_exp(10) + max_exp(11) + 5);
    gain(&mut w, p, 1);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (12, 6));
    // 3 stat points per level up to 60 (10 + 6), 2 skill points per level from 10.
    assert_eq!(player.stat_points, 16);
    assert_eq!(player.skill_points[0], 4);
    // Above 60 a level adds 5 stat points.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 60, 0);
    w.instance.player_mut(p).unwrap().stat_points = 0;
    gain(&mut w, p, max_exp(60));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0, player.stat_points), (61, 0, 5));
}

#[test]
fn level_cap_stops_the_gain() {
    // The setting, not a literal: a cap of 60 stops at level 60 with its maximum.
    let content = content_with(monster(0.0, None)).mechanic_value(MechanicKey::LevelCap, "60");
    let (mut w, p) = world_with(content, 59, 0);
    gain(&mut w, p, max_exp(59) + max_exp(60) + 100);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (60, max_exp(60)));
    gain(&mut w, p, 1000);
    assert_eq!(exp_of(&w, p), max_exp(60));
    // The seeded 85 (K139): the counter stops at LEVEL_UP[85].
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 85, 0);
    gain(&mut w, p, max_exp(85) * 2);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (85, 7_987_211_031));
}

#[test]
fn the_cap_stops_at_the_awake_row_and_never_lowers_a_counter() {
    // `InitMaxExpValue` at the cap with awake level 1: `DT_PlayerAwakening` row 1, 8,865,804,244.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 85, 0);
    w.instance.player_mut(p).unwrap().awake_level = 1;
    gain(&mut w, p, crate::AWAKE_1 * 2);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (85, 8_865_804_244));
    // A counter already above the cap's maximum (the awake level back to 0: LEVEL_UP[85] is lower)
    // keeps its value: a gain neither lowers it nor sends a negative change (review m-1).
    w.instance.player_mut(p).unwrap().awake_level = 0;
    gain(&mut w, p, 50);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (85, 8_865_804_244));
}

#[test]
fn raising_the_cap_setting_lets_the_table_levels_through() {
    let content = content_with(monster(0.0, None)).mechanic_value(MechanicKey::LevelCap, "100");
    let (mut w, p) = world_with(content, 85, 0);
    // Level 85 → 86 at LEVEL_UP[85]; 86 needs less than 85 (the drop in the data).
    gain(&mut w, p, max_exp(85) + max_exp(86) + 1);
    gain(&mut w, p, 1);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (87, 2));
}

#[test]
fn death_loss_lowers_the_counter_in_the_instance() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 82, 4_133_322_085);
    w.apply(vec![Effect::LoseExp {
        player: p,
        amount: Exp(221_315_968),
        reason: EExpChangeProcessTye::Monster,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (82, 3_912_006_117));
    w.apply(vec![Effect::LoseExp {
        player: p,
        amount: Exp(i64::MAX),
        reason: EExpChangeProcessTye::Monster,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.level, player.exp.0), (82, 0));
}

#[test]
fn disabled_xp_gain_gains_nothing() {
    let (mut w, p) = world_with(content_with(monster(4692.0, None)), 82, 0);
    request(&mut w, p, ProgressionRpc::SetXpGainDisabled(true));
    assert!(w.instance.player(p).unwrap().xp_gain_disabled());
    kill(&mut w, p);
    gain(&mut w, p, 50);
    assert_eq!(exp_of(&w, p), 0);
    request(&mut w, p, ProgressionRpc::SetXpGainDisabled(false));
    gain(&mut w, p, 50);
    assert_eq!(exp_of(&w, p), 50);
}

#[test]
fn stat_point_spend_is_validated() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 10, 0);
    w.instance.player_mut(p).unwrap().stat_points = 2;
    // STR (PlayerStatType 0) 70 → 71, one point left.
    request(&mut w, p, ProgressionRpc::SpendStat(0));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.stats.strength, player.stat_points), (71, 1));
    // CHA (4).
    request(&mut w, p, ProgressionRpc::SpendStat(4));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!((player.stats.charisma, player.stat_points), (41, 0));
    // No free point; an unknown stat; a stat at 255: nothing changes.
    let before = w.instance.player(p).unwrap().player.stats;
    request(&mut w, p, ProgressionRpc::SpendStat(1));
    request(&mut w, p, ProgressionRpc::SpendStat(5));
    w.instance.player_mut(p).unwrap().stat_points = 3;
    w.instance.player_mut(p).unwrap().stats.dexterity = 255;
    request(&mut w, p, ProgressionRpc::SpendStat(2));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.stat_points, 3);
    assert_eq!(player.stats.stamina, before.stamina);
    assert_eq!(player.stats.dexterity, 255);
}

#[test]
fn skill_point_spend_respects_its_category() {
    // A Warlord (106: a master class, `class % 100` 6) of level 70 with 10 free points.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 70, 0);
    w.instance.player_mut(p).unwrap().skill_points[0] = 10;
    request(&mut w, p, ProgressionRpc::SpendSkill(5));
    request(&mut w, p, ProgressionRpc::SpendSkill(8));
    let points = w.instance.player(p).unwrap().player.skill_points;
    assert_eq!((points[0], points[5], points[8]), (8, 1, 1));
    // Not a tree: the free index, the indices between and above.
    for code in [0, 1, 4, 9, 200] {
        request(&mut w, p, ProgressionRpc::SpendSkill(code));
    }
    assert_eq!(w.instance.player(p).unwrap().player.skill_points, points);
    // The master tree holds at most min(LevelCap − 60, level − 60) = 10 points at level 70.
    w.instance.player_mut(p).unwrap().skill_points[8] = 10;
    request(&mut w, p, ProgressionRpc::SpendSkill(8));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[8], 10);
    // A tree holds fewer points than the level.
    w.instance.player_mut(p).unwrap().skill_points[6] = 70;
    request(&mut w, p, ProgressionRpc::SpendSkill(6));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[6], 70);
    // A first-job warrior (105) has no master tree; a base class (101) no tree at all.
    w.instance.player_mut(p).unwrap().class = PlayerClass::Warrior;
    w.instance.player_mut(p).unwrap().skill_points[8] = 0;
    request(&mut w, p, ProgressionRpc::SpendSkill(8));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[8], 0);
    request(&mut w, p, ProgressionRpc::SpendSkill(7));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[7], 1);
    w.instance.player_mut(p).unwrap().class = PlayerClass::LunaskarWarrior;
    request(&mut w, p, ProgressionRpc::SpendSkill(7));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[7], 1);
    // No free point left.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 70, 0);
    request(&mut w, p, ProgressionRpc::SpendSkill(5));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[5], 0);
}

#[test]
fn presets_only_add_points() {
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 70, 0);
    w.instance.player_mut(p).unwrap().stat_points = 10;
    // STR +4, DEX +6 of the warrior's 70/70/60/50/40: all 10 points.
    request(&mut w, p, ProgressionRpc::StatPreset([74, 70, 66, 50, 40]));
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(
        (
            player.stats.strength,
            player.stats.dexterity,
            player.stat_points
        ),
        (74, 66, 0)
    );
    // Lowering a stat would be a free reset: refused.
    w.instance.player_mut(p).unwrap().stat_points = 10;
    request(&mut w, p, ProgressionRpc::StatPreset([70, 80, 66, 50, 40]));
    assert_eq!(w.instance.player(p).unwrap().player.stats.strength, 74);
    // More than the free points: refused.
    request(&mut w, p, ProgressionRpc::StatPreset([74, 81, 66, 50, 40]));
    assert_eq!(w.instance.player(p).unwrap().player.stat_points, 10);
    // Skill preset: categories 5 … 8 from the free points.
    w.instance.player_mut(p).unwrap().skill_points[0] = 12;
    request(&mut w, p, ProgressionRpc::SkillPreset([5, 3, 2, 2]));
    let points = w.instance.player(p).unwrap().player.skill_points;
    assert_eq!(
        (points[0], points[5], points[6], points[7], points[8]),
        (0, 5, 3, 2, 2)
    );
    request(&mut w, p, ProgressionRpc::SkillPreset([4, 3, 2, 2]));
    assert_eq!(w.instance.player(p).unwrap().player.skill_points[5], 5);
}

#[test]
fn a_free_stat_reset_restores_the_class_values_and_the_formula() {
    // Below level 45 the reset costs nothing (`fpl` §3.3).
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 30, 0);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.stats.strength = 150;
        player.stat_points = 0;
    }
    request(
        &mut w,
        p,
        ProgressionRpc::ResetPoints {
            stats: true,
            free: false,
        },
    );
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.stats.strength, 70);
    assert_eq!(player.stat_points, 3 * 30 + 7);
    // A skill reset: the categories cleared, the free points of the formula.
    w.instance.player_mut(p).unwrap().skill_points[5] = 9;
    request(
        &mut w,
        p,
        ProgressionRpc::ResetPoints {
            stats: false,
            free: true,
        },
    );
    let points = w.instance.player(p).unwrap().player.skill_points;
    assert_eq!((points[0], points[5]), (42, 0));
}

#[test]
fn a_paid_reset_without_gold_is_refused() {
    // Level 60 costs 14,709,981 gold; the player has none, so nothing changes.
    let (mut w, p) = world_with(content_with(monster(0.0, None)), 60, 0);
    w.instance.player_mut(p).unwrap().stats.strength = 150;
    request(
        &mut w,
        p,
        ProgressionRpc::ResetPoints {
            stats: true,
            free: true,
        },
    );
    assert_eq!(w.instance.player(p).unwrap().player.stats.strength, 150);
}

/// `by` deals `amount` to the monster.
fn strike(w: &mut World, by: PlayerId, amount: i32) {
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(by),
        to: UnitRef::Npc(w.npc),
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }]);
}

/// The monster comes to rest after a give-up (the apply of its think's `Idle`).
fn rest_after_give_up(w: &mut World) {
    let npc = w.npc;
    let mut memory = w.monster().memory.clone();
    memory.gave_up = true;
    let since = ro_util::Clock::now(w.clock.as_ref());
    w.apply(vec![Effect::NpcSetState {
        npc,
        state: AiState::Idle { since },
        memory,
    }]);
}

/// K171 (2), final review A I-2: a monster that gave up heals at home and starts a new damage life.
/// The damage of the earlier life earns neither the loot nor the experience: the player who dealt
/// 90 % before the leash broke gets nothing, the one who killed the healed body gets everything.
#[test]
fn a_give_up_heal_clears_the_damage_of_the_earlier_life() {
    let (mut w, a) = world_with(content_with(monster(4692.0, None)), 82, 0);
    let b = w.add_player(2, 250.0);
    w.instance.player_mut(b).unwrap().level = 82;
    strike(&mut w, a, MAX_HEALTH / 10 * 9);
    assert_eq!(w.monster().unit.health, MAX_HEALTH / 10);
    assert!(w.monster().memory.strike.is_some(), "vacuum guard: struck");
    rest_after_give_up(&mut w);
    assert_eq!(
        w.monster().unit.health,
        MAX_HEALTH,
        "vacuum guard: healed to full"
    );
    assert!(w.monster().ledger.is_empty(), "the earlier damage is gone");
    assert!(
        w.monster().memory.strike.is_none(),
        "the pending strike too"
    );
    strike(&mut w, b, MAX_HEALTH);
    assert!(!w.monster().is_alive());
    assert_eq!(w.monster().credited.unwrap().owner, Some(b));
    assert_eq!(exp_of(&w, b), 4692);
    assert_eq!(exp_of(&w, a), 0);
}

/// The control of the case above: without a give-up the earlier damage keeps its share and the loot
/// (mode 0: the largest damage).
#[test]
fn without_a_give_up_the_earlier_damage_keeps_its_share() {
    let (mut w, a) = world_with(content_with(monster(4692.0, None)), 82, 0);
    let b = w.add_player(2, 250.0);
    w.instance.player_mut(b).unwrap().level = 82;
    strike(&mut w, a, MAX_HEALTH / 10 * 9);
    strike(&mut w, b, MAX_HEALTH);
    assert!(!w.monster().is_alive());
    assert_eq!(w.monster().credited.unwrap().owner, Some(a));
    // 4692 × 1350 / 1500 and 4692 × 150 / 1500, truncated.
    assert_eq!(exp_of(&w, a), 4222);
    assert_eq!(exp_of(&w, b), 469);
}
