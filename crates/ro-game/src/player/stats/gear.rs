//! What worn gear adds besides the item columns (`docs/phase-4/re-sets-runes.md`; Phase 4 Task 12,
//! K141): the totals the rune lines ([`super::runes`], `0x1457BD490`) and the set rows
//! ([`super::sets`], `0x14577A550`) add to, and their limits (`0x145779770`).
//!
//! **Arithmetic.** The 32-bit fields are summed checked (R-RUST-3). The client keeps some totals in a
//! byte and some in 16 bits and adds to them with that width: these wrap here as they do there (`fad`
//! §1 porting rule 3), and the limits are applied to the wrapped total.
//!
//! **One deviation:** the client's reset (`0x1457BF640`) leaves `m_IncreaseHPRegenValue` (`+0x13CC`) and
//! `m_IncreaseMPRegenValue` (`+0x13D8`) as they were, so the value of a set that was taken off stays for
//! the session. Here every recalc starts from 0 (register row, guessed).

use ro_content::BonusLimitTable;

use super::arith::{low_i16, low_u8};
use super::items::bound;
use crate::combat::stats::{DrainChances, TypeBonus};
use crate::player::TargetBonus;

/// Entries of `m_TriggerSetItemExtras` and `m_ReduceDebuffDurationSetItem` (the loops of
/// `0x14577A550` stop at 5; a sixth is dropped).
const SET_LIST_LEN: usize = 5;
/// The gathering types of `GatheringBonusGroup`: 1 … 18 (`+0xB30 + group × 4`).
const GATHERING_GROUPS: usize = 19;
/// The bonus array's entry against every monster (`+0x2AAE`, `+0x2BAD`).
pub(super) const ALL_MONSTERS: u8 = 252;
/// The bonus array's entry against a special monster (`+0x2AAF`, `+0x2BAE`).
pub(super) const SPECIAL_MONSTERS: u8 = 253;
/// The classes of the bonus arrays: warrior, rogue, mage, priest (`ClassCategory` 1 … 4).
const CLASSES: [u8; 4] = [1, 2, 3, 4];

/// `BONUS_MAXLIMIT` ids of `0x145779770`.
mod limit {
    pub const COIN: i32 = 38;
    pub const EXPERIENCE: i32 = 39;
    pub const ATTACK_CLASS: i32 = 42;
    pub const ATTACK_ALL_MONSTERS: i32 = 43;
    pub const ATTACK_SPECIAL_MONSTERS: i32 = 44;
    pub const DEFENCE_CLASS: i32 = 46;
    pub const DEFENCE_ALL_MONSTERS: i32 = 47;
    pub const DEFENCE_SPECIAL_MONSTERS: i32 = 48;
    pub const HEALTH_DRAIN: i32 = 49;
    pub const MANA_DRAIN: i32 = 51;
    pub const MANA_DAMAGE: i32 = 52;
    pub const BATTLE_POINTS: i32 = 53;
    pub const MAX_WEIGHT: i32 = 54;
}

/// The bonus kinds of the per-slot arrays (`+0x2DE8 + slot × 0x12`), the item's elemental columns in
/// order: 5 HP drain, 6 mana damage, 7 mana drain.
pub(super) const KIND_HEALTH_DRAIN: usize = 5;
pub(super) const KIND_MANA_DAMAGE: usize = 6;
pub(super) const KIND_MANA_DRAIN: usize = 7;

/// A drain chance before any set row writes it: certain (`0x1457BF640` stores 10000).
const DRAIN_CERTAIN: i32 = 10_000;

/// The equipment slots whose bonuses `GetMagicDamage` reads, in its order (`fsd` §4.3).
pub const MAGIC_SLOTS: [u16; 4] = [6, 8, 34, 21];

/// The elemental and drain amounts of one worn slot and their chances (`+0x2DE8 + slot × 0x12`,
/// `EquipmentSlotDataExArray[slot]`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SlotBonus {
    /// By bonus kind 1 … 8 (index 0 holds nothing).
    pub amounts: [i16; 9],
    /// The drain chances: the slot's own set row writes them.
    pub drains: DrainChances,
}

impl Default for SlotBonus {
    fn default() -> Self {
        Self {
            amounts: [0; 9],
            drains: DrainChances {
                hp_leech: DRAIN_CERTAIN,
                mp_leech: DRAIN_CERTAIN,
                mp_burn: DRAIN_CERTAIN,
            },
        }
    }
}

/// The totals only runes write (`+0xB80` … `+0xB9C`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct RuneBonuses {
    /// `GATHERINGXP` (35).
    pub gathering_experience: i32,
    /// `GATHERINGSPEED` (36).
    pub gathering_speed: i32,
    /// `CRAFTINGXP` (37).
    pub crafting_experience: i32,
    /// `CRAFTINGSPEED` (38).
    pub crafting_speed: i32,
    /// `BOOSTCRITICALDAMAGE` (39): the chance of the rune critical.
    pub critical_damage: i32,
    /// `BOOSTTRUEDAMAGE` (40).
    pub true_damage: i32,
    /// `BOOSTDROPRATE` (41).
    pub drop_rate: i32,
    /// `BOOSTEVERYDAMAGE` (42): added after every multiplier of a hit.
    pub every_damage: i32,
}

/// The totals only set rows write (`+0x13A4` … `+0x1454`), under their reflected names.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetBonuses {
    /// `m_IncreaseDropRateItem`.
    pub drop_rate: i32,
    /// `m_IncreaseSpeedDBRateItem`.
    pub increase_speed_debuff_rate: i32,
    /// `m_DecreaseSpeedDBRateItem`.
    pub decrease_speed_debuff_rate: i32,
    /// `m_IncreaseHPPotionRecoverySuccessRate`.
    pub health_potion_success_rate: i32,
    /// `m_IncreaseHPPotionRecovery`.
    pub health_potion_recovery: i32,
    /// `m_IncreaseMPPotionRecoverySuccessRate`.
    pub mana_potion_success_rate: i32,
    /// `m_IncreaseMPPotionRecovery`.
    pub mana_potion_recovery: i32,
    /// `m_IncreaseDamageSuccessRate`.
    pub damage_success_rate: i32,
    /// `m_IncreaseDamageRate`.
    pub damage_rate: i32,
    /// `m_IncreaseMountSpeed`.
    pub mount_speed: i32,
    /// `m_IncreaseHPRegenSuccessRate`.
    pub health_regeneration_success_rate: i32,
    /// `m_IncreaseHPRegen`.
    pub health_regeneration: i32,
    /// `m_IncreaseMPRegenSuccessRate`.
    pub mana_regeneration_success_rate: i32,
    /// `m_IncreaseMPRegen`.
    pub mana_regeneration: i32,
    /// `m_IncreaseUpgradeRate`.
    pub upgrade_rate: i32,
    /// `m_IncreaseRewindableUpgradeRate`.
    pub rewindable_upgrade_rate: i32,
    /// `m_IncreaseDungeonMonsterDamageRate`.
    pub dungeon_monster_damage_rate: i32,
    /// `m_IncreaseXPPartyMemberRate`.
    pub party_member_experience_rate: i32,
    /// `m_GatheringDoubleDropRate`.
    pub gathering_double_drop_rate: i32,
    /// `m_GatheringDoubleXPRate`.
    pub gathering_double_experience_rate: i32,
    /// `m_CraftingDoubleXPRate`.
    pub crafting_double_experience_rate: i32,
    /// The gathering bonus by `GatheringBonusGroup` 1 … 18 (index 0 holds nothing).
    pub gathering_bonus: [i32; GATHERING_GROUPS],
    /// The bonus to every gathering type (`GatheringBonusGroup` 100).
    pub all_gathering_bonus: i32,
    /// `m_IncreaseHPRegenValue`: the HP the 20 % trigger restores; the first row that has one wins.
    pub health_regeneration_value: i32,
    /// `m_IncreaseMPRegenValue`; the first row that has one wins.
    pub mana_regeneration_value: i32,
    /// `m_iHpRegenSetItem20Skill`: the skill used under 20 % HP; the first row that has one wins.
    pub skill_under_20: i32,
    /// `m_iHpRegenSetItem10Skill`: the skill used under 10 % HP; the first row that has one wins.
    pub skill_under_10: i32,
    /// `m_UseAutomaticAntiDefSkill`; the first row that has one wins.
    pub automatic_anti_defence_skill: i32,
    /// `m_TriggerSetItemExtras`: the rows' `TriggerExtrasID` in order, 0 = free.
    pub trigger_extras: [i32; SET_LIST_LEN],
    /// `m_ReduceDebuffDurationSetItem`: the rows' `ReduceDebuffDurationPct` in order, 0 = free.
    pub reduce_debuff_duration: [i32; SET_LIST_LEN],
    /// The procs of the worn sets on damage received and dealt (Phase 7 Task 38; RE
    /// `re-p7-t38-set-proc-resolved.md`): the rows' `ReceiveDamageSkill*` and `CauseDamageSkill*` with their
    /// rates, in order; an empty entry is free.
    pub damage_procs: [DamageProc; DAMAGE_PROCS],
}

/// How many damage procs of the worn sets are kept: four columns of each of the [`SET_LIST_LEN`] rows.
pub const DAMAGE_PROCS: usize = 4 * SET_LIST_LEN;

/// When a set's proc fires (the column that holds its skill).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ProcOn {
    /// An empty entry.
    #[default]
    Never,
    /// The wearer takes damage from a player (`ReceiveDamageSkillPlayer`).
    HitByPlayer,
    /// The wearer takes damage from a monster (`ReceiveDamageSkillMonster`).
    HitByMonster,
    /// The wearer deals damage to a player (`CauseDamageSkillPlayer`).
    HittingPlayer,
    /// The wearer deals damage to a monster (`CauseDamageSkillMonster`).
    HittingMonster,
}

/// One proc of a worn set.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DamageProc {
    /// When it fires.
    pub on: ProcOn,
    /// The skill it casts (a `content.magic` number; a value below 1,000,000 names a pool of
    /// `DT_TriggerSkillPoolWithItem`, which is not served).
    pub skill: i32,
    /// Its chance per hit, of 10,000 (`*SuccessRate*`; the unit is the RE's reading, guessed).
    pub rate: i32,
}

/// What the runes and sets of the worn items give besides the sums the item columns share
/// (attack, defence, HP, MP, stats, resistances and weapon kinds).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct GearBonuses {
    /// `m_TotalGearScore`.
    pub gear_score: i32,
    /// `m_bItemExpGainAmount`: the percent of a kill's experience added to it.
    pub experience_gain: u8,
    /// `m_bItemNoahGainAmount`: the percent of a picked up gold entry added to it (`0x1457CAC60`).
    pub coin_gain: u8,
    /// `m_bItemNPBonus`: battle points added to a rewarded kill of a player.
    pub battle_points: u8,
    /// `m_sMaxWeightBonus`.
    pub max_weight: i32,
    /// The attack bonus percent by target type (`+0x29B2 + t`).
    pub attack_by_type: TypeBonus,
    /// The defence bonus percent by attacker type (`+0x2AB1 + t`).
    pub defence_by_type: TypeBonus,
    /// The elemental and drain totals by kind (`+0x30CA + k × 2`).
    pub totals: [i16; 9],
    /// The HP leech, MP burn and MP leech of whole sets (`+0x30C2`, `+0x30C4`, `+0x30C6`).
    pub set_drains: [i16; 3],
    /// The slots of [`MAGIC_SLOTS`].
    pub slots: [SlotBonus; 4],
    /// The rune totals.
    pub rune: RuneBonuses,
    /// The set totals.
    pub set: SetBonuses,
}

impl GearBonuses {
    /// The bonuses of the equipment slot `slot`, when a damage body reads it.
    pub(super) fn slot_mut(&mut self, slot: u16) -> Option<&mut SlotBonus> {
        let index = MAGIC_SLOTS.iter().position(|s| *s == slot)?;
        self.slots.get_mut(index)
    }

    /// `m_TotalPhysicalAttackFor<Target>` of s2c 0x13/0x02.
    pub fn attack_against(&self) -> TargetBonus {
        target_bonus(&self.attack_by_type)
    }

    /// `m_TotalPhysicalDefenseFor<Target>` of s2c 0x13/0x02.
    pub fn defence_against(&self) -> TargetBonus {
        target_bonus(&self.defence_by_type)
    }

    /// Bounds every total that has a limit (`0x145779770`).
    pub(super) fn limit(&mut self, limits: &BonusLimitTable) {
        let byte = |value: u8, id| low_u8(bound(i32::from(value), limits, id));
        let short = |value: i16, id| low_i16(bound(i32::from(value), limits, id));
        self.experience_gain = byte(self.experience_gain, limit::EXPERIENCE);
        self.coin_gain = byte(self.coin_gain, limit::COIN);
        self.battle_points = byte(self.battle_points, limit::BATTLE_POINTS);
        self.max_weight = bound(self.max_weight, limits, limit::MAX_WEIGHT);
        for class in CLASSES {
            for (array, id) in [
                (&mut self.attack_by_type, limit::ATTACK_CLASS),
                (&mut self.defence_by_type, limit::DEFENCE_CLASS),
            ] {
                array.set(class, byte(array.get(class), id));
            }
        }
        for (array, t, id) in [
            (
                &mut self.attack_by_type,
                ALL_MONSTERS,
                limit::ATTACK_ALL_MONSTERS,
            ),
            (
                &mut self.defence_by_type,
                ALL_MONSTERS,
                limit::DEFENCE_ALL_MONSTERS,
            ),
        ] {
            array.set(t, byte(array.get(t), id));
        }
        for (array, t, id) in [
            (
                &mut self.attack_by_type,
                SPECIAL_MONSTERS,
                limit::ATTACK_SPECIAL_MONSTERS,
            ),
            (
                &mut self.defence_by_type,
                SPECIAL_MONSTERS,
                limit::DEFENCE_SPECIAL_MONSTERS,
            ),
        ] {
            array.set(t, byte(array.get(t), id));
        }
        // The drains of the totals and of slot 6 alone; the other slots' and the sets' own drains
        // have no limit in the body.
        let [right, ..] = &mut self.slots;
        for amounts in [&mut self.totals, &mut right.amounts] {
            for (kind, id) in [
                (KIND_HEALTH_DRAIN, limit::HEALTH_DRAIN),
                (KIND_MANA_DAMAGE, limit::MANA_DAMAGE),
                (KIND_MANA_DRAIN, limit::MANA_DRAIN),
            ] {
                if let Some(amount) = amounts.get_mut(kind) {
                    *amount = short(*amount, id);
                }
            }
        }
    }
}

/// The record's six values of a bonus array: the classes' entries (captured: 4 against warriors for
/// `Earthshaker (+7)`), and those against every monster and a special monster as "monster" and "boss"
/// (by name; register row).
fn target_bonus(array: &TypeBonus) -> TargetBonus {
    TargetBonus {
        warrior: array.get(1),
        rogue: array.get(2),
        mage: array.get(3),
        priest: array.get(4),
        monster: array.get(ALL_MONSTERS),
        boss: array.get(SPECIAL_MONSTERS),
    }
}
