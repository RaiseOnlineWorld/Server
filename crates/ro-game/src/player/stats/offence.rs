//! Steps 2 to 4 of the recalc, the offence: the weapon damage `D` and factor `c` (`fad` §1.4),
//! the attack `m_sTotalHit` (`fad` §1.5; its tail runs after the defence, as the body interleaves
//! them) and the hit rate and evasion (`fad` §1.7).

use ro_content::ClassCoefficient;

use super::arith::{Bounds, PERCENT, cvtt, f32_of, f32_of_bits, low_i16, low_u16};
use super::items::{LEFT_HAND, RIGHT_HAND, Sums, worn_in};
use super::terms::{RecalcInput, RecalcTerms};
use super::usable::usable;
use super::{CATEGORY_PRIEST, CATEGORY_ROGUE, CATEGORY_WARRIOR, class_category, ext, kind};

/// The STR above which every point adds one attack point (`baseAP`, `fad` §1.5).
const BASE_ATTACK_STR: i32 = 150;
/// The STR whose `baseAP` is one less (`fad` §1.5).
const BASE_ATTACK_STR_EXCEPTION: i32 = 160;
/// The constant attack term (`+ 3`, `fad` §1.5).
const ATTACK_CONSTANT: i32 = 3;
/// `0.005f` (`0x3BA3D70A`): the weight of `(S + 40) × D` (`fad` §1.5).
const ATTACK_LINEAR: f32 = 0.005;
/// The `+ 40` of `(S + 40)` (`fad` §1.5).
const ATTACK_STAT_OFFSET: i32 = 40;
/// The lowest weapon damage of every class but the rogue (`fad` §1.4).
const WEAPON_DAMAGE_FLOOR: u16 = 3;
/// `1.0f` (`0x3F800000`) of the hit-rate formula (`fad` §1.7).
const HIT_RATE_ONE: f32 = 1.0;
/// `0.01f` (`0x3C23D70A`) of the hit-rate formula (`fad` §1.7).
const HIT_RATE_SCALE: f32 = 0.01;
/// `Kind / 10` of a bow and a long bow: in the left hand it replaces everything (`fad` §1.4).
const LEFT_BOW_KINDS: [i32; 2] = [7, 8];

/// `factor(Kind / 10)` (`fad` §1.4 table); `pole` is read by no branch.
fn weapon_factor(c: &ClassCoefficient, kind: i32) -> f32 {
    match kind / 10 {
        1 => c.short_sword,
        2 => c.sword,
        3 => c.axe,
        4 | 18 => c.club,
        5 => c.spear,
        7 | 8 | 10 => c.bow,
        11 => c.staff,
        14 => c.jamadar,
        _ => 0.0,
    }
}

/// The weapon damage `D`, the factor `c` and `m_HandAttack` (`fad` §1.4).
pub(super) fn weapon(bounds: &Bounds, input: &RecalcInput<'_>) -> (u16, f32, i32) {
    let terms = input.terms;
    let cat = class_category(u8::from(input.class));
    let mut hand_attack = 0i32;
    let mut c = 0.0f32;
    let mut d: u16 = 0;
    let add_damage = i32::from(terms.add_weapon_damage);
    if !terms.weapons_disabled {
        let right = worn_in(input, RIGHT_HAND);
        if let Some(r) = right
            && r.instance.duration > 0
            && usable(input, r.def)
        {
            c = weapon_factor(input.coefficient, r.def.item.kind);
            d = low_u16(i32::from(low_u16(r.def.damage)) + add_damage);
            // The content row's `Duration` column, not the instance's.
            if r.def.item.duration == 0 {
                d >>= 1;
            }
            hand_attack = bounds.add(hand_attack, i32::from(d), "hand_attack");
        }
        if let Some(l) = worn_in(input, LEFT_HAND)
            && l.instance.duration > 0
            && usable(input, l.def)
        {
            let k = l.def.item.kind / 10;
            if LEFT_BOW_KINDS.contains(&k) {
                // A bow in the left hand replaces everything.
                d = low_u16(add_damage + i32::from(low_u16(l.def.damage)));
                c = input.coefficient.bow;
            } else if cat != CATEGORY_PRIEST {
                // A priest ignores the left hand.
                let half = bounds.add(add_damage, l.def.damage, "weapon_damage") / 2;
                d = low_u16(i32::from(d) + i32::from(low_i16(half)));
                // `R.Num == 0`: no right-hand row at all.
                if cat != CATEGORY_WARRIOR && right.is_none() {
                    c = weapon_factor(input.coefficient, l.def.item.kind);
                }
            }
        }
    }
    if cat != CATEGORY_ROGUE && d < WEAPON_DAMAGE_FLOOR {
        d = WEAPON_DAMAGE_FLOOR;
    }
    (d, c, hand_attack)
}

/// `dexTotal` of `fad` §1.5: the item, clan, base, title and skill terms.
pub(super) fn dex_total(bounds: &Bounds, input: &RecalcInput<'_>, sums: &Sums) -> i32 {
    let terms = input.terms;
    let dex_base = input.stats.dexterity;
    [
        sums.stats.dexterity,
        terms.clan.dexterity,
        dex_base,
        ext(input, kind::STAT_STR, dex_base),
        ext(input, kind::STAT_DEX, dex_base),
        terms.skill_bonus.dexterity,
    ]
    .into_iter()
    .fold(0i32, |sum, v| bounds.add(sum, v, "dex_total"))
}

/// The first half of `m_sTotalHit` (`fad` §1.5, up to the floor 1).
pub(super) fn attack(
    bounds: &Bounds,
    input: &RecalcInput<'_>,
    sums: &Sums,
    d: u16,
    c: f32,
    dex_total: i32,
) -> i32 {
    let terms = input.terms;
    let str_base = input.stats.strength;
    let mut base_ap = if str_base > BASE_ATTACK_STR {
        str_base - BASE_ATTACK_STR
    } else {
        0
    };
    if str_base == BASE_ATTACK_STR_EXCEPTION {
        base_ap -= 1;
    }
    let str_total = [
        ext(input, kind::STAT_STR, str_base),
        ext(input, kind::STAT_STR_SECOND, str_base),
        terms.clan.strength,
        terms.skill_bonus.strength,
        str_base,
        sums.stats.strength,
    ]
    .into_iter()
    .fold(0i32, |sum, v| bounds.add(sum, v, "str_total"));
    let (s, add_term) = if class_category(u8::from(input.class)) == CATEGORY_ROGUE {
        (dex_total, ATTACK_CONSTANT)
    } else {
        (str_total, bounds.add(base_ap, ATTACK_CONSTANT, "attack"))
    };
    let df = f32::from(d);
    let level = f32_of(input.level);
    let x: f32 = ((df * c) * level) * f32_of_bits(s);
    let y: f32 = (f32_of_bits(bounds.add(s, ATTACK_STAT_OFFSET, "attack")) * df) * ATTACK_LINEAR;
    let t = low_u16(cvtt(x + y));
    let sum = i64::from(t) + i64::from(add_term);
    let factor = i64::from(sums.ap_bonus_amount) + PERCENT;
    let v = bounds.narrow(sum.saturating_mul(factor) / PERCENT, "total_hit");
    let mut total = bounds.add(terms.bonus_attack, v, "total_hit");
    let b = ext(input, kind::PHYSICAL_AP, total);
    let with_b = i64::from(b) + i64::from(total);
    let secondary = bounds.percent_of(
        with_b,
        i64::from(terms.attack_amount_secondary),
        "total_hit",
    );
    total = bounds.narrow(
        i64::from(secondary) + i64::from(b) + i64::from(total),
        "total_hit",
    );
    total.max(1)
}

/// The second half of `m_sTotalHit` (`fad` §1.5, after the defence).
pub(super) fn attack_tail(bounds: &Bounds, terms: &RecalcTerms, mut total: i32) -> i32 {
    if terms.add_weapon_damage > 0 {
        total = bounds.add(total, 1, "total_hit");
    }
    if terms.debuff.active {
        total = bounds
            .percent_of(
                i64::from(terms.debuff.attack_percent),
                i64::from(total),
                "total_hit",
            )
            .max(1);
    }
    // No lower clamp after this (`fad` §1.5).
    let raised = bounds.percent_of(
        i64::from(total),
        i64::from(terms.final_attack_percent),
        "total_hit",
    );
    if terms.capped_attack_percent == 0 {
        return raised;
    }
    // `Frenzy`'s share of the same attack, up to its cap (`guessed`).
    let gain = bounds.percent_of(
        i64::from(total),
        i64::from(terms.capped_attack_percent),
        "total_hit",
    );
    bounds.add(raised, gain.min(terms.attack_gain_cap), "total_hit")
}

/// `(((factor × level) × dexTotal) + 1.0) × item rate × ((amount / 100) × 0.01)` (`fad` §1.7), the
/// amount divided as an integer.
pub(super) fn rate(factor: f32, level: i32, dex_total: i32, item_rate: i32, amount: u8) -> f32 {
    let whole = f32::from(amount / 100);
    ((((factor * f32_of(level)) * f32_of(dex_total)) + HIT_RATE_ONE) * f32_of(item_rate))
        * (whole * HIT_RATE_SCALE)
}
