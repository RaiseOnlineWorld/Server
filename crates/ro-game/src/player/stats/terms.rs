//! What the recalc reads: the worn items and every term of the body for which Phase 3 has no
//! source, each a named input at its neutral value (porting rule 7).

use ro_content::{
    AwakeRow, BonusLimitTable, ClassCoefficient, ItemDef, PlayerClass, Race, RuneScoreTable,
    SetBonusTable,
};
use ro_protocol::enums::PlayerResHpType;

use crate::combat::stats::ExternalBonuses;
use crate::item::ItemInstance;
use crate::player::Stats;

/// The neutral value of a percent term.
const NEUTRAL_PERCENT: i32 = 100;
/// The neutral value of a percent term stored as a byte (`m_bPctArmourAc`, the rate amounts).
const NEUTRAL_PERCENT_BYTE: u8 = 100;
/// The character's rank of the usable test before a rank system exists.
pub const NO_RANK: i32 = 0;
/// The character's title of the usable test before a title system exists.
pub const NO_TITLE: i32 = 0;

/// One worn item: its equipment slot, the instance (its `Duration` and flag) and its content row.
#[derive(Debug, Clone, Copy)]
pub struct WornItem<'a> {
    /// The equipment slot (`EquipmentType` value, 0..=39).
    pub slot: u16,
    /// The item.
    pub instance: &'a ItemInstance,
    /// Its `content.item` row.
    pub def: &'a ItemDef,
}

/// The clan's stat and defence bonuses (`ClanBonuses`, `fad` §0.3): none before the clans (Phase
/// 6).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ClanBonuses {
    /// `STRStatBonusValue`.
    pub strength: i32,
    /// `DEXStatBonusValue`.
    pub dexterity: i32,
    /// `PhysicalDefBonusValue`.
    pub physical_defence: i32,
    /// `PhysicalDefBonusPercent`.
    pub physical_defence_percent: i32,
    /// `ResistBonusValue`.
    pub resistance: i32,
}

/// The debuff block of the recalc (`OPEN(+0xAAE …)`, `fad` §1.5, §1.6): off until the type-4 buff
/// apply that writes it is read (Task 28).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct DebuffBlock {
    /// `OPEN(+0xAAE)` non-zero: the block is on.
    pub active: bool,
    /// `OPEN(+0xABA)`: the percent applied to the attack.
    pub attack_percent: u16,
    /// `OPEN(+0xAB6)`: a flat defence reduction.
    pub defence_flat: u16,
    /// `OPEN(+0xAB8)`: the percent applied to the defence when the flat reduction is 0.
    pub defence_percent: u16,
}

/// Every term the recalc reads for which Phase 3 has no source, each a named input at its neutral
/// value ([`RecalcTerms::neutral`]; porting rule 7). Task 28 fills one when the writer of its buff
/// is known.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RecalcTerms {
    /// `m_b{Str,Sta,Dex,Int,Cha}StatsSkillBonus`: 0.
    pub skill_bonus: Stats,
    /// The clan bonuses: 0.
    pub clan: ClanBonuses,
    /// The settings byte `0x14BEEB692` `ext(kind, value)` reads first (`ExternalTitleBonusesOn`).
    pub external_title_bonuses_on: bool,
    /// The character's rank of the usable test (`ReqRank ≤ rank`): [`NO_RANK`].
    pub rank: i32,
    /// The character's title of the usable test (`ReqTitle ≤ Title`): [`NO_TITLE`].
    pub title: i32,
    /// `m_BonusAttack`: 0.
    pub bonus_attack: i32,
    /// `m_BonusDefance`: 0.
    pub bonus_defence: i32,
    /// `m_BonusDefanceSecondary`: 0.
    pub bonus_defence_secondary: i32,
    /// `m_bAttackAmountSecondary`: an additive percent, 0.
    pub attack_amount_secondary: u8,
    /// `m_byAPBonusAmount` before the rune lines and set rows add to it: 0.
    pub ap_bonus_amount: u8,
    /// `m_bAddWeaponDamage`: 0.
    pub add_weapon_damage: u8,
    /// `m_sAddArmourAc`: 0.
    pub add_armour_ac: i32,
    /// `m_bPctArmourAc`: 100.
    pub pct_armour_ac: u8,
    /// `m_bWeaponsDisabled`: false.
    pub weapons_disabled: bool,
    /// `m_sACPercent`: 100.
    pub ac_percent: i32,
    /// `m_sACPercentSecondary`: 0.
    pub ac_percent_secondary: i32,
    /// `m_bHitRateAmount`: 100.
    pub hit_rate_amount: u8,
    /// `m_sAvoidRateAmount`: 100.
    pub avoid_rate_amount: u8,
    /// `OPEN(+0x14DC)`: the final percent of the attack, 100.
    pub final_attack_percent: i32,
    /// A second final percent of the attack whose gain stops at [`Self::attack_gain_cap`] (`Frenzy`,
    /// `guessed`: the body has no such term), 0.
    pub capped_attack_percent: i32,
    /// The most [`Self::capped_attack_percent`] adds, 0.
    pub attack_gain_cap: i32,
    /// `OPEN(+0x154C)`, `OPEN(+0x14E0)`, `OPEN(+0x1554)`: the final percents of the defence, 100.
    pub final_defence_percents: [i32; 3],
    /// The debuff block `OPEN(+0xAAE …)`: off.
    pub debuff: DebuffBlock,
    /// `OPEN(+0x14F4)`: the percent removed from row 0 of the weapon-kind block, 0.
    pub weapon_kind_reduction_percent: i32,
    /// `+0x30E2`: the warrior's defence-passive point count, the points of the Defense tree
    /// ([`crate::player::write_passives`]).
    pub warrior_passive_points: u8,
    /// The upper bound of the warrior's passive point count: `LevelCap` (`0x14BEEB660`).
    pub level_cap: u8,
    /// `MaxWeightBonusPercent` of the active premium (`0x1457C17AF`, Phase 4 Task 14): 0.
    pub max_weight_percent: u16,
    /// `m_bAuthority` is 0, a full GM: maximum HP has no cap (`0x1457BE778`).
    pub full_gm: bool,
    /// The flat slots inside the HP base (`+0x1E8C`, `+0x15E4`, `+0x15F4`): 0.
    pub max_health_base_flat: i32,
    /// The full-width HP slots below the cap (`+0x1E88`, `+0x15EC`, `+0x1068`): 0.
    pub max_health_flat: i32,
    /// The full-width HP slot the body adds after the cap (`+0x15FC`, `0x1457BE7C0`): 0. What fills it
    /// is not known.
    pub max_health_after_cap: i32,
    /// The flat slots inside the MP base (`+0x1E84`, `+0x15F8`, `+0x15E8`): 0.
    pub max_mana_base_flat: i32,
    /// The full-width MP slots (`+0x1E80`, `+0x1600`, `+0x15F0`): 0.
    pub max_mana_flat: i32,
}

impl RecalcTerms {
    /// Every term at its neutral value, with the two compiled tunables the body reads given by the
    /// caller (D-7, porting rule 6: no tunable is a literal here): the external-title switch
    /// `ExternalTitleBonusesOn` (`0x14BEEB692`) and the warrior passive's bound `LevelCap`
    /// (`0x14BEEB660`). The instance takes both from `content.mechanic_setting`
    /// ([`crate::player::recalc_terms`]).
    pub fn neutral(external_title_bonuses_on: bool, level_cap: u8) -> Self {
        Self {
            skill_bonus: Stats::default(),
            clan: ClanBonuses::default(),
            external_title_bonuses_on,
            rank: NO_RANK,
            title: NO_TITLE,
            bonus_attack: 0,
            bonus_defence: 0,
            bonus_defence_secondary: 0,
            attack_amount_secondary: 0,
            ap_bonus_amount: 0,
            add_weapon_damage: 0,
            add_armour_ac: 0,
            pct_armour_ac: NEUTRAL_PERCENT_BYTE,
            weapons_disabled: false,
            ac_percent: NEUTRAL_PERCENT,
            ac_percent_secondary: 0,
            hit_rate_amount: NEUTRAL_PERCENT_BYTE,
            avoid_rate_amount: NEUTRAL_PERCENT_BYTE,
            final_attack_percent: NEUTRAL_PERCENT,
            capped_attack_percent: 0,
            attack_gain_cap: 0,
            final_defence_percents: [NEUTRAL_PERCENT; 3],
            debuff: DebuffBlock::default(),
            weapon_kind_reduction_percent: 0,
            warrior_passive_points: 0,
            level_cap,
            max_weight_percent: 0,
            full_gm: false,
            max_health_base_flat: 0,
            max_health_flat: 0,
            max_health_after_cap: 0,
            max_mana_base_flat: 0,
            max_mana_flat: 0,
        }
    }
}

/// Everything the recalc reads.
#[derive(Debug, Clone, Copy)]
pub struct RecalcInput<'a> {
    /// The class (`PlayerClass`, read as one byte).
    pub class: PlayerClass,
    /// The class's `content.class_coefficient` row.
    pub coefficient: &'a ClassCoefficient,
    /// `ShieldDefenseRate` of the own class's `content.class_reduce` row (100 without a row).
    pub shield_defense_rate: i32,
    /// `content.bonus_max_limit`.
    pub bonus_limits: &'a BonusLimitTable,
    /// `content.item_set` and `content.item_set_extra`.
    pub set_bonuses: &'a SetBonusTable,
    /// `content.item_rune_gear_score`.
    pub rune_scores: &'a RuneScoreTable,
    /// The bonuses of the titles the character holds ([`super::title_bonuses`]).
    pub external: &'a ExternalBonuses,
    /// The server's Unix seconds: a rune whose time has passed does not count.
    pub now_unix_s: i64,
    /// The level (`m_bLevel`).
    pub level: i32,
    /// The race (`m_bRace`).
    pub race: Race,
    /// The five base stats (`m_bStrStats` …).
    pub stats: Stats,
    /// `m_bResHpType`.
    pub posture: PlayerResHpType,
    /// The worn items, any order.
    pub worn: &'a [WornItem<'a>],
    /// The terms without a Phase 3 source.
    pub terms: &'a RecalcTerms,
    /// The awake row whose bonuses the character gets ([`ro_content::AwakeTable::bonus_row`] of its awake
    /// level; step 8, Phase 4 Task 27); `None` without one.
    pub awake: Option<&'a AwakeRow>,
}
