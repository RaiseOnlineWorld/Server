//! The chain of `GetDamage` after the hit roll (`0x1457A79E0`; `fad` §2.6, `fsd` §6.4 steps D–I;
//! K141): the class terms against a player (the rogue toxic boost, the halving,
//! `m_iAffectDamagePct`, the flat add) or the dungeon bonus against a monster, the chance bonus roll,
//! the target's terms (the HP-threshold scale, the priest bonus), the rune critical, and the leech,
//! burn and reflect of `ApplyHPMPSpecificChange` (`0x145778CB0`, `fsd` §7.5).

use std::time::Instant;

use super::arith::{CombatError, add, mul, mul_div};
use super::elemental::Drains;
use super::settings::CombatSettings;
use super::skill_damage::SkillRows;
use super::stats::{ClassCategory, CombatFields, NEUTRAL_PERCENT};
use crate::random_stream::UnitStreams;

/// The engine byte `+0x168` the dungeon bonus compares with.
const DUNGEON_ENGINE_KIND: u8 = 3;
/// `RoomType::Dungeon`.
const ROOM_DUNGEON: u8 = 4;
/// A chance that is not divided by the arrow count.
const CHANCE_CERTAIN: i32 = 10_000;
/// `RandRange(1, 10000)` of the chance and rune critical rolls.
const CHANCE_ROLL_MAX: i32 = 10_000;
/// The rune critical chance is a percent: `chance × 100` out of 10000.
const RUNE_CHANCE_SCALE: i32 = 100;

/// A rune critical that fired: its bonus and when it is ready again (`OPEN(+0x1BF8)`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RuneCritical {
    /// The damage it added.
    pub bonus: i32,
    /// When the next one may fire.
    pub ready_at: Instant,
}

/// The leech, burn and reflect of one hit (`ApplyHPMPSpecificChange` `0x145778CB0`, `fsd` §7.5).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Leech {
    /// HP the attacker heals ("HP leeched").
    pub attacker_heal: i32,
    /// MP the attacker gains ("MP leeched").
    pub attacker_mana: i32,
    /// The target's MP change, negative ("MP Burned to target"; a player target only).
    pub target_mana: i32,
    /// The damage reflected on the attacker, positive ("Damage Reflected"; a player target only).
    pub reflect: i32,
}

/// `fad` §2.6 against a player: the rogue toxic boost, the halving, `m_iAffectDamagePct` (tested on
/// the target, multiplied by the attacker's, as the body does), the flat add `OPEN(+0x1840)`;
/// against a monster in a dungeon the dungeon bonus.
pub(super) fn class_terms(
    a: &CombatFields,
    t: &CombatFields,
    skill: Option<&SkillRows<'_>>,
    dmg: i32,
    settings: &CombatSettings,
) -> Result<i32, CombatError> {
    let mut dmg = dmg;
    if t.is_player() {
        let weapon_skill = skill.is_none_or(SkillRows::is_type1_or_type2);
        if a.category() == ClassCategory::Rogue && t.rogue_toxic_boost > 0 && weapon_skill {
            dmg = add(dmg, mul_div(t.rogue_toxic_boost, dmg, 100)?)?;
        }
        dmg /= 2;
        if t.affect_damage_pct != NEUTRAL_PERCENT {
            dmg = mul_div(dmg, a.affect_damage_pct, 100)?;
        }
        if a.flat_add_against_player > 0 {
            dmg = add(dmg, a.flat_add_against_player)?;
        }
    } else if a.engine_kind == DUNGEON_ENGINE_KIND
        && a.room_type == ROOM_DUNGEON
        && a.dungeon_monster_damage_rate > 0
        && settings.dungeon_bonus_on
    {
        dmg = add(mul_div(dmg, a.dungeon_monster_damage_rate, 100)?, dmg)?;
    }
    Ok(dmg)
}

/// `fad` §2.6: the chance bonus roll `RandRange(1, 10000) <= chance`, the chance divided by the
/// arrow count of a type-2 skill.
pub(super) fn chance_bonus(
    a: &CombatFields,
    dmg: i32,
    count: i32,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
) -> Result<i32, CombatError> {
    let mut chance = a.damage_bonus_chance;
    if chance <= 0 || a.damage_bonus_rate <= 0 || !settings.chance_bonus_on {
        return Ok(dmg);
    }
    if count > 1 && chance != CHANCE_CERTAIN {
        chance /= count;
    }
    if streams.a.rand_range(1, CHANCE_ROLL_MAX) <= chance {
        return add(dmg, mul_div(dmg, a.damage_bonus_rate, 100)?);
    }
    Ok(dmg)
}

/// `fad` §2.6 against a player: the HP-threshold scale (`(hp / MaxHp) × 100`, the integer quotient
/// first, so it is 1 only at full HP) and +10 % against a priest with base INT above 150.
pub(super) fn target_terms(
    t: &CombatFields,
    dmg: i32,
    settings: &CombatSettings,
) -> Result<i32, CombatError> {
    let mut dmg = dmg;
    if t.damage_scale_threshold > 0 && t.damage_scale_percent > 0 {
        // A player's MaxHp is never 0; the body would fault on it, the port skips the scale.
        if let Some(quotient) = t.hp.checked_div(t.max_hp)
            && mul(quotient, 100)? >= t.damage_scale_threshold
        {
            dmg = mul_div(t.damage_scale_percent, dmg, 100)?;
        }
    }
    if settings.priest_bonus_on
        && t.category() == ClassCategory::Priest
        && i32::from(t.base.intelligence) > settings.priest_int_threshold
    {
        dmg = mul_div(settings.priest_bonus_percent + 100, dmg, 100)?;
    }
    Ok(dmg)
}

/// `fad` §2.6: the rune critical, armed while `OPEN(+0xB90)` is above 0 and its cooldown is over:
/// `RandRange(1, 10000) <= chance × 100` adds the bonus percent and starts the cooldown.
pub(super) fn rune_critical(
    a: &CombatFields,
    dmg: i32,
    streams: &mut UnitStreams,
    settings: &CombatSettings,
    now: Instant,
) -> Result<Option<(i32, RuneCritical)>, CombatError> {
    if a.rune_critical_chance <= 0 {
        return Ok(None);
    }
    let ready = settings.rune_critical_cooldown.is_zero()
        || a.rune_critical_ready_at.is_none_or(|at| at <= now);
    if !ready {
        return Ok(None);
    }
    if streams.a.rand_range(1, CHANCE_ROLL_MAX) > mul(a.rune_critical_chance, RUNE_CHANCE_SCALE)? {
        return Ok(None);
    }
    let bonus = mul_div(dmg, settings.rune_critical_percent, 100)?;
    let ready_at = now
        .checked_add(settings.rune_critical_cooldown)
        .unwrap_or(now);
    Ok(Some((add(dmg, bonus)?, RuneCritical { bonus, ready_at })))
}

/// `ApplyHPMPSpecificChange` (`0x145778CB0`, `fsd` §7.5): `v` is one register across the four
/// steps; the reflect adds the value the last earlier step left (the body's `ADD EAX, EBX` at
/// `0x145779462`).
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn leech(dmg: i32, t: &CombatFields, drains: Drains) -> Result<Leech, CombatError> {
    let mut out = Leech::default();
    let mut v = 0;
    if drains.hp_leech > 0 {
        v = mul_div(dmg, drains.hp_leech, 100)?.saturating_abs();
        out.attacker_heal = v;
    }
    if drains.mp_leech > 0 {
        v = mul_div(dmg, drains.mp_leech, 100)?.saturating_abs();
        out.attacker_mana = v;
    }
    if t.is_player() {
        if drains.mp_burn > 0 {
            v = -mul_div(dmg, drains.mp_burn, 100)?.saturating_abs();
            out.target_mana = v;
        }
        if drains.reflect > 0 {
            let w = add(mul_div(dmg, drains.reflect, 100)?, v)?;
            out.reflect = w.saturating_abs();
        }
    }
    Ok(out)
}
