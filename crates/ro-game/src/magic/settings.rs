//! The constants the magic engine reads (plan Phase 3 Task 25; D-7): each is a
//! `content.mechanic_setting` key ([`ro_content::MechanicKey`]) seeded by migration `content/0030`,
//! never a literal. The cast gates are HDKO's structure with HDKO's values (`guessed (HDKO)`), two
//! are ours (the lenient cast-time bound and the open-cast timeout), `FlySkillCooldownOn` is the
//! compiled tunable `0x14BEEB76C` of `FlySkillConsume` (`fsd` §10, §11), and the `MagicDamage*`
//! keys are the constants of the guessed magic damage F9 (`guessed (HDKO)`, no client body).

use std::time::Duration;

use ro_content::{CmKey, CountKey, FactorKey, MechanicSettings, MsKey, PercentKey};

/// The settings of the magic engine, read once from the content's mechanic settings.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagicSettings {
    /// `CastAnchorToleranceCm`: how far a cast-bar caster may stand from its anchor at the landing.
    pub anchor_tolerance_cm: f32,
    /// `CastTimeLenientPercent`: a landing sooner than this percent of the nominal time is logged.
    pub lenient_percent: u32,
    /// `CastOpenTimeoutExtraMs`: how long past its nominal time an open cast waits for its landing.
    pub open_timeout_extra: Duration,
    /// `CooldownGracePercent`: the part of `ReCastTime` the stamped cooldown leaves out (not for
    /// a potion, [`super::potion`]).
    pub cooldown_grace_percent: u32,
    /// `CastLandingRangeFactor`: the reach bound at the landing of a cast-bar skill is multiplied by
    /// this.
    pub landing_range_factor: f32,
    /// `CastGroundSlackCm`: the slack of an area cast's ground point beyond the skill's range.
    pub ground_slack_cm: f32,
    /// `DotStepMs`: the step of an over-time effect.
    pub dot_step: Duration,
    /// `ArrowReachCm`: the server's own reach of an arrow skill.
    pub arrow_reach_cm: f32,
    /// `FlySkillCooldownOn` (`0x14BEEB76C`): a landed cast stamps its cooldown.
    pub cooldown_stamp_on: bool,
    /// `CastBarFromCastTime`: the least raw `CastTime` of a skill with a cast bar.
    pub cast_bar_from: f32,
    /// The constants of the guessed magic damage (F9).
    pub magic_damage: MagicDamageGuess,
}

/// The constants of HDKO's magic damage F9 (`hdko/game/magic/MagicEngine.cpp:5821-5966`), the
/// registered fallback of a type-3 skill's damage, which has no client body (`fsd` §5.2).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct MagicDamageGuess {
    /// `MagicDamageCharismaDivisor` (102.5).
    pub charisma_divisor: f64,
    /// `MagicDamageCoefficient` (485).
    pub coefficient: i64,
    /// `MagicDamageResistOffset` (510).
    pub resist_offset: i64,
    /// `MagicDamageSpreadFactor` (0.1).
    pub spread_factor: f32,
    /// `MagicDamageBaseFactor` (0.85).
    pub base_factor: f32,
    /// `MagicDamagePlayerDivisor` (3).
    pub player_divisor: i64,
    /// `MagicDamageWarriorDivisor` (2).
    pub warrior_divisor: i64,
    /// `MagicDamageCap` (32000).
    pub cap: i64,
    /// `MagicDamageAttackDivisor` (5).
    pub attack_divisor: i64,
    /// `MagicDamageHitFactor` (2).
    pub hit_factor: i64,
    /// `MagicDamageDefenceOffset` (240).
    pub defence_offset: i64,
    /// `MagicDamageApDivisor` (80).
    pub ap_divisor: i64,
}

impl MagicSettings {
    /// The settings of `mechanics`.
    pub fn from_mechanics(mechanics: &MechanicSettings) -> Self {
        let ms = |key| Duration::from_millis(u64::from(mechanics.ms(key)));
        // The range check of the load keeps every centimetre value below 10 km: exact in f32.
        let cm = |key| mechanics.cm(key) as f32;
        #[expect(
            clippy::cast_possible_truncation,
            reason = "the stored decimal is a small factor; f32 holds it"
        )]
        let factor = |key| mechanics.factor(key) as f32;
        let count = |key| mechanics.count(key);
        // The range check keeps the raw threshold below 1000: exact in f32.
        let cast_bar_from = mechanics.count(CountKey::CastBarFromCastTime) as f32;
        Self {
            anchor_tolerance_cm: cm(CmKey::CastAnchorToleranceCm),
            lenient_percent: mechanics.percent(PercentKey::CastTimeLenientPercent),
            open_timeout_extra: ms(MsKey::CastOpenTimeoutExtraMs),
            cooldown_grace_percent: mechanics.percent(PercentKey::CooldownGracePercent),
            landing_range_factor: factor(FactorKey::CastLandingRangeFactor),
            ground_slack_cm: cm(CmKey::CastGroundSlackCm),
            dot_step: ms(MsKey::DotStepMs),
            arrow_reach_cm: cm(CmKey::ArrowReachCm),
            cooldown_stamp_on: count(CountKey::FlySkillCooldownOn) != 0,
            cast_bar_from,
            magic_damage: MagicDamageGuess {
                charisma_divisor: mechanics.factor(FactorKey::MagicDamageCharismaDivisor),
                coefficient: count(CountKey::MagicDamageCoefficient),
                resist_offset: count(CountKey::MagicDamageResistOffset),
                spread_factor: factor(FactorKey::MagicDamageSpreadFactor),
                base_factor: factor(FactorKey::MagicDamageBaseFactor),
                player_divisor: count(CountKey::MagicDamagePlayerDivisor),
                warrior_divisor: count(CountKey::MagicDamageWarriorDivisor),
                cap: count(CountKey::MagicDamageCap),
                attack_divisor: count(CountKey::MagicDamageAttackDivisor),
                hit_factor: count(CountKey::MagicDamageHitFactor),
                defence_offset: count(CountKey::MagicDamageDefenceOffset),
                ap_divisor: count(CountKey::MagicDamageApDivisor),
            },
        }
    }
}
