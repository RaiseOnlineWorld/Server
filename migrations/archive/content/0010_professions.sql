-- Group 14i (professions: crafting, gathering, fishing, dismantling), content tables:
-- docs/data/tables/<table>.md, mappings in docs/data/mapping, sources docs/data/profession-sources.md.
-- Approved 2026-12-07 (K60, K70). Imported tables are written only by ro-import (extractors
-- pak_data_asset, pak_datatable, level_actor and the RAM table MMOCraftInfoLevel_ExpLevel);
-- gathering_item and gathering_item_group are operator tables (server_owned), created empty.
-- Column order = mapping order. map_gathering_node.gathering_object_id has no foreign key: 40 placed
-- nodes name objects 3005 / 3007 that DT_GatheringObjectInfo lacks; the import report counts them
-- (checked reference). The name of the node drop -> tool key is shortened to fit 63 characters.

CREATE TABLE content.profession (
    profession_asset text NOT NULL,
    crafting_type smallint NOT NULL,
    profession_group smallint NOT NULL,
    CONSTRAINT profession_pkey PRIMARY KEY (profession_asset),
    CONSTRAINT profession_crafting_type_key UNIQUE (crafting_type)
);

COMMENT ON TABLE content.profession IS 'Rise: data asset class MMOCraftInfoLevel';
COMMENT ON COLUMN content.profession.profession_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.profession.crafting_type IS 'Rise: Type; enum: CraftSytemType';
COMMENT ON COLUMN content.profession.profession_group IS 'Rise: CraftGrup; enum: CraftSytemGrup';

CREATE TABLE content.profession_level (
    profession_asset text NOT NULL,
    level integer NOT NULL,
    minimum_experience bigint NOT NULL,
    maximum_experience bigint NOT NULL,
    crafting_group text NOT NULL,
    CONSTRAINT profession_level_pkey PRIMARY KEY (profession_asset, level),
    CONSTRAINT profession_level_profession_asset_fkey FOREIGN KEY (profession_asset) REFERENCES content.profession (profession_asset) ON DELETE RESTRICT
);

COMMENT ON TABLE content.profession_level IS 'Rise: MMOCraftInfoLevel.ExpLevel (CareerLevelUP)';
COMMENT ON COLUMN content.profession_level.profession_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.profession_level.level IS 'Rise: CraftLevel';
COMMENT ON COLUMN content.profession_level.minimum_experience IS 'Rise: MinXp';
COMMENT ON COLUMN content.profession_level.maximum_experience IS 'Rise: MaxXp';
COMMENT ON COLUMN content.profession_level.crafting_group IS 'Rise: CraftingGroup';

CREATE TABLE content.crafting_recipe (
    recipe_asset text NOT NULL,
    asset_hash bigint NOT NULL,
    is_active boolean NOT NULL,
    crafting_type smallint NOT NULL,
    profession_asset text,
    required_weight integer NOT NULL,
    minimum_crafting_level integer NOT NULL,
    success_time real NOT NULL,
    time_minutes integer NOT NULL,
    is_give_all_reward boolean NOT NULL,
    gain_crafting_experience bigint NOT NULL,
    lose_crafting_experience bigint NOT NULL,
    lose_crafting_type smallint NOT NULL,
    lose_gold bigint NOT NULL,
    non_career_type smallint NOT NULL,
    is_give_all_reward_extra boolean NOT NULL,
    required_level smallint NOT NULL,
    main_item_id integer,
    CONSTRAINT crafting_recipe_pkey PRIMARY KEY (recipe_asset),
    CONSTRAINT crafting_recipe_asset_hash_key UNIQUE (asset_hash),
    CONSTRAINT crafting_recipe_profession_asset_fkey FOREIGN KEY (profession_asset) REFERENCES content.profession (profession_asset) ON DELETE RESTRICT,
    CONSTRAINT crafting_recipe_main_item_id_fkey FOREIGN KEY (main_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX crafting_recipe_profession_asset_idx ON content.crafting_recipe (profession_asset);
CREATE INDEX crafting_recipe_main_item_id_idx ON content.crafting_recipe (main_item_id);

COMMENT ON TABLE content.crafting_recipe IS 'Rise: data asset class CraftingExchangeAsset';
COMMENT ON COLUMN content.crafting_recipe.recipe_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.crafting_recipe.asset_hash IS 'Rise: AssetHash';
COMMENT ON COLUMN content.crafting_recipe.is_active IS 'Rise: bIsActive';
COMMENT ON COLUMN content.crafting_recipe.crafting_type IS 'Rise: cType; enum: CraftSytemType';
COMMENT ON COLUMN content.crafting_recipe.profession_asset IS 'Rise: CraftLevelInfo';
COMMENT ON COLUMN content.crafting_recipe.required_weight IS 'Rise: NeedWeight';
COMMENT ON COLUMN content.crafting_recipe.minimum_crafting_level IS 'Rise: MinCraftLevel';
COMMENT ON COLUMN content.crafting_recipe.success_time IS 'Rise: SuccesTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe.time_minutes IS 'Rise: TimeMinutes; unit: minutes';
COMMENT ON COLUMN content.crafting_recipe.is_give_all_reward IS 'Rise: bGiveAllReward';
COMMENT ON COLUMN content.crafting_recipe.gain_crafting_experience IS 'Rise: GainCraftingExp';
COMMENT ON COLUMN content.crafting_recipe.lose_crafting_experience IS 'Rise: LoseCraftingExp';
COMMENT ON COLUMN content.crafting_recipe.lose_crafting_type IS 'Rise: cLoseType; enum: CraftSytemType';
COMMENT ON COLUMN content.crafting_recipe.lose_gold IS 'Rise: LoseGold';
COMMENT ON COLUMN content.crafting_recipe.non_career_type IS 'Rise: cNonCareeringType; enum: CraftSytemTypeNonCareering';
COMMENT ON COLUMN content.crafting_recipe.is_give_all_reward_extra IS 'Rise: bGiveAllRewardEx';
COMMENT ON COLUMN content.crafting_recipe.required_level IS 'Rise: NeedReqLevel';
COMMENT ON COLUMN content.crafting_recipe.main_item_id IS 'Rise: NeedMainItemNum';

CREATE TABLE content.crafting_recipe_input (
    recipe_asset text NOT NULL,
    position smallint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    CONSTRAINT crafting_recipe_input_pkey PRIMARY KEY (recipe_asset, position),
    CONSTRAINT crafting_recipe_input_recipe_asset_fkey FOREIGN KEY (recipe_asset) REFERENCES content.crafting_recipe (recipe_asset) ON DELETE RESTRICT,
    CONSTRAINT crafting_recipe_input_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX crafting_recipe_input_item_id_idx ON content.crafting_recipe_input (item_id);

COMMENT ON TABLE content.crafting_recipe_input IS 'Rise: CraftingExchangeAsset.NeedItemArray (ExchangeNeedItemInfo)';
COMMENT ON COLUMN content.crafting_recipe_input.recipe_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.crafting_recipe_input.position IS 'Rise: array position';
COMMENT ON COLUMN content.crafting_recipe_input.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.crafting_recipe_input.amount IS 'Rise: Amount';

CREATE TABLE content.crafting_recipe_profession (
    recipe_asset text NOT NULL,
    position smallint NOT NULL,
    crafting_type smallint NOT NULL,
    required_experience bigint NOT NULL,
    CONSTRAINT crafting_recipe_profession_pkey PRIMARY KEY (recipe_asset, position),
    CONSTRAINT crafting_recipe_profession_recipe_asset_fkey FOREIGN KEY (recipe_asset) REFERENCES content.crafting_recipe (recipe_asset) ON DELETE RESTRICT
);

COMMENT ON TABLE content.crafting_recipe_profession IS 'Rise: CraftingExchangeAsset.NeedCraftTypeAndXPInfo (PlayerCraftInfo)';
COMMENT ON COLUMN content.crafting_recipe_profession.recipe_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.crafting_recipe_profession.position IS 'Rise: array position';
COMMENT ON COLUMN content.crafting_recipe_profession.crafting_type IS 'Rise: cType; enum: CraftSytemType';
COMMENT ON COLUMN content.crafting_recipe_profession.required_experience IS 'Rise: cXP';

CREATE TABLE content.crafting_recipe_reward (
    recipe_asset text NOT NULL,
    reward_array text NOT NULL,
    position smallint NOT NULL,
    item_id integer,
    amount integer NOT NULL,
    duration integer NOT NULL,
    remaining_rental_time integer NOT NULL,
    expiration_time integer NOT NULL,
    drop_rate integer NOT NULL,
    is_rune1_slot_empty boolean NOT NULL,
    is_rune1_slot_open boolean NOT NULL,
    rune1_type smallint NOT NULL,
    rune1_value integer NOT NULL,
    rune1_limited_slot smallint NOT NULL,
    rune1_flag smallint NOT NULL,
    rune1_expiration_time integer NOT NULL,
    is_rune2_slot_empty boolean NOT NULL,
    is_rune2_slot_open boolean NOT NULL,
    rune2_type smallint NOT NULL,
    rune2_value integer NOT NULL,
    rune2_limited_slot smallint NOT NULL,
    rune2_flag smallint NOT NULL,
    rune2_expiration_time integer NOT NULL,
    is_rune3_slot_empty boolean NOT NULL,
    is_rune3_slot_open boolean NOT NULL,
    rune3_type smallint NOT NULL,
    rune3_value integer NOT NULL,
    rune3_limited_slot smallint NOT NULL,
    rune3_flag smallint NOT NULL,
    rune3_expiration_time integer NOT NULL,
    is_rune4_slot_empty boolean NOT NULL,
    is_rune4_slot_open boolean NOT NULL,
    rune4_type smallint NOT NULL,
    rune4_value integer NOT NULL,
    rune4_limited_slot smallint NOT NULL,
    rune4_flag smallint NOT NULL,
    rune4_expiration_time integer NOT NULL,
    CONSTRAINT crafting_recipe_reward_pkey PRIMARY KEY (recipe_asset, reward_array, position),
    CONSTRAINT crafting_recipe_reward_recipe_asset_fkey FOREIGN KEY (recipe_asset) REFERENCES content.crafting_recipe (recipe_asset) ON DELETE RESTRICT,
    CONSTRAINT crafting_recipe_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX crafting_recipe_reward_item_id_idx ON content.crafting_recipe_reward (item_id);

COMMENT ON TABLE content.crafting_recipe_reward IS 'Rise: CraftingExchangeAsset.RewardItemArray, RewardItemExArray (ExchangeRewardItemInfo)';
COMMENT ON COLUMN content.crafting_recipe_reward.recipe_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.crafting_recipe_reward.reward_array IS 'Rise: array name';
COMMENT ON COLUMN content.crafting_recipe_reward.position IS 'Rise: array position';
COMMENT ON COLUMN content.crafting_recipe_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.crafting_recipe_reward.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.crafting_recipe_reward.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.expiration_time IS 'Rise: ExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.drop_rate IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune1_slot_empty IS 'Rise: RuneDetails.Slot1.isSlotEmpty';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune1_slot_open IS 'Rise: RuneDetails.Slot1.isSlotOpen';
COMMENT ON COLUMN content.crafting_recipe_reward.rune1_type IS 'Rise: RuneDetails.Slot1.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune1_value IS 'Rise: RuneDetails.Slot1.SlotValue';
COMMENT ON COLUMN content.crafting_recipe_reward.rune1_limited_slot IS 'Rise: RuneDetails.Slot1.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune1_flag IS 'Rise: RuneDetails.Slot1.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune1_expiration_time IS 'Rise: RuneDetails.Slot1.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune2_slot_empty IS 'Rise: RuneDetails.Slot2.isSlotEmpty';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune2_slot_open IS 'Rise: RuneDetails.Slot2.isSlotOpen';
COMMENT ON COLUMN content.crafting_recipe_reward.rune2_type IS 'Rise: RuneDetails.Slot2.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune2_value IS 'Rise: RuneDetails.Slot2.SlotValue';
COMMENT ON COLUMN content.crafting_recipe_reward.rune2_limited_slot IS 'Rise: RuneDetails.Slot2.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune2_flag IS 'Rise: RuneDetails.Slot2.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune2_expiration_time IS 'Rise: RuneDetails.Slot2.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune3_slot_empty IS 'Rise: RuneDetails.Slot3.isSlotEmpty';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune3_slot_open IS 'Rise: RuneDetails.Slot3.isSlotOpen';
COMMENT ON COLUMN content.crafting_recipe_reward.rune3_type IS 'Rise: RuneDetails.Slot3.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune3_value IS 'Rise: RuneDetails.Slot3.SlotValue';
COMMENT ON COLUMN content.crafting_recipe_reward.rune3_limited_slot IS 'Rise: RuneDetails.Slot3.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune3_flag IS 'Rise: RuneDetails.Slot3.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune3_expiration_time IS 'Rise: RuneDetails.Slot3.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune4_slot_empty IS 'Rise: RuneDetails.Slot4.isSlotEmpty';
COMMENT ON COLUMN content.crafting_recipe_reward.is_rune4_slot_open IS 'Rise: RuneDetails.Slot4.isSlotOpen';
COMMENT ON COLUMN content.crafting_recipe_reward.rune4_type IS 'Rise: RuneDetails.Slot4.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune4_value IS 'Rise: RuneDetails.Slot4.SlotValue';
COMMENT ON COLUMN content.crafting_recipe_reward.rune4_limited_slot IS 'Rise: RuneDetails.Slot4.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune4_flag IS 'Rise: RuneDetails.Slot4.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.crafting_recipe_reward.rune4_expiration_time IS 'Rise: RuneDetails.Slot4.RuinExpirationTime; unit: unresolved';

CREATE TABLE content.crafting_recipe_list (
    list_table text NOT NULL,
    row_name text NOT NULL,
    recipe_asset text,
    CONSTRAINT crafting_recipe_list_pkey PRIMARY KEY (list_table, row_name),
    CONSTRAINT crafting_recipe_list_recipe_asset_fkey FOREIGN KEY (recipe_asset) REFERENCES content.crafting_recipe (recipe_asset) ON DELETE RESTRICT
);

CREATE INDEX crafting_recipe_list_recipe_asset_idx ON content.crafting_recipe_list (recipe_asset);

COMMENT ON TABLE content.crafting_recipe_list IS 'Rise: DT_CraftExchange_*DB, DT_NonCareer_Craft_ExchangeDB (CraftExchangeList)';
COMMENT ON COLUMN content.crafting_recipe_list.list_table IS 'Rise: DataTable name';
COMMENT ON COLUMN content.crafting_recipe_list.row_name IS 'Rise: row key';
COMMENT ON COLUMN content.crafting_recipe_list.recipe_asset IS 'Rise: CraftExchangeInfo';

CREATE TABLE content.dismantle_rule (
    dismantle_asset text NOT NULL,
    is_active boolean NOT NULL,
    is_give_all_reward boolean NOT NULL,
    equip_type smallint NOT NULL,
    required_weight integer NOT NULL,
    success_time real NOT NULL,
    owner_item_class smallint NOT NULL,
    lose_gold bigint NOT NULL,
    CONSTRAINT dismantle_rule_pkey PRIMARY KEY (dismantle_asset),
    CONSTRAINT dismantle_rule_equip_type_owner_item_class_key UNIQUE (equip_type, owner_item_class)
);

COMMENT ON TABLE content.dismantle_rule IS 'Rise: data asset class DismantleExchangeAsset';
COMMENT ON COLUMN content.dismantle_rule.dismantle_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.dismantle_rule.is_active IS 'Rise: bIsActive';
COMMENT ON COLUMN content.dismantle_rule.is_give_all_reward IS 'Rise: GiveAllReward';
COMMENT ON COLUMN content.dismantle_rule.equip_type IS 'Rise: EquipType; enum: EDismantleEquipType';
COMMENT ON COLUMN content.dismantle_rule.required_weight IS 'Rise: NeedWeight';
COMMENT ON COLUMN content.dismantle_rule.success_time IS 'Rise: SuccesTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule.owner_item_class IS 'Rise: OwnerItemClass; enum: EItemClassQuality';
COMMENT ON COLUMN content.dismantle_rule.lose_gold IS 'Rise: LoseGold';

CREATE TABLE content.dismantle_rule_reward (
    dismantle_asset text NOT NULL,
    position smallint NOT NULL,
    item_id integer,
    amount integer NOT NULL,
    duration integer NOT NULL,
    remaining_rental_time integer NOT NULL,
    expiration_time integer NOT NULL,
    drop_rate integer NOT NULL,
    is_rune1_slot_empty boolean NOT NULL,
    is_rune1_slot_open boolean NOT NULL,
    rune1_type smallint NOT NULL,
    rune1_value integer NOT NULL,
    rune1_limited_slot smallint NOT NULL,
    rune1_flag smallint NOT NULL,
    rune1_expiration_time integer NOT NULL,
    is_rune2_slot_empty boolean NOT NULL,
    is_rune2_slot_open boolean NOT NULL,
    rune2_type smallint NOT NULL,
    rune2_value integer NOT NULL,
    rune2_limited_slot smallint NOT NULL,
    rune2_flag smallint NOT NULL,
    rune2_expiration_time integer NOT NULL,
    is_rune3_slot_empty boolean NOT NULL,
    is_rune3_slot_open boolean NOT NULL,
    rune3_type smallint NOT NULL,
    rune3_value integer NOT NULL,
    rune3_limited_slot smallint NOT NULL,
    rune3_flag smallint NOT NULL,
    rune3_expiration_time integer NOT NULL,
    is_rune4_slot_empty boolean NOT NULL,
    is_rune4_slot_open boolean NOT NULL,
    rune4_type smallint NOT NULL,
    rune4_value integer NOT NULL,
    rune4_limited_slot smallint NOT NULL,
    rune4_flag smallint NOT NULL,
    rune4_expiration_time integer NOT NULL,
    CONSTRAINT dismantle_rule_reward_pkey PRIMARY KEY (dismantle_asset, position),
    CONSTRAINT dismantle_rule_reward_dismantle_asset_fkey FOREIGN KEY (dismantle_asset) REFERENCES content.dismantle_rule (dismantle_asset) ON DELETE RESTRICT,
    CONSTRAINT dismantle_rule_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX dismantle_rule_reward_item_id_idx ON content.dismantle_rule_reward (item_id);

COMMENT ON TABLE content.dismantle_rule_reward IS 'Rise: DismantleExchangeAsset.RewardItemArray (ExchangeRewardItemInfo)';
COMMENT ON COLUMN content.dismantle_rule_reward.dismantle_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.dismantle_rule_reward.position IS 'Rise: array position';
COMMENT ON COLUMN content.dismantle_rule_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.dismantle_rule_reward.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.dismantle_rule_reward.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.expiration_time IS 'Rise: ExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.drop_rate IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune1_slot_empty IS 'Rise: RuneDetails.Slot1.isSlotEmpty';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune1_slot_open IS 'Rise: RuneDetails.Slot1.isSlotOpen';
COMMENT ON COLUMN content.dismantle_rule_reward.rune1_type IS 'Rise: RuneDetails.Slot1.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune1_value IS 'Rise: RuneDetails.Slot1.SlotValue';
COMMENT ON COLUMN content.dismantle_rule_reward.rune1_limited_slot IS 'Rise: RuneDetails.Slot1.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune1_flag IS 'Rise: RuneDetails.Slot1.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune1_expiration_time IS 'Rise: RuneDetails.Slot1.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune2_slot_empty IS 'Rise: RuneDetails.Slot2.isSlotEmpty';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune2_slot_open IS 'Rise: RuneDetails.Slot2.isSlotOpen';
COMMENT ON COLUMN content.dismantle_rule_reward.rune2_type IS 'Rise: RuneDetails.Slot2.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune2_value IS 'Rise: RuneDetails.Slot2.SlotValue';
COMMENT ON COLUMN content.dismantle_rule_reward.rune2_limited_slot IS 'Rise: RuneDetails.Slot2.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune2_flag IS 'Rise: RuneDetails.Slot2.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune2_expiration_time IS 'Rise: RuneDetails.Slot2.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune3_slot_empty IS 'Rise: RuneDetails.Slot3.isSlotEmpty';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune3_slot_open IS 'Rise: RuneDetails.Slot3.isSlotOpen';
COMMENT ON COLUMN content.dismantle_rule_reward.rune3_type IS 'Rise: RuneDetails.Slot3.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune3_value IS 'Rise: RuneDetails.Slot3.SlotValue';
COMMENT ON COLUMN content.dismantle_rule_reward.rune3_limited_slot IS 'Rise: RuneDetails.Slot3.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune3_flag IS 'Rise: RuneDetails.Slot3.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune3_expiration_time IS 'Rise: RuneDetails.Slot3.RuinExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune4_slot_empty IS 'Rise: RuneDetails.Slot4.isSlotEmpty';
COMMENT ON COLUMN content.dismantle_rule_reward.is_rune4_slot_open IS 'Rise: RuneDetails.Slot4.isSlotOpen';
COMMENT ON COLUMN content.dismantle_rule_reward.rune4_type IS 'Rise: RuneDetails.Slot4.SlotType; enum: ERuinType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune4_value IS 'Rise: RuneDetails.Slot4.SlotValue';
COMMENT ON COLUMN content.dismantle_rule_reward.rune4_limited_slot IS 'Rise: RuneDetails.Slot4.LimitedSlot; enum: ERuinLimitedSlotType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune4_flag IS 'Rise: RuneDetails.Slot4.RuinFlag; enum: ERuinFlagType';
COMMENT ON COLUMN content.dismantle_rule_reward.rune4_expiration_time IS 'Rise: RuneDetails.Slot4.RuinExpirationTime; unit: unresolved';

CREATE TABLE content.gathering_object (
    gathering_object_id integer NOT NULL,
    row_name text NOT NULL,
    name text NOT NULL,
    crafting_type smallint NOT NULL,
    object_level integer NOT NULL,
    CONSTRAINT gathering_object_pkey PRIMARY KEY (gathering_object_id),
    CONSTRAINT gathering_object_row_name_key UNIQUE (row_name)
);

COMMENT ON TABLE content.gathering_object IS 'Rise: DT_GatheringObjectInfo (MMOCraftObjectInfo)';
COMMENT ON COLUMN content.gathering_object.gathering_object_id IS 'Rise: ID';
COMMENT ON COLUMN content.gathering_object.row_name IS 'Rise: row key';
COMMENT ON COLUMN content.gathering_object.name IS 'Rise: Name';
COMMENT ON COLUMN content.gathering_object.crafting_type IS 'Rise: CraftingType; enum: CraftSytemType';
COMMENT ON COLUMN content.gathering_object.object_level IS 'Rise: ObjectLevel';

CREATE TABLE content.gathering_equipment (
    equipment_asset text NOT NULL,
    item_id integer NOT NULL,
    item_level smallint NOT NULL,
    gain_experience_bonus integer NOT NULL,
    drop_speed_bonus integer NOT NULL,
    CONSTRAINT gathering_equipment_pkey PRIMARY KEY (equipment_asset),
    CONSTRAINT gathering_equipment_item_id_key UNIQUE (item_id),
    CONSTRAINT gathering_equipment_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

COMMENT ON TABLE content.gathering_equipment IS 'Rise: data asset class CareerRequiredItemsEquip';
COMMENT ON COLUMN content.gathering_equipment.equipment_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.gathering_equipment.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.gathering_equipment.item_level IS 'Rise: ItemLevel';
COMMENT ON COLUMN content.gathering_equipment.gain_experience_bonus IS 'Rise: GainXPBonus';
COMMENT ON COLUMN content.gathering_equipment.drop_speed_bonus IS 'Rise: DropSpeedBonus';

CREATE TABLE content.map_gathering_node (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    node_class text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    rotation_pitch double precision NOT NULL,
    rotation_yaw double precision NOT NULL,
    rotation_roll double precision NOT NULL,
    gathering_object_id integer NOT NULL,
    object_drop_zone_id integer NOT NULL,
    crafting_type smallint NOT NULL,
    profession_asset text NOT NULL,
    object_level integer NOT NULL,
    game_object_type smallint NOT NULL,
    game_object_spawn_type smallint NOT NULL,
    animation_type smallint NOT NULL,
    is_respawn boolean NOT NULL,
    spawn_time real NOT NULL,
    turn_item_maximum_count smallint NOT NULL,
    maximum_player_count smallint NOT NULL,
    minimum_gear_score integer NOT NULL,
    maximum_gear_score integer NOT NULL,
    minimum_action_points integer NOT NULL,
    maximum_action_points integer NOT NULL,
    minimum_grand_master_level integer NOT NULL,
    maximum_grand_master_level integer NOT NULL,
    CONSTRAINT map_gathering_node_pkey PRIMARY KEY (level_path, actor_name),
    CONSTRAINT map_gathering_node_profession_asset_fkey FOREIGN KEY (profession_asset) REFERENCES content.profession (profession_asset) ON DELETE RESTRICT
);

CREATE INDEX map_gathering_node_gathering_object_id_idx ON content.map_gathering_node (gathering_object_id);
CREATE INDEX map_gathering_node_profession_asset_idx ON content.map_gathering_node (profession_asset);

COMMENT ON TABLE content.map_gathering_node IS 'Rise: placed NativeObjeActor nodes (level actors)';
COMMENT ON COLUMN content.map_gathering_node.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gathering_node.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gathering_node.node_class IS 'Rise: ActorClass';
COMMENT ON COLUMN content.map_gathering_node.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_gathering_node.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_gathering_node.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_gathering_node.rotation_pitch IS 'Rise: Rotation.Pitch';
COMMENT ON COLUMN content.map_gathering_node.rotation_yaw IS 'Rise: Rotation.Yaw';
COMMENT ON COLUMN content.map_gathering_node.rotation_roll IS 'Rise: Rotation.Roll';
COMMENT ON COLUMN content.map_gathering_node.gathering_object_id IS 'Rise: ObjectDropID';
COMMENT ON COLUMN content.map_gathering_node.object_drop_zone_id IS 'Rise: ObjectDropZone';
COMMENT ON COLUMN content.map_gathering_node.crafting_type IS 'Rise: CraftingType; enum: CraftSytemType';
COMMENT ON COLUMN content.map_gathering_node.profession_asset IS 'Rise: CraftLevelInfo';
COMMENT ON COLUMN content.map_gathering_node.object_level IS 'Rise: ObjectLevel';
COMMENT ON COLUMN content.map_gathering_node.game_object_type IS 'Rise: GameObjectType; enum: MMOObjeType';
COMMENT ON COLUMN content.map_gathering_node.game_object_spawn_type IS 'Rise: GameObjectSpawnType; enum: MMOObjeSpawnType';
COMMENT ON COLUMN content.map_gathering_node.animation_type IS 'Rise: AnimType; enum: PlayerResHpType';
COMMENT ON COLUMN content.map_gathering_node.is_respawn IS 'Rise: IsReSpawn';
COMMENT ON COLUMN content.map_gathering_node.spawn_time IS 'Rise: SpawnTime; unit: unresolved';
COMMENT ON COLUMN content.map_gathering_node.turn_item_maximum_count IS 'Rise: TurnItemMaxCount';
COMMENT ON COLUMN content.map_gathering_node.maximum_player_count IS 'Rise: MaxPlayerPosses';
COMMENT ON COLUMN content.map_gathering_node.minimum_gear_score IS 'Rise: MinGearScoreForPosses';
COMMENT ON COLUMN content.map_gathering_node.maximum_gear_score IS 'Rise: MaxGearScoreForPosses';
COMMENT ON COLUMN content.map_gathering_node.minimum_action_points IS 'Rise: MinActionPointsForPosses';
COMMENT ON COLUMN content.map_gathering_node.maximum_action_points IS 'Rise: MaxActionPointsForPosses';
COMMENT ON COLUMN content.map_gathering_node.minimum_grand_master_level IS 'Rise: MinGrandMasterLevelForPosses';
COMMENT ON COLUMN content.map_gathering_node.maximum_grand_master_level IS 'Rise: MaxGrandMasterLevelForPosses';

CREATE TABLE content.map_gathering_node_tool (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    position smallint NOT NULL,
    equipment_asset text,
    use_item_id integer,
    gain_experience bigint NOT NULL,
    drop_time double precision NOT NULL,
    CONSTRAINT map_gathering_node_tool_pkey PRIMARY KEY (level_path, actor_name, position),
    CONSTRAINT map_gathering_node_tool_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_gathering_node (level_path, actor_name) ON DELETE RESTRICT,
    CONSTRAINT map_gathering_node_tool_equipment_asset_fkey FOREIGN KEY (equipment_asset) REFERENCES content.gathering_equipment (equipment_asset) ON DELETE RESTRICT
);

CREATE INDEX map_gathering_node_tool_equipment_asset_idx ON content.map_gathering_node_tool (equipment_asset);

COMMENT ON TABLE content.map_gathering_node_tool IS 'Rise: NativeObjeActor.PlayerEquipItems (CareerRequiredItems)';
COMMENT ON COLUMN content.map_gathering_node_tool.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gathering_node_tool.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gathering_node_tool.position IS 'Rise: array position';
COMMENT ON COLUMN content.map_gathering_node_tool.equipment_asset IS 'Rise: EquipItemID';
COMMENT ON COLUMN content.map_gathering_node_tool.use_item_id IS 'Rise: UseItemID';
COMMENT ON COLUMN content.map_gathering_node_tool.gain_experience IS 'Rise: GainXP';
COMMENT ON COLUMN content.map_gathering_node_tool.drop_time IS 'Rise: DropTime; unit: unresolved';

CREATE TABLE content.map_gathering_node_drop (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    tool_position smallint NOT NULL,
    position smallint NOT NULL,
    item_id integer,
    item_flag smallint NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    rental_time integer NOT NULL,
    CONSTRAINT map_gathering_node_drop_pkey PRIMARY KEY (level_path, actor_name, tool_position, position),
    CONSTRAINT map_gathering_node_drop_level_path_actor_name_tool_fkey FOREIGN KEY (level_path, actor_name, tool_position) REFERENCES content.map_gathering_node_tool (level_path, actor_name, position) ON DELETE RESTRICT,
    CONSTRAINT map_gathering_node_drop_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX map_gathering_node_drop_item_id_idx ON content.map_gathering_node_drop (item_id);

COMMENT ON TABLE content.map_gathering_node_drop IS 'Rise: CareerRequiredItems.DropItem (CarftDropItem)';
COMMENT ON COLUMN content.map_gathering_node_drop.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gathering_node_drop.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gathering_node_drop.tool_position IS 'server: new';
COMMENT ON COLUMN content.map_gathering_node_drop.position IS 'Rise: array position';
COMMENT ON COLUMN content.map_gathering_node_drop.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.map_gathering_node_drop.item_flag IS 'Rise: FlagItem; enum: ItemFlag';
COMMENT ON COLUMN content.map_gathering_node_drop.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.map_gathering_node_drop.expiration_time IS 'Rise: ExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.map_gathering_node_drop.rental_time IS 'Rise: RentalTime; unit: unresolved';

CREATE TABLE content.gathering_item (
    gathering_item_id integer NOT NULL,
    gathering_object_id integer NOT NULL,
    object_level integer NOT NULL,
    crafting_type smallint NOT NULL,
    equip_item_id integer NOT NULL,
    use_item_id integer NOT NULL,
    gain_experience bigint NOT NULL,
    drop_time integer NOT NULL,
    item_group_id integer NOT NULL,
    secondary_item_group_id integer NOT NULL,
    CONSTRAINT gathering_item_pkey PRIMARY KEY (gathering_item_id),
    CONSTRAINT gathering_item_gathering_object_id_fkey FOREIGN KEY (gathering_object_id) REFERENCES content.gathering_object (gathering_object_id) ON DELETE RESTRICT
);

CREATE INDEX gathering_item_gathering_object_id_idx ON content.gathering_item (gathering_object_id);

COMMENT ON TABLE content.gathering_item IS 'Rise: server database table GATHERING_ITEM; operator rows (K52)';
COMMENT ON COLUMN content.gathering_item.gathering_item_id IS 'Rise: ID';
COMMENT ON COLUMN content.gathering_item.gathering_object_id IS 'Rise: ObjectId';
COMMENT ON COLUMN content.gathering_item.object_level IS 'Rise: ObjectLevel';
COMMENT ON COLUMN content.gathering_item.crafting_type IS 'Rise: GatheringType; enum: CraftSytemType';
COMMENT ON COLUMN content.gathering_item.equip_item_id IS 'Rise: EquipItem';
COMMENT ON COLUMN content.gathering_item.use_item_id IS 'Rise: UseItem';
COMMENT ON COLUMN content.gathering_item.gain_experience IS 'Rise: GainXP';
COMMENT ON COLUMN content.gathering_item.drop_time IS 'Rise: DropTime; unit: unresolved';
COMMENT ON COLUMN content.gathering_item.item_group_id IS 'Rise: iItem';
COMMENT ON COLUMN content.gathering_item.secondary_item_group_id IS 'Rise: iSecondaryItem';

CREATE TABLE content.gathering_item_group (
    gathering_item_group_id integer NOT NULL,
    group_id integer NOT NULL,
    crafting_type smallint NOT NULL,
    minimum_zone_id integer NOT NULL,
    maximum_zone_id integer NOT NULL,
    item_id integer NOT NULL,
    item_duration integer NOT NULL,
    item_count integer NOT NULL,
    rune_type integer NOT NULL,
    item_flag smallint NOT NULL,
    item_expiration_time integer NOT NULL,
    drop_rate integer NOT NULL,
    CONSTRAINT gathering_item_group_pkey PRIMARY KEY (gathering_item_group_id),
    CONSTRAINT gathering_item_group_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX gathering_item_group_item_id_idx ON content.gathering_item_group (item_id);

COMMENT ON TABLE content.gathering_item_group IS 'Rise: server database table GATHERING_ITEM_GROUP; operator rows (K52)';
COMMENT ON COLUMN content.gathering_item_group.gathering_item_group_id IS 'Rise: ID';
COMMENT ON COLUMN content.gathering_item_group.group_id IS 'Rise: GroupID';
COMMENT ON COLUMN content.gathering_item_group.crafting_type IS 'Rise: GatheringType; enum: CraftSytemType';
COMMENT ON COLUMN content.gathering_item_group.minimum_zone_id IS 'Rise: MinZoneID';
COMMENT ON COLUMN content.gathering_item_group.maximum_zone_id IS 'Rise: MaxZoneID';
COMMENT ON COLUMN content.gathering_item_group.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.gathering_item_group.item_duration IS 'Rise: ItemDuration; unit: unresolved';
COMMENT ON COLUMN content.gathering_item_group.item_count IS 'Rise: ItemCount';
COMMENT ON COLUMN content.gathering_item_group.rune_type IS 'Rise: RuinType';
COMMENT ON COLUMN content.gathering_item_group.item_flag IS 'Rise: ItemFlag; enum: ItemFlag';
COMMENT ON COLUMN content.gathering_item_group.item_expiration_time IS 'Rise: ItemExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.gathering_item_group.drop_rate IS 'Rise: Droprate; unit: unresolved';

CREATE TABLE content.map_gathering_point (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    object_type smallint NOT NULL,
    spawn_type smallint NOT NULL,
    maximum_object_spawn integer NOT NULL,
    CONSTRAINT map_gathering_point_pkey PRIMARY KEY (level_path, actor_name)
);

COMMENT ON TABLE content.map_gathering_point IS 'Rise: ObjetRandomPoint_C (level actor)';
COMMENT ON COLUMN content.map_gathering_point.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gathering_point.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gathering_point.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_gathering_point.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_gathering_point.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_gathering_point.object_type IS 'Rise: ObjeType; enum: MMOObjeType';
COMMENT ON COLUMN content.map_gathering_point.spawn_type IS 'Rise: ObjeSpawnType; enum: MMOObjeSpawnType';
COMMENT ON COLUMN content.map_gathering_point.maximum_object_spawn IS 'Rise: MaxObjeSpawn';

CREATE TABLE content.map_gathering_spawner (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    object_class text NOT NULL,
    spawn_count integer NOT NULL,
    spawn_add_z real NOT NULL,
    is_force_spawn boolean NOT NULL,
    object_zone_id integer NOT NULL,
    spawn_radius real NOT NULL,
    CONSTRAINT map_gathering_spawner_pkey PRIMARY KEY (level_path, actor_name)
);

COMMENT ON TABLE content.map_gathering_spawner IS 'Rise: ObjectSpawner_C (level actor)';
COMMENT ON COLUMN content.map_gathering_spawner.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gathering_spawner.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gathering_spawner.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_gathering_spawner.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_gathering_spawner.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_gathering_spawner.object_class IS 'Rise: ObjectType';
COMMENT ON COLUMN content.map_gathering_spawner.spawn_count IS 'Rise: SpawnCount';
COMMENT ON COLUMN content.map_gathering_spawner.spawn_add_z IS 'Rise: SpawnAddZ';
COMMENT ON COLUMN content.map_gathering_spawner.is_force_spawn IS 'Rise: ForceSpawn';
COMMENT ON COLUMN content.map_gathering_spawner.object_zone_id IS 'Rise: ObjectZoneID';
COMMENT ON COLUMN content.map_gathering_spawner.spawn_radius IS 'Rise: SphereRadius';

CREATE TABLE content.fish (
    fish_asset text NOT NULL,
    name text NOT NULL,
    drop_item_id integer NOT NULL,
    is_countable boolean NOT NULL,
    fish_weight integer NOT NULL,
    watch_minimum real NOT NULL,
    watch_rate real NOT NULL,
    fish_experience real NOT NULL,
    CONSTRAINT fish_pkey PRIMARY KEY (fish_asset),
    CONSTRAINT fish_drop_item_id_key UNIQUE (drop_item_id),
    CONSTRAINT fish_drop_item_id_fkey FOREIGN KEY (drop_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

COMMENT ON TABLE content.fish IS 'Rise: data asset class MMOFishInfo';
COMMENT ON COLUMN content.fish.fish_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.fish.name IS 'Rise: Name';
COMMENT ON COLUMN content.fish.drop_item_id IS 'Rise: DropItem';
COMMENT ON COLUMN content.fish.is_countable IS 'Rise: bIsCountable';
COMMENT ON COLUMN content.fish.fish_weight IS 'Rise: FishWeight';
COMMENT ON COLUMN content.fish.watch_minimum IS 'Rise: WatchMin';
COMMENT ON COLUMN content.fish.watch_rate IS 'Rise: WatchRate';
COMMENT ON COLUMN content.fish.fish_experience IS 'Rise: FishExp';

CREATE TABLE content.fishing_rod (
    fishing_rod_asset text NOT NULL,
    item_id integer NOT NULL,
    item_level smallint NOT NULL,
    minimum_watch_fish_time real NOT NULL,
    maximum_watch_fish_time real NOT NULL,
    watch_speed_bonus real NOT NULL,
    rate_bonus real NOT NULL,
    experience_bonus real NOT NULL,
    CONSTRAINT fishing_rod_pkey PRIMARY KEY (fishing_rod_asset),
    CONSTRAINT fishing_rod_item_id_key UNIQUE (item_id),
    CONSTRAINT fishing_rod_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

COMMENT ON TABLE content.fishing_rod IS 'Rise: data asset class MMOFishEquip';
COMMENT ON COLUMN content.fishing_rod.fishing_rod_asset IS 'Rise: asset object path';
COMMENT ON COLUMN content.fishing_rod.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.fishing_rod.item_level IS 'Rise: ItemLevel';
COMMENT ON COLUMN content.fishing_rod.minimum_watch_fish_time IS 'Rise: MinWatchFishTime; unit: unresolved';
COMMENT ON COLUMN content.fishing_rod.maximum_watch_fish_time IS 'Rise: MaxWatchFishTime; unit: unresolved';
COMMENT ON COLUMN content.fishing_rod.watch_speed_bonus IS 'Rise: WachSpeedBonus';
COMMENT ON COLUMN content.fishing_rod.rate_bonus IS 'Rise: RateBonus';
COMMENT ON COLUMN content.fishing_rod.experience_bonus IS 'Rise: XpBonus';

CREATE TABLE content.map_fishing_area (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    rotation_pitch double precision NOT NULL,
    rotation_yaw double precision NOT NULL,
    rotation_roll double precision NOT NULL,
    scale_x double precision NOT NULL,
    scale_y double precision NOT NULL,
    scale_z double precision NOT NULL,
    segment_length real NOT NULL,
    use_item_id integer NOT NULL,
    fish_point_actor_name text,
    maximum_player_count smallint NOT NULL,
    CONSTRAINT map_fishing_area_pkey PRIMARY KEY (level_path, actor_name),
    CONSTRAINT map_fishing_area_use_item_id_fkey FOREIGN KEY (use_item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);

CREATE INDEX map_fishing_area_use_item_id_idx ON content.map_fishing_area (use_item_id);

COMMENT ON TABLE content.map_fishing_area IS 'Rise: FishArea_C (MMOFishingArea, level actor)';
COMMENT ON COLUMN content.map_fishing_area.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_fishing_area.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_fishing_area.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_fishing_area.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_fishing_area.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_fishing_area.rotation_pitch IS 'Rise: Rotation.Pitch';
COMMENT ON COLUMN content.map_fishing_area.rotation_yaw IS 'Rise: Rotation.Yaw';
COMMENT ON COLUMN content.map_fishing_area.rotation_roll IS 'Rise: Rotation.Roll';
COMMENT ON COLUMN content.map_fishing_area.scale_x IS 'Rise: Scale.X';
COMMENT ON COLUMN content.map_fishing_area.scale_y IS 'Rise: Scale.Y';
COMMENT ON COLUMN content.map_fishing_area.scale_z IS 'Rise: Scale.Z';
COMMENT ON COLUMN content.map_fishing_area.segment_length IS 'Rise: SegmentLength';
COMMENT ON COLUMN content.map_fishing_area.use_item_id IS 'Rise: UseItem';
COMMENT ON COLUMN content.map_fishing_area.fish_point_actor_name IS 'Rise: FishPoint';
COMMENT ON COLUMN content.map_fishing_area.maximum_player_count IS 'Rise: MaxPlayerPosses';

CREATE TABLE content.map_fishing_area_fish (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    tier smallint NOT NULL,
    position smallint NOT NULL,
    fish_asset text NOT NULL,
    drop_count integer NOT NULL,
    CONSTRAINT map_fishing_area_fish_pkey PRIMARY KEY (level_path, actor_name, tier, position),
    CONSTRAINT map_fishing_area_fish_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_fishing_area (level_path, actor_name) ON DELETE RESTRICT,
    CONSTRAINT map_fishing_area_fish_fish_asset_fkey FOREIGN KEY (fish_asset) REFERENCES content.fish (fish_asset) ON DELETE RESTRICT
);

CREATE INDEX map_fishing_area_fish_fish_asset_idx ON content.map_fishing_area_fish (fish_asset);

COMMENT ON TABLE content.map_fishing_area_fish IS 'Rise: MMOFishingArea.Level1Drop .. Level4Drop (FishDropSetting)';
COMMENT ON COLUMN content.map_fishing_area_fish.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_fishing_area_fish.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_fishing_area_fish.tier IS 'Rise: N of LevelNDrop';
COMMENT ON COLUMN content.map_fishing_area_fish.position IS 'Rise: array position';
COMMENT ON COLUMN content.map_fishing_area_fish.fish_asset IS 'Rise: FishInfo';
COMMENT ON COLUMN content.map_fishing_area_fish.drop_count IS 'Rise: DropCount';

CREATE TABLE content.map_fishing_area_rod (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    position smallint NOT NULL,
    fishing_rod_asset text NOT NULL,
    CONSTRAINT map_fishing_area_rod_pkey PRIMARY KEY (level_path, actor_name, position),
    CONSTRAINT map_fishing_area_rod_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_fishing_area (level_path, actor_name) ON DELETE RESTRICT,
    CONSTRAINT map_fishing_area_rod_fishing_rod_asset_fkey FOREIGN KEY (fishing_rod_asset) REFERENCES content.fishing_rod (fishing_rod_asset) ON DELETE RESTRICT
);

CREATE INDEX map_fishing_area_rod_fishing_rod_asset_idx ON content.map_fishing_area_rod (fishing_rod_asset);

COMMENT ON TABLE content.map_fishing_area_rod IS 'Rise: MMOFishingArea.EquipItem';
COMMENT ON COLUMN content.map_fishing_area_rod.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_fishing_area_rod.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_fishing_area_rod.position IS 'Rise: array position';
COMMENT ON COLUMN content.map_fishing_area_rod.fishing_rod_asset IS 'Rise: EquipItem';

CREATE TABLE content.map_fishing_area_spline_point (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    point_index smallint NOT NULL,
    input_key real NOT NULL,
    position_x double precision NOT NULL,
    position_y double precision NOT NULL,
    position_z double precision NOT NULL,
    arrive_tangent_x double precision NOT NULL,
    arrive_tangent_y double precision NOT NULL,
    arrive_tangent_z double precision NOT NULL,
    leave_tangent_x double precision NOT NULL,
    leave_tangent_y double precision NOT NULL,
    leave_tangent_z double precision NOT NULL,
    interpolation_mode smallint NOT NULL,
    CONSTRAINT map_fishing_area_spline_point_pkey PRIMARY KEY (level_path, actor_name, point_index),
    CONSTRAINT map_fishing_area_spline_point_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_fishing_area (level_path, actor_name) ON DELETE RESTRICT
);

COMMENT ON TABLE content.map_fishing_area_spline_point IS 'Rise: FishArea_C SplineComponent.SplineCurves.Position';
COMMENT ON COLUMN content.map_fishing_area_spline_point.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_fishing_area_spline_point.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_fishing_area_spline_point.point_index IS 'Rise: array position';
COMMENT ON COLUMN content.map_fishing_area_spline_point.input_key IS 'Rise: InVal';
COMMENT ON COLUMN content.map_fishing_area_spline_point.position_x IS 'Rise: OutVal.X';
COMMENT ON COLUMN content.map_fishing_area_spline_point.position_y IS 'Rise: OutVal.Y';
COMMENT ON COLUMN content.map_fishing_area_spline_point.position_z IS 'Rise: OutVal.Z';
COMMENT ON COLUMN content.map_fishing_area_spline_point.arrive_tangent_x IS 'Rise: ArriveTangent.X';
COMMENT ON COLUMN content.map_fishing_area_spline_point.arrive_tangent_y IS 'Rise: ArriveTangent.Y';
COMMENT ON COLUMN content.map_fishing_area_spline_point.arrive_tangent_z IS 'Rise: ArriveTangent.Z';
COMMENT ON COLUMN content.map_fishing_area_spline_point.leave_tangent_x IS 'Rise: LeaveTangent.X';
COMMENT ON COLUMN content.map_fishing_area_spline_point.leave_tangent_y IS 'Rise: LeaveTangent.Y';
COMMENT ON COLUMN content.map_fishing_area_spline_point.leave_tangent_z IS 'Rise: LeaveTangent.Z';
COMMENT ON COLUMN content.map_fishing_area_spline_point.interpolation_mode IS 'Rise: InterpMode; enum: EInterpCurveMode';
