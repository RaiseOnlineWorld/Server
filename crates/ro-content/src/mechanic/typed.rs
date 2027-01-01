//! The typed keys: one enum per unit, each converting into its [`MechanicKey`].

use super::MechanicKey;

/// A key whose unit is milliseconds.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MsKey {
    /// [`MechanicKey::CombatRecentDamageWindowMs`].
    CombatRecentDamageWindowMs,
    /// [`MechanicKey::ChannelChangeCombatWindowMs`].
    ChannelChangeCombatWindowMs,
    /// [`MechanicKey::SpawnFirstDelayMs`].
    SpawnFirstDelayMs,
    /// [`MechanicKey::NpcMoveBroadcastIntervalMs`].
    NpcMoveBroadcastIntervalMs,
    /// [`MechanicKey::AiScanIntervalMs`].
    AiScanIntervalMs,
    /// [`MechanicKey::RuneCriticalCooldownMs`].
    RuneCriticalCooldownMs,
    /// [`MechanicKey::ItemTriggerCooldownMs`].
    ItemTriggerCooldownMs,
    /// [`MechanicKey::SwingIntervalToleranceMs`].
    SwingIntervalToleranceMs,
    /// [`MechanicKey::CastOpenTimeoutExtraMs`].
    CastOpenTimeoutExtraMs,
    /// [`MechanicKey::DotStepMs`].
    DotStepMs,
    /// [`MechanicKey::LootOwnershipMs`].
    LootOwnershipMs,
    /// [`MechanicKey::LootBoxLifeMs`].
    LootBoxLifeMs,
    /// [`MechanicKey::FreezeMinMs`].
    FreezeMinMs,
    /// [`MechanicKey::FreezeMaxMs`].
    FreezeMaxMs,
    /// [`MechanicKey::RegenIntervalMs`].
    RegenIntervalMs,
    /// [`MechanicKey::MonsterRegenIntervalMs`].
    MonsterRegenIntervalMs,
    /// [`MechanicKey::JobChangeCooldownMs`].
    JobChangeCooldownMs,
    /// [`MechanicKey::PremiumSwitchCooldownMs`].
    PremiumSwitchCooldownMs,
    /// [`MechanicKey::MonsterAreaHitDelayMs`].
    MonsterAreaHitDelayMs,
    /// [`MechanicKey::MonsterThrowDelayMs`].
    MonsterThrowDelayMs,
    /// [`MechanicKey::MonsterAreaWarningMs`].
    MonsterAreaWarningMs,
    /// [`MechanicKey::MonsterRandomAreaIntervalMs`].
    MonsterRandomAreaIntervalMs,
}

impl From<MsKey> for MechanicKey {
    fn from(key: MsKey) -> Self {
        match key {
            MsKey::CombatRecentDamageWindowMs => Self::CombatRecentDamageWindowMs,
            MsKey::ChannelChangeCombatWindowMs => Self::ChannelChangeCombatWindowMs,
            MsKey::SpawnFirstDelayMs => Self::SpawnFirstDelayMs,
            MsKey::NpcMoveBroadcastIntervalMs => Self::NpcMoveBroadcastIntervalMs,
            MsKey::AiScanIntervalMs => Self::AiScanIntervalMs,
            MsKey::RuneCriticalCooldownMs => Self::RuneCriticalCooldownMs,
            MsKey::ItemTriggerCooldownMs => Self::ItemTriggerCooldownMs,
            MsKey::SwingIntervalToleranceMs => Self::SwingIntervalToleranceMs,
            MsKey::CastOpenTimeoutExtraMs => Self::CastOpenTimeoutExtraMs,
            MsKey::DotStepMs => Self::DotStepMs,
            MsKey::LootOwnershipMs => Self::LootOwnershipMs,
            MsKey::LootBoxLifeMs => Self::LootBoxLifeMs,
            MsKey::FreezeMinMs => Self::FreezeMinMs,
            MsKey::FreezeMaxMs => Self::FreezeMaxMs,
            MsKey::RegenIntervalMs => Self::RegenIntervalMs,
            MsKey::MonsterRegenIntervalMs => Self::MonsterRegenIntervalMs,
            MsKey::JobChangeCooldownMs => Self::JobChangeCooldownMs,
            MsKey::PremiumSwitchCooldownMs => Self::PremiumSwitchCooldownMs,
            MsKey::MonsterAreaHitDelayMs => Self::MonsterAreaHitDelayMs,
            MsKey::MonsterThrowDelayMs => Self::MonsterThrowDelayMs,
            MsKey::MonsterAreaWarningMs => Self::MonsterAreaWarningMs,
            MsKey::MonsterRandomAreaIntervalMs => Self::MonsterRandomAreaIntervalMs,
        }
    }
}

/// A key whose unit is centimetres.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CmKey {
    /// [`MechanicKey::AiLeashCm`].
    AiLeashCm,
    /// [`MechanicKey::AiActivityMarginCm`].
    AiActivityMarginCm,
    /// [`MechanicKey::NpcInteractionRangeCm`].
    NpcInteractionRangeCm,
    /// [`MechanicKey::CastAnchorToleranceCm`].
    CastAnchorToleranceCm,
    /// [`MechanicKey::CastGroundSlackCm`].
    CastGroundSlackCm,
    /// [`MechanicKey::ArrowReachCm`].
    ArrowReachCm,
    /// [`MechanicKey::LootRangeCm`].
    LootRangeCm,
}

impl From<CmKey> for MechanicKey {
    fn from(key: CmKey) -> Self {
        match key {
            CmKey::AiLeashCm => Self::AiLeashCm,
            CmKey::AiActivityMarginCm => Self::AiActivityMarginCm,
            CmKey::NpcInteractionRangeCm => Self::NpcInteractionRangeCm,
            CmKey::CastAnchorToleranceCm => Self::CastAnchorToleranceCm,
            CmKey::CastGroundSlackCm => Self::CastGroundSlackCm,
            CmKey::ArrowReachCm => Self::ArrowReachCm,
            CmKey::LootRangeCm => Self::LootRangeCm,
        }
    }
}

/// A key whose unit is a dimensionless whole number.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CountKey {
    /// [`MechanicKey::LevelCap`].
    LevelCap,
    /// [`MechanicKey::BossUpperChannelFrom`].
    BossUpperChannelFrom,
    /// [`MechanicKey::BossUpperChannelRollMax`].
    BossUpperChannelRollMax,
    /// [`MechanicKey::BossUpperChannelPassMax`].
    BossUpperChannelPassMax,
    /// [`MechanicKey::ExternalTitleBonusesOn`].
    ExternalTitleBonusesOn,
    /// [`MechanicKey::GmBasicAttackDamage`].
    GmBasicAttackDamage,
    /// [`MechanicKey::MagicDamageFormula`].
    MagicDamageFormula,
    /// [`MechanicKey::RogueType2SkillVariant`].
    RogueType2SkillVariant,
    /// [`MechanicKey::DungeonMonsterBonusOn`].
    DungeonMonsterBonusOn,
    /// [`MechanicKey::ChanceDamageBonusOn`].
    ChanceDamageBonusOn,
    /// [`MechanicKey::MonsterWeaponMitigationOn`].
    MonsterWeaponMitigationOn,
    /// [`MechanicKey::ItemTriggerSpellCountOn`].
    ItemTriggerSpellCountOn,
    /// [`MechanicKey::PriestTargetBonusOn`].
    PriestTargetBonusOn,
    /// [`MechanicKey::PriestTargetIntThreshold`].
    PriestTargetIntThreshold,
    /// [`MechanicKey::SpecialDamageModeDamage`].
    SpecialDamageModeDamage,
    /// [`MechanicKey::ManaBurnCap`].
    ManaBurnCap,
    /// [`MechanicKey::SpecialDamageMode`].
    SpecialDamageMode,
    /// [`MechanicKey::SpecialDamageModeKind`].
    SpecialDamageModeKind,
    /// [`MechanicKey::Type1SpreadOff`].
    Type1SpreadOff,
    /// [`MechanicKey::Type2SpreadOff`].
    Type2SpreadOff,
    /// [`MechanicKey::AttackTriggerHookOff`].
    AttackTriggerHookOff,
    /// [`MechanicKey::DefendTriggerHookOff`].
    DefendTriggerHookOff,
    /// [`MechanicKey::PassiveReductionsOff`].
    PassiveReductionsOff,
    /// [`MechanicKey::MonsterHitAttackFactor`].
    MonsterHitAttackFactor,
    /// [`MechanicKey::MonsterHitDefenceOffset`].
    MonsterHitDefenceOffset,
    /// [`MechanicKey::MonsterHitMinimumDamage`].
    MonsterHitMinimumDamage,
    /// [`MechanicKey::SameVictimKillLimit`].
    SameVictimKillLimit,
    /// [`MechanicKey::FlySkillCooldownOn`].
    FlySkillCooldownOn,
    /// [`MechanicKey::CastBarFromCastTime`].
    CastBarFromCastTime,
    /// [`MechanicKey::MagicDamageCoefficient`].
    MagicDamageCoefficient,
    /// [`MechanicKey::MagicDamageResistOffset`].
    MagicDamageResistOffset,
    /// [`MechanicKey::MagicDamagePlayerDivisor`].
    MagicDamagePlayerDivisor,
    /// [`MechanicKey::MagicDamageWarriorDivisor`].
    MagicDamageWarriorDivisor,
    /// [`MechanicKey::MagicDamageCap`].
    MagicDamageCap,
    /// [`MechanicKey::MagicDamageAttackDivisor`].
    MagicDamageAttackDivisor,
    /// [`MechanicKey::MagicDamageHitFactor`].
    MagicDamageHitFactor,
    /// [`MechanicKey::MagicDamageDefenceOffset`].
    MagicDamageDefenceOffset,
    /// [`MechanicKey::MagicDamageApDivisor`].
    MagicDamageApDivisor,
    /// [`MechanicKey::LootSoloGroupKeyBase`].
    LootSoloGroupKeyBase,
    /// [`MechanicKey::LootDropRateBonusOn`].
    LootDropRateBonusOn,
    /// [`MechanicKey::LootGoldMode`].
    LootGoldMode,
    /// [`MechanicKey::LootBoxTypeLowRollMax`].
    LootBoxTypeLowRollMax,
    /// [`MechanicKey::LootBoxTypeMiddleRollSpan`].
    LootBoxTypeMiddleRollSpan,
    /// [`MechanicKey::LootPremiumOnlyGateOn`].
    LootPremiumOnlyGateOn,
    /// [`MechanicKey::LootPlayerCounterGate`].
    LootPlayerCounterGate,
    /// [`MechanicKey::LootBoxDropTypeOn`].
    LootBoxDropTypeOn,
    /// [`MechanicKey::LootPartyDropAverageOn`].
    LootPartyDropAverageOn,
    /// [`MechanicKey::LootStopFlags`].
    LootStopFlags,
    /// [`MechanicKey::HpRegenProcOn`].
    HpRegenProcOn,
    /// [`MechanicKey::MpRegenProcOn`].
    MpRegenProcOn,
    /// [`MechanicKey::LowHp10TriggerOn`].
    LowHp10TriggerOn,
    /// [`MechanicKey::LowHp20TriggerOn`].
    LowHp20TriggerOn,
    /// [`MechanicKey::LowHp20TriggerChance`].
    LowHp20TriggerChance,
    /// [`MechanicKey::LowHp10TriggerChance`].
    LowHp10TriggerChance,
    /// [`MechanicKey::RewindableUpgradeRateBonusOn`].
    RewindableUpgradeRateBonusOn,
    /// [`MechanicKey::RewindablePassCouponOn`].
    RewindablePassCouponOn,
    /// [`MechanicKey::HelperFreeDailyMinutes`].
    HelperFreeDailyMinutes,
    /// [`MechanicKey::JobChangeMinimumLevel`].
    JobChangeMinimumLevel,
    /// [`MechanicKey::ClanBuildingCostVersion`].
    ClanBuildingCostVersion,
    /// [`MechanicKey::ClanPremiumCash`].
    ClanPremiumCash,
    /// [`MechanicKey::ClanPremiumHours`].
    ClanPremiumHours,
    /// [`MechanicKey::ClanPremiumBattlePoints`].
    ClanPremiumBattlePoints,
    /// [`MechanicKey::ClanBankGrade`].
    ClanBankGrade,
    /// [`MechanicKey::ClanBankSlots`].
    ClanBankSlots,
    /// [`MechanicKey::MarketSellerLevelMin`].
    MarketSellerLevelMin,
    /// [`MechanicKey::MarketOrderHours`].
    MarketOrderHours,
    /// [`MechanicKey::MarketOrderLongHours`].
    MarketOrderLongHours,
    /// [`MechanicKey::MarketZone`].
    MarketZone,
    /// [`MechanicKey::MarketClosedChannel`].
    MarketClosedChannel,
    /// [`MechanicKey::MarketSalesLimitNone`].
    MarketSalesLimitNone,
    /// [`MechanicKey::MarketSalesLimitElite`].
    MarketSalesLimitElite,
    /// [`MechanicKey::MarketSalesLimitRoyal`].
    MarketSalesLimitRoyal,
    /// [`MechanicKey::MarketSalesLimitFarm`].
    MarketSalesLimitFarm,
    /// [`MechanicKey::MarketSalesLimitCraft`].
    MarketSalesLimitCraft,
    /// [`MechanicKey::MarketSalesLimitComplete`].
    MarketSalesLimitComplete,
    /// [`MechanicKey::MarketBuyLimitNone`].
    MarketBuyLimitNone,
    /// [`MechanicKey::MarketBuyLimitElite`].
    MarketBuyLimitElite,
    /// [`MechanicKey::MarketBuyLimitRoyal`].
    MarketBuyLimitRoyal,
    /// [`MechanicKey::MarketBuyLimitFarm`].
    MarketBuyLimitFarm,
    /// [`MechanicKey::MarketBuyLimitCraft`].
    MarketBuyLimitCraft,
    /// [`MechanicKey::MarketBuyLimitComplete`].
    MarketBuyLimitComplete,
    /// [`MechanicKey::SeasonResetDayOfMonth`].
    SeasonResetDayOfMonth,
    /// [`MechanicKey::ClanBossTopLevelActionPoints`].
    ClanBossTopLevelActionPoints,
}

impl From<CountKey> for MechanicKey {
    fn from(key: CountKey) -> Self {
        match key {
            CountKey::LevelCap => Self::LevelCap,
            CountKey::BossUpperChannelFrom => Self::BossUpperChannelFrom,
            CountKey::BossUpperChannelRollMax => Self::BossUpperChannelRollMax,
            CountKey::BossUpperChannelPassMax => Self::BossUpperChannelPassMax,
            CountKey::ExternalTitleBonusesOn => Self::ExternalTitleBonusesOn,
            CountKey::GmBasicAttackDamage => Self::GmBasicAttackDamage,
            CountKey::MagicDamageFormula => Self::MagicDamageFormula,
            CountKey::RogueType2SkillVariant => Self::RogueType2SkillVariant,
            CountKey::DungeonMonsterBonusOn => Self::DungeonMonsterBonusOn,
            CountKey::ChanceDamageBonusOn => Self::ChanceDamageBonusOn,
            CountKey::MonsterWeaponMitigationOn => Self::MonsterWeaponMitigationOn,
            CountKey::ItemTriggerSpellCountOn => Self::ItemTriggerSpellCountOn,
            CountKey::PriestTargetBonusOn => Self::PriestTargetBonusOn,
            CountKey::PriestTargetIntThreshold => Self::PriestTargetIntThreshold,
            CountKey::SpecialDamageModeDamage => Self::SpecialDamageModeDamage,
            CountKey::ManaBurnCap => Self::ManaBurnCap,
            CountKey::SpecialDamageMode => Self::SpecialDamageMode,
            CountKey::SpecialDamageModeKind => Self::SpecialDamageModeKind,
            CountKey::Type1SpreadOff => Self::Type1SpreadOff,
            CountKey::Type2SpreadOff => Self::Type2SpreadOff,
            CountKey::AttackTriggerHookOff => Self::AttackTriggerHookOff,
            CountKey::DefendTriggerHookOff => Self::DefendTriggerHookOff,
            CountKey::PassiveReductionsOff => Self::PassiveReductionsOff,
            CountKey::MonsterHitAttackFactor => Self::MonsterHitAttackFactor,
            CountKey::MonsterHitDefenceOffset => Self::MonsterHitDefenceOffset,
            CountKey::MonsterHitMinimumDamage => Self::MonsterHitMinimumDamage,
            CountKey::SameVictimKillLimit => Self::SameVictimKillLimit,
            CountKey::FlySkillCooldownOn => Self::FlySkillCooldownOn,
            CountKey::CastBarFromCastTime => Self::CastBarFromCastTime,
            CountKey::MagicDamageCoefficient => Self::MagicDamageCoefficient,
            CountKey::MagicDamageResistOffset => Self::MagicDamageResistOffset,
            CountKey::MagicDamagePlayerDivisor => Self::MagicDamagePlayerDivisor,
            CountKey::MagicDamageWarriorDivisor => Self::MagicDamageWarriorDivisor,
            CountKey::MagicDamageCap => Self::MagicDamageCap,
            CountKey::MagicDamageAttackDivisor => Self::MagicDamageAttackDivisor,
            CountKey::MagicDamageHitFactor => Self::MagicDamageHitFactor,
            CountKey::MagicDamageDefenceOffset => Self::MagicDamageDefenceOffset,
            CountKey::MagicDamageApDivisor => Self::MagicDamageApDivisor,
            CountKey::LootSoloGroupKeyBase => Self::LootSoloGroupKeyBase,
            CountKey::LootDropRateBonusOn => Self::LootDropRateBonusOn,
            CountKey::LootGoldMode => Self::LootGoldMode,
            CountKey::LootBoxTypeLowRollMax => Self::LootBoxTypeLowRollMax,
            CountKey::LootBoxTypeMiddleRollSpan => Self::LootBoxTypeMiddleRollSpan,
            CountKey::LootPremiumOnlyGateOn => Self::LootPremiumOnlyGateOn,
            CountKey::LootPlayerCounterGate => Self::LootPlayerCounterGate,
            CountKey::LootBoxDropTypeOn => Self::LootBoxDropTypeOn,
            CountKey::LootPartyDropAverageOn => Self::LootPartyDropAverageOn,
            CountKey::LootStopFlags => Self::LootStopFlags,
            CountKey::HpRegenProcOn => Self::HpRegenProcOn,
            CountKey::MpRegenProcOn => Self::MpRegenProcOn,
            CountKey::LowHp10TriggerOn => Self::LowHp10TriggerOn,
            CountKey::LowHp20TriggerOn => Self::LowHp20TriggerOn,
            CountKey::LowHp20TriggerChance => Self::LowHp20TriggerChance,
            CountKey::LowHp10TriggerChance => Self::LowHp10TriggerChance,
            CountKey::RewindableUpgradeRateBonusOn => Self::RewindableUpgradeRateBonusOn,
            CountKey::RewindablePassCouponOn => Self::RewindablePassCouponOn,
            CountKey::HelperFreeDailyMinutes => Self::HelperFreeDailyMinutes,
            CountKey::JobChangeMinimumLevel => Self::JobChangeMinimumLevel,
            CountKey::ClanBuildingCostVersion => Self::ClanBuildingCostVersion,
            CountKey::ClanPremiumCash => Self::ClanPremiumCash,
            CountKey::ClanPremiumHours => Self::ClanPremiumHours,
            CountKey::ClanPremiumBattlePoints => Self::ClanPremiumBattlePoints,
            CountKey::ClanBankGrade => Self::ClanBankGrade,
            CountKey::ClanBankSlots => Self::ClanBankSlots,
            CountKey::MarketSellerLevelMin => Self::MarketSellerLevelMin,
            CountKey::MarketOrderHours => Self::MarketOrderHours,
            CountKey::MarketOrderLongHours => Self::MarketOrderLongHours,
            CountKey::MarketZone => Self::MarketZone,
            CountKey::MarketClosedChannel => Self::MarketClosedChannel,
            CountKey::MarketSalesLimitNone => Self::MarketSalesLimitNone,
            CountKey::MarketSalesLimitElite => Self::MarketSalesLimitElite,
            CountKey::MarketSalesLimitRoyal => Self::MarketSalesLimitRoyal,
            CountKey::MarketSalesLimitFarm => Self::MarketSalesLimitFarm,
            CountKey::MarketSalesLimitCraft => Self::MarketSalesLimitCraft,
            CountKey::MarketSalesLimitComplete => Self::MarketSalesLimitComplete,
            CountKey::MarketBuyLimitNone => Self::MarketBuyLimitNone,
            CountKey::MarketBuyLimitElite => Self::MarketBuyLimitElite,
            CountKey::MarketBuyLimitRoyal => Self::MarketBuyLimitRoyal,
            CountKey::MarketBuyLimitFarm => Self::MarketBuyLimitFarm,
            CountKey::MarketBuyLimitCraft => Self::MarketBuyLimitCraft,
            CountKey::MarketBuyLimitComplete => Self::MarketBuyLimitComplete,
            CountKey::SeasonResetDayOfMonth => Self::SeasonResetDayOfMonth,
            CountKey::ClanBossTopLevelActionPoints => Self::ClanBossTopLevelActionPoints,
        }
    }
}

/// A key whose unit is gold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GoldKey {
    /// [`MechanicKey::GoldCarryCap`].
    GoldCarryCap,
    /// [`MechanicKey::BattlePoints100Price`].
    BattlePoints100Price,
    /// [`MechanicKey::BattlePoints250Price`].
    BattlePoints250Price,
    /// [`MechanicKey::BattlePoints500Price`].
    BattlePoints500Price,
    /// [`MechanicKey::MarketTotalMax`].
    MarketTotalMax,
}

impl From<GoldKey> for MechanicKey {
    fn from(key: GoldKey) -> Self {
        match key {
            GoldKey::GoldCarryCap => Self::GoldCarryCap,
            GoldKey::BattlePoints100Price => Self::BattlePoints100Price,
            GoldKey::BattlePoints250Price => Self::BattlePoints250Price,
            GoldKey::BattlePoints500Price => Self::BattlePoints500Price,
            GoldKey::MarketTotalMax => Self::MarketTotalMax,
        }
    }
}

/// A key whose unit is a whole percent.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PercentKey {
    /// [`MechanicKey::AiKeepHarderHitPercent`].
    AiKeepHarderHitPercent,
    /// [`MechanicKey::AiKeepFartherStrikerPercent`].
    AiKeepFartherStrikerPercent,
    /// [`MechanicKey::AiKeepLowerDefencePercent`].
    AiKeepLowerDefencePercent,
    /// [`MechanicKey::RuneCriticalBonusPercent`].
    RuneCriticalBonusPercent,
    /// [`MechanicKey::PriestTargetBonusPercent`].
    PriestTargetBonusPercent,
    /// [`MechanicKey::ArrowCriticalChancePercent`].
    ArrowCriticalChancePercent,
    /// [`MechanicKey::MonsterHitGreatPercent`].
    MonsterHitGreatPercent,
    /// [`MechanicKey::DeathExpLossPercent`].
    DeathExpLossPercent,
    /// [`MechanicKey::CastTimeLenientPercent`].
    CastTimeLenientPercent,
    /// [`MechanicKey::CooldownGracePercent`].
    CooldownGracePercent,
    /// [`MechanicKey::LootDropEventPercent`].
    LootDropEventPercent,
    /// [`MechanicKey::MonsterRegenPercent`].
    MonsterRegenPercent,
    /// [`MechanicKey::MonsterTurnWaitPercent`].
    MonsterTurnWaitPercent,
    /// [`MechanicKey::ClanPremiumExperiencePercent`].
    ClanPremiumExperiencePercent,
    /// [`MechanicKey::ClanPremiumGoldPercent`].
    ClanPremiumGoldPercent,
    /// [`MechanicKey::ClanRefundPercent`].
    ClanRefundPercent,
    /// [`MechanicKey::MarketTaxPercent`].
    MarketTaxPercent,
    /// [`MechanicKey::MarketMerchantTaxPercent`].
    MarketMerchantTaxPercent,
    /// [`MechanicKey::MarketRoomMerchantTaxPercent`].
    MarketRoomMerchantTaxPercent,
}

impl From<PercentKey> for MechanicKey {
    fn from(key: PercentKey) -> Self {
        match key {
            PercentKey::AiKeepHarderHitPercent => Self::AiKeepHarderHitPercent,
            PercentKey::AiKeepFartherStrikerPercent => Self::AiKeepFartherStrikerPercent,
            PercentKey::AiKeepLowerDefencePercent => Self::AiKeepLowerDefencePercent,
            PercentKey::RuneCriticalBonusPercent => Self::RuneCriticalBonusPercent,
            PercentKey::PriestTargetBonusPercent => Self::PriestTargetBonusPercent,
            PercentKey::ArrowCriticalChancePercent => Self::ArrowCriticalChancePercent,
            PercentKey::MonsterHitGreatPercent => Self::MonsterHitGreatPercent,
            PercentKey::DeathExpLossPercent => Self::DeathExpLossPercent,
            PercentKey::CastTimeLenientPercent => Self::CastTimeLenientPercent,
            PercentKey::CooldownGracePercent => Self::CooldownGracePercent,
            PercentKey::LootDropEventPercent => Self::LootDropEventPercent,
            PercentKey::MonsterRegenPercent => Self::MonsterRegenPercent,
            PercentKey::MonsterTurnWaitPercent => Self::MonsterTurnWaitPercent,
            PercentKey::ClanPremiumExperiencePercent => Self::ClanPremiumExperiencePercent,
            PercentKey::ClanPremiumGoldPercent => Self::ClanPremiumGoldPercent,
            PercentKey::ClanRefundPercent => Self::ClanRefundPercent,
            PercentKey::MarketTaxPercent => Self::MarketTaxPercent,
            PercentKey::MarketMerchantTaxPercent => Self::MarketMerchantTaxPercent,
            PercentKey::MarketRoomMerchantTaxPercent => Self::MarketRoomMerchantTaxPercent,
        }
    }
}

/// A key whose unit is a factor.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum FactorKey {
    /// [`MechanicKey::DamageSpreadFactor`].
    DamageSpreadFactor,
    /// [`MechanicKey::ReducedSpreadFactor`].
    ReducedSpreadFactor,
    /// [`MechanicKey::ArrowCriticalMinFactor`].
    ArrowCriticalMinFactor,
    /// [`MechanicKey::ArrowCriticalMaxFactor`].
    ArrowCriticalMaxFactor,
    /// [`MechanicKey::MonsterHitBaseFactor`].
    MonsterHitBaseFactor,
    /// [`MechanicKey::MonsterHitSpreadFactor`].
    MonsterHitSpreadFactor,
    /// [`MechanicKey::CastLandingRangeFactor`].
    CastLandingRangeFactor,
    /// [`MechanicKey::MagicDamageCharismaDivisor`].
    MagicDamageCharismaDivisor,
    /// [`MechanicKey::MagicDamageSpreadFactor`].
    MagicDamageSpreadFactor,
    /// [`MechanicKey::MagicDamageBaseFactor`].
    MagicDamageBaseFactor,
    /// [`MechanicKey::LootPartyCoinFactor`].
    LootPartyCoinFactor,
}

impl From<FactorKey> for MechanicKey {
    fn from(key: FactorKey) -> Self {
        match key {
            FactorKey::DamageSpreadFactor => Self::DamageSpreadFactor,
            FactorKey::ReducedSpreadFactor => Self::ReducedSpreadFactor,
            FactorKey::ArrowCriticalMinFactor => Self::ArrowCriticalMinFactor,
            FactorKey::ArrowCriticalMaxFactor => Self::ArrowCriticalMaxFactor,
            FactorKey::MonsterHitBaseFactor => Self::MonsterHitBaseFactor,
            FactorKey::MonsterHitSpreadFactor => Self::MonsterHitSpreadFactor,
            FactorKey::CastLandingRangeFactor => Self::CastLandingRangeFactor,
            FactorKey::MagicDamageCharismaDivisor => Self::MagicDamageCharismaDivisor,
            FactorKey::MagicDamageSpreadFactor => Self::MagicDamageSpreadFactor,
            FactorKey::MagicDamageBaseFactor => Self::MagicDamageBaseFactor,
            FactorKey::LootPartyCoinFactor => Self::LootPartyCoinFactor,
        }
    }
}
