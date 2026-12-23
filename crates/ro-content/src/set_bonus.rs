//! Set bonuses (`content.item_set`, `content.item_set_extra`; Rise `SET_ITEM`, `SET_ITEMEXTRA`) and the
//! two keys the client's item sums build (`0x1457BF640`, Phase 4 Task 12; `docs/phase-4/re-sets-runes.md`).
//!
//! Both tables hold rows of one shape ([`SetBonus`]) under one number. The client looks a row up three
//! ways, always by the exact number (there is no "at least n pieces" test):
//!
//! - **by an item id**: the bonus of that single worn item, in both tables;
//! - **by a set's number and its worn pieces** ([`set_index`]): `set_number × 10000` plus the
//!   [`piece_weight`] of every worn piece of the set. Each combination that gives a bonus is a row of its
//!   own with the whole bonus of the combination; a combination without a row gives nothing;
//! - **by an upgrade level, an extra set number and its worn pieces** ([`extra_set_index`]), the level of
//!   the first worn piece in slot order deciding for the whole set.

use std::collections::BTreeMap;

/// `set_number × 10000` is the base of a set's number (`0x1457BF640`).
const SET_NUMBER_FACTOR: i32 = 10_000;

/// The item qualities (`EItemClassQuality`) whose names carry a level with a minor part, "(+9.3)"
/// (`0x14574C970`: 5 and the bits 35, 38 and 41 of its mask).
const MINOR_LEVEL_QUALITIES: [i32; 4] = [5, 35, 38, 41];

/// One row of `content.item_set` or `content.item_set_extra` without its key, its name and
/// `set_real_id` (which no client body of the recalc reads). The columns are the client's `SET_ITEMS`
/// in its order; [`Default`] is a row that gives nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct SetBonus {
    /// Maximum HP bonus (Rise `HPBonus`).
    pub health_bonus: i32,
    /// Maximum MP bonus (Rise `MPBonus`).
    pub mana_bonus: i32,
    /// Strength bonus (Rise `StrengthBonus`).
    pub strength_bonus: i32,
    /// Stamina bonus (Rise `StaminaBonus`).
    pub stamina_bonus: i32,
    /// Dexterity bonus (Rise `DexterityBonus`).
    pub dexterity_bonus: i32,
    /// Intelligence bonus (Rise `IntelBonus`).
    pub intelligence_bonus: i32,
    /// Charisma bonus (Rise `CharismaBonus`).
    pub charisma_bonus: i32,
    /// Fire resistance bonus (Rise `FlameResistance`).
    pub flame_resistance: i32,
    /// Ice resistance bonus (Rise `GlacierResistance`).
    pub glacier_resistance: i32,
    /// Lightning resistance bonus (Rise `LightningResistance`).
    pub lightning_resistance: i32,
    /// Poison resistance bonus (Rise `PoisonResistance`).
    pub poison_resistance: i32,
    /// Magic resistance bonus (Rise `MagicResistance`).
    pub magic_resistance: i32,
    /// Curse resistance bonus (Rise `CurseResistance`).
    pub curse_resistance: i32,
    /// Experience bonus (Rise `XPBonusPercent`).
    pub experience_bonus_percent: i32,
    /// Coin bonus (Rise `CoinBonusPercent`).
    pub coin_bonus_percent: i32,
    /// Attack power bonus (Rise `APBonusPercent`).
    pub attack_bonus_percent: i32,
    /// The class the percent of the next column applies to (1 … 4 = `ClassCategory`, read by `0x14577A550`) (Rise `APBonusClassType`).
    pub attack_bonus_class_type: i32,
    /// Attack power bonus against the class in `ap_bonus_class_type` (Rise `APBonusClassPercent`).
    pub attack_bonus_class_percent: i32,
    /// Physical defense bonus (Rise `ACBonus`).
    pub defense_bonus: i32,
    /// The class the percent of the next column applies to (1 … 4 = `ClassCategory`, read by `0x14577A550`) (Rise `ACBonusClassType`).
    pub defense_bonus_class_type: i32,
    /// Defense bonus against the class in `ac_bonus_class_type` (Rise `ACBonusClassPercent`).
    pub defense_bonus_class_percent: i32,
    /// Maximum weight bonus (Rise `MaxWeightBonus`).
    pub maximum_weight_bonus: i32,
    /// Battle (national) point bonus, `m_bItemNPBonus` (Rise `NPBonus`).
    pub national_point_bonus: i32,
    /// Monster family of attack bonus 1 (Rise `FamilyAp1`).
    pub attack_bonus_family_1: i32,
    /// Attack bonus against the family in `attack_bonus_family_1` (Rise `FamilyApBonus1`).
    pub attack_bonus_against_family_1: i32,
    /// Monster family of attack bonus 2 (Rise `FamilyAp2`).
    pub attack_bonus_family_2: i32,
    /// Attack bonus against the family in `attack_bonus_family_2` (Rise `FamilyApBonus2`).
    pub attack_bonus_against_family_2: i32,
    /// Monster family of attack bonus 3 (Rise `FamilyAp3`).
    pub attack_bonus_family_3: i32,
    /// Attack bonus against the family in `attack_bonus_family_3` (Rise `FamilyApBonus3`).
    pub attack_bonus_against_family_3: i32,
    /// Monster family of attack bonus 4 (Rise `FamilyAp4`).
    pub attack_bonus_family_4: i32,
    /// Attack bonus against the family in `attack_bonus_family_4` (Rise `FamilyApBonus4`).
    pub attack_bonus_against_family_4: i32,
    /// Monster family of defense bonus 1 (Rise `FamilyAc1`).
    pub defense_bonus_family_1: i32,
    /// Defense bonus against the family in `defense_bonus_family_1` (Rise `FamilyAcBonus1`).
    pub defense_bonus_against_family_1: i32,
    /// Monster family of defense bonus 2 (Rise `FamilyAc2`).
    pub defense_bonus_family_2: i32,
    /// Defense bonus against the family in `defense_bonus_family_2` (Rise `FamilyAcBonus2`).
    pub defense_bonus_against_family_2: i32,
    /// Monster family of defense bonus 3 (Rise `FamilyAc3`).
    pub defense_bonus_family_3: i32,
    /// Defense bonus against the family in `defense_bonus_family_3` (Rise `FamilyAcBonus3`).
    pub defense_bonus_against_family_3: i32,
    /// Monster family of defense bonus 4 (Rise `FamilyAc4`).
    pub defense_bonus_family_4: i32,
    /// Defense bonus against the family in `defense_bonus_family_4` (Rise `FamilyAcBonus4`).
    pub defense_bonus_against_family_4: i32,
    /// Attack bonus against all monster families (Rise `FamilyAllApBonus`).
    pub all_family_attack_bonus: i32,
    /// Defense bonus against all monster families (Rise `FamilyAllACBonus`).
    pub all_family_defense_bonus: i32,
    /// Attack bonus against bosses (Rise `FamilyBossApBonus`).
    pub boss_attack_bonus: i32,
    /// Defense bonus against bosses (Rise `FamilyBossACBonus`).
    pub boss_defense_bonus: i32,
    /// Attack bonus against warriors (Rise `WarriorApBonus`).
    pub warrior_attack_bonus: i32,
    /// Defense bonus against warriors (Rise `WarriorACBonus`).
    pub warrior_defense_bonus: i32,
    /// Attack bonus against rogues (Rise `RougueApBonus`).
    pub rogue_attack_bonus: i32,
    /// Defense bonus against rogues (Rise `RougueACBonus`).
    pub rogue_defense_bonus: i32,
    /// Attack bonus against mages (Rise `MageApBonus`).
    pub mage_attack_bonus: i32,
    /// Defense bonus against mages (Rise `MageACBonus`).
    pub mage_defense_bonus: i32,
    /// Attack bonus against priests (Rise `PrestApBonus`).
    pub priest_attack_bonus: i32,
    /// Defense bonus against priests (Rise `PrestACBonus`).
    pub priest_defense_bonus: i32,
    /// HP drain bonus (Rise `HPDrainBonus`).
    pub health_drain_bonus: i32,
    /// MP drain bonus (Rise `MPDrainBonus`).
    pub mana_drain_bonus: i32,
    /// MP damage bonus (Rise `MPDamageBonus`).
    pub mana_damage_bonus: i32,
    /// Drop rate increase (Rise `IncDropRate`).
    pub increase_drop_rate: i32,
    /// Increase of own speed debuffs (Rise `IncSpeedDebuffRate`).
    pub increase_speed_debuff_rate: i32,
    /// Decrease of received speed debuffs (Rise `DecSpeedDebuffRate`).
    pub decrease_speed_debuff_rate: i32,
    /// HP regeneration amount (Rise `IncHPRegenValue`).
    pub increase_health_regeneration_value: i32,
    /// Chance of `inc_hp_potion_recovery` (Rise `IncHPPotionRecoverySuccessRate`).
    pub increase_health_potion_recovery_success_rate: i32,
    /// Extra HP from potions (Rise `IncHPPotionRecovery`).
    pub increase_health_potion_recovery: i32,
    /// MP regeneration amount (Rise `IncMPRegenValue`).
    pub increase_mana_regeneration_value: i32,
    /// Chance of `inc_mp_potion_recovery` (Rise `IncMPPotionRecoverySuccessRate`).
    pub increase_mana_potion_recovery_success_rate: i32,
    /// Extra MP from potions (Rise `IncMPPotionRecovery`).
    pub increase_mana_potion_recovery: i32,
    /// Chance of `inc_damage_rate` (Rise `IncDamageSuccessRate`).
    pub increase_damage_success_rate: i32,
    /// Damage increase (Rise `IncDamageRate`).
    pub increase_damage_rate: i32,
    /// Mount speed increase (Rise `IncMountSpeed`).
    pub increase_mount_speed: i32,
    /// Chance of HP regeneration (Rise `IncHPRegenSuccessRate`).
    pub increase_health_regeneration_success_rate: i32,
    /// HP regeneration rate (Rise `IncHPRegenRate`).
    pub increase_health_regeneration_rate: i32,
    /// Chance of MP regeneration (Rise `IncMPRegenSuccessRate`).
    pub increase_mana_regeneration_success_rate: i32,
    /// MP regeneration rate (Rise `IncMPRegenRate`).
    pub increase_mana_regeneration_rate: i32,
    /// Upgrade success increase (Rise `IncUpgradeRate`).
    pub increase_upgrade_rate: i32,
    /// Rewindable upgrade success increase (Rise `IncRewindableUpgradeRate`).
    pub increase_rewindable_upgrade_rate: i32,
    /// Damage increase against dungeon monsters (Rise `IncDungeonMonsterDamageRate`).
    pub increase_dungeon_monster_damage_rate: i32,
    /// Experience increase for party members (Rise `IncreaseXPPartyMemberRate`).
    pub increase_party_member_experience_rate: i32,
    /// An id of `m_TriggerSetItemExtras` (what it names is open, item_set.md question 3) (Rise `TriggerExtrasID`).
    pub trigger_extras_id: i32,
    /// Magic used when health falls to 10 % (Rise `UseSkillHP10`).
    pub use_skill_at_health_10: i32,
    /// Magic used when health falls to 20 % (Rise `UseSkillHP20`).
    pub use_skill_at_health_20: i32,
    /// Effect when damage is received from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000 (Rise `ReceiveDamageSkillMonster`).
    pub receive_damage_skill_monster: i32,
    /// Chance of `receive_damage_skill_monster` (Rise `ReceiveDamageSuccessRateMonster`).
    pub receive_damage_success_rate_monster: i32,
    /// Effect when damage is received from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000 (Rise `ReceiveDamageSkillPlayer`).
    pub receive_damage_skill_player: i32,
    /// Chance of `receive_damage_skill_player` (Rise `ReceiveDamageSuccessRatePlayer`).
    pub receive_damage_success_rate_player: i32,
    /// Effect when damage is caused from or to a monster: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000 (Rise `CauseDamageSkillMonster`).
    pub cause_damage_skill_monster: i32,
    /// Chance of `cause_damage_skill_monster` (Rise `CauseDamageSuccessRateMonster`).
    pub cause_damage_success_rate_monster: i32,
    /// Effect when damage is caused from or to a player: magic_id (content.magic), or a TriggerID 1..13 of DT_TriggerSkillPoolWithItem for values below 1000000 (Rise `CauseDamageSkillPlayer`).
    pub cause_damage_skill_player: i32,
    /// Chance of `cause_damage_skill_player` (Rise `CauseDamageSuccessRatePlayer`).
    pub cause_damage_success_rate_player: i32,
    /// Magic used automatically (Rise `UseAutomaticAntiDefSkill`).
    pub use_automatic_anti_defense_skill: i32,
    /// Debuff duration reduction (Rise `ReduceDebuffDurationPct`).
    pub reduce_debuff_duration_percent: i32,
    /// Chance of HP drain (Rise `HPLeechSuccessRate`).
    pub health_leech_success_rate: i32,
    /// Chance of MP drain (Rise `MPLeechSuccessRate`).
    pub mana_leech_success_rate: i32,
    /// Chance of MP damage (Rise `MPBurnSuccessRate`).
    pub mana_burn_success_rate: i32,
    /// Gathering type the bonus applies to (GATHERING_BONUS.gathering_type 1..18) (Rise `GatheringBonusGroup`).
    pub gathering_bonus_group: i32,
    /// Gathering bonus (Rise `GatheringBonusRate`).
    pub gathering_bonus_rate: i32,
    /// Chance of double gathering drop (Rise `GatheringDoubleDropRate`).
    pub gathering_double_drop_rate: i32,
    /// Chance of double gathering experience (Rise `GatheringDoubleXPRate`).
    pub gathering_double_experience_rate: i32,
    /// Chance of double crafting experience (Rise `CraftingDoubleXPRate`).
    pub crafting_double_experience_rate: i32,
}

/// What one worn piece adds to its set's number, by the item's `slot` code (`ITEMTABLE.slot`, the switch
/// of `0x1457BF640`); 0 for a code the switch does not name.
pub fn piece_weight(slot_code: i32) -> i32 {
    match slot_code {
        0 => 0x8_0000,
        1 | 2 => 0x10_0000,
        3 | 4 => 0x20_0000,
        5 => 0x10,
        6 => 0x200,
        7 => 0x2,
        8 => 0x800,
        9 => 0x1000,
        10 => 0x2000,
        11 => 0x2_0000,
        12 => 0x8000,
        14 => 0x4_0000,
        _ => 0,
    }
}

/// The number of set `set_number` with no piece; the caller adds each worn piece's [`piece_weight`].
pub fn set_index(set_number: u8) -> i32 {
    i32::from(set_number) * SET_NUMBER_FACTOR
}

/// The number of the extra set `set_extra_number` at the upgrade level `level` (major, minor) with no
/// piece: `((major << 4 | minor) << 8 | number) << 12`, as the client computes it in 32 bits.
pub fn extra_set_index((major, minor): (i32, i32), set_extra_number: u8) -> i32 {
    (((major << 4) | minor) << 8 | i32::from(set_extra_number)) << 12
}

/// The upgrade level the client reads out of an item's name (`0x14574C970`): the text between the first
/// `+` and the next `)`. A quality with minor levels splits it at the `.`; without one it reads 0.0
/// ("(+10)" of such an item too: the body's own result). Every other quality reads the whole number.
pub fn upgrade_level(name: &str, quality: i32) -> (i32, i32) {
    let Some((level, _)) = name
        .split_once('+')
        .and_then(|(_, rest)| rest.split_once(')'))
    else {
        return (0, 0);
    };
    if MINOR_LEVEL_QUALITIES.contains(&quality) {
        level.split_once('.').map_or((0, 0), |(major, minor)| {
            (leading_number(major), leading_number(minor))
        })
    } else {
        (leading_number(level), 0)
    }
}

/// `_wtoi`: the leading decimal digits of `text`, 0 without one (or outside `i32`; no name has a sign).
fn leading_number(text: &str) -> i32 {
    let text = text.trim_start();
    let end = text
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(text.len());
    text.get(..end)
        .and_then(|digits| digits.parse().ok())
        .unwrap_or(0)
}

/// The rows of both set tables by their number.
#[derive(Debug, Clone, Default)]
pub struct SetBonusTable {
    sets: BTreeMap<i32, SetBonus>,
    extras: BTreeMap<i32, SetBonus>,
}

impl SetBonusTable {
    /// The table of the `(item_set_id, row)` and `(item_set_extra_id, row)` pairs.
    pub fn new(
        sets: impl IntoIterator<Item = (i32, SetBonus)>,
        extras: impl IntoIterator<Item = (i32, SetBonus)>,
    ) -> Self {
        Self {
            sets: sets.into_iter().collect(),
            extras: extras.into_iter().collect(),
        }
    }

    /// The `content.item_set` row of `index` (an item id or a [`set_index`] with its pieces).
    pub fn set(&self, index: i32) -> Option<&SetBonus> {
        self.sets.get(&index)
    }

    /// The `content.item_set_extra` row of `index` (an item id or an [`extra_set_index`] with its pieces).
    pub fn extra(&self, index: i32) -> Option<&SetBonus> {
        self.extras.get(&index)
    }

    /// Rows of `content.item_set` and of `content.item_set_extra`.
    pub fn counts(&self) -> (usize, usize) {
        (self.sets.len(), self.extras.len())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_set_numbers_are_the_tables_sample_rows() {
        // item_set.md: two Storms earrings (set 100) are row 1016384.
        assert_eq!(set_index(100) + 2 * piece_weight(10), 1_016_384);
        // item_set_extra.md: +8.0, set 180, helmet and pauldron are row 134955026.
        let index = extra_set_index((8, 0), 180) + piece_weight(7) + piece_weight(5);
        assert_eq!(index, 134_955_026);
        // Its highest row: +10.0, set 191.
        assert_eq!(extra_set_index((10, 0), 191), 168_554_496);
    }

    #[test]
    fn every_piece_weight_is_the_switchs() {
        let weights: Vec<i32> = (0..=15).map(piece_weight).collect();
        assert_eq!(
            weights,
            [
                524_288, 1_048_576, 1_048_576, 2_097_152, 2_097_152, 16, 512, 2, 2048, 4096, 8192,
                131_072, 32_768, 0, 262_144, 0
            ]
        );
    }

    #[test]
    fn the_level_is_read_from_the_name_by_quality() {
        assert_eq!(
            upgrade_level("Enhanced Mage Radiant Tasset (+10)", 33),
            (10, 0)
        );
        assert_eq!(
            upgrade_level("Enhanced Priest Radiant Boots (+9.10)", 35),
            (9, 10)
        );
        // The body finds no '.' and leaves 0.0.
        assert_eq!(
            upgrade_level("Enhanced Priest Radiant Boots (+10)", 35),
            (0, 0)
        );
        // A quality without minor levels stops at the '.'.
        assert_eq!(upgrade_level("Warrior Imperial Helmet (+9.1)", 3), (9, 0));
        assert_eq!(upgrade_level("Golden Earring", 1), (0, 0));
        assert_eq!(upgrade_level("Odd (+)", 5), (0, 0));
    }
}
