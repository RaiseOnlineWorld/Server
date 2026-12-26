//! The set rows of the worn items in the recalc (`docs/phase-4/re-sets-runes.md`; Phase 4 Task 12,
//! K141): which rows apply (`0x1457BF640`) and what a row adds
//! (`MMONativePlayer_ApplyItemSetBonusToRecalc` `0x14577A550`).
//!
//! **Which rows.** Every counted item applies the rows of its own number, then each set worn applies
//! the one row of its exact combination of pieces ([`ro_content::set_index`]): a "threshold" is a row
//! of its own that holds the whole bonus of that combination, so a set never gives two rows, and a
//! combination without a row gives nothing. Duplicate pieces (two earrings, two rings) count twice.
//!
//! The body skips the rows whose number is in a list at `0x14C48E160`; it is empty in the image and no
//! writer is known, so no row is skipped (gap list, G-P4-26).

use ro_content::{
    SetBonus, SetBonusTable, extra_set_index, piece_weight, set_index, upgrade_level,
};

use super::arith::{Bounds, low_i16, low_u8};
use super::gear::{
    ALL_MONSTERS, GearBonuses, KIND_HEALTH_DRAIN, KIND_MANA_DAMAGE, KIND_MANA_DRAIN,
    SPECIAL_MONSTERS, SetBonuses,
};
use super::items::Sums;
use super::terms::WornItem;
use crate::combat::stats::DrainChances;

/// `GatheringBonusGroup` of the bonus to every gathering type (`+0xB7C`).
const ALL_GATHERING: i32 = 100;
/// The lowest monster family of the bonus arrays (`row − 10 < 0xF0`).
const FIRST_FAMILY: i32 = 10;
/// The number of family values (10 … 249).
const FAMILIES: u32 = 0xF0;
/// `APBonusClassType` / `ACBonusClassType` 1 … 5 (`row − 1 < 5`).
const CLASS_TYPES: u32 = 5;

/// The sets worn, with the number each has reached: in the order of their first piece.
#[derive(Debug, Default)]
pub(super) struct WornSets {
    sets: Vec<(u8, i32)>,
    extras: Vec<(u8, i32)>,
}

impl WornSets {
    /// Counts the worn item `worn` in its set and its extra set, if it has them. The extra set's upgrade
    /// level is that of its first piece.
    pub(super) fn count(&mut self, bounds: &Bounds, worn: &WornItem<'_>) {
        let (item, gear) = (&worn.def.item, &worn.def.gear);
        let weight = piece_weight(item.slot);
        if gear.set_number != 0 {
            let first = set_index(gear.set_number);
            piece(bounds, &mut self.sets, gear.set_number, weight, || first);
        }
        if gear.set_extra_number != 0 {
            piece(
                bounds,
                &mut self.extras,
                gear.set_extra_number,
                weight,
                || {
                    extra_set_index(
                        upgrade_level(&item.name, gear.quality),
                        gear.set_extra_number,
                    )
                },
            );
        }
    }

    /// Applies the row of every worn set, then of every worn extra set.
    pub(super) fn apply(&self, bounds: &Bounds, table: &SetBonusTable, sums: &mut Sums) {
        let sets = self.sets.iter().filter_map(|(_, index)| table.set(*index));
        let extras = self
            .extras
            .iter()
            .filter_map(|(_, index)| table.extra(*index));
        for row in sets.chain(extras) {
            set_row(bounds, sums, row, RowOf::Set);
        }
    }
}

/// Adds a piece of `weight` to the set `number` of `worn`, which starts at `first()`.
fn piece(
    bounds: &Bounds,
    worn: &mut Vec<(u8, i32)>,
    number: u8,
    weight: i32,
    first: impl FnOnce() -> i32,
) {
    if let Some((_, index)) = worn.iter_mut().find(|(held, _)| *held == number) {
        *index = bounds.add(*index, weight, "set_index");
    } else {
        worn.push((number, bounds.add(first(), weight, "set_index")));
    }
}

/// The rows of the single worn item `worn` (its own number, in both tables).
pub(super) fn item_rows(
    bounds: &Bounds,
    table: &SetBonusTable,
    worn: &WornItem<'_>,
    sums: &mut Sums,
) {
    let number = worn.def.item.item_id.0;
    for row in [table.set(number), table.extra(number)]
        .into_iter()
        .flatten()
    {
        set_row(bounds, sums, row, RowOf::Item(worn.slot));
    }
}

/// Where a set row is applied (`slotIndex` of `0x14577A550`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum RowOf {
    /// The bonus of the single item worn in this equipment slot.
    Item(u16),
    /// The bonus of a whole set (`slotIndex` 1000).
    Set,
}

/// One set row: `ApplyItemSetBonusToRecalc(player, row, slotIndex)` (`0x14577A550`).
pub(super) fn set_row(bounds: &Bounds, sums: &mut Sums, row: &SetBonus, of: RowOf) {
    const FIELD: &str = "set_bonus";
    let gear = &mut sums.gear;
    for (total, value) in [
        (&mut sums.ac, row.defense_bonus),
        (&mut sums.max_health, row.health_bonus),
        (&mut sums.max_mana, row.mana_bonus),
        (&mut sums.stats.strength, row.strength_bonus),
        (&mut sums.stats.stamina, row.stamina_bonus),
        (&mut sums.stats.dexterity, row.dexterity_bonus),
        (&mut sums.stats.intelligence, row.intelligence_bonus),
        (&mut sums.stats.charisma, row.charisma_bonus),
        (&mut sums.resistances.fire, row.flame_resistance),
        (&mut sums.resistances.cold, row.glacier_resistance),
        (&mut sums.resistances.lightning, row.lightning_resistance),
        (&mut sums.resistances.magic, row.magic_resistance),
        (&mut sums.resistances.disease, row.curse_resistance),
        (&mut sums.resistances.poison, row.poison_resistance),
        (&mut gear.max_weight, row.maximum_weight_bonus),
    ] {
        *total = bounds.add(*total, value, FIELD);
    }
    // The byte totals take the value's low byte, without the runes' clamp.
    for (total, value) in [
        (&mut gear.experience_gain, row.experience_bonus_percent),
        (&mut gear.coin_gain, row.coin_bonus_percent),
        (&mut gear.battle_points, row.national_point_bonus),
        (&mut sums.ap_bonus_amount, row.attack_bonus_percent),
    ] {
        *total = total.wrapping_add(low_u8(value));
    }
    type_bonuses(gear, row);
    match of {
        RowOf::Item(slot) => {
            if let Some(slot) = gear.slot_mut(slot) {
                slot.drains = DrainChances {
                    hp_leech: row.health_leech_success_rate,
                    mp_leech: row.mana_leech_success_rate,
                    mp_burn: row.mana_burn_success_rate,
                };
                add_drains(&mut slot.amounts, row);
            }
        }
        RowOf::Set => {
            let [leech, burn, mana_leech] = &mut gear.set_drains;
            *leech = leech.wrapping_add(low_i16(row.health_drain_bonus));
            *burn = burn.wrapping_add(low_i16(row.mana_damage_bonus));
            *mana_leech = mana_leech.wrapping_add(low_i16(row.mana_drain_bonus));
        }
    }
    add_drains(&mut gear.totals, row);
    set_totals(bounds, &mut gear.set, row);
}

/// The HP drain, mana damage and mana drain of `row` added to `amounts` by kind.
fn add_drains(amounts: &mut [i16; 9], row: &SetBonus) {
    for (kind, value) in [
        (KIND_HEALTH_DRAIN, row.health_drain_bonus),
        (KIND_MANA_DAMAGE, row.mana_damage_bonus),
        (KIND_MANA_DRAIN, row.mana_drain_bonus),
    ] {
        if let Some(amount) = amounts.get_mut(kind) {
            *amount = amount.wrapping_add(low_i16(value));
        }
    }
}

/// The bonus arrays' part of `0x14577A550`: the class pair, the four families and the fixed entries.
fn type_bonuses(gear: &mut GearBonuses, row: &SetBonus) {
    let (attack, defence) = (&mut gear.attack_by_type, &mut gear.defence_by_type);
    let within = |t: i32, first: i32, count: u32| {
        t.checked_sub(first)
            .and_then(|offset| u32::try_from(offset).ok())
            .is_some_and(|offset| offset < count)
    };
    for (array, t, value) in [
        (
            &mut *attack,
            row.attack_bonus_class_type,
            row.attack_bonus_class_percent,
        ),
        (
            &mut *defence,
            row.defense_bonus_class_type,
            row.defense_bonus_class_percent,
        ),
    ] {
        if within(t, 1, CLASS_TYPES) {
            array.add(low_u8(t), low_u8(value));
        }
    }
    for (t, value) in [
        (row.attack_bonus_family_1, row.attack_bonus_against_family_1),
        (row.attack_bonus_family_2, row.attack_bonus_against_family_2),
        (row.attack_bonus_family_3, row.attack_bonus_against_family_3),
        (row.attack_bonus_family_4, row.attack_bonus_against_family_4),
    ] {
        if within(t, FIRST_FAMILY, FAMILIES) {
            attack.add(low_u8(t), low_u8(value));
        }
    }
    for (t, value) in [
        (
            row.defense_bonus_family_1,
            row.defense_bonus_against_family_1,
        ),
        (
            row.defense_bonus_family_2,
            row.defense_bonus_against_family_2,
        ),
        (
            row.defense_bonus_family_3,
            row.defense_bonus_against_family_3,
        ),
        (
            row.defense_bonus_family_4,
            row.defense_bonus_against_family_4,
        ),
    ] {
        if within(t, FIRST_FAMILY, FAMILIES) {
            defence.add(low_u8(t), low_u8(value));
        }
    }
    for (t, against, from) in [
        (
            ALL_MONSTERS,
            row.all_family_attack_bonus,
            row.all_family_defense_bonus,
        ),
        (
            SPECIAL_MONSTERS,
            row.boss_attack_bonus,
            row.boss_defense_bonus,
        ),
        (1, row.warrior_attack_bonus, row.warrior_defense_bonus),
        (2, row.rogue_attack_bonus, row.rogue_defense_bonus),
        (3, row.mage_attack_bonus, row.mage_defense_bonus),
        (4, row.priest_attack_bonus, row.priest_defense_bonus),
    ] {
        attack.add(t, low_u8(against));
        defence.add(t, low_u8(from));
    }
}

/// The extended block of `0x14577A550` (`+0x13A4` … `+0x1454`, `+0xB30` …).
fn set_totals(bounds: &Bounds, set: &mut SetBonuses, row: &SetBonus) {
    // The damage procs of the row (Phase 7 Task 38), each into the next free entry.
    for (on, skill, rate) in [
        (
            super::gear::ProcOn::HitByPlayer,
            row.receive_damage_skill_player,
            row.receive_damage_success_rate_player,
        ),
        (
            super::gear::ProcOn::HitByMonster,
            row.receive_damage_skill_monster,
            row.receive_damage_success_rate_monster,
        ),
        (
            super::gear::ProcOn::HittingPlayer,
            row.cause_damage_skill_player,
            row.cause_damage_success_rate_player,
        ),
        (
            super::gear::ProcOn::HittingMonster,
            row.cause_damage_skill_monster,
            row.cause_damage_success_rate_monster,
        ),
    ] {
        if skill > 0
            && rate > 0
            && let Some(free) = set
                .damage_procs
                .iter_mut()
                .find(|entry| entry.on == super::gear::ProcOn::Never)
        {
            *free = super::gear::DamageProc { on, skill, rate };
        }
    }
    const FIELD: &str = "set_bonus";
    if row.gathering_bonus_group == ALL_GATHERING {
        set.all_gathering_bonus =
            bounds.add(set.all_gathering_bonus, row.gathering_bonus_rate, FIELD);
    } else if let Some(total) = usize::try_from(row.gathering_bonus_group)
        .ok()
        .filter(|group| *group > 0)
        .and_then(|group| set.gathering_bonus.get_mut(group))
    {
        *total = bounds.add(*total, row.gathering_bonus_rate, FIELD);
    }
    for (total, value) in [
        (&mut set.drop_rate, row.increase_drop_rate),
        (
            &mut set.increase_speed_debuff_rate,
            row.increase_speed_debuff_rate,
        ),
        (
            &mut set.decrease_speed_debuff_rate,
            row.decrease_speed_debuff_rate,
        ),
        (
            &mut set.health_potion_success_rate,
            row.increase_health_potion_recovery_success_rate,
        ),
        (
            &mut set.health_potion_recovery,
            row.increase_health_potion_recovery,
        ),
        (
            &mut set.mana_potion_success_rate,
            row.increase_mana_potion_recovery_success_rate,
        ),
        (
            &mut set.mana_potion_recovery,
            row.increase_mana_potion_recovery,
        ),
        (
            &mut set.damage_success_rate,
            row.increase_damage_success_rate,
        ),
        (&mut set.damage_rate, row.increase_damage_rate),
        (&mut set.mount_speed, row.increase_mount_speed),
        (
            &mut set.health_regeneration_success_rate,
            row.increase_health_regeneration_success_rate,
        ),
        (
            &mut set.health_regeneration,
            row.increase_health_regeneration_rate,
        ),
        (
            &mut set.mana_regeneration_success_rate,
            row.increase_mana_regeneration_success_rate,
        ),
        (
            &mut set.mana_regeneration,
            row.increase_mana_regeneration_rate,
        ),
        (&mut set.upgrade_rate, row.increase_upgrade_rate),
        (
            &mut set.rewindable_upgrade_rate,
            row.increase_rewindable_upgrade_rate,
        ),
        (
            &mut set.dungeon_monster_damage_rate,
            row.increase_dungeon_monster_damage_rate,
        ),
        (
            &mut set.party_member_experience_rate,
            row.increase_party_member_experience_rate,
        ),
        (
            &mut set.gathering_double_drop_rate,
            row.gathering_double_drop_rate,
        ),
        (
            &mut set.gathering_double_experience_rate,
            row.gathering_double_experience_rate,
        ),
        (
            &mut set.crafting_double_experience_rate,
            row.crafting_double_experience_rate,
        ),
    ] {
        *total = bounds.add(*total, value, FIELD);
    }
    for (list, value) in [
        (&mut set.trigger_extras, row.trigger_extras_id),
        (
            &mut set.reduce_debuff_duration,
            row.reduce_debuff_duration_percent,
        ),
    ] {
        if value > 0
            && let Some(free) = list.iter_mut().find(|entry| **entry == 0)
        {
            *free = value;
        }
    }
    for (first, value) in [
        (&mut set.skill_under_10, row.use_skill_at_health_10),
        (&mut set.skill_under_20, row.use_skill_at_health_20),
        (
            &mut set.health_regeneration_value,
            row.increase_health_regeneration_value,
        ),
        (
            &mut set.mana_regeneration_value,
            row.increase_mana_regeneration_value,
        ),
        (
            &mut set.automatic_anti_defence_skill,
            row.use_automatic_anti_defense_skill,
        ),
    ] {
        if *first == 0 && value > 0 {
            *first = value;
        }
    }
}
