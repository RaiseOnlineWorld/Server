//! The skill legs of `GetDamage` (`0x1457A79E0`; `fad` §2.5, `fsd` §6.2, §6.3; K141): the weapon
//! skill (type 1) and the arrow (type 2, and the six arrow-area skills the body hard-codes into the
//! type-2 leg). Task 25 calls [`super::damage::get_damage`] with a skill's rows; the legs are ported
//! here with the basic attack because they are the same body.

use ro_content::{MagicType1, MagicType2, PerClass};
use ro_protocol::enums::UnitType;

use super::arith::{CombatError, low_i16, low_u16, mul, to_f32};
use super::damage::SPREAD_SHARE;
use super::hit_roll::{HitBand, get_hit_rate};
use super::settings::CombatSettings;
use super::stats::{ClassCategory, CombatFields};
use crate::random_stream::{UnitStreams, truncate};

/// `0.01f` (`0x3C23D70A`): the percent columns.
const PERCENT: f32 = f32::from_bits(0x3C23_D70A);
/// `0.0125f` (`0x3C4CCCCD`): the `m_HandAttack` form and rogue variant 3.
const HAND_ATTACK_SHARE: f32 = f32::from_bits(0x3C4C_CCCD);
/// `0.99f` (`0x3F7D70A4`): the rounding of skill damage.
const SKILL_ROUNDING: f32 = f32::from_bits(0x3F7D_70A4);
/// `0.6f` (`0x3F19999A`): the share of an arrow's base value.
const ARROW_SHARE: f32 = f32::from_bits(0x3F19_999A);
/// `RandRange(0, 100)` of the fixed-chance hit roll.
const FIXED_ROLL_MAX: i32 = 100;
/// `RandRange(1, 100)` of the arrow critical roll.
const CRITICAL_ROLL: (i32, i32) = (1, 100);
/// The `Moral` values whose skills are blocked by `m_bBlockMagic` (areas and magic).
const MAGIC_MORALS: [u8; 4] = [10, 35, 36, 37];
/// The arrow-area skills the body hard-codes into the type-2 leg (`Stunning Bolt` 30161095,
/// 30326375; `Arrow Shower` 30326349, 30325365, 30160685, 30160085).
const ARROW_AREA_SKILLS: [i32; 6] = [
    30_161_095, 30_326_375, 30_326_349, 30_325_365, 30_160_685, 30_160_085,
];
/// `MAGIC_TABLE.Type1` of a weapon skill.
const TYPE_MELEE: u8 = 1;
/// `MAGIC_TABLE.Type1` of an arrow.
const TYPE_ARROW: u8 = 2;
/// `MAGIC_TYPE1.Type` 0: the relative hit roll.
const RELATIVE_ROLL: u8 = 0;
/// `MAGIC_TYPE1.Type` 2: the alternate base value.
const ALTERNATE_BASE: u8 = 2;
/// `MAGIC_TYPE2.HitType` 1 and 2: the fixed-chance roll.
const FIXED_HIT_TYPES: [i32; 2] = [1, 2];
/// The base STR above which a priest is hit by the `sHitForPriestAttacker` column.
const PRIEST_ATTACKER_STRENGTH: u8 = 150;
/// The rogue variants of `0x14BEEB52C`.
const ROGUE_VARIANT_WIDE: i32 = 2;
/// Variant 3: the 0.0125 form on `m_sTotalHit`.
const ROGUE_VARIANT_HAND: i32 = 3;
/// Variant 4: the percent of `ap`.
const ROGUE_VARIANT_AP: i32 = 4;
/// The `% 100` of the class byte.
const CLASS_TYPE_DIVISOR: u8 = 100;
/// The type-2 row's `return -1` when it is missing.
const MISSING_ARROW_ROW: i32 = -1;

/// The rows of a skill `GetDamage` reads (`MAGIC_TABLE` and its type rows).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SkillRows<'a> {
    /// `iNum`: the skill id.
    pub magic_id: i32,
    /// `Moral` (`SkillMoral`).
    pub moral: u8,
    /// `Type1` (`first_effect_type`).
    pub type1: u8,
    /// `MAGIC_TYPE1[iNum]`.
    pub melee: Option<&'a MagicType1>,
    /// `MAGIC_TYPE2[iNum]`.
    pub arrow: Option<&'a MagicType2>,
    /// The skill has a type-3 row (`Type1` or `Type2` is 3 and the row exists): the mage-line path
    /// of `fsd` §6.4 step A.
    pub has_type3_row: bool,
}

impl SkillRows<'_> {
    /// Whether `m_bBlockMagic` (not `m_bBlockPhysical`) blocks the skill.
    pub fn is_magic_moral(&self) -> bool {
        MAGIC_MORALS.contains(&self.moral)
    }

    /// Whether the skill is a weapon skill or an arrow (`Type1` 1 or 2).
    pub fn is_type1_or_type2(&self) -> bool {
        self.type1 == TYPE_MELEE || self.type1 == TYPE_ARROW
    }

    /// Whether the type-2 leg computes the skill.
    fn is_arrow(&self) -> bool {
        self.type1 == TYPE_ARROW || is_arrow_area_skill(self.magic_id)
    }
}

/// Whether `magic_id` is one of the six arrow-area skills the body hard-codes into the type-2 leg
/// (`fsd` §5.2, §6.3).
pub fn is_arrow_area_skill(magic_id: i32) -> bool {
    ARROW_AREA_SKILLS.contains(&magic_id)
}

/// The result of a skill leg.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum SkillLeg {
    /// The leg's damage, band and arrow count (`NeedArrow`, 0 for a weapon skill).
    Damage {
        damage: i32,
        band: HitBand,
        count: i32,
    },
    /// The type row is missing: `GetDamage` returns `returned` (0 for type 1, −1 for type 2).
    MissingRow { returned: i32 },
}

/// The class column of a player target (`PlayerClass % 100`).
fn class_column(t: &CombatFields) -> Option<ClassCategory> {
    if !t.is_player() {
        return None;
    }
    match t.class_id % CLASS_TYPE_DIVISOR {
        1 | 5 | 6 => Some(ClassCategory::Warrior),
        2 | 7 | 8 => Some(ClassCategory::Rogue),
        3 | 9 | 10 => Some(ClassCategory::Mage),
        4 | 11 | 12 => Some(ClassCategory::Priest),
        _ => Some(ClassCategory::Other),
    }
}

/// The value of a type-1 row against `t`: `other` for a target that is no player, else the column of its
/// class; a priest with a base STR above 150 has its own (`fsd` §6.2). That the per-class columns hold the
/// values against players is verified (RE B5, `docs/phase-4/re-b5-sk-combat-static-data.md`); the order in
/// which the native body picks the column and halves is Part B, so the ported order is kept: `guessed`.
pub fn type1_column(
    t: &CombatFields,
    other: i32,
    against: &PerClass,
    attacker_priests: i32,
) -> i32 {
    match class_column(t) {
        None => other,
        Some(ClassCategory::Warrior) => against.warriors,
        Some(ClassCategory::Rogue) => against.rogues,
        Some(ClassCategory::Mage) => against.mages,
        Some(ClassCategory::Priest) if t.base.strength <= PRIEST_ATTACKER_STRENGTH => {
            against.priests
        }
        Some(ClassCategory::Priest) => attacker_priests,
        Some(ClassCategory::Other) => against.kurians,
    }
}

/// The relative hit roll of a skill: `((A.hitrate / T.evasion) × Hitrate) × 0.01f`.
fn relative_roll(
    a: &CombatFields,
    t: &CombatFields,
    hit_rate: i32,
    streams: &mut UnitStreams,
) -> HitBand {
    let rate = ((a.hit_rate / t.evasion_rate) * to_f32(hit_rate)) * PERCENT;
    get_hit_rate(a.unit_type, streams, rate)
}

/// The fixed-chance hit roll: a miss when `Hitrate < RandRange(0, 100)`.
fn fixed_roll(hit_rate: i32, streams: &mut UnitStreams) -> HitBand {
    if hit_rate < streams.a.rand_range(0, FIXED_ROLL_MAX) {
        HitBand::Fail
    } else {
        HitBand::Success
    }
}

/// The skill leg of `skill` (`fsd` §6.2, §6.3); `ap` and `hit_b` are the core's terms.
pub(super) fn skill_leg(
    a: &CombatFields,
    t: &CombatFields,
    skill: &SkillRows<'_>,
    ap: i32,
    hit_b: i32,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
) -> Result<SkillLeg, CombatError> {
    if skill.type1 == TYPE_MELEE {
        let Some(row) = skill.melee else {
            return Ok(SkillLeg::MissingRow { returned: 0 });
        };
        return melee(a, t, row, ap, hit_b, streams, settings);
    }
    if skill.is_arrow() {
        let Some(row) = skill.arrow else {
            return Ok(SkillLeg::MissingRow {
                returned: MISSING_ARROW_ROW,
            });
        };
        let band = if FIXED_HIT_TYPES.contains(&row.hit_type) {
            fixed_roll(row.hit_rate, streams)
        } else {
            relative_roll(a, t, row.hit_rate, streams)
        };
        let column = row.additional_damage_against;
        let add_pct = low_u16(match class_column(t) {
            Some(ClassCategory::Warrior) => column.warriors,
            Some(ClassCategory::Rogue) => column.rogues,
            Some(ClassCategory::Mage) => column.mages,
            Some(ClassCategory::Priest) => column.priests,
            Some(ClassCategory::Other) | None => column.kurians,
        });
        let base = truncate((to_f32(add_pct) * PERCENT) * to_f32(hit_b));
        let damage = arrow_spread(a, base, band, streams, settings);
        return Ok(SkillLeg::Damage {
            damage,
            band,
            count: row.required_arrow_count,
        });
    }
    // Neither type: no damage, band 1, and the type-2 spread still runs with 0 and draws.
    let band = HitBand::GreatSuccess;
    let damage = arrow_spread(a, 0, band, streams, settings);
    Ok(SkillLeg::Damage {
        damage,
        band,
        count: 0,
    })
}

/// The type-1 leg (`fsd` §6.2).
fn melee(
    a: &CombatFields,
    t: &CombatFields,
    row: &MagicType1,
    ap: i32,
    hit_b: i32,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
) -> Result<SkillLeg, CombatError> {
    let hit_pct = low_u16(type1_column(
        t,
        row.hit_percent,
        &row.hit_against,
        row.hit_against_attacker_priests,
    ));
    let band = if row.attack_type != RELATIVE_ROLL {
        fixed_roll(row.hit_rate, streams)
    } else {
        relative_roll(a, t, row.hit_rate, streams)
    };
    let h = to_f32(hit_pct);
    let mut wide = false;
    let rogue = a.category() == ClassCategory::Rogue;
    let base = if row.attack_type != ALTERNATE_BASE {
        truncate((h * PERCENT) * to_f32(hit_b))
    } else if rogue && settings.rogue_type2_variant == ROGUE_VARIANT_WIDE {
        wide = true;
        let attack = to_f32(mul(i32::from(a.attack_amount), a.total_hit)?);
        truncate(((attack * h) * PERCENT) * PERCENT)
    } else if rogue && settings.rogue_type2_variant == ROGUE_VARIANT_HAND {
        let attack = to_f32(mul(i32::from(a.attack_amount), a.total_hit)?);
        truncate(((attack * h) * HAND_ATTACK_SHARE) * PERCENT)
    } else if rogue && settings.rogue_type2_variant == ROGUE_VARIANT_AP {
        wide = true;
        truncate(((h * PERCENT) * to_f32(ap)) * PERCENT)
    } else {
        let hand = to_f32(mul(i32::from(a.attack_amount), a.hand_attack)?);
        truncate(((hand * h) * HAND_ATTACK_SHARE) * PERCENT)
    };
    let damage = if !band.lands() {
        0
    } else if settings.type1_spread_off {
        base
    } else {
        let factor = if wide {
            settings.reduced_spread_factor
        } else {
            settings.spread_factor
        };
        let r = streams.a.rand_range(0, truncate(to_f32(base) * factor));
        low_i16(truncate(
            ((to_f32(r) * SPREAD_SHARE) + to_f32(base)) + SKILL_ROUNDING,
        ))
    };
    Ok(SkillLeg::Damage {
        damage,
        band,
        count: 0,
    })
}

/// The type-2 spread (`fsd` §6.3): the critical roll `RandRange(1, 100)`, the spread roll, then the
/// critical multiplier drawn in `f64` between the two bounds.
fn arrow_spread(
    a: &CombatFields,
    base: i32,
    band: HitBand,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
) -> i32 {
    if !band.lands() {
        return 0;
    }
    if settings.type2_spread_off {
        return base;
    }
    let critical_roll = streams.a.rand_range(CRITICAL_ROLL.0, CRITICAL_ROLL.1);
    let chance = if a.unit_type == UnitType::UnitPlayer {
        settings.arrow_critical_chance
    } else {
        0
    };
    let r = streams
        .a
        .rand_range(0, truncate(to_f32(base) * settings.spread_factor));
    let mut damage = low_i16(truncate(
        ((to_f32(r) * SPREAD_SHARE) + (to_f32(base) * ARROW_SHARE)) + SKILL_ROUNDING,
    ));
    if critical_roll < chance {
        let f = f64::from(streams.a.fraction());
        let low = f64::from(settings.arrow_critical_min);
        let high = f64::from(settings.arrow_critical_max);
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the body narrows the f64 multiplier to f32 (cvtsd2ss)"
        )]
        let m = (f * (high - low) + low) as f32;
        damage = low_i16(truncate(m * to_f32(damage)));
    }
    damage
}
