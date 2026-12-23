//! The compiled tunables and our constants the combat core reads (plan Phase 3 Task 24; D-7, K141
//! porting rule 6, K151): each is a `content.mechanic_setting` key ([`ro_content::MechanicKey`])
//! seeded by migration `content/0029`, never a literal. The compiled tunables carry the value of
//! the analysed client image, status `guessed`, source their address (`fad` §0.4, `fsd` §11).

use std::time::Duration;

use ro_content::{CountKey, FactorKey, MechanicSettings, MsKey, PercentKey};

/// The value of `0x14BEEB936` that switches the special damage mode on (`fad` §2.1).
const SPECIAL_MODE_ACTIVE_KIND: i64 = 7;

/// The tunables of the combat bodies, read once from the content's mechanic settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CombatSettings {
    /// `0x14BEEB520`: the damage of a game master's basic attack (32500).
    pub gm_basic_attack_damage: i32,
    /// `0x14BEEB528`: the formula generation of `GetMagicDamage` (1).
    pub magic_damage_formula: i32,
    /// `0x14BEEB52C`: the rogue variant of a type-1 skill of `Type` 2 (2).
    pub rogue_type2_variant: i32,
    /// `0x14BEEB5A4`: the spread factor (0.2).
    pub spread_factor: f32,
    /// `0x14BEEB5A8`: the reduced spread factor (0.15).
    pub reduced_spread_factor: f32,
    /// `0x14BEEB5AC`: the lower bound of the arrow critical multiplier (0.2).
    pub arrow_critical_min: f32,
    /// `0x14BEEB5B0`: the upper bound of the arrow critical multiplier (0.3).
    pub arrow_critical_max: f32,
    /// `0x14BEEB697`: the dungeon monster bonus is on.
    pub dungeon_bonus_on: bool,
    /// `0x14BEEB699`: the chance damage bonus roll is on.
    pub chance_bonus_on: bool,
    /// `0x14BEEB6C9`: the weapon-kind mitigation applies against a target that is not a player.
    pub monster_mitigation_on: bool,
    /// `0x14BEEB7C8`: the rune critical's cooldown (30 s); zero = none.
    pub rune_critical_cooldown: Duration,
    /// `0x14BEEB7CC`: the item-skill triggers' cooldown (45 s).
    pub item_trigger_cooldown: Duration,
    /// `0x14BEEB7D5`: the arrow count is passed to the item-skill triggers.
    pub item_trigger_spell_count_on: bool,
    /// `0x14BEEB7F4`: the rune critical's bonus percent (25).
    pub rune_critical_percent: i32,
    /// `0x14BEEB7FF`: the extra damage against a priest is on.
    pub priest_bonus_on: bool,
    /// `0x14BEEB800`: the base INT above which a priest takes it (150).
    pub priest_int_threshold: i32,
    /// `0x14BEEB804`: its percent (10).
    pub priest_bonus_percent: i32,
    /// `0x14BEEB808`: the fixed damage of the special damage mode (10).
    pub special_mode_damage: i32,
    /// `0x14BEEB818`: the cap of the one-shot mana burn (2000).
    pub mana_burn_cap: i32,
    /// `0x14BEEB934` non-zero or `0x14BEEB936` = 7: the special damage mode is active.
    pub special_mode_active: bool,
    /// `0x14C48DEF4`: the chance of a player's critical arrow (0).
    pub arrow_critical_chance: i32,
    /// `0x14C48DF24`: the type-1 spread is off.
    pub type1_spread_off: bool,
    /// `0x14C48DF25`: the type-2 spread is off.
    pub type2_spread_off: bool,
    /// `0x14C48DFD2`: the attacker's trigger hook is off.
    pub attack_trigger_off: bool,
    /// `0x14C48DFD3`: the defender's trigger hook is off.
    pub defend_trigger_off: bool,
    /// `0x14C48DFE8`: a player's chance reduction and class passives are off.
    pub passive_reductions_off: bool,
    /// `0x14BEEB660` (`LevelCap`, K139): the upper bound of the passive counters.
    pub level_cap: i64,
    /// Ours: how much sooner than the swing interval a request may come.
    pub swing_tolerance: Duration,
    /// HDKO F7, `guessed (HDKO)`: a monster's hit on a player.
    pub monster_hit: MonsterHitGuess,
}

/// The constants of HDKO's F7 (`hdko/game/math/CombatMath.cpp:85-138`), the registered fallback of a
/// monster's hit on a player (`fad` §7: `GetDamageNpcToPlayer` is a client stub).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MonsterHitGuess {
    /// `hitB = damage × this / (defence + defence_offset)` (200).
    pub attack_factor: i32,
    /// The offset of the divisor (240).
    pub defence_offset: i32,
    /// The share of `hitB` every landed hit deals (0.85).
    pub base_factor: f64,
    /// The share of the roll `0 ..= hitB` added (0.3).
    pub spread_factor: f64,
    /// The percent a great success deals (150).
    pub great_percent: i32,
    /// The least damage of a landed hit (1).
    pub minimum_damage: i32,
}

impl CombatSettings {
    /// The settings of `mechanics`.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        let count = |key| mechanics.count(key);
        let int = |key| i32::try_from(mechanics.count(key)).unwrap_or(i32::MAX);
        let on = |key| mechanics.count(key) != 0;
        // The range check of the load keeps every factor inside 0 ..= 10, exact enough for f32.
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the stored decimal is the client's f32 constant; the narrowing restores it"
        )]
        let factor = |key| mechanics.factor(key) as f32;
        let percent = |key| i32::try_from(mechanics.percent(key)).unwrap_or(i32::MAX);
        let ms = |key| Duration::from_millis(u64::from(mechanics.ms(key)));
        Self {
            gm_basic_attack_damage: int(CountKey::GmBasicAttackDamage),
            magic_damage_formula: int(CountKey::MagicDamageFormula),
            rogue_type2_variant: int(CountKey::RogueType2SkillVariant),
            spread_factor: factor(FactorKey::DamageSpreadFactor),
            reduced_spread_factor: factor(FactorKey::ReducedSpreadFactor),
            arrow_critical_min: factor(FactorKey::ArrowCriticalMinFactor),
            arrow_critical_max: factor(FactorKey::ArrowCriticalMaxFactor),
            dungeon_bonus_on: on(CountKey::DungeonMonsterBonusOn),
            chance_bonus_on: on(CountKey::ChanceDamageBonusOn),
            monster_mitigation_on: on(CountKey::MonsterWeaponMitigationOn),
            rune_critical_cooldown: ms(MsKey::RuneCriticalCooldownMs),
            item_trigger_cooldown: ms(MsKey::ItemTriggerCooldownMs),
            item_trigger_spell_count_on: on(CountKey::ItemTriggerSpellCountOn),
            rune_critical_percent: percent(PercentKey::RuneCriticalBonusPercent),
            priest_bonus_on: on(CountKey::PriestTargetBonusOn),
            priest_int_threshold: int(CountKey::PriestTargetIntThreshold),
            priest_bonus_percent: percent(PercentKey::PriestTargetBonusPercent),
            special_mode_damage: int(CountKey::SpecialDamageModeDamage),
            mana_burn_cap: int(CountKey::ManaBurnCap),
            special_mode_active: count(CountKey::SpecialDamageMode) != 0
                || count(CountKey::SpecialDamageModeKind) == SPECIAL_MODE_ACTIVE_KIND,
            arrow_critical_chance: percent(PercentKey::ArrowCriticalChancePercent),
            type1_spread_off: on(CountKey::Type1SpreadOff),
            type2_spread_off: on(CountKey::Type2SpreadOff),
            attack_trigger_off: on(CountKey::AttackTriggerHookOff),
            defend_trigger_off: on(CountKey::DefendTriggerHookOff),
            passive_reductions_off: on(CountKey::PassiveReductionsOff),
            level_cap: count(CountKey::LevelCap),
            swing_tolerance: ms(MsKey::SwingIntervalToleranceMs),
            monster_hit: MonsterHitGuess {
                attack_factor: int(CountKey::MonsterHitAttackFactor),
                defence_offset: int(CountKey::MonsterHitDefenceOffset),
                base_factor: mechanics.factor(FactorKey::MonsterHitBaseFactor),
                spread_factor: mechanics.factor(FactorKey::MonsterHitSpreadFactor),
                great_percent: percent(PercentKey::MonsterHitGreatPercent),
                minimum_damage: int(CountKey::MonsterHitMinimumDamage),
            },
        }
    }
}
