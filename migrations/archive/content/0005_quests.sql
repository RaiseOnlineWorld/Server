-- Group 14d: quests (approved 2026-12-07, K50, K59, K61; docs/data/tables/_approvals.md).
-- content.quest_map and content.quest_map_former_path are registry tables (K50): only the registry step
-- of ro-import writes them, rows are never deleted, and they are backed up with the game data
-- (quest_map.md section 4). Twelve imported tables come from the quest assets of the paks (extractor
-- quest_asset) and from QUEST_MANAGER; quest_reset_hash and quest_disabled_hash have no rows (K27).
-- Foreign keys follow the table documents (section 3); quest.lock_quest_id refers to the registry, which
-- keeps removed quests, so a patch that removes a lock quest never stops the import (K74). References that a key cannot hold are checked
-- references of the import report instead: slot_teleport_item_id and quest_bring_task.item_id ->
-- content.item (14b), quest_registration.npc_id -> content.npc_template and quest_required_zone.zone_id
-- -> content.zone_definition (14f, a later group).

CREATE TABLE content.quest_map (
    quest_id integer NOT NULL,
    quest_path text NOT NULL,
    name text,
    quest_hash integer,
    quest_nation smallint,
    first_build text NOT NULL,
    last_seen_build text NOT NULL,
    removed_in_build text,
    CONSTRAINT quest_map_pkey PRIMARY KEY (quest_id),
    CONSTRAINT quest_map_quest_path_key UNIQUE (quest_path)
);
CREATE UNIQUE INDEX quest_map_lower_quest_path_key ON content.quest_map (lower(quest_path));
CREATE INDEX quest_map_quest_hash_idx ON content.quest_map (quest_hash);
COMMENT ON TABLE content.quest_map IS 'server: new; our quest number and its Rise identities (K50), written only by the registry step';
COMMENT ON COLUMN content.quest_map.quest_id IS 'server: new';
COMMENT ON COLUMN content.quest_map.quest_path IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_map.name IS 'Rise: Name';
COMMENT ON COLUMN content.quest_map.quest_hash IS 'Rise: QuestHash';
COMMENT ON COLUMN content.quest_map.quest_nation IS 'Rise: QuestNation; enum: Nation';
COMMENT ON COLUMN content.quest_map.first_build IS 'server: new';
COMMENT ON COLUMN content.quest_map.last_seen_build IS 'server: new';
COMMENT ON COLUMN content.quest_map.removed_in_build IS 'server: new';

CREATE TABLE content.quest_map_former_path (
    quest_path text NOT NULL,
    quest_id integer NOT NULL,
    replaced_in_build text NOT NULL,
    CONSTRAINT quest_map_former_path_pkey PRIMARY KEY (quest_path, replaced_in_build),
    CONSTRAINT quest_map_former_path_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT
);
CREATE INDEX quest_map_former_path_lower_quest_path_idx ON content.quest_map_former_path (lower(quest_path));
CREATE INDEX quest_map_former_path_quest_id_idx ON content.quest_map_former_path (quest_id);
COMMENT ON TABLE content.quest_map_former_path IS 'server: new; paths of quests before a declared move (K50), written only by the registry step';
COMMENT ON COLUMN content.quest_map_former_path.quest_path IS 'server: new';
COMMENT ON COLUMN content.quest_map_former_path.quest_id IS 'server: new';
COMMENT ON COLUMN content.quest_map_former_path.replaced_in_build IS 'server: new';

CREATE TABLE content.quest (
    quest_id integer NOT NULL,
    name text NOT NULL,
    text_offered text NOT NULL,
    text_objectives text NOT NULL,
    text_dialog text NOT NULL,
    text_remind text NOT NULL,
    text_completed text NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    quest_zones text NOT NULL,
    repeat_hours integer NOT NULL,
    experience bigint NOT NULL,
    experience_with_premium bigint NOT NULL,
    gold bigint NOT NULL,
    battle_point bigint NOT NULL,
    is_other_npc boolean NOT NULL,
    other_npc_name text NOT NULL,
    owner_npc_name text NOT NULL,
    is_party boolean NOT NULL,
    is_only_solo boolean NOT NULL,
    is_all_item_give boolean NOT NULL,
    lock_quest_id integer,
    quest_nation smallint NOT NULL,
    is_tutorial boolean NOT NULL,
    is_account_quest boolean NOT NULL,
    is_randomize_pool_quest boolean NOT NULL,
    regional_limit smallint NOT NULL,
    quest_system_type smallint NOT NULL,
    quest_expiration_minute integer NOT NULL,
    is_auto_complete_quest boolean NOT NULL,
    minimum_gear_score integer NOT NULL,
    maximum_gear_score integer NOT NULL,
    minimum_action_points integer NOT NULL,
    maximum_action_points integer NOT NULL,
    minimum_monthly_battle_points bigint NOT NULL,
    maximum_monthly_battle_points bigint NOT NULL,
    is_repeatable_quest boolean NOT NULL,
    is_teleportable_slot_quest boolean NOT NULL,
    slot_teleport_cost_price bigint NOT NULL,
    slot_teleport_item_id integer NOT NULL,
    slot_teleport_add_cooldown integer NOT NULL,
    quest_hash integer NOT NULL,
    friend_quest_hash integer NOT NULL,
    CONSTRAINT quest_pkey PRIMARY KEY (quest_id),
    CONSTRAINT quest_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_lock_quest_id_fkey FOREIGN KEY (lock_quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT
);
CREATE INDEX quest_lock_quest_id_idx ON content.quest (lock_quest_id);
CREATE INDEX quest_quest_hash_idx ON content.quest (quest_hash);
COMMENT ON TABLE content.quest IS 'Rise: asset class Quest';
COMMENT ON COLUMN content.quest.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest.name IS 'Rise: Name';
COMMENT ON COLUMN content.quest.text_offered IS 'Rise: TextOffered';
COMMENT ON COLUMN content.quest.text_objectives IS 'Rise: TextObjectives';
COMMENT ON COLUMN content.quest.text_dialog IS 'Rise: TextDialog';
COMMENT ON COLUMN content.quest.text_remind IS 'Rise: TextRemind';
COMMENT ON COLUMN content.quest.text_completed IS 'Rise: TextCompleted';
COMMENT ON COLUMN content.quest.minimum_level IS 'Rise: MinLevel';
COMMENT ON COLUMN content.quest.maximum_level IS 'Rise: MaxLevel';
COMMENT ON COLUMN content.quest.quest_zones IS 'Rise: QuestZones';
COMMENT ON COLUMN content.quest.repeat_hours IS 'Rise: Hour; unit: hours';
COMMENT ON COLUMN content.quest.experience IS 'Rise: exp';
COMMENT ON COLUMN content.quest.experience_with_premium IS 'Rise: ExpWithPremium';
COMMENT ON COLUMN content.quest.gold IS 'Rise: Gold';
COMMENT ON COLUMN content.quest.battle_point IS 'Rise: RP';
COMMENT ON COLUMN content.quest.is_other_npc IS 'Rise: OtherNpc';
COMMENT ON COLUMN content.quest.other_npc_name IS 'Rise: OtherNpcName';
COMMENT ON COLUMN content.quest.owner_npc_name IS 'Rise: OwnerNpcName';
COMMENT ON COLUMN content.quest.is_party IS 'Rise: IsParty';
COMMENT ON COLUMN content.quest.is_only_solo IS 'Rise: IsOnlySolo';
COMMENT ON COLUMN content.quest.is_all_item_give IS 'Rise: AllItemGive';
COMMENT ON COLUMN content.quest.lock_quest_id IS 'Rise: LockQuest';
COMMENT ON COLUMN content.quest.quest_nation IS 'Rise: QuestNation; enum: Nation';
COMMENT ON COLUMN content.quest.is_tutorial IS 'Rise: IsTutorial';
COMMENT ON COLUMN content.quest.is_account_quest IS 'Rise: IsAccountQuest';
COMMENT ON COLUMN content.quest.is_randomize_pool_quest IS 'Rise: IsRandomizePoolQuest';
COMMENT ON COLUMN content.quest.regional_limit IS 'Rise: RegionalLimit; enum: EQuestAreaType';
COMMENT ON COLUMN content.quest.quest_system_type IS 'Rise: QuestSystemType; enum: EQuestSystemType';
COMMENT ON COLUMN content.quest.quest_expiration_minute IS 'Rise: QuestExpirationMinute';
COMMENT ON COLUMN content.quest.is_auto_complete_quest IS 'Rise: IsAutoCompleteQuest';
COMMENT ON COLUMN content.quest.minimum_gear_score IS 'Rise: MinGearScore';
COMMENT ON COLUMN content.quest.maximum_gear_score IS 'Rise: MaxGearScore';
COMMENT ON COLUMN content.quest.minimum_action_points IS 'Rise: MinActionPoints';
COMMENT ON COLUMN content.quest.maximum_action_points IS 'Rise: MaxActionPoints';
COMMENT ON COLUMN content.quest.minimum_monthly_battle_points IS 'Rise: MinMonthlyBattlePoints';
COMMENT ON COLUMN content.quest.maximum_monthly_battle_points IS 'Rise: MaxMonthlyBattlePoints';
COMMENT ON COLUMN content.quest.is_repeatable_quest IS 'Rise: IsRepeatableQuest';
COMMENT ON COLUMN content.quest.is_teleportable_slot_quest IS 'Rise: IsTeleportableSlotQuest';
COMMENT ON COLUMN content.quest.slot_teleport_cost_price IS 'Rise: SlotTeleportCostPrice';
COMMENT ON COLUMN content.quest.slot_teleport_item_id IS 'Rise: SlotTeleportItemNum';
COMMENT ON COLUMN content.quest.slot_teleport_add_cooldown IS 'Rise: SlotTeleportAddCooldown; unit: unresolved';
COMMENT ON COLUMN content.quest.quest_hash IS 'Rise: QuestHash';
COMMENT ON COLUMN content.quest.friend_quest_hash IS 'Rise: FirendQuestHash';

CREATE TABLE content.quest_registration (
    quest_registration_id integer NOT NULL,
    server_id text NOT NULL,
    zone_base_id integer NOT NULL,
    npc_id integer NOT NULL,
    nation integer NOT NULL,
    quest_type integer NOT NULL,
    quest_id integer NOT NULL,
    status integer NOT NULL,
    CONSTRAINT quest_registration_pkey PRIMARY KEY (quest_registration_id),
    CONSTRAINT quest_registration_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest_map (quest_id) ON DELETE RESTRICT
);
CREATE INDEX quest_registration_npc_id_idx ON content.quest_registration (npc_id);
CREATE INDEX quest_registration_quest_id_idx ON content.quest_registration (quest_id);
COMMENT ON TABLE content.quest_registration IS 'Rise: QUEST_MANAGER';
COMMENT ON COLUMN content.quest_registration.quest_registration_id IS 'Rise: ID';
COMMENT ON COLUMN content.quest_registration.server_id IS 'Rise: ServerID';
COMMENT ON COLUMN content.quest_registration.zone_base_id IS 'Rise: ZoneBaseNum';
COMMENT ON COLUMN content.quest_registration.npc_id IS 'Rise: NpcID';
COMMENT ON COLUMN content.quest_registration.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.quest_registration.quest_type IS 'Rise: Type';
COMMENT ON COLUMN content.quest_registration.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_registration.status IS 'Rise: Status';

CREATE TABLE content.quest_kill_task (
    quest_id integer NOT NULL,
    task_number smallint NOT NULL,
    character_to_kill_id integer NOT NULL,
    secondary_alternative_character_to_kill_id integer NOT NULL,
    tertiary_alternative_character_to_kill_id integer NOT NULL,
    quaternary_alternative_character_to_kill_id integer NOT NULL,
    fifth_alternate_character_to_kill_id integer NOT NULL,
    sixth_alternate_character_to_kill_id integer NOT NULL,
    kill_name text NOT NULL,
    number_of_kills integer NOT NULL,
    number_of_kills_mage_class_shield integer NOT NULL,
    number_of_kills_mage_class_staff integer NOT NULL,
    number_of_kills_rogue_class_archer integer NOT NULL,
    number_of_kills_rogue_class_assassin integer NOT NULL,
    npc_name text NOT NULL,
    is_hour_limited boolean NOT NULL,
    minimum_hour_limit integer NOT NULL,
    maximum_hour_limit integer NOT NULL,
    CONSTRAINT quest_kill_task_pkey PRIMARY KEY (quest_id, task_number),
    CONSTRAINT quest_kill_task_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_kill_task IS 'Rise: Quest.KillTasks (QuestTaskKill)';
COMMENT ON COLUMN content.quest_kill_task.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_kill_task.task_number IS 'server: new';
COMMENT ON COLUMN content.quest_kill_task.character_to_kill_id IS 'Rise: CharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.secondary_alternative_character_to_kill_id IS 'Rise: SecondaryAlternativeCharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.tertiary_alternative_character_to_kill_id IS 'Rise: TertiaryAlternativeCharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.quaternary_alternative_character_to_kill_id IS 'Rise: QuaternaryAlternativeCharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.fifth_alternate_character_to_kill_id IS 'Rise: FifthAlternateCharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.sixth_alternate_character_to_kill_id IS 'Rise: SixthAlternateCharacterToKillID';
COMMENT ON COLUMN content.quest_kill_task.kill_name IS 'Rise: KillName';
COMMENT ON COLUMN content.quest_kill_task.number_of_kills IS 'Rise: NumberOfKills';
COMMENT ON COLUMN content.quest_kill_task.number_of_kills_mage_class_shield IS 'Rise: NumberOfKillsMageClassShield';
COMMENT ON COLUMN content.quest_kill_task.number_of_kills_mage_class_staff IS 'Rise: NumberOfKillsMageClassStaff';
COMMENT ON COLUMN content.quest_kill_task.number_of_kills_rogue_class_archer IS 'Rise: NumberOfKillsRogueClassArcher';
COMMENT ON COLUMN content.quest_kill_task.number_of_kills_rogue_class_assassin IS 'Rise: NumberOfKillsRogueClassAssassin';
COMMENT ON COLUMN content.quest_kill_task.npc_name IS 'Rise: NpcName';
COMMENT ON COLUMN content.quest_kill_task.is_hour_limited IS 'Rise: HourLimitlyTask';
COMMENT ON COLUMN content.quest_kill_task.minimum_hour_limit IS 'Rise: MinHourLimit; unit: unresolved';
COMMENT ON COLUMN content.quest_kill_task.maximum_hour_limit IS 'Rise: MaxHourLimit; unit: unresolved';

CREATE TABLE content.quest_kill_task_slot (
    quest_id integer NOT NULL,
    task_number smallint NOT NULL,
    slot_number smallint NOT NULL,
    slot_name text NOT NULL,
    CONSTRAINT quest_kill_task_slot_pkey PRIMARY KEY (quest_id, task_number, slot_number),
    CONSTRAINT quest_kill_task_slot_quest_id_fkey FOREIGN KEY (quest_id, task_number) REFERENCES content.quest_kill_task (quest_id, task_number) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_kill_task_slot IS 'Rise: QuestTaskKill.SlotName';
COMMENT ON COLUMN content.quest_kill_task_slot.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_kill_task_slot.task_number IS 'server: new';
COMMENT ON COLUMN content.quest_kill_task_slot.slot_number IS 'server: new';
COMMENT ON COLUMN content.quest_kill_task_slot.slot_name IS 'Rise: SlotName';

CREATE TABLE content.quest_bring_task (
    quest_id integer NOT NULL,
    task_number smallint NOT NULL,
    item_id integer NOT NULL,
    amount_to_bring integer NOT NULL,
    npc_name text NOT NULL,
    CONSTRAINT quest_bring_task_pkey PRIMARY KEY (quest_id, task_number),
    CONSTRAINT quest_bring_task_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT
);
CREATE INDEX quest_bring_task_item_id_idx ON content.quest_bring_task (item_id);
COMMENT ON TABLE content.quest_bring_task IS 'Rise: Quest.BringTasks (QuestTaskBring)';
COMMENT ON COLUMN content.quest_bring_task.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_bring_task.task_number IS 'server: new';
COMMENT ON COLUMN content.quest_bring_task.item_id IS 'Rise: ItemToBringItemID';
COMMENT ON COLUMN content.quest_bring_task.amount_to_bring IS 'Rise: AmountToBring';
COMMENT ON COLUMN content.quest_bring_task.npc_name IS 'Rise: NpcName';

CREATE TABLE content.quest_bring_task_slot (
    quest_id integer NOT NULL,
    task_number smallint NOT NULL,
    slot_number smallint NOT NULL,
    slot_name text NOT NULL,
    CONSTRAINT quest_bring_task_slot_pkey PRIMARY KEY (quest_id, task_number, slot_number),
    CONSTRAINT quest_bring_task_slot_quest_id_fkey FOREIGN KEY (quest_id, task_number) REFERENCES content.quest_bring_task (quest_id, task_number) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_bring_task_slot IS 'Rise: QuestTaskBring.SlotName';
COMMENT ON COLUMN content.quest_bring_task_slot.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_bring_task_slot.task_number IS 'server: new';
COMMENT ON COLUMN content.quest_bring_task_slot.slot_number IS 'server: new';
COMMENT ON COLUMN content.quest_bring_task_slot.slot_name IS 'Rise: SlotName';

CREATE TABLE content.quest_reward_item (
    quest_id integer NOT NULL,
    reward_number smallint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    player_class_type integer NOT NULL,
    give_flag smallint NOT NULL,
    give_hours integer NOT NULL,
    expiration_time integer NOT NULL,
    CONSTRAINT quest_reward_item_pkey PRIMARY KEY (quest_id, reward_number),
    CONSTRAINT quest_reward_item_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_reward_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
CREATE INDEX quest_reward_item_item_id_idx ON content.quest_reward_item (item_id);
COMMENT ON TABLE content.quest_reward_item IS 'Rise: Quest.RewardsItemList (QuestRewardsItem)';
COMMENT ON COLUMN content.quest_reward_item.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_reward_item.reward_number IS 'server: new';
COMMENT ON COLUMN content.quest_reward_item.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.quest_reward_item.amount IS 'Rise: Amount';
COMMENT ON COLUMN content.quest_reward_item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.quest_reward_item.player_class_type IS 'Rise: PlayerClassType';
COMMENT ON COLUMN content.quest_reward_item.give_flag IS 'Rise: GiveFlag; enum: ItemFlag';
COMMENT ON COLUMN content.quest_reward_item.give_hours IS 'Rise: GiveHours; unit: hours';
COMMENT ON COLUMN content.quest_reward_item.expiration_time IS 'Rise: ExpirationTime; unit: unresolved';

CREATE TABLE content.quest_required_equipment (
    quest_id integer NOT NULL,
    requirement_number smallint NOT NULL,
    equipment_slot smallint NOT NULL,
    item_id integer NOT NULL,
    CONSTRAINT quest_required_equipment_pkey PRIMARY KEY (quest_id, requirement_number, equipment_slot, item_id),
    CONSTRAINT quest_required_equipment_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT,
    CONSTRAINT quest_required_equipment_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_required_equipment IS 'Rise: Quest.NeedEquipments (QuestNeedEquipments)';
COMMENT ON COLUMN content.quest_required_equipment.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_required_equipment.requirement_number IS 'server: new';
COMMENT ON COLUMN content.quest_required_equipment.equipment_slot IS 'Rise: EquipmentSlots';
COMMENT ON COLUMN content.quest_required_equipment.item_id IS 'Rise: ItemIDs';

CREATE TABLE content.quest_required_premium (
    quest_id integer NOT NULL,
    premium_type smallint NOT NULL,
    CONSTRAINT quest_required_premium_pkey PRIMARY KEY (quest_id, premium_type),
    CONSTRAINT quest_required_premium_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_required_premium IS 'Rise: Quest.NeedPremiums';
COMMENT ON COLUMN content.quest_required_premium.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_required_premium.premium_type IS 'Rise: NeedPremiums; enum: EPremiumType';

CREATE TABLE content.quest_required_zone (
    quest_id integer NOT NULL,
    zone_id integer NOT NULL,
    CONSTRAINT quest_required_zone_pkey PRIMARY KEY (quest_id, zone_id),
    CONSTRAINT quest_required_zone_quest_id_fkey FOREIGN KEY (quest_id) REFERENCES content.quest (quest_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.quest_required_zone IS 'Rise: Quest.NeedZones';
COMMENT ON COLUMN content.quest_required_zone.quest_id IS 'Rise: AssetPath';
COMMENT ON COLUMN content.quest_required_zone.zone_id IS 'Rise: NeedZones';

CREATE TABLE content.skill_quest (
    magic_id integer NOT NULL,
    asset_path text NOT NULL,
    quest_nation smallint NOT NULL,
    quest_class_player smallint NOT NULL,
    quest_player_level integer NOT NULL,
    gold_cost bigint NOT NULL,
    secondary_gold_cost bigint NOT NULL,
    CONSTRAINT skill_quest_pkey PRIMARY KEY (magic_id),
    CONSTRAINT skill_quest_asset_path_key UNIQUE (asset_path),
    CONSTRAINT skill_quest_magic_id_fkey FOREIGN KEY (magic_id) REFERENCES content.magic (magic_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.skill_quest IS 'Rise: asset class SkillQuest';
COMMENT ON COLUMN content.skill_quest.magic_id IS 'Rise: SkillId';
COMMENT ON COLUMN content.skill_quest.asset_path IS 'Rise: AssetPath';
COMMENT ON COLUMN content.skill_quest.quest_nation IS 'Rise: QuestNation; enum: Nation';
COMMENT ON COLUMN content.skill_quest.quest_class_player IS 'Rise: QuestClassPlayer; enum: EPlayerClass';
COMMENT ON COLUMN content.skill_quest.quest_player_level IS 'Rise: QuestPlayerLvl';
COMMENT ON COLUMN content.skill_quest.gold_cost IS 'Rise: GoldReward';
COMMENT ON COLUMN content.skill_quest.secondary_gold_cost IS 'Rise: SecondaryGoldReward';

CREATE TABLE content.skill_quest_cost_item (
    magic_id integer NOT NULL,
    item_group smallint NOT NULL,
    item_number smallint NOT NULL,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    CONSTRAINT skill_quest_cost_item_pkey PRIMARY KEY (magic_id, item_group, item_number),
    CONSTRAINT skill_quest_cost_item_magic_id_fkey FOREIGN KEY (magic_id) REFERENCES content.skill_quest (magic_id) ON DELETE RESTRICT,
    CONSTRAINT skill_quest_cost_item_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT
);
COMMENT ON TABLE content.skill_quest_cost_item IS 'Rise: SkillQuest.RewardItem, SkillQuest.SecondaryRewardItem';
COMMENT ON COLUMN content.skill_quest_cost_item.magic_id IS 'Rise: SkillId';
COMMENT ON COLUMN content.skill_quest_cost_item.item_group IS 'server: new';
COMMENT ON COLUMN content.skill_quest_cost_item.item_number IS 'server: new';
COMMENT ON COLUMN content.skill_quest_cost_item.item_id IS 'Rise: ItemId';
COMMENT ON COLUMN content.skill_quest_cost_item.amount IS 'Rise: Amount';

CREATE TABLE content.quest_reset_hash (
    quest_hash integer NOT NULL,
    CONSTRAINT quest_reset_hash_pkey PRIMARY KEY (quest_hash)
);
COMMENT ON TABLE content.quest_reset_hash IS 'Rise: console commands quest.addresetquesthash, quest.clearresetquesthash, quest.dumpresetquesthash; no rows (K27)';
COMMENT ON COLUMN content.quest_reset_hash.quest_hash IS 'Rise: QuestHash';

CREATE TABLE content.quest_disabled_hash (
    quest_hash integer NOT NULL,
    CONSTRAINT quest_disabled_hash_pkey PRIMARY KEY (quest_hash)
);
COMMENT ON TABLE content.quest_disabled_hash IS 'Rise: client list of disabled quest hashes (0x14C33F8E8); no rows (K27)';
COMMENT ON COLUMN content.quest_disabled_hash.quest_hash IS 'Rise: QuestHash';
