//! The unit and the valid range of each key of `content.mechanic_setting`, and the bounds the
//! ranges are made of.

use super::{MechanicKey, MechanicUnit};

impl MechanicKey {
    /// The unit the key's value is stored in.
    pub fn unit(self) -> MechanicUnit {
        match self {
            Self::CombatRecentDamageWindowMs
            | Self::ChannelChangeCombatWindowMs
            | Self::SpawnFirstDelayMs
            | Self::NpcMoveBroadcastIntervalMs
            | Self::AiScanIntervalMs => MechanicUnit::Milliseconds,
            Self::AiKeepHarderHitPercent
            | Self::AiKeepFartherStrikerPercent
            | Self::AiKeepLowerDefencePercent => MechanicUnit::Percent,
            Self::AiLeashCm
            | Self::AiActivityMarginCm
            | Self::NpcInteractionRangeCm
            | Self::LootRangeCm => MechanicUnit::Centimetres,
            Self::GoldCarryCap
            | Self::BattlePoints100Price
            | Self::BattlePoints250Price
            | Self::BattlePoints500Price => MechanicUnit::Gold,
            Self::LevelCap
            | Self::BossUpperChannelFrom
            | Self::BossUpperChannelRollMax
            | Self::BossUpperChannelPassMax
            | Self::ExternalTitleBonusesOn => MechanicUnit::Count,
            Self::GmBasicAttackDamage
            | Self::MagicDamageFormula
            | Self::RogueType2SkillVariant
            | Self::DungeonMonsterBonusOn
            | Self::ChanceDamageBonusOn
            | Self::MonsterWeaponMitigationOn
            | Self::ItemTriggerSpellCountOn
            | Self::PriestTargetBonusOn
            | Self::PriestTargetIntThreshold
            | Self::SpecialDamageModeDamage
            | Self::ManaBurnCap
            | Self::SpecialDamageMode
            | Self::SpecialDamageModeKind
            | Self::Type1SpreadOff
            | Self::Type2SpreadOff
            | Self::AttackTriggerHookOff
            | Self::DefendTriggerHookOff
            | Self::PassiveReductionsOff
            | Self::MonsterHitAttackFactor
            | Self::MonsterHitDefenceOffset
            | Self::MonsterHitMinimumDamage
            | Self::SameVictimKillLimit => MechanicUnit::Count,
            Self::RuneCriticalCooldownMs
            | Self::ItemTriggerCooldownMs
            | Self::SwingIntervalToleranceMs => MechanicUnit::Milliseconds,
            Self::RuneCriticalBonusPercent
            | Self::PriestTargetBonusPercent
            | Self::ArrowCriticalChancePercent
            | Self::MonsterHitGreatPercent
            | Self::DeathExpLossPercent => MechanicUnit::Percent,
            Self::DamageSpreadFactor
            | Self::ReducedSpreadFactor
            | Self::ArrowCriticalMinFactor
            | Self::ArrowCriticalMaxFactor
            | Self::MonsterHitBaseFactor
            | Self::MonsterHitSpreadFactor => MechanicUnit::Factor,
            // Task 25.
            Self::CastAnchorToleranceCm | Self::CastGroundSlackCm | Self::ArrowReachCm => {
                MechanicUnit::Centimetres
            }
            Self::CastTimeLenientPercent | Self::CooldownGracePercent => MechanicUnit::Percent,
            Self::CastOpenTimeoutExtraMs | Self::DotStepMs => MechanicUnit::Milliseconds,
            Self::CastLandingRangeFactor
            | Self::MagicDamageCharismaDivisor
            | Self::MagicDamageSpreadFactor
            | Self::MagicDamageBaseFactor => MechanicUnit::Factor,
            Self::FlySkillCooldownOn
            | Self::CastBarFromCastTime
            | Self::MagicDamageCoefficient
            | Self::MagicDamageResistOffset
            | Self::MagicDamagePlayerDivisor
            | Self::MagicDamageWarriorDivisor
            | Self::MagicDamageCap
            | Self::MagicDamageAttackDivisor
            | Self::MagicDamageHitFactor
            | Self::MagicDamageDefenceOffset
            | Self::MagicDamageApDivisor => MechanicUnit::Count,
            // Task 30.
            Self::LootOwnershipMs | Self::LootBoxLifeMs => MechanicUnit::Milliseconds,
            Self::LootPartyCoinFactor => MechanicUnit::Factor,
            Self::LootDropEventPercent => MechanicUnit::Percent,
            Self::LootSoloGroupKeyBase
            | Self::LootDropRateBonusOn
            | Self::LootGoldMode
            | Self::LootBoxTypeLowRollMax
            | Self::LootBoxTypeMiddleRollSpan
            | Self::LootPremiumOnlyGateOn
            | Self::LootPlayerCounterGate
            | Self::LootBoxDropTypeOn
            | Self::LootPartyDropAverageOn
            | Self::LootStopFlags => MechanicUnit::Count,
            // Task 28.
            Self::FreezeMinMs | Self::FreezeMaxMs => MechanicUnit::Milliseconds,
            // Task 29.
            Self::RegenIntervalMs | Self::MonsterRegenIntervalMs => MechanicUnit::Milliseconds,
            Self::HpRegenProcOn
            | Self::MpRegenProcOn
            | Self::LowHp10TriggerOn
            | Self::LowHp20TriggerOn
            | Self::LowHp20TriggerChance
            | Self::LowHp10TriggerChance => MechanicUnit::Count,
            Self::MonsterRegenPercent => MechanicUnit::Percent,
            // Phase 4 Task 11a.
            Self::RewindableUpgradeRateBonusOn
            | Self::RewindablePassCouponOn
            // Phase 4 Task 33.
            | Self::HelperFreeDailyMinutes => MechanicUnit::Count,
            // Phase 4 Task 34.
            Self::JobChangeCooldownMs => MechanicUnit::Milliseconds,
            Self::JobChangeMinimumLevel => MechanicUnit::Count,
            // Phase 4 Task 20.
            Self::PremiumSwitchCooldownMs => MechanicUnit::Milliseconds,
            // Phase 4 Task 38c.
            Self::MonsterAreaHitDelayMs
            | Self::MonsterAreaWarningMs
            | Self::MonsterThrowDelayMs
            | Self::MonsterRandomAreaIntervalMs => MechanicUnit::Milliseconds,
            Self::MonsterTurnWaitPercent => MechanicUnit::Percent,
            // K351: the numbers of the clans and the market.
            Self::ClanBuildingCostVersion => MechanicUnit::Count,
            Self::ClanPremiumCash => MechanicUnit::Count,
            Self::ClanPremiumHours => MechanicUnit::Count,
            Self::ClanPremiumExperiencePercent => MechanicUnit::Percent,
            Self::ClanPremiumGoldPercent => MechanicUnit::Percent,
            Self::ClanPremiumBattlePoints => MechanicUnit::Count,
            Self::ClanRefundPercent => MechanicUnit::Percent,
            Self::ClanBankGrade => MechanicUnit::Count,
            Self::ClanBankSlots => MechanicUnit::Count,
            Self::MarketTaxPercent => MechanicUnit::Percent,
            Self::MarketMerchantTaxPercent => MechanicUnit::Percent,
            Self::MarketRoomMerchantTaxPercent => MechanicUnit::Percent,
            Self::MarketTotalMax => MechanicUnit::Gold,
            Self::MarketSellerLevelMin => MechanicUnit::Count,
            Self::MarketOrderHours => MechanicUnit::Count,
            Self::MarketOrderLongHours => MechanicUnit::Count,
            Self::MarketZone => MechanicUnit::Count,
            Self::MarketClosedChannel => MechanicUnit::Count,
            Self::MarketSalesLimitNone => MechanicUnit::Count,
            Self::MarketSalesLimitElite => MechanicUnit::Count,
            Self::MarketSalesLimitRoyal => MechanicUnit::Count,
            Self::MarketSalesLimitFarm => MechanicUnit::Count,
            Self::MarketSalesLimitCraft => MechanicUnit::Count,
            Self::MarketSalesLimitComplete => MechanicUnit::Count,
            Self::MarketBuyLimitNone => MechanicUnit::Count,
            Self::MarketBuyLimitElite => MechanicUnit::Count,
            Self::MarketBuyLimitRoyal => MechanicUnit::Count,
            Self::MarketBuyLimitFarm => MechanicUnit::Count,
            Self::MarketBuyLimitCraft => MechanicUnit::Count,
            Self::MarketBuyLimitComplete => MechanicUnit::Count,
            Self::SeasonResetDayOfMonth => MechanicUnit::Count,
            Self::ClanBossTopLevelActionPoints => MechanicUnit::Count,
        }
    }

    /// The valid range of the key's value, both ends included.
    pub fn range(self) -> (f64, f64) {
        match self {
            // A window of up to one hour.
            Self::CombatRecentDamageWindowMs | Self::ChannelChangeCombatWindowMs => {
                (WINDOW_MINIMUM_MS, WINDOW_MAXIMUM_MS)
            }
            // At least one gold piece, at most the largest whole number an f64 holds exactly.
            Self::GoldCarryCap => (GOLD_CAP_MINIMUM, MAXIMUM_EXACT_WHOLE),
            // The client keeps a level in one byte (`m_bLevel`, `fpl` §9.2).
            Self::LevelCap => (LEVEL_CAP_MINIMUM, f64::from(u8::MAX)),
            // 0 spawns at once; one hour is far above Rise's 15 s.
            Self::SpawnFirstDelayMs => (0.0, SPAWN_DELAY_MAXIMUM_MS),
            // A channel number (from 1) of the instance (`InstanceDef::channel`, u16).
            Self::BossUpperChannelFrom => (CHANNEL_MINIMUM, f64::from(u16::MAX)),
            // The bytecode's `RandomIntegerInRange` takes and returns an int32.
            Self::BossUpperChannelRollMax | Self::BossUpperChannelPassMax => {
                (0.0, f64::from(i32::MAX))
            }
            // At least one millisecond (0 would send a state every tick); at most a minute.
            Self::NpcMoveBroadcastIntervalMs => (BROADCAST_MINIMUM_MS, BROADCAST_MAXIMUM_MS),
            // At least one think per minute; 0 would think on every tick.
            Self::AiScanIntervalMs => (1.0, SCAN_INTERVAL_MAXIMUM_MS),
            // A threshold of the 0 ..= 100 keep-or-switch roll.
            Self::AiKeepHarderHitPercent
            | Self::AiKeepFartherStrikerPercent
            | Self::AiKeepLowerDefencePercent => (0.0, ROLL_MAXIMUM_PERCENT),
            // A leash of 0 would end every chase at once; 10 km is far above Rise's 20000 cm.
            Self::AiLeashCm => (1.0, DISTANCE_MAXIMUM_CM),
            Self::AiActivityMarginCm => (0.0, DISTANCE_MAXIMUM_CM),
            // At least one centimetre (0 would refuse every request); at most a kilometre.
            Self::NpcInteractionRangeCm => (RANGE_MINIMUM_CM, RANGE_MAXIMUM_CM),
            // A switch: the client's byte is tested for non-zero; the table holds 0 or 1.
            Self::ExternalTitleBonusesOn => (0.0, 1.0),
            // Task 24: switches hold 0 or 1; the other ranges are sanity bounds of the type.
            Self::GmBasicAttackDamage => (0.0, f64::from(i32::MAX)),
            // 0 would select the older KO branch of GetMagicDamage, which is not ported.
            Self::MagicDamageFormula => (1.0, f64::from(i32::MAX)),
            Self::RogueType2SkillVariant => (0.0, f64::from(i32::MAX)),
            Self::DamageSpreadFactor => (0.0, FACTOR_MAXIMUM),
            Self::ReducedSpreadFactor => (0.0, FACTOR_MAXIMUM),
            Self::ArrowCriticalMinFactor => (0.0, FACTOR_MAXIMUM),
            Self::ArrowCriticalMaxFactor => (0.0, FACTOR_MAXIMUM),
            Self::DungeonMonsterBonusOn => (0.0, 1.0),
            Self::ChanceDamageBonusOn => (0.0, 1.0),
            Self::MonsterWeaponMitigationOn => (0.0, 1.0),
            Self::RuneCriticalCooldownMs => (0.0, WINDOW_MAXIMUM_MS),
            Self::ItemTriggerCooldownMs => (0.0, WINDOW_MAXIMUM_MS),
            Self::ItemTriggerSpellCountOn => (0.0, 1.0),
            Self::RuneCriticalBonusPercent => (0.0, BONUS_PERCENT_MAXIMUM),
            Self::PriestTargetBonusOn => (0.0, 1.0),
            Self::PriestTargetIntThreshold => (0.0, f64::from(u8::MAX)),
            Self::PriestTargetBonusPercent => (0.0, BONUS_PERCENT_MAXIMUM),
            Self::SpecialDamageModeDamage => (0.0, f64::from(i32::MAX)),
            Self::ManaBurnCap => (0.0, f64::from(i32::MAX)),
            Self::SpecialDamageMode => (0.0, f64::from(u8::MAX)),
            Self::SpecialDamageModeKind => (0.0, f64::from(u8::MAX)),
            Self::ArrowCriticalChancePercent => (0.0, ROLL_MAXIMUM_PERCENT),
            Self::Type1SpreadOff => (0.0, 1.0),
            Self::Type2SpreadOff => (0.0, 1.0),
            Self::AttackTriggerHookOff => (0.0, 1.0),
            Self::DefendTriggerHookOff => (0.0, 1.0),
            Self::PassiveReductionsOff => (0.0, 1.0),
            Self::SwingIntervalToleranceMs => (0.0, WINDOW_MAXIMUM_MS),
            Self::MonsterHitAttackFactor => (1.0, f64::from(i32::MAX)),
            Self::MonsterHitDefenceOffset => (1.0, f64::from(i32::MAX)),
            Self::MonsterHitBaseFactor => (0.0, FACTOR_MAXIMUM),
            Self::MonsterHitSpreadFactor => (0.0, FACTOR_MAXIMUM),
            Self::MonsterHitGreatPercent => (1.0, BONUS_PERCENT_MAXIMUM),
            Self::MonsterHitMinimumDamage => (0.0, f64::from(i32::MAX)),
            // A share of the level's maximum: 0 (no loss) up to the whole of it.
            Self::DeathExpLossPercent => (0.0, WHOLE_PERCENT),
            // The client's count is an i32 compared with the setting (`fpl` §2); 0 switches it off.
            Self::SameVictimKillLimit => (0.0, f64::from(i32::MAX)),
            // Task 25: sanity bounds of the type; a switch holds 0 or 1.
            Self::CastAnchorToleranceCm => (0.0, DISTANCE_MAXIMUM_CM),
            Self::CastTimeLenientPercent => (0.0, ROLL_MAXIMUM_PERCENT),
            Self::CastOpenTimeoutExtraMs => (0.0, WINDOW_MAXIMUM_MS),
            Self::CooldownGracePercent => (0.0, ROLL_MAXIMUM_PERCENT),
            Self::CastLandingRangeFactor => (1.0, FACTOR_MAXIMUM),
            Self::CastGroundSlackCm => (0.0, DISTANCE_MAXIMUM_CM),
            Self::DotStepMs => (1.0, WINDOW_MAXIMUM_MS),
            Self::ArrowReachCm => (1.0, DISTANCE_MAXIMUM_CM),
            Self::FlySkillCooldownOn => (0.0, 1.0),
            Self::CastBarFromCastTime => (1.0, CAST_TIME_MAXIMUM),
            Self::MagicDamageCharismaDivisor => (1.0, MAGIC_DIVISOR_MAXIMUM),
            Self::MagicDamageCoefficient => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageResistOffset => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageSpreadFactor => (0.0, FACTOR_MAXIMUM),
            Self::MagicDamageBaseFactor => (0.0, FACTOR_MAXIMUM),
            Self::MagicDamagePlayerDivisor => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageWarriorDivisor => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageCap => (0.0, f64::from(i32::MAX)),
            Self::MagicDamageAttackDivisor => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageHitFactor => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageDefenceOffset => (1.0, f64::from(i32::MAX)),
            Self::MagicDamageApDivisor => (1.0, f64::from(i32::MAX)),
            // Task 30: a window of up to one hour; the switches hold 0 or 1; the settings words are
            // the client's i32, the event percent its byte and the flag word its u32.
            Self::LootOwnershipMs | Self::LootBoxLifeMs => (WINDOW_MINIMUM_MS, WINDOW_MAXIMUM_MS),
            Self::LootSoloGroupKeyBase
            | Self::LootGoldMode
            | Self::LootBoxTypeLowRollMax
            | Self::LootBoxTypeMiddleRollSpan
            | Self::LootPlayerCounterGate => (0.0, f64::from(i32::MAX)),
            Self::LootPartyCoinFactor => (0.0, FACTOR_MAXIMUM),
            Self::LootDropRateBonusOn
            | Self::LootPremiumOnlyGateOn
            | Self::LootBoxDropTypeOn
            | Self::LootPartyDropAverageOn => (0.0, 1.0),
            Self::LootDropEventPercent => (0.0, f64::from(u8::MAX)),
            Self::LootStopFlags => (0.0, f64::from(u32::MAX)),
            // As the NPC interaction range: at least a centimetre, at most a kilometre.
            Self::LootRangeCm => (RANGE_MINIMUM_CM, RANGE_MAXIMUM_CM),
            // Task 28: a freeze of at least one millisecond, at most the hour of a window.
            Self::FreezeMinMs | Self::FreezeMaxMs => (WINDOW_MINIMUM_MS, WINDOW_MAXIMUM_MS),
            // Task 29: an interval of at least a millisecond (0 would tick every server tick), at
            // most the hour of a window; the switches hold 0 or 1; the chances are the client's
            // i32 words of a 0 ..= 10000 roll; a share of the maximum HP of 0 ..= 100 %.
            Self::RegenIntervalMs | Self::MonsterRegenIntervalMs => {
                (WINDOW_MINIMUM_MS, WINDOW_MAXIMUM_MS)
            }
            Self::HpRegenProcOn
            | Self::MpRegenProcOn
            | Self::LowHp10TriggerOn
            | Self::LowHp20TriggerOn => (0.0, 1.0),
            Self::LowHp20TriggerChance | Self::LowHp10TriggerChance => (0.0, f64::from(i32::MAX)),
            Self::MonsterRegenPercent => (0.0, WHOLE_PERCENT),
            // Phase 4 Task 11a: switches, 0 or 1.
            Self::RewindableUpgradeRateBonusOn | Self::RewindablePassCouponOn => (0.0, 1.0),
            // Up to the whole day.
            Self::HelperFreeDailyMinutes => (0.0, 1440.0),
            // Phase 4 Task 34: 0 switches the wait off; a level is a byte on the wire.
            Self::JobChangeCooldownMs => (0.0, WINDOW_MAXIMUM_MS),
            Self::JobChangeMinimumLevel => (1.0, f64::from(u8::MAX)),
            // Phase 4 Task 20: 0 switches the wait between two premium switches off.
            Self::PremiumSwitchCooldownMs => (0.0, WINDOW_MAXIMUM_MS),
            // Never free: a price of 0 would be a slip.
            Self::BattlePoints100Price
            | Self::BattlePoints250Price
            | Self::BattlePoints500Price => (PRICE_MINIMUM, MAXIMUM_EXACT_WHOLE),
            // Phase 4 Task 38c: a warning of 0 lands at once; two areas never share a tick.
            Self::MonsterAreaHitDelayMs
            | Self::MonsterAreaWarningMs
            | Self::MonsterThrowDelayMs => (0.0, 30_000.0),
            Self::MonsterTurnWaitPercent => (1.0, 1000.0),
            Self::MonsterRandomAreaIntervalMs => (100.0, 30_000.0),
            Self::ClanBuildingCostVersion => (1.0, 2.0),
            Self::ClanPremiumCash => (1.0, MAXIMUM_EXACT_WHOLE),
            Self::ClanPremiumHours => (1.0, HOURS_MAXIMUM),
            Self::ClanPremiumExperiencePercent => (0.0, BONUS_PERCENT_MAXIMUM),
            Self::ClanPremiumGoldPercent => (0.0, BONUS_PERCENT_MAXIMUM),
            Self::ClanPremiumBattlePoints => (0.0, POINTS_MAXIMUM),
            Self::ClanRefundPercent => (0.0, WHOLE_PERCENT),
            Self::ClanBankGrade => (0.0, GRADE_MAXIMUM),
            Self::ClanBankSlots => (1.0, CLAN_BANK_SLOTS_MAXIMUM),
            Self::MarketTaxPercent => (0.0, WHOLE_PERCENT),
            Self::MarketMerchantTaxPercent => (0.0, WHOLE_PERCENT),
            Self::MarketRoomMerchantTaxPercent => (0.0, WHOLE_PERCENT),
            Self::MarketTotalMax => (PRICE_MINIMUM, MAXIMUM_EXACT_WHOLE),
            Self::MarketSellerLevelMin => (LEVEL_CAP_MINIMUM, LEVEL_MAXIMUM),
            Self::MarketOrderHours => (1.0, HOURS_MAXIMUM),
            Self::MarketOrderLongHours => (1.0, HOURS_MAXIMUM),
            Self::MarketZone => (1.0, ZONE_MAXIMUM),
            Self::MarketClosedChannel => (0.0, CHANNEL_MAXIMUM),
            Self::MarketSalesLimitNone => (0.0, LIMIT_MAXIMUM),
            Self::MarketSalesLimitElite => (0.0, LIMIT_MAXIMUM),
            Self::MarketSalesLimitRoyal => (0.0, LIMIT_MAXIMUM),
            Self::MarketSalesLimitFarm => (0.0, LIMIT_MAXIMUM),
            Self::MarketSalesLimitCraft => (0.0, LIMIT_MAXIMUM),
            Self::MarketSalesLimitComplete => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitNone => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitElite => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitRoyal => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitFarm => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitCraft => (0.0, LIMIT_MAXIMUM),
            Self::MarketBuyLimitComplete => (0.0, LIMIT_MAXIMUM),
            Self::SeasonResetDayOfMonth => (1.0, RESET_DAY_MAXIMUM),
            Self::ClanBossTopLevelActionPoints => (0.0, ACTION_POINTS_MAXIMUM),
        }
    }

    /// The position of the key in [`MechanicKey::ALL`].
    pub(super) fn index(self) -> usize {
        match self {
            Self::CombatRecentDamageWindowMs => 0,
            Self::ChannelChangeCombatWindowMs => 1,
            Self::GoldCarryCap => 2,
            Self::LevelCap => 3,
            Self::SpawnFirstDelayMs => 4,
            Self::BossUpperChannelFrom => 5,
            Self::BossUpperChannelRollMax => 6,
            Self::BossUpperChannelPassMax => 7,
            Self::NpcMoveBroadcastIntervalMs => 8,
            Self::AiScanIntervalMs => 9,
            Self::AiKeepHarderHitPercent => 10,
            Self::AiKeepFartherStrikerPercent => 11,
            Self::AiKeepLowerDefencePercent => 12,
            Self::AiLeashCm => 13,
            Self::AiActivityMarginCm => 14,
            Self::NpcInteractionRangeCm => 15,
            Self::ExternalTitleBonusesOn => 16,
            Self::GmBasicAttackDamage => 17,
            Self::MagicDamageFormula => 18,
            Self::RogueType2SkillVariant => 19,
            Self::DamageSpreadFactor => 20,
            Self::ReducedSpreadFactor => 21,
            Self::ArrowCriticalMinFactor => 22,
            Self::ArrowCriticalMaxFactor => 23,
            Self::DungeonMonsterBonusOn => 24,
            Self::ChanceDamageBonusOn => 25,
            Self::MonsterWeaponMitigationOn => 26,
            Self::RuneCriticalCooldownMs => 27,
            Self::ItemTriggerCooldownMs => 28,
            Self::ItemTriggerSpellCountOn => 29,
            Self::RuneCriticalBonusPercent => 30,
            Self::PriestTargetBonusOn => 31,
            Self::PriestTargetIntThreshold => 32,
            Self::PriestTargetBonusPercent => 33,
            Self::SpecialDamageModeDamage => 34,
            Self::ManaBurnCap => 35,
            Self::SpecialDamageMode => 36,
            Self::SpecialDamageModeKind => 37,
            Self::ArrowCriticalChancePercent => 38,
            Self::Type1SpreadOff => 39,
            Self::Type2SpreadOff => 40,
            Self::AttackTriggerHookOff => 41,
            Self::DefendTriggerHookOff => 42,
            Self::PassiveReductionsOff => 43,
            Self::SwingIntervalToleranceMs => 44,
            Self::MonsterHitAttackFactor => 45,
            Self::MonsterHitDefenceOffset => 46,
            Self::MonsterHitBaseFactor => 47,
            Self::MonsterHitSpreadFactor => 48,
            Self::MonsterHitGreatPercent => 49,
            Self::MonsterHitMinimumDamage => 50,
            Self::DeathExpLossPercent => 51,
            Self::SameVictimKillLimit => 52,
            Self::CastAnchorToleranceCm => 53,
            Self::CastTimeLenientPercent => 54,
            Self::CastOpenTimeoutExtraMs => 55,
            Self::CooldownGracePercent => 56,
            Self::CastLandingRangeFactor => 57,
            Self::CastGroundSlackCm => 58,
            Self::DotStepMs => 59,
            Self::ArrowReachCm => 60,
            Self::FlySkillCooldownOn => 61,
            Self::CastBarFromCastTime => 62,
            Self::MagicDamageCharismaDivisor => 63,
            Self::MagicDamageCoefficient => 64,
            Self::MagicDamageResistOffset => 65,
            Self::MagicDamageSpreadFactor => 66,
            Self::MagicDamageBaseFactor => 67,
            Self::MagicDamagePlayerDivisor => 68,
            Self::MagicDamageWarriorDivisor => 69,
            Self::MagicDamageCap => 70,
            Self::MagicDamageAttackDivisor => 71,
            Self::MagicDamageHitFactor => 72,
            Self::MagicDamageDefenceOffset => 73,
            Self::MagicDamageApDivisor => 74,
            Self::LootOwnershipMs => 75,
            Self::LootBoxLifeMs => 76,
            Self::LootSoloGroupKeyBase => 77,
            Self::LootPartyCoinFactor => 78,
            Self::LootDropRateBonusOn => 79,
            Self::LootGoldMode => 80,
            Self::LootBoxTypeLowRollMax => 81,
            Self::LootBoxTypeMiddleRollSpan => 82,
            Self::LootPremiumOnlyGateOn => 83,
            Self::LootPlayerCounterGate => 84,
            Self::LootBoxDropTypeOn => 85,
            Self::LootPartyDropAverageOn => 86,
            Self::LootDropEventPercent => 87,
            Self::LootStopFlags => 88,
            Self::LootRangeCm => 89,
            Self::FreezeMinMs => 90,
            Self::FreezeMaxMs => 91,
            Self::RegenIntervalMs => 92,
            Self::HpRegenProcOn => 93,
            Self::MpRegenProcOn => 94,
            Self::LowHp10TriggerOn => 95,
            Self::LowHp20TriggerOn => 96,
            Self::LowHp20TriggerChance => 97,
            Self::LowHp10TriggerChance => 98,
            Self::MonsterRegenIntervalMs => 99,
            Self::MonsterRegenPercent => 100,
            Self::RewindableUpgradeRateBonusOn => 101,
            Self::RewindablePassCouponOn => 102,
            Self::HelperFreeDailyMinutes => 103,
            Self::JobChangeCooldownMs => 104,
            Self::JobChangeMinimumLevel => 105,
            Self::PremiumSwitchCooldownMs => 106,
            Self::BattlePoints100Price => 107,
            Self::BattlePoints250Price => 108,
            Self::BattlePoints500Price => 109,
            Self::MonsterAreaHitDelayMs => 110,
            Self::MonsterAreaWarningMs => 111,
            Self::MonsterThrowDelayMs => 112,
            Self::MonsterTurnWaitPercent => 113,
            Self::MonsterRandomAreaIntervalMs => 114,
            Self::ClanBuildingCostVersion => 115,
            Self::ClanPremiumCash => 116,
            Self::ClanPremiumHours => 117,
            Self::ClanPremiumExperiencePercent => 118,
            Self::ClanPremiumGoldPercent => 119,
            Self::ClanPremiumBattlePoints => 120,
            Self::ClanRefundPercent => 121,
            Self::ClanBankGrade => 122,
            Self::ClanBankSlots => 123,
            Self::MarketTaxPercent => 124,
            Self::MarketMerchantTaxPercent => 125,
            Self::MarketTotalMax => 126,
            Self::MarketSellerLevelMin => 127,
            Self::MarketOrderHours => 128,
            Self::MarketOrderLongHours => 129,
            Self::MarketZone => 130,
            Self::MarketClosedChannel => 131,
            Self::MarketSalesLimitNone => 132,
            Self::MarketSalesLimitElite => 133,
            Self::MarketSalesLimitRoyal => 134,
            Self::MarketSalesLimitFarm => 135,
            Self::MarketSalesLimitCraft => 136,
            Self::MarketSalesLimitComplete => 137,
            Self::MarketBuyLimitNone => 138,
            Self::MarketBuyLimitElite => 139,
            Self::MarketBuyLimitRoyal => 140,
            Self::MarketBuyLimitFarm => 141,
            Self::MarketBuyLimitCraft => 142,
            Self::MarketBuyLimitComplete => 143,
            Self::SeasonResetDayOfMonth => 144,
            Self::ClanBossTopLevelActionPoints => 145,
            Self::MarketRoomMerchantTaxPercent => 146,
        }
    }
}

/// The shortest combat window, ms: a window of 0 would switch the rule off.
const WINDOW_MINIMUM_MS: f64 = 1.0;

/// The longest combat window, ms (one hour): a sanity bound far above every known value.
const WINDOW_MAXIMUM_MS: f64 = 3_600_000.0;

/// The latest first spawn after the level begins, ms (one hour): a sanity bound far above Rise's
/// 15 s.
const SPAWN_DELAY_MAXIMUM_MS: f64 = 3_600_000.0;

/// The shortest movement broadcast interval of an NPC, ms.
const BROADCAST_MINIMUM_MS: f64 = 1.0;

/// The longest movement broadcast interval of an NPC, ms (one minute): a sanity bound far above the
/// decided 200 ms and the official 250 ms.
const BROADCAST_MAXIMUM_MS: f64 = 60_000.0;
/// The longest think interval, ms (one minute): a sanity bound far above HDKO's 300 ms.
const SCAN_INTERVAL_MAXIMUM_MS: f64 = 60_000.0;

/// The upper end of the keep-or-switch roll (`0 ..= 100`, HDKO's `RandInt(0, 100)`).
const ROLL_MAXIMUM_PERCENT: f64 = 100.0;

/// The longest AI distance, cm (10 km): a sanity bound far above Rise's largest (20000 cm).
const DISTANCE_MAXIMUM_CM: f64 = 1_000_000.0;

/// The shortest NPC interaction range, cm.
const RANGE_MINIMUM_CM: f64 = 1.0;

/// The longest NPC interaction range, cm (one kilometre): a sanity bound far above HDKO's 11 m and
/// the 15 m at which session B's step `#b8` bounds the official range from above.
const RANGE_MAXIMUM_CM: f64 = 100_000.0;

/// The largest factor (Task 24): a sanity bound far above every compiled factor (0.15 … 0.85).
const FACTOR_MAXIMUM: f64 = 10.0;

/// The largest bonus percent (Task 24): a sanity bound far above the compiled 10, 25 and 150.
const BONUS_PERCENT_MAXIMUM: f64 = 1000.0;

/// The whole of a quantity, percent.
const WHOLE_PERCENT: f64 = 100.0;

/// The smallest carried-gold cap: one piece.
const GOLD_CAP_MINIMUM: f64 = 1.0;

/// The lowest price: one piece of gold.
const PRICE_MINIMUM: f64 = 1.0;

/// The lowest level cap.
const LEVEL_CAP_MINIMUM: f64 = 1.0;

/// The first channel number of a zone.
const CHANNEL_MINIMUM: f64 = 1.0;

/// The largest raw `CastTime` a cast-bar threshold may name (the build's largest is 40).
const CAST_TIME_MAXIMUM: f64 = 1000.0;

/// The largest divisor of the guessed magic damage (HDKO's CHA divisor is 102.5).
const MAGIC_DIVISOR_MAXIMUM: f64 = 1000.0;

/// The largest whole number an f64 holds exactly every f64 below it represents exactly.
const MAXIMUM_EXACT_WHOLE: f64 = 9_007_199_254_740_991.0;

/// The longest time a K351 setting names in hours: one year.
const HOURS_MAXIMUM: f64 = 8760.0;

/// The most battle points a bonus may give at once: a sanity bound.
const POINTS_MAXIMUM: f64 = 1_000_000.0;

/// The highest clan grade a rule may name: a sanity bound far above the client's grades.
const GRADE_MAXIMUM: f64 = 100.0;

/// The slots the Clan Bank's container holds (`ro_db::CLAN_BANK_CONTAINER`).
const CLAN_BANK_SLOTS_MAXIMUM: f64 = 256.0;

/// The highest level a rule may name: a sanity bound far above the level cap.
const LEVEL_MAXIMUM: f64 = 1000.0;

/// The highest zone number.
const ZONE_MAXIMUM: f64 = 65_535.0;

/// The highest channel number.
const CHANNEL_MAXIMUM: f64 = 65_535.0;

/// The most open orders a premium may allow: a sanity bound.
const LIMIT_MAXIMUM: f64 = 1000.0;

/// The last day a month of points may start on: every month has it.
const RESET_DAY_MAXIMUM: f64 = 28.0;

/// The most action points a clan boss threshold may ask: a sanity bound (a clan's points are an `i64`, a month of
/// them stays far below it).
const ACTION_POINTS_MAXIMUM: f64 = 1_000_000_000.0;
