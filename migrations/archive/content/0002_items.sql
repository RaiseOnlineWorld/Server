-- Group 14b (items), content tables: docs/data/tables/{item_base,item,item_set,item_set_extra,item_change,
-- item_rune_gear_score}.md, mappings in docs/data/mapping. Approved 2026-12-07 (K57, K58, K59).
-- Rows come from the RAM tables of the snapshot (dump_ram_<TABLE>.jsonl); written only by ro-import.
-- Column order = mapping order. No foreign keys between these tables: the item number resolves to its
-- base by computation (item.md section 4), and set and recipe ids may name no item (0 or removed items).

CREATE TABLE content.item_base (
    item_base_id integer NOT NULL,
    extension_number integer NOT NULL,
    name text NOT NULL,
    description text NOT NULL,
    icon_id integer NOT NULL,
    texture_id integer NOT NULL,
    kind integer NOT NULL,
    race integer NOT NULL,
    slot integer NOT NULL,
    class integer NOT NULL,
    CONSTRAINT item_base_pkey PRIMARY KEY (item_base_id)
);

COMMENT ON TABLE content.item_base IS 'Rise: ITEMBASE';
COMMENT ON COLUMN content.item_base.item_base_id IS 'Rise: Num';
COMMENT ON COLUMN content.item_base.extension_number IS 'Rise: Ext';
COMMENT ON COLUMN content.item_base.name IS 'Rise: strName';
COMMENT ON COLUMN content.item_base.description IS 'Rise: strDesc';
COMMENT ON COLUMN content.item_base.icon_id IS 'Rise: IconID';
COMMENT ON COLUMN content.item_base.texture_id IS 'Rise: TextureID';
COMMENT ON COLUMN content.item_base.kind IS 'Rise: Kind';
COMMENT ON COLUMN content.item_base.race IS 'Rise: Race';
COMMENT ON COLUMN content.item_base.slot IS 'Rise: Slot';
COMMENT ON COLUMN content.item_base.class IS 'Rise: Class';

CREATE TABLE content.item (
    item_id integer NOT NULL,
    extension_number integer NOT NULL,
    name text NOT NULL,
    description text NOT NULL,
    icon_id integer NOT NULL,
    kind integer NOT NULL,
    slot integer NOT NULL,
    race integer NOT NULL,
    class integer NOT NULL,
    damage integer NOT NULL,
    delay integer NOT NULL,
    range integer NOT NULL,
    weight integer NOT NULL,
    duration integer NOT NULL,
    buy_price bigint NOT NULL,
    sell_price bigint NOT NULL,
    defense integer NOT NULL,
    countable integer NOT NULL,
    effect1 integer NOT NULL,
    effect2 integer NOT NULL,
    required_level integer NOT NULL,
    required_maximum_level integer NOT NULL,
    required_rank integer NOT NULL,
    required_title integer NOT NULL,
    required_strength integer NOT NULL,
    required_stamina integer NOT NULL,
    required_dexterity integer NOT NULL,
    required_intelligence integer NOT NULL,
    required_charisma integer NOT NULL,
    selling_group integer NOT NULL,
    item_type integer NOT NULL,
    hit_rate integer NOT NULL,
    evasion_rate integer NOT NULL,
    dagger_defense integer NOT NULL,
    sword_defense integer NOT NULL,
    mace_defense integer NOT NULL,
    axe_defense integer NOT NULL,
    spear_defense integer NOT NULL,
    bow_defense integer NOT NULL,
    jamadar_defense integer NOT NULL,
    fire_damage integer NOT NULL,
    ice_damage integer NOT NULL,
    lightning_damage integer NOT NULL,
    poison_damage integer NOT NULL,
    health_drain integer NOT NULL,
    mana_damage integer NOT NULL,
    mana_drain integer NOT NULL,
    mirror_damage integer NOT NULL,
    drop_rate integer NOT NULL,
    strength_bonus integer NOT NULL,
    stamina_bonus integer NOT NULL,
    dexterity_bonus integer NOT NULL,
    intelligence_bonus integer NOT NULL,
    charisma_bonus integer NOT NULL,
    maximum_health_bonus integer NOT NULL,
    maximum_mana_bonus integer NOT NULL,
    fire_resistance integer NOT NULL,
    cold_resistance integer NOT NULL,
    lightning_resistance integer NOT NULL,
    magic_resistance integer NOT NULL,
    poison_resistance integer NOT NULL,
    curse_resistance integer NOT NULL,
    item_class integer NOT NULL,
    set_number integer NOT NULL,
    given_item_flag integer NOT NULL,
    gear_score_warrior integer NOT NULL,
    gear_score_rogue integer NOT NULL,
    gear_score_mage integer NOT NULL,
    gear_score_priest integer NOT NULL,
    set_extra_number integer NOT NULL,
    CONSTRAINT item_pkey PRIMARY KEY (item_id)
);

COMMENT ON TABLE content.item IS 'Rise: ITEMEXT_0 .. ITEMEXT_41';
COMMENT ON COLUMN content.item.item_id IS 'Rise: Num';
COMMENT ON COLUMN content.item.extension_number IS 'Rise: Ext';
COMMENT ON COLUMN content.item.name IS 'Rise: strName';
COMMENT ON COLUMN content.item.description IS 'Rise: strDesc';
COMMENT ON COLUMN content.item.icon_id IS 'Rise: IconID';
COMMENT ON COLUMN content.item.kind IS 'Rise: Kind';
COMMENT ON COLUMN content.item.slot IS 'Rise: Slot';
COMMENT ON COLUMN content.item.race IS 'Rise: Race';
COMMENT ON COLUMN content.item.class IS 'Rise: Class';
COMMENT ON COLUMN content.item.damage IS 'Rise: Damage';
COMMENT ON COLUMN content.item.delay IS 'Rise: Delay; unit: unresolved';
COMMENT ON COLUMN content.item.range IS 'Rise: Range';
COMMENT ON COLUMN content.item.weight IS 'Rise: Weight';
COMMENT ON COLUMN content.item.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.item.buy_price IS 'Rise: BuyPrice';
COMMENT ON COLUMN content.item.sell_price IS 'Rise: SellPrice';
COMMENT ON COLUMN content.item.defense IS 'Rise: Ac';
COMMENT ON COLUMN content.item.countable IS 'Rise: Countable';
COMMENT ON COLUMN content.item.effect1 IS 'Rise: Effect1';
COMMENT ON COLUMN content.item.effect2 IS 'Rise: Effect2';
COMMENT ON COLUMN content.item.required_level IS 'Rise: ReqLevel';
COMMENT ON COLUMN content.item.required_maximum_level IS 'Rise: ReqLevelMax';
COMMENT ON COLUMN content.item.required_rank IS 'Rise: ReqRank';
COMMENT ON COLUMN content.item.required_title IS 'Rise: ReqTitle';
COMMENT ON COLUMN content.item.required_strength IS 'Rise: ReqStr';
COMMENT ON COLUMN content.item.required_stamina IS 'Rise: ReqSta';
COMMENT ON COLUMN content.item.required_dexterity IS 'Rise: ReqDex';
COMMENT ON COLUMN content.item.required_intelligence IS 'Rise: ReqIntel';
COMMENT ON COLUMN content.item.required_charisma IS 'Rise: ReqCha';
COMMENT ON COLUMN content.item.selling_group IS 'Rise: SellingGroup';
COMMENT ON COLUMN content.item.item_type IS 'Rise: ItemType';
COMMENT ON COLUMN content.item.hit_rate IS 'Rise: Hitrate; unit: unresolved';
COMMENT ON COLUMN content.item.evasion_rate IS 'Rise: Evasionrate; unit: unresolved';
COMMENT ON COLUMN content.item.dagger_defense IS 'Rise: DaggerAc';
COMMENT ON COLUMN content.item.sword_defense IS 'Rise: SwordAc';
COMMENT ON COLUMN content.item.mace_defense IS 'Rise: MaceAc';
COMMENT ON COLUMN content.item.axe_defense IS 'Rise: AxeAc';
COMMENT ON COLUMN content.item.spear_defense IS 'Rise: SpearAc';
COMMENT ON COLUMN content.item.bow_defense IS 'Rise: BowAc';
COMMENT ON COLUMN content.item.jamadar_defense IS 'Rise: JamadarAC';
COMMENT ON COLUMN content.item.fire_damage IS 'Rise: FireDamage';
COMMENT ON COLUMN content.item.ice_damage IS 'Rise: IceDamage';
COMMENT ON COLUMN content.item.lightning_damage IS 'Rise: LightningDamage';
COMMENT ON COLUMN content.item.poison_damage IS 'Rise: PoisonDamage';
COMMENT ON COLUMN content.item.health_drain IS 'Rise: HPDrain; unit: unresolved';
COMMENT ON COLUMN content.item.mana_damage IS 'Rise: MPDamage; unit: unresolved';
COMMENT ON COLUMN content.item.mana_drain IS 'Rise: MPDrain; unit: unresolved';
COMMENT ON COLUMN content.item.mirror_damage IS 'Rise: MirrorDamage; unit: unresolved';
COMMENT ON COLUMN content.item.drop_rate IS 'Rise: Droprate';
COMMENT ON COLUMN content.item.strength_bonus IS 'Rise: StrB';
COMMENT ON COLUMN content.item.stamina_bonus IS 'Rise: StaB';
COMMENT ON COLUMN content.item.dexterity_bonus IS 'Rise: DexB';
COMMENT ON COLUMN content.item.intelligence_bonus IS 'Rise: IntelB';
COMMENT ON COLUMN content.item.charisma_bonus IS 'Rise: ChaB';
COMMENT ON COLUMN content.item.maximum_health_bonus IS 'Rise: MaxHpB';
COMMENT ON COLUMN content.item.maximum_mana_bonus IS 'Rise: MaxMpB';
COMMENT ON COLUMN content.item.fire_resistance IS 'Rise: FireR';
COMMENT ON COLUMN content.item.cold_resistance IS 'Rise: ColdR';
COMMENT ON COLUMN content.item.lightning_resistance IS 'Rise: LightningR';
COMMENT ON COLUMN content.item.magic_resistance IS 'Rise: MagicR';
COMMENT ON COLUMN content.item.poison_resistance IS 'Rise: PoisonR';
COMMENT ON COLUMN content.item.curse_resistance IS 'Rise: CurseR';
COMMENT ON COLUMN content.item.item_class IS 'Rise: ItemClass; enum: EItemClassQuality';
COMMENT ON COLUMN content.item.set_number IS 'Rise: ItemSetID';
COMMENT ON COLUMN content.item.given_item_flag IS 'Rise: GiveItem; enum: ItemFlag';
COMMENT ON COLUMN content.item.gear_score_warrior IS 'Rise: GearScoreWarrior';
COMMENT ON COLUMN content.item.gear_score_rogue IS 'Rise: GearScoreRogue';
COMMENT ON COLUMN content.item.gear_score_mage IS 'Rise: GearScoreMage';
COMMENT ON COLUMN content.item.gear_score_priest IS 'Rise: GearScorePriest';
COMMENT ON COLUMN content.item.set_extra_number IS 'Rise: ItemSetExtraID';

CREATE TABLE content.item_set (
    item_set_id integer NOT NULL,
    set_real_id integer NOT NULL,
    set_name text NOT NULL,
    health_bonus integer NOT NULL,
    mana_bonus integer NOT NULL,
    strength_bonus integer NOT NULL,
    stamina_bonus integer NOT NULL,
    dexterity_bonus integer NOT NULL,
    intelligence_bonus integer NOT NULL,
    charisma_bonus integer NOT NULL,
    flame_resistance integer NOT NULL,
    glacier_resistance integer NOT NULL,
    lightning_resistance integer NOT NULL,
    poison_resistance integer NOT NULL,
    magic_resistance integer NOT NULL,
    curse_resistance integer NOT NULL,
    experience_bonus_percent integer NOT NULL,
    coin_bonus_percent integer NOT NULL,
    attack_bonus_percent integer NOT NULL,
    attack_bonus_class_type integer NOT NULL,
    attack_bonus_class_percent integer NOT NULL,
    defense_bonus integer NOT NULL,
    defense_bonus_class_type integer NOT NULL,
    defense_bonus_class_percent integer NOT NULL,
    maximum_weight_bonus integer NOT NULL,
    national_point_bonus integer NOT NULL,
    attack_bonus_family_1 integer NOT NULL,
    attack_bonus_against_family_1 integer NOT NULL,
    attack_bonus_family_2 integer NOT NULL,
    attack_bonus_against_family_2 integer NOT NULL,
    attack_bonus_family_3 integer NOT NULL,
    attack_bonus_against_family_3 integer NOT NULL,
    attack_bonus_family_4 integer NOT NULL,
    attack_bonus_against_family_4 integer NOT NULL,
    defense_bonus_family_1 integer NOT NULL,
    defense_bonus_against_family_1 integer NOT NULL,
    defense_bonus_family_2 integer NOT NULL,
    defense_bonus_against_family_2 integer NOT NULL,
    defense_bonus_family_3 integer NOT NULL,
    defense_bonus_against_family_3 integer NOT NULL,
    defense_bonus_family_4 integer NOT NULL,
    defense_bonus_against_family_4 integer NOT NULL,
    all_family_attack_bonus integer NOT NULL,
    all_family_defense_bonus integer NOT NULL,
    boss_attack_bonus integer NOT NULL,
    boss_defense_bonus integer NOT NULL,
    warrior_attack_bonus integer NOT NULL,
    warrior_defense_bonus integer NOT NULL,
    rogue_attack_bonus integer NOT NULL,
    rogue_defense_bonus integer NOT NULL,
    mage_attack_bonus integer NOT NULL,
    mage_defense_bonus integer NOT NULL,
    priest_attack_bonus integer NOT NULL,
    priest_defense_bonus integer NOT NULL,
    health_drain_bonus integer NOT NULL,
    mana_drain_bonus integer NOT NULL,
    mana_damage_bonus integer NOT NULL,
    increase_drop_rate integer NOT NULL,
    increase_speed_debuff_rate integer NOT NULL,
    decrease_speed_debuff_rate integer NOT NULL,
    increase_health_regeneration_value integer NOT NULL,
    increase_health_potion_recovery_success_rate integer NOT NULL,
    increase_health_potion_recovery integer NOT NULL,
    increase_mana_regeneration_value integer NOT NULL,
    increase_mana_potion_recovery_success_rate integer NOT NULL,
    increase_mana_potion_recovery integer NOT NULL,
    increase_damage_success_rate integer NOT NULL,
    increase_damage_rate integer NOT NULL,
    increase_mount_speed integer NOT NULL,
    increase_health_regeneration_success_rate integer NOT NULL,
    increase_health_regeneration_rate integer NOT NULL,
    increase_mana_regeneration_success_rate integer NOT NULL,
    increase_mana_regeneration_rate integer NOT NULL,
    increase_upgrade_rate integer NOT NULL,
    increase_rewindable_upgrade_rate integer NOT NULL,
    increase_dungeon_monster_damage_rate integer NOT NULL,
    increase_party_member_experience_rate integer NOT NULL,
    trigger_extras_id integer NOT NULL,
    use_skill_at_health_10 integer NOT NULL,
    use_skill_at_health_20 integer NOT NULL,
    receive_damage_skill_monster integer NOT NULL,
    receive_damage_success_rate_monster integer NOT NULL,
    receive_damage_skill_player integer NOT NULL,
    receive_damage_success_rate_player integer NOT NULL,
    cause_damage_skill_monster integer NOT NULL,
    cause_damage_success_rate_monster integer NOT NULL,
    cause_damage_skill_player integer NOT NULL,
    cause_damage_success_rate_player integer NOT NULL,
    use_automatic_anti_defense_skill integer NOT NULL,
    reduce_debuff_duration_percent integer NOT NULL,
    health_leech_success_rate integer NOT NULL,
    mana_leech_success_rate integer NOT NULL,
    mana_burn_success_rate integer NOT NULL,
    gathering_bonus_group integer NOT NULL,
    gathering_bonus_rate integer NOT NULL,
    gathering_double_drop_rate integer NOT NULL,
    gathering_double_experience_rate integer NOT NULL,
    crafting_double_experience_rate integer NOT NULL,
    CONSTRAINT item_set_pkey PRIMARY KEY (item_set_id)
);

COMMENT ON TABLE content.item_set IS 'Rise: SET_ITEM';
COMMENT ON COLUMN content.item_set.item_set_id IS 'Rise: SetIndex';
COMMENT ON COLUMN content.item_set.set_real_id IS 'Rise: SetRealID';
COMMENT ON COLUMN content.item_set.set_name IS 'Rise: SetName';
COMMENT ON COLUMN content.item_set.health_bonus IS 'Rise: HPBonus';
COMMENT ON COLUMN content.item_set.mana_bonus IS 'Rise: MPBonus';
COMMENT ON COLUMN content.item_set.strength_bonus IS 'Rise: StrengthBonus';
COMMENT ON COLUMN content.item_set.stamina_bonus IS 'Rise: StaminaBonus';
COMMENT ON COLUMN content.item_set.dexterity_bonus IS 'Rise: DexterityBonus';
COMMENT ON COLUMN content.item_set.intelligence_bonus IS 'Rise: IntelBonus';
COMMENT ON COLUMN content.item_set.charisma_bonus IS 'Rise: CharismaBonus';
COMMENT ON COLUMN content.item_set.flame_resistance IS 'Rise: FlameResistance';
COMMENT ON COLUMN content.item_set.glacier_resistance IS 'Rise: GlacierResistance';
COMMENT ON COLUMN content.item_set.lightning_resistance IS 'Rise: LightningResistance';
COMMENT ON COLUMN content.item_set.poison_resistance IS 'Rise: PoisonResistance';
COMMENT ON COLUMN content.item_set.magic_resistance IS 'Rise: MagicResistance';
COMMENT ON COLUMN content.item_set.curse_resistance IS 'Rise: CurseResistance';
COMMENT ON COLUMN content.item_set.experience_bonus_percent IS 'Rise: XPBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set.coin_bonus_percent IS 'Rise: CoinBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set.attack_bonus_percent IS 'Rise: APBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set.attack_bonus_class_type IS 'Rise: APBonusClassType';
COMMENT ON COLUMN content.item_set.attack_bonus_class_percent IS 'Rise: APBonusClassPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set.defense_bonus IS 'Rise: ACBonus';
COMMENT ON COLUMN content.item_set.defense_bonus_class_type IS 'Rise: ACBonusClassType';
COMMENT ON COLUMN content.item_set.defense_bonus_class_percent IS 'Rise: ACBonusClassPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set.maximum_weight_bonus IS 'Rise: MaxWeightBonus';
COMMENT ON COLUMN content.item_set.national_point_bonus IS 'Rise: NPBonus';
COMMENT ON COLUMN content.item_set.attack_bonus_family_1 IS 'Rise: FamilyAp1';
COMMENT ON COLUMN content.item_set.attack_bonus_against_family_1 IS 'Rise: FamilyApBonus1; unit: unresolved';
COMMENT ON COLUMN content.item_set.attack_bonus_family_2 IS 'Rise: FamilyAp2';
COMMENT ON COLUMN content.item_set.attack_bonus_against_family_2 IS 'Rise: FamilyApBonus2; unit: unresolved';
COMMENT ON COLUMN content.item_set.attack_bonus_family_3 IS 'Rise: FamilyAp3';
COMMENT ON COLUMN content.item_set.attack_bonus_against_family_3 IS 'Rise: FamilyApBonus3; unit: unresolved';
COMMENT ON COLUMN content.item_set.attack_bonus_family_4 IS 'Rise: FamilyAp4';
COMMENT ON COLUMN content.item_set.attack_bonus_against_family_4 IS 'Rise: FamilyApBonus4; unit: unresolved';
COMMENT ON COLUMN content.item_set.defense_bonus_family_1 IS 'Rise: FamilyAc1';
COMMENT ON COLUMN content.item_set.defense_bonus_against_family_1 IS 'Rise: FamilyAcBonus1; unit: unresolved';
COMMENT ON COLUMN content.item_set.defense_bonus_family_2 IS 'Rise: FamilyAc2';
COMMENT ON COLUMN content.item_set.defense_bonus_against_family_2 IS 'Rise: FamilyAcBonus2; unit: unresolved';
COMMENT ON COLUMN content.item_set.defense_bonus_family_3 IS 'Rise: FamilyAc3';
COMMENT ON COLUMN content.item_set.defense_bonus_against_family_3 IS 'Rise: FamilyAcBonus3; unit: unresolved';
COMMENT ON COLUMN content.item_set.defense_bonus_family_4 IS 'Rise: FamilyAc4';
COMMENT ON COLUMN content.item_set.defense_bonus_against_family_4 IS 'Rise: FamilyAcBonus4; unit: unresolved';
COMMENT ON COLUMN content.item_set.all_family_attack_bonus IS 'Rise: FamilyAllApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.all_family_defense_bonus IS 'Rise: FamilyAllACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.boss_attack_bonus IS 'Rise: FamilyBossApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.boss_defense_bonus IS 'Rise: FamilyBossACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.warrior_attack_bonus IS 'Rise: WarriorApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.warrior_defense_bonus IS 'Rise: WarriorACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.rogue_attack_bonus IS 'Rise: RougueApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.rogue_defense_bonus IS 'Rise: RougueACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.mage_attack_bonus IS 'Rise: MageApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.mage_defense_bonus IS 'Rise: MageACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.priest_attack_bonus IS 'Rise: PrestApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.priest_defense_bonus IS 'Rise: PrestACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.health_drain_bonus IS 'Rise: HPDrainBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.mana_drain_bonus IS 'Rise: MPDrainBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.mana_damage_bonus IS 'Rise: MPDamageBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_drop_rate IS 'Rise: IncDropRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_speed_debuff_rate IS 'Rise: IncSpeedDebuffRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.decrease_speed_debuff_rate IS 'Rise: DecSpeedDebuffRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_health_regeneration_value IS 'Rise: IncHPRegenValue';
COMMENT ON COLUMN content.item_set.increase_health_potion_recovery_success_rate IS 'Rise: IncHPPotionRecoverySuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_health_potion_recovery IS 'Rise: IncHPPotionRecovery; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_mana_regeneration_value IS 'Rise: IncMPRegenValue';
COMMENT ON COLUMN content.item_set.increase_mana_potion_recovery_success_rate IS 'Rise: IncMPPotionRecoverySuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_mana_potion_recovery IS 'Rise: IncMPPotionRecovery; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_damage_success_rate IS 'Rise: IncDamageSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_damage_rate IS 'Rise: IncDamageRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_mount_speed IS 'Rise: IncMountSpeed';
COMMENT ON COLUMN content.item_set.increase_health_regeneration_success_rate IS 'Rise: IncHPRegenSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_health_regeneration_rate IS 'Rise: IncHPRegenRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_mana_regeneration_success_rate IS 'Rise: IncMPRegenSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_mana_regeneration_rate IS 'Rise: IncMPRegenRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_upgrade_rate IS 'Rise: IncUpgradeRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_rewindable_upgrade_rate IS 'Rise: IncRewindableUpgradeRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_dungeon_monster_damage_rate IS 'Rise: IncDungeonMonsterDamageRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.increase_party_member_experience_rate IS 'Rise: IncreaseXPPartyMemberRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.trigger_extras_id IS 'Rise: TriggerExtrasID';
COMMENT ON COLUMN content.item_set.use_skill_at_health_10 IS 'Rise: UseSkillHP10';
COMMENT ON COLUMN content.item_set.use_skill_at_health_20 IS 'Rise: UseSkillHP20';
COMMENT ON COLUMN content.item_set.receive_damage_skill_monster IS 'Rise: ReceiveDamageSkillMonster';
COMMENT ON COLUMN content.item_set.receive_damage_success_rate_monster IS 'Rise: ReceiveDamageSuccessRateMonster; unit: unresolved';
COMMENT ON COLUMN content.item_set.receive_damage_skill_player IS 'Rise: ReceiveDamageSkillPlayer';
COMMENT ON COLUMN content.item_set.receive_damage_success_rate_player IS 'Rise: ReceiveDamageSuccessRatePlayer; unit: unresolved';
COMMENT ON COLUMN content.item_set.cause_damage_skill_monster IS 'Rise: CauseDamageSkillMonster';
COMMENT ON COLUMN content.item_set.cause_damage_success_rate_monster IS 'Rise: CauseDamageSuccessRateMonster; unit: unresolved';
COMMENT ON COLUMN content.item_set.cause_damage_skill_player IS 'Rise: CauseDamageSkillPlayer';
COMMENT ON COLUMN content.item_set.cause_damage_success_rate_player IS 'Rise: CauseDamageSuccessRatePlayer; unit: unresolved';
COMMENT ON COLUMN content.item_set.use_automatic_anti_defense_skill IS 'Rise: UseAutomaticAntiDefSkill';
COMMENT ON COLUMN content.item_set.reduce_debuff_duration_percent IS 'Rise: ReduceDebuffDurationPct; unit: percent x 1';
COMMENT ON COLUMN content.item_set.health_leech_success_rate IS 'Rise: HPLeechSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.mana_leech_success_rate IS 'Rise: MPLeechSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.mana_burn_success_rate IS 'Rise: MPBurnSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.gathering_bonus_group IS 'Rise: GatheringBonusGroup';
COMMENT ON COLUMN content.item_set.gathering_bonus_rate IS 'Rise: GatheringBonusRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.gathering_double_drop_rate IS 'Rise: GatheringDoubleDropRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.gathering_double_experience_rate IS 'Rise: GatheringDoubleXPRate; unit: unresolved';
COMMENT ON COLUMN content.item_set.crafting_double_experience_rate IS 'Rise: CraftingDoubleXPRate; unit: unresolved';

CREATE TABLE content.item_set_extra (
    item_set_extra_id integer NOT NULL,
    set_real_id integer NOT NULL,
    set_name text NOT NULL,
    health_bonus integer NOT NULL,
    mana_bonus integer NOT NULL,
    strength_bonus integer NOT NULL,
    stamina_bonus integer NOT NULL,
    dexterity_bonus integer NOT NULL,
    intelligence_bonus integer NOT NULL,
    charisma_bonus integer NOT NULL,
    flame_resistance integer NOT NULL,
    glacier_resistance integer NOT NULL,
    lightning_resistance integer NOT NULL,
    poison_resistance integer NOT NULL,
    magic_resistance integer NOT NULL,
    curse_resistance integer NOT NULL,
    experience_bonus_percent integer NOT NULL,
    coin_bonus_percent integer NOT NULL,
    attack_bonus_percent integer NOT NULL,
    attack_bonus_class_type integer NOT NULL,
    attack_bonus_class_percent integer NOT NULL,
    defense_bonus integer NOT NULL,
    defense_bonus_class_type integer NOT NULL,
    defense_bonus_class_percent integer NOT NULL,
    maximum_weight_bonus integer NOT NULL,
    national_point_bonus integer NOT NULL,
    attack_bonus_family_1 integer NOT NULL,
    attack_bonus_against_family_1 integer NOT NULL,
    attack_bonus_family_2 integer NOT NULL,
    attack_bonus_against_family_2 integer NOT NULL,
    attack_bonus_family_3 integer NOT NULL,
    attack_bonus_against_family_3 integer NOT NULL,
    attack_bonus_family_4 integer NOT NULL,
    attack_bonus_against_family_4 integer NOT NULL,
    defense_bonus_family_1 integer NOT NULL,
    defense_bonus_against_family_1 integer NOT NULL,
    defense_bonus_family_2 integer NOT NULL,
    defense_bonus_against_family_2 integer NOT NULL,
    defense_bonus_family_3 integer NOT NULL,
    defense_bonus_against_family_3 integer NOT NULL,
    defense_bonus_family_4 integer NOT NULL,
    defense_bonus_against_family_4 integer NOT NULL,
    all_family_attack_bonus integer NOT NULL,
    all_family_defense_bonus integer NOT NULL,
    boss_attack_bonus integer NOT NULL,
    boss_defense_bonus integer NOT NULL,
    warrior_attack_bonus integer NOT NULL,
    warrior_defense_bonus integer NOT NULL,
    rogue_attack_bonus integer NOT NULL,
    rogue_defense_bonus integer NOT NULL,
    mage_attack_bonus integer NOT NULL,
    mage_defense_bonus integer NOT NULL,
    priest_attack_bonus integer NOT NULL,
    priest_defense_bonus integer NOT NULL,
    health_drain_bonus integer NOT NULL,
    mana_drain_bonus integer NOT NULL,
    mana_damage_bonus integer NOT NULL,
    increase_drop_rate integer NOT NULL,
    increase_speed_debuff_rate integer NOT NULL,
    decrease_speed_debuff_rate integer NOT NULL,
    increase_health_regeneration_value integer NOT NULL,
    increase_health_potion_recovery_success_rate integer NOT NULL,
    increase_health_potion_recovery integer NOT NULL,
    increase_mana_regeneration_value integer NOT NULL,
    increase_mana_potion_recovery_success_rate integer NOT NULL,
    increase_mana_potion_recovery integer NOT NULL,
    increase_damage_success_rate integer NOT NULL,
    increase_damage_rate integer NOT NULL,
    increase_mount_speed integer NOT NULL,
    increase_health_regeneration_success_rate integer NOT NULL,
    increase_health_regeneration_rate integer NOT NULL,
    increase_mana_regeneration_success_rate integer NOT NULL,
    increase_mana_regeneration_rate integer NOT NULL,
    increase_upgrade_rate integer NOT NULL,
    increase_rewindable_upgrade_rate integer NOT NULL,
    increase_dungeon_monster_damage_rate integer NOT NULL,
    increase_party_member_experience_rate integer NOT NULL,
    trigger_extras_id integer NOT NULL,
    use_skill_at_health_10 integer NOT NULL,
    use_skill_at_health_20 integer NOT NULL,
    receive_damage_skill_monster integer NOT NULL,
    receive_damage_success_rate_monster integer NOT NULL,
    receive_damage_skill_player integer NOT NULL,
    receive_damage_success_rate_player integer NOT NULL,
    cause_damage_skill_monster integer NOT NULL,
    cause_damage_success_rate_monster integer NOT NULL,
    cause_damage_skill_player integer NOT NULL,
    cause_damage_success_rate_player integer NOT NULL,
    use_automatic_anti_defense_skill integer NOT NULL,
    reduce_debuff_duration_percent integer NOT NULL,
    health_leech_success_rate integer NOT NULL,
    mana_leech_success_rate integer NOT NULL,
    mana_burn_success_rate integer NOT NULL,
    gathering_bonus_group integer NOT NULL,
    gathering_bonus_rate integer NOT NULL,
    gathering_double_drop_rate integer NOT NULL,
    gathering_double_experience_rate integer NOT NULL,
    crafting_double_experience_rate integer NOT NULL,
    CONSTRAINT item_set_extra_pkey PRIMARY KEY (item_set_extra_id)
);

COMMENT ON TABLE content.item_set_extra IS 'Rise: SET_ITEMEXTRA';
COMMENT ON COLUMN content.item_set_extra.item_set_extra_id IS 'Rise: SetIndex';
COMMENT ON COLUMN content.item_set_extra.set_real_id IS 'Rise: SetRealID';
COMMENT ON COLUMN content.item_set_extra.set_name IS 'Rise: SetName';
COMMENT ON COLUMN content.item_set_extra.health_bonus IS 'Rise: HPBonus';
COMMENT ON COLUMN content.item_set_extra.mana_bonus IS 'Rise: MPBonus';
COMMENT ON COLUMN content.item_set_extra.strength_bonus IS 'Rise: StrengthBonus';
COMMENT ON COLUMN content.item_set_extra.stamina_bonus IS 'Rise: StaminaBonus';
COMMENT ON COLUMN content.item_set_extra.dexterity_bonus IS 'Rise: DexterityBonus';
COMMENT ON COLUMN content.item_set_extra.intelligence_bonus IS 'Rise: IntelBonus';
COMMENT ON COLUMN content.item_set_extra.charisma_bonus IS 'Rise: CharismaBonus';
COMMENT ON COLUMN content.item_set_extra.flame_resistance IS 'Rise: FlameResistance';
COMMENT ON COLUMN content.item_set_extra.glacier_resistance IS 'Rise: GlacierResistance';
COMMENT ON COLUMN content.item_set_extra.lightning_resistance IS 'Rise: LightningResistance';
COMMENT ON COLUMN content.item_set_extra.poison_resistance IS 'Rise: PoisonResistance';
COMMENT ON COLUMN content.item_set_extra.magic_resistance IS 'Rise: MagicResistance';
COMMENT ON COLUMN content.item_set_extra.curse_resistance IS 'Rise: CurseResistance';
COMMENT ON COLUMN content.item_set_extra.experience_bonus_percent IS 'Rise: XPBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.coin_bonus_percent IS 'Rise: CoinBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_percent IS 'Rise: APBonusPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_class_type IS 'Rise: APBonusClassType';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_class_percent IS 'Rise: APBonusClassPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.defense_bonus IS 'Rise: ACBonus';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_class_type IS 'Rise: ACBonusClassType';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_class_percent IS 'Rise: ACBonusClassPercent; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.maximum_weight_bonus IS 'Rise: MaxWeightBonus';
COMMENT ON COLUMN content.item_set_extra.national_point_bonus IS 'Rise: NPBonus';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_family_1 IS 'Rise: FamilyAp1';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_against_family_1 IS 'Rise: FamilyApBonus1; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_family_2 IS 'Rise: FamilyAp2';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_against_family_2 IS 'Rise: FamilyApBonus2; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_family_3 IS 'Rise: FamilyAp3';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_against_family_3 IS 'Rise: FamilyApBonus3; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_family_4 IS 'Rise: FamilyAp4';
COMMENT ON COLUMN content.item_set_extra.attack_bonus_against_family_4 IS 'Rise: FamilyApBonus4; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_family_1 IS 'Rise: FamilyAc1';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_against_family_1 IS 'Rise: FamilyAcBonus1; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_family_2 IS 'Rise: FamilyAc2';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_against_family_2 IS 'Rise: FamilyAcBonus2; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_family_3 IS 'Rise: FamilyAc3';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_against_family_3 IS 'Rise: FamilyAcBonus3; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_family_4 IS 'Rise: FamilyAc4';
COMMENT ON COLUMN content.item_set_extra.defense_bonus_against_family_4 IS 'Rise: FamilyAcBonus4; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.all_family_attack_bonus IS 'Rise: FamilyAllApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.all_family_defense_bonus IS 'Rise: FamilyAllACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.boss_attack_bonus IS 'Rise: FamilyBossApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.boss_defense_bonus IS 'Rise: FamilyBossACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.warrior_attack_bonus IS 'Rise: WarriorApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.warrior_defense_bonus IS 'Rise: WarriorACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.rogue_attack_bonus IS 'Rise: RougueApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.rogue_defense_bonus IS 'Rise: RougueACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mage_attack_bonus IS 'Rise: MageApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mage_defense_bonus IS 'Rise: MageACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.priest_attack_bonus IS 'Rise: PrestApBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.priest_defense_bonus IS 'Rise: PrestACBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.health_drain_bonus IS 'Rise: HPDrainBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mana_drain_bonus IS 'Rise: MPDrainBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mana_damage_bonus IS 'Rise: MPDamageBonus; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_drop_rate IS 'Rise: IncDropRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_speed_debuff_rate IS 'Rise: IncSpeedDebuffRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.decrease_speed_debuff_rate IS 'Rise: DecSpeedDebuffRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_health_regeneration_value IS 'Rise: IncHPRegenValue';
COMMENT ON COLUMN content.item_set_extra.increase_health_potion_recovery_success_rate IS 'Rise: IncHPPotionRecoverySuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_health_potion_recovery IS 'Rise: IncHPPotionRecovery; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_mana_regeneration_value IS 'Rise: IncMPRegenValue';
COMMENT ON COLUMN content.item_set_extra.increase_mana_potion_recovery_success_rate IS 'Rise: IncMPPotionRecoverySuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_mana_potion_recovery IS 'Rise: IncMPPotionRecovery; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_damage_success_rate IS 'Rise: IncDamageSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_damage_rate IS 'Rise: IncDamageRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_mount_speed IS 'Rise: IncMountSpeed';
COMMENT ON COLUMN content.item_set_extra.increase_health_regeneration_success_rate IS 'Rise: IncHPRegenSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_health_regeneration_rate IS 'Rise: IncHPRegenRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_mana_regeneration_success_rate IS 'Rise: IncMPRegenSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_mana_regeneration_rate IS 'Rise: IncMPRegenRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_upgrade_rate IS 'Rise: IncUpgradeRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_rewindable_upgrade_rate IS 'Rise: IncRewindableUpgradeRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_dungeon_monster_damage_rate IS 'Rise: IncDungeonMonsterDamageRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.increase_party_member_experience_rate IS 'Rise: IncreaseXPPartyMemberRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.trigger_extras_id IS 'Rise: TriggerExtrasID';
COMMENT ON COLUMN content.item_set_extra.use_skill_at_health_10 IS 'Rise: UseSkillHP10';
COMMENT ON COLUMN content.item_set_extra.use_skill_at_health_20 IS 'Rise: UseSkillHP20';
COMMENT ON COLUMN content.item_set_extra.receive_damage_skill_monster IS 'Rise: ReceiveDamageSkillMonster';
COMMENT ON COLUMN content.item_set_extra.receive_damage_success_rate_monster IS 'Rise: ReceiveDamageSuccessRateMonster; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.receive_damage_skill_player IS 'Rise: ReceiveDamageSkillPlayer';
COMMENT ON COLUMN content.item_set_extra.receive_damage_success_rate_player IS 'Rise: ReceiveDamageSuccessRatePlayer; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.cause_damage_skill_monster IS 'Rise: CauseDamageSkillMonster';
COMMENT ON COLUMN content.item_set_extra.cause_damage_success_rate_monster IS 'Rise: CauseDamageSuccessRateMonster; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.cause_damage_skill_player IS 'Rise: CauseDamageSkillPlayer';
COMMENT ON COLUMN content.item_set_extra.cause_damage_success_rate_player IS 'Rise: CauseDamageSuccessRatePlayer; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.use_automatic_anti_defense_skill IS 'Rise: UseAutomaticAntiDefSkill';
COMMENT ON COLUMN content.item_set_extra.reduce_debuff_duration_percent IS 'Rise: ReduceDebuffDurationPct; unit: percent x 1';
COMMENT ON COLUMN content.item_set_extra.health_leech_success_rate IS 'Rise: HPLeechSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mana_leech_success_rate IS 'Rise: MPLeechSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.mana_burn_success_rate IS 'Rise: MPBurnSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.gathering_bonus_group IS 'Rise: GatheringBonusGroup';
COMMENT ON COLUMN content.item_set_extra.gathering_bonus_rate IS 'Rise: GatheringBonusRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.gathering_double_drop_rate IS 'Rise: GatheringDoubleDropRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.gathering_double_experience_rate IS 'Rise: GatheringDoubleXPRate; unit: unresolved';
COMMENT ON COLUMN content.item_set_extra.crafting_double_experience_rate IS 'Rise: CraftingDoubleXPRate; unit: unresolved';

CREATE TABLE content.item_change (
    item_change_id integer NOT NULL,
    description text NOT NULL,
    required_item_id1 integer NOT NULL,
    required_item_id2 integer NOT NULL,
    required_item_id3 integer NOT NULL,
    required_item_id4 integer NOT NULL,
    required_item_id5 integer NOT NULL,
    required_item_id6 integer NOT NULL,
    required_item_id7 integer NOT NULL,
    required_item_id8 integer NOT NULL,
    required_item_id9 integer NOT NULL,
    required_item_id10 integer NOT NULL,
    required_item_count1 integer NOT NULL,
    required_item_count2 integer NOT NULL,
    required_item_count3 integer NOT NULL,
    required_item_count4 integer NOT NULL,
    required_item_count5 integer NOT NULL,
    required_item_count6 integer NOT NULL,
    required_item_count7 integer NOT NULL,
    required_item_count8 integer NOT NULL,
    required_item_count9 integer NOT NULL,
    required_item_count10 integer NOT NULL,
    zone_id integer NOT NULL,
    nation integer NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    given_item_id1 integer NOT NULL,
    given_item_id2 integer NOT NULL,
    given_item_id3 integer NOT NULL,
    given_item_id4 integer NOT NULL,
    given_item_id5 integer NOT NULL,
    given_item_id6 integer NOT NULL,
    given_item_id7 integer NOT NULL,
    given_item_id8 integer NOT NULL,
    given_item_id9 integer NOT NULL,
    given_item_id10 integer NOT NULL,
    given_item_count1 integer NOT NULL,
    given_item_count2 integer NOT NULL,
    given_item_count3 integer NOT NULL,
    given_item_count4 integer NOT NULL,
    given_item_count5 integer NOT NULL,
    given_item_count6 integer NOT NULL,
    given_item_count7 integer NOT NULL,
    given_item_count8 integer NOT NULL,
    given_item_count9 integer NOT NULL,
    given_item_count10 integer NOT NULL,
    rate integer NOT NULL,
    bonus_rate integer NOT NULL,
    status integer NOT NULL,
    recover_item_id integer NOT NULL,
    recover_item_count integer NOT NULL,
    CONSTRAINT item_change_pkey PRIMARY KEY (item_change_id)
);

COMMENT ON TABLE content.item_change IS 'Rise: CHANGE_ITEM';
COMMENT ON COLUMN content.item_change.item_change_id IS 'Rise: ID';
COMMENT ON COLUMN content.item_change.description IS 'Rise: Description';
COMMENT ON COLUMN content.item_change.required_item_id1 IS 'Rise: RequiredID1';
COMMENT ON COLUMN content.item_change.required_item_id2 IS 'Rise: RequiredID2';
COMMENT ON COLUMN content.item_change.required_item_id3 IS 'Rise: RequiredID3';
COMMENT ON COLUMN content.item_change.required_item_id4 IS 'Rise: RequiredID4';
COMMENT ON COLUMN content.item_change.required_item_id5 IS 'Rise: RequiredID5';
COMMENT ON COLUMN content.item_change.required_item_id6 IS 'Rise: RequiredID6';
COMMENT ON COLUMN content.item_change.required_item_id7 IS 'Rise: RequiredID7';
COMMENT ON COLUMN content.item_change.required_item_id8 IS 'Rise: RequiredID8';
COMMENT ON COLUMN content.item_change.required_item_id9 IS 'Rise: RequiredID9';
COMMENT ON COLUMN content.item_change.required_item_id10 IS 'Rise: RequiredID10';
COMMENT ON COLUMN content.item_change.required_item_count1 IS 'Rise: RequiredCount1';
COMMENT ON COLUMN content.item_change.required_item_count2 IS 'Rise: RequiredCount2';
COMMENT ON COLUMN content.item_change.required_item_count3 IS 'Rise: RequiredCount3';
COMMENT ON COLUMN content.item_change.required_item_count4 IS 'Rise: RequiredCount4';
COMMENT ON COLUMN content.item_change.required_item_count5 IS 'Rise: RequiredCount5';
COMMENT ON COLUMN content.item_change.required_item_count6 IS 'Rise: RequiredCount6';
COMMENT ON COLUMN content.item_change.required_item_count7 IS 'Rise: RequiredCount7';
COMMENT ON COLUMN content.item_change.required_item_count8 IS 'Rise: RequiredCount8';
COMMENT ON COLUMN content.item_change.required_item_count9 IS 'Rise: RequiredCount9';
COMMENT ON COLUMN content.item_change.required_item_count10 IS 'Rise: RequiredCount10';
COMMENT ON COLUMN content.item_change.zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.item_change.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.item_change.minimum_level IS 'Rise: LevelMin';
COMMENT ON COLUMN content.item_change.maximum_level IS 'Rise: LevelMax';
COMMENT ON COLUMN content.item_change.given_item_id1 IS 'Rise: GiveItem1';
COMMENT ON COLUMN content.item_change.given_item_id2 IS 'Rise: GiveItem2';
COMMENT ON COLUMN content.item_change.given_item_id3 IS 'Rise: GiveItem3';
COMMENT ON COLUMN content.item_change.given_item_id4 IS 'Rise: GiveItem4';
COMMENT ON COLUMN content.item_change.given_item_id5 IS 'Rise: GiveItem5';
COMMENT ON COLUMN content.item_change.given_item_id6 IS 'Rise: GiveItem6';
COMMENT ON COLUMN content.item_change.given_item_id7 IS 'Rise: GiveItem7';
COMMENT ON COLUMN content.item_change.given_item_id8 IS 'Rise: GiveItem8';
COMMENT ON COLUMN content.item_change.given_item_id9 IS 'Rise: GiveItem9';
COMMENT ON COLUMN content.item_change.given_item_id10 IS 'Rise: GiveItem10';
COMMENT ON COLUMN content.item_change.given_item_count1 IS 'Rise: GiveItemCount1';
COMMENT ON COLUMN content.item_change.given_item_count2 IS 'Rise: GiveItemCount2';
COMMENT ON COLUMN content.item_change.given_item_count3 IS 'Rise: GiveItemCount3';
COMMENT ON COLUMN content.item_change.given_item_count4 IS 'Rise: GiveItemCount4';
COMMENT ON COLUMN content.item_change.given_item_count5 IS 'Rise: GiveItemCount5';
COMMENT ON COLUMN content.item_change.given_item_count6 IS 'Rise: GiveItemCount6';
COMMENT ON COLUMN content.item_change.given_item_count7 IS 'Rise: GiveItemCount7';
COMMENT ON COLUMN content.item_change.given_item_count8 IS 'Rise: GiveItemCount8';
COMMENT ON COLUMN content.item_change.given_item_count9 IS 'Rise: GiveItemCount9';
COMMENT ON COLUMN content.item_change.given_item_count10 IS 'Rise: GiveItemCount10';
COMMENT ON COLUMN content.item_change.rate IS 'Rise: Rate; unit: unresolved';
COMMENT ON COLUMN content.item_change.bonus_rate IS 'Rise: BonusRate; unit: unresolved';
COMMENT ON COLUMN content.item_change.status IS 'Rise: Status';
COMMENT ON COLUMN content.item_change.recover_item_id IS 'Rise: RecoverItemNum';
COMMENT ON COLUMN content.item_change.recover_item_count IS 'Rise: RecoverItemCount';

CREATE TABLE content.item_rune_gear_score (
    item_rune_gear_score_id integer NOT NULL,
    description text NOT NULL,
    rune_type integer NOT NULL,
    item_class integer NOT NULL,
    warrior_gear_score_multiplier real NOT NULL,
    rogue_gear_score_multiplier real NOT NULL,
    mage_gear_score_multiplier real NOT NULL,
    priest_gear_score_multiplier real NOT NULL,
    CONSTRAINT item_rune_gear_score_pkey PRIMARY KEY (item_rune_gear_score_id),
    CONSTRAINT item_rune_gear_score_rune_type_item_class_key UNIQUE (rune_type, item_class)
);

COMMENT ON TABLE content.item_rune_gear_score IS 'Rise: ITEM_RUNEGEARSCORE';
COMMENT ON COLUMN content.item_rune_gear_score.item_rune_gear_score_id IS 'Rise: Id';
COMMENT ON COLUMN content.item_rune_gear_score.description IS 'Rise: Description';
COMMENT ON COLUMN content.item_rune_gear_score.rune_type IS 'Rise: RuneType; enum: ERuinType';
COMMENT ON COLUMN content.item_rune_gear_score.item_class IS 'Rise: ItemClass; enum: EItemClassQuality';
COMMENT ON COLUMN content.item_rune_gear_score.warrior_gear_score_multiplier IS 'Rise: WarriorGearScoreMultiplier';
COMMENT ON COLUMN content.item_rune_gear_score.rogue_gear_score_multiplier IS 'Rise: RogueGearScoreMultiplier';
COMMENT ON COLUMN content.item_rune_gear_score.mage_gear_score_multiplier IS 'Rise: MageGearScoreMultiplier';
COMMENT ON COLUMN content.item_rune_gear_score.priest_gear_score_multiplier IS 'Rise: PriestGearScoreMultiplier';
