//! The derived character values: the port of the client's stat recalc (K141; Phase 3 Task 22).
//!
//! [`recalc`] is `MMONativePlayer_RecalcDerivedStats_body` `0x1457C1070` as
//! `docs/phase-3/formulas-attack-defence.md` (`fad`) §1 writes it, with maximum HP and MP from
//! `ComputeMaxHP` `0x1457BE520` and `ComputeMaxMP` `0x1457BE870` (`docs/phase-3/blockers.md`,
//! "Step 1 — offset group 2" and "group 2 CONFIRMED"). It is a pure function of its input: the
//! class (its `content.class_coefficient` and `content.class_reduce` rows), the level, the base
//! stats, the worn items with their content rows, the bonus limits and [`RecalcTerms`], every term
//! the body reads for which Phase 3 has no source, each at its neutral value (porting rule 7).
//!
//! The steps, in the order of the body (`fad` §1.1), one module each:
//!
//! 1. **Item sums** (`items`, `fad` §1.2, §1.3) with the runes (`runes`), the sets (`sets`), the gear
//!    score, the awake-level bonuses (`awake`, step 8) and the limits (`gear`); the usable test is
//!    [`usable()`] (`0x14579EDD0`); then the title bonuses of the resistances (`titles`).
//! 2. **Weapon damage `D` and factor `c`** (`offence`, `fad` §1.4).
//! 3. **Attack** `m_sTotalHit` (`offence`, `fad` §1.5), **defence** `m_sTotalAc` (`defence`, `fad`
//!    §1.6) in between, as the body interleaves them.
//! 4. **Hit rate and evasion** (`offence`, `fad` §1.7).
//! 5. **Maximum HP and MP** and the maximum weight (`vitals`).
//!
//! **Integers.** Every 16-bit cut of the body is written out where the body has it and wraps, never
//! saturates (`arith`; porting rule 3); a 32-bit sum or product is computed in `i64`
//! and stopped at the bound (R-RUST-3). The body wraps there; only damaged data gets that far, and it
//! must not keep a character out, so the recalc never fails for it: [`DerivedStats::saturated`] names
//! the first such field and the caller logs it.

pub(crate) mod arith;
mod awake;
pub(crate) mod clan;
mod defence;
mod gear;
mod items;
mod offence;
mod runes;
mod sets;
mod terms;
mod titles;
mod usable;
mod vitals;

pub use clan::{ClanBonuses, RunningBonus};
pub use gear::{
    DAMAGE_PROCS, DamageProc, GearBonuses, MAGIC_SLOTS, ProcOn, RuneBonuses, SetBonuses, SlotBonus,
};
pub use items::{LEFT_HAND, RIGHT_HAND};
pub use terms::{DebuffBlock, NO_RANK, NO_TITLE, RecalcInput, RecalcTerms, WornItem};
pub use titles::{title_bonuses, title_members};
pub use usable::{Requirement, SHIELD_KIND, Wearer, is_shield, race_fits, usable, usable_refusal};

use super::{PlayerError, Resistances, Stats, WeaponMasteries};

/// Class category 1: warrior (`fad` §0.2).
pub const CATEGORY_WARRIOR: u8 = 1;
/// Class category 2: rogue.
pub const CATEGORY_ROGUE: u8 = 2;
/// Class category 4: priest.
pub const CATEGORY_PRIEST: u8 = 4;
/// The length of the block of the category table that repeats (`blockers.md` R-1 answer 4).
const CATEGORY_BLOCK: u8 = 32;

/// `cat(classId)` = `CLASS_CATEGORY[(u8)classId % 100]`, the byte table at `0x149E9AE27` (`fad`
/// §0.2). Read: indexes 0..=16 (`fad` §0.2) and the category-2 indexes 18, 23 and 24 with "the
/// 32-entry block repeats" (`blockers.md` R-1 answer 4), so 32..=99 repeat 0..=31. Not read one by
/// one: the other entries of 17..=31 (17, 19..=22, 25..=28, 29..=31), which follow 1..=15 by the
/// same shift of 16 (guessed, register row). No `EPlayerClass` value and no item `Class` (0..12)
/// reaches them.
pub fn class_category(class_id: u8) -> u8 {
    match class_id % 100 % CATEGORY_BLOCK {
        1 | 5 | 6 | 17 | 21 | 22 => CATEGORY_WARRIOR,
        2 | 7 | 8 | 18 | 23 | 24 => CATEGORY_ROGUE,
        3 | 9 | 10 | 19 | 25 | 26 => 3,
        4 | 11 | 12 | 20 | 27 | 28 => CATEGORY_PRIEST,
        _ => 0,
    }
}

/// `ext(kind, value)` (`fad` §1.8, `0x1457C84D0`): 0 while the switch is off; with it on, the sum
/// over the character's external titles ([`titles`]).
fn ext(input: &RecalcInput<'_>, kind: u8, value: i32) -> i32 {
    if !input.terms.external_title_bonuses_on {
        return 0;
    }
    input.external.ext(kind, value)
}

/// The `EExternalBonusTypes` kinds the recalc asks `ext` for (`fad` §1.8).
mod kind {
    pub const STAT_STR: u8 = 1;
    pub const STAT_STR_SECOND: u8 = 2;
    pub const STAT_HP: u8 = 3;
    pub const STAT_DEX: u8 = 4;
    pub const STAT_INT: u8 = 5;
    pub const MAX_HP: u8 = 7;
    pub const MAX_MP: u8 = 8;
    pub const PHYSICAL_DEF: u8 = 9;
    pub const PHYSICAL_AP: u8 = 10;
    pub const FIRE_RESISTANCE: u8 = 11;
    pub const COLD_RESISTANCE: u8 = 12;
    pub const LIGHTNING_RESISTANCE: u8 = 13;
    pub const MAGIC_RESISTANCE: u8 = 14;
    pub const DISEASE_RESISTANCE: u8 = 15;
    pub const POISON_RESISTANCE: u8 = 16;
}

/// What the recalc writes: the maxima, the displayed attack and defence, the fields Task 24's damage
/// body reads and the item sums the 0x13/0x02 record shows.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct DerivedStats {
    /// `MaxHp`.
    pub max_health: i32,
    /// `MaxMana` (MP or SP).
    pub max_mana: i32,
    /// `m_sMaxWeight` (Phase 1 form).
    pub max_weight: i32,
    /// `m_sTotalHit`: the displayed attack.
    pub total_hit: i32,
    /// `m_sTotalAc`: the displayed defence.
    pub total_ac: i32,
    /// `m_fTotalHitrate`.
    pub hit_rate: f32,
    /// `m_fTotalEvasionrate`.
    pub evasion_rate: f32,
    /// `m_HandAttack`.
    pub hand_attack: i32,
    /// `OPEN(+0x14B8)`: the weapon damage `D`.
    pub weapon_damage: u16,
    /// The six resistances (`m_sFireR` … `m_sPoisonR`).
    pub resistances: Resistances,
    /// Row 0 of the weapon-kind block (`m_sDaggerR` … `m_sJamadarR`).
    pub weapon_defense: WeaponMasteries,
    /// `m_bResistanceBonus`.
    pub resistance_bonus: u8,
    /// `m_byAPBonusAmount` after its limit.
    pub ap_bonus_amount: u8,
    /// The five `…StatsItemBonus`.
    pub item_stats: Stats,
    /// `m_sItemMaxHp`.
    pub item_max_health: i32,
    /// `m_sItemMaxMp`.
    pub item_max_mana: i32,
    /// `m_sItemAc`.
    pub item_ac: i32,
    /// `m_sItemAp` (not read by the attack formula).
    pub item_ap: i32,
    /// `m_sItemHitrate`.
    pub item_hit_rate: i32,
    /// `m_sItemEvasionrate`.
    pub item_evasion_rate: i32,
    /// What the runes and sets give besides these sums, and the gear score.
    pub gear: GearBonuses,
    /// The first total that left 32 bits and was stopped at the bound (damaged data only).
    pub saturated: Option<&'static str>,
}

/// The derived values of the character `input` describes (module documentation).
///
/// # Errors
/// [`PlayerError::NoManaFactor`] when the class has neither mana factor.
pub fn recalc(input: &RecalcInput<'_>) -> Result<DerivedStats, PlayerError> {
    let terms = input.terms;
    let bounds = &arith::Bounds::default();
    let (d, c, hand_attack) = offence::weapon(bounds, input);
    let mut sums = items::item_sums(bounds, input);
    titles::resistances(bounds, input, &mut sums);
    let dex_total = offence::dex_total(bounds, input, &sums);
    let first = offence::attack(bounds, input, &sums, d, c, dex_total);
    let (total_ac, resistance_bonus) = defence::defence(bounds, input, &sums);
    let total_hit = offence::attack_tail(bounds, terms, first);
    let hit_rate = offence::rate(
        input.coefficient.hit_rate,
        input.level,
        dex_total,
        sums.hit_rate,
        terms.hit_rate_amount,
    );
    let evasion_rate = offence::rate(
        input.coefficient.evasion_rate,
        input.level,
        dex_total,
        sums.evasion_rate,
        terms.avoid_rate_amount,
    );
    let stamina = vitals::stamina(bounds, input, &sums);
    let max_health = vitals::max_health(bounds, input, &sums, stamina);
    let max_mana = vitals::max_mana(bounds, input, &sums, stamina)?;
    let max_weight = vitals::max_weight(bounds, input, &sums);
    // The records carry the two maxima unsigned; the body has no lower bound (damaged data only).
    Ok(DerivedStats {
        max_health,
        max_mana: max_mana.max(0),
        max_weight: max_weight.max(0),
        total_hit,
        total_ac,
        hit_rate,
        evasion_rate,
        hand_attack,
        weapon_damage: d,
        resistances: sums.resistances,
        weapon_defense: sums.weapon_defense,
        resistance_bonus,
        ap_bonus_amount: sums.ap_bonus_amount,
        item_stats: sums.stats,
        item_max_health: sums.max_health,
        item_max_mana: sums.max_mana,
        item_ac: sums.ac,
        item_ap: sums.ap,
        item_hit_rate: sums.hit_rate,
        item_evasion_rate: sums.evasion_rate,
        gear: sums.gear,
        saturated: bounds.first(),
    })
}

#[cfg(test)]
mod tests {
    use super::arith::{cvtt, low_i16, low_u16};
    use super::vitals::cut_base;
    use super::*;

    #[test]
    fn the_class_category_table_repeats_from_sixteen() {
        assert_eq!(
            (1..=12).map(class_category).collect::<Vec<_>>(),
            [1, 2, 3, 4, 1, 1, 2, 2, 3, 3, 4, 4]
        );
        for id in [0, 13, 14, 15, 16] {
            assert_eq!(class_category(id), 0, "{id}");
        }
        for id in [18, 23, 24, 102, 107, 108, 202, 207, 208] {
            assert_eq!(class_category(id), CATEGORY_ROGUE, "{id}");
        }
        assert_eq!(class_category(112), CATEGORY_PRIEST);
    }

    #[test]
    fn the_sixteen_bit_cuts_wrap() {
        assert_eq!(low_u16(65_536 + 7), 7);
        assert_eq!(low_u16(-1), u16::MAX);
        assert_eq!(low_i16(40_495), -25_041);
        assert_eq!(cut_base(40_495), -25_041);
        assert_eq!(cvtt(f32::NAN), i32::MIN);
        assert_eq!(cvtt(-2.9), -2);
    }
}
