//! `GetDamage(A, T, skill)` (`0x1457A79E0`; `fad` §2, `fsd` §6; K141): the shared physical damage
//! body of the basic attack (`skill` = none, through the refusal wrapper `0x145786EB0`) and of the
//! skill types 1 and 2 (Task 25 calls it with the skill rows), in the body's order:
//!
//! 1. the refusals of the wrapper and of the core (`fad` §2.1);
//! 2. the defence term `ac` and the attack term `ap` (`fad` §2.2);
//! 3. `hitB = (ap × 2) / (ac + 240)` in `i32` (`fad` §2.3);
//! 4. the basic attack (`fad` §2.4) or a skill leg ([`super::skill_damage`], `fsd` §6.2, §6.3);
//! 5. the chain after the hit roll (`fad` §2.6, `fsd` §6.4), ending in the leech, burn and reflect
//!    step (`fsd` §7.5) with its carried register.
//!
//! There is no damage cap and no "at least 1"; a miss still passes 0 through `GetMagicDamage`. The
//! draw order is the body's: the hit roll, the spread, the drain rolls, the chance bonus roll (if
//! armed), the rune critical roll (if armed). Every draw uses the attacker's stream A, except the
//! hit roll of a unit that is not a player (stream B).
//!
//! What the body changes besides the damage (the absorb counter, the rune critical's cooldown, the
//! one-shot mana burn and its buff, the leech, burn and reflect) is returned in [`SideEffects`]; the
//! caller turns it into effects (R-ARCH-2).

use std::time::Instant;

use ro_protocol::enums::UnitType;

use super::arith::{CombatError, add, mul, mul_div, to_f32};
pub use super::chain::{Leech, RuneCritical, leech};
use super::chain::{chance_bonus, class_terms, rune_critical, target_terms};
use super::elemental::{Drains, get_magic_damage};
use super::hit_roll::{HitBand, get_hit_rate};
use super::mitigation::{get_ac_damage, staff_defence_damage};
use super::settings::CombatSettings;
use super::skill_damage::{SkillLeg, SkillRows, skill_leg};
use super::stats::{ClassCategory, CombatFields, NEUTRAL_PERCENT};
use crate::random_stream::{UnitStreams, truncate};

/// `240` (`0xF0`): the defence offset of `hitB`.
const DEFENCE_OFFSET: i32 = 240;
/// The doubling of `ap` in `hitB`.
const AP_DOUBLE: i32 = 2;
/// `0.3f` (`0x3E99999A`): the share of the spread roll.
pub(super) const SPREAD_SHARE: f32 = f32::from_bits(0x3E99_999A);
/// `0.85f` (`0x3F59999A`): the share of `hitB` every landed basic hit deals.
const BASE_SHARE: f32 = f32::from_bits(0x3F59_999A);
/// `1.0f` added to a basic attack's rate.
const BASIC_RATE_BONUS: f32 = 1.0;
/// The target's `+0x14D4` values that refuse a basic attack: 1 or 3 on the target.
const PROTECTED: [i32; 2] = [1, 3];
/// The attacker's `+0x14D4` values that refuse it: 2 or 3.
const CANCELLED: [i32; 2] = [2, 3];
/// The family types that give a fixed damage (`fad` §2.2): 197 and 200 → 1, 198 and 201 → 10,
/// 199 and 202 → 20.
const FIXED_DAMAGE: [(i32, i32); 6] = [
    (197, 1),
    (200, 1),
    (198, 10),
    (201, 10),
    (199, 20),
    (202, 20),
];
/// The family types that index the attacker's bonus array.
const FAMILY_BONUS: std::ops::RangeInclusive<i32> = 10..=249;
/// The rank of a "special monster" (`+0xF18 == 0xFF`).
const SPECIAL_RANK: i32 = 0xFF;
/// `+0x2AAE` = `+0x29B2 + 252`: the attack bonus against every monster.
pub(crate) const ALL_MONSTER_BONUS: u8 = 252;
/// `+0x2AAF` = `+0x29B2 + 253`: the attack bonus against a special monster.
const SPECIAL_MONSTER_BONUS: u8 = 253;
/// `EExternalBonusTypes` 26 … 29 (`PhysicalAttackAgainst<class>`) = 25 + category.
const EXT_ATTACK_AGAINST_CLASS: u8 = 25;
/// `EExternalBonusTypes` 30 (`PhysicalAttackAgainstMonster`).
const EXT_ATTACK_AGAINST_MONSTER: u8 = 30;
/// `EExternalBonusTypes` 31 … 34 (`PhysicalDefenseAgainst<class>`) = 31 + base class index.
const EXT_DEFENCE_AGAINST_CLASS: u8 = 31;
/// `AuthorityTypes::AUTHORITY_GAME_MASTER`.
const AUTHORITY_GAME_MASTER: u8 = 0;

/// Why `GetDamage` returned without a hit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageRefusal {
    /// The target is dead (`isDead`, refusals 1 and 2).
    TargetDead,
    /// "Basic Attack Failed - Your target was protected by a defensive skill." (`+0x14D4` 1 or 3).
    TargetProtected,
    /// "Basic Attack Failed. (Cancelled by Debuff skill.)" (`+0x14D4` 2 or 3 on the attacker).
    CancelledByDebuff,
    /// A defensive skill absorbed the hit ("Damage absorbed").
    Absorbed,
    /// The target blocks the skill's kind (`m_bBlockPhysical` / `m_bBlockMagic`).
    Blocked,
    /// The skill has no row of its type.
    MissingRow,
}

/// What the body changes besides the damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SideEffects {
    /// The target's absorb counter after the hit it absorbed (`+0x14D8`).
    pub target_absorb_count: Option<i32>,
    /// The counter reached 0: the buff of `MAGIC_TYPE4.BuffType` 248 leaves the target.
    pub remove_absorb_buff: bool,
    /// The rune critical fired: its bonus and when it is ready again (`+0x1BF8`).
    pub rune_critical: Option<RuneCritical>,
    /// The one-shot mana burn fired: the MP it takes from the target; the attacker's `+0x14E4`
    /// returns to 0 and its buff of `BuffType` 253 leaves.
    pub mana_burn: Option<i32>,
    /// The leech, burn and reflect.
    pub leech: Leech,
}

/// The result of one `GetDamage`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct DamageOutcome {
    /// The returned damage (0 for a miss or a refusal; −1 for a type-2 skill without its row).
    pub damage: i32,
    /// The hit roll's band; `None` when no roll ran (a refusal, a fixed damage, the special mode).
    pub band: Option<HitBand>,
    /// Why no hit was computed.
    pub refusal: Option<DamageRefusal>,
    /// The out-values of `GetMagicDamage`.
    pub drains: Drains,
    /// What else the body changes.
    pub side: SideEffects,
    /// A mage-line skill took the stripped magic-damage path (`fsd` §6.4 step A): Task 25's.
    pub mage_magic: bool,
}

impl DamageOutcome {
    fn refused(refusal: DamageRefusal, damage: i32, side: SideEffects) -> Self {
        Self {
            damage,
            band: None,
            refusal: Some(refusal),
            drains: Drains::default(),
            side,
            mage_magic: false,
        }
    }

    fn fixed(damage: i32) -> Self {
        Self {
            damage,
            band: None,
            refusal: None,
            drains: Drains::default(),
            side: SideEffects::default(),
            mage_magic: false,
        }
    }
}

/// `GetDamage(A, T, skill)` (module documentation); `streams` are the attacker's.
///
/// # Errors
/// [`CombatError`] for content outside the body's domain.
pub fn get_damage(
    a: &CombatFields,
    t: &CombatFields,
    skill: Option<&SkillRows<'_>>,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
    now: Instant,
) -> Result<DamageOutcome, CombatError> {
    if let Some(refused) = refusal(a, t, skill.is_none()) {
        return Ok(refused);
    }
    if t.is_player() && settings.special_mode_active {
        return Ok(DamageOutcome::fixed(settings.special_mode_damage));
    }
    let (ac, ap) = match terms(a, t)? {
        Terms::Computed { ac, ap } => (ac, ap),
        Terms::Fixed(damage) => return Ok(DamageOutcome::fixed(damage)),
    };
    if let Some(skill) = skill {
        let blocked = if skill.is_magic_moral() {
            t.block_magic
        } else {
            t.block_physical
        };
        if blocked {
            return Ok(DamageOutcome::refused(
                DamageRefusal::Blocked,
                0,
                SideEffects::default(),
            ));
        }
    }
    let hit_b = hit_b(ac, ap)?;
    let (mut dmg, band, count) = match skill {
        None => match basic_attack(a, t, hit_b, streams, settings) {
            Basic::Damage(dmg, band) => (dmg, band, 0),
            Basic::GameMaster(dmg, band) => {
                return Ok(DamageOutcome {
                    damage: dmg,
                    band: Some(band),
                    refusal: None,
                    drains: Drains::default(),
                    side: SideEffects::default(),
                    mage_magic: false,
                });
            }
        },
        Some(skill) => match skill_leg(a, t, skill, ap, hit_b, streams, settings)? {
            SkillLeg::Damage {
                damage,
                band,
                count,
            } => (damage, band, count),
            SkillLeg::MissingRow { returned } => {
                return Ok(DamageOutcome::refused(
                    DamageRefusal::MissingRow,
                    returned,
                    SideEffects::default(),
                ));
            }
        },
    };
    let mut drains = Drains::default();
    let mut mage_magic = false;
    let mage_skill = a.is_player() && a.category() == ClassCategory::Mage && skill.is_some();
    if mage_skill {
        // Step A: the client calls the stripped stub 0x1412B4120 when the skill has a type-3 row;
        // the damage is unchanged here and GetMagicDamage is skipped either way (Task 25 owns the
        // guessed form of that branch).
        mage_magic = skill.is_some_and(|s| s.has_type3_row);
    } else {
        let (with_elements, out) = get_magic_damage(a, dmg, t, count, &mut streams.a, settings)?;
        dmg = with_elements;
        drains = out;
    }
    dmg = get_ac_damage(a, dmg, t, settings)?;
    dmg = staff_defence_damage(a, dmg, t)?;
    dmg = class_terms(a, t, skill, dmg, settings)?;
    dmg = chance_bonus(a, dmg, count, streams, settings)?;
    let mut side = SideEffects::default();
    if t.is_player() {
        dmg = target_terms(t, dmg, settings)?;
        if let Some((with_bonus, critical)) = rune_critical(a, dmg, streams, settings, now)? {
            dmg = with_bonus;
            side.rune_critical = Some(critical);
        }
    }
    if dmg > 0 && a.flat_add != 0 {
        dmg = add(dmg, a.flat_add)?;
    }
    if a.mana_burn_percent > 0 {
        let burn = mul_div(a.mana_burn_percent, dmg, 100)?.min(settings.mana_burn_cap);
        side.mana_burn = Some(burn);
    }
    side.leech = leech(dmg, t, drains)?;
    Ok(DamageOutcome {
        damage: dmg,
        band: Some(band),
        refusal: None,
        drains,
        side,
        mage_magic,
    })
}

/// The refusals of the wrapper (`basic`) and of the core (`fad` §2.1): the dead target, the two
/// `+0x14D4` messages of a basic attack, the absorb counter of a player target.
fn refusal(a: &CombatFields, t: &CombatFields, basic: bool) -> Option<DamageOutcome> {
    if t.is_dead() {
        return Some(DamageOutcome::refused(
            DamageRefusal::TargetDead,
            0,
            SideEffects::default(),
        ));
    }
    if basic && PROTECTED.contains(&t.basic_attack_block) {
        return Some(DamageOutcome::refused(
            DamageRefusal::TargetProtected,
            0,
            SideEffects::default(),
        ));
    }
    if basic && CANCELLED.contains(&a.basic_attack_block) {
        return Some(DamageOutcome::refused(
            DamageRefusal::CancelledByDebuff,
            0,
            SideEffects::default(),
        ));
    }
    if t.is_player() && t.absorb_count > 0 {
        let left = (t.absorb_count - 1).max(0);
        return Some(DamageOutcome::refused(
            DamageRefusal::Absorbed,
            0,
            SideEffects {
                target_absorb_count: Some(left),
                remove_absorb_buff: left == 0,
                ..SideEffects::default()
            },
        ));
    }
    None
}

/// The defence and attack terms, or the fixed damage of a family type 197 … 202.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Terms {
    /// The defence term `ac` and the attack term `ap`.
    Computed {
        /// The defence term.
        ac: i32,
        /// The attack term.
        ap: i32,
    },
    /// The fixed damage of a family type 197 … 202 (`GetDamage` returns it at once).
    Fixed(i32),
}

/// `hitB = idiv(ap × 2, ac + 240)` (`fad` §2.3).
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn hit_b(ac: i32, ap: i32) -> Result<i32, CombatError> {
    mul_div(ap, AP_DOUBLE, add(ac, DEFENCE_OFFSET)?)
}

/// The defence and attack terms of `A` against `T` (`fad` §2.2).
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn terms(a: &CombatFields, t: &CombatFields) -> Result<Terms, CombatError> {
    let base = mul(i32::from(a.attack_amount), a.total_hit)?;
    if t.is_player() {
        let pct = t.special_passive_ac_percent;
        let adjust = if pct > NEUTRAL_PERCENT {
            mul_div(pct - NEUTRAL_PERCENT, t.total_ac, 100)?
        } else {
            mul_div(NEUTRAL_PERCENT - pct, t.total_ac, -100)?
        };
        let mut ac = add(add(t.ac_amount, t.total_ac)?, adjust)?.max(0);
        let attacker = a.category();
        ac = mul_div(
            i32::from(t.defence_bonus_by_type.get(attacker.number())) + 100,
            ac,
            100,
        )?;
        let target = t.category();
        let mut ap = mul_div(
            i32::from(a.attack_bonus_by_type.get(target.number())) + 100,
            mul_div(i32::from(a.player_attack_amount), base, 100)?,
            100,
        )?;
        if target != ClassCategory::Other {
            ap = add(
                ap,
                a.external
                    .ext(EXT_ATTACK_AGAINST_CLASS + target.number(), ap),
            )?;
            let passive = a
                .attack_passive
                .get(usize::from(target.number() - 1))
                .copied()
                .unwrap_or(0);
            if passive != 0 {
                ap = mul_div(i32::from(passive) + 100, ap, 100)?;
            }
        }
        let index = attacker.base_class_index();
        if index <= 3 {
            ac = add(ac, t.external.ext(EXT_DEFENCE_AGAINST_CLASS + index, ac))?;
        }
        // No read body has it: beside the other percents of the defence (guessed, Phase 6 Task 12b).
        if matches!(a.unit_type, UnitType::UnitNpc | UnitType::UnitMonster) {
            ac = mul_div(t.clan_monster_ac_percent + 100, ac, 100)?;
        }
        return Ok(Terms::Computed { ac, ap });
    }
    let ac = add(mul_div(t.total_ac, t.ac_percent, 100)?, t.ac_amount)?.max(0);
    if let Some((_, fixed)) = FIXED_DAMAGE.iter().find(|(ty, _)| *ty == t.family_type) {
        return Ok(Terms::Fixed(*fixed));
    }
    let mut base = base;
    if FAMILY_BONUS.contains(&t.family_type) {
        let family = u8::try_from(t.family_type).unwrap_or(0);
        base = mul_div(
            i32::from(a.attack_bonus_by_type.get(family)) + 100,
            base,
            100,
        )?;
    }
    let npc_or_monster = matches!(t.unit_type, UnitType::UnitNpc | UnitType::UnitMonster);
    let mut ap = if npc_or_monster && t.rank == SPECIAL_RANK {
        mul_div(
            i32::from(a.attack_bonus_by_type.get(SPECIAL_MONSTER_BONUS)) + 100,
            base,
            100,
        )?
    } else {
        let ap = mul_div(
            i32::from(a.attack_bonus_by_type.get(ALL_MONSTER_BONUS)) + 100,
            base,
            100,
        )?;
        add(ap, a.external.ext(EXT_ATTACK_AGAINST_MONSTER, ap))?
    };
    ap = add(
        mul_div(a.clan_monster_ap_percent + 100, ap, 100)?,
        a.clan_monster_ap_value,
    )?;
    Ok(Terms::Computed { ac, ap })
}

/// The basic attack's result.
enum Basic {
    Damage(i32, HitBand),
    GameMaster(i32, HitBand),
}

/// `fad` §2.4: one hit roll; bands 1 … 3 hit alike, band 4 misses; a game master's hit returns the
/// tunable at once; else `r = RandRange(0, trunc(hitB × 0.2f))` and
/// `dmg = trunc(r × 0.3f + hitB × 0.85f)`.
fn basic_attack(
    a: &CombatFields,
    t: &CombatFields,
    hit_b: i32,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
) -> Basic {
    let rate = (a.hit_rate / t.evasion_rate) + BASIC_RATE_BONUS;
    let band = get_hit_rate(a.unit_type, streams, rate);
    if !band.lands() {
        return Basic::Damage(0, band);
    }
    if a.authority == AUTHORITY_GAME_MASTER && settings.gm_basic_attack_damage != 0 {
        return Basic::GameMaster(settings.gm_basic_attack_damage, band);
    }
    let top = truncate(to_f32(hit_b) * settings.spread_factor);
    let r = streams.a.rand_range(0, top);
    Basic::Damage(
        truncate((to_f32(r) * SPREAD_SHARE) + (to_f32(hit_b) * BASE_SHARE)),
        band,
    )
}
