//! The live branches of the ported bodies that the worked examples do not reach (review m-4): the
//! family types' fixed damages and their bonus (`fad` §2.2, a monster's `+0xF14` from its stat
//! row), the special rank (`+0xF18 == 0xFF`), the +10 % against a priest (`fad` §2.6). Each is
//! checked against an equivalent input whose result the anchors already fix, so no value is taken
//! from a run.

use std::time::Instant;

use ro_game::combat::damage::get_damage;
use ro_game::combat::stats::CombatFields;
use ro_game::random_stream::{FRandomStream, UnitStreams};

use super::{monster, player, settings};

/// The seeds of `fad` §2.7's fixed-seed vectors.
const SEEDS: [u32; 4] = [0, 1, 0x1234_5678, 0xDEAD_BEEF];
/// `+0x2AAE` = `+0x29B2 + 252`: the attack bonus against every monster.
const ALL_MONSTERS: usize = 252;
/// `+0x2AAF` = `+0x29B2 + 253`: the attack bonus against a special monster.
const SPECIAL_MONSTERS: usize = 253;

fn streams(seed: u32) -> UnitStreams {
    UnitStreams {
        a: FRandomStream::with_seed(seed),
        b: FRandomStream::with_seed(seed),
    }
}

/// `GetDamage` of a basic attack from `a` on `t` with both streams at `seed`: the damage and the
/// streams after.
fn hit(a: &CombatFields, t: &CombatFields, seed: u32) -> (i32, UnitStreams) {
    let mut s = streams(seed);
    let out = get_damage(a, t, None, &mut s, &settings(), Instant::now()).unwrap();
    (out.damage, s)
}

#[test]
fn family_types_197_to_202_deal_their_fixed_damage_without_a_draw() {
    let a = player(57, 511, 136);
    for (family, fixed) in [
        (197, 1),
        (200, 1),
        (198, 10),
        (201, 10),
        (199, 20),
        (202, 20),
    ] {
        let mut t = monster(20);
        t.family_type = family;
        assert_eq!(hit(&a, &t, 0), (fixed, streams(0)), "family {family}");
    }
}

#[test]
fn a_family_type_from_10_to_249_scales_the_base_by_the_attackers_bonus() {
    // base = m_bAttackAmount × m_sTotalHit, so a bonus of 100 % equals a doubled attack.
    let mut a = player(57, 511, 136);
    a.attack_bonus_by_type.0[9] = 100;
    a.attack_bonus_by_type.0[50] = 100;
    a.attack_bonus_by_type.0[250] = 100;
    let doubled = player(57, 1022, 136);
    let plain_attacker = player(57, 511, 136);
    let plain = monster(20);
    let mut t = monster(20);
    for seed in SEEDS {
        t.family_type = 50;
        assert_eq!(
            hit(&a, &t, seed),
            hit(&doubled, &plain, seed),
            "seed {seed}"
        );
        // Family types 9 and 250 index nothing.
        for family in [9, 250] {
            t.family_type = family;
            assert_eq!(
                hit(&a, &t, seed),
                hit(&plain_attacker, &plain, seed),
                "family {family}"
            );
        }
    }
}

#[test]
fn a_special_rank_takes_the_special_bonus_instead_of_the_all_monster_bonus() {
    let doubled = player(57, 1022, 136);
    let plain_attacker = player(57, 511, 136);
    let plain = monster(20);
    let mut special = monster(20);
    special.rank = 0xFF;
    let mut special_bonus = player(57, 511, 136);
    special_bonus.attack_bonus_by_type.0[SPECIAL_MONSTERS] = 100;
    let mut all_bonus = player(57, 511, 136);
    all_bonus.attack_bonus_by_type.0[ALL_MONSTERS] = 100;
    for seed in SEEDS {
        // Rank 0xFF: the special byte, not the all-monster one.
        assert_eq!(
            hit(&special_bonus, &special, seed),
            hit(&doubled, &plain, seed)
        );
        assert_eq!(
            hit(&all_bonus, &special, seed),
            hit(&plain_attacker, &plain, seed)
        );
        // Another rank: the all-monster byte, not the special one.
        assert_eq!(
            hit(&special_bonus, &plain, seed),
            hit(&plain_attacker, &plain, seed)
        );
        assert_eq!(hit(&all_bonus, &plain, seed), hit(&doubled, &plain, seed));
    }
}

#[test]
fn a_priest_target_with_more_than_150_int_takes_10_percent_more() {
    let a = player(57, 511, 136);
    // Class 112: the priest line. Seed 0 against a player: 120 (`fad` §2.7, the halving).
    let mut t = player(57, 511, 136);
    t.base.intelligence = 150;
    assert_eq!(hit(&a, &t, 0).0, 120);
    t.base.intelligence = 151;
    // idiv((10 + 100) × 120, 100) = 132.
    assert_eq!(hit(&a, &t, 0).0, 132);
    // A warrior target (class 105) with the same INT: no bonus.
    t.class_id = 105;
    assert_eq!(hit(&a, &t, 0).0, 120);
}
