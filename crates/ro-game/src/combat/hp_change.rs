//! The HP change of a hit or a heal (`ApplyDamageServerNative` `0x145778400` → `0x1457786E0` →
//! `HpChange` `0x14577C5F0` / `0x1457A0400` for an NPC, `0x1457A61B0` for a player; `fsd` §7.1 – §7.4,
//! K141), in the bodies' order. A negative amount is damage, a positive one healing.
//!
//! **An NPC or monster target:** the clamp to its remaining HP (before the wear, which makes the
//! captured wear values come out, `fsd` §8.3), the ±200,000 cap, the attacker's weapon wear by the
//! applied amount (skipped for an over-time tick), the damage list, the death at HP below 1 once,
//! the HP notice to the attacker.
//!
//! **A player target:** the fixed override, the −200,000 cap; the attacker's weapon wear and the
//! victim's armour wear by the applied amount, before the victim's own reductions; the last-damage
//! stamp; no HP loss for authority 0 or 250 (except the body's `−29832`); sitting ends; the mirror
//! split or MP first, the mana absorb, the chance reduction and the class passives; `UserEventDamage`;
//! the clamped HP write; the death at HP 0 or below.
//!
//! A zero amount changes nothing and adds no list entry; the body then calls `0x145780740` for a
//! player source, whose record was not read (`fsd` O-5): it stops on R-PROTO-1, nothing is sent.
//!
//! The function is pure: it returns what changes ([`HpChange`]); the instance's apply writes it.

use super::arith::{CombatError, add, mul_div, sub};
use super::settings::CombatSettings;
use super::stats::{ClassCategory, CombatFields, NO_PARTY};
use crate::random_stream::FRandomStream;

/// The ±200,000 cap of one HP change.
const HP_CHANGE_CAP: i32 = 200_000;
/// The amount a game master's character loses HP by all the same (the body's `a != -29832`).
const GAME_MASTER_HIT: i32 = -29_832;
/// `AuthorityTypes::AUTHORITY_GAME_MASTER`.
const AUTHORITY_GAME_MASTER: u8 = 0;
/// `AuthorityTypes::AUTHORITY_LIMITED_GAME_MASTER`.
const AUTHORITY_LIMITED_GAME_MASTER: u8 = 250;
/// `PlayerResHpType::SITDOWN`.
const RES_HP_SITTING: u8 = 1;
/// `PlayerResHpType::DEAD`.
const RES_HP_DEAD: u8 = 2;
/// `m_bManaAbsorb` 15 with `m_bManaAbsorbtime` 0 converts four times the part to MP.
const MANA_ABSORB_SPECIAL: i32 = 15;
/// Its multiplier.
const MANA_ABSORB_SPECIAL_FACTOR: i32 = 4;
/// `m_bManaAbsorbtime` below this still converts the part.
const MANA_ABSORB_TIMES: i32 = 5;
/// `RandRange(0, 100)` of the chance reduction.
const REDUCTION_ROLL_MAX: i32 = 100;
/// The rogue passive: level above 51, points above 51, 95 %.
const ROGUE_PASSIVE_LEVEL: u8 = 51;
/// Its point bound (exclusive).
const ROGUE_PASSIVE_POINTS: u8 = 51;
/// Its percent.
const ROGUE_PASSIVE_PERCENT: i32 = 95;
/// The classes (`% 100`) of the 85 % and 90 % passives.
const DEFENCE_PASSIVE_CLASSES: [u8; 4] = [6, 8, 10, 12];
/// The 85 % passive: points from 10, level from 70.
const STRONG_PASSIVE: (u8, u8, i32) = (10, 70, 85);
/// The 90 % passive: points 5 … 9, level from 65.
const WEAK_PASSIVE: (u8, u8, u8, i32) = (5, 9, 65, 90);
/// The HP a lethal hit leaves to a game master, or where `+0xAF8` names the source (`fsd` §7.4
/// step 9).
const KEPT_ALIVE_HP: i32 = 101;
/// `% 100` of the class byte.
const CLASS_TYPE_DIVISOR: u8 = 100;

/// What dealt the damage.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DamageKind {
    /// A basic attack.
    Basic,
    /// A skill.
    Skill,
    /// A tick of an over-time effect: no weapon wear.
    OverTime,
    /// A regeneration tick (Task 29, [`crate::regen`]): healing without a source, nothing wears.
    Regeneration,
}

/// The source of an HP change.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HpSource {
    /// The source is a player (`m_unitType == 0`): its weapons wear.
    pub is_player: bool,
    /// The source is the target itself (`source == self`: no source).
    pub is_self: bool,
}

/// What one HP change does.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct HpChange {
    /// The HP after the change.
    pub hp_after: i32,
    /// The MP after the change.
    pub mana_after: i32,
    /// `m_bManaAbsorbtime` after the change.
    pub mana_absorb_time_after: i32,
    /// The signed amount the HP record shows: the change after every clamp and reduction (for a
    /// lethal hit on an NPC, minus the HP it had).
    pub shown: i32,
    /// The amount the attacker's weapons wear by (`ItemWoreOut(source, 1, −a)`).
    pub dealt_wear: Option<i32>,
    /// The amount the victim's armour wears by (`ItemWoreOut(self, 2, −a)`).
    pub taken_wear: Option<i32>,
    /// The damage the NPC's damage list records for the source.
    pub ledger: Option<i32>,
    /// The last-damage stamp of a player target.
    pub stamp: bool,
    /// The target stood up (`m_bResHpType` 1 or 2 → 0).
    pub stood_up: bool,
    /// The combat-state touch of `0x1457786E0` ran: a damaging amount on a living target (the
    /// source's last-damage stamp; `fsd` §7.2).
    pub touched: bool,
    /// The HP notice goes out (`0x1457B34C0`): an NPC's HP changed by a player source, or a
    /// player's HP changed.
    pub notify: bool,
    /// The target dies (once: it was alive before).
    pub dies: bool,
}

impl HpChange {
    /// The hit of a duel's opponent (Phase 7 Task 19): it leaves the last HP instead of killing, and wears
    /// no item on either side. Whether it would have killed: the duel is decided.
    pub fn spare(&mut self) -> bool {
        self.dealt_wear = None;
        self.taken_wear = None;
        if !self.dies {
            return false;
        }
        self.dies = false;
        self.hp_after = 1;
        true
    }
}

/// The HP change of `amount` (negative damage, positive healing) on `t` from `source`; `stream` is
/// the target's stream A (the chance reduction's draw).
///
/// # Errors
/// [`CombatError::Overflow`] for content outside `i32`.
pub fn apply_damage(
    t: &CombatFields,
    amount: i32,
    source: Option<HpSource>,
    kind: DamageKind,
    stream: &mut FRandomStream,
    settings: &CombatSettings,
) -> Result<HpChange, CombatError> {
    let unchanged = HpChange {
        hp_after: t.hp,
        mana_after: t.mana,
        mana_absorb_time_after: t.hp_inputs.mana_absorb_time,
        ..HpChange::default()
    };
    if t.is_dead() {
        return Ok(unchanged);
    }
    // The fixed override tests `source != self`, which no source passes too (`fsd` §7.2; m-11).
    let not_self = source.is_none_or(|s| !s.is_self);
    let source = source.filter(|s| !s.is_self);
    if t.is_player() {
        let arm = PlayerArm {
            source,
            not_self,
            kind,
        };
        player(t, amount, arm, stream, settings, unchanged)
    } else {
        Ok(npc(t, amount, source, kind, unchanged))
    }
}

/// The non-player arm (`0x1457786E0`, `0x1457A0400`).
fn npc(
    t: &CombatFields,
    amount: i32,
    source: Option<HpSource>,
    kind: DamageKind,
    unchanged: HpChange,
) -> HpChange {
    let mut amount = amount;
    if amount < 0 && amount < t.hp.saturating_neg() {
        amount = t.hp.saturating_neg();
    }
    if amount == 0 {
        return unchanged;
    }
    let a = amount.clamp(-HP_CHANGE_CAP, HP_CHANGE_CAP);
    let hp_after = if a < 0 {
        if t.hp < a.saturating_neg() {
            0
        } else {
            t.hp.saturating_add(a)
        }
    } else {
        t.hp.saturating_add(a).min(t.max_hp)
    };
    let mut out = HpChange {
        hp_after,
        shown: a,
        touched: amount < 0,
        ..unchanged
    };
    if let Some(source) = source {
        if source.is_player && a < 0 && kind != DamageKind::OverTime {
            out.dealt_wear = Some(-a);
        }
        // The notice to the attacker: a player source only (`fsd` §7.3; review m-11).
        out.notify = source.is_player;
        if a < 0 {
            out.ledger = Some(-a);
        }
    }
    out.dies = hp_after < 1;
    out
}

/// What the player arm reads of the call besides the target and the amount.
#[derive(Debug, Clone, Copy)]
struct PlayerArm {
    /// The source, `None` for none or the target itself.
    source: Option<HpSource>,
    /// `source != self` (true for no source): the fixed override applies.
    not_self: bool,
    /// What dealt the damage.
    kind: DamageKind,
}

/// The player arm (`0x1457786E0`, `0x1457A61B0`).
fn player(
    t: &CombatFields,
    amount: i32,
    arm: PlayerArm,
    stream: &mut FRandomStream,
    settings: &CombatSettings,
    unchanged: HpChange,
) -> Result<HpChange, CombatError> {
    let PlayerArm {
        source,
        not_self,
        kind,
    } = arm;
    let inputs = &t.hp_inputs;
    let mut amount = amount;
    if not_self && inputs.fixed_override != 0 {
        amount = inputs.fixed_override;
    }
    if amount == 0 {
        return Ok(unchanged);
    }
    let mut out = HpChange {
        touched: amount < 0,
        ..unchanged
    };
    let has_source = source.is_some();
    if amount > 0 {
        // Healing (step 10): an undead takes it as damage from step 9 on.
        let a = amount.min(HP_CHANGE_CAP);
        if inputs.is_undead {
            return finish(t, -a, has_source, out);
        }
        return finish(t, a, has_source, out);
    }
    let mut a = amount.max(-HP_CHANGE_CAP);
    if let Some(source) = source {
        if source.is_player && kind != DamageKind::OverTime {
            out.dealt_wear = Some(-a);
        }
        out.taken_wear = Some(-a);
    }
    out.stamp = true;
    let game_master =
        t.authority == AUTHORITY_GAME_MASTER || t.authority == AUTHORITY_LIMITED_GAME_MASTER;
    if game_master && a != GAME_MASTER_HIT {
        return Ok(out);
    }
    if inputs.res_hp_type == RES_HP_SITTING || inputs.res_hp_type == RES_HP_DEAD {
        out.stood_up = true;
    }
    // 8a: the mirror split (parties are Phase 6) or MP first.
    if inputs.mirror_damage && inputs.party_id != NO_PARTY {
        let share = mul_div(a, inputs.mirror_amount, 100)?;
        a = sub(a, share)?;
    } else if inputs.mana_first && source.is_some() {
        if a.saturating_abs() <= out.mana_after {
            out.mana_after = add(out.mana_after, a)?;
            return Ok(out);
        }
        let paid = out.mana_after;
        a = sub(paid, a.saturating_abs())?;
        out.mana_after = 0;
    }
    // 8b: the mana absorb, from the original amount.
    if inputs.mana_absorb > 0 {
        let part = mul_div(inputs.mana_absorb, amount, 100)?;
        a = sub(a, part)?;
        if inputs.mana_absorb == MANA_ABSORB_SPECIAL && inputs.mana_absorb_time == 0 {
            out.mana_after = add(
                out.mana_after,
                part.saturating_mul(MANA_ABSORB_SPECIAL_FACTOR),
            )?;
        } else if inputs.mana_absorb_time != 0 {
            if inputs.mana_absorb_time < MANA_ABSORB_TIMES {
                out.mana_after = add(out.mana_after, part.saturating_abs())?;
            }
            out.mana_absorb_time_after = inputs.mana_absorb_time.saturating_add(1);
        } else {
            out.mana_after = add(out.mana_after, part)?;
        }
    }
    // 8c: the chance reduction and the class passives.
    if !settings.passive_reductions_off {
        if inputs.reduction_percent != 0
            && inputs.reduction_chance != 0
            && stream.rand_range(0, REDUCTION_ROLL_MAX) <= i32::from(inputs.reduction_chance)
        {
            a = sub(a, mul_div(i32::from(inputs.reduction_percent), a, 100)?)?;
        }
        let class_type = t.class_id % CLASS_TYPE_DIVISOR;
        let cap = settings.level_cap;
        if ClassCategory::of(class_type) == ClassCategory::Rogue
            && t.level > ROGUE_PASSIVE_LEVEL
            && inputs.rogue_passive_points > ROGUE_PASSIVE_POINTS
            && i64::from(inputs.rogue_passive_points) <= cap
        {
            a = mul_div(a, ROGUE_PASSIVE_PERCENT, 100)?;
        }
        if DEFENCE_PASSIVE_CLASSES.contains(&class_type) {
            let p = inputs.defence_passive_points;
            if p >= STRONG_PASSIVE.0 && i64::from(p) <= cap && t.level >= STRONG_PASSIVE.1 {
                a = mul_div(a, STRONG_PASSIVE.2, 100)?;
            } else if (WEAK_PASSIVE.0..=WEAK_PASSIVE.1).contains(&p) && t.level >= WEAK_PASSIVE.2 {
                a = mul_div(a, WEAK_PASSIVE.3, 100)?;
            }
        }
    }
    finish(t, a, has_source, out)
}

/// Steps 9, 10, 12 and 13 of the player arm: `UserEventDamage`, the clamped HP write (a lethal hit
/// leaves 101 HP to a game master, and where `+0xAF8` names the source), the notice and the death.
fn finish(
    t: &CombatFields,
    a: i32,
    has_source: bool,
    out: HpChange,
) -> Result<HpChange, CombatError> {
    let mut out = out;
    let mut a = a;
    if a < 0 && t.hp_inputs.user_event_damage != 0 {
        a = t.hp_inputs.user_event_damage;
    }
    let kept_alive = t.authority == AUTHORITY_GAME_MASTER
        || (has_source && t.hp_inputs.keeps_alive_against_source);
    out.hp_after = if a >= 0 {
        t.hp.saturating_add(a).min(t.max_hp)
    } else if a.saturating_neg() < t.hp {
        add(t.hp, a)?
    } else if kept_alive {
        KEPT_ALIVE_HP
    } else {
        0
    };
    out.shown = sub(out.hp_after, t.hp)?;
    out.notify = out.hp_after != t.hp;
    out.dies = out.hp_after <= 0;
    Ok(out)
}
