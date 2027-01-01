//! Unit tests of the mechanic settings: the keys, the typed accessors and the refused rows.

use super::*;

fn row(key: &str, value: &str, unit: Option<&str>, status: &str) -> MechanicRow {
    MechanicRow {
        key: key.to_owned(),
        value: value.to_owned(),
        unit: unit.map(str::to_owned),
        status: status.to_owned(),
    }
}

fn seeded() -> Vec<MechanicRow> {
    vec![
        row("CombatRecentDamageWindowMs", "3000", Some("ms"), "verified"),
        row("ChannelChangeCombatWindowMs", "3000", Some("ms"), "guessed"),
        row("GoldCarryCap", "2100000000", Some("gold"), "guessed"),
        row("LevelCap", "85", None, "verified"),
        row("SpawnFirstDelayMs", "15000", Some("ms"), "verified"),
        row("BossUpperChannelFrom", "3", Some("count"), "verified"),
        row("BossUpperChannelRollMax", "100", Some("count"), "verified"),
        row("BossUpperChannelPassMax", "10", Some("count"), "verified"),
        row("NpcMoveBroadcastIntervalMs", "200", Some("ms"), "guessed"),
        row("AiScanIntervalMs", "300", Some("ms"), "guessed"),
        row("AiKeepHarderHitPercent", "50", Some("percent"), "guessed"),
        row(
            "AiKeepFartherStrikerPercent",
            "80",
            Some("percent"),
            "guessed",
        ),
        row(
            "AiKeepLowerDefencePercent",
            "95",
            Some("percent"),
            "guessed",
        ),
        row("AiLeashCm", "8000", Some("cm"), "guessed"),
        row("AiActivityMarginCm", "4800", Some("cm"), "guessed"),
        row("NpcInteractionRangeCm", "1100", Some("cm"), "guessed"),
        row("ExternalTitleBonusesOn", "1", Some("count"), "guessed"),
        row("GmBasicAttackDamage", "32500", Some("count"), "guessed"),
        row("MagicDamageFormula", "1", Some("count"), "guessed"),
        row("RogueType2SkillVariant", "2", Some("count"), "guessed"),
        row("DamageSpreadFactor", "0.2", Some("factor"), "guessed"),
        row("ReducedSpreadFactor", "0.15", Some("factor"), "guessed"),
        row("ArrowCriticalMinFactor", "0.2", Some("factor"), "guessed"),
        row("ArrowCriticalMaxFactor", "0.3", Some("factor"), "guessed"),
        row("DungeonMonsterBonusOn", "1", Some("count"), "guessed"),
        row("ChanceDamageBonusOn", "1", Some("count"), "guessed"),
        row("MonsterWeaponMitigationOn", "1", Some("count"), "guessed"),
        row("RuneCriticalCooldownMs", "30000", Some("ms"), "guessed"),
        row("ItemTriggerCooldownMs", "45000", Some("ms"), "guessed"),
        row("ItemTriggerSpellCountOn", "1", Some("count"), "guessed"),
        row("RuneCriticalBonusPercent", "25", Some("percent"), "guessed"),
        row("PriestTargetBonusOn", "1", Some("count"), "guessed"),
        row("PriestTargetIntThreshold", "150", Some("count"), "guessed"),
        row("PriestTargetBonusPercent", "10", Some("percent"), "guessed"),
        row("SpecialDamageModeDamage", "10", Some("count"), "guessed"),
        row("ManaBurnCap", "2000", Some("count"), "guessed"),
        row("SpecialDamageMode", "0", Some("count"), "guessed"),
        row("SpecialDamageModeKind", "0", Some("count"), "guessed"),
        row(
            "ArrowCriticalChancePercent",
            "0",
            Some("percent"),
            "guessed",
        ),
        row("Type1SpreadOff", "0", Some("count"), "guessed"),
        row("Type2SpreadOff", "0", Some("count"), "guessed"),
        row("AttackTriggerHookOff", "0", Some("count"), "guessed"),
        row("DefendTriggerHookOff", "0", Some("count"), "guessed"),
        row("PassiveReductionsOff", "0", Some("count"), "guessed"),
        row("SwingIntervalToleranceMs", "100", Some("ms"), "guessed"),
        row("MonsterHitAttackFactor", "200", Some("count"), "guessed"),
        row("MonsterHitDefenceOffset", "240", Some("count"), "guessed"),
        row("MonsterHitBaseFactor", "0.85", Some("factor"), "guessed"),
        row("MonsterHitSpreadFactor", "0.3", Some("factor"), "observed"),
        row("MonsterHitGreatPercent", "150", Some("percent"), "observed"),
        row("MonsterHitMinimumDamage", "1", Some("count"), "guessed"),
        row("DeathExpLossPercent", "4", Some("percent"), "observed"),
        row("SameVictimKillLimit", "50", Some("count"), "guessed"),
        row("CastAnchorToleranceCm", "30", Some("cm"), "guessed"),
        row("CastTimeLenientPercent", "50", Some("percent"), "guessed"),
        row("CastOpenTimeoutExtraMs", "5000", Some("ms"), "guessed"),
        row("CooldownGracePercent", "10", Some("percent"), "guessed"),
        row("CastLandingRangeFactor", "2", Some("factor"), "guessed"),
        row("CastGroundSlackCm", "2400", Some("cm"), "guessed"),
        row("DotStepMs", "2000", Some("ms"), "guessed"),
        row("ArrowReachCm", "5500", Some("cm"), "guessed"),
        row("FlySkillCooldownOn", "1", Some("count"), "guessed"),
        row("CastBarFromCastTime", "10", Some("count"), "guessed"),
        row(
            "MagicDamageCharismaDivisor",
            "102.5",
            Some("factor"),
            "guessed",
        ),
        row("MagicDamageCoefficient", "485", Some("count"), "guessed"),
        row("MagicDamageResistOffset", "510", Some("count"), "guessed"),
        row("MagicDamageSpreadFactor", "0.1", Some("factor"), "guessed"),
        row("MagicDamageBaseFactor", "0.85", Some("factor"), "guessed"),
        row("MagicDamagePlayerDivisor", "3", Some("count"), "guessed"),
        row("MagicDamageWarriorDivisor", "2", Some("count"), "guessed"),
        row("MagicDamageCap", "32000", Some("count"), "guessed"),
        row("MagicDamageAttackDivisor", "5", Some("count"), "guessed"),
        row("MagicDamageHitFactor", "2", Some("count"), "guessed"),
        row("MagicDamageDefenceOffset", "240", Some("count"), "guessed"),
        row("MagicDamageApDivisor", "80", Some("count"), "guessed"),
        row("LootOwnershipMs", "30000", Some("ms"), "guessed"),
        row("LootBoxLifeMs", "30000", Some("ms"), "observed"),
        row("LootSoloGroupKeyBase", "255", Some("count"), "guessed"),
        row("LootPartyCoinFactor", "0.3", Some("factor"), "guessed"),
        row("LootDropRateBonusOn", "1", Some("count"), "guessed"),
        row("LootGoldMode", "3", Some("count"), "guessed"),
        row("LootBoxTypeLowRollMax", "2000", Some("count"), "guessed"),
        row(
            "LootBoxTypeMiddleRollSpan",
            "4000",
            Some("count"),
            "guessed",
        ),
        row("LootPremiumOnlyGateOn", "1", Some("count"), "guessed"),
        row("LootPlayerCounterGate", "36000", Some("count"), "guessed"),
        row("LootBoxDropTypeOn", "0", Some("count"), "guessed"),
        row("LootPartyDropAverageOn", "0", Some("count"), "guessed"),
        row("LootDropEventPercent", "0", Some("percent"), "guessed"),
        row("LootStopFlags", "0", Some("count"), "guessed"),
        row("LootRangeCm", "1100", Some("cm"), "guessed"),
        row("FreezeMinMs", "1000", Some("ms"), "guessed"),
        row("FreezeMaxMs", "5000", Some("ms"), "guessed"),
        row("RegenIntervalMs", "5000", Some("ms"), "observed"),
        row("HpRegenProcOn", "1", Some("count"), "guessed"),
        row("MpRegenProcOn", "1", Some("count"), "guessed"),
        row("LowHp10TriggerOn", "1", Some("count"), "guessed"),
        row("LowHp20TriggerOn", "1", Some("count"), "guessed"),
        row("LowHp20TriggerChance", "5000", Some("count"), "guessed"),
        row("LowHp10TriggerChance", "10000", Some("count"), "guessed"),
        row("MonsterRegenIntervalMs", "9000", Some("ms"), "guessed"),
        row("MonsterRegenPercent", "5", Some("percent"), "observed"),
        row(
            "RewindableUpgradeRateBonusOn",
            "1",
            Some("count"),
            "guessed",
        ),
        row("RewindablePassCouponOn", "1", Some("count"), "guessed"),
        row("HelperFreeDailyMinutes", "0", Some("count"), "verified"),
        row("JobChangeCooldownMs", "60000", Some("ms"), "guessed"),
        row("JobChangeMinimumLevel", "1", Some("count"), "guessed"),
        row("PremiumSwitchCooldownMs", "60000", Some("ms"), "guessed"),
        row("BattlePoints100Price", "100000", Some("gold"), "guessed"),
        row("BattlePoints250Price", "400000", Some("gold"), "guessed"),
        row("BattlePoints500Price", "1000000", Some("gold"), "guessed"),
        row("MonsterAreaHitDelayMs", "1000", Some("ms"), "observed"),
        row("MonsterAreaWarningMs", "3000", Some("ms"), "guessed"),
        row("MonsterThrowDelayMs", "450", Some("ms"), "observed"),
        row("MonsterTurnWaitPercent", "100", Some("percent"), "guessed"),
        row("MonsterRandomAreaIntervalMs", "2500", Some("ms"), "guessed"),
        row("ClanBuildingCostVersion", "1", Some("count"), "guessed"),
        row("ClanPremiumCash", "10000", Some("count"), "observed"),
        row("ClanPremiumHours", "720", Some("count"), "observed"),
        row(
            "ClanPremiumExperiencePercent",
            "20",
            Some("percent"),
            "observed",
        ),
        row("ClanPremiumGoldPercent", "5", Some("percent"), "observed"),
        row("ClanPremiumBattlePoints", "5", Some("count"), "observed"),
        row("ClanRefundPercent", "50", Some("percent"), "guessed"),
        row("ClanBankGrade", "3", Some("count"), "guessed"),
        row("ClanBankSlots", "160", Some("count"), "observed"),
        row("MarketTaxPercent", "3", Some("percent"), "observed"),
        row("MarketMerchantTaxPercent", "2", Some("percent"), "observed"),
        row(
            "MarketRoomMerchantTaxPercent",
            "3",
            Some("percent"),
            "observed",
        ),
        row("MarketTotalMax", "2100000000", Some("gold"), "observed"),
        row("MarketSellerLevelMin", "40", Some("count"), "observed"),
        row("MarketOrderHours", "24", Some("count"), "observed"),
        row("MarketOrderLongHours", "48", Some("count"), "observed"),
        row("MarketZone", "7000", Some("count"), "observed"),
        row("MarketClosedChannel", "10", Some("count"), "observed"),
        row("MarketSalesLimitNone", "8", Some("count"), "guessed"),
        row("MarketSalesLimitElite", "8", Some("count"), "observed"),
        row("MarketSalesLimitRoyal", "12", Some("count"), "guessed"),
        row("MarketSalesLimitFarm", "16", Some("count"), "observed"),
        row("MarketSalesLimitCraft", "20", Some("count"), "observed"),
        row("MarketSalesLimitComplete", "15", Some("count"), "observed"),
        row("MarketBuyLimitNone", "0", Some("count"), "guessed"),
        row("MarketBuyLimitElite", "0", Some("count"), "observed"),
        row("MarketBuyLimitRoyal", "12", Some("count"), "guessed"),
        row("MarketBuyLimitFarm", "16", Some("count"), "observed"),
        row("MarketBuyLimitCraft", "16", Some("count"), "observed"),
        row("MarketBuyLimitComplete", "15", Some("count"), "guessed"),
        row("SeasonResetDayOfMonth", "1", Some("count"), "observed"),
        row(
            "ClanBossTopLevelActionPoints",
            "10000",
            Some("count"),
            "guessed",
        ),
    ]
}

#[test]
fn every_key_round_trips_its_name() {
    for key in MechanicKey::ALL {
        assert_eq!(MechanicKey::parse(key.name()), Some(key));
        assert_eq!(MechanicKey::ALL.get(key.index()), Some(&key));
    }
    assert_eq!(MechanicKey::parse("levelcap"), None);
}

/// K374 (4), P8-N4-1: the shared setting `CraftingRecipeListServer` is gone (content 0554); the recipe list
/// follows the server's own number or its `game.game_server.crafting_recipe_list`. The code does not know
/// the key, and a row of it, as a database without content 0554 holds, stops the load.
#[test]
fn the_shared_recipe_list_setting_is_gone() {
    const GONE: &str = "CraftingRecipeListServer";
    assert_eq!(MechanicKey::parse(GONE), None);
    assert!(MechanicKey::ALL.iter().all(|key| key.name() != GONE));
    // Vacuum guard: the seeded rows load without it.
    let mut rows = seeded();
    assert!(MechanicSettings::from_rows(&rows).is_ok());
    rows.push(row(GONE, "1", Some("count"), "verified"));
    assert_eq!(
        MechanicSettings::from_rows(&rows).unwrap_err(),
        (GONE.to_owned(), MechanicProblem::Unknown)
    );
}

#[test]
fn typed_accessors_read_the_seeded_values() {
    let settings = MechanicSettings::from_rows(&seeded()).unwrap();
    assert_eq!(settings.ms(MsKey::CombatRecentDamageWindowMs), 3000);
    assert_eq!(settings.ms(MsKey::ChannelChangeCombatWindowMs), 3000);
    assert_eq!(settings.gold_carry_cap(), Gold(2_100_000_000));
    assert_eq!(settings.gold(GoldKey::BattlePoints100Price), Gold(100_000));
    assert_eq!(settings.gold(GoldKey::BattlePoints250Price), Gold(400_000));
    assert_eq!(
        settings.gold(GoldKey::BattlePoints500Price),
        Gold(1_000_000)
    );
    assert_eq!(settings.count(CountKey::LevelCap), 85);
    assert_eq!(settings.ms(MsKey::SpawnFirstDelayMs), 15_000);
    assert_eq!(settings.count(CountKey::BossUpperChannelFrom), 3);
    assert_eq!(settings.count(CountKey::BossUpperChannelRollMax), 100);
    assert_eq!(settings.count(CountKey::BossUpperChannelPassMax), 10);
    assert_eq!(settings.ms(MsKey::NpcMoveBroadcastIntervalMs), 200);
    assert_eq!(settings.ms(MsKey::AiScanIntervalMs), 300);
    assert_eq!(settings.percent(PercentKey::AiKeepHarderHitPercent), 50);
    assert_eq!(
        settings.percent(PercentKey::AiKeepFartherStrikerPercent),
        80
    );
    assert_eq!(settings.percent(PercentKey::AiKeepLowerDefencePercent), 95);
    assert_eq!(settings.cm(CmKey::AiLeashCm), 8000);
    assert_eq!(settings.cm(CmKey::AiActivityMarginCm), 4800);
    assert_eq!(settings.cm(CmKey::NpcInteractionRangeCm), 1100);
    assert_eq!(settings.count(CountKey::ExternalTitleBonusesOn), 1);
    assert_eq!(settings.percent(PercentKey::DeathExpLossPercent), 4);
    assert_eq!(
        settings.get(MechanicKey::DeathExpLossPercent).status,
        ValueStatus::Observed
    );
    assert_eq!(settings.count(CountKey::SameVictimKillLimit), 50);
    assert_eq!(
        settings.get(MechanicKey::CombatRecentDamageWindowMs).status,
        ValueStatus::Verified
    );
    assert_eq!(settings.len(), MechanicKey::ALL.len());
}

#[test]
fn a_fraction_in_a_whole_number_key_is_refused() {
    let mut rows = seeded();
    rows[3] = row("LevelCap", "85.5", None, "verified");
    let (key, problem) = MechanicSettings::from_rows(&rows).unwrap_err();
    assert_eq!(key, "LevelCap");
    assert!(
        matches!(problem, MechanicProblem::NotANumber { .. }),
        "{problem}"
    );
    rows[3] = row("LevelCap", "85.000", None, "verified");
    assert!(MechanicSettings::from_rows(&rows).is_ok());
}

#[test]
fn a_wrong_unit_is_refused() {
    let mut rows = seeded();
    rows[0] = row("CombatRecentDamageWindowMs", "3000", Some("cm"), "verified");
    let (_, problem) = MechanicSettings::from_rows(&rows).unwrap_err();
    assert!(
        matches!(problem, MechanicProblem::WrongUnit { .. }),
        "{problem}"
    );
    // NULL is a dimensionless count only.
    rows[0] = row("CombatRecentDamageWindowMs", "3000", None, "verified");
    assert!(MechanicSettings::from_rows(&rows).is_err());
}

#[test]
fn whole_numbers_are_read_exactly() {
    assert_eq!(whole_number("2100000000"), Some(2_100_000_000));
    assert_eq!(whole_number("3000.00"), Some(3000));
    assert_eq!(whole_number("0.5"), None);
    assert_eq!(whole_number("x"), None);
}
