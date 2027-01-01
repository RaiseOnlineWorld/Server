//! Static content, loaded from the `content` schema at boot (spec 11.1.1, R-ARCH-3).
//!
//! [`load_content`] reads every table in one `REPEATABLE READ` transaction into a [`Content`]; the
//! server shares it read-only through a [`ContentHandle`] (`arc-swap`): an instance takes one
//! [`ContentHandle::snapshot`] at the start of its tick, a reload stores a new `Content` with
//! [`ContentHandle::replace`] and arcs taken before stay valid.
//!
//! Only the columns the server uses are loaded, and none whose meaning is unresolved (R-PROTO-1). A
//! loaded value keeps the status column of its table where the table has one (`stat_status`,
//! `vital_status`, `row_status`) as a [`ValueStatus`], so callers can list the guessed values they use
//! (R-PROTO-10).
#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used, clippy::panic))]

mod ai;
mod anvil;
mod awake;
pub mod bingo;
mod cash_shop;
mod channel_rule;
mod character;
mod character_new;
mod chest;
pub mod clan_building;
mod clan_cape;
pub mod collection_race;
pub mod creation;
pub mod deathmatch;
mod drop;
mod drop_bounds;
mod drop_report;
pub mod event;
pub mod fishing;
mod gap;
mod gate;
pub mod gathering;
pub mod ground;
mod item;
pub mod item_service;
pub mod king_title;
mod level_rule;
mod load;
pub mod lucky_draw;
mod magic;
mod magic_effect;
mod magic_trigger;
mod mechanic;
mod mount;
pub mod navmesh;
mod npc;
mod npc_stat;
pub mod overrides;
mod pet;
pub mod placement;
mod premium;
pub mod profession;
pub mod quest;
mod quest_area;
pub mod rank_reward;
pub mod rune;
mod rune_score;
mod set_bonus;
mod shop;
pub mod sign_in;
mod skill_actor;
mod skill_area;
mod snapshot;
mod spawn;
mod spawn_report;
mod spawn_select;
pub mod spin_board;
pub mod swept_area;
mod swing_skill;
pub mod teleport_block;
#[cfg(feature = "test-support")]
pub mod test_support;
mod title_bonus;
mod trigger_pool;
pub mod upgrade;
mod zone;

use std::fmt;

pub use ai::{
    AggroTrigger, AgreeNumbers, AgreeSpawn, AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack,
    AiCounts, AiProfile, AiProfileTable, BehaviorSpeeds, DamageReaction, EnumBehaviorType,
    EnumIdleType, EnumMessageTag, EnumScanType, GiveUp, GroundMark, GroupSetting, HealthWindow,
    HeldTurn, MAX_STAGE_CASTS, RawAiDelay, RawAiSpeed, SkillWait, TagTrigerGroup, TurnAim,
    TurnCast, Wander,
};
pub use anvil::{Anvil, AnvilTable};
pub use awake::{AwakeBonus, AwakeBonusList, AwakeRequirement, AwakeRow, AwakeTable};
pub use cash_shop::{
    CashShopItem, CashShopLimits, CashShopPremium, CashShopProduct, CashShopProductId,
    CashShopTable,
};
pub use channel_rule::{ChannelRule, ChannelRuleTable};
pub use character::{
    AppearanceList, AppearanceOption, AppearanceTable, AwakeLevel, BonusLimitTable,
    ClassCoefficient, ClassReduceTable, ClassStart, ClassTable, LevelTable, LinearColor,
    MorphLimit, TattooOption,
};
pub use character_new::{
    CharacterNewItem, CharacterNewShortcut, CharacterNewValue, StartTemplate, StartTemplateProblem,
    StartTemplateTable,
};
pub use chest::{ChestChance, ChestLot, ChestTable, EQUAL_OUTCOME_WEIGHT, reward_pieces};
pub use clan_building::{ClanBuildingTable, ClanCostVersion};
pub use clan_cape::{ClanCape, ClanCapeTable};
pub use deathmatch::DeathmatchTable;
pub use drop::{
    BoxMode, DropCoverage, DropGroupId, DropLimit, DropMember, DropRate, DropReward, DropSlotDef,
    DropTableDef, DropTables, Expiration, ItemDropLimits, MemberConditions, MonsterGroupMember,
};
pub use drop_bounds::{
    DROP_ROLL_SCALE, DROP_SLOTS, DropRowKey, DropRowProblem, GROUP_ID_MAXIMUM, GROUP_MEMBER_LIMIT,
    LOTTERY_CELLS, MEMBER_AMOUNT_MAXIMUM, RuneLayout,
};
pub use drop_report::{GroupFill, GroupReport, GroupReportSummary};
pub use event::bonus::{BONUS_PERCENT_MAXIMUM, BonusConfig, BonusKind};
pub use event::dungeon::{Dungeon, DungeonDifficulty, DungeonTable};
pub use event::{EventProblem, EventTable};
pub use gap::ContentGap;
pub use gate::floor::{FloorGateActor, FloorTarget};
pub use gate::{
    Arrival, Gate, GateActor, GateDestination, GateDestinationId, GateProblem, GateTable,
    SAME_ZONE_LEVEL_NUMBER, TeleportGate,
};
pub use ground::{
    GroundGrids, GroundReport, LayeredGrid, LevelGround, LevelWithoutGround, ManifestError,
    RozhError,
};
pub use item::{
    COUNTABLE_PSEUDO, COUNTABLE_STACK, ElementalDamage, Item, ItemBase, ItemDef, ItemGear,
    ItemTable, SELL_AT_FULL_PRICE, WeaponDefense,
};
pub use item_service::{
    CostumeRune, CrossExchangeGroup, ITEM_CHANGE_RATE_SCALE, ItemChange, ItemRecovery,
    ItemServiceTable,
};
pub use king_title::{KingTitle, KingTitleId, KingTitleProblem, KingTitleTable};
pub use level_rule::LevelRuleTable;
pub use load::{load_collection_races, load_content, load_content_in};
pub use magic::{
    CastRange, EffectSlot, MagicBase, MagicDef, MagicId, MagicServerSetting, MagicSpeedEffect,
    MagicTable, MissingEffectRow, RawCastTime, RawItemGroup, RawSuccessRate,
};
pub use magic_effect::{
    BuffResistances, DamagePercentSetting, MagicEffect, MagicType1, MagicType2, MagicType3,
    MagicType4, MagicType5, MagicType6, MagicType7, MagicType8, MagicType9, MagicType18, PerClass,
    RawActorLifetime, RawActorRadius, RawAreaRange, RawDetectionRadius, RawWarpDistance,
    SkillActorDef,
};
pub use magic_trigger::{MagicTrigger, MagicTriggerId, MagicTriggerTable, SkillTreeTable};
pub use mechanic::{
    CmKey, CountKey, EventSettingKey, EventSettings, FactorKey, GoldKey, MechanicKey,
    MechanicProblem, MechanicSettings, MechanicUnit, MechanicValue, MsKey, PercentKey,
};
pub use mount::{Mount, MountTable};
pub use navmesh::{NavManifestError, NavMesh, NavMeshError, NavMeshes, NavReport, PolyRef};
pub use npc::{
    LevelActor, NpcDescription, NpcInitSeed, NpcPresentation, NpcTable, NpcTemplate, Placement,
    RawBoxLife, Rotation,
};
pub use npc_stat::{
    DropLevelLimit, NpcResistances, NpcStat, NpcStatTable, NpcWeaponResistances, RawAttackDelay,
    RawNpcSpeed, Stat,
};
pub use pet::{Pet, PetTable};
pub use premium::{PremiumExpBand, PremiumKind, PremiumRow, PremiumTable};
pub use quest::{
    BringTask, KillTarget, KillTask, Quest, QuestCatalog, QuestReport, QuestRewards, QuestTasks,
    RewardClass, RewardItem, SkillQuest, TaskIndex,
};
pub use quest_area::{QuestArea, QuestAreaTable};
pub use rune::{RuneBonusRow, RuneBonusTable, RuneTable};
pub use rune_score::{RuneScore, RuneScoreTable};
pub use set_bonus::{
    SetBonus, SetBonusTable, extra_set_index, piece_weight, set_index, upgrade_level,
};
pub use shop::{SellingGroupId, ShopList, ShopTable, TEST_SHOP};
pub use sign_in::{SignInEvent, SignInProblem, SignInReward, SignInTable};
pub use skill_actor::{ActorShape, blueprint_shape};
pub use skill_area::{SkillArea, SkillAreaProblem, SkillAreaRegion, SkillAreaTable, SkillRuleList};
pub use snapshot::{ContentHandle, ReplaceRefused};
pub use spawn::{
    ClassVerdict, GuardTower, NamedSlot, RoomObjective, SpawnEntryDef, SpawnGroupRef,
    SpawnLocationDef, SpawnPointDef, SpawnPointId, SpawnTable, SpawnerClass,
};
pub use spawn_report::{
    EntryDrop, LevelSpawnReport, MonsterLines, SpawnReportLine, SpawnableReport,
};
pub use spawn_select::{ChannelLimit, SpawnRules};
pub use swing_skill::{SwingSkill, SwingSkillTable};
pub use teleport_block::{TeleportBlock, TeleportBlockTable};
pub use title_bonus::{BonusClamp, TitleBonus, TitleBonusTable};
pub use trigger_pool::{PoolSkill, TriggerPoolId, TriggerPoolTable};
pub use upgrade::{
    AccessoryUpgrade, AnvilOperation, AnvilUpgrade, ExternalBooster, NoUpgrade, RecipeScroll,
    RewindableRecipe, UpgradeGroup, UpgradeMaterial, UpgradeRate, UpgradeTable,
};
pub use zone::{ClosedZone, LevelSelection, StartPoint, ZoneDefinition, ZoneLevel, ZoneTable};

/// The class family a creation request names (0 Warrior .. 3 Priest): catalog enum `CharacterClass`.
pub use ro_protocol::enums::CharacterClass;
/// The race of a character: catalog enum `ClassRace` (race, class family and sex in one value).
pub use ro_protocol::enums::ClassRace as Race;
/// The class id stored for a character: catalog enum `EPlayerClass` (106 Warlord, 206 Protean Knight ...).
pub use ro_protocol::enums::EPlayerClass as PlayerClass;
/// Nation: catalog enum `Nation` (1 Karus, 2 Elmorad).
pub use ro_protocol::enums::Nation;
/// The skill point category of a skill (catalog enum `SkillPointCategory`: 0 free, 5 … 7 the
/// trees, 8 master).
pub use ro_protocol::enums::SkillPointCategory;

use ro_util::{BuildIdError, ClientBuild};

/// All static content of one client build.
#[derive(Debug)]
pub struct Content {
    /// Start values per race and class factors.
    pub classes: ClassTable,
    /// Experience per level.
    pub levels: LevelTable,
    /// The awake levels: their requirements and bonuses (Phase 4 Task 27).
    pub awake: AwakeTable,
    /// Zones, their levels and start points.
    pub zones: ZoneTable,
    /// The rules of the zones' channels (`content.zone_channel_rule`).
    pub channel_rules: ChannelRuleTable,
    /// Teleport gates of every level and their destinations, the floor gates included.
    pub gates: GateTable,
    /// The streaming sublevels of the levels and the levels without teleport skills (Phase 5 Task 5c).
    pub level_rules: LevelRuleTable,
    /// NPC and monster templates.
    pub npcs: NpcTable,
    /// Items.
    pub items: ItemTable,
    /// Cross exchange, recovery and item combine (Phase 4 Task 11c).
    pub item_services: ItemServiceTable,
    /// The professions: levels, recipes, dismantle rules (Phase 4 Task 32).
    pub professions: profession::ProfessionTable,
    /// The fish, the rods and the fishing areas (Phase 4 Task 32).
    pub fishing: fishing::FishingTable,
    /// The gathering tools and the placed nodes (Phase 5 Task 15b).
    pub gathering: gathering::GatheringTable,
    /// NPC shop lists (Task 13).
    pub shops: ShopTable,
    /// Monster drop tables and their groups.
    pub drops: DropTables,
    /// Per-item drop caps.
    pub drop_limits: ItemDropLimits,
    /// Chest lots (`content.exchange_reward*`).
    pub chests: ChestTable,
    /// The character creator's lists and slider bounds.
    pub appearance: AppearanceTable,
    /// The start template of a new character per nation and class (K98 O-2, K101).
    pub start_templates: StartTemplateTable,
    /// Mount speeds per mount item (K94 P7: the speed check's base while mounted).
    pub mounts: MountTable,
    /// The NPC each pet item brings out (`content.pet`, Phase 4 Task 13).
    pub pets: PetTable,
    /// The premium kinds and what each one changes (Phase 4 Task 14).
    pub premiums: PremiumTable,
    /// The skills (`content.magic`) with their effect rows: what a skill-bar slot may hold and
    /// what a cast does.
    pub magic: MagicTable,
    /// The charge triggers (`content.magic_trigger`).
    pub magic_triggers: MagicTriggerTable,
    /// The skill pools a set's proc may name (`content.trigger_skill_pool_skill`).
    pub trigger_pools: TriggerPoolTable,
    /// The skill points each skill needs and the skill-tree pages.
    pub skill_tree: SkillTreeTable,
    /// The server values of NPCs and monsters (`content.npc_stat`).
    pub npc_stats: NpcStatTable,
    /// The skills ordinary monsters land instead of a hit (`content.npc_swing_skill`, Phase 4 Task 38c).
    pub swing_skills: SwingSkillTable,
    /// The spawn points of every level.
    pub spawns: SpawnTable,
    /// The AI profile of every template.
    pub ai: AiProfileTable,
    /// The named constants of the mechanics (`content.mechanic_setting`, D-7).
    pub mechanics: MechanicSettings,
    /// The server's own numbers of the events and duels (the same table, Phase 7).
    pub event_settings: EventSettings,
    /// The shield defence share per class (`content.class_reduce`).
    pub class_reduce: ClassReduceTable,
    /// The bonus limits (`content.bonus_max_limit`).
    pub bonus_limits: BonusLimitTable,
    /// The bonuses of worn sets and single items (`content.item_set`, `content.item_set_extra`).
    pub set_bonuses: SetBonusTable,
    /// The gear score of runes (`content.item_rune_gear_score`).
    pub rune_scores: RuneScoreTable,
    /// The bonuses the rune stones write (`content.rune_stone_type`, Phase 5 Task 3).
    pub runes: RuneTable,
    /// The bonuses of titles and rankings (`content.specific_title_bonus`).
    pub title_bonuses: TitleBonusTable,
    /// The titles a king gives (`content.king_title`, `king_title_bonus`; Phase 7 Task 26).
    pub king_titles: KingTitleTable,
    /// The items of the first places of a ranking (`content.rank_reward`; Phase 7 Task 25, P9-480).
    pub rank_rewards: rank_reward::RankRewardTable,
    /// The Collection Race Plus scenarios and their rules (`content.collection_race_scenario*`; K391 (1)).
    pub collection_races: collection_race::ScenarioTable,
    /// What upgrades an item, with its cost, chance and result (Phase 4 Task 11b).
    pub upgrades: UpgradeTable,
    /// The upgrade anvils of the levels (`content.map_anvil`, Phase 4 Task 26).
    pub anvils: AnvilTable,
    /// The web shop's products (`content.cash_shop_product` and its children, Phase 4 Task 28).
    pub cash_shop: CashShopTable,
    /// The area skill rule (`content.map_region_skill_rule`, K140 U-3).
    pub skill_areas: SkillAreaTable,
    /// The quests and the skill quests (`content.quest*`, `content.skill_quest*`, Phase 5 Task 2).
    pub quests: QuestCatalog,
    /// The events with their schedules, settings and rewards (`content.event_*`, Phase 7 Task 3).
    pub events: EventTable,
    /// The dungeons (`content.dungeon`, `dungeon_difficulty`, `dungeon_feature`; Phase 7 Task 3).
    pub dungeons: DungeonTable,
    /// The daily sign-in lists (`content.sign_in_event`, `sign_in_reward`; Phase 7 Task 27).
    pub sign_ins: SignInTable,
    /// The bingo of the New Year (`content.bingo_event`, `bingo_reward`; Phase 7 Task 29).
    pub bingo: bingo::BingoTable,
    /// The lucky draws (`content.lucky_draw`, `lucky_draw_cost`, `lucky_draw_reward`; Phase 7 Task 30a).
    pub lucky_draws: lucky_draw::LuckyDrawTable,
    /// The wheels of the spin board (`content.spin_board_group`, `spin_board_item`; Phase 7 Task 28).
    pub spin_board: spin_board::SpinBoardTable,
    /// The prepared characters of Deathmatch and Snowball War (`content.deathmatch_character_data`,
    /// Phase 7 Task 17).
    pub deathmatch: DeathmatchTable,
    /// The areas a player must stand in for the kills of some quests (`content.map_region`, Phase 5 Task 10).
    pub quest_areas: QuestAreaTable,
    /// The areas where the teleport skills are closed (`content.map_region` with `RegionTeleportDisbaled`; RE A5/E5,
    /// Phase 11 BATCH17-A).
    pub teleport_blocks: TeleportBlockTable,
    /// What a clan can build (`content.clan_building_*`, Phase 6 Task 12b).
    pub clan_buildings: ClanBuildingTable,
    /// The capes of the clans (`content.clan_cape`, Phase 6 Task 13).
    pub clan_capes: ClanCapeTable,
    /// `content.build_info.client_build`: the build the content was imported for.
    pub build: ClientBuild,
    /// The ground height of the levels (Phase 4 Task 4b, K178): not a database table but the
    /// grids of `data/zones/<build>/`, which the server's boot reads into it
    /// ([`GroundGrids::load_dir`]); empty after [`load_content`] (no ground data).
    pub ground: GroundGrids,
    /// What the load made of the values GMs edited ([`overrides`]): those in force and those set aside.
    pub edits: overrides::ApplyReport,
    /// The skill and trigger rows that a GM ever edited, as they are in force: what the clients are told
    /// ([`overrides::window`]).
    pub client_rows: Vec<std::sync::Arc<overrides::window::WindowRow>>,
}

impl Content {
    /// Rows loaded per table, for the boot log and the tests' vacuum guards.
    pub fn counts(&self) -> ContentCounts {
        let upgrades = self.upgrades.counts();
        let [cross_exchange_groups, _, item_recoveries, item_changes] = self.item_services.counts();
        ContentCounts {
            class_starts: self.classes.start_count(),
            class_coefficients: self.classes.coefficient_count(),
            levels: self.levels.len(),
            zone_definitions: self.zones.definition_count(),
            zone_levels: self.zones.level_count(),
            start_points: self.zones.start_point_count(),
            gates: self.gates.gate_count(),
            gate_destinations: self.gates.destination_count(),
            npc_templates: self.npcs.len(),
            level_actors: self.npcs.level_actor_count(),
            npc_init_seeds: self.npcs.init_seed_count(),
            items: self.items.len(),
            item_bases: self.items.base_count(),
            shop_rows: self.shops.row_count(),
            drop_monsters: self.drops.monster_count(),
            drop_slots: self.drops.slot_count(),
            drop_group_members: self.drops.member_count(),
            drop_limits: self.drop_limits.len(),
            chest_lots: self.chests.lot_count(),
            appearance_options: self.appearance.option_count(),
            tattoo_options: self.appearance.tattoo_count(),
            morph_limits: self.appearance.morph_limit_count(),
            character_new_values: self.start_templates.value_count(),
            character_new_items: self.start_templates.item_count(),
            character_new_shortcuts: self.start_templates.shortcut_count(),
            mounts: self.mounts.len(),
            pets: self.pets.len(),
            premium_types: self.premiums.rows().count(),
            premium_bands: self.premiums.bands().len(),
            magic: self.magic.len(),
            magic_triggers: self.magic_triggers.len(),
            trigger_pools: self.trigger_pools.len(),
            skill_tree_pages: self.skill_tree.page_count(),
            npc_stats: self.npc_stats.len(),
            spawn_points: self.spawns.point_count(),
            spawn_entries: self.spawns.entry_count(),
            spawn_locations: self.spawns.location_count(),
            ai_profiles: self.ai.len(),
            mechanic_settings: self
                .mechanics
                .len()
                .saturating_add(self.event_settings.len()),
            class_reduce: self.class_reduce.len(),
            bonus_limits: self.bonus_limits.len(),
            set_bonuses: self.set_bonuses.counts().0,
            extra_set_bonuses: self.set_bonuses.counts().1,
            rune_scores: self.rune_scores.len(),
            rune_bonuses: self.runes.len(),
            titles: self.title_bonuses.len(),
            skill_area_rules: self.skill_areas.rule_count(),
            cash_shop_products: self.cash_shop.len(),
            awake_levels: self.awake.len(),
            upgrade_rates: upgrades.rates,
            upgrade_costs: upgrades.costs,
            rewindable_recipes: upgrades.recipes,
            upgrade_boosters: upgrades.boosters,
            anvils: self.anvils.len(),
            cross_exchange_groups,
            item_recoveries,
            item_changes,
            costume_runes: self.item_services.costume_rune_count(),
            crafting_recipes: self.professions.recipes().count(),
            crafting_list_rows: self.professions.list_row_count(),
            dismantle_rules: self.professions.dismantle_rules().count(),
            fishing_areas: self.fishing.areas().count(),
            quests: self.quests.len(),
            quests_offered: self.quests.offered_count(),
            quest_registrations: self.quests.registration_count(),
            skill_quests: self.quests.skill_quest_count(),
            events: self.events.definitions().count(),
            event_schedules: self.events.schedules().len(),
            event_rewards: self.events.rewards().len(),
            event_calendar_rewards: self.events.calendar_rewards().len(),
            dungeons: self.dungeons.len(),
            deathmatch_characters: self.deathmatch.len(),
            quest_areas: self.quest_areas.len(),
            gathering_nodes: self.gathering.all_nodes().count(),
        }
    }

    /// What Phase 3 spawns, with the monster lines of every level (study S4): the spawn report of
    /// [`SpawnTable::spawnable`] completed from the AI profiles and the templates.
    pub fn spawnable_report(&self) -> SpawnableReport {
        let mut report = self.spawns.spawnable(&self.npc_stats);
        report.add_monster_lines(&self.ai, &self.npcs);
        report
    }
}

/// Number of rows of each loaded table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ContentCounts {
    /// `content.class_start` rows.
    pub class_starts: usize,
    /// `content.class_coefficient` rows.
    pub class_coefficients: usize,
    /// `content.level_exp` rows.
    pub levels: usize,
    /// `content.zone_definition` rows.
    pub zone_definitions: usize,
    /// `content.zone_map` rows.
    pub zone_levels: usize,
    /// `content.map_start_point` rows.
    pub start_points: usize,
    /// `content.map_gate` rows.
    pub gates: usize,
    /// `content.map_gate_destination` rows.
    pub gate_destinations: usize,
    /// `content.npc_template` rows.
    pub npc_templates: usize,
    /// `content.map_replicated_actor` rows.
    pub level_actors: usize,
    /// `content.npc_stat` rows with every `InitNpcClinet` value filled.
    pub npc_init_seeds: usize,
    /// `content.item` rows.
    pub items: usize,
    /// `content.item_base` rows.
    pub item_bases: usize,
    /// `content.npc_shop_item` rows.
    pub shop_rows: usize,
    /// `content.monster_drop_table` rows.
    pub drop_monsters: usize,
    /// `content.monster_drop_slot` rows.
    pub drop_slots: usize,
    /// `content.monster_drop_group_item` rows.
    pub drop_group_members: usize,
    /// `content.item_drop_limit` rows.
    pub drop_limits: usize,
    /// `content.exchange_reward` rows.
    pub chest_lots: usize,
    /// `content.race_appearance_option` rows.
    pub appearance_options: usize,
    /// `content.race_tattoo_option` rows.
    pub tattoo_options: usize,
    /// `content.morph_slider_limit` rows.
    pub morph_limits: usize,
    /// `content.character_new_value` rows.
    pub character_new_values: usize,
    /// `content.character_new_item` rows.
    pub character_new_items: usize,
    /// `content.character_new_skillbar` rows.
    pub character_new_shortcuts: usize,
    /// `content.mount` rows.
    pub mounts: usize,
    /// `content.pet` rows.
    pub pets: usize,
    /// `content.premium_type` rows.
    pub premium_types: usize,
    /// `content.premium_exp` rows.
    pub premium_bands: usize,
    /// `content.magic` rows.
    pub magic: usize,
    /// `content.magic_trigger` rows.
    pub magic_triggers: usize,
    /// Pools of `content.trigger_skill_pool_skill`.
    pub trigger_pools: usize,
    /// Skill-tree pages with skills (`content.skill_tree_page_skill`).
    pub skill_tree_pages: usize,
    /// `content.npc_stat` rows.
    pub npc_stats: usize,
    /// `content.spawn_point` rows.
    pub spawn_points: usize,
    /// `content.spawn_point_entry` rows.
    pub spawn_entries: usize,
    /// `content.spawn_point_location` rows.
    pub spawn_locations: usize,
    /// AI profiles (`content.npc_ai_setting` rows).
    pub ai_profiles: usize,
    /// `content.mechanic_setting` keys.
    pub mechanic_settings: usize,
    /// `content.class_reduce` rows.
    pub class_reduce: usize,
    /// `content.bonus_max_limit` rows.
    pub bonus_limits: usize,
    /// `content.item_set` rows.
    pub set_bonuses: usize,
    /// `content.item_set_extra` rows.
    pub extra_set_bonuses: usize,
    /// `content.item_rune_gear_score` rows.
    pub rune_scores: usize,
    /// Bonuses of `content.rune_stone_type` a rune stone can write.
    pub rune_bonuses: usize,
    /// `content.specific_title_bonus` rows with an effect.
    pub titles: usize,
    /// `content.map_region_skill_rule` rows.
    pub skill_area_rules: usize,
    /// `content.cash_shop_product` rows.
    pub cash_shop_products: usize,
    /// `content.awake_level` rows.
    pub awake_levels: usize,
    /// `content.upgrade_rate` rows.
    pub upgrade_rates: usize,
    /// `content.upgrade_cost` rows.
    pub upgrade_costs: usize,
    /// `content.rewindable_upgrade` rows.
    pub rewindable_recipes: usize,
    /// `content.upgrade_external_booster` rows.
    pub upgrade_boosters: usize,
    /// `content.map_anvil` rows.
    pub anvils: usize,
    /// `content.item_cross_exchange` rows.
    pub cross_exchange_groups: usize,
    /// `content.item_recovery` rows.
    pub item_recoveries: usize,
    /// `content.item_change` rows.
    pub item_changes: usize,
    /// `content.costume_rune` rows.
    pub costume_runes: usize,
    /// `content.crafting_recipe` rows.
    pub crafting_recipes: usize,
    /// Distinct recipes of each list of `content.crafting_recipe_list`, added up.
    pub crafting_list_rows: usize,
    /// `content.dismantle_rule` rows.
    pub dismantle_rules: usize,
    /// `content.map_fishing_area` rows.
    pub fishing_areas: usize,
    /// `content.quest` rows.
    pub quests: usize,
    /// The quests a player can take.
    pub quests_offered: usize,
    /// `content.quest_registration` rows.
    pub quest_registrations: usize,
    /// `content.skill_quest` rows.
    pub skill_quests: usize,
    /// `content.event_definition` rows.
    pub events: usize,
    /// `content.event_schedule` rows.
    pub event_schedules: usize,
    /// `content.event_completion_reward` rows that are switched on.
    pub event_rewards: usize,
    /// `content.event_calendar_reward` rows.
    pub event_calendar_rewards: usize,
    /// `content.dungeon` rows.
    pub dungeons: usize,
    /// `content.deathmatch_character_data` rows.
    pub deathmatch_characters: usize,
    /// `content.map_region` rows with a `quest_area_type`.
    pub quest_areas: usize,
    /// `content.map_gathering_node` rows.
    pub gathering_nodes: usize,
}

/// Status of a content value, from the status column of its table (R-PROTO-10).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ValueStatus {
    /// Two client sources agree.
    Verified,
    /// Seen on the wire of the official server.
    Observed,
    /// Chosen without proof; listed at phase acceptance.
    Guessed,
}

impl ValueStatus {
    /// Parses the text of a status column (`verified`, `observed`, `guessed`).
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "verified" => Some(Self::Verified),
            "observed" => Some(Self::Observed),
            "guessed" => Some(Self::Guessed),
            _ => None,
        }
    }

    /// `true` for [`ValueStatus::Guessed`]: the value must be listed in the guessed-values register.
    pub fn is_guessed(self) -> bool {
        self == Self::Guessed
    }
}

/// Why the content could not be loaded. The server does not start without content.
#[derive(Debug, thiserror::Error)]
pub enum ContentError {
    /// The database failed (connection, query, transaction).
    #[error("content database error: {0}")]
    Db(#[from] sqlx::Error),
    /// The same, below a repository.
    #[error("content database error: {0}")]
    Repository(#[from] ro_db::DbError),
    /// [`load_content_in`] was asked to read in a transaction that sees every commit of others between two
    /// statements: the content could be half old and half new.
    #[error("the content is loaded in a transaction of isolation {0}, expected repeatable read")]
    Isolation(String),
    /// `content.build_info` has no row: nothing was imported.
    #[error("no content imported (content.build_info is empty)")]
    NotImported,
    /// A table is empty although the table it belongs to has rows: every one of them would be useless.
    /// The server does not start until the content is imported again.
    #[error(
        "content.{table} is empty, but content.{parent} has rows that need it; import the content again"
    )]
    NoChildRows {
        /// The empty table in the `content` schema.
        table: &'static str,
        /// The table whose rows need it.
        parent: &'static str,
    },
    /// `content.build_info.client_build` is not a valid build identifier.
    #[error("content.build_info.client_build is not a valid build id: {0}")]
    InvalidBuild(#[from] BuildIdError),
    /// A value outside its enum, or a status text that is not a status.
    #[error("content.{table}.{column}: invalid value {value}")]
    InvalidValue {
        /// Table in the `content` schema.
        table: &'static str,
        /// Column of the table.
        column: &'static str,
        /// The value found.
        value: InvalidValue,
    },
    /// A column that a content migration added to an imported table still holds the migration's
    /// placeholder, not an imported value: the content was imported before that migration. The server
    /// does not start until the content is imported again.
    #[error(
        "content.{table}.{column}: row {row} was imported before content migration {migration} added the column; import the content again"
    )]
    ImportedBeforeMigration {
        /// Table in the `content` schema.
        table: &'static str,
        /// The column the migration added.
        column: &'static str,
        /// `row_name` of the first row that holds the placeholder.
        row: String,
        /// Number of the content migration that added the column.
        migration: &'static str,
    },
    /// A row of an override table (K52) names a row the imported table does not hold, so its value
    /// would be lost; the server does not start.
    #[error(
        "content.{table}_override: {key} {id} changes no row: content.{table} has no {key} {id}"
    )]
    OverrideWithoutRow {
        /// The imported table in the `content` schema.
        table: String,
        /// Its key column.
        key: String,
        /// The key of the override row.
        id: i32,
    },
    /// `content.class_start.zone_id` names no `content.zone_definition` row (class_start.md section 3:
    /// not a foreign key, checked here).
    #[error(
        "content.class_start: race {race} starts in zone {zone_id}, which content.zone_definition does not hold"
    )]
    UnknownStartZone {
        /// `class_start.race` of the row.
        race: i32,
        /// The zone it names.
        zone_id: i32,
    },
    /// A row of the start template breaks a rule of its table document (section 3); the server does not
    /// start (K101).
    #[error("content.{table}: nation {nation}, class {character_class}: {problem}")]
    StartTemplate {
        /// `character_new_value`, `character_new_item` or `character_new_skillbar`.
        table: &'static str,
        /// `nation` of the row.
        nation: i32,
        /// `character_class` of the row.
        character_class: i32,
        /// What is wrong.
        problem: StartTemplateProblem,
    },
    /// A shop, drop, limit or chest row names an item that `content.item` does not hold; the server
    /// does not start.
    #[error("content.{table}: item {item_id} is not a content.item row")]
    UnknownItem {
        /// The table that names the item.
        table: &'static str,
        /// The item number.
        item_id: i32,
    },
    /// A monster drop row lies outside what the client's drop generator reads (`fpl` 5.3, K143): a
    /// monster linked to another drop table, a slot beyond the twelfth, a group number above
    /// 1,000,000, a direct item at or below it, a chance beyond `u16`, a member amount outside
    /// 1..=9999 or a member condition outside its column. The server does not start.
    #[error("content.{}: {row}: {problem}", row.table())]
    DropRow {
        /// The row.
        row: DropRowKey,
        /// What is wrong with it.
        problem: DropRowProblem,
    },
    /// A drop slot or chest lot names a group that does not exist; the server does not start.
    #[error("content.{table}: drop group {group} does not exist")]
    UnknownDropGroup {
        /// The table that names the group.
        table: &'static str,
        /// The group number.
        group: i32,
    },
    /// An NPC shop list would buy an item back above its price (npc_shop_item.md 2d.1); the server
    /// does not start.
    #[error(
        "content.npc_shop_item: list {selling_group} item {item_id} (price {price}) sells back above its price at {sell_percent} percent"
    )]
    ShopSellBack {
        /// The list.
        selling_group: i32,
        /// The item.
        item_id: i32,
        /// The item's `buy_price`.
        price: i64,
        /// The highest `item_sell_percent` of any premium kind.
        sell_percent: i32,
    },
    /// A row of `content.mechanic_setting` is refused, or a key has no row (D-7); the server does not
    /// start.
    #[error("content.mechanic_setting: {key}: {problem}")]
    MechanicSetting {
        /// The `setting_key` (of the row, or the missing key).
        key: String,
        /// What is wrong.
        problem: MechanicProblem,
    },
    /// Quests that cannot work: a task nobody can count, an item or monster that does not exist, a
    /// circle of previous quests, an active registration without a quest ([`quest::QuestProblem`]).
    /// Every one of them is listed; the known mistakes of the official data are not among them. The
    /// server does not start.
    #[error("content.quest: {0}")]
    Quests(quest::BrokenQuests),
    /// A row of the event or dungeon tables cannot be used ([`EventProblem`]); the server does not
    /// start.
    #[error("content.{table}: {row}: {problem}")]
    Event {
        /// Table in the `content` schema.
        table: &'static str,
        /// The row: the event's code, or its keys.
        row: String,
        /// What is wrong.
        problem: EventProblem,
    },
    /// A daily sign-in event that could not run as it is stored (Phase 7 Task 27); the server does not
    /// start.
    #[error("content.sign_in_event: event {event}: {problem}")]
    SignIn {
        /// `sign_in_event_id`.
        event: i32,
        /// What is wrong.
        problem: SignInProblem,
    },
    /// A bingo event that could not run as it is stored (Phase 7 Task 29); the server does not start.
    #[error("content.bingo_event: event {event}: {problem}")]
    Bingo {
        /// `bingo_event_id`.
        event: i32,
        /// What is wrong.
        problem: bingo::BingoProblem,
    },
    /// A lucky draw that could not take place as it is stored (Phase 7 Task 30a); the server does not start.
    #[error("content.lucky_draw: {0}")]
    LuckyDraw(#[from] lucky_draw::LuckyDrawProblem),
    /// A wheel of the spin board that cannot be spun as it is stored; the server does not start.
    #[error("content.spin_board: {0}")]
    SpinBoard(#[from] spin_board::SpinBoardProblem),
    /// A title of the king that could not be held as it is stored (Phase 7 Task 26); the server does not
    /// start.
    #[error("content.king_title: title {title}: {problem}")]
    KingTitle {
        /// `title_id`.
        title: i16,
        /// What is wrong.
        problem: KingTitleProblem,
    },
    /// A gate of `content.map_gate` does not resolve (map_gate.md decision 1); the server does not start.
    #[error("content.map_gate: {level_path} {actor_name}: {problem}")]
    Gate {
        /// Level of the gate.
        level_path: String,
        /// Actor name of the gate.
        actor_name: String,
        /// What is wrong.
        problem: GateProblem,
    },
}

impl ContentError {
    /// The database failed; nothing is said about the content.
    pub const fn is_of_the_database(&self) -> bool {
        matches!(self, Self::Db(_) | Self::Repository(_))
    }
}

/// The offending value of [`ContentError::InvalidValue`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum InvalidValue {
    /// A number outside its enum.
    Number(i64),
    /// A text outside its set of values.
    Text(String),
}

impl fmt::Display for InvalidValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Number(n) => write!(f, "{n}"),
            Self::Text(t) => write!(f, "{t:?}"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_texts_parse_and_others_are_refused() {
        assert_eq!(ValueStatus::parse("verified"), Some(ValueStatus::Verified));
        assert_eq!(ValueStatus::parse("observed"), Some(ValueStatus::Observed));
        assert_eq!(ValueStatus::parse("guessed"), Some(ValueStatus::Guessed));
        for bad in ["", "Guessed", "unresolved", "verified "] {
            assert_eq!(ValueStatus::parse(bad), None, "{bad:?}");
        }
        assert!(ValueStatus::Guessed.is_guessed());
        assert!(!ValueStatus::Observed.is_guessed());
    }

    #[test]
    fn invalid_value_error_names_table_column_and_value() {
        let e = ContentError::InvalidValue {
            table: "class_start",
            column: "race",
            value: InvalidValue::Number(99),
        };
        assert_eq!(e.to_string(), "content.class_start.race: invalid value 99");
        let e = ContentError::InvalidValue {
            table: "zone_map",
            column: "level_selection",
            value: InvalidValue::Text("sometimes".to_owned()),
        };
        assert_eq!(
            e.to_string(),
            "content.zone_map.level_selection: invalid value \"sometimes\""
        );
    }
}
