//! The ports of the client's bodies against the specifications' vectors (K141 porting rule 8).

use std::time::Instant;

use ro_game::combat::damage::{Terms, get_damage, hit_b, leech, terms};
use ro_game::combat::elemental::{Drains, chance_roll, get_magic_damage};
use ro_game::combat::hit_roll::{HitBand, band_of, get_hit_rate};
use ro_game::combat::mitigation::{get_ac_damage, staff_defence_damage};
use ro_game::combat::stats::{CombatFields, WeaponColumn};
use ro_game::random_stream::{FRandomStream, UnitStreams, fraction_of};
use ro_protocol::enums::UnitType;

use super::*;

fn streams(seed: u32) -> UnitStreams {
    UnitStreams {
        a: FRandomStream::with_seed(seed),
        b: FRandomStream::with_seed(seed),
    }
}

fn now() -> Instant {
    Instant::now()
}

#[test]
fn random_stream_matches_the_client_vectors() {
    // fad §5, fsd §3, fpl §7.
    let mut s = FRandomStream::with_seed(0);
    assert_eq!(s.step(), 0x3619_636B);
    assert_eq!(fraction_of(0x3619_636B), 0.211_324_81_f32);
    assert_eq!(fraction_of(0x41CC_E7A0), 0.257_032_75_f32);
    assert_eq!(fraction_of(0x956D_2A43), 0.583_696_96_f32);
    let mut s = FRandomStream::with_seed(0x3619_636B);
    assert_eq!(s.rand_range(0, 54), 33);
    assert_eq!(s.seed, 0x9D6F_2492);
    let mut s = FRandomStream::with_seed(0);
    let chain: Vec<i32> = (0..4).map(|_| s.rand_range(0, 100)).collect();
    assert_eq!(chain, [21, 62, 96, 97]);
    assert_eq!(s.seed, 0xF6FF_3A94);
    let mut s = FRandomStream::with_seed(12_345);
    assert_eq!(s.rand_range(1, 10_000), 4761);
    assert_eq!(s.seed, 0x79DB_C338);
    // fpl §7: a chain from seed 1.
    let mut s = FRandomStream::with_seed(1);
    assert_eq!(
        [
            s.rand_range(1, 10_000),
            s.rand_range(70, 100),
            s.rand_range(1, 9),
            s.rand_range(1, 2)
        ],
        [2571, 79, 1, 1]
    );
    // fpl §7: stream B from the constructor's derivation: (trunc(frac(A.Seed) × 999001) + 1000) ^ s.
    let u = UnitStreams::seeded(0);
    assert_eq!((u.a.initial_seed, u.a.seed), (0, 0x3619_636B));
    assert_eq!((u.b.initial_seed, u.b.seed), (0x33C91, 0x33C91));
    let u = UnitStreams::seeded(12_345);
    assert_eq!(u.a.seed, 0x79DB_C338);
    assert_eq!(u.b.seed, 0x7754C);
}

#[test]
fn empty_range_takes_no_draw() {
    let mut s = FRandomStream::with_seed(77);
    assert_eq!(s.rand_range(5, 4), 5);
    assert_eq!(s.rand_range(0, -1), 0);
    assert_eq!(s.seed, 77, "no draw");
    // A one-value range draws.
    assert_eq!(s.rand_range(0, 0), 0);
    assert_ne!(s.seed, 77);
}

#[test]
fn hit_roll_bands_match_the_rate_rows() {
    // fad §4: n = 2113, 2570, 5836, 6743 for the four seeds.
    let seeds = [0, 1, 0x1234_5678, 0xDEAD_BEEF];
    let expect = [
        (2.0_f32, [2, 2, 3, 3]),
        (0.4, [3, 3, 3, 3]),
        (0.1, [3, 3, 4, 4]),
    ];
    for (rate, bands) in expect {
        for (seed, band) in seeds.into_iter().zip(bands) {
            let mut s = streams(seed);
            assert_eq!(
                get_hit_rate(UnitType::UnitPlayer, &mut s, rate).number(),
                band,
                "rate {rate} seed {seed:#x}"
            );
        }
    }
    // Each row's bounds (fad §4 table), and NaN falls to the last row.
    let rows: [(f32, [i32; 3]); 9] = [
        (5.0, [3499, 7499, 9799]),
        (3.0, [2499, 5999, 9599]),
        (2.0, [1999, 4999, 9399]),
        (1.25, [1499, 3999, 9199]),
        (0.8, [999, 2999, 8999]),
        (0.5, [799, 2499, 7999]),
        (0.33, [599, 1999, 6999]),
        (0.2, [399, 1499, 5999]),
        (0.1, [199, 999, 4999]),
    ];
    for (rate, [a, b, c]) in rows {
        assert_eq!(band_of(rate, a), HitBand::GreatSuccess);
        assert_eq!(band_of(rate, a + 1), HitBand::Success);
        assert_eq!(band_of(rate, b), HitBand::Success);
        assert_eq!(band_of(rate, b + 1), HitBand::Normal);
        assert_eq!(band_of(rate, c), HitBand::Normal);
        assert_eq!(band_of(rate, c + 1), HitBand::Fail, "rate {rate}");
    }
    assert_eq!(band_of(f32::NAN, 5000), HitBand::Fail);
    assert_eq!(band_of(f32::NAN, 4999), HitBand::Normal);
}

#[test]
fn hit_roll_uses_stream_b_for_a_non_player() {
    let mut s = UnitStreams {
        a: FRandomStream::with_seed(0),
        b: FRandomStream::with_seed(0xDEAD_BEEF),
    };
    // Stream B (n 6743): band 3 at rate 2.0; stream A untouched.
    assert_eq!(
        get_hit_rate(UnitType::UnitMonster, &mut s, 2.0),
        HitBand::Normal
    );
    assert_eq!(s.a.seed, 0);
    assert_ne!(s.b.seed, 0xDEAD_BEEF);
    // A player rolls on stream A (n 2113): band 2.
    assert_eq!(
        get_hit_rate(UnitType::UnitPlayer, &mut s, 2.0),
        HitBand::Success
    );
    assert_eq!(s.a.seed, 0x3619_636B);
}

/// The landed damages of `a` on `t` over the seeds 0 … 2999: (least, most).
fn sweep(a: &CombatFields, t: &CombatFields) -> (i32, i32) {
    let settings = settings();
    let mut seen = Vec::new();
    for seed in 0..3000 {
        let mut s = streams(seed);
        let out = get_damage(a, t, None, &mut s, &settings, now()).unwrap();
        if out.band.is_some_and(HitBand::lands) {
            seen.push(out.damage);
        }
    }
    assert!(seen.len() > 2500, "{}", seen.len());
    (*seen.iter().min().unwrap(), *seen.iter().max().unwrap())
}

/// One worked example: attacker, target, (ac, ap, hitB), the landed range.
type Example = (CombatFields, CombatFields, (i32, i32, i32), (i32, i32));

#[test]
fn basic_damage_matches_the_worked_examples() {
    // fad §2.7, examples 1–5: (ac, ap, hitB) and the landed range (halved against a player).
    let p57 = player(57, 511, 136);
    let cases: Vec<Example> = vec![
        (
            p57.clone(),
            player(57, 511, 136),
            (136, 51_100, 271),
            (115, 123),
        ),
        (
            player(82, 1332, 341),
            player(82, 1332, 341),
            (341, 133_200, 458),
            (194, 208),
        ),
        (
            player(57, 85, 136),
            player(57, 511, 136),
            (136, 8500, 45),
            (19, 20),
        ),
        (p57.clone(), monster(20), (20, 51_100, 393), (334, 357)),
        (
            {
                let mut a = p57.clone();
                a.attack_bonus_by_type.0[4] = 10; // rune ATTACKBONUSBYPRIEST
                a
            },
            {
                let mut t = player(57, 511, 136);
                t.defence_bonus_by_type.0[4] = 5; // rune ACBONUSBYPRIEST
                t
            },
            (142, 56_210, 294),
            (124, 133),
        ),
    ];
    for (a, t, (ac, ap, hb), range) in cases {
        assert_eq!(terms(&a, &t).unwrap(), Terms::Computed { ac, ap });
        assert_eq!(hit_b(ac, ap).unwrap(), hb);
        assert_eq!(sweep(&a, &t), range, "hitB {hb}");
    }
}

#[test]
fn basic_damage_with_fixed_seeds_matches() {
    // fad §2.7, example 1: seed before → band, damage halved, seed after.
    let a = player(57, 511, 136);
    let t = player(57, 511, 136);
    let settings = settings();
    for (seed, band, halved, after) in [
        (0, HitBand::Success, 120, 0x9D6F_2492),
        (1, HitBand::Success, 117, 0x51D3_D78B),
        (0x1234_5678, HitBand::Normal, 122, 0xDD56_AF4A),
        (0xDEAD_BEEF, HitBand::Normal, 120, 0xA48C_0909),
    ] {
        let mut s = streams(seed);
        let out = get_damage(&a, &t, None, &mut s, &settings, now()).unwrap();
        assert_eq!((out.band, out.damage), (Some(band), halved), "{seed:#x}");
        assert_eq!(s.a.seed, after, "{seed:#x}");
    }
}

#[test]
fn special_passive_ac_percent_examples() {
    // fad §2.7: 136 + 20 − 27 = 129 at 80 %; 136 + 40 = 176 at 130 %.
    let a = player(57, 511, 136);
    let mut t = player(57, 511, 136);
    t.ac_amount = 20;
    t.special_passive_ac_percent = 80;
    assert!(matches!(
        terms(&a, &t).unwrap(),
        Terms::Computed { ac: 129, .. }
    ));
    t.ac_amount = 0;
    t.special_passive_ac_percent = 130;
    assert!(matches!(
        terms(&a, &t).unwrap(),
        Terms::Computed { ac: 176, .. }
    ));
}

#[test]
fn game_master_basic_hit_returns_the_tunable() {
    let mut a = player(57, 511, 136);
    a.authority = 0;
    let t = player(57, 511, 136);
    let mut s = streams(0);
    let out = get_damage(&a, &t, None, &mut s, &settings(), now()).unwrap();
    // 32500 (0x14BEEB520), not halved; only the hit roll drew.
    assert_eq!(out.damage, 32_500);
    assert_eq!(s.a.seed, 0x3619_636B);
}

#[test]
fn there_is_no_damage_floor_or_cap() {
    let settings = settings();
    // hitB 0 (200 / 2240): a landed hit deals 0, no "at least 1".
    let a = player(57, 1, 136);
    let t = player(57, 511, 2000);
    let mut s = streams(0);
    let out = get_damage(&a, &t, None, &mut s, &settings, now()).unwrap();
    assert!(out.band.unwrap().lands());
    assert_eq!(out.damage, 0);
    // The same against a monster (no halving that could hide a floor of 1).
    let mut s = streams(0);
    let out = get_damage(&a, &monster(2000), None, &mut s, &settings, now()).unwrap();
    assert!(out.band.unwrap().lands());
    assert_eq!(out.damage, 0);
    // hitB 50000: no cap and no 16-bit cut on a basic hit.
    let a = player(85, 60_000, 0);
    let mut s = streams(0);
    let out = get_damage(&a, &monster(0), None, &mut s, &settings, now()).unwrap();
    assert!(out.damage > i32::from(i16::MAX), "{}", out.damage);
}

#[test]
fn miss_still_passes_zero_through_the_elemental_add_on() {
    let mut a = player(57, 511, 136);
    a.equipment.right = paladin_club();
    // A NaN rate takes the last row: n 5836 of seed 0x12345678 fails.
    a.hit_rate = f32::NAN;
    let mut s = streams(0x1234_5678);
    let out = get_damage(&a, &monster(20), None, &mut s, &settings(), now()).unwrap();
    assert_eq!(out.band, Some(HitBand::Fail));
    // fsd §4.7 example 1: 0 in, level 57, poison 42 → 83.
    assert_eq!(out.damage, 83);
}

#[test]
fn damage_is_halved_against_a_player_after_mitigation() {
    let settings = settings();
    let mut a = player(57, 511, 136);
    let mut t = player(57, 511, 136);
    let mut s = streams(0);
    assert_eq!(
        get_damage(&a, &t, None, &mut s, &settings, now())
            .unwrap()
            .damage,
        120
    );
    // A sword (kind 21) against sword resistance 30: 240 → 240 + 2 × idiv(7200, −200) = 168 → 84.
    a.equipment.right = worn(120_010_041, 21, 114, 0, [0; 9]);
    t.weapon_defence.rows[0][WeaponColumn::Sword.index()] = 30;
    let mut s = streams(0);
    assert_eq!(
        get_damage(&a, &t, None, &mut s, &settings, now())
            .unwrap()
            .damage,
        84
    );
}

/// `get_magic_damage` of a level-`level` attacker with one weapon whose bonus kind `kind` is
/// `amount`, on `t`.
fn elemental(level: u8, kind: usize, amount: i16, damage: i32, t: &CombatFields) -> i32 {
    let mut a = player(level, 511, 136);
    let mut bonus = [0_i16; 9];
    bonus[kind] = amount;
    a.equipment.right = worn(146_110_047, 42, 149, 0, bonus);
    let mut s = FRandomStream::with_seed(0);
    get_magic_damage(&a, damage, t, 0, &mut s, &settings())
        .unwrap()
        .0
}

#[test]
fn elemental_add_on_matches_the_worked_examples() {
    // fsd §4.7 (poison is kind 4; the poison resistance is index 5).
    let poison = |r: i32, player_target: bool| {
        let mut t = if player_target {
            player(82, 1332, 341)
        } else {
            monster(0)
        };
        t.resistances[5] = r;
        t
    };
    assert_eq!(elemental(57, 4, 42, 0, &poison(0, false)), 83);
    assert_eq!(elemental(82, 4, 70, 0, &poison(0, false)), 201);
    assert_eq!(elemental(57, 4, 42, 378, &poison(50, false)), 447);
    assert_eq!(elemental(82, 4, 70, 100, &poison(260, true)), 210);
    assert_eq!(elemental(82, 4, 70, 100, &poison(260, false)), 197);
    // Truncation after every element: fire 29 and poison 29 at level 50 give 49 each; the sum is
    // 98, not the 99 of one truncation.
    let mut a = player(50, 511, 136);
    a.equipment.right = worn(146_110_047, 42, 149, 0, [0, 29, 0, 0, 29, 0, 0, 0, 0]);
    let mut s = FRandomStream::with_seed(0);
    let (damage, _) = get_magic_damage(&a, 0, &monster(0), 0, &mut s, &settings()).unwrap();
    assert_eq!(damage, 98);
    // A shield adds no elemental damage.
    a.equipment.right = worn(146_110_047, 61, 149, 0, [0, 29, 0, 0, 29, 0, 0, 0, 0]);
    let (damage, _) = get_magic_damage(&a, 0, &monster(0), 0, &mut s, &settings()).unwrap();
    assert_eq!(damage, 0);
}

#[test]
fn resistance_cap_200_applies_only_against_a_player() {
    let mut player_target = player(82, 1332, 341);
    player_target.resistances[5] = 260;
    let mut monster_target = monster(0);
    monster_target.resistances[5] = 260;
    // 16100 / 450 = 35 (capped) → 210; 16100 / 510 = 31 → 197.
    assert_eq!(elemental(82, 4, 70, 100, &player_target), 210);
    assert_eq!(elemental(82, 4, 70, 100, &monster_target), 197);
    // A resistance sum at or below −250 is a content error, never a division.
    monster_target.resistances[5] = -250;
    let mut a = player(82, 1332, 341);
    a.equipment.right = worn(146_110_047, 42, 149, 0, [0, 0, 0, 0, 70, 0, 0, 0, 0]);
    let mut s = FRandomStream::with_seed(0);
    assert!(get_magic_damage(&a, 100, &monster_target, 0, &mut s, &settings()).is_err());
}

#[test]
fn drain_roll_at_10000_takes_no_draw() {
    let mut s = FRandomStream::with_seed(0);
    assert!(chance_roll(&mut s, 10_000));
    assert_eq!(s.seed, 0, "no draw");
    // fsd §4.7: seed 0 draws 2113: 2500 succeeds, 2000 fails.
    let mut s = FRandomStream::with_seed(0);
    assert!(chance_roll(&mut s, 2500));
    assert_eq!(s.seed, 0x3619_636B);
    let mut s = FRandomStream::with_seed(0);
    assert!(!chance_roll(&mut s, 2000));
    // Seed 12345 draws 4760 (fsd §3).
    let mut s = FRandomStream::with_seed(12_345);
    assert!(chance_roll(&mut s, 4760));
    let mut s = FRandomStream::with_seed(12_345);
    assert!(!chance_roll(&mut s, 4759));
}

#[test]
fn weapon_kind_mitigation_matches_the_examples() {
    // fad §3, examples 1–5.
    let settings = settings();
    let with = |kind: u8| {
        let mut a = player(57, 511, 136);
        a.equipment.right = worn(1, kind, 149, 0, [0; 9]);
        a
    };
    let player_with = |column: WeaponColumn, s: i32| {
        let mut t = player(57, 511, 136);
        t.weapon_defence.rows[0][column.index()] = s;
        t
    };
    assert_eq!(
        get_ac_damage(
            &with(21),
            300,
            &player_with(WeaponColumn::Sword, 30),
            &settings
        )
        .unwrap(),
        210
    );
    assert_eq!(
        get_ac_damage(
            &with(21),
            215,
            &player_with(WeaponColumn::Sword, 33),
            &settings
        )
        .unwrap(),
        145
    );
    assert_eq!(
        get_ac_damage(
            &with(11),
            300,
            &player_with(WeaponColumn::Dagger, 25),
            &settings
        )
        .unwrap(),
        228,
        "not 225: the order of truncation"
    );
    assert_eq!(
        get_ac_damage(
            &with(140),
            300,
            &player_with(WeaponColumn::Jamadar, 30),
            &settings
        )
        .unwrap(),
        255
    );
    let mut m = monster(0);
    m.weapon_defence.rows[0][WeaponColumn::Mace.index()] = 15;
    assert_eq!(get_ac_damage(&with(42), 300, &m, &settings).unwrap(), 255);
    // The three rows are summed against a player: skill 10 + secondary 5 + item 15 = 30.
    let mut t = player(57, 511, 136);
    t.weapon_defence.rows[0][WeaponColumn::Sword.index()] = 15;
    t.weapon_defence.rows[1][WeaponColumn::Sword.index()] = 10;
    t.weapon_defence.rows[2][WeaponColumn::Sword.index()] = 5;
    assert_eq!(get_ac_damage(&with(21), 300, &t, &settings).unwrap(), 210);
    // Against a monster only row 0 counts.
    let mut m = monster(0);
    m.weapon_defence.rows[1][WeaponColumn::Mace.index()] = 15;
    assert_eq!(get_ac_damage(&with(42), 300, &m, &settings).unwrap(), 300);
}

/// The staff defence scrolls (`BuffType` 233, 234; guessed): against a player's worn staff the sword column's
/// form, `dmg + 2 × trunc(s × dmg ÷ (−200))`; nothing against another weapon, a monster's hit or a monster.
#[test]
fn the_staff_defence_lowers_the_hit_of_a_staff_alone() {
    let with = |kind: u8| {
        let mut a = player(57, 511, 136);
        a.equipment.right = worn(1, kind, 149, 0, [0; 9]);
        a
    };
    let mut t = player(57, 511, 136);
    t.staff_defence = 5;
    assert_eq!(staff_defence_damage(&with(110), 300, &t).unwrap(), 286);
    t.staff_defence = 30;
    assert_eq!(staff_defence_damage(&with(110), 300, &t).unwrap(), 210);
    assert_eq!(
        staff_defence_damage(&with(21), 300, &t).unwrap(),
        300,
        "a sword"
    );
    let mut m = monster(0);
    m.staff_defence = 30;
    assert_eq!(
        staff_defence_damage(&with(110), 300, &m).unwrap(),
        300,
        "on a monster"
    );
    let mut bare = player(57, 511, 136);
    bare.staff_defence = 0;
    assert_eq!(
        staff_defence_damage(&with(110), 300, &bare).unwrap(),
        300,
        "vacuum guard: 0 is neutral"
    );
}

#[test]
fn leech_burn_reflect_carry_the_register_as_the_body() {
    let drains = Drains {
        hp_leech: 10,
        mp_leech: 0,
        mp_burn: 20,
        reflect: 30,
    };
    // Against a player: heal |200 × 10 / 100| = 20; burn −40; the reflect adds the register the
    // burn left: |60 + (−40)| = 20 (0x145779462 ADD EAX, EBX).
    let out = leech(200, &player(57, 511, 136), drains).unwrap();
    assert_eq!(
        (out.attacker_heal, out.target_mana, out.reflect),
        (20, -40, 20)
    );
    // Without a burn the register is the heal: |60 + 20| = 80.
    let out = leech(
        200,
        &player(57, 511, 136),
        Drains {
            mp_burn: 0,
            ..drains
        },
    )
    .unwrap();
    assert_eq!(out.reflect, 80);
    // Burn and reflect apply against a player only.
    let out = leech(200, &monster(0), drains).unwrap();
    assert_eq!(
        (out.attacker_heal, out.target_mana, out.reflect),
        (20, 0, 0)
    );
}

#[test]
fn draw_order_is_the_bodys() {
    // The hit roll, the spread, (the drain rolls,) the chance bonus roll, the rune critical roll.
    let mut a = player(57, 511, 136);
    a.damage_bonus_chance = 10_000;
    a.damage_bonus_rate = 10;
    a.rune_critical_chance = 100;
    let t = player(57, 511, 136);
    let settings = settings();
    let mut s = streams(0);
    let out = get_damage(&a, &t, None, &mut s, &settings, now()).unwrap();
    // Seed 0: n 2113, r 33 (240 → 120), chance 9573 ≤ 10000: +10 % → 132, rune 9649 ≤ 10000: +25 %
    // → 165; four draws: the fourth state of the chain from 0.
    assert_eq!(s.a.seed, 0xF6FF_3A94);
    assert_eq!(out.damage, 165);
    assert!(out.side.rune_critical.is_some());
    // A drain amount with a chance below 10000 draws between the spread and the chance roll.
    let mut a2 = a.clone();
    a2.equipment.right = worn(1, 42, 149, 0, [0, 0, 0, 0, 0, 5, 0, 0, 0]);
    a2.equipment.right.drains.hp_leech = 5000;
    let mut s2 = streams(0);
    let _ = get_damage(&a2, &t, None, &mut s2, &settings, now()).unwrap();
    let mut chain = FRandomStream::with_seed(0);
    for _ in 0..5 {
        chain.step();
    }
    assert_eq!(s2.a.seed, chain.seed);
    // An armed rune critical against a monster is not rolled (it lives in the player-target arm).
    let mut s3 = streams(0);
    let _ = get_damage(&a, &monster(0), None, &mut s3, &settings, now()).unwrap();
    let mut chain = FRandomStream::with_seed(0);
    for _ in 0..3 {
        chain.step();
    }
    assert_eq!(s3.a.seed, chain.seed);
}
