//! Step 5 of the recalc: maximum HP and MP (`ComputeMaxHP` `0x1457BE520`, `ComputeMaxMP`
//! `0x1457BE870`; `docs/phase-3/blockers.md` "Step 1 — offset group 2" and "group 2 CONFIRMED"),
//! and the maximum weight in its Phase 1 form.
//!
//! The residual read R-1 settled the integer `S / 5` and `M / 5`, the literal `+ 30` of MP, the cut
//! of the base to `i16` before the full-width terms, the STA cap of 182 for class category 2 and
//! the two MP paths. Phase 4 Task 23 read both bodies instruction by instruction
//! (`docs/phase-4/re-combat.md`, RE-12 addendum), and the float part follows them: maximum HP has its
//! factor term in single precision and the rest in double, maximum MP is single precision
//! throughout; both in the bodies' order. The cap of maximum HP is there too.

use super::arith::{Bounds, cvtt, cvtt64, f32_of, low_i16};
use super::items::Sums;
use super::terms::RecalcInput;
use super::{CATEGORY_ROGUE, class_category, ext, kind};
use crate::player::PlayerError;

/// Weight of the level and STA in the linear HP term (`0.1` in double precision, `0x148EE8DF8`).
const LINEAR_FACTOR: f64 = 0.1;
/// Weight of the level in the stamina path of MP (`0.1` in single precision, `0x148EDF154`).
const LINEAR_FACTOR_STAMINA_MP: f32 = 0.1;
/// Weight of the level in the intelligence path of MP (`0.2`, `0x148EF433C`).
const LINEAR_FACTOR_MP: f32 = 0.2;
/// Divisor of the stat in the integer term of maximum HP and MP (unsigned division, R-1).
const FLOOR_DIVISOR: u32 = 5;
/// Constant term of maximum HP (`20.0`, `0x148F77438`).
const HP_CONSTANT: f64 = 20.0;
/// Constant term of the intelligence path of MP (`20.0`, `0x148EDF278`).
const MP_CONSTANT: f32 = 20.0;
/// The literal `0x1E` the MP body adds to INT (R-1 answer 1).
const MP_INT_OFFSET: i32 = 30;
/// The lowest stat of either MP path (`0x14`, `0x1457BE9D8` and `0x1457BEA69`).
const MP_STAT_MINIMUM: i32 = 20;
/// The lowest `S` of maximum HP.
const HP_STAT_MINIMUM: i32 = 5;
/// The STA cap of maximum HP for class category 2 (`0xB6`, R-1 answer 4).
const ROGUE_STAMINA_CAP: i32 = 182;
/// The highest maximum HP of everyone but a full GM (`0x3E80`, `0x1457BE7B6`). The body takes it from
/// the setting `0x14BEEB66C` when the switch `0x14BEEB66A` is on; the build's own values are on and
/// 16000, the same. A second setting (`0x14BEEB670`, 14300) replaces it for a player whose byte
/// `+0x1604` is not 0: what sets that byte is not known, so it is not applied (registered).
const MAX_HEALTH_CAP: i32 = 16_000;
/// The lowest maximum HP.
const MAX_HEALTH_MINIMUM: i32 = 1;
/// Weight points per point of STR plus level (`0x32`, `0x1457C177D`).
const WEIGHT_PER_POINT: i32 = 50;

/// The truncated float part of a maximum, cut to `i16`, then widened (R-1 answer 3).
pub(super) fn cut_base(whole: i32) -> i32 {
    i32::from(low_i16(whole))
}

/// `S / 5` as an unsigned division (R-1 answer 2).
fn fifth(s: i32) -> i32 {
    let [a, b, c, d] = (u32::from_le_bytes(s.to_le_bytes()) / FLOOR_DIVISOR).to_le_bytes();
    i32::from_le_bytes([a, b, c, d])
}

/// The stamina of both bodies: base STA, capped at 182 for class category 2, plus the item, title
/// and skill terms. Each body has its own lowest value.
pub(super) fn stamina(bounds: &Bounds, input: &RecalcInput<'_>, sums: &Sums) -> i32 {
    let terms = input.terms;
    let mut base = input.stats.stamina;
    if class_category(u8::from(input.class)) == CATEGORY_ROGUE {
        base = base.min(ROGUE_STAMINA_CAP);
    }
    [
        base,
        sums.stats.stamina,
        ext(input, kind::STAT_HP, input.stats.stamina),
        ext(input, kind::STAT_STR, input.stats.stamina),
        terms.skill_bonus.stamina,
    ]
    .into_iter()
    .fold(0i32, |sum, v| bounds.add(sum, v, "stamina"))
}

/// `MaxHp` (`ComputeMaxHP` `0x1457BE520`).
pub(super) fn max_health(
    bounds: &Bounds,
    input: &RecalcInput<'_>,
    sums: &Sums,
    stamina: i32,
) -> i32 {
    let terms = input.terms;
    let s = stamina.max(HP_STAT_MINIMUM);
    let l = f32_of(input.level);
    let quadratic = l * input.coefficient.health_factor * l * f32_of(s);
    let linear = f64::from(bounds.narrow(i64::from(input.level) * i64::from(s), "max_health"));
    let base = cut_base(cvtt64(
        (f64::from(quadratic) + linear * LINEAR_FACTOR)
            + (f64::from(terms.max_health_base_flat) + HP_CONSTANT + f64::from(fifth(s))),
    ));
    let total = [
        base,
        ext(input, kind::MAX_HP, base),
        terms.max_health_flat,
        terms.clan.max_health,
        sums.max_health,
    ]
    .into_iter()
    .fold(0i32, |sum, v| bounds.add(sum, v, "max_health"));
    let capped = if terms.full_gm {
        total
    } else {
        total.min(MAX_HEALTH_CAP)
    };
    bounds
        .add(capped, terms.max_health_after_cap, "max_health")
        .max(MAX_HEALTH_MINIMUM)
}

/// `MaxMana` (`ComputeMaxMP` `0x1457BE870`): the intelligence path when the class's intelligence
/// factor is non-zero, else the stamina path.
pub(super) fn max_mana(
    bounds: &Bounds,
    input: &RecalcInput<'_>,
    sums: &Sums,
    stamina: i32,
) -> Result<i32, PlayerError> {
    let terms = input.terms;
    let l = f32_of(input.level);
    let mp = input.coefficient.intelligence_mana_factor;
    let sp = input.coefficient.stamina_mana_factor;
    let flat = f32_of(terms.max_mana_base_flat);
    let base = if mp != 0.0 {
        let m = [
            input.stats.intelligence,
            MP_INT_OFFSET,
            sums.stats.intelligence,
            ext(input, kind::STAT_STR, input.stats.intelligence),
            ext(input, kind::STAT_INT, input.stats.intelligence),
            terms.skill_bonus.intelligence,
        ]
        .into_iter()
        .fold(0i32, |sum, v| bounds.add(sum, v, "intelligence"))
        .max(MP_STAT_MINIMUM);
        cut_base(cvtt(
            ((l * mp + LINEAR_FACTOR_MP) * l * f32_of(m) + f32_of(fifth(m))) + (flat + MP_CONSTANT),
        ))
    } else if sp != 0.0 {
        // The stamina path: constant 0.1 and no `+ 20` (R-1 answer 5).
        let s = stamina.max(MP_STAT_MINIMUM);
        cut_base(cvtt(
            ((l * sp + LINEAR_FACTOR_STAMINA_MP) * l * f32_of(s) + f32_of(fifth(s))) + flat,
        ))
    } else {
        return Err(PlayerError::NoManaFactor(input.coefficient.class_code));
    };
    Ok([
        base,
        ext(input, kind::MAX_MP, base),
        terms.max_mana_flat,
        terms.clan.max_mana,
        sums.max_mana,
    ]
    .into_iter()
    .fold(0i32, |sum, v| bounds.add(sum, v, "max_mana")))
}

/// `m_sMaxWeight` as the body writes it inline (`0x1457C1764`): `(level + STR + item STR) × 50`, raised
/// by the active premium's percent of it (property 13, truncated, `0x1457C17AF`), then the limited
/// weight bonus of the gear, which no percent raises (captured: 19350 with the 250 of a set and 18900
/// with one piece of it less). The other percent term (`+0x12A4` above 100) has no writer here yet
/// (G-P4-26).
pub(super) fn max_weight(bounds: &Bounds, input: &RecalcInput<'_>, sums: &Sums) -> i32 {
    let points =
        i64::from(input.stats.strength) + i64::from(sums.stats.strength) + i64::from(input.level);
    let bare = points * i64::from(WEIGHT_PER_POINT);
    bounds.narrow(
        crate::premium::raised(bare, input.terms.max_weight_percent)
            .saturating_add(i64::from(sums.gear.max_weight)),
        "max_weight",
    )
}
