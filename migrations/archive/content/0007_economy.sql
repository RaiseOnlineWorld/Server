-- Group 14e: economy (approved 2026-12-07, K55, K56, K59, K61, K69; ruling P59; docs/data/tables/_approvals.md).
-- Fifteen imported tables: NPC shop lists, premium kinds, the client's display lists of monster drops and
-- chest contents with their pools, gathering tools and bonuses, class reduce, bonus limits, rank rewards
-- and title bonuses (specific_title_bonus_effect through the extractor title_bonus_effect). Three empty
-- designs without rows (zone_bonus, gathering_tool_bonus, item_list; K27). Nine operator tables, kind
-- server_owned (P59): created empty, never touched by the import; a copy tool fills slots and groups once
-- (K61), chances and weights stay empty until the operator enters them. 14e event_gift is not created
-- (K69: folded into 14h event_completion_reward).
-- Monster and chest pools stay in the mixed Rise column item_or_pool_id of the display lists (K51); the
-- operator tables hold an item and a drop group in two columns, exactly one set (K56).
-- Foreign keys follow the table documents (section 3). Not created here, for the final cross-group
-- migration (P64), because their targets belong to group 14f (content 0006), which is not merged yet:
-- monster_drop_info.npc_id and monster_drop_table.npc_id -> content.npc_template (npc_id), and
-- zone_bonus.zone_id -> content.zone_definition (zone_id).

CREATE TABLE content.npc_shop_item (
    selling_group_id integer NOT NULL,
    item_id integer NOT NULL,
    buy_price bigint NOT NULL,
    sell_price bigint NOT NULL,
    CONSTRAINT npc_shop_item_pkey PRIMARY KEY (selling_group_id, item_id),
    CONSTRAINT npc_shop_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX npc_shop_item_item_id_idx ON content.npc_shop_item (item_id);
COMMENT ON TABLE content.npc_shop_item IS 'Rise: SELLINGITEM';
COMMENT ON COLUMN content.npc_shop_item.selling_group_id IS 'Rise: SellingGroup';
COMMENT ON COLUMN content.npc_shop_item.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.npc_shop_item.buy_price IS 'Rise: BuyPrice';
COMMENT ON COLUMN content.npc_shop_item.sell_price IS 'Rise: SellPrice';

CREATE TABLE content.premium_type (
    premium_type smallint NOT NULL,
    experience_restore_percent integer NOT NULL,
    noah_percent integer NOT NULL,
    drop_percent integer NOT NULL,
    bonus_loyalty bigint NOT NULL,
    repair_discount_percent integer NOT NULL,
    item_sell_percent integer NOT NULL,
    upgrade_cost_discount_percent integer NOT NULL,
    teleport_cost_discount_percent integer NOT NULL,
    rune_cost_discount_percent integer NOT NULL,
    crafting_cost_discount_percent integer NOT NULL,
    free_stat_redistribution integer NOT NULL,
    free_skill_redistribution integer NOT NULL,
    maximum_weight_bonus_percent integer NOT NULL,
    auction_house_usage_limit integer NOT NULL,
    auction_house_expiration_hours integer NOT NULL,
    daily_row_assistant_gift_hours integer NOT NULL,
    solace_item_bonus_percent integer NOT NULL,
    crafting_mix_speed_bonus_percent integer NOT NULL,
    crafting_mix_experience_bonus_percent integer NOT NULL,
    gathering_turn_rate_bonus_percent integer NOT NULL,
    gathering_experience_percent_bonus integer NOT NULL,
    gathering_different_tick_rate_seconds integer NOT NULL,
    gathering_teleport_skill_tick_rate_seconds integer NOT NULL,
    gathering_channel_change_tick_rate_seconds integer NOT NULL,
    crafting_cooldown_reduce_percent integer NOT NULL,
    fishing_speed_rate_bonus_percent integer NOT NULL,
    fishing_experience_bonus_percent integer NOT NULL,
    fishing_success_rate_bonus_percent integer NOT NULL,
    gathering_double_drop_rate_bonus_percent integer NOT NULL,
    gathering_double_experience_rate_bonus_percent integer NOT NULL,
    crafting_double_experience_rate_bonus_percent integer NOT NULL,
    CONSTRAINT premium_type_pkey PRIMARY KEY (premium_type)
);
COMMENT ON TABLE content.premium_type IS 'Rise: PREMIUM_ITEM';
COMMENT ON COLUMN content.premium_type.premium_type IS 'Rise: Type';
COMMENT ON COLUMN content.premium_type.experience_restore_percent IS 'Rise: ExpRestorePercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.noah_percent IS 'Rise: NoahPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.drop_percent IS 'Rise: DropPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.bonus_loyalty IS 'Rise: BonusLoyalty';
COMMENT ON COLUMN content.premium_type.repair_discount_percent IS 'Rise: RepairDiscountPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.item_sell_percent IS 'Rise: ItemSellPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.upgrade_cost_discount_percent IS 'Rise: UpgradeCostDiscountPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.teleport_cost_discount_percent IS 'Rise: TeleportCostDiscountPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.rune_cost_discount_percent IS 'Rise: RuneCostDiscountPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.crafting_cost_discount_percent IS 'Rise: CraftingCostDiscountPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.free_stat_redistribution IS 'Rise: FreeStatRedistribution';
COMMENT ON COLUMN content.premium_type.free_skill_redistribution IS 'Rise: FreeSkillRedistribution';
COMMENT ON COLUMN content.premium_type.maximum_weight_bonus_percent IS 'Rise: MaxWeightBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.auction_house_usage_limit IS 'Rise: AuctionHouseUsageLimit';
COMMENT ON COLUMN content.premium_type.auction_house_expiration_hours IS 'Rise: AuctionHouseExpirationHours; unit: hours';
COMMENT ON COLUMN content.premium_type.daily_row_assistant_gift_hours IS 'Rise: DailyROWAssistGiftHours; unit: hours';
COMMENT ON COLUMN content.premium_type.solace_item_bonus_percent IS 'Rise: SolaceItemBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.crafting_mix_speed_bonus_percent IS 'Rise: CraftingMixSpeedBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.crafting_mix_experience_bonus_percent IS 'Rise: CraftingMixExpBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.gathering_turn_rate_bonus_percent IS 'Rise: GatheringTurnRateBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.gathering_experience_percent_bonus IS 'Rise: GatheringXPPercentBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.gathering_different_tick_rate_seconds IS 'Rise: GatheringDifferentTickRate; unit: seconds';
COMMENT ON COLUMN content.premium_type.gathering_teleport_skill_tick_rate_seconds IS 'Rise: GatheringTeleportSkillTickRate; unit: seconds';
COMMENT ON COLUMN content.premium_type.gathering_channel_change_tick_rate_seconds IS 'Rise: GatheringChannelChangeTickRate; unit: seconds';
COMMENT ON COLUMN content.premium_type.crafting_cooldown_reduce_percent IS 'Rise: CraftingCDReducePercent; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.fishing_speed_rate_bonus_percent IS 'Rise: FishingSpeedRateBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.fishing_experience_bonus_percent IS 'Rise: FishingXPBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.fishing_success_rate_bonus_percent IS 'Rise: FishingSuccessRateBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.gathering_double_drop_rate_bonus_percent IS 'Rise: GatheringDoubleDropRateBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.gathering_double_experience_rate_bonus_percent IS 'Rise: GatheringDoubleXPRateBonus; unit: percent x 1';
COMMENT ON COLUMN content.premium_type.crafting_double_experience_rate_bonus_percent IS 'Rise: CraftingDoubleXPRateBonus; unit: percent x 1';

CREATE TABLE content.premium_exp (
    premium_exp_id integer NOT NULL,
    premium_type smallint NOT NULL,
    minimum_level smallint NOT NULL,
    maximum_level smallint NOT NULL,
    percent integer NOT NULL,
    CONSTRAINT premium_exp_pkey PRIMARY KEY (premium_exp_id),
    CONSTRAINT premium_exp_premium_type_fkey FOREIGN KEY (premium_type) REFERENCES content.premium_type (premium_type) ON DELETE RESTRICT
);
CREATE INDEX premium_exp_premium_type_idx ON content.premium_exp (premium_type);
COMMENT ON TABLE content.premium_exp IS 'Rise: PREMIUM_ITEM_EXP';
COMMENT ON COLUMN content.premium_exp.premium_exp_id IS 'Rise: nIndex';
COMMENT ON COLUMN content.premium_exp.premium_type IS 'Rise: Type';
COMMENT ON COLUMN content.premium_exp.minimum_level IS 'Rise: MinLevel';
COMMENT ON COLUMN content.premium_exp.maximum_level IS 'Rise: MaxLevel';
COMMENT ON COLUMN content.premium_exp.percent IS 'Rise: sPercent; unit: percent x 1';

CREATE TABLE content.monster_drop_info (
    monster_drop_info_id integer NOT NULL,
    npc_id integer NOT NULL,
    item_or_pool_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    server_id text NOT NULL,
    CONSTRAINT monster_drop_info_pkey PRIMARY KEY (monster_drop_info_id)
);
CREATE INDEX monster_drop_info_npc_id_idx ON content.monster_drop_info (npc_id);
CREATE INDEX monster_drop_info_item_or_pool_id_idx ON content.monster_drop_info (item_or_pool_id);
COMMENT ON TABLE content.monster_drop_info IS 'Rise: RATE_INFO_MONSTER';
COMMENT ON COLUMN content.monster_drop_info.monster_drop_info_id IS 'Rise: id';
COMMENT ON COLUMN content.monster_drop_info.npc_id IS 'Rise: MonsterID';
COMMENT ON COLUMN content.monster_drop_info.item_or_pool_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.monster_drop_info.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.monster_drop_info.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.monster_drop_info.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.monster_drop_info.server_id IS 'Rise: ServerID';

CREATE TABLE content.monster_drop_pool_item (
    monster_drop_pool_item_id integer NOT NULL,
    monster_drop_pool_id integer NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    server_id text NOT NULL,
    CONSTRAINT monster_drop_pool_item_pkey PRIMARY KEY (monster_drop_pool_item_id),
    CONSTRAINT monster_drop_pool_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX monster_drop_pool_item_monster_drop_pool_id_idx ON content.monster_drop_pool_item (monster_drop_pool_id);
CREATE INDEX monster_drop_pool_item_item_id_idx ON content.monster_drop_pool_item (item_id);
COMMENT ON TABLE content.monster_drop_pool_item IS 'Rise: RATE_INFO_MONSTER_POOL';
COMMENT ON COLUMN content.monster_drop_pool_item.monster_drop_pool_item_id IS 'Rise: id';
COMMENT ON COLUMN content.monster_drop_pool_item.monster_drop_pool_id IS 'Rise: PoolID';
COMMENT ON COLUMN content.monster_drop_pool_item.item_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.monster_drop_pool_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.monster_drop_pool_item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.monster_drop_pool_item.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.monster_drop_pool_item.server_id IS 'Rise: ServerID';

CREATE TABLE content.exchange_reward_info (
    exchange_reward_info_id integer NOT NULL,
    exchange_item_id integer NOT NULL,
    item_or_pool_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    server_id text NOT NULL,
    CONSTRAINT exchange_reward_info_pkey PRIMARY KEY (exchange_reward_info_id),
    CONSTRAINT exchange_reward_info_exchange_item_id_fkey FOREIGN KEY (exchange_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX exchange_reward_info_exchange_item_id_idx ON content.exchange_reward_info (exchange_item_id);
CREATE INDEX exchange_reward_info_item_or_pool_id_idx ON content.exchange_reward_info (item_or_pool_id);
COMMENT ON TABLE content.exchange_reward_info IS 'Rise: RATE_INFO_EXCHANGE';
COMMENT ON COLUMN content.exchange_reward_info.exchange_reward_info_id IS 'Rise: id';
COMMENT ON COLUMN content.exchange_reward_info.exchange_item_id IS 'Rise: ExchangeID';
COMMENT ON COLUMN content.exchange_reward_info.item_or_pool_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.exchange_reward_info.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.exchange_reward_info.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.exchange_reward_info.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.exchange_reward_info.server_id IS 'Rise: ServerID';

CREATE TABLE content.exchange_pool_item (
    exchange_pool_item_id integer NOT NULL,
    exchange_pool_id integer NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    server_id text NOT NULL,
    CONSTRAINT exchange_pool_item_pkey PRIMARY KEY (exchange_pool_item_id),
    CONSTRAINT exchange_pool_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX exchange_pool_item_exchange_pool_id_idx ON content.exchange_pool_item (exchange_pool_id);
CREATE INDEX exchange_pool_item_item_id_idx ON content.exchange_pool_item (item_id);
COMMENT ON TABLE content.exchange_pool_item IS 'Rise: RATE_INFO_EXCHANGE_POOL';
COMMENT ON COLUMN content.exchange_pool_item.exchange_pool_item_id IS 'Rise: id';
COMMENT ON COLUMN content.exchange_pool_item.exchange_pool_id IS 'Rise: PoolID';
COMMENT ON COLUMN content.exchange_pool_item.item_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.exchange_pool_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.exchange_pool_item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.exchange_pool_item.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.exchange_pool_item.server_id IS 'Rise: ServerID';

CREATE TABLE content.gathering_tool (
    item_id integer NOT NULL,
    item_kind integer NOT NULL,
    item_quality integer NOT NULL,
    item_grade integer NOT NULL,
    item_level integer NOT NULL,
    player_level_minimum integer NOT NULL,
    player_level_maximum integer NOT NULL,
    gathering_level_minimum integer NOT NULL,
    gathering_level_maximum integer NOT NULL,
    crafting_type integer NOT NULL,
    speed_bonus_percent integer NOT NULL,
    experience_bonus_percent integer NOT NULL,
    can_upgradeable integer NOT NULL,
    CONSTRAINT gathering_tool_pkey PRIMARY KEY (item_id),
    CONSTRAINT gathering_tool_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.gathering_tool IS 'Rise: GATHERING_TOOLS';
COMMENT ON COLUMN content.gathering_tool.item_id IS 'Rise: Id';
COMMENT ON COLUMN content.gathering_tool.item_kind IS 'Rise: ItemKind; enum: EItemClass';
COMMENT ON COLUMN content.gathering_tool.item_quality IS 'Rise: ItemQuality; enum: EItemClassQuality';
COMMENT ON COLUMN content.gathering_tool.item_grade IS 'Rise: ItemGrade';
COMMENT ON COLUMN content.gathering_tool.item_level IS 'Rise: ItemLevel';
COMMENT ON COLUMN content.gathering_tool.player_level_minimum IS 'Rise: PlayerLevelMin';
COMMENT ON COLUMN content.gathering_tool.player_level_maximum IS 'Rise: PlayerLevelMax';
COMMENT ON COLUMN content.gathering_tool.gathering_level_minimum IS 'Rise: GatheringLevelMin';
COMMENT ON COLUMN content.gathering_tool.gathering_level_maximum IS 'Rise: GatheringLevelMax';
COMMENT ON COLUMN content.gathering_tool.crafting_type IS 'Rise: CraftingType; enum: CraftSytemType';
COMMENT ON COLUMN content.gathering_tool.speed_bonus_percent IS 'Rise: SpeedBonus; unit: percent x 1';
COMMENT ON COLUMN content.gathering_tool.experience_bonus_percent IS 'Rise: XPBonus; unit: percent x 1';
COMMENT ON COLUMN content.gathering_tool.can_upgradeable IS 'Rise: CanUpgradeable';

CREATE TABLE content.gathering_class_bonus (
    gathering_class_bonus_id integer NOT NULL,
    description text NOT NULL,
    gathering_type integer NOT NULL,
    warrior_turn_speed_percent integer NOT NULL,
    rogue_turn_speed_percent integer NOT NULL,
    mage_turn_speed_percent integer NOT NULL,
    priest_turn_speed_percent integer NOT NULL,
    CONSTRAINT gathering_class_bonus_pkey PRIMARY KEY (gathering_type),
    CONSTRAINT gathering_class_bonus_gathering_class_bonus_id_key UNIQUE (gathering_class_bonus_id)
);
COMMENT ON TABLE content.gathering_class_bonus IS 'Rise: GATHERING_BONUS';
COMMENT ON COLUMN content.gathering_class_bonus.gathering_class_bonus_id IS 'Rise: Id';
COMMENT ON COLUMN content.gathering_class_bonus.description IS 'Rise: description';
COMMENT ON COLUMN content.gathering_class_bonus.gathering_type IS 'Rise: gathering_type; enum: CraftSytemType';
COMMENT ON COLUMN content.gathering_class_bonus.warrior_turn_speed_percent IS 'Rise: warrior_turn_speed_percent; unit: percent x 1';
COMMENT ON COLUMN content.gathering_class_bonus.rogue_turn_speed_percent IS 'Rise: rogue_turn_speed_percent; unit: percent x 1';
COMMENT ON COLUMN content.gathering_class_bonus.mage_turn_speed_percent IS 'Rise: mage_turn_speed_percent; unit: percent x 1';
COMMENT ON COLUMN content.gathering_class_bonus.priest_turn_speed_percent IS 'Rise: priest_turn_speed_percent; unit: percent x 1';

CREATE TABLE content.class_reduce (
    class_type integer NOT NULL,
    description text NOT NULL,
    shield_defense_rate_percent integer NOT NULL,
    CONSTRAINT class_reduce_pkey PRIMARY KEY (class_type)
);
COMMENT ON TABLE content.class_reduce IS 'Rise: CLASS_REDUCE';
COMMENT ON COLUMN content.class_reduce.class_type IS 'Rise: _load_index; enum: CharacterClass';
COMMENT ON COLUMN content.class_reduce.description IS 'Rise: Description';
COMMENT ON COLUMN content.class_reduce.shield_defense_rate_percent IS 'Rise: ShieldDefenseRate; unit: percent x 1';

CREATE TABLE content.bonus_clamp_limit (
    bonus_type integer NOT NULL,
    description text NOT NULL,
    minimum_clamp integer NOT NULL,
    maximum_clamp integer NOT NULL,
    minimum_clamp_percent integer NOT NULL,
    maximum_clamp_percent integer NOT NULL,
    CONSTRAINT bonus_clamp_limit_pkey PRIMARY KEY (bonus_type)
);
COMMENT ON TABLE content.bonus_clamp_limit IS 'Rise: BONUS_CLAMPLIMIT';
COMMENT ON COLUMN content.bonus_clamp_limit.bonus_type IS 'Rise: Id; enum: EExternalBonusTypes';
COMMENT ON COLUMN content.bonus_clamp_limit.description IS 'Rise: Description';
COMMENT ON COLUMN content.bonus_clamp_limit.minimum_clamp IS 'Rise: MinClamp';
COMMENT ON COLUMN content.bonus_clamp_limit.maximum_clamp IS 'Rise: MaxClamp';
COMMENT ON COLUMN content.bonus_clamp_limit.minimum_clamp_percent IS 'Rise: MinClampPercent; unit: percent x 1';
COMMENT ON COLUMN content.bonus_clamp_limit.maximum_clamp_percent IS 'Rise: MaxClampPercent; unit: percent x 1';

CREATE TABLE content.bonus_max_limit (
    limit_type integer NOT NULL,
    description text NOT NULL,
    value integer NOT NULL,
    CONSTRAINT bonus_max_limit_pkey PRIMARY KEY (limit_type)
);
COMMENT ON TABLE content.bonus_max_limit IS 'Rise: BONUS_MAXLIMIT';
COMMENT ON COLUMN content.bonus_max_limit.limit_type IS 'Rise: Id; enum: EBonusMaximumLimitType';
COMMENT ON COLUMN content.bonus_max_limit.description IS 'Rise: Description';
COMMENT ON COLUMN content.bonus_max_limit.value IS 'Rise: Value';

CREATE TABLE content.rank_reward (
    rank_reward_id integer NOT NULL,
    reward_group_id integer NOT NULL,
    ranking_index integer NOT NULL,
    zone_id integer NOT NULL,
    nation integer NOT NULL,
    player_job integer NOT NULL,
    item_id integer NOT NULL,
    item_duration integer NOT NULL,
    item_count integer NOT NULL,
    rune_type integer NOT NULL,
    item_flag integer NOT NULL,
    item_expiration_time integer NOT NULL,
    drop_rate integer NOT NULL,
    CONSTRAINT rank_reward_pkey PRIMARY KEY (rank_reward_id),
    CONSTRAINT rank_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX rank_reward_item_id_idx ON content.rank_reward (item_id);
COMMENT ON TABLE content.rank_reward IS 'Rise: RANK_REWARDS';
COMMENT ON COLUMN content.rank_reward.rank_reward_id IS 'Rise: Id';
COMMENT ON COLUMN content.rank_reward.reward_group_id IS 'Rise: GroupID';
COMMENT ON COLUMN content.rank_reward.ranking_index IS 'Rise: RankingIndex';
COMMENT ON COLUMN content.rank_reward.zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.rank_reward.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.rank_reward.player_job IS 'Rise: PlayerJob';
COMMENT ON COLUMN content.rank_reward.item_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.rank_reward.item_duration IS 'Rise: ItemDuration; unit: unresolved';
COMMENT ON COLUMN content.rank_reward.item_count IS 'Rise: ItemCount';
COMMENT ON COLUMN content.rank_reward.rune_type IS 'Rise: RuinType';
COMMENT ON COLUMN content.rank_reward.item_flag IS 'Rise: ItemFlag; enum: ItemFlag';
COMMENT ON COLUMN content.rank_reward.item_expiration_time IS 'Rise: ItemExpirationTime';
COMMENT ON COLUMN content.rank_reward.drop_rate IS 'Rise: DropRate; unit: unresolved';

CREATE TABLE content.specific_title_bonus (
    specific_title_bonus_id integer NOT NULL,
    title text NOT NULL,
    rank_index integer NOT NULL,
    rank_type integer NOT NULL,
    description text NOT NULL,
    status integer NOT NULL,
    CONSTRAINT specific_title_bonus_pkey PRIMARY KEY (specific_title_bonus_id),
    CONSTRAINT specific_title_bonus_rank_type_rank_index_key UNIQUE (rank_type, rank_index)
);
COMMENT ON TABLE content.specific_title_bonus IS 'Rise: SPESIFIC_TITLE_BONUS';
COMMENT ON COLUMN content.specific_title_bonus.specific_title_bonus_id IS 'Rise: Id';
COMMENT ON COLUMN content.specific_title_bonus.title IS 'Rise: title';
COMMENT ON COLUMN content.specific_title_bonus.rank_index IS 'Rise: rank_idx';
COMMENT ON COLUMN content.specific_title_bonus.rank_type IS 'Rise: rank_type; enum: EPlayerRankingGroups';
COMMENT ON COLUMN content.specific_title_bonus.description IS 'Rise: description';
COMMENT ON COLUMN content.specific_title_bonus.status IS 'Rise: status';

CREATE TABLE content.specific_title_bonus_effect (
    specific_title_bonus_id integer NOT NULL,
    bonus_type integer NOT NULL,
    value integer NOT NULL,
    is_percent boolean NOT NULL,
    CONSTRAINT specific_title_bonus_effect_pkey PRIMARY KEY (specific_title_bonus_id, bonus_type),
    CONSTRAINT specific_title_bonus_effect_specific_title_bonus_id_fkey FOREIGN KEY (specific_title_bonus_id) REFERENCES content.specific_title_bonus (specific_title_bonus_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.specific_title_bonus_effect IS 'Rise: SPESIFIC_TITLE_BONUS.bonus (titleBonuses)';
COMMENT ON COLUMN content.specific_title_bonus_effect.specific_title_bonus_id IS 'Rise: Id';
COMMENT ON COLUMN content.specific_title_bonus_effect.bonus_type IS 'Rise: tag; enum: EExternalBonusTypes';
COMMENT ON COLUMN content.specific_title_bonus_effect.value IS 'Rise: value';
COMMENT ON COLUMN content.specific_title_bonus_effect.is_percent IS 'Rise: isPercent';

CREATE TABLE content.zone_bonus (
    zone_id integer NOT NULL,
    experience_percent smallint NOT NULL,
    noah_percent smallint NOT NULL,
    loyalty_percent smallint NOT NULL,
    CONSTRAINT zone_bonus_pkey PRIMARY KEY (zone_id),
    CONSTRAINT zone_bonus_experience_percent_check CHECK (experience_percent >= 0),
    CONSTRAINT zone_bonus_noah_percent_check CHECK (noah_percent >= 0),
    CONSTRAINT zone_bonus_loyalty_percent_check CHECK (loyalty_percent >= 0)
);
COMMENT ON TABLE content.zone_bonus IS 'Rise: ZONE_BONUS; no rows (K27)';
COMMENT ON COLUMN content.zone_bonus.zone_id IS 'Rise: nZoneNo';
COMMENT ON COLUMN content.zone_bonus.experience_percent IS 'Rise: nExpPercent; unit: percent x 1';
COMMENT ON COLUMN content.zone_bonus.noah_percent IS 'Rise: nNoahPercent; unit: percent x 1';
COMMENT ON COLUMN content.zone_bonus.loyalty_percent IS 'Rise: nLoyaltyPercent; unit: percent x 1';

CREATE TABLE content.gathering_tool_bonus (
    gathering_tool_bonus_id integer NOT NULL,
    item_kind integer NOT NULL,
    item_quality integer NOT NULL,
    item_grade integer NOT NULL,
    speed_bonus_percent integer NOT NULL,
    experience_bonus_percent integer NOT NULL,
    CONSTRAINT gathering_tool_bonus_pkey PRIMARY KEY (gathering_tool_bonus_id),
    CONSTRAINT gathering_tool_bonus_item_grade_check CHECK (item_grade BETWEEN 0 AND 10),
    CONSTRAINT gathering_tool_bonus_speed_bonus_percent_check CHECK (speed_bonus_percent >= 0),
    CONSTRAINT gathering_tool_bonus_experience_bonus_percent_check CHECK (experience_bonus_percent >= 0)
);
COMMENT ON TABLE content.gathering_tool_bonus IS 'Rise: GATHERING_TOOLBONUS; no rows (K27)';
COMMENT ON COLUMN content.gathering_tool_bonus.gathering_tool_bonus_id IS 'Rise: Id';
COMMENT ON COLUMN content.gathering_tool_bonus.item_kind IS 'Rise: ItemKind; enum: EItemClass';
COMMENT ON COLUMN content.gathering_tool_bonus.item_quality IS 'Rise: ItemQuality; enum: EItemClassQuality';
COMMENT ON COLUMN content.gathering_tool_bonus.item_grade IS 'Rise: ItemGrade';
COMMENT ON COLUMN content.gathering_tool_bonus.speed_bonus_percent IS 'Rise: SpeedBonus; unit: percent x 1';
COMMENT ON COLUMN content.gathering_tool_bonus.experience_bonus_percent IS 'Rise: XPBonus; unit: percent x 1';

CREATE TABLE content.item_list (
    item_id integer NOT NULL,
    name text,
    CONSTRAINT item_list_pkey PRIMARY KEY (item_id),
    CONSTRAINT item_list_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.item_list IS 'Rise: ItemList; no rows (K27)';
COMMENT ON COLUMN content.item_list.item_id IS 'Rise: Num';
COMMENT ON COLUMN content.item_list.name IS 'Rise: Name';

CREATE TABLE content.upgrade_rate (
    upgrade_rate_id integer NOT NULL,
    item_type integer NOT NULL,
    item_class integer NOT NULL,
    item_grade integer NOT NULL,
    item_sub_grade integer NOT NULL,
    required_item_id integer NOT NULL,
    rate_basis_points integer NOT NULL,
    boosted_rate_basis_points integer NOT NULL,
    server_id text NOT NULL,
    CONSTRAINT upgrade_rate_pkey PRIMARY KEY (upgrade_rate_id),
    CONSTRAINT upgrade_rate_lookup_key UNIQUE (item_type, item_class, item_grade, item_sub_grade, required_item_id, server_id),
    CONSTRAINT upgrade_rate_required_item_id_fkey FOREIGN KEY (required_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT upgrade_rate_item_type_check CHECK (item_type BETWEEN 1 AND 4),
    CONSTRAINT upgrade_rate_item_grade_check CHECK (item_grade BETWEEN 0 AND 10),
    CONSTRAINT upgrade_rate_item_sub_grade_check CHECK (item_sub_grade BETWEEN 0 AND 10 AND (item_sub_grade = 0 OR item_class IN (5, 35, 38, 41))),
    CONSTRAINT upgrade_rate_rate_basis_points_check CHECK (rate_basis_points BETWEEN 0 AND 10000),
    CONSTRAINT upgrade_rate_boosted_rate_basis_points_check CHECK (boosted_rate_basis_points BETWEEN 0 AND 10000),
    CONSTRAINT upgrade_rate_server_id_check CHECK (server_id ~ '^[0-9]+(,[0-9]+)*$')
);
CREATE INDEX upgrade_rate_required_item_id_idx ON content.upgrade_rate (required_item_id);
COMMENT ON TABLE content.upgrade_rate IS 'Rise: RATE_INFO_UPGRADE; operator table (K61), never written by the import';
COMMENT ON COLUMN content.upgrade_rate.upgrade_rate_id IS 'Rise: id';
COMMENT ON COLUMN content.upgrade_rate.item_type IS 'Rise: ItemType';
COMMENT ON COLUMN content.upgrade_rate.item_class IS 'Rise: ItemClass; enum: EItemClassQuality';
COMMENT ON COLUMN content.upgrade_rate.item_grade IS 'Rise: ItemGrade';
COMMENT ON COLUMN content.upgrade_rate.item_sub_grade IS 'Rise: ItemSubGrade';
COMMENT ON COLUMN content.upgrade_rate.required_item_id IS 'Rise: ReqItem';
COMMENT ON COLUMN content.upgrade_rate.rate_basis_points IS 'Rise: Rate; unit: basis points';
COMMENT ON COLUMN content.upgrade_rate.boosted_rate_basis_points IS 'Rise: BoostedRate; unit: basis points';
COMMENT ON COLUMN content.upgrade_rate.server_id IS 'Rise: ServerID';

CREATE TABLE content.monster_drop_table (
    npc_id integer NOT NULL,
    drop_table_id integer NOT NULL,
    CONSTRAINT monster_drop_table_pkey PRIMARY KEY (npc_id)
);
CREATE INDEX monster_drop_table_drop_table_id_idx ON content.monster_drop_table (drop_table_id);
COMMENT ON TABLE content.monster_drop_table IS 'Rise: SDK NpcTable.m_iItem; operator table (K61), never written by the import';
COMMENT ON COLUMN content.monster_drop_table.npc_id IS 'Rise: m_sSid';
COMMENT ON COLUMN content.monster_drop_table.drop_table_id IS 'Rise: m_iItem';

CREATE TABLE content.monster_drop_group (
    drop_group_id integer NOT NULL,
    description text,
    CONSTRAINT monster_drop_group_pkey PRIMARY KEY (drop_group_id),
    CONSTRAINT monster_drop_group_drop_group_id_check CHECK (drop_group_id >= 1)
);
COMMENT ON TABLE content.monster_drop_group IS 'server: new; drop groups of the monster drop slots (K56); operator table (K61), never written by the import';
COMMENT ON COLUMN content.monster_drop_group.drop_group_id IS 'server: new';
COMMENT ON COLUMN content.monster_drop_group.description IS 'server: new';

CREATE TABLE content.monster_drop_slot (
    drop_table_id integer NOT NULL,
    slot_number smallint NOT NULL,
    item_id integer,
    drop_group_id integer,
    drop_rate integer,
    rune_type integer NOT NULL,
    CONSTRAINT monster_drop_slot_pkey PRIMARY KEY (drop_table_id, slot_number),
    CONSTRAINT monster_drop_slot_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT monster_drop_slot_drop_group_id_fkey FOREIGN KEY (drop_group_id) REFERENCES content.monster_drop_group (drop_group_id) ON DELETE RESTRICT,
    CONSTRAINT monster_drop_slot_target_check CHECK (num_nonnulls(item_id, drop_group_id) = 1),
    CONSTRAINT monster_drop_slot_slot_number_check CHECK (slot_number >= 1),
    CONSTRAINT monster_drop_slot_drop_rate_check CHECK (drop_rate >= 0)
);
CREATE INDEX monster_drop_slot_item_id_idx ON content.monster_drop_slot (item_id);
CREATE INDEX monster_drop_slot_drop_group_id_idx ON content.monster_drop_slot (drop_group_id);
COMMENT ON TABLE content.monster_drop_slot IS 'Rise: SDK KMONSTERITEMTABLE; operator table (K61), never written by the import';
COMMENT ON COLUMN content.monster_drop_slot.drop_table_id IS 'Rise: sIndex';
COMMENT ON COLUMN content.monster_drop_slot.slot_number IS 'server: new';
COMMENT ON COLUMN content.monster_drop_slot.item_id IS 'Rise: iItem';
COMMENT ON COLUMN content.monster_drop_slot.drop_group_id IS 'Rise: iItem';
COMMENT ON COLUMN content.monster_drop_slot.drop_rate IS 'Rise: sPercent; unit: unresolved';
COMMENT ON COLUMN content.monster_drop_slot.rune_type IS 'Rise: RuinType';

CREATE TABLE content.monster_drop_group_item (
    drop_group_id integer NOT NULL,
    member_number smallint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    weight integer NOT NULL,
    CONSTRAINT monster_drop_group_item_pkey PRIMARY KEY (drop_group_id, member_number),
    CONSTRAINT monster_drop_group_item_drop_group_id_fkey FOREIGN KEY (drop_group_id) REFERENCES content.monster_drop_group (drop_group_id) ON DELETE RESTRICT,
    CONSTRAINT monster_drop_group_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT monster_drop_group_item_weight_check CHECK (weight > 0),
    CONSTRAINT monster_drop_group_item_amount_check CHECK (amount >= 1),
    CONSTRAINT monster_drop_group_item_member_number_check CHECK (member_number >= 1)
);
CREATE INDEX monster_drop_group_item_item_id_idx ON content.monster_drop_group_item (item_id);
COMMENT ON TABLE content.monster_drop_group_item IS 'server: new; members of a monster drop group, with weights (K56); operator table (K61), never written by the import';
COMMENT ON COLUMN content.monster_drop_group_item.drop_group_id IS 'server: new';
COMMENT ON COLUMN content.monster_drop_group_item.member_number IS 'server: new';
COMMENT ON COLUMN content.monster_drop_group_item.item_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.monster_drop_group_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.monster_drop_group_item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.monster_drop_group_item.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.monster_drop_group_item.weight IS 'server: new';

CREATE TABLE content.exchange_reward_group (
    drop_group_id integer NOT NULL,
    description text,
    CONSTRAINT exchange_reward_group_pkey PRIMARY KEY (drop_group_id),
    CONSTRAINT exchange_reward_group_drop_group_id_check CHECK (drop_group_id >= 1)
);
COMMENT ON TABLE content.exchange_reward_group IS 'server: new; groups of the chest lots (K56); operator table (K61), never written by the import';
COMMENT ON COLUMN content.exchange_reward_group.drop_group_id IS 'server: new';
COMMENT ON COLUMN content.exchange_reward_group.description IS 'server: new';

CREATE TABLE content.exchange_reward (
    exchange_reward_id integer NOT NULL,
    required_item_id integer NOT NULL,
    slot_number smallint NOT NULL,
    group_description text NOT NULL,
    zone_id integer NOT NULL,
    nation integer NOT NULL,
    level_minimum smallint NOT NULL,
    level_maximum smallint NOT NULL,
    item_id integer,
    drop_group_id integer,
    item_duration integer,
    item_count integer,
    rune_type integer NOT NULL,
    item_flag smallint NOT NULL,
    item_expiration integer,
    weight integer,
    chance_basis_points integer,
    is_active boolean NOT NULL,
    CONSTRAINT exchange_reward_pkey PRIMARY KEY (exchange_reward_id),
    CONSTRAINT exchange_reward_required_item_id_slot_number_key UNIQUE (required_item_id, slot_number),
    CONSTRAINT exchange_reward_required_item_id_fkey FOREIGN KEY (required_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT exchange_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT exchange_reward_drop_group_id_fkey FOREIGN KEY (drop_group_id) REFERENCES content.exchange_reward_group (drop_group_id) ON DELETE RESTRICT,
    CONSTRAINT exchange_reward_target_check CHECK (num_nonnulls(item_id, drop_group_id) = 1),
    CONSTRAINT exchange_reward_level_minimum_check CHECK (level_minimum <= level_maximum),
    CONSTRAINT exchange_reward_item_attributes_check CHECK ((item_id IS NULL AND num_nonnulls(item_count, item_duration, item_expiration) = 0) OR (item_id IS NOT NULL AND num_nulls(item_count, item_duration, item_expiration) = 0)),
    CONSTRAINT exchange_reward_item_count_check CHECK (item_count >= 1),
    CONSTRAINT exchange_reward_chance_or_weight_check CHECK (NOT (weight IS NOT NULL AND chance_basis_points IS NOT NULL)),
    CONSTRAINT exchange_reward_weight_check CHECK (weight > 0),
    CONSTRAINT exchange_reward_chance_basis_points_check CHECK (chance_basis_points BETWEEN 1 AND 10000)
);
CREATE INDEX exchange_reward_item_id_idx ON content.exchange_reward (item_id);
CREATE INDEX exchange_reward_drop_group_id_idx ON content.exchange_reward (drop_group_id);
COMMENT ON TABLE content.exchange_reward IS 'Rise: SDK EXCHANGE_ITEM_GROUP; operator table (K61), never written by the import';
COMMENT ON COLUMN content.exchange_reward.exchange_reward_id IS 'Rise: ID';
COMMENT ON COLUMN content.exchange_reward.required_item_id IS 'Rise: RequiredID';
COMMENT ON COLUMN content.exchange_reward.slot_number IS 'server: new';
COMMENT ON COLUMN content.exchange_reward.group_description IS 'Rise: GroupDescription';
COMMENT ON COLUMN content.exchange_reward.zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.exchange_reward.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.exchange_reward.level_minimum IS 'Rise: LevelMin';
COMMENT ON COLUMN content.exchange_reward.level_maximum IS 'Rise: LevelMax';
COMMENT ON COLUMN content.exchange_reward.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.exchange_reward.drop_group_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.exchange_reward.item_duration IS 'Rise: ItemDuration; unit: unresolved';
COMMENT ON COLUMN content.exchange_reward.item_count IS 'Rise: ItemCount';
COMMENT ON COLUMN content.exchange_reward.rune_type IS 'Rise: RuinType';
COMMENT ON COLUMN content.exchange_reward.item_flag IS 'Rise: ItemFlag; enum: ItemFlag';
COMMENT ON COLUMN content.exchange_reward.item_expiration IS 'Rise: ItemExpiration';
COMMENT ON COLUMN content.exchange_reward.weight IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.exchange_reward.chance_basis_points IS 'server: new; unit: basis points';
COMMENT ON COLUMN content.exchange_reward.is_active IS 'Rise: Status';

CREATE TABLE content.exchange_reward_group_item (
    drop_group_id integer NOT NULL,
    member_number smallint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    weight integer NOT NULL,
    CONSTRAINT exchange_reward_group_item_pkey PRIMARY KEY (drop_group_id, member_number),
    CONSTRAINT exchange_reward_group_item_drop_group_id_fkey FOREIGN KEY (drop_group_id) REFERENCES content.exchange_reward_group (drop_group_id) ON DELETE RESTRICT,
    CONSTRAINT exchange_reward_group_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT exchange_reward_group_item_weight_check CHECK (weight > 0),
    CONSTRAINT exchange_reward_group_item_amount_check CHECK (amount >= 1),
    CONSTRAINT exchange_reward_group_item_member_number_check CHECK (member_number >= 1)
);
CREATE INDEX exchange_reward_group_item_item_id_idx ON content.exchange_reward_group_item (item_id);
COMMENT ON TABLE content.exchange_reward_group_item IS 'server: new; members of a chest group, with weights (K56); operator table (K61), never written by the import';
COMMENT ON COLUMN content.exchange_reward_group_item.drop_group_id IS 'server: new';
COMMENT ON COLUMN content.exchange_reward_group_item.member_number IS 'server: new';
COMMENT ON COLUMN content.exchange_reward_group_item.item_id IS 'Rise: ItemID';
COMMENT ON COLUMN content.exchange_reward_group_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.exchange_reward_group_item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.exchange_reward_group_item.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.exchange_reward_group_item.weight IS 'server: new';

CREATE TABLE content.item_drop_limit (
    item_id integer NOT NULL,
    item_maximum_drop integer NOT NULL,
    reset_minutes integer NOT NULL,
    item_rune_maximum_drop integer NOT NULL,
    reset_rune_minutes integer NOT NULL,
    CONSTRAINT item_drop_limit_pkey PRIMARY KEY (item_id),
    CONSTRAINT item_drop_limit_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT item_drop_limit_item_maximum_drop_check CHECK (item_maximum_drop >= 0),
    CONSTRAINT item_drop_limit_item_rune_maximum_drop_check CHECK (item_rune_maximum_drop >= 0),
    CONSTRAINT item_drop_limit_reset_minutes_check CHECK (reset_minutes > 0),
    CONSTRAINT item_drop_limit_reset_rune_minutes_check CHECK (reset_rune_minutes > 0)
);
COMMENT ON TABLE content.item_drop_limit IS 'Rise: SDK DopLimit; operator table (K61), never written by the import';
COMMENT ON COLUMN content.item_drop_limit.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.item_drop_limit.item_maximum_drop IS 'Rise: ItemMaxDrop';
COMMENT ON COLUMN content.item_drop_limit.reset_minutes IS 'Rise: ResetMinutes; unit: minutes';
COMMENT ON COLUMN content.item_drop_limit.item_rune_maximum_drop IS 'Rise: ItemRuinMaxDrop';
COMMENT ON COLUMN content.item_drop_limit.reset_rune_minutes IS 'Rise: ResetRuinMinutes; unit: minutes';
