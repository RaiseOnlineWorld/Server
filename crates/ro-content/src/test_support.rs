//! Building a [`Content`] in memory, without a database (feature `test-support`, off by default), for
//! tests of this and later crates (character creation, the player entity) that need a few chosen rows.
//!
//! The rows are given as the loaded types; [`ContentBuilder::build`] orders them the way the loader's
//! `ORDER BY` does and applies the loader's integrity checks (a class start's zone must be defined, the
//! start-template rules of K101). Like the migration's seed, every creatable pair without a
//! `character_new_value` row gets the empty row ([`CharacterNewValue::empty`]). The magic of a start
//! shortcut is not checked: `Content` holds no magic table (the loader checks it in its query).

use std::collections::BTreeMap;

use ro_protocol::enums::{EExternalBonusTypes, EPlayerRankingGroups};
use ro_util::{ClientBuild, Exp, ItemId, NpcId, ZoneId};

use crate::ai::{AiProfile, AiProfileTable};
use crate::awake::{AwakeRow, AwakeTable};
use crate::channel_rule::{ChannelRule, ChannelRuleTable};
use crate::character::{
    AppearanceList, AppearanceOption, AppearanceTable, AwakeLevel, BonusLimitTable,
    ClassCoefficient, ClassReduceTable, ClassStart, ClassTable, LevelTable, MorphLimit,
    TattooOption,
};
use crate::character_new::{
    CharacterNewItem, CharacterNewShortcut, CharacterNewValue, StartTemplateTable,
    check_start_templates,
};
use crate::chest::{ChestLot, ChestTable};
use crate::clan_building::ClanBuildingTable;
use crate::deathmatch::{DeathmatchRow, DeathmatchTable};
use crate::drop::{
    DropGroupId, DropLimit, DropMember, DropReward, DropSlotDef, DropTables, ItemDropLimits,
    MonsterGroupMember, check_references,
};
use crate::drop_bounds::{
    DropRowKey, DropRowProblem, GROUP_ID_MAXIMUM, MEMBER_AMOUNT_MAXIMUM, is_group_number,
};
use crate::event::dungeon::{DungeonRows, DungeonTable};
use crate::event::{EventRows, EventTable};
use crate::gate::{GateActor, GateTable, TeleportGate};
use crate::item::{ItemBase, ItemDef, ItemTable};
use crate::item_service::{CrossExchangeGroup, ItemChange, ItemRecovery, ItemServiceTable};
use crate::king_title::{KingTitleRow, KingTitleTable};
use crate::load::check_start_zones;
use crate::magic::{MagicBase, MagicSpeedEffect, MagicTable};
use crate::magic_effect::EffectRows;
use crate::magic_trigger::{MagicTrigger, MagicTriggerTable, SkillTreeTable};
use crate::mechanic::{MechanicKey, MechanicRow, MechanicSettings};
use crate::mount::{Mount, MountTable, valid_speed};
use crate::npc::{LevelActor, NpcInitSeed, NpcTable, NpcTemplate};
use crate::npc_stat::{NpcStat, NpcStatTable};
use crate::pet::{Pet, PetTable, valid_radius};
use crate::premium::{PremiumExpBand, PremiumKind, PremiumRow, PremiumTable};
use crate::quest::{QuestCatalog, QuestRows};
use crate::rune_score::{RuneScore, RuneScoreTable};
use crate::set_bonus::{SetBonus, SetBonusTable};
use crate::shop::{SellingGroupId, ShopTable, check_sell_back};
use crate::sign_in::{SignInRows, SignInTable};
use crate::skill_area::{SkillArea, SkillAreaTable};
use crate::spawn::{SpawnPointDef, SpawnTable};
use crate::title_bonus::{BonusClamp, TitleBonus, TitleBonusTable};
use crate::upgrade::{UpgradeRows, UpgradeTable};
use crate::zone::{StartPoint, ZoneDefinition, ZoneLevel, ZoneTable};
use crate::{Content, ContentError, InvalidValue, Race};

mod premiums;
mod quests;
mod rows;

pub use premiums::{
    NO_IMPORTED_NAMES, NO_PREMIUM_OVERRIDES, client_premium_bands, client_premiums,
    server_premium_bands, server_premiums,
};
pub use quests::{bring_quest, kill_quest};

/// The `content.bonus_max_limit` rows of build 2026-12-04 the recalc reads (`(limit_type, value)`): a
/// missing row is a limit of 0 there, so the builder starts with them; a later row of the same id
/// replaces one.
const OFFICIAL_LIMITS: [(i32, i32); 19] = [
    (38, 50),
    (39, 100),
    (40, 60),
    (41, 25),
    (42, 25),
    (43, 40),
    (44, 40),
    (45, 25),
    (46, 25),
    (47, 30),
    (48, 40),
    (49, 10),
    (50, 10),
    (51, 10),
    (52, 10),
    (53, 50),
    (54, 5000),
    (55, 50),
    (56, 300),
];

/// Collects content rows and builds a [`Content`] from them.
#[derive(Debug)]
pub struct ContentBuilder {
    build: ClientBuild,
    class_starts: Vec<ClassStart>,
    class_coefficients: Vec<ClassCoefficient>,
    levels: Vec<(i32, Exp)>,
    awake_levels: Vec<(i32, AwakeLevel)>,
    awake_rows: Vec<(i32, AwakeRow)>,
    professions: crate::profession::ProfessionRows,
    fishing: crate::fishing::FishingTable,
    gathering: crate::gathering::GatheringRows,
    zone_definitions: Vec<ZoneDefinition>,
    channel_rules: Vec<(ZoneId, i32, ChannelRule)>,
    zone_levels: Vec<ZoneLevel>,
    closed_zones: Vec<crate::zone::ClosedZone>,
    start_points: Vec<StartPoint>,
    floor_gates: Vec<crate::FloorGateActor>,
    sublevels: Vec<(String, String)>,
    levels_without_teleport_skills: Vec<String>,
    levels_resetting_position: Vec<String>,
    levels_reviving_in_town_only: Vec<String>,
    gate_actors: Vec<GateActor>,
    teleport_gates: Vec<TeleportGate>,
    npc_templates: Vec<NpcTemplate>,
    level_actors: Vec<(String, LevelActor)>,
    npc_init_seeds: Vec<NpcInitSeed>,
    npc_presentations: Vec<(String, String, crate::NpcPresentation)>,
    items: Vec<ItemDef>,
    item_bases: Vec<ItemBase>,
    cross_exchanges: Vec<CrossExchangeGroup>,
    costume_runes: Vec<crate::CostumeRune>,
    rune_bonuses: Vec<(crate::RuneBonusTable, i32, crate::RuneBonusRow)>,
    item_recoveries: Vec<ItemRecovery>,
    item_changes: Vec<ItemChange>,
    shop_rows: Vec<(SellingGroupId, ItemId, u32)>,
    highest_sell_percent: i32,
    premiums: Vec<(PremiumKind, PremiumRow)>,
    premium_bands: Vec<PremiumExpBand>,
    drop_links: Vec<(NpcId, i32)>,
    drop_slots: Vec<(i32, DropSlotDef)>,
    drop_groups: BTreeMap<DropGroupId, Vec<MonsterGroupMember>>,
    drop_limits: Vec<(ItemId, DropLimit)>,
    chest_lots: Vec<(ItemId, ChestLot)>,
    chest_groups: BTreeMap<DropGroupId, Vec<DropMember>>,
    wheel_chests: Vec<ItemId>,
    appearance_options: Vec<(Race, AppearanceList, AppearanceOption)>,
    tattoos: Vec<(Race, TattooOption)>,
    morph_limits: Vec<(String, MorphLimit)>,
    creator_values: Vec<(String, MorphLimit)>,
    character_new_values: Vec<CharacterNewValue>,
    character_new_items: Vec<CharacterNewItem>,
    character_new_shortcuts: Vec<CharacterNewShortcut>,
    mounts: Vec<Mount>,
    pets: Vec<Pet>,
    magic: Vec<i32>,
    magic_speed_effects: Vec<(i32, MagicSpeedEffect)>,
    magic_bases: Vec<MagicBase>,
    magic_effects: EffectRows,
    magic_triggers: Vec<MagicTrigger>,
    trigger_pool_skills: Vec<(crate::TriggerPoolId, i32, crate::PoolSkill)>,
    skill_areas: Vec<SkillArea>,
    ground: crate::GroundGrids,
    npc_stats: Vec<NpcStat>,
    swing_skills: Vec<(NpcId, crate::SwingSkill)>,
    spawn_points: Vec<SpawnPointDef>,
    spawn_rules: Option<crate::SpawnRules>,
    named_slots: Vec<(String, crate::NamedSlot)>,
    base_actors: Vec<(crate::SpawnPointId, String)>,
    actor_classes: Vec<(crate::SpawnPointId, String)>,
    guard_towers: Vec<(crate::SpawnPointId, crate::GuardTower)>,
    ai_profiles: Vec<(NpcId, AiProfile)>,
    mechanics: Vec<MechanicRow>,
    event_settings: crate::EventSettings,
    class_reduce: Vec<(crate::CharacterClass, i32)>,
    bonus_limits: Vec<(i32, i32)>,
    set_bonuses: Vec<(i32, SetBonus)>,
    extra_set_bonuses: Vec<(i32, SetBonus)>,
    rune_scores: Vec<RuneScore>,
    title_bonuses: Vec<(EPlayerRankingGroups, i32, TitleBonus)>,
    bonus_clamps: Vec<(EExternalBonusTypes, BonusClamp)>,
    king_titles: Vec<KingTitleRow>,
    king_title_bonuses: Vec<(i16, TitleBonus)>,
    rank_rewards: Vec<crate::rank_reward::RankRewardRow>,
    collection_races: crate::collection_race::ScenarioRows,
    upgrades: UpgradeRows,
    anvils: Vec<(String, crate::Anvil)>,
    clan_buildings: crate::clan_building::ClanBuildingRows,
    clan_capes: Vec<(i16, crate::ClanCape)>,
    cash_shop: Vec<crate::CashShopProduct>,
    quests: QuestRows,
    events: EventRows,
    dungeons: DungeonRows,
    sign_ins: SignInRows,
    bingo: crate::bingo::BingoRows,
    lucky_draws: crate::lucky_draw::LuckyDrawTable,
    spin_board: crate::spin_board::SpinBoardTable,
    deathmatch: Vec<DeathmatchRow>,
    quest_areas: Vec<(String, crate::QuestArea)>,
    teleport_blocks: Vec<(String, crate::TeleportBlock)>,
}

/// The bounds of the drop rows' stored numbers that the loaded types do not express (the loader's
/// checks in `load/drops.rs`): a slot's direct item above 1,000,000 or its group inside
/// 1..=1,000,000, a monster group member's amount inside 1..=9999. Slot positions count from 1 in the
/// order given, as the builder keeps it.
fn check_drop_numbers(
    slots: &[(i32, DropSlotDef)],
    groups: &BTreeMap<DropGroupId, Vec<MonsterGroupMember>>,
) -> Result<(), ContentError> {
    let mut positions: BTreeMap<i32, i32> = BTreeMap::new();
    for (table, slot) in slots {
        let position = positions.entry(*table).or_insert(0);
        *position = position.saturating_add(1);
        let row = DropRowKey::Slot {
            drop_table_id: *table,
            slot_number: *position,
        };
        let problem = match slot.reward {
            DropReward::Item(item) if item.0 <= GROUP_ID_MAXIMUM => {
                DropRowProblem::DirectItem(item.0)
            }
            DropReward::Group(group) if !is_group_number(group.0) => {
                DropRowProblem::GroupNumber(group.0)
            }
            _ => continue,
        };
        return Err(ContentError::DropRow { row, problem });
    }
    for (group, members) in groups {
        for m in members {
            let amount = i32::try_from(m.member.amount).unwrap_or(i32::MAX);
            if !(1..=MEMBER_AMOUNT_MAXIMUM).contains(&amount) {
                return Err(ContentError::DropRow {
                    row: DropRowKey::Member {
                        drop_group_id: group.0,
                        member_number: i32::from(m.member_number),
                    },
                    problem: DropRowProblem::Amount(amount),
                });
            }
        }
    }
    Ok(())
}

/// The rows the content migrations seed into `content.mechanic_setting` (0020, 0023, 0024, 0025,
/// 0026, 0027, 0028, 0029, 0030, 0031), as the builder's default.
fn seeded_mechanics() -> Vec<MechanicRow> {
    [
        ("CombatRecentDamageWindowMs", "3000", Some("ms"), "verified"),
        ("ChannelChangeCombatWindowMs", "3000", Some("ms"), "guessed"),
        ("GoldCarryCap", "2100000000", Some("gold"), "guessed"),
        ("LevelCap", "85", None, "verified"),
        ("SpawnFirstDelayMs", "15000", Some("ms"), "verified"),
        ("BossUpperChannelFrom", "3", Some("count"), "verified"),
        ("BossUpperChannelRollMax", "100", Some("count"), "verified"),
        ("BossUpperChannelPassMax", "10", Some("count"), "verified"),
        ("NpcMoveBroadcastIntervalMs", "200", Some("ms"), "guessed"),
        ("AiScanIntervalMs", "300", Some("ms"), "guessed"),
        ("AiKeepHarderHitPercent", "50", Some("percent"), "guessed"),
        (
            "AiKeepFartherStrikerPercent",
            "80",
            Some("percent"),
            "guessed",
        ),
        (
            "AiKeepLowerDefencePercent",
            "95",
            Some("percent"),
            "guessed",
        ),
        ("AiLeashCm", "8000", Some("cm"), "guessed"),
        ("AiActivityMarginCm", "4800", Some("cm"), "guessed"),
        ("NpcInteractionRangeCm", "1100", Some("cm"), "guessed"),
        ("ExternalTitleBonusesOn", "1", Some("count"), "guessed"),
        ("GmBasicAttackDamage", "32500", Some("count"), "guessed"),
        ("MagicDamageFormula", "1", Some("count"), "guessed"),
        ("RogueType2SkillVariant", "2", Some("count"), "guessed"),
        ("DamageSpreadFactor", "0.2", Some("factor"), "guessed"),
        ("ReducedSpreadFactor", "0.15", Some("factor"), "guessed"),
        ("ArrowCriticalMinFactor", "0.2", Some("factor"), "guessed"),
        ("ArrowCriticalMaxFactor", "0.3", Some("factor"), "guessed"),
        ("DungeonMonsterBonusOn", "1", Some("count"), "guessed"),
        ("ChanceDamageBonusOn", "1", Some("count"), "guessed"),
        ("MonsterWeaponMitigationOn", "1", Some("count"), "guessed"),
        ("RuneCriticalCooldownMs", "30000", Some("ms"), "guessed"),
        ("ItemTriggerCooldownMs", "45000", Some("ms"), "guessed"),
        ("ItemTriggerSpellCountOn", "1", Some("count"), "guessed"),
        ("RuneCriticalBonusPercent", "25", Some("percent"), "guessed"),
        ("PriestTargetBonusOn", "1", Some("count"), "guessed"),
        ("PriestTargetIntThreshold", "150", Some("count"), "guessed"),
        ("PriestTargetBonusPercent", "10", Some("percent"), "guessed"),
        ("SpecialDamageModeDamage", "10", Some("count"), "guessed"),
        ("ManaBurnCap", "2000", Some("count"), "guessed"),
        ("SpecialDamageMode", "0", Some("count"), "guessed"),
        ("SpecialDamageModeKind", "0", Some("count"), "guessed"),
        (
            "ArrowCriticalChancePercent",
            "0",
            Some("percent"),
            "guessed",
        ),
        ("Type1SpreadOff", "0", Some("count"), "guessed"),
        ("Type2SpreadOff", "0", Some("count"), "guessed"),
        ("AttackTriggerHookOff", "0", Some("count"), "guessed"),
        ("DefendTriggerHookOff", "0", Some("count"), "guessed"),
        ("PassiveReductionsOff", "0", Some("count"), "guessed"),
        ("SwingIntervalToleranceMs", "100", Some("ms"), "guessed"),
        ("MonsterHitAttackFactor", "200", Some("count"), "guessed"),
        ("MonsterHitDefenceOffset", "240", Some("count"), "guessed"),
        ("MonsterHitBaseFactor", "0.85", Some("factor"), "guessed"),
        ("MonsterHitSpreadFactor", "0.3", Some("factor"), "observed"),
        ("MonsterHitGreatPercent", "150", Some("percent"), "observed"),
        ("MonsterHitMinimumDamage", "1", Some("count"), "guessed"),
        ("DeathExpLossPercent", "4", Some("percent"), "observed"),
        ("SameVictimKillLimit", "50", Some("count"), "guessed"),
        ("CastAnchorToleranceCm", "30", Some("cm"), "guessed"),
        ("CastTimeLenientPercent", "50", Some("percent"), "guessed"),
        ("CastOpenTimeoutExtraMs", "5000", Some("ms"), "guessed"),
        ("CooldownGracePercent", "10", Some("percent"), "guessed"),
        ("CastLandingRangeFactor", "2", Some("factor"), "guessed"),
        ("CastGroundSlackCm", "2400", Some("cm"), "guessed"),
        ("DotStepMs", "2000", Some("ms"), "guessed"),
        ("ArrowReachCm", "5500", Some("cm"), "guessed"),
        ("FlySkillCooldownOn", "1", Some("count"), "guessed"),
        ("CastBarFromCastTime", "10", Some("count"), "guessed"),
        (
            "MagicDamageCharismaDivisor",
            "102.5",
            Some("factor"),
            "guessed",
        ),
        ("MagicDamageCoefficient", "485", Some("count"), "guessed"),
        ("MagicDamageResistOffset", "510", Some("count"), "guessed"),
        ("MagicDamageSpreadFactor", "0.1", Some("factor"), "guessed"),
        ("MagicDamageBaseFactor", "0.85", Some("factor"), "guessed"),
        ("MagicDamagePlayerDivisor", "3", Some("count"), "guessed"),
        ("MagicDamageWarriorDivisor", "2", Some("count"), "guessed"),
        ("MagicDamageCap", "32000", Some("count"), "guessed"),
        ("MagicDamageAttackDivisor", "5", Some("count"), "guessed"),
        ("MagicDamageHitFactor", "2", Some("count"), "guessed"),
        ("MagicDamageDefenceOffset", "240", Some("count"), "guessed"),
        ("MagicDamageApDivisor", "80", Some("count"), "guessed"),
        ("LootOwnershipMs", "30000", Some("ms"), "guessed"),
        ("LootBoxLifeMs", "30000", Some("ms"), "observed"),
        ("LootSoloGroupKeyBase", "255", Some("count"), "guessed"),
        ("LootPartyCoinFactor", "0.3", Some("factor"), "guessed"),
        ("LootDropRateBonusOn", "1", Some("count"), "guessed"),
        ("LootGoldMode", "3", Some("count"), "guessed"),
        ("LootBoxTypeLowRollMax", "2000", Some("count"), "guessed"),
        (
            "LootBoxTypeMiddleRollSpan",
            "4000",
            Some("count"),
            "guessed",
        ),
        ("LootPremiumOnlyGateOn", "1", Some("count"), "guessed"),
        ("LootPlayerCounterGate", "36000", Some("count"), "guessed"),
        ("LootBoxDropTypeOn", "0", Some("count"), "guessed"),
        ("LootPartyDropAverageOn", "0", Some("count"), "guessed"),
        ("LootDropEventPercent", "0", Some("percent"), "guessed"),
        ("LootStopFlags", "0", Some("count"), "guessed"),
        ("LootRangeCm", "1100", Some("cm"), "guessed"),
        ("FreezeMinMs", "1000", Some("ms"), "guessed"),
        ("FreezeMaxMs", "5000", Some("ms"), "guessed"),
        ("RegenIntervalMs", "5000", Some("ms"), "observed"),
        ("HpRegenProcOn", "1", Some("count"), "guessed"),
        ("MpRegenProcOn", "1", Some("count"), "guessed"),
        ("LowHp10TriggerOn", "1", Some("count"), "guessed"),
        ("LowHp20TriggerOn", "1", Some("count"), "guessed"),
        ("LowHp20TriggerChance", "5000", Some("count"), "guessed"),
        ("LowHp10TriggerChance", "10000", Some("count"), "guessed"),
        ("MonsterRegenIntervalMs", "9000", Some("ms"), "guessed"),
        ("MonsterRegenPercent", "5", Some("percent"), "observed"),
        (
            "RewindableUpgradeRateBonusOn",
            "1",
            Some("count"),
            "guessed",
        ),
        ("RewindablePassCouponOn", "1", Some("count"), "guessed"),
        ("HelperFreeDailyMinutes", "0", Some("count"), "verified"),
        ("JobChangeCooldownMs", "60000", Some("ms"), "guessed"),
        ("JobChangeMinimumLevel", "1", Some("count"), "guessed"),
        ("PremiumSwitchCooldownMs", "60000", Some("ms"), "guessed"),
        ("BattlePoints100Price", "100000", Some("gold"), "guessed"),
        ("BattlePoints250Price", "400000", Some("gold"), "guessed"),
        ("BattlePoints500Price", "1000000", Some("gold"), "guessed"),
        ("MonsterAreaHitDelayMs", "1000", Some("ms"), "observed"),
        ("MonsterAreaWarningMs", "3000", Some("ms"), "guessed"),
        ("MonsterThrowDelayMs", "450", Some("ms"), "observed"),
        ("MonsterTurnWaitPercent", "100", Some("percent"), "guessed"),
        ("MonsterRandomAreaIntervalMs", "2500", Some("ms"), "guessed"),
        ("ClanBuildingCostVersion", "1", Some("count"), "guessed"),
        ("ClanPremiumCash", "10000", Some("count"), "observed"),
        ("ClanPremiumHours", "720", Some("count"), "observed"),
        (
            "ClanPremiumExperiencePercent",
            "20",
            Some("percent"),
            "observed",
        ),
        ("ClanPremiumGoldPercent", "5", Some("percent"), "observed"),
        ("ClanPremiumBattlePoints", "5", Some("count"), "observed"),
        ("ClanRefundPercent", "50", Some("percent"), "guessed"),
        ("ClanBankGrade", "3", Some("count"), "guessed"),
        ("ClanBankSlots", "160", Some("count"), "observed"),
        ("MarketTaxPercent", "3", Some("percent"), "observed"),
        ("MarketMerchantTaxPercent", "2", Some("percent"), "observed"),
        (
            "MarketRoomMerchantTaxPercent",
            "3",
            Some("percent"),
            "observed",
        ),
        ("MarketTotalMax", "2100000000", Some("gold"), "observed"),
        ("MarketSellerLevelMin", "40", Some("count"), "observed"),
        ("MarketOrderHours", "24", Some("count"), "observed"),
        ("MarketOrderLongHours", "48", Some("count"), "observed"),
        ("MarketZone", "7000", Some("count"), "observed"),
        ("MarketClosedChannel", "10", Some("count"), "observed"),
        ("MarketSalesLimitNone", "8", Some("count"), "guessed"),
        ("MarketSalesLimitElite", "8", Some("count"), "observed"),
        ("MarketSalesLimitRoyal", "12", Some("count"), "guessed"),
        ("MarketSalesLimitFarm", "16", Some("count"), "observed"),
        ("MarketSalesLimitCraft", "20", Some("count"), "observed"),
        ("MarketSalesLimitComplete", "15", Some("count"), "observed"),
        ("MarketBuyLimitNone", "0", Some("count"), "guessed"),
        ("MarketBuyLimitElite", "0", Some("count"), "observed"),
        ("MarketBuyLimitRoyal", "12", Some("count"), "guessed"),
        ("MarketBuyLimitFarm", "16", Some("count"), "observed"),
        ("MarketBuyLimitCraft", "16", Some("count"), "observed"),
        ("MarketBuyLimitComplete", "15", Some("count"), "guessed"),
        ("SeasonResetDayOfMonth", "1", Some("count"), "observed"),
        (
            "ClanBossTopLevelActionPoints",
            "10000",
            Some("count"),
            "guessed",
        ),
    ]
    .into_iter()
    .map(|(key, value, unit, status)| MechanicRow {
        key: key.to_owned(),
        value: value.to_owned(),
        unit: unit.map(str::to_owned),
        status: status.to_owned(),
    })
    .collect()
}

impl ContentBuilder {
    /// Gives the setting `key`, which the migrations seed, another value.
    #[must_use]
    pub fn mechanic(mut self, key: MechanicKey, value: &str) -> Self {
        for row in self
            .mechanics
            .iter_mut()
            .filter(|row| row.key == key.name())
        {
            value.clone_into(&mut row.value);
        }
        self
    }

    /// An empty builder for content of `build`.
    pub fn new(build: ClientBuild) -> Self {
        Self {
            build,
            class_starts: Vec::new(),
            class_coefficients: Vec::new(),
            levels: Vec::new(),
            awake_levels: Vec::new(),
            awake_rows: Vec::new(),
            professions: crate::profession::ProfessionRows::default(),
            fishing: crate::fishing::FishingTable::default(),
            gathering: crate::gathering::GatheringRows::default(),
            zone_definitions: Vec::new(),
            channel_rules: Vec::new(),
            zone_levels: Vec::new(),
            closed_zones: Vec::new(),
            start_points: Vec::new(),
            floor_gates: Vec::new(),
            sublevels: Vec::new(),
            levels_without_teleport_skills: Vec::new(),
            levels_resetting_position: Vec::new(),
            levels_reviving_in_town_only: Vec::new(),
            gate_actors: Vec::new(),
            teleport_gates: Vec::new(),
            npc_templates: Vec::new(),
            level_actors: Vec::new(),
            npc_init_seeds: Vec::new(),
            npc_presentations: Vec::new(),
            items: Vec::new(),
            item_bases: Vec::new(),
            cross_exchanges: Vec::new(),
            costume_runes: Vec::new(),
            rune_bonuses: Vec::new(),
            item_recoveries: Vec::new(),
            item_changes: Vec::new(),
            shop_rows: Vec::new(),
            highest_sell_percent: 0,
            premiums: Vec::new(),
            premium_bands: Vec::new(),
            drop_links: Vec::new(),
            drop_slots: Vec::new(),
            drop_groups: BTreeMap::new(),
            drop_limits: Vec::new(),
            chest_lots: Vec::new(),
            chest_groups: BTreeMap::new(),
            wheel_chests: Vec::new(),
            appearance_options: Vec::new(),
            tattoos: Vec::new(),
            morph_limits: Vec::new(),
            creator_values: Vec::new(),
            character_new_values: Vec::new(),
            character_new_items: Vec::new(),
            character_new_shortcuts: Vec::new(),
            mounts: Vec::new(),
            pets: Vec::new(),
            magic: Vec::new(),
            magic_speed_effects: Vec::new(),
            magic_bases: Vec::new(),
            magic_effects: EffectRows::default(),
            magic_triggers: Vec::new(),
            trigger_pool_skills: Vec::new(),
            skill_areas: Vec::new(),
            ground: crate::GroundGrids::new(),
            npc_stats: Vec::new(),
            swing_skills: Vec::new(),
            spawn_points: Vec::new(),
            spawn_rules: None,
            named_slots: Vec::new(),
            base_actors: Vec::new(),
            actor_classes: Vec::new(),
            guard_towers: Vec::new(),
            ai_profiles: Vec::new(),
            mechanics: seeded_mechanics(),
            event_settings: crate::EventSettings::seeded(),
            class_reduce: Vec::new(),
            bonus_limits: OFFICIAL_LIMITS.to_vec(),
            set_bonuses: Vec::new(),
            extra_set_bonuses: Vec::new(),
            rune_scores: Vec::new(),
            title_bonuses: Vec::new(),
            bonus_clamps: Vec::new(),
            king_titles: Vec::new(),
            king_title_bonuses: Vec::new(),
            rank_rewards: Vec::new(),
            collection_races: crate::collection_race::ScenarioRows::default(),
            upgrades: UpgradeRows::default(),
            anvils: Vec::new(),
            cash_shop: Vec::new(),
            quests: QuestRows::default(),
            events: EventRows::default(),
            dungeons: DungeonRows::default(),
            sign_ins: SignInRows::default(),
            bingo: crate::bingo::BingoRows::default(),
            lucky_draws: crate::lucky_draw::LuckyDrawTable::default(),
            spin_board: crate::spin_board::SpinBoardTable::default(),
            deathmatch: Vec::new(),
            quest_areas: Vec::new(),
            teleport_blocks: Vec::new(),
            clan_buildings: crate::clan_building::ClanBuildingRows::default(),
            clan_capes: Vec::new(),
        }
    }

    /// The content, ordered like the loader's queries; fails like the loader if a class start names a
    /// zone without definition ([`ContentError::UnknownStartZone`]), a start-template row breaks its
    /// rules ([`ContentError::StartTemplate`]), a mount speed or a pet radius is not finite and above zero
    /// ([`ContentError::InvalidValue`]), a gate does not resolve ([`ContentError::Gate`]), or a drop
    /// row breaks a bound of the loader ([`ContentError::DropRow`]: a monster linked to another drop
    /// table, a thirteenth slot, a direct item at or below 1,000,000, a group outside
    /// 1..=1,000,000, a member amount outside 1..=9999, a member condition naming no zone). The other
    /// bounds the loader checks on the stored numbers (the `u16` chance, the `u8`/`u32` conditions)
    /// are expressed by the loaded types here.
    pub fn build(mut self) -> Result<Content, ContentError> {
        check_drop_numbers(&self.drop_slots, &self.drop_groups)?;
        if let Some(bad) = self.mounts.iter().find(|m| !valid_speed(m.speed_cm_per_s)) {
            return Err(ContentError::InvalidValue {
                table: "mount",
                column: "speed",
                value: InvalidValue::Text(bad.speed_cm_per_s.to_string()),
            });
        }
        if let Some(bad) = self.pets.iter().find(|p| !valid_radius(p.loot_radius_cm)) {
            return Err(ContentError::InvalidValue {
                table: "pet",
                column: "loot_radius",
                value: InvalidValue::Text(bad.loot_radius_cm.to_string()),
            });
        }
        self.start_points.sort_by(|a, b| {
            (a.level_path.as_str(), a.actor_name.as_str())
                .cmp(&(b.level_path.as_str(), b.actor_name.as_str()))
        });
        self.zone_levels.sort_by(|a, b| {
            (a.zone_id, a.level_path.as_str()).cmp(&(b.zone_id, b.level_path.as_str()))
        });
        self.appearance_options
            .sort_by_key(|(race, list, option)| (u8::from(*race), *list, option.position));
        self.tattoos
            .sort_by_key(|(race, tattoo)| (u8::from(*race), tattoo.position));
        for values in [&mut self.morph_limits, &mut self.creator_values] {
            values.sort_by(|a, b| {
                (a.0.as_str(), u8::from(a.1.morph_index))
                    .cmp(&(b.0.as_str(), u8::from(b.1.morph_index)))
            });
        }
        for start in &self.class_starts {
            if !self
                .character_new_values
                .iter()
                .any(|v| v.nation == start.nation && v.character_class == start.character_class)
            {
                self.character_new_values.push(CharacterNewValue::empty(
                    start.nation,
                    start.character_class,
                ));
            }
        }
        self.character_new_values
            .sort_by_key(|v| (u8::from(v.nation), u8::from(v.character_class)));
        self.character_new_items.sort_by_key(|i| {
            (
                u8::from(i.nation),
                u8::from(i.character_class),
                u8::from(i.container),
                i.slot_number,
            )
        });
        self.character_new_shortcuts.sort_by_key(|s| {
            (
                u8::from(s.nation),
                u8::from(s.character_class),
                s.bar,
                s.slot,
            )
        });
        let mut level_actors: BTreeMap<String, Vec<LevelActor>> = BTreeMap::new();
        for (level_path, actor) in self.level_actors {
            level_actors.entry(level_path).or_default().push(actor);
        }
        for actors in level_actors.values_mut() {
            actors.sort_by(|a, b| a.actor_name.cmp(&b.actor_name));
        }
        self.gate_actors.sort_by(|a, b| {
            (a.level_path.as_str(), a.actor_name.as_str())
                .cmp(&(b.level_path.as_str(), b.actor_name.as_str()))
        });
        let zones = ZoneTable::new(self.zone_definitions, self.zone_levels, self.start_points)
            .with_closed(self.closed_zones);
        let mut gates = GateTable::new(self.gate_actors, &self.teleport_gates, &zones)?;
        gates.add_floor_gates(self.floor_gates, &self.teleport_gates, &zones)?;
        let premiums = PremiumTable::new(self.premiums, self.premium_bands);
        let highest_sell_percent = self
            .highest_sell_percent
            .max(premiums.highest_sell_percent());
        let items = ItemTable::new(self.items, self.item_bases);
        let upgrades = UpgradeTable::new(self.upgrades, &items)?;
        let npcs = NpcTable::new(self.npc_templates, level_actors, self.npc_init_seeds)
            .with_presentations(self.npc_presentations);
        let quests = QuestCatalog::new(self.quests, &items, &npcs)?;
        let events = EventTable::new(self.events, &items, &zones)?;
        let sign_ins = SignInTable::new(self.sign_ins, &items)?;
        let bingo = crate::bingo::BingoTable::new(self.bingo, &items)?;
        let deathmatch = DeathmatchTable::new(self.deathmatch, &items)?;
        let content = Content {
            classes: ClassTable::new(self.class_starts, self.class_coefficients),
            levels: LevelTable::new(self.levels).with_awake(self.awake_levels),
            awake: AwakeTable::new(self.awake_rows),
            professions: crate::profession::ProfessionTable::new(self.professions),
            fishing: self.fishing,
            gathering: crate::gathering::GatheringTable::new(self.gathering),
            zones,
            channel_rules: ChannelRuleTable::new(self.channel_rules),
            gates,
            npcs,
            items,
            item_services: ItemServiceTable::new(
                self.cross_exchanges,
                self.item_recoveries,
                self.item_changes,
            )?
            .with_costume_runes(self.costume_runes),
            shops: ShopTable::new(self.shop_rows, highest_sell_percent),
            drops: DropTables::new(self.drop_links, self.drop_slots, self.drop_groups)?,
            drop_limits: ItemDropLimits::new(self.drop_limits),
            chests: ChestTable::new(self.chest_lots, self.chest_groups)
                .with_wheel(self.wheel_chests),
            appearance: AppearanceTable::new(
                self.appearance_options,
                self.tattoos,
                self.morph_limits,
                self.creator_values,
            ),
            start_templates: StartTemplateTable::new(
                self.character_new_values,
                self.character_new_items,
                self.character_new_shortcuts,
            ),
            mounts: MountTable::new(self.mounts),
            pets: PetTable::new(self.pets),
            premiums,
            magic: MagicTable::build_with_ids(
                self.magic,
                self.magic_bases,
                &self.magic_effects,
                // The speed effects of the type-4 rows, as the loader derives them.
                self.magic_speed_effects.into_iter().chain(
                    self.magic_effects
                        .buff
                        .iter()
                        .filter(|b| b.movement_speed_percent != crate::magic::SPEED_PERCENT_NEUTRAL)
                        .map(|b| {
                            (
                                b.magic_id.0,
                                MagicSpeedEffect {
                                    duration_seconds: b.duration_seconds,
                                    movement_speed_percent: b.movement_speed_percent,
                                },
                            )
                        })
                        .collect::<Vec<_>>(),
                ),
            ),
            magic_triggers: MagicTriggerTable::new(self.magic_triggers),
            trigger_pools: crate::TriggerPoolTable::new(self.trigger_pool_skills),
            skill_tree: SkillTreeTable::default(),
            npc_stats: NpcStatTable::new(self.npc_stats),
            swing_skills: crate::SwingSkillTable::new(self.swing_skills),
            spawns: {
                let table = SpawnTable::new(self.spawn_points)
                    .with_named_slots(self.named_slots)
                    .with_base_actors(self.base_actors)
                    .with_actor_classes(self.actor_classes)
                    .with_guard_towers(self.guard_towers);
                match self.spawn_rules {
                    Some(rules) => table.with_rules(rules),
                    None => table,
                }
            },
            ai: AiProfileTable::new(self.ai_profiles),
            mechanics: MechanicSettings::from_rows(&self.mechanics)
                .map_err(|(key, problem)| ContentError::MechanicSetting { key, problem })?,
            event_settings: self.event_settings,
            class_reduce: ClassReduceTable::new(self.class_reduce),
            bonus_limits: BonusLimitTable::new(self.bonus_limits),
            set_bonuses: SetBonusTable::new(self.set_bonuses, self.extra_set_bonuses),
            rune_scores: RuneScoreTable::new(self.rune_scores),
            runes: crate::RuneTable::new(self.rune_bonuses, &[])?,
            king_titles: KingTitleTable::new(
                self.king_titles,
                self.king_title_bonuses,
                self.bonus_clamps.iter().copied(),
            )
            .map_err(|(title, problem)| ContentError::KingTitle { title, problem })?,
            rank_rewards: crate::rank_reward::RankRewardTable::new(self.rank_rewards),
            collection_races: crate::collection_race::ScenarioTable::new(self.collection_races),
            title_bonuses: TitleBonusTable::new(self.title_bonuses, self.bonus_clamps),
            upgrades,
            anvils: crate::AnvilTable::new(self.anvils),
            level_rules: crate::LevelRuleTable::new(
                self.sublevels,
                self.levels_without_teleport_skills,
            )
            .with_position_rules(
                self.levels_resetting_position,
                self.levels_reviving_in_town_only,
            ),
            cash_shop: crate::CashShopTable::new(self.cash_shop),
            skill_areas: SkillAreaTable::new(self.skill_areas),
            quests,
            events,
            dungeons: DungeonTable::new(self.dungeons)?,
            sign_ins,
            bingo,
            lucky_draws: self.lucky_draws,
            spin_board: self.spin_board,
            deathmatch,
            quest_areas: crate::QuestAreaTable::new(self.quest_areas),
            teleport_blocks: crate::TeleportBlockTable::new(self.teleport_blocks),
            clan_buildings: ClanBuildingTable::new(self.clan_buildings)?,
            clan_capes: crate::ClanCapeTable::new(self.clan_capes),
            build: self.build,
            ground: self.ground,
            edits: crate::overrides::ApplyReport::default(),
            client_rows: Vec::new(),
        };
        check_start_zones(&content.classes, &content.zones)?;
        check_start_templates(&content.classes, &content.items, &content.start_templates)?;
        check_sell_back(&content.shops, &content.items)?;
        check_references(
            &content.items,
            &content.zones,
            &content.drops,
            &content.drop_limits,
            &content.chests,
        )?;
        Ok(content)
    }
}

#[cfg(test)]
mod tests;
