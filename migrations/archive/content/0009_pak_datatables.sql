-- Group 14g: pak DataTables (approved 2026-12-07, K65, K66, K67, K69; docs/data/tables/_approvals.md).
-- 23 imported tables keep exactly the columns of their mappings (docs/data/mapping/*.toml, extractor
-- pak_datatable, docs/data/pak-datatable-extractor.md); content.event_calendar_reward_server_setting (K52,
-- K67, ruling P58) and content.collection_race_scenario are server-owned and never written by the import.
-- Column comments: `Rise: <source key>`; the fields the extractor writes itself are named by what they are
-- in the DataTable (row name, DataTable name, array name, position in, element of).
-- Checked references instead of foreign keys (table documents section 3; [[reference]] blocks): item
-- numbers (content.item, 14b), skill numbers (content.magic, 14c), zone numbers (server-owned
-- content.zone_definition, 14f; R-DATA-4). content.magic itself refers to skill_tree_page,
-- magic_flying_effect and skill_actor by checked references (14c).

CREATE TABLE content.race_appearance_option (
    race smallint NOT NULL,
    option_list text NOT NULL,
    position integer NOT NULL,
    color_red real,
    color_green real,
    color_blue real,
    color_alpha real,
    asset_path text,
    CONSTRAINT race_appearance_option_pkey PRIMARY KEY (race, option_list, position)
);
COMMENT ON TABLE content.race_appearance_option IS 'Rise: DT_CharacterSkinMaterial (CharacterSkinMaterialRow), arrays Skin_Color, Eye_Texture, Hair_Mesh, Hair_Texture';
COMMENT ON COLUMN content.race_appearance_option.race IS 'Rise: row name of DT_CharacterSkinMaterial; enum: ClassRace';
COMMENT ON COLUMN content.race_appearance_option.option_list IS 'Rise: array name (Skin_Color, Eye_Texture, Hair_Mesh, Hair_Texture)';
COMMENT ON COLUMN content.race_appearance_option.position IS 'Rise: position in Skin_Color, Eye_Texture, Hair_Mesh, Hair_Texture';
COMMENT ON COLUMN content.race_appearance_option.color_red IS 'Rise: R';
COMMENT ON COLUMN content.race_appearance_option.color_green IS 'Rise: G';
COMMENT ON COLUMN content.race_appearance_option.color_blue IS 'Rise: B';
COMMENT ON COLUMN content.race_appearance_option.color_alpha IS 'Rise: A';
COMMENT ON COLUMN content.race_appearance_option.asset_path IS 'Rise: element of Eye_Texture, Hair_Mesh, Hair_Texture';

CREATE TABLE content.race_tattoo_option (
    race smallint NOT NULL,
    position integer NOT NULL,
    base_color_image text NOT NULL,
    CONSTRAINT race_tattoo_option_pkey PRIMARY KEY (race, position)
);
COMMENT ON TABLE content.race_tattoo_option IS 'Rise: DT_TattooImageInfoDB (TattooImageInfoDT), array TattooInfos';
COMMENT ON COLUMN content.race_tattoo_option.race IS 'Rise: row name of DT_TattooImageInfoDB; enum: ClassRace';
COMMENT ON COLUMN content.race_tattoo_option.position IS 'Rise: position in TattooInfos';
COMMENT ON COLUMN content.race_tattoo_option.base_color_image IS 'Rise: BaseColor_Image';

CREATE TABLE content.morph_slider_limit (
    morph_table text NOT NULL,
    morph_key text NOT NULL,
    morph_index smallint NOT NULL,
    morph_slider smallint NOT NULL,
    minimum_value real NOT NULL,
    maximum_value real NOT NULL,
    default_value real NOT NULL,
    is_active boolean NOT NULL,
    CONSTRAINT morph_slider_limit_pkey PRIMARY KEY (morph_table, morph_key)
);
COMMENT ON TABLE content.morph_slider_limit IS 'Rise: DT_MorphSliderGroupDB_00, DT_MorphSliderGroupDB_01 (MorpshSliderGroup)';
COMMENT ON COLUMN content.morph_slider_limit.morph_table IS 'Rise: DataTable name (DT_MorphSliderGroupDB_00, DT_MorphSliderGroupDB_01)';
COMMENT ON COLUMN content.morph_slider_limit.morph_key IS 'Rise: row name of DT_MorphSliderGroupDB_00, DT_MorphSliderGroupDB_01';
COMMENT ON COLUMN content.morph_slider_limit.morph_index IS 'Rise: row name of DT_MorphSliderGroupDB_00, DT_MorphSliderGroupDB_01 as enum value; enum: EMorfKey';
COMMENT ON COLUMN content.morph_slider_limit.morph_slider IS 'Rise: MorphSlider; enum: EMorphSlider';
COMMENT ON COLUMN content.morph_slider_limit.minimum_value IS 'Rise: MinValue';
COMMENT ON COLUMN content.morph_slider_limit.maximum_value IS 'Rise: MaxValue';
COMMENT ON COLUMN content.morph_slider_limit.default_value IS 'Rise: DefauldValue';
COMMENT ON COLUMN content.morph_slider_limit.is_active IS 'Rise: Status';

CREATE TABLE content.mount (
    item_id integer NOT NULL,
    speed real NOT NULL,
    CONSTRAINT mount_pkey PRIMARY KEY (item_id)
);
COMMENT ON TABLE content.mount IS 'Rise: DT_MountInfoDB (MountInfoDT)';
COMMENT ON COLUMN content.mount.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.mount.speed IS 'Rise: Speed; unit: unresolved';

CREATE TABLE content.teleport_gate (
    gate_name text NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    zone_id integer NOT NULL,
    teleport_cost bigint NOT NULL,
    CONSTRAINT teleport_gate_pkey PRIMARY KEY (gate_name)
);
COMMENT ON TABLE content.teleport_gate IS 'Rise: DT_TeleportGateInfoDB (GateTeleportInfoDT)';
COMMENT ON COLUMN content.teleport_gate.gate_name IS 'Rise: row name of DT_TeleportGateInfoDB';
COMMENT ON COLUMN content.teleport_gate.minimum_level IS 'Rise: MinLevel';
COMMENT ON COLUMN content.teleport_gate.maximum_level IS 'Rise: MaxLevel';
COMMENT ON COLUMN content.teleport_gate.zone_id IS 'Rise: LevelNumber';
COMMENT ON COLUMN content.teleport_gate.teleport_cost IS 'Rise: TeleportCost';

CREATE TABLE content.skill_tree_page (
    skill_page_id integer NOT NULL,
    page_number integer NOT NULL,
    page_name text NOT NULL,
    CONSTRAINT skill_tree_page_pkey PRIMARY KEY (skill_page_id)
);
COMMENT ON TABLE content.skill_tree_page IS 'Rise: DT_SkillTreeInfoDB (SkillTreeInfoDT)';
COMMENT ON COLUMN content.skill_tree_page.skill_page_id IS 'Rise: row name of DT_SkillTreeInfoDB';
COMMENT ON COLUMN content.skill_tree_page.page_number IS 'Rise: PageNo';
COMMENT ON COLUMN content.skill_tree_page.page_name IS 'Rise: PageName';

CREATE TABLE content.skill_tree_page_skill (
    skill_page_id integer NOT NULL,
    position integer NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT skill_tree_page_skill_pkey PRIMARY KEY (skill_page_id, position),
    CONSTRAINT skill_tree_page_skill_skill_page_id_fkey FOREIGN KEY (skill_page_id) REFERENCES content.skill_tree_page (skill_page_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.skill_tree_page_skill IS 'Rise: DT_SkillTreeInfoDB (SkillTreeInfoDT), array SkillId';
COMMENT ON COLUMN content.skill_tree_page_skill.skill_page_id IS 'Rise: row name of DT_SkillTreeInfoDB';
COMMENT ON COLUMN content.skill_tree_page_skill.position IS 'Rise: position in SkillId';
COMMENT ON COLUMN content.skill_tree_page_skill.magic_id IS 'Rise: element of SkillId';

CREATE TABLE content.skill_actor (
    action_id integer NOT NULL,
    actor_name text NOT NULL,
    actor_class text NOT NULL,
    actor_type integer NOT NULL,
    CONSTRAINT skill_actor_pkey PRIMARY KEY (action_id)
);
COMMENT ON TABLE content.skill_actor IS 'Rise: DT_SkillActorInfo (ActorSkillsDT)';
COMMENT ON COLUMN content.skill_actor.action_id IS 'Rise: row name of DT_SkillActorInfo';
COMMENT ON COLUMN content.skill_actor.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.skill_actor.actor_class IS 'Rise: SkillActor';
COMMENT ON COLUMN content.skill_actor.actor_type IS 'Rise: ActorType';

CREATE TABLE content.trigger_skill_pool (
    trigger_pool_id integer NOT NULL,
    description text NOT NULL,
    CONSTRAINT trigger_skill_pool_pkey PRIMARY KEY (trigger_pool_id)
);
COMMENT ON TABLE content.trigger_skill_pool IS 'Rise: DT_TriggerSkillPoolWithItem (TriggerSkillWithItem)';
COMMENT ON COLUMN content.trigger_skill_pool.trigger_pool_id IS 'Rise: row name of DT_TriggerSkillPoolWithItem';
COMMENT ON COLUMN content.trigger_skill_pool.description IS 'Rise: Description';

CREATE TABLE content.trigger_skill_pool_skill (
    trigger_pool_id integer NOT NULL,
    position integer NOT NULL,
    magic_id integer NOT NULL,
    trigger_rate integer NOT NULL,
    CONSTRAINT trigger_skill_pool_skill_pkey PRIMARY KEY (trigger_pool_id, position),
    CONSTRAINT trigger_skill_pool_skill_trigger_pool_id_fkey FOREIGN KEY (trigger_pool_id) REFERENCES content.trigger_skill_pool (trigger_pool_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.trigger_skill_pool_skill IS 'Rise: DT_TriggerSkillPoolWithItem (TriggerSkillWithItem), array TriggerPool.TriggerSkillData';
COMMENT ON COLUMN content.trigger_skill_pool_skill.trigger_pool_id IS 'Rise: row name of DT_TriggerSkillPoolWithItem';
COMMENT ON COLUMN content.trigger_skill_pool_skill.position IS 'Rise: position in TriggerPool.TriggerSkillData';
COMMENT ON COLUMN content.trigger_skill_pool_skill.magic_id IS 'Rise: iSkillNum';
COMMENT ON COLUMN content.trigger_skill_pool_skill.trigger_rate IS 'Rise: TriggerRate; unit: unresolved';

CREATE TABLE content.magic_flying_effect (
    flying_effect_id integer NOT NULL,
    skill_name text NOT NULL,
    velocity_x double precision NOT NULL,
    velocity_y double precision NOT NULL,
    velocity_z double precision NOT NULL,
    life real NOT NULL,
    fly_sleep real NOT NULL,
    CONSTRAINT magic_flying_effect_pkey PRIMARY KEY (flying_effect_id)
);
COMMENT ON TABLE content.magic_flying_effect IS 'Rise: DT_FlyVFXInfoDB (FlyVFXInfoDT)';
COMMENT ON COLUMN content.magic_flying_effect.flying_effect_id IS 'Rise: row name of DT_FlyVFXInfoDB';
COMMENT ON COLUMN content.magic_flying_effect.skill_name IS 'Rise: SkillName';
COMMENT ON COLUMN content.magic_flying_effect.velocity_x IS 'Rise: Velocity.X; unit: unresolved';
COMMENT ON COLUMN content.magic_flying_effect.velocity_y IS 'Rise: Velocity.Y; unit: unresolved';
COMMENT ON COLUMN content.magic_flying_effect.velocity_z IS 'Rise: Velocity.Z; unit: unresolved';
COMMENT ON COLUMN content.magic_flying_effect.life IS 'Rise: Life; unit: unresolved';
COMMENT ON COLUMN content.magic_flying_effect.fly_sleep IS 'Rise: FlySleep; unit: unresolved';

CREATE TABLE content.awake_level (
    awake_level integer NOT NULL,
    awake_key text NOT NULL,
    description text NOT NULL,
    main_character_level integer NOT NULL,
    need_maximum_experience bigint NOT NULL,
    is_active boolean NOT NULL,
    is_reset_quest boolean NOT NULL,
    CONSTRAINT awake_level_pkey PRIMARY KEY (awake_level),
    CONSTRAINT awake_level_awake_key_key UNIQUE (awake_key)
);
COMMENT ON TABLE content.awake_level IS 'Rise: DT_PlayerAwakening (CharacterAwakeLevelDT)';
COMMENT ON COLUMN content.awake_level.awake_level IS 'Rise: CharacterAwakeData.AwakeCharacterLevel';
COMMENT ON COLUMN content.awake_level.awake_key IS 'Rise: row name of DT_PlayerAwakening';
COMMENT ON COLUMN content.awake_level.description IS 'Rise: DescriptionText';
COMMENT ON COLUMN content.awake_level.main_character_level IS 'Rise: CharacterAwakeData.MainCharacterLevel';
COMMENT ON COLUMN content.awake_level.need_maximum_experience IS 'Rise: CharacterAwakeData.NeedMaxXP';
COMMENT ON COLUMN content.awake_level.is_active IS 'Rise: CharacterAwakeData.IsActive';
COMMENT ON COLUMN content.awake_level.is_reset_quest IS 'Rise: CharacterAwakeData.IsResetQuest';

CREATE TABLE content.awake_level_required_item (
    awake_level integer NOT NULL,
    position integer NOT NULL,
    item_id integer NOT NULL,
    amount bigint NOT NULL,
    duration integer NOT NULL,
    CONSTRAINT awake_level_required_item_pkey PRIMARY KEY (awake_level, position),
    CONSTRAINT awake_level_required_item_awake_level_fkey FOREIGN KEY (awake_level) REFERENCES content.awake_level (awake_level) ON DELETE RESTRICT
);
COMMENT ON TABLE content.awake_level_required_item IS 'Rise: DT_PlayerAwakening (CharacterAwakeLevelDT), array CharacterAwakeData.RequiredItemList';
COMMENT ON COLUMN content.awake_level_required_item.awake_level IS 'Rise: CharacterAwakeData.AwakeCharacterLevel';
COMMENT ON COLUMN content.awake_level_required_item.position IS 'Rise: position in CharacterAwakeData.RequiredItemList';
COMMENT ON COLUMN content.awake_level_required_item.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.awake_level_required_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.awake_level_required_item.duration IS 'Rise: Duration';

CREATE TABLE content.awake_level_bonus (
    awake_level integer NOT NULL,
    bonus_list text NOT NULL,
    position integer NOT NULL,
    bonus_type smallint NOT NULL,
    bonus_value integer NOT NULL,
    CONSTRAINT awake_level_bonus_pkey PRIMARY KEY (awake_level, bonus_list, position),
    CONSTRAINT awake_level_bonus_awake_level_fkey FOREIGN KEY (awake_level) REFERENCES content.awake_level (awake_level) ON DELETE RESTRICT
);
COMMENT ON TABLE content.awake_level_bonus IS 'Rise: DT_PlayerAwakening (CharacterAwakeLevelDT), arrays CharacterAwakeData.BonusData, CharacterAwakeData.WarriorBonusData, CharacterAwakeData.RogueBonusData, CharacterAwakeData.MageBonusData, CharacterAwakeData.PriestBonusData';
COMMENT ON COLUMN content.awake_level_bonus.awake_level IS 'Rise: CharacterAwakeData.AwakeCharacterLevel';
COMMENT ON COLUMN content.awake_level_bonus.bonus_list IS 'Rise: array name (CharacterAwakeData.BonusData, CharacterAwakeData.WarriorBonusData, CharacterAwakeData.RogueBonusData, CharacterAwakeData.MageBonusData, CharacterAwakeData.PriestBonusData)';
COMMENT ON COLUMN content.awake_level_bonus.position IS 'Rise: position in CharacterAwakeData.BonusData, CharacterAwakeData.WarriorBonusData, CharacterAwakeData.RogueBonusData, CharacterAwakeData.MageBonusData, CharacterAwakeData.PriestBonusData';
COMMENT ON COLUMN content.awake_level_bonus.bonus_type IS 'Rise: BonusType; enum: ERuinType';
COMMENT ON COLUMN content.awake_level_bonus.bonus_value IS 'Rise: BonusValue';

CREATE TABLE content.dungeon (
    zone_id integer NOT NULL,
    dungeon_key text NOT NULL,
    level_name text NOT NULL,
    title text NOT NULL,
    solo_maximum_players integer NOT NULL,
    group_maximum_players integer NOT NULL,
    clan_maximum_players integer NOT NULL,
    raid_maximum_players integer NOT NULL,
    CONSTRAINT dungeon_pkey PRIMARY KEY (zone_id),
    CONSTRAINT dungeon_dungeon_key_key UNIQUE (dungeon_key)
);
COMMENT ON TABLE content.dungeon IS 'Rise: DT_DungeonInfoDB (DungeonsInfoDT)';
COMMENT ON COLUMN content.dungeon.zone_id IS 'Rise: ZoneMainPort';
COMMENT ON COLUMN content.dungeon.dungeon_key IS 'Rise: row name of DT_DungeonInfoDB';
COMMENT ON COLUMN content.dungeon.level_name IS 'Rise: DungeonMapEditorName';
COMMENT ON COLUMN content.dungeon.title IS 'Rise: DungeonTitle';
COMMENT ON COLUMN content.dungeon.solo_maximum_players IS 'Rise: DungeonSoloMaxPlayers';
COMMENT ON COLUMN content.dungeon.group_maximum_players IS 'Rise: DungeonGroupMaxPlayers';
COMMENT ON COLUMN content.dungeon.clan_maximum_players IS 'Rise: DungeonClanMaxPlayers';
COMMENT ON COLUMN content.dungeon.raid_maximum_players IS 'Rise: DungeonRaidMaxPlayers';

CREATE TABLE content.dungeon_difficulty (
    zone_id integer NOT NULL,
    difficulty smallint NOT NULL,
    level_range text NOT NULL,
    CONSTRAINT dungeon_difficulty_pkey PRIMARY KEY (zone_id, difficulty),
    CONSTRAINT dungeon_difficulty_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.dungeon_difficulty IS 'Rise: DT_DungeonInfoDB (DungeonsInfoDT), array LevelDungeon';
COMMENT ON COLUMN content.dungeon_difficulty.zone_id IS 'Rise: ZoneMainPort';
COMMENT ON COLUMN content.dungeon_difficulty.difficulty IS 'Rise: position in LevelDungeon; enum: EDungeonDifficulty';
COMMENT ON COLUMN content.dungeon_difficulty.level_range IS 'Rise: element of LevelDungeon';

CREATE TABLE content.dungeon_feature (
    zone_id integer NOT NULL,
    feature_list text NOT NULL,
    position integer NOT NULL,
    feature_text text NOT NULL,
    CONSTRAINT dungeon_feature_pkey PRIMARY KEY (zone_id, feature_list, position),
    CONSTRAINT dungeon_feature_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.dungeon_feature IS 'Rise: DT_DungeonInfoDB (DungeonsInfoDT), arrays EasyDungeonFeatures, HardDungeonFeatures, HellDungeonFeatures, DeathDungeonFeatures';
COMMENT ON COLUMN content.dungeon_feature.zone_id IS 'Rise: ZoneMainPort';
COMMENT ON COLUMN content.dungeon_feature.feature_list IS 'Rise: array name (EasyDungeonFeatures, HardDungeonFeatures, HellDungeonFeatures, DeathDungeonFeatures)';
COMMENT ON COLUMN content.dungeon_feature.position IS 'Rise: position in EasyDungeonFeatures, HardDungeonFeatures, HellDungeonFeatures, DeathDungeonFeatures';
COMMENT ON COLUMN content.dungeon_feature.feature_text IS 'Rise: element of EasyDungeonFeatures, HardDungeonFeatures, HellDungeonFeatures, DeathDungeonFeatures';

CREATE TABLE content.dungeon_displayed_drop (
    zone_id integer NOT NULL,
    grade_list text NOT NULL,
    position integer NOT NULL,
    item_id integer NOT NULL,
    CONSTRAINT dungeon_displayed_drop_pkey PRIMARY KEY (zone_id, grade_list, position),
    CONSTRAINT dungeon_displayed_drop_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.dungeon_displayed_drop IS 'Rise: DT_DungeonInfoDB (DungeonsInfoDT), arrays DungeonDropItems_Grade1, DungeonDropItems_Grade2, DungeonDropItems_Grade3, DungeonDropItems_Grade4, DungeonDropItems_Grade5, DungeonDropItems_Grade6';
COMMENT ON COLUMN content.dungeon_displayed_drop.zone_id IS 'Rise: ZoneMainPort';
COMMENT ON COLUMN content.dungeon_displayed_drop.grade_list IS 'Rise: array name (DungeonDropItems_Grade1, DungeonDropItems_Grade2, DungeonDropItems_Grade3, DungeonDropItems_Grade4, DungeonDropItems_Grade5, DungeonDropItems_Grade6)';
COMMENT ON COLUMN content.dungeon_displayed_drop.position IS 'Rise: position in DungeonDropItems_Grade1, DungeonDropItems_Grade2, DungeonDropItems_Grade3, DungeonDropItems_Grade4, DungeonDropItems_Grade5, DungeonDropItems_Grade6';
COMMENT ON COLUMN content.dungeon_displayed_drop.item_id IS 'Rise: element of DungeonDropItems_Grade1, DungeonDropItems_Grade2, DungeonDropItems_Grade3, DungeonDropItems_Grade4, DungeonDropItems_Grade5, DungeonDropItems_Grade6';

CREATE TABLE content.dungeon_quest (
    zone_id integer NOT NULL,
    position integer NOT NULL,
    quest_id integer NOT NULL,
    CONSTRAINT dungeon_quest_pkey PRIMARY KEY (zone_id, position),
    CONSTRAINT dungeon_quest_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.dungeon (zone_id) ON DELETE RESTRICT,
    CONSTRAINT dungeon_quest_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.dungeon_quest IS 'Rise: DT_DungeonInfoDB (DungeonsInfoDT), array DungeonQuest';
COMMENT ON COLUMN content.dungeon_quest.zone_id IS 'Rise: ZoneMainPort';
COMMENT ON COLUMN content.dungeon_quest.position IS 'Rise: position in DungeonQuest';
COMMENT ON COLUMN content.dungeon_quest.quest_id IS 'Rise: element of DungeonQuest';

CREATE TABLE content.event_calendar (
    event_key text NOT NULL,
    event_name text NOT NULL,
    event_day integer NOT NULL,
    event_hour text NOT NULL,
    event_minute text NOT NULL,
    need_level text NOT NULL,
    is_flagged boolean NOT NULL,
    hours_all text NOT NULL,
    description_turkish text NOT NULL,
    description_english text NOT NULL,
    winner_experience bigint NOT NULL,
    winner_gold bigint NOT NULL,
    winner_battle_point integer NOT NULL,
    loser_experience bigint NOT NULL,
    loser_gold bigint NOT NULL,
    loser_battle_point integer NOT NULL,
    draw_experience bigint NOT NULL,
    draw_gold bigint NOT NULL,
    draw_battle_point integer NOT NULL,
    CONSTRAINT event_calendar_pkey PRIMARY KEY (event_key)
);
COMMENT ON TABLE content.event_calendar IS 'Rise: DT_EventCalender (Event_CalendarDT)';
COMMENT ON COLUMN content.event_calendar.event_key IS 'Rise: row name of DT_EventCalender';
COMMENT ON COLUMN content.event_calendar.event_name IS 'Rise: EventName';
COMMENT ON COLUMN content.event_calendar.event_day IS 'Rise: EventDay';
COMMENT ON COLUMN content.event_calendar.event_hour IS 'Rise: EventHour';
COMMENT ON COLUMN content.event_calendar.event_minute IS 'Rise: EventMinute';
COMMENT ON COLUMN content.event_calendar.need_level IS 'Rise: NeedLevel';
COMMENT ON COLUMN content.event_calendar.is_flagged IS 'Rise: Status';
COMMENT ON COLUMN content.event_calendar.hours_all IS 'Rise: HoursAll';
COMMENT ON COLUMN content.event_calendar.description_turkish IS 'Rise: EventDescriptionTR';
COMMENT ON COLUMN content.event_calendar.description_english IS 'Rise: EventDescriptionEN';
COMMENT ON COLUMN content.event_calendar.winner_experience IS 'Rise: RewardWinner.experience';
COMMENT ON COLUMN content.event_calendar.winner_gold IS 'Rise: RewardWinner.Gold';
COMMENT ON COLUMN content.event_calendar.winner_battle_point IS 'Rise: RewardWinner.BattlePoint';
COMMENT ON COLUMN content.event_calendar.loser_experience IS 'Rise: RewardLose.experience';
COMMENT ON COLUMN content.event_calendar.loser_gold IS 'Rise: RewardLose.Gold';
COMMENT ON COLUMN content.event_calendar.loser_battle_point IS 'Rise: RewardLose.BattlePoint';
COMMENT ON COLUMN content.event_calendar.draw_experience IS 'Rise: RewardDraw.experience';
COMMENT ON COLUMN content.event_calendar.draw_gold IS 'Rise: RewardDraw.Gold';
COMMENT ON COLUMN content.event_calendar.draw_battle_point IS 'Rise: RewardDraw.BattlePoint';

CREATE TABLE content.event_calendar_reward (
    event_key text NOT NULL,
    reward_list text NOT NULL,
    position integer NOT NULL,
    item_id integer NOT NULL,
    item_name text NOT NULL,
    item_count integer NOT NULL,
    duration integer NOT NULL,
    expiration_time integer NOT NULL,
    flag smallint NOT NULL,
    CONSTRAINT event_calendar_reward_pkey PRIMARY KEY (event_key, reward_list, position),
    CONSTRAINT event_calendar_reward_event_key_fkey FOREIGN KEY (event_key) REFERENCES content.event_calendar (event_key) ON DELETE RESTRICT
);
COMMENT ON TABLE content.event_calendar_reward IS 'Rise: DT_EventCalender (Event_CalendarDT), arrays RewardWinner.GiftInfo, RewardLose.GiftInfo, RewardDraw.GiftInfo';
COMMENT ON COLUMN content.event_calendar_reward.event_key IS 'Rise: row name of DT_EventCalender';
COMMENT ON COLUMN content.event_calendar_reward.reward_list IS 'Rise: array name (RewardWinner.GiftInfo, RewardLose.GiftInfo, RewardDraw.GiftInfo)';
COMMENT ON COLUMN content.event_calendar_reward.position IS 'Rise: position in RewardWinner.GiftInfo, RewardLose.GiftInfo, RewardDraw.GiftInfo';
COMMENT ON COLUMN content.event_calendar_reward.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.event_calendar_reward.item_name IS 'Rise: ItemName';
COMMENT ON COLUMN content.event_calendar_reward.item_count IS 'Rise: Count';
COMMENT ON COLUMN content.event_calendar_reward.duration IS 'Rise: Duration';
COMMENT ON COLUMN content.event_calendar_reward.expiration_time IS 'Rise: ExpirationTime; unit: unresolved';
COMMENT ON COLUMN content.event_calendar_reward.flag IS 'Rise: bFlag';

CREATE TABLE content.event_calendar_reward_server_setting (
    event_key text NOT NULL,
    reward_list text NOT NULL,
    position integer NOT NULL,
    minimum_rank smallint,
    maximum_rank smallint,
    chance_basis_points integer,
    CONSTRAINT event_calendar_reward_server_setting_pkey PRIMARY KEY (event_key, reward_list, position),
    CONSTRAINT event_calendar_reward_server_setting_chance_basis_points_check CHECK (chance_basis_points BETWEEN 1 AND 10000),
    CONSTRAINT event_calendar_reward_server_setting_rank_check CHECK ((minimum_rank IS NULL) = (maximum_rank IS NULL) AND (minimum_rank IS NULL OR (minimum_rank >= 1 AND maximum_rank >= minimum_rank))),
    CONSTRAINT event_calendar_reward_server_setting_kind_check CHECK (minimum_rank IS NOT NULL OR chance_basis_points IS NOT NULL)
);
COMMENT ON TABLE content.event_calendar_reward_server_setting IS 'server: new; operator rank range and chance of a calendar reward (K67), never written by the import';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.event_key IS 'server: new';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.reward_list IS 'server: new';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.position IS 'server: new';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.minimum_rank IS 'server: new';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.maximum_rank IS 'server: new';
COMMENT ON COLUMN content.event_calendar_reward_server_setting.chance_basis_points IS 'server: new; unit: basis points';

CREATE TABLE content.event_default_skill (
    level_name text NOT NULL,
    position integer NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT event_default_skill_pkey PRIMARY KEY (level_name, position)
);
COMMENT ON TABLE content.event_default_skill IS 'Rise: DT_EventDefaultSkills (Event_SkillBarDT), array SkillId';
COMMENT ON COLUMN content.event_default_skill.level_name IS 'Rise: row name of DT_EventDefaultSkills';
COMMENT ON COLUMN content.event_default_skill.position IS 'Rise: position in SkillId';
COMMENT ON COLUMN content.event_default_skill.magic_id IS 'Rise: element of SkillId';

CREATE TABLE content.collection_race (
    collection_race_key text NOT NULL,
    asset_path text NOT NULL,
    description text NOT NULL,
    is_active_asset boolean NOT NULL,
    asset_type_group integer NOT NULL,
    CONSTRAINT collection_race_pkey PRIMARY KEY (collection_race_key)
);
COMMENT ON TABLE content.collection_race IS 'Rise: DT_CollectionRaceInfo (RiseDataAssetList)';
COMMENT ON COLUMN content.collection_race.collection_race_key IS 'Rise: row name of DT_CollectionRaceInfo';
COMMENT ON COLUMN content.collection_race.asset_path IS 'Rise: AssetData';
COMMENT ON COLUMN content.collection_race.description IS 'Rise: Description';
COMMENT ON COLUMN content.collection_race.is_active_asset IS 'Rise: IsActiveAsset';
COMMENT ON COLUMN content.collection_race.asset_type_group IS 'Rise: AssetTypeGroup';

CREATE TABLE content.collection_race_scenario (
    scenario_id integer NOT NULL,
    title text NOT NULL,
    duration_seconds integer NOT NULL,
    maximum_completions integer NOT NULL,
    per_user_limit integer NOT NULL,
    is_completion_notice boolean NOT NULL,
    count_per_completion integer NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    minimum_awake_level integer NOT NULL,
    maximum_awake_level integer NOT NULL,
    minimum_game_master_level integer NOT NULL,
    maximum_game_master_level integer NOT NULL,
    minimum_gear_score integer NOT NULL,
    maximum_gear_score integer NOT NULL,
    created_by integer NOT NULL,
    created_at timestamptz NOT NULL,
    updated_at timestamptz NOT NULL,
    CONSTRAINT collection_race_scenario_pkey PRIMARY KEY (scenario_id),
    CONSTRAINT collection_race_scenario_level_check CHECK (minimum_level <= maximum_level)
);
COMMENT ON TABLE content.collection_race_scenario IS 'Rise: SDK CollectionRacePlusScenario';
COMMENT ON COLUMN content.collection_race_scenario.scenario_id IS 'Rise: ID';
COMMENT ON COLUMN content.collection_race_scenario.title IS 'Rise: Title';
COMMENT ON COLUMN content.collection_race_scenario.duration_seconds IS 'Rise: DurationSec; unit: seconds';
COMMENT ON COLUMN content.collection_race_scenario.maximum_completions IS 'Rise: MaxCompletions';
COMMENT ON COLUMN content.collection_race_scenario.per_user_limit IS 'Rise: PerUserLimit';
COMMENT ON COLUMN content.collection_race_scenario.is_completion_notice IS 'Rise: CompletionNotice';
COMMENT ON COLUMN content.collection_race_scenario.count_per_completion IS 'Rise: CountPerCompletion';
COMMENT ON COLUMN content.collection_race_scenario.minimum_level IS 'Rise: MinLevel';
COMMENT ON COLUMN content.collection_race_scenario.maximum_level IS 'Rise: MaxLevel';
COMMENT ON COLUMN content.collection_race_scenario.minimum_awake_level IS 'Rise: MinAwakeLevel';
COMMENT ON COLUMN content.collection_race_scenario.maximum_awake_level IS 'Rise: MaxAwakeLevel';
COMMENT ON COLUMN content.collection_race_scenario.minimum_game_master_level IS 'Rise: MinGMLevel';
COMMENT ON COLUMN content.collection_race_scenario.maximum_game_master_level IS 'Rise: MaxGMLevel';
COMMENT ON COLUMN content.collection_race_scenario.minimum_gear_score IS 'Rise: MinGearScore';
COMMENT ON COLUMN content.collection_race_scenario.maximum_gear_score IS 'Rise: MaxGearScore';
COMMENT ON COLUMN content.collection_race_scenario.created_by IS 'Rise: CreatedBy';
COMMENT ON COLUMN content.collection_race_scenario.created_at IS 'Rise: CreatedAt';
COMMENT ON COLUMN content.collection_race_scenario.updated_at IS 'Rise: UpdatedAt';
