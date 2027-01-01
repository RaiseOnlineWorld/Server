//! The row setters of [`ContentBuilder`]: one per table, each adding the row as the loaded type.

use ro_protocol::enums::{EExternalBonusTypes, EPlayerRankingGroups};
use ro_util::{Exp, ItemId, NpcId, ZoneId};

use super::ContentBuilder;
use crate::Race;
use crate::ai::AiProfile;
use crate::channel_rule::ChannelRule;
use crate::character::{
    AppearanceList, AppearanceOption, AwakeLevel, ClassCoefficient, ClassStart, MorphLimit,
    TattooOption,
};
use crate::character_new::{CharacterNewItem, CharacterNewShortcut, CharacterNewValue};
use crate::chest::ChestLot;
use crate::deathmatch::DeathmatchRow;
use crate::drop::{DropGroupId, DropLimit, DropMember, DropSlotDef, MonsterGroupMember};
use crate::event::EventRows;
use crate::event::dungeon::DungeonRows;
use crate::gate::{GateActor, TeleportGate};
use crate::item::{Item, ItemBase, ItemDef};
use crate::item_service::{CrossExchangeGroup, ItemChange, ItemRecovery};
use crate::king_title::KingTitleRow;
use crate::magic::{MagicBase, MagicSpeedEffect};
use crate::magic_effect::MagicEffect;
use crate::magic_trigger::MagicTrigger;
use crate::mount::Mount;
use crate::npc::{LevelActor, NpcInitSeed, NpcTemplate};
use crate::npc_stat::NpcStat;
use crate::pet::Pet;
use crate::premium::{PremiumExpBand, PremiumKind, PremiumRow};
use crate::rune_score::RuneScore;
use crate::set_bonus::SetBonus;
use crate::shop::SellingGroupId;
use crate::sign_in::SignInRows;
use crate::skill_area::SkillArea;
use crate::spawn::SpawnPointDef;
use crate::title_bonus::{BonusClamp, TitleBonus};
use crate::upgrade::UpgradeRows;
use crate::zone::{StartPoint, ZoneDefinition, ZoneLevel};

impl ContentBuilder {
    /// Adds a `content.npc_stat` row (a later row of the same NPC replaces it).
    pub fn npc_stat(mut self, stat: NpcStat) -> Self {
        self.npc_stats.push(stat);
        self
    }

    /// Adds a `content.npc_swing_skill` row that is switched on.
    pub fn swing_skill(mut self, npc: NpcId, skill: crate::SwingSkill) -> Self {
        self.swing_skills.push((npc, skill));
        self
    }

    /// Adds a spawn point.
    pub fn spawn_point(mut self, point: SpawnPointDef) -> Self {
        self.spawn_points.push(point);
        self
    }

    /// Names the base of the Five Clan crystal at `point`: its `PlayerTown_C` actor (`parameters.base_actor`).
    pub fn base_actor(mut self, point: crate::SpawnPointId, base: &str) -> Self {
        self.base_actors.push((point, base.to_owned()));
        self
    }

    /// Names the class of the actor the point `point` spawns (a portal's `parameters.portal_class`, BATCH21-L).
    pub fn actor_class(mut self, point: crate::SpawnPointId, class: &str) -> Self {
        self.actor_classes.push((point, class.to_owned()));
        self
    }

    /// Makes the point `point` a guard tower (`parameters.tower_nation`, `.target_area_radius`).
    pub fn guard_tower(mut self, point: crate::SpawnPointId, guard: crate::GuardTower) -> Self {
        self.guard_towers.push((point, guard));
        self
    }

    /// Sets which zone and channel spawns which group (default: every level group, everywhere).
    pub fn spawn_rules(mut self, rules: crate::SpawnRules) -> Self {
        self.spawn_rules = Some(rules);
        self
    }

    /// Adds a field slot that the quests know by `name`, without a spawn point of its own.
    pub fn named_slot(mut self, level_path: &str, name: &str, location_cm: glam::Vec3) -> Self {
        let slot = crate::NamedSlot {
            name: name.to_owned(),
            location_cm,
        };
        self.named_slots.push((level_path.to_owned(), slot));
        self
    }

    /// Adds the AI profile of template `npc`.
    pub fn ai_profile(mut self, npc: NpcId, profile: AiProfile) -> Self {
        self.ai_profiles.push((npc, profile));
        self
    }

    /// Replaces the value of an event or duel setting (default: the migration's seed).
    pub fn event_setting(mut self, key: crate::EventSettingKey, value: i64) -> Self {
        self.event_settings = self.event_settings.with(key, value);
        self
    }

    /// Replaces the stored value of the mechanic setting `key` (default: the migrations' seed).
    pub fn mechanic_value(mut self, key: crate::MechanicKey, value: &str) -> Self {
        for row in &mut self.mechanics {
            if row.key == key.name() {
                value.clone_into(&mut row.value);
            }
        }
        self
    }

    /// Adds a `content.character_new_value` row (a later row of the same pair replaces it).
    pub fn character_new_value(mut self, value: CharacterNewValue) -> Self {
        self.character_new_values.push(value);
        self
    }

    /// Adds a `content.character_new_item` row.
    pub fn character_new_item(mut self, item: CharacterNewItem) -> Self {
        self.character_new_items.push(item);
        self
    }

    /// Adds a `content.character_new_skillbar` row.
    pub fn character_new_shortcut(mut self, shortcut: CharacterNewShortcut) -> Self {
        self.character_new_shortcuts.push(shortcut);
        self
    }

    /// Adds a `content.item_cross_exchange` row with its items.
    pub fn cross_exchange(mut self, group: CrossExchangeGroup) -> Self {
        self.cross_exchanges.push(group);
        self
    }

    /// Adds a `content.costume_rune` row.
    pub fn costume_rune(mut self, row: crate::CostumeRune) -> Self {
        self.costume_runes.push(row);
        self
    }

    /// Adds a bonus the rune stone `stone` can write in `table` (`content.rune_stone_type`).
    pub fn rune_bonus(
        mut self,
        table: crate::RuneBonusTable,
        stone: i32,
        row: crate::RuneBonusRow,
    ) -> Self {
        self.rune_bonuses.push((table, stone, row));
        self
    }

    /// Adds a `content.item_recovery` row.
    pub fn item_recovery(mut self, recovery: ItemRecovery) -> Self {
        self.item_recoveries.push(recovery);
        self
    }

    /// Adds a `content.item_change` row.
    pub fn item_change(mut self, change: ItemChange) -> Self {
        self.item_changes.push(change);
        self
    }

    /// Adds a `content.mount` row.
    pub fn mount(mut self, mount: Mount) -> Self {
        self.mounts.push(mount);
        self
    }

    /// Adds a `content.pet` row.
    pub fn pet(mut self, pet: Pet) -> Self {
        self.pets.push(pet);
        self
    }

    /// Adds a `content.magic_type_4` movement speed effect of the magic `magic_id` (its id is
    /// added too).
    pub fn magic_speed_effect(
        mut self,
        magic_id: i32,
        duration_seconds: u32,
        movement_speed_percent: i32,
    ) -> Self {
        self.magic.push(magic_id);
        self.magic_speed_effects.push((
            magic_id,
            MagicSpeedEffect {
                duration_seconds,
                movement_speed_percent,
            },
        ));
        self
    }

    /// Adds a `content.magic` id.
    pub fn magic(mut self, magic_id: i32) -> Self {
        self.magic.push(magic_id);
        self
    }

    /// Adds a `content.magic` row with its effect rows (any `magic_type_*` row of any skill: the
    /// rows a skill does not name are found by its id, as the loader's).
    pub fn magic_def(
        mut self,
        base: MagicBase,
        rows: impl IntoIterator<Item = MagicEffect>,
    ) -> Self {
        self.magic_bases.push(base);
        for row in rows {
            self.magic_effects.push(row);
        }
        self
    }

    /// Adds a `content.skill_actor` row (the actor of a placed skill).
    pub fn skill_actor(mut self, actor: crate::SkillActorDef) -> Self {
        self.magic_effects.skill_actor.push(actor);
        self
    }

    /// Adds a `content.magic_trigger` row.
    pub fn magic_trigger(mut self, trigger: MagicTrigger) -> Self {
        self.magic_triggers.push(trigger);
        self
    }

    /// Adds a `content.trigger_skill_pool_skill` row: `magic` at `position` of `pool`, with `share`.
    pub fn trigger_pool_skill(
        mut self,
        pool: i32,
        position: i32,
        magic: crate::MagicId,
        share: u32,
    ) -> Self {
        self.trigger_pool_skills.push((
            crate::TriggerPoolId(pool),
            position,
            crate::PoolSkill { magic, share },
        ));
        self
    }

    /// Adds a special skill area with its rules (`content.map_region_skill_rule`).
    pub fn skill_area(mut self, area: SkillArea) -> Self {
        self.skill_areas.push(area);
        self
    }

    /// Sets the ground height of the levels (Phase 4 Task 4b; none by default).
    pub fn ground(mut self, ground: crate::GroundGrids) -> Self {
        self.ground = ground;
        self
    }

    /// Adds a `content.class_start` row (a later row of the same race replaces it).
    pub fn class_start(mut self, start: ClassStart) -> Self {
        self.class_starts.push(start);
        self
    }

    /// Adds a `content.class_reduce` row: the share of a shield's `Ac` that counts for `class`.
    pub fn class_reduce(mut self, class: crate::CharacterClass, shield_defense_rate: i32) -> Self {
        self.class_reduce.push((class, shield_defense_rate));
        self
    }

    /// Adds a `content.item_set` row under the number `index`.
    pub fn set_bonus(mut self, index: i32, bonus: SetBonus) -> Self {
        self.set_bonuses.push((index, bonus));
        self
    }

    /// Adds a `content.item_set_extra` row under the number `index`.
    pub fn extra_set_bonus(mut self, index: i32, bonus: SetBonus) -> Self {
        self.extra_set_bonuses.push((index, bonus));
        self
    }

    /// Adds a `content.item_rune_gear_score` row.
    pub fn rune_score(mut self, score: RuneScore) -> Self {
        self.rune_scores.push(score);
        self
    }

    /// Adds one bonus of the title at `place` of `ranking`.
    pub fn title_bonus(
        mut self,
        ranking: EPlayerRankingGroups,
        place: i32,
        bonus: TitleBonus,
    ) -> Self {
        self.title_bonuses.push((ranking, place, bonus));
        self
    }

    /// Adds a title a king gives.
    pub fn king_title(mut self, row: KingTitleRow) -> Self {
        self.king_titles.push(row);
        self
    }

    /// Adds one bonus of the king's title `title`.
    pub fn king_title_bonus(mut self, title: i16, bonus: TitleBonus) -> Self {
        self.king_title_bonuses.push((title, bonus));
        self
    }

    /// Adds a row of `content.rank_reward`.
    pub fn rank_reward(mut self, row: crate::rank_reward::RankRewardRow) -> Self {
        self.rank_rewards.push(row);
        self
    }

    /// Sets the rows of the Collection Race Plus scenarios (K391 (1)).
    pub fn collection_races(mut self, rows: crate::collection_race::ScenarioRows) -> Self {
        self.collection_races = rows;
        self
    }

    /// Adds a `content.bonus_clamp_limit` row.
    pub fn bonus_clamp(mut self, kind: EExternalBonusTypes, clamp: BonusClamp) -> Self {
        self.bonus_clamps.push((kind, clamp));
        self
    }

    /// Adds a `content.bonus_max_limit` row: the limit `value` of bonus kind `id`.
    pub fn bonus_limit(mut self, id: i32, value: i32) -> Self {
        self.bonus_limits.push((id, value));
        self
    }

    /// Adds a `content.map_anvil` row: the anvil `actor_name` of `level_path` at `location_cm`, in the
    /// level's own package.
    pub fn anvil(self, level_path: &str, actor_name: &str, location_cm: glam::Vec3) -> Self {
        self.anvil_row(level_path, actor_name, location_cm, None)
    }

    /// Adds a `content.map_anvil` row of an anvil stored in the World Partition cell `cell` of
    /// `level_path` (K297).
    pub fn anvil_in_cell(
        self,
        level_path: &str,
        cell: &str,
        actor_name: &str,
        location_cm: glam::Vec3,
    ) -> Self {
        self.anvil_row(level_path, actor_name, location_cm, Some(cell.to_owned()))
    }

    fn anvil_row(
        mut self,
        level_path: &str,
        actor_name: &str,
        location_cm: glam::Vec3,
        cell: Option<String>,
    ) -> Self {
        self.anvils.push((
            level_path.to_owned(),
            crate::Anvil {
                actor_name: actor_name.to_owned(),
                location_cm,
                cell,
            },
        ));
        self
    }

    /// What a clan can build: `rows` (`content.clan_building_*`, Phase 6 Task 12b).
    pub fn clan_buildings(mut self, rows: crate::clan_building::ClanBuildingRows) -> Self {
        self.clan_buildings = rows;
        self
    }

    /// Adds a cape of the clans (`content.clan_cape`, Phase 6 Task 13).
    pub fn clan_cape(mut self, id: i16, cape: crate::ClanCape) -> Self {
        self.clan_capes.push((id, cape));
        self
    }

    /// Adds a web shop product with its children (`content.cash_shop_product`, Phase 4 Task 28).
    pub fn cash_shop_product(mut self, product: crate::CashShopProduct) -> Self {
        self.cash_shop.push(product);
        self
    }

    /// Adds the rows of the event tables. Every table is named, so a new one cannot be dropped here unseen.
    pub fn events(mut self, rows: EventRows) -> Self {
        let EventRows {
            definitions,
            schedules,
            stages,
            spawns,
            rewards,
            calendar_rewards,
            default_skills,
        } = rows;
        self.events.definitions.extend(definitions);
        self.events.schedules.extend(schedules);
        self.events.stages.extend(stages);
        self.events.spawns.extend(spawns);
        self.events.rewards.extend(rewards);
        self.events.calendar_rewards.extend(calendar_rewards);
        self.events.default_skills.extend(default_skills);
        self
    }

    /// The wheels of the spin board.
    pub fn spin_board(mut self, wheels: crate::spin_board::SpinBoardTable) -> Self {
        self.spin_board = wheels;
        self
    }

    /// The lucky draws.
    pub fn lucky_draws(mut self, draws: crate::lucky_draw::LuckyDrawTable) -> Self {
        self.lucky_draws = draws;
        self
    }

    /// Adds the bingo events and their rewards (Phase 7 Task 29).
    pub fn bingo(mut self, rows: crate::bingo::BingoRows) -> Self {
        self.bingo.events.extend(rows.events);
        self.bingo.rewards.extend(rows.rewards);
        self
    }

    /// Adds the rows of the daily sign-in tables.
    pub fn sign_ins(mut self, rows: SignInRows) -> Self {
        self.sign_ins.events.extend(rows.events);
        self.sign_ins.rewards.extend(rows.rewards);
        self
    }

    /// Adds the rows of the dungeon tables.
    pub fn dungeons(mut self, rows: DungeonRows) -> Self {
        self.dungeons.dungeons.extend(rows.dungeons);
        self.dungeons.difficulties.extend(rows.difficulties);
        self.dungeons.features.extend(rows.features);
        self.dungeons.monsters.extend(rows.monsters);
        self.dungeons.waves.extend(rows.waves);
        self
    }

    /// Adds a prepared character of Deathmatch or Snowball War.
    pub fn deathmatch_character(mut self, row: DeathmatchRow) -> Self {
        self.deathmatch.push(row);
        self
    }

    /// Adds the rows of the upgrade tables.
    pub fn upgrades(mut self, rows: UpgradeRows) -> Self {
        self.upgrades.rates.extend(rows.rates);
        self.upgrades.costs.extend(rows.costs);
        self.upgrades.materials.extend(rows.materials);
        self.upgrades.enchants.extend(rows.enchants);
        self.upgrades.accessories.extend(rows.accessories);
        self.upgrades.recipes.extend(rows.recipes);
        self.upgrades.boosters.extend(rows.boosters);
        self.upgrades.links.extend(rows.links);
        self
    }

    /// Adds a `content.class_coefficient` row.
    pub fn class_coefficient(mut self, coefficient: ClassCoefficient) -> Self {
        self.class_coefficients.push(coefficient);
        self
    }

    /// Adds a `content.level_exp` row.
    pub fn level(mut self, level: i32, maximum_experience: Exp) -> Self {
        self.levels.push((level, maximum_experience));
        self
    }

    /// Adds a `content.awake_level` row: awake level `awake` of the character level
    /// `main_character_level`, filled by `need_maximum_experience`.
    pub fn awake_level(
        mut self,
        awake: i32,
        main_character_level: i32,
        need_maximum_experience: Exp,
    ) -> Self {
        self.awake_levels.push((
            awake,
            AwakeLevel {
                main_character_level,
                need_maximum_experience,
            },
        ));
        self
    }

    /// Adds an awake level as the awakening reads it (`content.awake_level` with its required items
    /// and bonuses, Phase 4 Task 27). The experience maximum of the level is [`Self::awake_level`].
    pub fn awake_row(mut self, awake: i32, row: crate::AwakeRow) -> Self {
        self.awake_rows.push((awake, row));
        self
    }

    /// Sets the fish, the rods and the fishing areas (Phase 4 Task 32).
    pub fn fishing(mut self, table: crate::fishing::FishingTable) -> Self {
        self.fishing = table;
        self
    }

    /// Sets the gathering tools, the nodes and the operator's chances (Phase 5 Task 15b).
    pub fn gathering(mut self, rows: crate::gathering::GatheringRows) -> Self {
        self.gathering = rows;
        self
    }

    /// Sets the professions: level lists, recipes, dismantle rules (Phase 4 Task 32).
    pub fn professions(mut self, rows: crate::profession::ProfessionRows) -> Self {
        self.professions = rows;
        self
    }

    /// Adds a `content.zone_channel_rule` row: the rules of channel `channel` of `zone`.
    pub fn channel_rule(mut self, zone: ZoneId, channel: i32, rule: ChannelRule) -> Self {
        self.channel_rules.push((zone, channel, rule));
        self
    }

    /// Adds a `content.zone_definition` row.
    pub fn zone(mut self, definition: ZoneDefinition) -> Self {
        self.zone_definitions.push(definition);
        self
    }

    /// Adds a `content.zone_map` row.
    pub fn zone_level(mut self, level: ZoneLevel) -> Self {
        self.zone_levels.push(level);
        self
    }

    /// Adds a `content.zone_entry_closed` row: the entry of `zone` is closed until `opened_by` (Phase 5
    /// Task 5b).
    pub fn closed_zone(mut self, zone: ZoneId, opened_by: &str) -> Self {
        self.closed_zones.push(crate::zone::ClosedZone {
            zone_id: zone,
            opened_by: opened_by.to_owned(),
        });
        self
    }

    /// Adds a `content.map_gate` row with its destination names (`content.map_gate_destination`).
    pub fn gate(mut self, actor: GateActor) -> Self {
        self.gate_actors.push(actor);
        self
    }

    /// Adds a `content.teleport_gate` row (a `DT_TeleportGateInfoDB` destination).
    pub fn teleport_gate(mut self, row: TeleportGate) -> Self {
        self.teleport_gates.push(row);
        self
    }

    /// Adds a `content.map_floor_gate` row with its menu (`content.map_floor_gate_destination`).
    pub fn floor_gate(mut self, actor: crate::FloorGateActor) -> Self {
        self.floor_gates.push(actor);
        self
    }

    /// Adds a `content.map_sublevel` row.
    pub fn sublevel(mut self, level_path: &str, package_name: &str) -> Self {
        self.sublevels
            .push((level_path.to_owned(), package_name.to_owned()));
        self
    }

    /// Adds a `content.map_level_setting` row of the level `level_name` whose `isTeleportSkill` is false.
    pub fn level_without_teleport_skills(mut self, level_name: &str) -> Self {
        self.levels_without_teleport_skills
            .push(level_name.to_owned());
        self
    }

    /// Adds a `content.map_level_setting` row of the level `level_name` whose `IsResetPosition` is true.
    pub fn level_resetting_position(mut self, level_name: &str) -> Self {
        self.levels_resetting_position.push(level_name.to_owned());
        self
    }

    /// Adds a `content.map_level_setting` row of the level `level_name` whose `IsAlwaysSpawnTown` is true.
    pub fn level_reviving_in_town_only(mut self, level_name: &str) -> Self {
        self.levels_reviving_in_town_only
            .push(level_name.to_owned());
        self
    }

    /// Adds a `content.map_start_point` row.
    pub fn start_point(mut self, point: StartPoint) -> Self {
        self.start_points.push(point);
        self
    }

    /// Adds a `content.npc_template` row.
    pub fn npc(mut self, template: NpcTemplate) -> Self {
        self.npc_templates.push(template);
        self
    }

    /// Adds a `content.map_replicated_actor` row of the level `level_path`.
    pub fn level_actor(mut self, level_path: &str, actor: LevelActor) -> Self {
        self.level_actors.push((level_path.to_owned(), actor));
        self
    }

    /// Adds a `content.map_npc_presentation` row of the placed NPC `actor_name` of `level_path`.
    pub fn npc_presentation(
        mut self,
        level_path: &str,
        actor_name: &str,
        values: crate::NpcPresentation,
    ) -> Self {
        self.npc_presentations
            .push((level_path.to_owned(), actor_name.to_owned(), values));
        self
    }

    /// Adds the `InitNpcClinet` values of one `content.npc_stat` row.
    pub fn npc_init_seed(mut self, seed: NpcInitSeed) -> Self {
        self.npc_init_seeds.push(seed);
        self
    }

    /// Adds a `content.item` row.
    pub fn item(mut self, item: Item) -> Self {
        self.items.push(ItemDef::from(item));
        self
    }

    /// Adds a `content.item` row with the columns of the shop, combat and loot code.
    pub fn item_def(mut self, item: ItemDef) -> Self {
        self.items.push(item);
        self
    }

    /// Adds a `content.item_base` row (the client's lookup base of the items `base / 1000 * 1000`).
    pub fn item_base(mut self, base: ItemBase) -> Self {
        self.item_bases.push(base);
        self
    }

    /// Adds a `content.npc_shop_item` row; `pieces` is its `sell_price` (the test shop's pieces).
    pub fn shop_row(mut self, group: SellingGroupId, item: ItemId, pieces: u32) -> Self {
        self.shop_rows.push((group, item, pieces));
        self
    }

    /// The highest `item_sell_percent` of any premium kind, for a content without premium rows
    /// (default 0); a higher one of the given rows wins.
    pub fn highest_sell_percent(mut self, percent: i32) -> Self {
        self.highest_sell_percent = percent;
        self
    }

    /// Adds a premium kind (`content.premium_type`).
    pub fn premium(mut self, kind: PremiumKind, row: PremiumRow) -> Self {
        self.premiums.push((kind, row));
        self
    }

    /// Adds an experience band of a premium kind (`content.premium_exp`), after the ones given before.
    pub fn premium_band(mut self, band: PremiumExpBand) -> Self {
        self.premium_bands.push(band);
        self
    }

    /// Adds every premium kind and band as the server loads them
    /// ([`server_premiums`](super::server_premiums)).
    pub fn with_premiums(mut self) -> Self {
        self.premiums.extend(super::server_premiums());
        self.premium_bands.extend(super::server_premium_bands());
        self
    }

    /// Adds a `content.monster_drop_table` row: the monster has a drop table. A `drop_table_id` other
    /// than the monster's own number fails [`ContentBuilder::build`], as it stops the loader (K143).
    pub fn drop_link(mut self, npc: NpcId, drop_table_id: i32) -> Self {
        self.drop_links.push((npc, drop_table_id));
        self
    }

    /// Adds a slot to drop table `drop_table_id`; slots keep the order they are given in.
    pub fn drop_slot(mut self, drop_table_id: i32, slot: DropSlotDef) -> Self {
        self.drop_slots.push((drop_table_id, slot));
        self
    }

    /// Adds a monster drop group with its members in member order (empty = a group without members).
    pub fn drop_group(mut self, group: DropGroupId, members: Vec<MonsterGroupMember>) -> Self {
        self.drop_groups.insert(group, members);
        self
    }

    /// Adds a `content.item_drop_limit` row.
    pub fn drop_limit(mut self, item: ItemId, limit: DropLimit) -> Self {
        self.drop_limits.push((item, limit));
        self
    }

    /// Adds a lot to `chest`; lots keep the order they are given in.
    pub fn chest_lot(mut self, chest: ItemId, lot: ChestLot) -> Self {
        self.chest_lots.push((chest, lot));
        self
    }

    /// Puts `chest` into the client's wheel list (`content.exchange_reward_info`, K313).
    pub fn wheel_chest(mut self, chest: ItemId) -> Self {
        self.wheel_chests.push(chest);
        self
    }

    /// Adds a chest group with its members in member order.
    pub fn chest_group(mut self, group: DropGroupId, members: Vec<DropMember>) -> Self {
        self.chest_groups.insert(group, members);
        self
    }

    /// Adds a `content.race_appearance_option` row.
    pub fn appearance_option(
        mut self,
        race: Race,
        list: AppearanceList,
        option: AppearanceOption,
    ) -> Self {
        self.appearance_options.push((race, list, option));
        self
    }

    /// Adds a `content.race_tattoo_option` row.
    pub fn tattoo(mut self, race: Race, tattoo: TattooOption) -> Self {
        self.tattoos.push((race, tattoo));
        self
    }

    /// Adds a `content.morph_slider_limit` row of the slider set `set`.
    pub fn morph_limit(mut self, set: &str, limit: MorphLimit) -> Self {
        self.morph_limits.push((set.to_owned(), limit));
        self
    }

    /// Adds a `content.morph_random_limit` row of the creator table `table`.
    pub fn creator_value(mut self, table: &str, value: MorphLimit) -> Self {
        self.creator_values.push((table.to_owned(), value));
        self
    }
}
