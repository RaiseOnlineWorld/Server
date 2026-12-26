//! The runes of a worn item in the recalc (`fad` §1.3, `docs/phase-4/re-sets-runes.md`; Phase 4 Task
//! 12): which of its four sockets count, what a counted line adds
//! (`MMO_Native_Player_AddItemBonusByType` `0x1457BD490`) and the gear score it gives (`0x14574E8F0`).
//!
//! **Expiry.** The client's body does not look at `RuinExpirationTime`: there the server clears an
//! expired rune. This server refreshes it to the record of its place ([`crate::item::rune::ended_rune`],
//! P9-139, K329), which keeps the bonus on weapons and shields: a rune whose time has passed does not
//! count, whatever its flag (register row, guessed).
//!
//! **Hands (K329).** A rune limited to a hand counts only in that hand's slot ([`counts`]): the
//! Arcstones of a one-hand weapon and a shield are limited to the left hand, those of a two-hand weapon
//! to the right (`content.rune_stone_type` decision 4), so a one-hand weapon's Arcstone counts only in
//! the left slot.

use ro_content::RuneScoreTable;
use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType, EquipmentType};

use super::arith::{Bounds, cvtt, f32_of, low_u8};
use super::items::Sums;
use crate::player::RuneSlot;

/// The `LimitedSlot` value of the equipment slot `slot` (`fad` §1.3: slot 0 → 2, 2 → 1, 6 → 4, 8 → 3,
/// 9 → 6, 11 → 5); none of the six for every other slot.
fn limited_slot(slot: u16) -> ERuinLimitedSlotType {
    let is = |t: EquipmentType| u16::from(u8::from(t)) == slot;
    if is(EquipmentType::Rightear) {
        ERuinLimitedSlotType::RightEarring
    } else if is(EquipmentType::Leftear) {
        ERuinLimitedSlotType::LeftEarring
    } else if is(EquipmentType::WeaponRight) {
        ERuinLimitedSlotType::RightHand
    } else if is(EquipmentType::WeaponLeft) {
        ERuinLimitedSlotType::LeftHand
    } else if is(EquipmentType::Rightring) {
        ERuinLimitedSlotType::RightRing
    } else if is(EquipmentType::Leftring) {
        ERuinLimitedSlotType::LeftRing
    } else {
        ERuinLimitedSlotType::None
    }
}

/// Whether the rune `rune` of the item worn in `slot` counts at `now_unix_s`: its socket is open and
/// holds a rune, the rune is not limited to another slot, and its time has not passed.
pub(super) fn counts(rune: &RuneSlot, slot: u16, now_unix_s: i64) -> bool {
    rune.is_open
        && !matches!(rune.kind, ERuinType::Lock | ERuinType::Unlock)
        && (rune.limited == ERuinLimitedSlotType::None || rune.limited == limited_slot(slot))
        && !is_expired(rune, now_unix_s)
}

/// Whether the rune's time has passed at `now_unix_s` (`RuinExpirationTime`, 0 = never).
pub(super) fn is_expired(rune: &RuneSlot, now_unix_s: i64) -> bool {
    rune.expiration_time != 0 && i64::from(rune.expiration_time) <= now_unix_s
}

/// The gear score of a counted rune (`0x14574E8F0`): `trunc((f32) value × multiplier)` with the
/// multiplier of the item's `quality`, the rune's type and the wearer's class; 0 without a row or class.
pub(super) fn gear_score(
    scores: &RuneScoreTable,
    rune: &RuneSlot,
    quality: i32,
    base_class: Option<usize>,
) -> i32 {
    base_class
        .and_then(|class| scores.multiplier(rune.kind, quality, class))
        .map_or(0, |multiplier| cvtt(f32_of(rune.value) * multiplier))
}

/// The byte a rune adds to a byte total: `clamp(v, 0, 255)`.
fn rune_byte(value: i32) -> u8 {
    low_u8(value.clamp(0, i32::from(u8::MAX)))
}

/// One counted rune line: `AddItemBonusByType(player, rune, v)` (`0x1457BD490`).
pub(super) fn rune_line(bounds: &Bounds, sums: &mut Sums, rune: ERuinType, v: i32) {
    const FIELD: &str = "rune_bonus";
    let gear = &mut sums.gear;
    let total = match rune {
        ERuinType::Acbonus => &mut sums.ac,
        ERuinType::Hpbonus => &mut sums.max_health,
        ERuinType::Mpbonus => &mut sums.max_mana,
        ERuinType::Strstat => &mut sums.stats.strength,
        ERuinType::Healthstat => &mut sums.stats.stamina,
        ERuinType::Dexstat => &mut sums.stats.dexterity,
        ERuinType::Intstat => &mut sums.stats.intelligence,
        ERuinType::Mpstat => &mut sums.stats.charisma,
        ERuinType::Flameresistance => &mut sums.resistances.fire,
        ERuinType::Glacierresistance => &mut sums.resistances.cold,
        ERuinType::Lightningresistance => &mut sums.resistances.lightning,
        ERuinType::Poisonresistance => &mut sums.resistances.poison,
        ERuinType::Magicresistance => &mut sums.resistances.magic,
        ERuinType::Curseresistance => &mut sums.resistances.disease,
        ERuinType::Maxweightbonus => &mut gear.max_weight,
        ERuinType::Gatheringxp => &mut gear.rune.gathering_experience,
        ERuinType::Gatheringspeed => &mut gear.rune.gathering_speed,
        ERuinType::Craftingxp => &mut gear.rune.crafting_experience,
        ERuinType::Craftingspeed => &mut gear.rune.crafting_speed,
        ERuinType::Boostcriticaldamage => &mut gear.rune.critical_damage,
        ERuinType::Boosttruedamage => &mut gear.rune.true_damage,
        ERuinType::Boostdroprate => &mut gear.rune.drop_rate,
        ERuinType::Boosteverydamage => &mut gear.rune.every_damage,
        // The weapon kinds take half of the value, toward zero.
        ERuinType::Daggerac => return half(bounds, &mut sums.weapon_defense.dagger, v),
        ERuinType::Swordac => return half(bounds, &mut sums.weapon_defense.sword, v),
        ERuinType::Axeac => return half(bounds, &mut sums.weapon_defense.axe, v),
        ERuinType::Maceac => return half(bounds, &mut sums.weapon_defense.mace, v),
        ERuinType::Spearac => return half(bounds, &mut sums.weapon_defense.spear, v),
        ERuinType::Bowac => return half(bounds, &mut sums.weapon_defense.bow, v),
        // The byte totals.
        ERuinType::Attackbonus => {
            sums.ap_bonus_amount = sums.ap_bonus_amount.wrapping_add(rune_byte(v));
            return;
        }
        ERuinType::Expbonus => {
            gear.experience_gain = gear.experience_gain.wrapping_add(rune_byte(v));
            return;
        }
        ERuinType::Coinbonus => {
            gear.coin_gain = gear.coin_gain.wrapping_add(rune_byte(v));
            return;
        }
        ERuinType::Battlepointbonus => {
            gear.battle_points = gear.battle_points.wrapping_add(rune_byte(v));
            return;
        }
        // The bonus arrays' class entries: warrior 1, rogue 2, mage 3, priest 4.
        ERuinType::Attackbonusbywarrior
        | ERuinType::Attackbonusbyrogue
        | ERuinType::Attackbonusbymage
        | ERuinType::Attackbonusbypriest => {
            let class = class_of(rune, ERuinType::Attackbonusbywarrior);
            gear.attack_by_type.add(class, rune_byte(v));
            return;
        }
        ERuinType::Acbonusbywarrior
        | ERuinType::Acbonusbyrogue
        | ERuinType::Acbonusbymage
        | ERuinType::Acbonusbypriest => {
            let class = class_of(rune, ERuinType::Acbonusbywarrior);
            gear.defence_by_type.add(class, rune_byte(v));
            return;
        }
        // No case of the switch: a locked and an open empty socket, and the enum's end.
        ERuinType::Lock | ERuinType::Unlock | ERuinType::Ruintypemax => return,
    };
    *total = bounds.add(*total, v, FIELD);
}

/// `field += idiv(v, 2)`.
fn half(bounds: &Bounds, field: &mut i32, v: i32) {
    *field = bounds.add(*field, v / 2, "rune_bonus");
}

/// The class category (1 … 4) of a rune type of the four that follow each other from `warrior` on.
fn class_of(rune: ERuinType, warrior: ERuinType) -> u8 {
    u8::from(rune)
        .saturating_sub(u8::from(warrior))
        .saturating_add(1)
}
