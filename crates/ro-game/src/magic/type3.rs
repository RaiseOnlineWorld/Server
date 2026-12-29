//! Type 3: HP and MP at once and over time (plan Phase 3 Task 25; `magst` §3.3). The client has no
//! body for it (`fsd` §5.2: the per-type apply is the stripped stub `0x1412B4150`, the effects are
//! Blueprint relays, `formulas-blueprint-magic.md`), so every amount here is a registered guess,
//! each behind one named function:
//!
//! - **F10, the heal** ([`plan`]): the row's `FirstDamage`, clamped at the maximum. Observed: the heal
//!   equals `FirstDamage` with no multiplier and HP after = min(before + amount, max) in 67 of 67
//!   records (`official-session-mining.md` §4).
//! - **F9, the magic damage** ([`magic_damage`]): HDKO's `GetMagicDamage`
//!   (`hdko/game/magic/MagicEngine.cpp:5821-5966`), `guessed (HDKO)`, its constants keys; the
//!   observation that confirms or replaces it is Task 10b's `Holy Shock II` ×10 and `Holy Shock III`
//!   ×5 on surviving targets (0 samples so far).
//! - **F11, over time** ([`plan`]): a step of `DotStepMs`, `ticks = duration / step`, the total
//!   `damage_over_time` spread over the ticks (integer division), a damaging total scaled by F9
//!   first; `guessed (HDKO)`, confirmed by heals over time below full HP (0 samples so far).
//!   A **damage** steps first [`FIRST_DAMAGE_STEP`] after the hit, so one of 3 s has two steps and one
//!   of 20 s ten ([`damage_steps`]). A damage of element 4 (bleeding) is its row's plain total, as its
//!   texts name it. The over-time part of a direct type 2 restores MP when it is positive (`Squid`:
//!   "Restores 200 MP every 2s for 10s"); a negative one takes HP (`Havoc`: "Damages 500 damages over
//!   20 seconds", the same text and amount on its rows of direct type 1 and 2).
//!
//! Direct types: 1 (HP) and 2 (MP) are taken; 0 (curses) and 5 run the over-time part of 1; 8 and 9
//! are adapted (a drain that returns to the caster what the target loses); the potions 111, 112 and
//! 114 restore at once, also at full HP or MP (the E2E-A fix round: the full-HP refusal lost its
//! evidence, the captured refusals were the lock the normal potions share, [`super::potion`]), and a
//! 114 row's over-time part restores HP and MP in F11's steps (the E2E-A review's o-1). The
//! sacrifices (Task 25b, Rise's own, no KO model; read from the descriptions, registered guesses):
//! 113 (`Minor Sacrifice`, "Sacrifices 185 mana points to recover 120 health points") heals
//! `FirstDamage`, its MP being the skill's `Msp`; 115 (`Blood Sacrifice`, "Sacrifices 80% of max
//! HP and heals the selected party member with the half of it") takes
//! `FirstDamage` percent of the caster's maximum HP from the caster and heals the target by
//! `EndDamage` percent of it. 35 (Phase 4 Task 37: `Repair Hammer` and seven foods) repairs what the
//! target wears by `FirstDamage` percent ([`crate::equipment::repair_worn`]). 51 (the set triggers'
//! area damage, `Red Dragon Bonehook` and `Last Rage`) changes each target's HP by `FirstDamage`
//! percent of that target's own maximum HP, without F9 (K323, the user 2026-12-25: "Hedefin maks.
//! HP'si"; guessed, registered: the texts name only the percent). 26 outside the six arrow-area
//! skills (`Poisonous Mushroom`'s poison, landed by its placed actor, P9-153) runs 1's arithmetic: its
//! row holds `Havoc`'s numbers (`TimeDamage` -500, `Duration` 20, element 4), and the data's 20 s count
//! against its text's 10 (K241 (2); guessed, registered). The six arrow-area rows of 26 deal through
//! the arrow leg only ([`crate::combat::skill_damage::is_arrow_area_skill`]). Every other direct type is
//! not built and refuses the effect (registered; 201 is built as an arrow's second effect only,
//! [`super::type2`]).

use std::time::Duration;

use ro_content::MagicType3;
use ro_protocol::enums::EMonsterRankTypes;

use super::potion::PotionFamily;
use super::settings::{MagicDamageGuess, MagicSettings};
use super::state::OverTimeKind;
use crate::combat::CombatFields;
use crate::combat::arith::CombatError;
use crate::combat::stats::ClassCategory;
use crate::random_stream::FRandomStream;

/// `direct_type` 0: monster curses (over time only).
const DIRECT_CURSE: i32 = 0;
/// `direct_type` 1: HP of the target.
pub(super) const DIRECT_HP: i32 = 1;
/// `direct_type` 2: MP of the target.
const DIRECT_MP: i32 = 2;
/// `direct_type` 5: damage plus a small part over time.
const DIRECT_HP_OVER_TIME: i32 = 5;
/// `direct_type` 8: damage that returns HP to the caster.
const DIRECT_DRAIN: i32 = 8;
/// `direct_type` 26 outside the six arrow-area skills: `Poisonous Mushroom`'s poison on whoever steps
/// on the mushroom, run as 1 (P9-153, guessed).
const DIRECT_PLACED_HP: i32 = 26;
/// The drains whose text says "HP Drain works on players only": `Fire Release` (30161709, 30162693,
/// 30319181, 30320293) and `Vampiric Shock` (30162021, 30154877, 30319493, 30320541). No column tells
/// them from the other drains, so they stand here by number (Phase 4 Task 38c, from the text).
const DRAINS_PLAYERS_ONLY: [i32; 8] = [
    30_161_709, 30_162_693, 30_319_181, 30_320_293, 30_162_021, 30_154_877, 30_319_493, 30_320_541,
];
/// `direct_type` 9: a percent of the target's HP to the caster.
pub const DIRECT_DRAIN_PERCENT: i32 = 9;
/// `direct_type` 111: an HP potion.
const POTION_HP: i32 = 111;
/// `direct_type` 112: an MP potion.
const POTION_MP: i32 = 112;
/// `direct_type` 114: an HP and MP potion.
const POTION_BOTH: i32 = 114;
/// `direct_type` 113: `Minor Sacrifice`, an MP-paid heal (Task 25b).
const SACRIFICE_MANA: i32 = 113;
/// `direct_type` 115: `Blood Sacrifice`, a heal paid with the caster's HP (Task 25b).
const SACRIFICE_HEALTH: i32 = 115;
/// `direct_type` 35: a repair of the worn items by `FirstDamage` percent (Phase 4 Task 37).
const DIRECT_REPAIR: i32 = 35;
/// `direct_type` 51: the set triggers' area damage (`Red Dragon Bonehook` "10% damage to all nearby
/// enemies", `Last Rage` "5% damage"), `FirstDamage` percent of each target's maximum HP (K323,
/// guessed).
pub const DIRECT_PERCENT_OF_MAXIMUM_HP: i32 = 51;
/// The percent base.
const PERCENT: i64 = 100;
/// The first step of a damage over time after its hit: 0.3 to 0.7 s in the 4 hits of the official
/// recording of 2026-12-22 (`docs/phase-4/evidence-official-monster-skills.md` section 3); the middle is
/// guessed.
pub const FIRST_DAMAGE_STEP: Duration = Duration::from_millis(500);
/// `element` 4: bleeding, no spell.
const ELEMENT_BLEEDING: i32 = 4;
/// `element` → index of the target's six resistances (`m_sFireR` order): 1 fire, 2 ice, 3
/// lightning, 4 magic, 5 disease, 6 poison.
const ELEMENT_COUNT: i32 = 6;

/// One change a type-3 row makes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitalChange {
    /// The target's HP changes at once by this (negative: damage).
    Hp(i32),
    /// The target's MP changes at once by this.
    Mp(i32),
    /// The caster's HP changes at once by this (the drains 8 and 9).
    CasterHp(i32),
    /// The caster gives up this much HP, more than 0 (the sacrifice 115; it never kills).
    Sacrifice(i32),
    /// The target's worn items get this percent of their maximum durability back.
    RepairWorn(i32),
    /// An over-time slot on the target.
    OverTime {
        /// Damage or healing.
        kind: OverTimeKind,
        /// The amount of one step, 0 or more.
        per_tick: i32,
        /// The number of steps.
        ticks: u32,
        /// The time from the hit to the first step.
        first: Duration,
        /// The step.
        every: Duration,
    },
}

/// Why a type-3 row changes nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VitalRefusal {
    /// A direct type this task does not build (module documentation).
    NotBuilt(i32),
    /// Content outside the domain of the arithmetic.
    Overflow,
}

impl From<CombatError> for VitalRefusal {
    fn from(_: CombatError) -> Self {
        Self::Overflow
    }
}

/// The potion family of `row`, its lock (K164, K168, [`super::potion`]): `direct_type` 111 (HP)
/// and 112 (MP) the normal one, 114 (HP and MP, the rejuvenation potions) their own; `None` for
/// any other row.
pub fn potion_family(row: &MagicType3) -> Option<PotionFamily> {
    match row.direct_type {
        POTION_HP | POTION_MP => Some(PotionFamily::Normal),
        POTION_BOTH => Some(PotionFamily::Rejuvenation),
        _ => None,
    }
}

/// Whether `row` restores over time: a positive over-time amount (`TimeDamage`) over a positive
/// `Duration`, read from the row (K168's heals over time,
/// [`super::potion::is_consumable_heal_over_time`]).
pub fn restores_over_time(row: &MagicType3) -> bool {
    row.damage_over_time > 0 && row.duration_seconds > 0
}

/// Whether [`plan`] builds `row` (module documentation): a row it does not build refuses every
/// target, so a skill whose first effect it is is refused before anything is charged (the cast's
/// gate 0, Task 25 re-review n-2). Not built: the direct types without a model (201, …), the six
/// arrow-area skills' rows of 26 (dealt through the arrow leg), a repair of nothing and a direct type 2
/// row that changes nothing.
pub fn builds(row: &MagicType3) -> bool {
    match row.direct_type {
        POTION_HP
        | POTION_MP
        | POTION_BOTH
        | DIRECT_HP
        | DIRECT_HP_OVER_TIME
        | DIRECT_CURSE
        | DIRECT_DRAIN
        | DIRECT_DRAIN_PERCENT
        | SACRIFICE_MANA
        | SACRIFICE_HEALTH
        | DIRECT_PERCENT_OF_MAXIMUM_HP => true,
        DIRECT_MP => {
            row.first_damage != 0 || (row.damage_over_time != 0 && row.duration_seconds > 0)
        }
        DIRECT_REPAIR => row.first_damage > 0,
        DIRECT_PLACED_HP => !crate::combat::skill_damage::is_arrow_area_skill(row.magic_id.0),
        _ => false,
    }
}

/// The damage of an item a player throws (`Stone`, `Snow Ball`: `FirstDamage` -10): the row's amount as it
/// is, for a row of direct type 1 that only damages at once. `guessed (HDKO)`: the formula F9 is for class
/// skills, any other skill deals its amount (`ME:5366-5371`); with F9 a stone of 10 dealt over 100.
pub fn thrown_damage(row: &MagicType3) -> Option<VitalChange> {
    (row.direct_type == DIRECT_HP && row.first_damage < 0 && row.damage_over_time == 0)
        .then_some(VitalChange::Hp(row.first_damage))
}

/// Whether `target` is spared by `row`: the percent drain (direct type 9, `Bloodlust`: "Doesn't work on
/// bosses") takes nothing from a monster of `npc_rank` `BossMonster` or `DisablePercentDamage`
/// (`EMonsterRankTypes`; that the column holds this enum is by value, `tables/npc_template.md`).
pub fn spares(row: &MagicType3, target: &CombatFields) -> bool {
    row.direct_type == DIRECT_DRAIN_PERCENT
        && !target.is_player()
        && [
            EMonsterRankTypes::BossMonster,
            EMonsterRankTypes::DisablePercentDamage,
        ]
        .into_iter()
        .any(|rank| target.rank == rank as i32)
}

/// The changes of `row` cast by `caster` on `target` (module documentation); `stream` is the caster's
/// stream A (the spread draw of F9).
///
/// # Errors
/// [`VitalRefusal`]: [`VitalRefusal::NotBuilt`] for a row [`builds`] rejects.
pub fn plan(
    caster: &CombatFields,
    target: &CombatFields,
    row: &MagicType3,
    stream: &mut FRandomStream,
    settings: &MagicSettings,
) -> Result<Vec<VitalChange>, VitalRefusal> {
    if !builds(row) {
        return Err(VitalRefusal::NotBuilt(row.direct_type));
    }
    let mut out = Vec::with_capacity(2);
    let amount = row.first_damage;
    match row.direct_type {
        // A potion is used also at full HP or MP (module documentation).
        POTION_HP => out.push(VitalChange::Hp(amount)),
        POTION_MP => out.push(VitalChange::Mp(amount)),
        POTION_BOTH => {
            out.push(VitalChange::Hp(amount));
            out.push(VitalChange::Mp(amount));
            // A rejuvenation row's over-time part restores HP and MP alike (`Superior
            // Rejuvenation Potion`: `TimeDamage` 1500 over 20 s; K164 "HP-and-MP over time"; F11's
            // steps, `guessed (HDKO)`).
            if row.damage_over_time > 0
                && let Some(VitalChange::OverTime {
                    per_tick,
                    ticks,
                    first,
                    every,
                    ..
                }) = over_time(caster, target, row, stream, settings)?
            {
                out.push(VitalChange::OverTime {
                    kind: OverTimeKind::Restore,
                    per_tick,
                    ticks,
                    first,
                    every,
                });
            }
        }
        DIRECT_HP | DIRECT_HP_OVER_TIME | DIRECT_CURSE | DIRECT_PLACED_HP => {
            if amount > 0 {
                out.push(VitalChange::Hp(amount));
            } else if amount < 0 {
                let change = magic_damage(
                    caster,
                    target,
                    amount,
                    row.element,
                    stream,
                    &settings.magic_damage,
                )?;
                out.push(VitalChange::Hp(change));
            }
            if let Some(slot) = over_time(caster, target, row, stream, settings)? {
                out.push(slot);
            }
        }
        DIRECT_MP => {
            if amount != 0 {
                out.push(VitalChange::Mp(amount));
            }
            if let Some(slot) = over_time(caster, target, row, stream, settings)? {
                out.push(slot);
            }
        }
        DIRECT_REPAIR => out.push(VitalChange::RepairWorn(amount)),
        DIRECT_PERCENT_OF_MAXIMUM_HP => {
            let part =
                percent_of_maximum_hp(target.max_hp, amount).ok_or(VitalRefusal::Overflow)?;
            if part != 0 {
                out.push(VitalChange::Hp(part));
            }
        }
        DIRECT_DRAIN => {
            let change = magic_damage(
                caster,
                target,
                amount,
                row.element,
                stream,
                &settings.magic_damage,
            )?;
            out.push(VitalChange::Hp(change));
            if target.is_player() || !DRAINS_PLAYERS_ONLY.contains(&row.magic_id.0) {
                out.push(VitalChange::CasterHp(change.saturating_neg()));
            }
        }
        DIRECT_DRAIN_PERCENT => {
            let part = i32::try_from(i64::from(target.hp) * i64::from(amount) / PERCENT)
                .map_err(|_| VitalRefusal::Overflow)?;
            out.push(VitalChange::Hp(part.saturating_neg()));
            out.push(VitalChange::CasterHp(part));
        }
        // `Minor Sacrifice`: the heal of `FirstDamage`; its MP is the skill's `Msp`.
        SACRIFICE_MANA => {
            if amount > 0 {
                out.push(VitalChange::Hp(amount));
            }
        }
        // `Blood Sacrifice`: the caster's HP first, then the target's heal.
        SACRIFICE_HEALTH => {
            let cost = sacrificed_hp(caster.max_hp, row).ok_or(VitalRefusal::Overflow)?;
            let heal = i32::try_from(i64::from(cost) * i64::from(row.end_damage) / PERCENT)
                .map_err(|_| VitalRefusal::Overflow)?;
            out.push(VitalChange::Sacrifice(cost));
            if heal > 0 {
                out.push(VitalChange::Hp(heal));
            }
        }
        other => return Err(VitalRefusal::NotBuilt(other)),
    }
    Ok(out)
}

/// The HP change of direct type 51 on a target of maximum HP `max_hp`: `max_hp × FirstDamage / 100` in
/// `i64`, the integer division truncating toward zero (K323, guessed; a negative `FirstDamage` is a
/// damage); `None` for a value outside `i32`. A maximum below 0 counts as 0.
pub fn percent_of_maximum_hp(max_hp: i32, first_damage: i32) -> Option<i32> {
    let part = i64::from(max_hp.max(0)).checked_mul(i64::from(first_damage))? / PERCENT;
    i32::try_from(part).ok()
}

/// Whether `row` is paid with the caster's HP (direct type 115, `Blood Sacrifice`).
pub fn is_health_sacrifice(row: &MagicType3) -> bool {
    row.direct_type == SACRIFICE_HEALTH
}

/// The HP a sacrifice row (direct type 115) takes from a caster of maximum HP `max_hp`:
/// `max_hp × FirstDamage / 100`, in `i64` with integer division (registered guess); `None` for
/// another row or a value outside `i32`.
pub fn sacrificed_hp(max_hp: i32, row: &MagicType3) -> Option<i32> {
    if row.direct_type != SACRIFICE_HEALTH {
        return None;
    }
    let cost = i64::from(max_hp).checked_mul(i64::from(row.first_damage))? / PERCENT;
    i32::try_from(cost.max(0)).ok()
}

/// F11 (`guessed (HDKO)`): the over-time part of `row`, if it has one.
fn over_time(
    caster: &CombatFields,
    target: &CombatFields,
    row: &MagicType3,
    stream: &mut FRandomStream,
    settings: &MagicSettings,
) -> Result<Option<VitalChange>, VitalRefusal> {
    if row.duration_seconds == 0 || row.damage_over_time == 0 {
        return Ok(None);
    }
    let harms = row.damage_over_time < 0;
    let duration = Duration::from_secs(u64::from(row.duration_seconds));
    let (ticks, first) = if harms {
        (damage_steps(duration, settings.dot_step), FIRST_DAMAGE_STEP)
    } else {
        (steps_in(duration, settings.dot_step), settings.dot_step)
    };
    let ticks = u32::try_from(ticks).map_err(|_| VitalRefusal::Overflow)?;
    if ticks == 0 {
        return Ok(None);
    }
    let (kind, total) = if !harms {
        let kind = if row.direct_type == DIRECT_MP {
            OverTimeKind::Mana
        } else {
            OverTimeKind::Heal
        };
        (kind, row.damage_over_time)
    } else if row.element == ELEMENT_BLEEDING {
        (OverTimeKind::Damage, row.damage_over_time.saturating_neg())
    } else {
        let change = magic_damage(
            caster,
            target,
            row.damage_over_time,
            row.element,
            stream,
            &settings.magic_damage,
        )?;
        (OverTimeKind::Damage, change.saturating_neg())
    };
    let per_tick =
        i32::try_from(i64::from(total) / i64::from(ticks)).map_err(|_| VitalRefusal::Overflow)?;
    // A damage over time never steps by less than 1 (observed: 58 steps of 1 among 646 of the harpies'
    // curses, Phase 4 Task 38c).
    let least = i32::from(kind == OverTimeKind::Damage && total > 0);
    Ok(Some(VitalChange::OverTime {
        kind,
        per_tick: per_tick.max(least),
        ticks,
        first,
        every: settings.dot_step,
    }))
}

/// The whole steps of `step` in `duration`.
fn steps_in(duration: Duration, step: Duration) -> u128 {
    duration.as_millis() / step.as_millis().max(1)
}

/// The steps of a damage over `duration`: the first after [`FIRST_DAMAGE_STEP`], then one every `step`
/// up to the end.
pub fn damage_steps(duration: Duration, step: Duration) -> u128 {
    duration
        .checked_sub(FIRST_DAMAGE_STEP)
        .map_or(0, |rest| steps_in(rest, step).saturating_add(1))
}

/// F9 (`guessed (HDKO)`, `hdko/game/magic/MagicEngine.cpp:5821-5966`): the signed HP change of a
/// damaging amount `amount` (negative) of the element `element`, cast by `caster` on `target`.
///
/// A mage-line caster scales the amount by its CHA (`ceil(amount × CHA / 102.5)`); every caster
/// scales it by its magic power (neutral 100; the buffs 10 and 244 move it, Phase 4 Task 38c) and by the
/// target's resistance of the element with its bonus to all resistances (`m_bResistanceBonus`: the
/// warrior's passives, INT above 100; `485 × amount / (resistance + 510)`); a player outside the mage line
/// folds in its attack against the target's defence (a monster does neither this nor the constant part of
/// the magic power); the spread draws `RandRange(amount / 2 … 0)` from the caster's stream A
/// (`× 0.1 + amount × 0.85 − magic power`); a warrior-line caster halves it, a player target takes a
/// third; the result is capped at ±32000. A target that blocks magic takes 0.
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn magic_damage(
    caster: &CombatFields,
    target: &CombatFields,
    amount: i32,
    element: i32,
    stream: &mut FRandomStream,
    g: &MagicDamageGuess,
) -> Result<i32, CombatError> {
    if target.block_magic || caster.is_dead() || target.is_dead() {
        return Ok(0);
    }
    let mage = caster.is_player() && caster.category() == ClassCategory::Mage;
    // A monster's spell is its row's amount against the resistance alone (Phase 4 Task 38c, observed): the
    // same harpies' hits fell from 639 to 400 when the priest's defence rose, the steps of their curse
    // stayed 11 to 13 (`docs/phase-4/monster-skills.md` section 2).
    let folds_attack = caster.is_player() && !mage;
    let mut total = i64::from(amount);
    if mage {
        let scaled = (total as f64) * f64::from(caster.base.charisma) / g.charisma_divisor;
        total = to_i64(scaled.ceil())?;
    }
    let magic_power = i64::from(caster.magic_power);
    total = mul_div(total, magic_power, PERCENT)?;
    let resistance = usize::try_from(element - 1)
        .ok()
        .filter(|_| (1..=ELEMENT_COUNT).contains(&element))
        .and_then(|i| target.resistances.get(i).copied())
        .map_or(0, |r| i64::from(r) + i64::from(target.resistance_bonus));
    let divisor = resistance
        .checked_add(g.resist_offset)
        .ok_or(CombatError::Overflow)?;
    let mut damage = mul_div(g.coefficient, total, divisor)?;
    if folds_attack {
        let attack = mul_div(
            i64::from(caster.total_hit),
            i64::from(caster.attack_amount),
            g.attack_divisor.max(1),
        )?;
        let attack = mul_div(attack, i64::from(caster.player_attack_amount), PERCENT)?;
        let defence = i64::from(target.total_ac).max(0);
        let bound = defence
            .checked_add(g.defence_offset)
            .ok_or(CombatError::Overflow)?
            .max(1);
        let hit_b = mul_div(attack, g.hit_factor, bound)?;
        damage = if target.is_player() {
            hit_b
                .checked_mul(damage / g.ap_divisor.max(1))
                .ok_or(CombatError::Overflow)?
        } else {
            let scaled = hit_b as f32 * (damage as f32 / g.ap_divisor as f32);
            to_i64(f64::from(scaled.trunc()))?
        };
    }
    let (low, high) = {
        let half = damage / 2;
        if half < 0 { (half, 0) } else { (0, half) }
    };
    let low = i32::try_from(low).map_err(|_| CombatError::Overflow)?;
    let high = i32::try_from(high).map_err(|_| CombatError::Overflow)?;
    let roll = stream.rand_range(low, high);
    let spread = (roll as f32) * g.spread_factor + (damage as f32) * g.base_factor;
    // The constant part is a player's magic power. A monster's spell has none (observed on the Snowman,
    // Phase 4 Task 38c: 23 and 24 of 100, 20 of 85, the same share as the curses' 12 of 50).
    let flat = if caster.is_player() { magic_power } else { 0 };
    damage = to_i64(f64::from(spread.trunc()))?
        .checked_sub(flat)
        .ok_or(CombatError::Overflow)?;
    if caster.is_player() && caster.category() == ClassCategory::Warrior {
        damage /= g.warrior_divisor.max(1);
    }
    if target.is_player() {
        damage /= g.player_divisor.max(1);
    }
    let cap = g.cap.max(0);
    damage = damage.clamp(-cap, cap);
    i32::try_from(damage).map_err(|_| CombatError::Overflow)
}

/// `a × b / c` in checked `i64` (R-RUST-3, review m-9); a zero divisor gives 0, as HDKO's guard.
fn mul_div(a: i64, b: i64, c: i64) -> Result<i64, CombatError> {
    if c == 0 {
        return Ok(0);
    }
    a.checked_mul(b)
        .and_then(|product| product.checked_div(c))
        .ok_or(CombatError::Overflow)
}

/// A finite float to `i64`, truncated toward zero.
fn to_i64(value: f64) -> Result<i64, CombatError> {
    if !value.is_finite() || value.abs() >= 9.0e18 {
        return Err(CombatError::Overflow);
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a finite value inside i64, truncated as HDKO's static_cast"
    )]
    let whole = value.trunc() as i64;
    Ok(whole)
}
