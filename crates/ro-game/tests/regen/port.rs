//! The port of `HPTimeChange` (`0x145794D80`, `fpl` §4.1) and of its low-HP triggers
//! (`0x145794790`, `fpl` §4.3) against the worked examples of `fpl` §4.5 and the captured anchors.

use std::time::Instant;

use ro_content::PlayerClass;
use ro_game::random_stream::FRandomStream;
use ro_game::regen::{
    self, ItemRegen, LowHpInputs, LowHpOutcome, RegenInputs, RegenOrder, RegenSettings, RegenTick,
};
use ro_game::unit::{Life, Unit};
use ro_protocol::enums::{AuthorityTypes, PlayerResHpType};

use crate::settings;

/// The server seconds the trigger tests run at (`now - 0 >= 60` lets both blocks try).
const NOW_S: i32 = 1000;

/// A living unit with HP `hp` of `max_hp` and MP `mana` of `max_mana`.
fn unit(hp: i32, max_hp: i32, mana: i32, max_mana: i32) -> Unit {
    let mut unit = crate::common::player(&crate::common::warrior_row(), 1).unit;
    unit.health = hp;
    unit.max_health = max_hp;
    unit.mana = mana;
    unit.max_mana = max_mana;
    unit.life = Life::Alive;
    unit
}

/// A standing player (class 112, a priest line) of `level`.
fn standing(level: u8) -> RegenInputs {
    RegenInputs::standing(level, PlayerClass::Paladin)
}

/// A sitting player of `level`.
fn sitting(level: u8) -> RegenInputs {
    RegenInputs {
        res_hp_type: PlayerResHpType::PlayerUserSitdown,
        ..standing(level)
    }
}

/// One tick from stream seed 1 with the seeded settings; the tick must run.
fn run(u: &Unit, inputs: &RegenInputs) -> RegenTick {
    run_with(u, inputs, &settings())
}

fn run_with(u: &Unit, inputs: &RegenInputs, settings: &RegenSettings) -> RegenTick {
    let mut stream = FRandomStream::with_seed(1);
    regen::tick(u, inputs, &mut stream, NOW_S, settings)
        .unwrap()
        .expect("a living unit ticks")
}

/// A wounded unit whose MP is not full (MaxMana 1914, P57's).
fn wounded() -> Unit {
    unit(100, 766, 100, 1914)
}

#[test]
fn standing_mp_matches_the_captured_anchors() {
    // P57 +25 (36 ticks) and P82 +42 (78 ticks), `observation-offline.md` §7.3.
    assert_eq!(run(&wounded(), &standing(57)).mp, 25);
    assert_eq!(run(&wounded(), &standing(82)).mp, 42);
}

#[test]
fn standing_mp_matches_the_other_levels() {
    for (level, mp) in [(1, 3), (10, 5), (85, 44)] {
        assert_eq!(run(&wounded(), &standing(level)).mp, mp, "level {level}");
    }
}

#[test]
fn low_mana_rule_overwrites_the_proc_for_classes_110_210_255() {
    // Level 60: trunc(27.2) = 27; 27 × 120 / 100 = 32 below 30 % of the maximum (1000 → 300).
    let low = unit(100, 766, 299, 1000);
    for class in [
        PlayerClass::Archmage,
        PlayerClass::ProteanArchmage,
        PlayerClass::PlayerClassMax,
    ] {
        let inputs = RegenInputs::standing(60, class);
        assert_eq!(run(&low, &inputs).mp, 32, "{class:?}");
        // An MP proc of +100 % that the draw passes (2571 of seed 1 ≤ 10000) is overwritten: 32, not 54.
        let proc = RegenInputs {
            item: ItemRegen {
                mp_success_rate: 10_000,
                mp_regen: 100,
                ..ItemRegen::default()
            },
            ..inputs
        };
        assert_eq!(run(&low, &proc).mp, 32, "{class:?}");
    }
    // Another class, and the rule's own class at exactly 30 %: the plain term.
    assert_eq!(
        run(&low, &RegenInputs::standing(60, PlayerClass::Paladin)).mp,
        27
    );
    let at_bound = unit(100, 766, 300, 1000);
    assert_eq!(
        run(&at_bound, &RegenInputs::standing(60, PlayerClass::Archmage)).mp,
        27
    );
}

#[test]
fn standing_hp_needs_the_flag_or_a_proc() {
    // No flag, no proc: no HP call (captured: no HP while standing).
    assert_eq!(run(&wounded(), &standing(57)).hp, 0);
    // `OturmadanDoldur`: trunc(165.3) + 3 = 168.
    let flag = RegenInputs {
        fill_without_sitting: true,
        ..standing(57)
    };
    assert_eq!(run(&wounded(), &flag).hp, 168);
    // An HP proc of `m_IncreaseHPRegen` 20 (seed 1 draws 2571 ≤ 2571): 168 × 120 / 100 = 201.
    let proc = RegenInputs {
        item: ItemRegen {
            hp_success_rate: 2571,
            hp_regen: 20,
            ..ItemRegen::default()
        },
        ..standing(57)
    };
    assert_eq!(run(&wounded(), &proc).hp, 201);
    // The draw fails at 2570: no proc, no HP.
    let missed = RegenInputs {
        item: ItemRegen {
            hp_success_rate: 2570,
            hp_regen: 20,
            ..ItemRegen::default()
        },
        ..standing(57)
    };
    assert_eq!(run(&wounded(), &missed).hp, 0);
}

#[test]
fn sitting_hp_matches_the_client() {
    assert_eq!(run(&wounded(), &sitting(57)).hp, 168);
    assert_eq!(run(&unit(100, 4154, 100, 3336), &sitting(82)).hp, 309);
}

#[test]
fn sitting_mp_matches_the_client() {
    // 3 + 9570 / 86 = 114 at level 57 with 1914; 3 + 16680 / 111 = 153 at level 82 with 3336.
    assert_eq!(run(&unit(100, 766, 100, 1914), &sitting(57)).mp, 114);
    assert_eq!(run(&unit(100, 4154, 100, 3336), &sitting(82)).mp, 153);
    // A percent of 120 (`m_bManaRecPercent` 20): 153 × 120 / 100 = 183.
    let more = RegenInputs {
        mana_rec_percent: 20,
        ..sitting(82)
    };
    assert_eq!(run(&unit(100, 4154, 100, 3336), &more).mp, 183);
}

#[test]
fn standing_and_sitting_round_as_the_body() {
    // Level 5, an HP percent of 200 (a proc of +100): the standing form truncates (5.833 → 5), adds
    // its 3 after the truncation and scales: (5 + 3) × 200 / 100 = 16; the sitting form adds 3.0
    // before it: trunc((5.833 + 3.0) × 200 × 0.01 × 100) / 100 = trunc(1766.67) / 100 = 17.
    let item = ItemRegen {
        hp_success_rate: 10_000,
        hp_regen: 100,
        ..ItemRegen::default()
    };
    let stand = RegenInputs {
        item,
        ..standing(5)
    };
    let sit = RegenInputs { item, ..sitting(5) };
    assert_eq!(run(&wounded(), &stand).hp, 16);
    assert_eq!(run(&wounded(), &sit).hp, 17);
    // The flat sitting bonuses and percents (`OPEN(+0x12A6)`, `+0x12A8`, `+0xAD8`, `+0xADC`) enter
    // where the body has them: HP trunc((168.3 + 10) × 100 × 0.01 × 50) / 100 = 89; MP
    // ((10 + 3 + 111) × 100 / 100) × 50 / 100 = 62.
    let open = RegenInputs {
        open: ro_game::regen::OpenRegenInputs {
            sitting_hp_bonus: 10,
            sitting_mp_bonus: 10,
            sitting_hp_percent: 50,
            sitting_mp_percent: 50,
            ..ro_game::regen::OpenRegenInputs::default()
        },
        ..sitting(57)
    };
    let tick = run(&unit(100, 766, 100, 1914), &open);
    assert_eq!((tick.hp, tick.mp), (89, 62));
}

#[test]
fn standing_mp_stops_with_the_open_field_and_at_full_mp() {
    let stop = RegenInputs {
        open: ro_game::regen::OpenRegenInputs {
            standing_mp_stop: 1,
            ..ro_game::regen::OpenRegenInputs::default()
        },
        ..standing(57)
    };
    assert_eq!(run(&wounded(), &stop).mp, 0);
    assert_eq!(run(&unit(100, 766, 1914, 1914), &standing(57)).mp, 0);
}

#[test]
fn sitting_skips_a_full_pool() {
    let full_hp = run(&unit(766, 766, 100, 1914), &sitting(57));
    assert_eq!((full_hp.hp, full_hp.mp), (0, 114));
    let full_mp = run(&unit(100, 766, 1914, 1914), &sitting(57));
    assert_eq!((full_mp.hp, full_mp.mp), (168, 0));
}

#[test]
fn game_master_sitting_is_refilled() {
    let gm = RegenInputs {
        authority: AuthorityTypes::AuthorityGameMaster as u8,
        ..sitting(57)
    };
    let tick = run(&unit(100, 766, 100, 1914), &gm);
    // `HpChange(u, MaxHp)` then `MSpChange(u, MaxMana)`: the apply clamps both to the maxima.
    assert_eq!(
        (tick.hp, tick.mp, tick.order),
        (766, 1914, RegenOrder::HealthFirst)
    );
    // A game master standing regenerates as anyone.
    let standing_gm = RegenInputs {
        authority: AuthorityTypes::AuthorityGameMaster as u8,
        ..standing(57)
    };
    assert_eq!(run(&wounded(), &standing_gm).mp, 25);
}

#[test]
fn the_calls_follow_the_bodys_order() {
    assert_eq!(run(&wounded(), &standing(57)).order, RegenOrder::ManaFirst);
    assert_eq!(run(&wounded(), &sitting(57)).order, RegenOrder::HealthFirst);
}

#[test]
fn other_stances_do_not_regenerate() {
    for stance in [
        PlayerResHpType::PlayerUserIsMining,
        PlayerResHpType::PlayerUserIsWood,
        PlayerResHpType::PlayerUserIsFish,
        PlayerResHpType::PlayerUserIsFarm1,
        PlayerResHpType::PlayerUserIsFarm5,
    ] {
        let inputs = RegenInputs {
            res_hp_type: stance,
            fill_without_sitting: true,
            ..standing(57)
        };
        let tick = run(&wounded(), &inputs);
        assert_eq!((tick.hp, tick.mp), (0, 0), "{stance:?}");
    }
}

#[test]
fn dead_units_switch_and_snow_war_stop_the_tick() {
    let mut stream = FRandomStream::with_seed(1);
    let mut dead = wounded();
    dead.health = 0;
    assert_eq!(
        regen::tick(&dead, &standing(57), &mut stream, NOW_S, &settings()).unwrap(),
        None
    );
    let mut corpse = wounded();
    corpse.life = Life::Dead {
        since: Instant::now(),
    };
    assert_eq!(
        regen::tick(&corpse, &standing(57), &mut stream, NOW_S, &settings()).unwrap(),
        None
    );
    let stopped = RegenSettings {
        stopped: true,
        ..settings()
    };
    let snow = RegenSettings {
        snow_war: true,
        ..settings()
    };
    for s in [stopped, snow] {
        assert_eq!(
            regen::tick(&wounded(), &standing(57), &mut stream, NOW_S, &s).unwrap(),
            None
        );
    }
    assert_eq!(stream, FRandomStream::with_seed(1), "nothing drew");
}

#[test]
fn procs_draw_from_stream_a_in_order() {
    // Seed 1 draws 2571 (1..=10000), then 3196 (0..=10000), then 676 (`fpl` §7 chain): the HP proc
    // takes the first draw, the 20 % trigger the second, the MP proc the third.
    let low_hp = LowHpInputs {
        hp_regen_value: 50,
        under_20_since: NOW_S - 10,
        ..LowHpInputs::default()
    };
    let inputs = RegenInputs {
        item: ItemRegen {
            hp_success_rate: 2571,
            hp_regen: 20,
            mp_success_rate: 676,
            mp_regen: 100,
        },
        low_hp,
        ..standing(57)
    };
    let mut stream = FRandomStream::with_seed(1);
    let tick = regen::tick(&wounded(), &inputs, &mut stream, NOW_S, &settings())
        .unwrap()
        .unwrap();
    // HP: 168 × 120 / 100 = 201; MP: 25 × 200 / 100 = 50; the trigger fired at 3196 < 5000.
    assert_eq!((tick.hp, tick.mp), (201, 50));
    assert_eq!(tick.triggers.heal, Some(50));
    assert_eq!(stream.seed, 0x1149_AF32, "three draws");
    // At 675 the third draw (676) fails: the MP proc is not reached out of order.
    let missed = RegenInputs {
        item: ItemRegen {
            mp_success_rate: 675,
            ..inputs.item
        },
        ..inputs
    };
    assert_eq!(run(&wounded(), &missed).mp, 25);
    // Without a proc or a trigger input nothing draws.
    let mut quiet = FRandomStream::with_seed(1);
    regen::tick(&wounded(), &standing(57), &mut quiet, NOW_S, &settings()).unwrap();
    assert_eq!(quiet, FRandomStream::with_seed(1));
    // A switch off takes the proc and its draw away.
    let off = RegenSettings {
        hp_proc_on: false,
        mp_proc_on: false,
        low_hp_20_on: false,
        ..settings()
    };
    let mut none = FRandomStream::with_seed(1);
    let tick = regen::tick(&wounded(), &inputs, &mut none, NOW_S, &off)
        .unwrap()
        .unwrap();
    assert_eq!((tick.hp, tick.mp), (0, 25));
    assert_eq!(none, FRandomStream::with_seed(1));
}

#[test]
fn combat_does_not_block_the_tick() {
    let mut fighting = wounded();
    let now = Instant::now();
    fighting.combat.last_damage_taken_at = Some(now);
    fighting.combat.last_damage_dealt_at = Some(now);
    assert_eq!(run(&fighting, &standing(57)).mp, 25);
    assert_eq!(run(&fighting, &sitting(57)).hp, 168);
}

/// The 20 % trigger: a roll of `0 ..= 10000` strictly below its chance; the attempt stamped either
/// way; the 10 % trigger: at most its chance; 10000 without a draw; nothing while blinking.
#[test]
fn low_hp_triggers_roll_as_the_body() {
    let s = settings();
    let twenty = LowHpInputs {
        hp_regen_value: 40,
        skill_20: 500,
        under_20_since: NOW_S - 4,
        ..LowHpInputs::default()
    };
    // Seed 1's first 0..=10000 draw is 2570: chance 2570 fails (strict), 2571 passes.
    let mut stream = FRandomStream::with_seed(1);
    let failed = regen::low_hp_triggers(
        &twenty,
        NOW_S,
        &mut stream,
        &RegenSettings {
            low_hp_20_chance: 2570,
            ..s
        },
    );
    assert_eq!(
        failed,
        LowHpOutcome {
            attempted_20: Some(NOW_S),
            ..LowHpOutcome::default()
        }
    );
    let mut stream = FRandomStream::with_seed(1);
    let fired = regen::low_hp_triggers(
        &twenty,
        NOW_S,
        &mut stream,
        &RegenSettings {
            low_hp_20_chance: 2571,
            ..s
        },
    );
    assert_eq!(
        fired,
        LowHpOutcome {
            heal: Some(40),
            skill_20: Some(500),
            attempted_20: Some(NOW_S),
            clear_under_20: true,
            ..LowHpOutcome::default()
        }
    );
    // The 10 % trigger: 2570 ≤ 2570 fires; it does not run after the 20 % one fired.
    let ten = LowHpInputs {
        skill_10: 600,
        under_10_since: NOW_S - 4,
        ..LowHpInputs::default()
    };
    let mut stream = FRandomStream::with_seed(1);
    let fired_10 = regen::low_hp_triggers(
        &ten,
        NOW_S,
        &mut stream,
        &RegenSettings {
            low_hp_10_chance: 2570,
            ..s
        },
    );
    assert_eq!(fired_10.skill_10, Some(600));
    assert_eq!(fired_10.attempted_10, Some(NOW_S));
    let both = LowHpInputs {
        skill_10: 600,
        under_10_since: NOW_S - 4,
        ..twenty
    };
    let mut stream = FRandomStream::with_seed(1);
    let first_only = regen::low_hp_triggers(&both, NOW_S, &mut stream, &s);
    assert_eq!(
        (first_only.skill_20, first_only.skill_10),
        (Some(500), None)
    );
    // The seeded 10 % chance is 10000: no draw.
    let mut stream = FRandomStream::with_seed(1);
    let certain = regen::low_hp_triggers(&ten, NOW_S, &mut stream, &s);
    assert_eq!(certain.skill_10, Some(600));
    assert_eq!(stream, FRandomStream::with_seed(1));
    // Under the threshold for 3 s only, a retry inside 60 s, or blinking: nothing.
    for quiet in [
        LowHpInputs {
            under_20_since: NOW_S - 3,
            ..twenty
        },
        LowHpInputs {
            last_20_attempt: NOW_S - 59,
            ..twenty
        },
        LowHpInputs {
            blinking: true,
            ..twenty
        },
    ] {
        let mut stream = FRandomStream::with_seed(1);
        assert!(
            regen::low_hp_triggers(&quiet, NOW_S, &mut stream, &s).is_empty(),
            "{quiet:?}"
        );
    }
}

#[test]
fn monster_regenerates_five_percent_truncated() {
    // The official gains (`official-session-mining.md` §2): Bandit Mage 3296 → 164, Stalker 2896 →
    // 144, Treant 3440 → 172, Mountain Harpie 16480 → 824, Flame Rock 16380 → 819.
    for (max, gain) in [
        (3296, 164),
        (2896, 144),
        (3440, 172),
        (16_480, 824),
        (16_380, 819),
    ] {
        let monster = unit(1, max, 0, 0);
        assert_eq!(regen::monster_tick(&monster, &settings()).unwrap(), gain);
    }
    assert_eq!(
        regen::monster_tick(&unit(3296, 3296, 0, 0), &settings()).unwrap(),
        0,
        "full"
    );
    assert_eq!(
        regen::monster_tick(&unit(0, 3296, 0, 0), &settings()).unwrap(),
        0,
        "dead"
    );
}

#[test]
fn seeded_settings_are_the_approved_values() {
    let s = settings();
    assert_eq!(s.interval, std::time::Duration::from_millis(5000));
    assert!(!s.stopped && !s.snow_war);
    assert!(s.hp_proc_on && s.mp_proc_on && s.low_hp_10_on && s.low_hp_20_on);
    assert_eq!((s.low_hp_20_chance, s.low_hp_10_chance), (5000, 10_000));
    assert_eq!(s.monster_interval, std::time::Duration::from_millis(9000));
    assert_eq!(s.monster_percent, 5);
}
