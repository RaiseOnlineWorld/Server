-- Baseline of the `content` schema (decision K100): the squash of the archived migrations
-- migrations/archive/content/*.sql, concatenated unchanged in version order. A database that already
-- applied the whole archived chain gets this baseline marked as applied instead (ro-db migrate.rs);
-- new databases are built from it. Later schema changes are new migrations next to this file.

-- ==== archived 0001_init.sql ====

-- Import bookkeeping (spec 11.1.1, 18.4): written by the import tool, one row per imported table.
CREATE TABLE content.import_meta (
    table_name    text PRIMARY KEY,
    client_build  text NOT NULL,
    row_count     bigint NOT NULL,
    source_sha256 text NOT NULL,
    imported_at   timestamptz NOT NULL
);

-- Identity of the imported client build; exactly one row.
CREATE TABLE content.build_info (
    id           smallint PRIMARY KEY CHECK (id = 1),
    client_build text NOT NULL
);

-- ==== archived 0002_items.sql ====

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

-- ==== archived 0003_magic.sql ====

-- Group 14c: skills and magic (approved 2026-12-07, K53, K52, K69; docs/data/tables/_approvals.md).
-- Twelve imported tables keep exactly the Rise columns (docs/data/mapping/magic*.toml); five companion
-- tables hold operator settings and are never written by the import (K52, R-DATA-4).
-- No foreign keys: the official data violates the references between these tables, and references to
-- content.item (14b), content.skill_tree_page and content.skill_actor (14g) are checked by the import
-- report instead (magic.md 3 and 4.3).

CREATE TABLE content.magic (
    magic_id integer NOT NULL,
    icon_id integer NOT NULL,
    english_name text NOT NULL,
    korean_name text NOT NULL,
    description text NOT NULL,
    before_action integer NOT NULL,
    target_action integer NOT NULL,
    self_effect integer NOT NULL,
    flying_effect integer NOT NULL,
    target_effect integer NOT NULL,
    target_type integer NOT NULL,
    required_skill_points integer NOT NULL,
    skill_page_id integer NOT NULL,
    mana_cost integer NOT NULL,
    health_cost integer NOT NULL,
    item_group integer NOT NULL,
    required_item_id integer NOT NULL,
    cast_time real NOT NULL,
    cooldown_seconds real NOT NULL,
    success_rate integer NOT NULL,
    first_effect_type integer NOT NULL,
    second_effect_type integer NOT NULL,
    cast_range real NOT NULL,
    special_type integer NOT NULL,
    use_standing integer NOT NULL,
    stamina_cost integer NOT NULL,
    animation_break_success_rate integer NOT NULL,
    CONSTRAINT magic_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic IS 'Rise: MAGIC; one row per magic';
COMMENT ON COLUMN content.magic.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic.icon_id IS 'Rise: MagicIcon';
COMMENT ON COLUMN content.magic.english_name IS 'Rise: EnName';
COMMENT ON COLUMN content.magic.korean_name IS 'Rise: KrName';
COMMENT ON COLUMN content.magic.description IS 'Rise: Description';
COMMENT ON COLUMN content.magic.before_action IS 'Rise: BeforeAction';
COMMENT ON COLUMN content.magic.target_action IS 'Rise: TargetAction';
COMMENT ON COLUMN content.magic.self_effect IS 'Rise: SelfEffect';
COMMENT ON COLUMN content.magic.flying_effect IS 'Rise: FlyingEffect';
COMMENT ON COLUMN content.magic.target_effect IS 'Rise: TargetEffect';
COMMENT ON COLUMN content.magic.target_type IS 'Rise: Moral; enum: SkillMoral';
COMMENT ON COLUMN content.magic.required_skill_points IS 'Rise: SkillLevel';
COMMENT ON COLUMN content.magic.skill_page_id IS 'Rise: Skill';
COMMENT ON COLUMN content.magic.mana_cost IS 'Rise: Msp';
COMMENT ON COLUMN content.magic.health_cost IS 'Rise: HP';
COMMENT ON COLUMN content.magic.item_group IS 'Rise: ItemGroup';
COMMENT ON COLUMN content.magic.required_item_id IS 'Rise: UseItem';
COMMENT ON COLUMN content.magic.cast_time IS 'Rise: CastTime; unit: unresolved';
COMMENT ON COLUMN content.magic.cooldown_seconds IS 'Rise: ReCastTime; unit: seconds';
COMMENT ON COLUMN content.magic.success_rate IS 'Rise: SuccessRate; unit: unresolved';
COMMENT ON COLUMN content.magic.first_effect_type IS 'Rise: Type1';
COMMENT ON COLUMN content.magic.second_effect_type IS 'Rise: Type2';
COMMENT ON COLUMN content.magic.cast_range IS 'Rise: Range; unit: unresolved';
COMMENT ON COLUMN content.magic.special_type IS 'Rise: Etc; enum: EMagicEtcTypes';
COMMENT ON COLUMN content.magic.use_standing IS 'Rise: UseStanding';
COMMENT ON COLUMN content.magic.stamina_cost IS 'Rise: mStamina';
COMMENT ON COLUMN content.magic.animation_break_success_rate IS 'Rise: AnimBreakSuccessRate; unit: unresolved';

CREATE TABLE content.magic_type_1 (
    magic_id integer NOT NULL,
    attack_type smallint NOT NULL,
    hit_rate integer NOT NULL,
    hit integer NOT NULL,
    delay real NOT NULL,
    additional_damage integer NOT NULL,
    combo_count integer NOT NULL,
    combo_damage integer NOT NULL,
    combo_type integer NOT NULL,
    area_range integer NOT NULL,
    hit_against_warriors integer NOT NULL,
    hit_against_rogues integer NOT NULL,
    hit_against_mages integer NOT NULL,
    hit_against_priests integer NOT NULL,
    hit_against_kurians integer NOT NULL,
    hit_against_attacker_priests integer NOT NULL,
    additional_damage_against_warriors integer NOT NULL,
    additional_damage_against_rogues integer NOT NULL,
    additional_damage_against_mages integer NOT NULL,
    additional_damage_against_priests integer NOT NULL,
    additional_damage_against_kurians integer NOT NULL,
    additional_damage_against_attacker_priests integer NOT NULL,
    CONSTRAINT magic_type_1_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_1 IS 'Rise: MAGIC_TYPE1; weapon attack skills';
COMMENT ON COLUMN content.magic_type_1.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_1.attack_type IS 'Rise: Type';
COMMENT ON COLUMN content.magic_type_1.hit_rate IS 'Rise: HitRate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_1.hit IS 'Rise: Hit; unit: unresolved';
COMMENT ON COLUMN content.magic_type_1.delay IS 'Rise: Delay; unit: unresolved';
COMMENT ON COLUMN content.magic_type_1.additional_damage IS 'Rise: AddDamage';
COMMENT ON COLUMN content.magic_type_1.combo_count IS 'Rise: ComboCount';
COMMENT ON COLUMN content.magic_type_1.combo_damage IS 'Rise: ComboDamage; unit: unresolved';
COMMENT ON COLUMN content.magic_type_1.combo_type IS 'Rise: ComboType';
COMMENT ON COLUMN content.magic_type_1.area_range IS 'Rise: Range; unit: unresolved';
COMMENT ON COLUMN content.magic_type_1.hit_against_warriors IS 'Rise: sHitForWarriors';
COMMENT ON COLUMN content.magic_type_1.hit_against_rogues IS 'Rise: sHitForRogues';
COMMENT ON COLUMN content.magic_type_1.hit_against_mages IS 'Rise: sHitForMages';
COMMENT ON COLUMN content.magic_type_1.hit_against_priests IS 'Rise: sHitForPriests';
COMMENT ON COLUMN content.magic_type_1.hit_against_kurians IS 'Rise: sHitForKurians';
COMMENT ON COLUMN content.magic_type_1.hit_against_attacker_priests IS 'Rise: sHitForPriestAttacker';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_warriors IS 'Rise: sAddForWarriors';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_rogues IS 'Rise: sAddForRogues';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_mages IS 'Rise: sAddForMages';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_priests IS 'Rise: sAddForPriests';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_kurians IS 'Rise: sAddForKurians';
COMMENT ON COLUMN content.magic_type_1.additional_damage_against_attacker_priests IS 'Rise: sAddForPriestAttacker';

CREATE TABLE content.magic_type_2 (
    magic_id integer NOT NULL,
    hit_type integer NOT NULL,
    hit_rate integer NOT NULL,
    additional_damage integer NOT NULL,
    additional_range integer NOT NULL,
    required_arrow_count integer NOT NULL,
    additional_damage_against_warriors integer NOT NULL,
    additional_damage_against_rogues integer NOT NULL,
    additional_damage_against_mages integer NOT NULL,
    additional_damage_against_priests integer NOT NULL,
    additional_damage_against_kurians integer NOT NULL,
    CONSTRAINT magic_type_2_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_2 IS 'Rise: MAGIC_TYPE2; arrow and thrown weapon skills';
COMMENT ON COLUMN content.magic_type_2.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_2.hit_type IS 'Rise: HitType';
COMMENT ON COLUMN content.magic_type_2.hit_rate IS 'Rise: HitRate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_2.additional_damage IS 'Rise: AddDamage; unit: unresolved';
COMMENT ON COLUMN content.magic_type_2.additional_range IS 'Rise: AddRange; unit: unresolved';
COMMENT ON COLUMN content.magic_type_2.required_arrow_count IS 'Rise: NeedArrow';
COMMENT ON COLUMN content.magic_type_2.additional_damage_against_warriors IS 'Rise: sAddDamageWarriors';
COMMENT ON COLUMN content.magic_type_2.additional_damage_against_rogues IS 'Rise: sAddDamageRogues';
COMMENT ON COLUMN content.magic_type_2.additional_damage_against_mages IS 'Rise: sAddDamageMages';
COMMENT ON COLUMN content.magic_type_2.additional_damage_against_priests IS 'Rise: sAddDamagePriests';
COMMENT ON COLUMN content.magic_type_2.additional_damage_against_kurians IS 'Rise: sAddDamageKurians';

CREATE TABLE content.magic_type_3 (
    magic_id integer NOT NULL,
    direct_type integer NOT NULL,
    angle integer NOT NULL,
    first_damage integer NOT NULL,
    end_damage integer NOT NULL,
    damage_over_time integer NOT NULL,
    radius integer NOT NULL,
    duration_seconds integer NOT NULL,
    element integer NOT NULL,
    CONSTRAINT magic_type_3_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_3 IS 'Rise: MAGIC_TYPE3; direct and over-time damage, healing, mana change, repair';
COMMENT ON COLUMN content.magic_type_3.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_3.direct_type IS 'Rise: DirectType';
COMMENT ON COLUMN content.magic_type_3.angle IS 'Rise: Angle';
COMMENT ON COLUMN content.magic_type_3.first_damage IS 'Rise: FirstDamage';
COMMENT ON COLUMN content.magic_type_3.end_damage IS 'Rise: EndDamage';
COMMENT ON COLUMN content.magic_type_3.damage_over_time IS 'Rise: TimeDamage';
COMMENT ON COLUMN content.magic_type_3.radius IS 'Rise: Radius; unit: unresolved';
COMMENT ON COLUMN content.magic_type_3.duration_seconds IS 'Rise: Duration; unit: seconds';
COMMENT ON COLUMN content.magic_type_3.element IS 'Rise: Attribute';

CREATE TABLE content.magic_type_4 (
    magic_id integer NOT NULL,
    buff_type integer NOT NULL,
    radius integer NOT NULL,
    duration_seconds integer NOT NULL,
    attack_speed_percent integer NOT NULL,
    movement_speed_percent integer NOT NULL,
    defense integer NOT NULL,
    defense_percent integer NOT NULL,
    attack integer NOT NULL,
    magic_attack integer NOT NULL,
    maximum_health integer NOT NULL,
    maximum_health_percent integer NOT NULL,
    maximum_mana integer NOT NULL,
    maximum_mana_percent integer NOT NULL,
    hit_rate integer NOT NULL,
    avoid_rate integer NOT NULL,
    strength integer NOT NULL,
    stamina integer NOT NULL,
    dexterity integer NOT NULL,
    intelligence integer NOT NULL,
    charisma integer NOT NULL,
    fire_resistance integer NOT NULL,
    cold_resistance integer NOT NULL,
    lightning_resistance integer NOT NULL,
    magic_resistance integer NOT NULL,
    disease_resistance integer NOT NULL,
    poison_resistance integer NOT NULL,
    experience_percent integer NOT NULL,
    special_amount integer NOT NULL,
    special_warrior_amount integer NOT NULL,
    special_rogue_amount integer NOT NULL,
    special_mage_amount integer NOT NULL,
    special_priest_amount integer NOT NULL,
    special_priest_attacker_amount integer NOT NULL,
    CONSTRAINT magic_type_4_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_4 IS 'Rise: MAGIC_TYPE4; buffs and debuffs';
COMMENT ON COLUMN content.magic_type_4.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_4.buff_type IS 'Rise: BuffType';
COMMENT ON COLUMN content.magic_type_4.radius IS 'Rise: Radius; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.duration_seconds IS 'Rise: Duration; unit: seconds';
COMMENT ON COLUMN content.magic_type_4.attack_speed_percent IS 'Rise: AttackSpeed; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.movement_speed_percent IS 'Rise: Speed; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.defense IS 'Rise: AC';
COMMENT ON COLUMN content.magic_type_4.defense_percent IS 'Rise: ACPct; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.attack IS 'Rise: Attack; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.magic_attack IS 'Rise: MagicAttack; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.maximum_health IS 'Rise: MaxHP';
COMMENT ON COLUMN content.magic_type_4.maximum_health_percent IS 'Rise: MaxHPPct; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.maximum_mana IS 'Rise: MaxMP';
COMMENT ON COLUMN content.magic_type_4.maximum_mana_percent IS 'Rise: MaxMPPct; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.hit_rate IS 'Rise: HitRate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.avoid_rate IS 'Rise: AvoidRate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.strength IS 'Rise: Str';
COMMENT ON COLUMN content.magic_type_4.stamina IS 'Rise: Sta';
COMMENT ON COLUMN content.magic_type_4.dexterity IS 'Rise: Dex';
COMMENT ON COLUMN content.magic_type_4.intelligence IS 'Rise: Intel';
COMMENT ON COLUMN content.magic_type_4.charisma IS 'Rise: Cha';
COMMENT ON COLUMN content.magic_type_4.fire_resistance IS 'Rise: FireR';
COMMENT ON COLUMN content.magic_type_4.cold_resistance IS 'Rise: ColdR';
COMMENT ON COLUMN content.magic_type_4.lightning_resistance IS 'Rise: LightningR';
COMMENT ON COLUMN content.magic_type_4.magic_resistance IS 'Rise: MagicR';
COMMENT ON COLUMN content.magic_type_4.disease_resistance IS 'Rise: DiseaseR';
COMMENT ON COLUMN content.magic_type_4.poison_resistance IS 'Rise: PoisonR';
COMMENT ON COLUMN content.magic_type_4.experience_percent IS 'Rise: ExpPct; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_4.special_amount IS 'Rise: SpecialAmount; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.special_warrior_amount IS 'Rise: SpecialWarriorAmount; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.special_rogue_amount IS 'Rise: SpecialRogueAmount; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.special_mage_amount IS 'Rise: SpecialMageAmount; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.special_priest_amount IS 'Rise: SpecialPriestAmount; unit: unresolved';
COMMENT ON COLUMN content.magic_type_4.special_priest_attacker_amount IS 'Rise: SpecialPriestAttackerAmount; unit: unresolved';

CREATE TABLE content.magic_type_5 (
    magic_id integer NOT NULL,
    recover_type integer NOT NULL,
    experience_recovery_percent integer NOT NULL,
    required_stone_count integer NOT NULL,
    CONSTRAINT magic_type_5_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_5 IS 'Rise: MAGIC_TYPE5; removing bad states and resurrection';
COMMENT ON COLUMN content.magic_type_5.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_5.recover_type IS 'Rise: Type';
COMMENT ON COLUMN content.magic_type_5.experience_recovery_percent IS 'Rise: ExpRecover; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_5.required_stone_count IS 'Rise: NeedStone';

CREATE TABLE content.magic_type_6 (
    magic_id integer NOT NULL,
    name text NOT NULL,
    description text NOT NULL,
    size integer NOT NULL,
    transform_id integer NOT NULL,
    duration integer NOT NULL,
    maximum_health integer NOT NULL,
    maximum_mana integer NOT NULL,
    movement_speed integer NOT NULL,
    attack_speed integer NOT NULL,
    total_hit integer NOT NULL,
    total_defense integer NOT NULL,
    total_hit_rate integer NOT NULL,
    total_evasion_rate integer NOT NULL,
    total_fire_resistance integer NOT NULL,
    total_cold_resistance integer NOT NULL,
    total_lightning_resistance integer NOT NULL,
    total_magic_resistance integer NOT NULL,
    total_disease_resistance integer NOT NULL,
    total_poison_resistance integer NOT NULL,
    allowed_classes integer NOT NULL,
    own_skill_use integer NOT NULL,
    required_item_code integer NOT NULL,
    skill_success_rate integer NOT NULL,
    monster_friendly integer NOT NULL,
    allowed_nation integer NOT NULL,
    CONSTRAINT magic_type_6_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_6 IS 'Rise: MAGIC_TYPE6; transformation into a monster';
COMMENT ON COLUMN content.magic_type_6.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_6.name IS 'Rise: Name';
COMMENT ON COLUMN content.magic_type_6.description IS 'Rise: Description';
COMMENT ON COLUMN content.magic_type_6.size IS 'Rise: Size; unit: unresolved';
COMMENT ON COLUMN content.magic_type_6.transform_id IS 'Rise: TransformID';
COMMENT ON COLUMN content.magic_type_6.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.magic_type_6.maximum_health IS 'Rise: MaxHp';
COMMENT ON COLUMN content.magic_type_6.maximum_mana IS 'Rise: MaxMp';
COMMENT ON COLUMN content.magic_type_6.movement_speed IS 'Rise: Speed';
COMMENT ON COLUMN content.magic_type_6.attack_speed IS 'Rise: AttackSpeed';
COMMENT ON COLUMN content.magic_type_6.total_hit IS 'Rise: TotalHit';
COMMENT ON COLUMN content.magic_type_6.total_defense IS 'Rise: TotalAc';
COMMENT ON COLUMN content.magic_type_6.total_hit_rate IS 'Rise: TotalHitRate';
COMMENT ON COLUMN content.magic_type_6.total_evasion_rate IS 'Rise: TotalEvasionRate';
COMMENT ON COLUMN content.magic_type_6.total_fire_resistance IS 'Rise: TotalFireR';
COMMENT ON COLUMN content.magic_type_6.total_cold_resistance IS 'Rise: TotalColdR';
COMMENT ON COLUMN content.magic_type_6.total_lightning_resistance IS 'Rise: TotalLightningR';
COMMENT ON COLUMN content.magic_type_6.total_magic_resistance IS 'Rise: TotalMagicR';
COMMENT ON COLUMN content.magic_type_6.total_disease_resistance IS 'Rise: TotalDiseaseR';
COMMENT ON COLUMN content.magic_type_6.total_poison_resistance IS 'Rise: TotalPoisonR';
COMMENT ON COLUMN content.magic_type_6.allowed_classes IS 'Rise: Class';
COMMENT ON COLUMN content.magic_type_6.own_skill_use IS 'Rise: UserSkillUse';
COMMENT ON COLUMN content.magic_type_6.required_item_code IS 'Rise: NeedItem';
COMMENT ON COLUMN content.magic_type_6.skill_success_rate IS 'Rise: SkillSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_6.monster_friendly IS 'Rise: MonsterFriendly';
COMMENT ON COLUMN content.magic_type_6.allowed_nation IS 'Rise: Nation; enum: Nation';

CREATE TABLE content.magic_type_7 (
    magic_id integer NOT NULL,
    name text NOT NULL,
    note text NOT NULL,
    valid_group integer NOT NULL,
    nation_change integer NOT NULL,
    monster_id integer NOT NULL,
    target_change integer NOT NULL,
    state_change integer NOT NULL,
    radius integer NOT NULL,
    hit_rate integer NOT NULL,
    duration_seconds integer NOT NULL,
    damage integer NOT NULL,
    vision integer NOT NULL,
    required_item_id integer NOT NULL,
    CONSTRAINT magic_type_7_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_7 IS 'Rise: MAGIC_TYPE7; taunt and sleep on monsters';
COMMENT ON COLUMN content.magic_type_7.magic_id IS 'Rise: nIndex';
COMMENT ON COLUMN content.magic_type_7.name IS 'Rise: strName';
COMMENT ON COLUMN content.magic_type_7.note IS 'Rise: strNote';
COMMENT ON COLUMN content.magic_type_7.valid_group IS 'Rise: byValidGroup';
COMMENT ON COLUMN content.magic_type_7.nation_change IS 'Rise: byNatoinChange';
COMMENT ON COLUMN content.magic_type_7.monster_id IS 'Rise: shMonsterNum';
COMMENT ON COLUMN content.magic_type_7.target_change IS 'Rise: byTargetChange';
COMMENT ON COLUMN content.magic_type_7.state_change IS 'Rise: byStateChange';
COMMENT ON COLUMN content.magic_type_7.radius IS 'Rise: byRadius; unit: unresolved';
COMMENT ON COLUMN content.magic_type_7.hit_rate IS 'Rise: shHitrate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_7.duration_seconds IS 'Rise: shDuration; unit: seconds';
COMMENT ON COLUMN content.magic_type_7.damage IS 'Rise: shDamage';
COMMENT ON COLUMN content.magic_type_7.vision IS 'Rise: byVisoin; unit: unresolved';
COMMENT ON COLUMN content.magic_type_7.required_item_id IS 'Rise: nNeedItem';

CREATE TABLE content.magic_type_8 (
    magic_id integer NOT NULL,
    name text NOT NULL,
    description text NOT NULL,
    target integer NOT NULL,
    radius integer NOT NULL,
    warp_type integer NOT NULL,
    experience_recovery integer NOT NULL,
    knockback_distance integer NOT NULL,
    CONSTRAINT magic_type_8_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_8 IS 'Rise: MAGIC_TYPE8; teleport, recall, swap and blink';
COMMENT ON COLUMN content.magic_type_8.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_8.name IS 'Rise: Name';
COMMENT ON COLUMN content.magic_type_8.description IS 'Rise: Description';
COMMENT ON COLUMN content.magic_type_8.target IS 'Rise: Target';
COMMENT ON COLUMN content.magic_type_8.radius IS 'Rise: Radius; unit: unresolved';
COMMENT ON COLUMN content.magic_type_8.warp_type IS 'Rise: WarpType';
COMMENT ON COLUMN content.magic_type_8.experience_recovery IS 'Rise: ExpRecover; unit: unresolved';
COMMENT ON COLUMN content.magic_type_8.knockback_distance IS 'Rise: KickDistance; unit: unresolved';

CREATE TABLE content.magic_type_9 (
    magic_id integer NOT NULL,
    name text NOT NULL,
    description text NOT NULL,
    valid_group integer NOT NULL,
    nation_change integer NOT NULL,
    monster_id integer NOT NULL,
    target_change integer NOT NULL,
    state_change integer NOT NULL,
    radius integer NOT NULL,
    hit_rate integer NOT NULL,
    duration_seconds integer NOT NULL,
    additional_damage integer NOT NULL,
    vision integer NOT NULL,
    required_item_id integer NOT NULL,
    CONSTRAINT magic_type_9_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_9 IS 'Rise: MAGIC_TYPE9; invisibility and detection of invisible players';
COMMENT ON COLUMN content.magic_type_9.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_9.name IS 'Rise: Name';
COMMENT ON COLUMN content.magic_type_9.description IS 'Rise: Description';
COMMENT ON COLUMN content.magic_type_9.valid_group IS 'Rise: ValidGroup';
COMMENT ON COLUMN content.magic_type_9.nation_change IS 'Rise: NationChange';
COMMENT ON COLUMN content.magic_type_9.monster_id IS 'Rise: MonsterNum';
COMMENT ON COLUMN content.magic_type_9.target_change IS 'Rise: TargetChange';
COMMENT ON COLUMN content.magic_type_9.state_change IS 'Rise: StateChange';
COMMENT ON COLUMN content.magic_type_9.radius IS 'Rise: Radius; unit: unresolved';
COMMENT ON COLUMN content.magic_type_9.hit_rate IS 'Rise: Hitrate; unit: unresolved';
COMMENT ON COLUMN content.magic_type_9.duration_seconds IS 'Rise: Duration; unit: seconds';
COMMENT ON COLUMN content.magic_type_9.additional_damage IS 'Rise: AddDamage';
COMMENT ON COLUMN content.magic_type_9.vision IS 'Rise: Vision; unit: unresolved';
COMMENT ON COLUMN content.magic_type_9.required_item_id IS 'Rise: NeedItem';

CREATE TABLE content.magic_type_18 (
    magic_id integer NOT NULL,
    action_id integer NOT NULL,
    action_type integer NOT NULL,
    lifetime real NOT NULL,
    radius real NOT NULL,
    CONSTRAINT magic_type_18_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_18 IS 'Rise: MAGIC_TYPE18; placed actors, mounts, pets, emotes and dashes';
COMMENT ON COLUMN content.magic_type_18.magic_id IS 'Rise: iNum';
COMMENT ON COLUMN content.magic_type_18.action_id IS 'Rise: skillID';
COMMENT ON COLUMN content.magic_type_18.action_type IS 'Rise: skillType';
COMMENT ON COLUMN content.magic_type_18.lifetime IS 'Rise: lifreTime; unit: unresolved';
COMMENT ON COLUMN content.magic_type_18.radius IS 'Rise: radious; unit: unresolved';

CREATE TABLE content.magic_trigger (
    base_id integer NOT NULL,
    base_type integer NOT NULL,
    required_charge_count integer NOT NULL,
    charge_cooldown_seconds real NOT NULL,
    reset_charge_after_death integer NOT NULL,
    charge_type integer NOT NULL,
    trigger_success_rate integer NOT NULL,
    execution_type integer NOT NULL,
    executed_magic_id integer NOT NULL,
    charge_lifetime_seconds real NOT NULL,
    CONSTRAINT magic_trigger_pkey PRIMARY KEY (base_id)
);
COMMENT ON TABLE content.magic_trigger IS 'Rise: MAGIC_TRIGGER; charge counters that fire an extra effect';
COMMENT ON COLUMN content.magic_trigger.base_id IS 'Rise: BaseNum';
COMMENT ON COLUMN content.magic_trigger.base_type IS 'Rise: BaseType; enum: EMagicTriggerBaseType';
COMMENT ON COLUMN content.magic_trigger.required_charge_count IS 'Rise: NeedChargeCount';
COMMENT ON COLUMN content.magic_trigger.charge_cooldown_seconds IS 'Rise: ChargeCooldown; unit: seconds';
COMMENT ON COLUMN content.magic_trigger.reset_charge_after_death IS 'Rise: ResetChargeAfterDead';
COMMENT ON COLUMN content.magic_trigger.charge_type IS 'Rise: ChargeType; enum: EMagicTriggerChargeType';
COMMENT ON COLUMN content.magic_trigger.trigger_success_rate IS 'Rise: TriggerSuccessRate; unit: unresolved';
COMMENT ON COLUMN content.magic_trigger.execution_type IS 'Rise: ExecuteType; enum: EMagicTriggerExecutionTypes';
COMMENT ON COLUMN content.magic_trigger.executed_magic_id IS 'Rise: ExecuteMagicNum';
COMMENT ON COLUMN content.magic_trigger.charge_lifetime_seconds IS 'Rise: ChargeLifeTime; unit: seconds';

CREATE TABLE content.magic_server_setting (
    magic_id integer NOT NULL,
    ice_lightning_status_rate integer,
    is_operator_skill boolean,
    CONSTRAINT magic_server_setting_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_server_setting IS 'server: operator settings for magic, inspired by HDKO; never written by the import';
COMMENT ON COLUMN content.magic_server_setting.magic_id IS 'server: new; magic_id of content.magic';
COMMENT ON COLUMN content.magic_server_setting.ice_lightning_status_rate IS 'HDKO: magics.ice_light_rate';
COMMENT ON COLUMN content.magic_server_setting.is_operator_skill IS 'HDKO: magics.isopskill';

CREATE TABLE content.magic_type_1_server_setting (
    magic_id integer NOT NULL,
    player_damage_percent integer,
    monster_damage_percent integer,
    CONSTRAINT magic_type_1_server_setting_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_1_server_setting IS 'server: operator settings for magic_type_1, inspired by HDKO; never written by the import';
COMMENT ON COLUMN content.magic_type_1_server_setting.magic_id IS 'server: new; magic_id of content.magic_type_1';
COMMENT ON COLUMN content.magic_type_1_server_setting.player_damage_percent IS 'HDKO: magic_type1.adddmgperctouser; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_1_server_setting.monster_damage_percent IS 'HDKO: magic_type1.adddmgperctonpc; unit: percent x 1';

CREATE TABLE content.magic_type_2_server_setting (
    magic_id integer NOT NULL,
    player_damage_percent integer,
    monster_damage_percent integer,
    CONSTRAINT magic_type_2_server_setting_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_2_server_setting IS 'server: operator settings for magic_type_2, inspired by HDKO; never written by the import';
COMMENT ON COLUMN content.magic_type_2_server_setting.magic_id IS 'server: new; magic_id of content.magic_type_2';
COMMENT ON COLUMN content.magic_type_2_server_setting.player_damage_percent IS 'HDKO: magic_type2.adddmgperctouser; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_2_server_setting.monster_damage_percent IS 'HDKO: magic_type2.adddmgperctonpc; unit: percent x 1';

CREATE TABLE content.magic_type_3_server_setting (
    magic_id integer NOT NULL,
    player_damage_percent integer,
    monster_damage_percent integer,
    CONSTRAINT magic_type_3_server_setting_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_3_server_setting IS 'server: operator settings for magic_type_3, inspired by HDKO; never written by the import';
COMMENT ON COLUMN content.magic_type_3_server_setting.magic_id IS 'server: new; magic_id of content.magic_type_3';
COMMENT ON COLUMN content.magic_type_3_server_setting.player_damage_percent IS 'HDKO: magic_type3.adddmgperctouser; unit: percent x 1';
COMMENT ON COLUMN content.magic_type_3_server_setting.monster_damage_percent IS 'HDKO: magic_type3.adddmgperctonpc; unit: percent x 1';

CREATE TABLE content.magic_type_4_server_setting (
    magic_id integer NOT NULL,
    is_passive_ability boolean,
    CONSTRAINT magic_type_4_server_setting_pkey PRIMARY KEY (magic_id)
);
COMMENT ON TABLE content.magic_type_4_server_setting IS 'server: operator settings for magic_type_4, inspired by HDKO; never written by the import';
COMMENT ON COLUMN content.magic_type_4_server_setting.magic_id IS 'server: new; magic_id of content.magic_type_4';
COMMENT ON COLUMN content.magic_type_4_server_setting.is_passive_ability IS 'HDKO: magic_type4.isabilty';

-- ==== archived 0004_character.sql ====

-- Group 14a (character, level, account), content tables: docs/data/tables/{level_exp,class_coefficient,
-- class_start}.md, mappings in docs/data/mapping. Approved 2026-12-07 (K68; K45 four classes, Kurian waits).
-- Written only by ro-import, re-imported by upsert: game.character references level_exp and class_start
-- (spec 11.1.1). Column order = mapping order.
-- class_start.zone_id -> content.zone_definition (group 14f) is not a foreign key: an imported table must
-- not depend on a server-owned one; the content loader checks it at start (class_start.md section 3).

CREATE TABLE content.level_exp (
    level integer NOT NULL,
    maximum_experience bigint NOT NULL,
    CONSTRAINT level_exp_pkey PRIMARY KEY (level),
    -- a level that needs no experience would make the level-up loop endless; smallest value is 30
    CONSTRAINT level_exp_maximum_experience_check CHECK (maximum_experience > 0)
);

COMMENT ON TABLE content.level_exp IS 'Rise: LEVEL_UP; experience that completes each level';
COMMENT ON COLUMN content.level_exp.level IS 'Rise: Level';
COMMENT ON COLUMN content.level_exp.maximum_experience IS 'Rise: MaxExp';

CREATE TABLE content.class_coefficient (
    class integer NOT NULL,
    short_sword real NOT NULL,
    sword real NOT NULL,
    axe real NOT NULL,
    club real NOT NULL,
    spear real NOT NULL,
    pole real NOT NULL,
    staff real NOT NULL,
    bow real NOT NULL,
    jamadar real NOT NULL,
    health_factor real NOT NULL,
    intelligence_mana_factor real NOT NULL,
    stamina_mana_factor real NOT NULL,
    defense_factor real NOT NULL,
    hit_rate real NOT NULL,
    evasion_rate real NOT NULL,
    CONSTRAINT class_coefficient_pkey PRIMARY KEY (class)
);

COMMENT ON TABLE content.class_coefficient IS 'Rise: COEFFICIENT; factors of the stat formulas per class';
COMMENT ON COLUMN content.class_coefficient.class IS 'Rise: sClassNum';
COMMENT ON COLUMN content.class_coefficient.short_sword IS 'Rise: ShortSword';
COMMENT ON COLUMN content.class_coefficient.sword IS 'Rise: Sword';
COMMENT ON COLUMN content.class_coefficient.axe IS 'Rise: Axe';
COMMENT ON COLUMN content.class_coefficient.club IS 'Rise: club';
COMMENT ON COLUMN content.class_coefficient.spear IS 'Rise: spear';
COMMENT ON COLUMN content.class_coefficient.pole IS 'Rise: Pole';
COMMENT ON COLUMN content.class_coefficient.staff IS 'Rise: Staff';
COMMENT ON COLUMN content.class_coefficient.bow IS 'Rise: bow';
COMMENT ON COLUMN content.class_coefficient.jamadar IS 'Rise: jamadar';
COMMENT ON COLUMN content.class_coefficient.health_factor IS 'Rise: hp';
COMMENT ON COLUMN content.class_coefficient.intelligence_mana_factor IS 'Rise: mp';
COMMENT ON COLUMN content.class_coefficient.stamina_mana_factor IS 'Rise: SP';
COMMENT ON COLUMN content.class_coefficient.defense_factor IS 'Rise: Ac';
COMMENT ON COLUMN content.class_coefficient.hit_rate IS 'Rise: Hitrate; unit: unresolved';
COMMENT ON COLUMN content.class_coefficient.evasion_rate IS 'Rise: Evasionrate; unit: unresolved';

-- One row per race the creation screen offers (16; no Kurian, K45). Built by the extractor class_start
-- (class_start.md 1d); stats, HP, MP and the start point are guessed except where stat_status and
-- vital_status say observed (R-PROTO-10).
CREATE TABLE content.class_start (
    race integer NOT NULL,
    nation integer NOT NULL,
    character_class integer NOT NULL,
    class integer NOT NULL,
    strength integer NOT NULL,
    stamina integer NOT NULL,
    dexterity integer NOT NULL,
    intelligence integer NOT NULL,
    charisma integer NOT NULL,
    stat_points integer NOT NULL,
    stat_status text NOT NULL,
    maximum_health integer NOT NULL,
    maximum_mana integer NOT NULL,
    vital_status text NOT NULL,
    zone_id integer NOT NULL,
    position_x double precision NOT NULL,
    position_y double precision NOT NULL,
    position_z double precision NOT NULL,
    rotation_yaw real NOT NULL,
    random_radius real NOT NULL,
    CONSTRAINT class_start_pkey PRIMARY KEY (race),
    -- target of game.character_race_nation_class_fkey; unique because race alone is
    CONSTRAINT class_start_race_nation_class_key UNIQUE (race, nation, class),
    CONSTRAINT class_start_class_fkey FOREIGN KEY (class) REFERENCES content.class_coefficient (class) ON DELETE RESTRICT
);

COMMENT ON TABLE content.class_start IS 'Rise: DT_CharacterGenderDefineGroupDB; start values of a new character';
COMMENT ON COLUMN content.class_start.race IS 'Rise: legalCombos[].race; enum: ClassRace';
COMMENT ON COLUMN content.class_start.nation IS 'Rise: legalCombos[].nation; enum: Nation';
COMMENT ON COLUMN content.class_start.character_class IS 'Rise: legalCombos[].classid; enum: CharacterClass';
COMMENT ON COLUMN content.class_start.class IS 'Rise: legalCombos[].class; enum: EPlayerClass';
COMMENT ON COLUMN content.class_start.strength IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stamina IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.dexterity IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.intelligence IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.charisma IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stat_points IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.stat_status IS 'server: new';
COMMENT ON COLUMN content.class_start.maximum_health IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.maximum_mana IS 'server: new; derived, class_start.md 1c';
COMMENT ON COLUMN content.class_start.vital_status IS 'server: new';
COMMENT ON COLUMN content.class_start.zone_id IS 'Rise: startLocation[].zone';
COMMENT ON COLUMN content.class_start.position_x IS 'Rise: startLocation[].x';
COMMENT ON COLUMN content.class_start.position_y IS 'Rise: startLocation[].y';
COMMENT ON COLUMN content.class_start.position_z IS 'Rise: startLocation[].z';
COMMENT ON COLUMN content.class_start.rotation_yaw IS 'Rise: startLocation[].yaw';
COMMENT ON COLUMN content.class_start.random_radius IS 'Rise: startLocation[].randomRadius';

-- Foreign key column (N-28).
CREATE INDEX class_start_class_idx ON content.class_start (class);

-- ==== archived 0005_quests.sql ====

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

-- ==== archived 0006_npcs_maps_zones.sql ====

-- Group 14f: maps, zones, NPCs and monsters, points of interest (approved 2026-12-07, K62, K63;
-- docs/data/tables/_approvals.md). Columns, keys and indexes as the table documents and mappings say.
-- Imported tables are written by ro-import (extractors monster_info, worldmap_maps, worldmap_pois,
-- ini_struct_list, level_actor); the server-owned tables are never touched by the import (K46, K52).
-- Seed rows: zone_definition (30), zone_map (34), npc_server_template (10), as the table documents list
-- them (zone_definition.md section 7, zone_map.md, npc_server_template.md).
-- Not foreign keys (checked references or tests instead): references into later groups (14e, 14g, 14h)
-- and zone_map.map_name -> content.map (content.map is imported, so a seed row could not name a map
-- when this migration runs; checked reference in zone_map.toml). game.character.zone_id (14a) ->
-- content.zone_definition waits for the final cross-group migration (ruling P64).

CREATE TABLE content.map (
    map_name text NOT NULL,
    asset_path text NOT NULL,
    display_name text NOT NULL,
    map_package text NOT NULL,
    north_rotation integer NOT NULL,
    tile_pixel_size integer,
    tile_world_size double precision,
    tiles_x integer NOT NULL,
    tiles_y integer NOT NULL,
    world_bounds_minimum_x double precision NOT NULL,
    world_bounds_minimum_y double precision NOT NULL,
    world_bounds_minimum_z double precision NOT NULL,
    world_bounds_maximum_x double precision NOT NULL,
    world_bounds_maximum_y double precision NOT NULL,
    world_bounds_maximum_z double precision NOT NULL,
    CONSTRAINT map_pkey PRIMARY KEY (map_name)
);
COMMENT ON TABLE content.map IS 'Rise: WorldMapDefinition (DA_WorldMap_*); one row per world map';
COMMENT ON COLUMN content.map.map_name IS 'Rise: MapId';
COMMENT ON COLUMN content.map.asset_path IS 'Rise: asset';
COMMENT ON COLUMN content.map.display_name IS 'Rise: displayName';
COMMENT ON COLUMN content.map.map_package IS 'Rise: mapPackage';
COMMENT ON COLUMN content.map.north_rotation IS 'Rise: northRotation; unit: unresolved';
COMMENT ON COLUMN content.map.tile_pixel_size IS 'Rise: tilePixelSize';
COMMENT ON COLUMN content.map.tile_world_size IS 'Rise: tileWorldSize';
COMMENT ON COLUMN content.map.tiles_x IS 'Rise: tilesX';
COMMENT ON COLUMN content.map.tiles_y IS 'Rise: tilesY';
COMMENT ON COLUMN content.map.world_bounds_minimum_x IS 'Rise: worldBoundsMin.X';
COMMENT ON COLUMN content.map.world_bounds_minimum_y IS 'Rise: worldBoundsMin.Y';
COMMENT ON COLUMN content.map.world_bounds_minimum_z IS 'Rise: worldBoundsMin.Z';
COMMENT ON COLUMN content.map.world_bounds_maximum_x IS 'Rise: worldBoundsMax.X';
COMMENT ON COLUMN content.map.world_bounds_maximum_y IS 'Rise: worldBoundsMax.Y';
COMMENT ON COLUMN content.map.world_bounds_maximum_z IS 'Rise: worldBoundsMax.Z';
CREATE INDEX map_map_package_idx ON content.map (map_package);

CREATE TABLE content.map_poi (
    source_row integer NOT NULL,
    map_name text NOT NULL,
    map_package text NOT NULL,
    layer smallint NOT NULL,
    label text NOT NULL,
    x double precision NOT NULL,
    y double precision NOT NULL,
    z double precision NOT NULL,
    subtype text NOT NULL,
    identifier integer NOT NULL,
    source_id text NOT NULL,
    source_count integer NOT NULL,
    CONSTRAINT map_poi_pkey PRIMARY KEY (source_row)
);
COMMENT ON TABLE content.map_poi IS 'Rise: WorldMapDefinition.BakedPois (WorldMapPoiEntry); one row per point of interest';
COMMENT ON COLUMN content.map_poi.source_row IS 'server: new; row number of the source file ($line)';
COMMENT ON COLUMN content.map_poi.map_name IS 'Rise: map';
COMMENT ON COLUMN content.map_poi.map_package IS 'Rise: mapPackage';
COMMENT ON COLUMN content.map_poi.layer IS 'Rise: layer; enum: EWorldMapPoiLayer';
COMMENT ON COLUMN content.map_poi.label IS 'Rise: label';
COMMENT ON COLUMN content.map_poi.x IS 'Rise: x';
COMMENT ON COLUMN content.map_poi.y IS 'Rise: y';
COMMENT ON COLUMN content.map_poi.z IS 'Rise: z';
COMMENT ON COLUMN content.map_poi.subtype IS 'Rise: subtype';
COMMENT ON COLUMN content.map_poi.identifier IS 'Rise: identifier';
COMMENT ON COLUMN content.map_poi.source_id IS 'Rise: sourceId';
COMMENT ON COLUMN content.map_poi.source_count IS 'Rise: sourceCount';
ALTER TABLE content.map_poi ADD CONSTRAINT map_poi_map_name_fkey FOREIGN KEY (map_name) REFERENCES content.map (map_name) ON DELETE RESTRICT;
CREATE INDEX map_poi_map_name_idx ON content.map_poi (map_name);
CREATE INDEX map_poi_identifier_idx ON content.map_poi (identifier);

CREATE TABLE content.npc_template (
    npc_id integer NOT NULL,
    name text NOT NULL,
    nation_label text,
    ssid integer NOT NULL,
    actor_class_path text NOT NULL,
    skeletal_mesh_path text NOT NULL,
    mesh_material_path text,
    animation_instance_path text NOT NULL,
    capsule_height real NOT NULL,
    capsule_radius real NOT NULL,
    pawn_capsule_height real NOT NULL,
    pawn_capsule_radius real NOT NULL,
    decal_size_x real NOT NULL,
    decal_size_y real NOT NULL,
    decal_size_z real NOT NULL,
    mesh_location_x real NOT NULL,
    mesh_location_y real NOT NULL,
    mesh_location_z real NOT NULL,
    mesh_rotation_pitch real NOT NULL,
    mesh_rotation_yaw real NOT NULL,
    mesh_rotation_roll real NOT NULL,
    scale_x real NOT NULL,
    scale_y real NOT NULL,
    scale_z real NOT NULL,
    sitem integer NOT NULL,
    box_life real NOT NULL,
    family_type integer NOT NULL,
    npc_rank integer NOT NULL,
    npc_title integer NOT NULL,
    is_target_select_disabled boolean NOT NULL,
    melee_skill_wait_delay_minimum real NOT NULL,
    melee_skill_wait_delay_maximum real NOT NULL,
    range_skill_delay_minimum real NOT NULL,
    range_skill_delay_maximum real NOT NULL,
    CONSTRAINT npc_template_pkey PRIMARY KEY (npc_id)
);
COMMENT ON TABLE content.npc_template IS 'Rise: MonsterInfoDb (MonsterStructe); one row per NPC or monster id';
COMMENT ON COLUMN content.npc_template.npc_id IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_template.name IS 'Rise: Name';
COMMENT ON COLUMN content.npc_template.nation_label IS 'Rise: Nation';
COMMENT ON COLUMN content.npc_template.ssid IS 'Rise: SSID';
COMMENT ON COLUMN content.npc_template.actor_class_path IS 'Rise: Class';
COMMENT ON COLUMN content.npc_template.skeletal_mesh_path IS 'Rise: SkeletonMesh';
COMMENT ON COLUMN content.npc_template.mesh_material_path IS 'Rise: MeshMateryal';
COMMENT ON COLUMN content.npc_template.animation_instance_path IS 'Rise: AnimInstance';
COMMENT ON COLUMN content.npc_template.capsule_height IS 'Rise: CapsuleHeight';
COMMENT ON COLUMN content.npc_template.capsule_radius IS 'Rise: CapsuleRadius';
COMMENT ON COLUMN content.npc_template.pawn_capsule_height IS 'Rise: PawnCapsuleHeight';
COMMENT ON COLUMN content.npc_template.pawn_capsule_radius IS 'Rise: PawnCapsuleRadius';
COMMENT ON COLUMN content.npc_template.decal_size_x IS 'Rise: DecalSize.X';
COMMENT ON COLUMN content.npc_template.decal_size_y IS 'Rise: DecalSize.Y';
COMMENT ON COLUMN content.npc_template.decal_size_z IS 'Rise: DecalSize.Z';
COMMENT ON COLUMN content.npc_template.mesh_location_x IS 'Rise: MeshLocation.X';
COMMENT ON COLUMN content.npc_template.mesh_location_y IS 'Rise: MeshLocation.Y';
COMMENT ON COLUMN content.npc_template.mesh_location_z IS 'Rise: MeshLocation.Z';
COMMENT ON COLUMN content.npc_template.mesh_rotation_pitch IS 'Rise: MeshRotation.Pitch';
COMMENT ON COLUMN content.npc_template.mesh_rotation_yaw IS 'Rise: MeshRotation.Yaw';
COMMENT ON COLUMN content.npc_template.mesh_rotation_roll IS 'Rise: MeshRotation.Roll';
COMMENT ON COLUMN content.npc_template.scale_x IS 'Rise: Scale3D.X';
COMMENT ON COLUMN content.npc_template.scale_y IS 'Rise: Scale3D.Y';
COMMENT ON COLUMN content.npc_template.scale_z IS 'Rise: Scale3D.Z';
COMMENT ON COLUMN content.npc_template.sitem IS 'Rise: SITEM';
COMMENT ON COLUMN content.npc_template.box_life IS 'Rise: BoxLife; unit: unresolved';
COMMENT ON COLUMN content.npc_template.family_type IS 'Rise: FamilyType';
COMMENT ON COLUMN content.npc_template.npc_rank IS 'Rise: NpcRank; enum: EMonsterRankTypes';
COMMENT ON COLUMN content.npc_template.npc_title IS 'Rise: NpcTitle';
COMMENT ON COLUMN content.npc_template.is_target_select_disabled IS 'Rise: IsTargetSlectDisabled';
COMMENT ON COLUMN content.npc_template.melee_skill_wait_delay_minimum IS 'Rise: MeleSkillWaitDelayMin; unit: unresolved';
COMMENT ON COLUMN content.npc_template.melee_skill_wait_delay_maximum IS 'Rise: MeleSkillWaitDelayMax; unit: unresolved';
COMMENT ON COLUMN content.npc_template.range_skill_delay_minimum IS 'Rise: RangeSkillDelayMin; unit: unresolved';
COMMENT ON COLUMN content.npc_template.range_skill_delay_maximum IS 'Rise: RangeSkillDelayMax; unit: unresolved';

CREATE TABLE content.npc_template_variant (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    name text NOT NULL,
    nation_label text,
    ssid integer NOT NULL,
    actor_class_path text NOT NULL,
    skeletal_mesh_path text NOT NULL,
    mesh_material_path text,
    animation_instance_path text NOT NULL,
    capsule_height real NOT NULL,
    capsule_radius real NOT NULL,
    pawn_capsule_height real NOT NULL,
    pawn_capsule_radius real NOT NULL,
    decal_size_x real NOT NULL,
    decal_size_y real NOT NULL,
    decal_size_z real NOT NULL,
    mesh_location_x real NOT NULL,
    mesh_location_y real NOT NULL,
    mesh_location_z real NOT NULL,
    mesh_rotation_pitch real NOT NULL,
    mesh_rotation_yaw real NOT NULL,
    mesh_rotation_roll real NOT NULL,
    scale_x real NOT NULL,
    scale_y real NOT NULL,
    scale_z real NOT NULL,
    sitem integer NOT NULL,
    box_life real NOT NULL,
    family_type integer NOT NULL,
    npc_rank integer NOT NULL,
    npc_title integer NOT NULL,
    is_target_select_disabled boolean NOT NULL,
    melee_skill_wait_delay_minimum real NOT NULL,
    melee_skill_wait_delay_maximum real NOT NULL,
    range_skill_delay_minimum real NOT NULL,
    range_skill_delay_maximum real NOT NULL,
    CONSTRAINT npc_template_variant_pkey PRIMARY KEY (row_name)
);
COMMENT ON TABLE content.npc_template_variant IS 'Rise: MonsterInfoDb rows with a suffixed key (8325_0); one row per variant row';
COMMENT ON COLUMN content.npc_template_variant.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_template_variant.npc_id IS 'Rise: RowNameNumber';
COMMENT ON COLUMN content.npc_template_variant.name IS 'Rise: Name';
COMMENT ON COLUMN content.npc_template_variant.nation_label IS 'Rise: Nation';
COMMENT ON COLUMN content.npc_template_variant.ssid IS 'Rise: SSID';
COMMENT ON COLUMN content.npc_template_variant.actor_class_path IS 'Rise: Class';
COMMENT ON COLUMN content.npc_template_variant.skeletal_mesh_path IS 'Rise: SkeletonMesh';
COMMENT ON COLUMN content.npc_template_variant.mesh_material_path IS 'Rise: MeshMateryal';
COMMENT ON COLUMN content.npc_template_variant.animation_instance_path IS 'Rise: AnimInstance';
COMMENT ON COLUMN content.npc_template_variant.capsule_height IS 'Rise: CapsuleHeight';
COMMENT ON COLUMN content.npc_template_variant.capsule_radius IS 'Rise: CapsuleRadius';
COMMENT ON COLUMN content.npc_template_variant.pawn_capsule_height IS 'Rise: PawnCapsuleHeight';
COMMENT ON COLUMN content.npc_template_variant.pawn_capsule_radius IS 'Rise: PawnCapsuleRadius';
COMMENT ON COLUMN content.npc_template_variant.decal_size_x IS 'Rise: DecalSize.X';
COMMENT ON COLUMN content.npc_template_variant.decal_size_y IS 'Rise: DecalSize.Y';
COMMENT ON COLUMN content.npc_template_variant.decal_size_z IS 'Rise: DecalSize.Z';
COMMENT ON COLUMN content.npc_template_variant.mesh_location_x IS 'Rise: MeshLocation.X';
COMMENT ON COLUMN content.npc_template_variant.mesh_location_y IS 'Rise: MeshLocation.Y';
COMMENT ON COLUMN content.npc_template_variant.mesh_location_z IS 'Rise: MeshLocation.Z';
COMMENT ON COLUMN content.npc_template_variant.mesh_rotation_pitch IS 'Rise: MeshRotation.Pitch';
COMMENT ON COLUMN content.npc_template_variant.mesh_rotation_yaw IS 'Rise: MeshRotation.Yaw';
COMMENT ON COLUMN content.npc_template_variant.mesh_rotation_roll IS 'Rise: MeshRotation.Roll';
COMMENT ON COLUMN content.npc_template_variant.scale_x IS 'Rise: Scale3D.X';
COMMENT ON COLUMN content.npc_template_variant.scale_y IS 'Rise: Scale3D.Y';
COMMENT ON COLUMN content.npc_template_variant.scale_z IS 'Rise: Scale3D.Z';
COMMENT ON COLUMN content.npc_template_variant.sitem IS 'Rise: SITEM';
COMMENT ON COLUMN content.npc_template_variant.box_life IS 'Rise: BoxLife; unit: unresolved';
COMMENT ON COLUMN content.npc_template_variant.family_type IS 'Rise: FamilyType';
COMMENT ON COLUMN content.npc_template_variant.npc_rank IS 'Rise: NpcRank; enum: EMonsterRankTypes';
COMMENT ON COLUMN content.npc_template_variant.npc_title IS 'Rise: NpcTitle';
COMMENT ON COLUMN content.npc_template_variant.is_target_select_disabled IS 'Rise: IsTargetSlectDisabled';
COMMENT ON COLUMN content.npc_template_variant.melee_skill_wait_delay_minimum IS 'Rise: MeleSkillWaitDelayMin; unit: unresolved';
COMMENT ON COLUMN content.npc_template_variant.melee_skill_wait_delay_maximum IS 'Rise: MeleSkillWaitDelayMax; unit: unresolved';
COMMENT ON COLUMN content.npc_template_variant.range_skill_delay_minimum IS 'Rise: RangeSkillDelayMin; unit: unresolved';
COMMENT ON COLUMN content.npc_template_variant.range_skill_delay_maximum IS 'Rise: RangeSkillDelayMax; unit: unresolved';

CREATE TABLE content.npc_ai_setting (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    agree_delay_time real NOT NULL,
    agree_maximum_health_damage real NOT NULL,
    agree_maximum_health_threshold real NOT NULL,
    agrry_mode boolean NOT NULL,
    initial_behavior smallint NOT NULL,
    ai_tag text NOT NULL,
    behavior_tree_path text NOT NULL,
    attack_station_distance real NOT NULL,
    attack_require_line_of_sight boolean NOT NULL,
    targets_consideration_radius real NOT NULL,
    melee_animation_wait boolean NOT NULL,
    attack_melee_distance real NOT NULL,
    attack_melee_transition smallint NOT NULL,
    attack_ranged_distance real NOT NULL,
    attack_ranged_transition smallint NOT NULL,
    ranged_attack_speed real NOT NULL,
    ranged_number_of_attacks integer NOT NULL,
    ranged_number_of_attacks_before_reload integer NOT NULL,
    defend_transition smallint NOT NULL,
    flee_distance real NOT NULL,
    flee_transition smallint NOT NULL,
    follow_distance real NOT NULL,
    follow_should_match_speed boolean NOT NULL,
    hit_transition smallint NOT NULL,
    idle_group_family integer NOT NULL,
    idle_group_move_type smallint NOT NULL,
    idle_group_radius real NOT NULL,
    idle_group_type smallint NOT NULL,
    idle_type smallint NOT NULL,
    idle_maximum_random_location_distance real NOT NULL,
    idle_maximum_slot_distance real NOT NULL,
    idle_maximum_slot_speed real NOT NULL,
    idle_random_location_delay real NOT NULL,
    idle_talking_interval real NOT NULL,
    investigate_current_count integer NOT NULL,
    investigate_count integer NOT NULL,
    investigate_distance real NOT NULL,
    investigate_interval real NOT NULL,
    investigate_transition smallint NOT NULL,
    patrol_type smallint NOT NULL,
    seek_acceptance_radius real NOT NULL,
    seek_transition smallint NOT NULL,
    CONSTRAINT npc_ai_setting_pkey PRIMARY KEY (row_name)
);
COMMENT ON TABLE content.npc_ai_setting IS 'Rise: MonsterStructe.AISetting; one row per MonsterInfoDb row';
COMMENT ON COLUMN content.npc_ai_setting.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_ai_setting.npc_id IS 'Rise: NpcId';
COMMENT ON COLUMN content.npc_ai_setting.agree_delay_time IS 'Rise: AgreeDelayTime; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.agree_maximum_health_damage IS 'Rise: AgreeMaxHpDamege';
COMMENT ON COLUMN content.npc_ai_setting.agree_maximum_health_threshold IS 'Rise: AgreeMaxhpPercent';
COMMENT ON COLUMN content.npc_ai_setting.agrry_mode IS 'Rise: AgrryMode';
COMMENT ON COLUMN content.npc_ai_setting.initial_behavior IS 'Rise: InitialBehavior; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.ai_tag IS 'Rise: Tag';
COMMENT ON COLUMN content.npc_ai_setting.behavior_tree_path IS 'Rise: BehaviorTree.AssetPathName';
COMMENT ON COLUMN content.npc_ai_setting.attack_station_distance IS 'Rise: AttackSetting.AtackStationDistance';
COMMENT ON COLUMN content.npc_ai_setting.attack_require_line_of_sight IS 'Rise: AttackSetting.RequireLineOfSight';
COMMENT ON COLUMN content.npc_ai_setting.targets_consideration_radius IS 'Rise: AttackSetting.TargetsConsiderationRadius';
COMMENT ON COLUMN content.npc_ai_setting.melee_animation_wait IS 'Rise: AttackSetting.Melee.AnimationWait';
COMMENT ON COLUMN content.npc_ai_setting.attack_melee_distance IS 'Rise: AttackSetting.Melee.AttackMeleeDistance';
COMMENT ON COLUMN content.npc_ai_setting.attack_melee_transition IS 'Rise: AttackSetting.Melee.AttackMeleeTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.attack_ranged_distance IS 'Rise: AttackSetting.Ranged.AttackRangedDistance';
COMMENT ON COLUMN content.npc_ai_setting.attack_ranged_transition IS 'Rise: AttackSetting.Ranged.AttackRangedTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.ranged_attack_speed IS 'Rise: AttackSetting.Ranged.AttackSpeed; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.ranged_number_of_attacks IS 'Rise: AttackSetting.Ranged.NumAttacks';
COMMENT ON COLUMN content.npc_ai_setting.ranged_number_of_attacks_before_reload IS 'Rise: AttackSetting.Ranged.NumAttacksBeforeReload';
COMMENT ON COLUMN content.npc_ai_setting.defend_transition IS 'Rise: DefendSetting.DefendTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.flee_distance IS 'Rise: FleeSetting.FleeDistance';
COMMENT ON COLUMN content.npc_ai_setting.flee_transition IS 'Rise: FleeSetting.FleeTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.follow_distance IS 'Rise: FollowSetting.FollowDistance';
COMMENT ON COLUMN content.npc_ai_setting.follow_should_match_speed IS 'Rise: FollowSetting.ShouldMatchSpeed';
COMMENT ON COLUMN content.npc_ai_setting.hit_transition IS 'Rise: HitSetting.HitTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.idle_group_family IS 'Rise: IdleSetting.GroupFamily';
COMMENT ON COLUMN content.npc_ai_setting.idle_group_move_type IS 'Rise: IdleSetting.GroupMoveType; enum: TagTrigerMoveType';
COMMENT ON COLUMN content.npc_ai_setting.idle_group_radius IS 'Rise: IdleSetting.GroupRadius';
COMMENT ON COLUMN content.npc_ai_setting.idle_group_type IS 'Rise: IdleSetting.GroupType; enum: TagTrigerGroup';
COMMENT ON COLUMN content.npc_ai_setting.idle_type IS 'Rise: IdleSetting.IdleType; enum: Enum_IdleType';
COMMENT ON COLUMN content.npc_ai_setting.idle_maximum_random_location_distance IS 'Rise: IdleSetting.MaxRandLocationDistance';
COMMENT ON COLUMN content.npc_ai_setting.idle_maximum_slot_distance IS 'Rise: IdleSetting.MaxSlotDistance';
COMMENT ON COLUMN content.npc_ai_setting.idle_maximum_slot_speed IS 'Rise: IdleSetting.MaxSlotSpeed; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.idle_random_location_delay IS 'Rise: IdleSetting.RandLocationDelay; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.idle_talking_interval IS 'Rise: IdleSetting.TalkingInterval; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.investigate_current_count IS 'Rise: Investigate.CurrentInvestigateCount';
COMMENT ON COLUMN content.npc_ai_setting.investigate_count IS 'Rise: Investigate.InvestigateCount';
COMMENT ON COLUMN content.npc_ai_setting.investigate_distance IS 'Rise: Investigate.InvestigateDistance';
COMMENT ON COLUMN content.npc_ai_setting.investigate_interval IS 'Rise: Investigate.InvestigateInterval; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_setting.investigate_transition IS 'Rise: Investigate.InvestigateTransition; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_setting.patrol_type IS 'Rise: PatrolSetting.PatrolType; enum: Enum_PatrolType';
COMMENT ON COLUMN content.npc_ai_setting.seek_acceptance_radius IS 'Rise: SeekSetting.SeekAcceptanceRadius';
COMMENT ON COLUMN content.npc_ai_setting.seek_transition IS 'Rise: SeekSetting.SeekTransition; enum: Enum_BehaviorType';
CREATE INDEX npc_ai_setting_npc_id_idx ON content.npc_ai_setting (npc_id);

CREATE TABLE content.npc_ai_behavior (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    behavior_configuration text NOT NULL,
    behavior_type smallint NOT NULL,
    ascending_order_animation boolean NOT NULL,
    delay_behavior_to smallint NOT NULL,
    delay real NOT NULL,
    delay_random_deviation real NOT NULL,
    movement_speed real NOT NULL,
    prioritize_list boolean NOT NULL,
    random_animation boolean NOT NULL,
    scan_type smallint NOT NULL,
    target_tag_1 text,
    target_tag_2 text,
    CONSTRAINT npc_ai_behavior_pkey PRIMARY KEY (row_name, behavior_configuration)
);
COMMENT ON TABLE content.npc_ai_behavior IS 'Rise: AISetting behaviour configs; one row per MonsterInfoDb row and config';
COMMENT ON COLUMN content.npc_ai_behavior.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_ai_behavior.npc_id IS 'Rise: NpcId';
COMMENT ON COLUMN content.npc_ai_behavior.behavior_configuration IS 'Rise: Config';
COMMENT ON COLUMN content.npc_ai_behavior.behavior_type IS 'Rise: BehaviorType; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_behavior.ascending_order_animation IS 'Rise: AscendingOrderAnim';
COMMENT ON COLUMN content.npc_ai_behavior.delay_behavior_to IS 'Rise: DelayTrigger.BehaviorTo; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_behavior.delay IS 'Rise: DelayTrigger.Delay; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_behavior.delay_random_deviation IS 'Rise: DelayTrigger.RandomDeviation; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_behavior.movement_speed IS 'Rise: MovementSpeed; unit: unresolved';
COMMENT ON COLUMN content.npc_ai_behavior.prioritize_list IS 'Rise: PrioritizeList';
COMMENT ON COLUMN content.npc_ai_behavior.random_animation IS 'Rise: RandomAnim';
COMMENT ON COLUMN content.npc_ai_behavior.scan_type IS 'Rise: ScanType; enum: Enum_ScanType';
COMMENT ON COLUMN content.npc_ai_behavior.target_tag_1 IS 'Rise: TargetTags.0';
COMMENT ON COLUMN content.npc_ai_behavior.target_tag_2 IS 'Rise: TargetTags.1';

CREATE TABLE content.npc_ai_trigger (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    behavior_configuration text NOT NULL,
    trigger_list text NOT NULL,
    trigger_index smallint NOT NULL,
    actor_tag text,
    behavior_to smallint NOT NULL,
    distance real,
    line_of_sight boolean,
    scan_type smallint,
    message_tag smallint,
    CONSTRAINT npc_ai_trigger_pkey PRIMARY KEY (row_name, behavior_configuration, trigger_list, trigger_index)
);
COMMENT ON TABLE content.npc_ai_trigger IS 'Rise: AISetting behaviour config trigger lists; one row per trigger';
COMMENT ON COLUMN content.npc_ai_trigger.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_ai_trigger.npc_id IS 'Rise: NpcId';
COMMENT ON COLUMN content.npc_ai_trigger.behavior_configuration IS 'Rise: Config';
COMMENT ON COLUMN content.npc_ai_trigger.trigger_list IS 'Rise: TriggerList';
COMMENT ON COLUMN content.npc_ai_trigger.trigger_index IS 'Rise: TriggerIndex';
COMMENT ON COLUMN content.npc_ai_trigger.actor_tag IS 'Rise: ActorTag';
COMMENT ON COLUMN content.npc_ai_trigger.behavior_to IS 'Rise: BehaviorTo; enum: Enum_BehaviorType';
COMMENT ON COLUMN content.npc_ai_trigger.distance IS 'Rise: Distance';
COMMENT ON COLUMN content.npc_ai_trigger.line_of_sight IS 'Rise: LineOfSight';
COMMENT ON COLUMN content.npc_ai_trigger.scan_type IS 'Rise: ScanType; enum: Enum_ScanType';
COMMENT ON COLUMN content.npc_ai_trigger.message_tag IS 'Rise: MessageTag; enum: Enum_MessageTag';

CREATE TABLE content.npc_agree_mode (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    turn_index smallint NOT NULL,
    mode_index smallint NOT NULL,
    is_debuff_agree_mode boolean NOT NULL,
    help_monster_id integer NOT NULL,
    health_threshold real NOT NULL,
    health_trigger_maximum_wait_seconds real NOT NULL,
    health_trigger_minimum_wait_seconds real NOT NULL,
    health_trigger_wait_seconds real NOT NULL,
    trigger_info smallint NOT NULL,
    maximum_trigger_count integer NOT NULL,
    minimum_health_threshold real NOT NULL,
    mode smallint NOT NULL,
    magic_id integer NOT NULL,
    random_maximum_player_attack integer NOT NULL,
    random_maximum_wait_seconds real NOT NULL,
    random_minimum_wait_seconds real NOT NULL,
    range_agree_distance real NOT NULL,
    range_agree_maximum_wait_seconds real NOT NULL,
    range_agree_minimum_wait_seconds real NOT NULL,
    range_agree_trigger_wait_seconds real NOT NULL,
    region_skill_count integer NOT NULL,
    send_notify boolean NOT NULL,
    trigger_radius real NOT NULL,
    trigger_wait_seconds real NOT NULL,
    wait_animation boolean NOT NULL,
    CONSTRAINT npc_agree_mode_pkey PRIMARY KEY (row_name, turn_index, mode_index)
);
COMMENT ON TABLE content.npc_agree_mode IS 'Rise: MonsterStructe.AgreeHpTurns.AgreeModeList; one row per agree mode';
COMMENT ON COLUMN content.npc_agree_mode.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_agree_mode.npc_id IS 'Rise: NpcId';
COMMENT ON COLUMN content.npc_agree_mode.turn_index IS 'Rise: TurnIndex';
COMMENT ON COLUMN content.npc_agree_mode.mode_index IS 'Rise: ModeIndex';
COMMENT ON COLUMN content.npc_agree_mode.is_debuff_agree_mode IS 'Rise: DeBuffAgreeMode';
COMMENT ON COLUMN content.npc_agree_mode.help_monster_id IS 'Rise: HelpMonsterID';
COMMENT ON COLUMN content.npc_agree_mode.health_threshold IS 'Rise: HpPercent';
COMMENT ON COLUMN content.npc_agree_mode.health_trigger_maximum_wait_seconds IS 'Rise: HpTringerMaxWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.health_trigger_minimum_wait_seconds IS 'Rise: HpTringerMinWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.health_trigger_wait_seconds IS 'Rise: HpTringerWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.trigger_info IS 'Rise: Info; enum: AgreeTringerInfo';
COMMENT ON COLUMN content.npc_agree_mode.maximum_trigger_count IS 'Rise: MaxTringerCount';
COMMENT ON COLUMN content.npc_agree_mode.minimum_health_threshold IS 'Rise: MinHpPercent';
COMMENT ON COLUMN content.npc_agree_mode.mode IS 'Rise: Mode; enum: AIAgreeModeAtack';
COMMENT ON COLUMN content.npc_agree_mode.magic_id IS 'Rise: ModeSkillId';
COMMENT ON COLUMN content.npc_agree_mode.random_maximum_player_attack IS 'Rise: RandomMaxPlayerAtack';
COMMENT ON COLUMN content.npc_agree_mode.random_maximum_wait_seconds IS 'Rise: RandomMaxWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.random_minimum_wait_seconds IS 'Rise: RandomMinWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.range_agree_distance IS 'Rise: RangeAgreeDistance';
COMMENT ON COLUMN content.npc_agree_mode.range_agree_maximum_wait_seconds IS 'Rise: RangeAgreeMaxWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.range_agree_minimum_wait_seconds IS 'Rise: RangeAgreeMinWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.range_agree_trigger_wait_seconds IS 'Rise: RangeAgreeTringerWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.region_skill_count IS 'Rise: RegionSkillCount';
COMMENT ON COLUMN content.npc_agree_mode.send_notify IS 'Rise: SendNotityf';
COMMENT ON COLUMN content.npc_agree_mode.trigger_radius IS 'Rise: TringerRadius';
COMMENT ON COLUMN content.npc_agree_mode.trigger_wait_seconds IS 'Rise: TringerWaitSeconds; unit: seconds';
COMMENT ON COLUMN content.npc_agree_mode.wait_animation IS 'Rise: WaitAnim';

CREATE TABLE content.npc_agree_spawn (
    row_name text NOT NULL,
    npc_id integer NOT NULL,
    turn_index smallint NOT NULL,
    mode_index smallint NOT NULL,
    spawn_index smallint NOT NULL,
    lifetime real NOT NULL,
    random_rate real NOT NULL,
    spawn_monster_count integer NOT NULL,
    spawn_npc_id integer NOT NULL,
    spawn_radius integer NOT NULL,
    wait_time real NOT NULL,
    CONSTRAINT npc_agree_spawn_pkey PRIMARY KEY (row_name, turn_index, mode_index, spawn_index)
);
COMMENT ON TABLE content.npc_agree_spawn IS 'Rise: AgreeModeList.SpawnAIList; one row per summoned helper';
COMMENT ON COLUMN content.npc_agree_spawn.row_name IS 'Rise: RowName';
COMMENT ON COLUMN content.npc_agree_spawn.npc_id IS 'Rise: NpcId';
COMMENT ON COLUMN content.npc_agree_spawn.turn_index IS 'Rise: TurnIndex';
COMMENT ON COLUMN content.npc_agree_spawn.mode_index IS 'Rise: ModeIndex';
COMMENT ON COLUMN content.npc_agree_spawn.spawn_index IS 'Rise: SpawnIndex';
COMMENT ON COLUMN content.npc_agree_spawn.lifetime IS 'Rise: Lifetime; unit: unresolved';
COMMENT ON COLUMN content.npc_agree_spawn.random_rate IS 'Rise: RandomPercent; unit: unresolved';
COMMENT ON COLUMN content.npc_agree_spawn.spawn_monster_count IS 'Rise: SpawnMonsterCount';
COMMENT ON COLUMN content.npc_agree_spawn.spawn_npc_id IS 'Rise: SpawnMonsterID';
COMMENT ON COLUMN content.npc_agree_spawn.spawn_radius IS 'Rise: SpawnRadius';
COMMENT ON COLUMN content.npc_agree_spawn.wait_time IS 'Rise: WaitTime; unit: unresolved';
ALTER TABLE content.npc_agree_spawn ADD CONSTRAINT npc_agree_spawn_spawn_npc_id_fkey FOREIGN KEY (spawn_npc_id) REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT;

CREATE TABLE content.npc_stat (
    npc_id integer NOT NULL,
    name text,
    picture_id integer,
    size real,
    weapon_1 integer,
    weapon_2 integer,
    npc_group smallint,
    act_type smallint,
    npc_type smallint,
    family_type smallint,
    npc_rank smallint,
    title smallint,
    selling_group integer,
    level integer,
    experience real,
    loyalty real,
    maximum_health integer,
    maximum_mana integer,
    attack integer,
    defense integer,
    hit_rate integer,
    evade_rate integer,
    damage integer,
    attack_delay real,
    speed real,
    speed_1 real,
    speed_2 real,
    speed_3 real,
    stand_time real,
    magic_1_id integer,
    magic_2_id integer,
    magic_3_id integer,
    fire_resistance integer,
    cold_resistance integer,
    lightning_resistance integer,
    magic_resistance integer,
    disease_resistance integer,
    poison_resistance integer,
    bulk real,
    search_range real,
    attack_range real,
    tracing_range real,
    money real,
    item integer,
    direct_attack smallint,
    magic_attack smallint,
    group_special smallint,
    summoned smallint,
    dagger_resistance integer,
    sword_resistance integer,
    axe_resistance integer,
    mace_resistance integer,
    spear_resistance integer,
    bow_resistance integer,
    jamadar_resistance integer,
    mage_magic_resistance integer,
    maximum_gold_drop_level integer,
    maximum_experience_drop_level integer,
    action_point integer,
    quest_task_up_type integer,
    CONSTRAINT npc_stat_pkey PRIMARY KEY (npc_id)
);
COMMENT ON TABLE content.npc_stat IS 'Rise: SDK NpcTable (server table); server values per NPC, never written by the import';
COMMENT ON COLUMN content.npc_stat.npc_id IS 'Rise: m_sSid';
COMMENT ON COLUMN content.npc_stat.name IS 'Rise: m_strName';
COMMENT ON COLUMN content.npc_stat.picture_id IS 'Rise: m_sPid';
COMMENT ON COLUMN content.npc_stat.size IS 'Rise: m_sSize';
COMMENT ON COLUMN content.npc_stat.weapon_1 IS 'Rise: m_iWeapon_1';
COMMENT ON COLUMN content.npc_stat.weapon_2 IS 'Rise: m_iWeapon_2';
COMMENT ON COLUMN content.npc_stat.npc_group IS 'Rise: m_byGroup';
COMMENT ON COLUMN content.npc_stat.act_type IS 'Rise: m_byActType';
COMMENT ON COLUMN content.npc_stat.npc_type IS 'Rise: m_tNpcType';
COMMENT ON COLUMN content.npc_stat.family_type IS 'Rise: m_byFamilyType';
COMMENT ON COLUMN content.npc_stat.npc_rank IS 'Rise: m_byRank';
COMMENT ON COLUMN content.npc_stat.title IS 'Rise: m_byTitle';
COMMENT ON COLUMN content.npc_stat.selling_group IS 'Rise: m_iSellingGroup';
COMMENT ON COLUMN content.npc_stat.level IS 'Rise: m_sLevel';
COMMENT ON COLUMN content.npc_stat.experience IS 'Rise: m_iExp';
COMMENT ON COLUMN content.npc_stat.loyalty IS 'Rise: m_iLoyalty';
COMMENT ON COLUMN content.npc_stat.maximum_health IS 'Rise: m_iMaxHP';
COMMENT ON COLUMN content.npc_stat.maximum_mana IS 'Rise: m_sMaxMP';
COMMENT ON COLUMN content.npc_stat.attack IS 'Rise: m_sAttack';
COMMENT ON COLUMN content.npc_stat.defense IS 'Rise: m_sDefense';
COMMENT ON COLUMN content.npc_stat.hit_rate IS 'Rise: m_sHitRate';
COMMENT ON COLUMN content.npc_stat.evade_rate IS 'Rise: m_sEvadeRate';
COMMENT ON COLUMN content.npc_stat.damage IS 'Rise: m_sDamage';
COMMENT ON COLUMN content.npc_stat.attack_delay IS 'Rise: m_sAttackDelay; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.speed IS 'Rise: m_sSpeed; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.speed_1 IS 'Rise: m_bySpeed_1; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.speed_2 IS 'Rise: m_bySpeed_2; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.speed_3 IS 'Rise: m_bySpeed_3; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.stand_time IS 'Rise: m_sStandTime; unit: unresolved';
COMMENT ON COLUMN content.npc_stat.magic_1_id IS 'Rise: m_iMagic1';
COMMENT ON COLUMN content.npc_stat.magic_2_id IS 'Rise: m_iMagic2';
COMMENT ON COLUMN content.npc_stat.magic_3_id IS 'Rise: m_iMagic3';
COMMENT ON COLUMN content.npc_stat.fire_resistance IS 'Rise: m_byFireR';
COMMENT ON COLUMN content.npc_stat.cold_resistance IS 'Rise: m_byColdR';
COMMENT ON COLUMN content.npc_stat.lightning_resistance IS 'Rise: m_byLightningR';
COMMENT ON COLUMN content.npc_stat.magic_resistance IS 'Rise: m_byMagicR';
COMMENT ON COLUMN content.npc_stat.disease_resistance IS 'Rise: m_byDiseaseR';
COMMENT ON COLUMN content.npc_stat.poison_resistance IS 'Rise: m_byPoisonR';
COMMENT ON COLUMN content.npc_stat.bulk IS 'Rise: m_fBulk';
COMMENT ON COLUMN content.npc_stat.search_range IS 'Rise: m_bySearchRange';
COMMENT ON COLUMN content.npc_stat.attack_range IS 'Rise: m_byAttackRange';
COMMENT ON COLUMN content.npc_stat.tracing_range IS 'Rise: m_byTracingRange';
COMMENT ON COLUMN content.npc_stat.money IS 'Rise: m_iMoney';
COMMENT ON COLUMN content.npc_stat.item IS 'Rise: m_iItem';
COMMENT ON COLUMN content.npc_stat.direct_attack IS 'Rise: m_byDirectAttack';
COMMENT ON COLUMN content.npc_stat.magic_attack IS 'Rise: m_byMagicAttack';
COMMENT ON COLUMN content.npc_stat.group_special IS 'Rise: m_byGroupSpecial';
COMMENT ON COLUMN content.npc_stat.summoned IS 'Rise: m_Summoned';
COMMENT ON COLUMN content.npc_stat.dagger_resistance IS 'Rise: m_sDaggerR';
COMMENT ON COLUMN content.npc_stat.sword_resistance IS 'Rise: m_sSwordR';
COMMENT ON COLUMN content.npc_stat.axe_resistance IS 'Rise: m_sAxeR';
COMMENT ON COLUMN content.npc_stat.mace_resistance IS 'Rise: m_sMaceR';
COMMENT ON COLUMN content.npc_stat.spear_resistance IS 'Rise: m_sSpearR';
COMMENT ON COLUMN content.npc_stat.bow_resistance IS 'Rise: m_sBowR';
COMMENT ON COLUMN content.npc_stat.jamadar_resistance IS 'Rise: m_sJamadarR';
COMMENT ON COLUMN content.npc_stat.mage_magic_resistance IS 'Rise: m_sMageMagicR';
COMMENT ON COLUMN content.npc_stat.maximum_gold_drop_level IS 'Rise: m_sMaxGoldDropLevel';
COMMENT ON COLUMN content.npc_stat.maximum_experience_drop_level IS 'Rise: m_sMaxXPDropLevel';
COMMENT ON COLUMN content.npc_stat.action_point IS 'Rise: m_sActionPoint';
COMMENT ON COLUMN content.npc_stat.quest_task_up_type IS 'Rise: m_sQuestTaskupType';

CREATE TABLE content.npc_stat_value_status (
    npc_id integer NOT NULL,
    column_name text NOT NULL,
    value_status text NOT NULL,
    value_basis text NOT NULL,
    recorded_at timestamptz NOT NULL,
    CONSTRAINT npc_stat_value_status_pkey PRIMARY KEY (npc_id, column_name)
);
COMMENT ON TABLE content.npc_stat_value_status IS 'server: new; status and evidence of each npc_stat value';
COMMENT ON COLUMN content.npc_stat_value_status.npc_id IS 'server: new';
COMMENT ON COLUMN content.npc_stat_value_status.column_name IS 'server: new';
COMMENT ON COLUMN content.npc_stat_value_status.value_status IS 'server: new';
COMMENT ON COLUMN content.npc_stat_value_status.value_basis IS 'server: new';
COMMENT ON COLUMN content.npc_stat_value_status.recorded_at IS 'server: new';
ALTER TABLE content.npc_stat_value_status ADD CONSTRAINT npc_stat_value_status_npc_id_fkey FOREIGN KEY (npc_id) REFERENCES content.npc_stat (npc_id) ON DELETE RESTRICT;

CREATE TABLE content.npc_server_template (
    npc_id integer NOT NULL,
    actor_class_path text NOT NULL,
    name text,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT npc_server_template_pkey PRIMARY KEY (npc_id)
);
COMMENT ON TABLE content.npc_server_template IS 'server: new; NPC ids that exist only on the server (level event spawners)';
COMMENT ON COLUMN content.npc_server_template.npc_id IS 'server: new';
COMMENT ON COLUMN content.npc_server_template.actor_class_path IS 'server: new';
COMMENT ON COLUMN content.npc_server_template.name IS 'server: new';
COMMENT ON COLUMN content.npc_server_template.row_status IS 'server: new';
COMMENT ON COLUMN content.npc_server_template.row_basis IS 'server: new';

CREATE TABLE content.deathmatch_character_data (
    deathmatch_preset_id integer NOT NULL,
    job_id integer NOT NULL,
    preset_name text NOT NULL,
    level integer NOT NULL,
    awake_level integer NOT NULL,
    skill_point_10 integer NOT NULL,
    skill_point_9 integer NOT NULL,
    skill_point_8 integer NOT NULL,
    skill_point_7 integer NOT NULL,
    skill_point_6 integer NOT NULL,
    skill_point_5 integer NOT NULL,
    skill_point_4 integer NOT NULL,
    skill_point_3 integer NOT NULL,
    skill_point_2 integer NOT NULL,
    skill_point_1 integer NOT NULL,
    skill_point_0 integer NOT NULL,
    charisma integer NOT NULL,
    intelligence integer NOT NULL,
    dexterity integer NOT NULL,
    stamina integer NOT NULL,
    strength integer NOT NULL,
    skill_bar_data text NOT NULL,
    inventory_slots text NOT NULL,
    equipment_slots text NOT NULL,
    bag_slots text NOT NULL,
    CONSTRAINT deathmatch_character_data_pkey PRIMARY KEY (deathmatch_preset_id, job_id, level)
);
COMMENT ON TABLE content.deathmatch_character_data IS 'Rise: DMCharacterData; one row per Deathmatch / Snow War preset character';
COMMENT ON COLUMN content.deathmatch_character_data.deathmatch_preset_id IS 'Rise: EventID';
COMMENT ON COLUMN content.deathmatch_character_data.job_id IS 'Rise: JobID';
COMMENT ON COLUMN content.deathmatch_character_data.preset_name IS 'Rise: Type';
COMMENT ON COLUMN content.deathmatch_character_data.level IS 'Rise: Level';
COMMENT ON COLUMN content.deathmatch_character_data.awake_level IS 'Rise: AwakeLevel';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_10 IS 'Rise: Skill_Point10';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_9 IS 'Rise: Skill_Point9';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_8 IS 'Rise: Skill_Point8';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_7 IS 'Rise: Skill_Point7';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_6 IS 'Rise: Skill_Point6';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_5 IS 'Rise: Skill_Point5';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_4 IS 'Rise: Skill_Point4';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_3 IS 'Rise: Skill_Point3';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_2 IS 'Rise: Skill_Point2';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_1 IS 'Rise: Skill_Point1';
COMMENT ON COLUMN content.deathmatch_character_data.skill_point_0 IS 'Rise: Skill_Point0';
COMMENT ON COLUMN content.deathmatch_character_data.charisma IS 'Rise: Cha';
COMMENT ON COLUMN content.deathmatch_character_data.intelligence IS 'Rise: Intel';
COMMENT ON COLUMN content.deathmatch_character_data.dexterity IS 'Rise: Dex';
COMMENT ON COLUMN content.deathmatch_character_data.stamina IS 'Rise: Sta';
COMMENT ON COLUMN content.deathmatch_character_data.strength IS 'Rise: Strong';
COMMENT ON COLUMN content.deathmatch_character_data.skill_bar_data IS 'Rise: SkillBarData';
COMMENT ON COLUMN content.deathmatch_character_data.inventory_slots IS 'Rise: InventorySlots';
COMMENT ON COLUMN content.deathmatch_character_data.equipment_slots IS 'Rise: EquipSlot';
COMMENT ON COLUMN content.deathmatch_character_data.bag_slots IS 'Rise: BagSlot';

CREATE TABLE content.zone_definition (
    zone_id integer NOT NULL,
    zone_name text NOT NULL,
    zone_packet_name text NOT NULL,
    room_type smallint NOT NULL,
    event_room_type smallint,
    dungeon_type smallint,
    zone_type smallint NOT NULL,
    zone_flags integer NOT NULL,
    tariff smallint NOT NULL,
    minimum_level smallint NOT NULL,
    maximum_level smallint NOT NULL,
    general_chat_id integer NOT NULL,
    trade_chat_id integer NOT NULL,
    loyalty_source bigint NOT NULL,
    loyalty_target bigint NOT NULL,
    is_pvp_coin_drop boolean NOT NULL,
    is_add_loyalty_monthly boolean NOT NULL,
    is_trade_other_nation boolean NOT NULL,
    is_trade_same_nation boolean NOT NULL,
    trade_player_merchant smallint NOT NULL,
    is_talk_other_nation boolean NOT NULL,
    is_talk_same_nation boolean NOT NULL,
    is_attack_same_nation boolean NOT NULL,
    is_attack_other_nation boolean NOT NULL,
    is_war_zone boolean NOT NULL,
    is_friendly_npc boolean NOT NULL,
    is_clan_update boolean NOT NULL,
    is_blink_enabled boolean NOT NULL,
    is_player_kill_zone boolean NOT NULL,
    is_player_kill_event_zone boolean NOT NULL,
    is_event_zone boolean NOT NULL,
    is_block_pawn boolean NOT NULL,
    main_zone_id integer,
    maximum_users integer NOT NULL,
    maximum_logins integer,
    premium_users_percent integer NOT NULL,
    zone_load integer NOT NULL,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT zone_definition_pkey PRIMARY KEY (zone_id)
);
COMMENT ON TABLE content.zone_definition IS 'Rise: ZoneInfo and ZoneNetWork; one row per main zone number';
COMMENT ON COLUMN content.zone_definition.zone_id IS 'Rise: m_nZoneNumber';
COMMENT ON COLUMN content.zone_definition.zone_name IS 'Rise: ZoneName';
COMMENT ON COLUMN content.zone_definition.zone_packet_name IS 'Rise: ZoneNamePacket';
COMMENT ON COLUMN content.zone_definition.room_type IS 'Rise: RoomType; enum: RoomType';
COMMENT ON COLUMN content.zone_definition.event_room_type IS 'Rise: EventRoomType; enum: EEVTRoomType';
COMMENT ON COLUMN content.zone_definition.dungeon_type IS 'Rise: DungeonType; enum: EDungeonType';
COMMENT ON COLUMN content.zone_definition.zone_type IS 'Rise: m_zoneType; enum: ZoneAbilityType';
COMMENT ON COLUMN content.zone_definition.zone_flags IS 'Rise: m_zoneFlags';
COMMENT ON COLUMN content.zone_definition.tariff IS 'Rise: m_byTariff; unit: unresolved';
COMMENT ON COLUMN content.zone_definition.minimum_level IS 'Rise: m_byMinLevel';
COMMENT ON COLUMN content.zone_definition.maximum_level IS 'Rise: m_byMaxLevel';
COMMENT ON COLUMN content.zone_definition.general_chat_id IS 'Rise: m_GenaralChatID';
COMMENT ON COLUMN content.zone_definition.trade_chat_id IS 'Rise: m_TradeChatIDChatID';
COMMENT ON COLUMN content.zone_definition.loyalty_source IS 'Rise: m_LoyaltySource';
COMMENT ON COLUMN content.zone_definition.loyalty_target IS 'Rise: m_LoyaltyTarget';
COMMENT ON COLUMN content.zone_definition.is_pvp_coin_drop IS 'Rise: m_PvpCoinDrop';
COMMENT ON COLUMN content.zone_definition.is_add_loyalty_monthly IS 'Rise: bIsAddLoyaltyMonthly';
COMMENT ON COLUMN content.zone_definition.is_trade_other_nation IS 'Rise: ZF_TradeOtherNation';
COMMENT ON COLUMN content.zone_definition.is_trade_same_nation IS 'Rise: ZF_TradeSameNation';
COMMENT ON COLUMN content.zone_definition.trade_player_merchant IS 'Rise: ZF_TradePlayerMercant';
COMMENT ON COLUMN content.zone_definition.is_talk_other_nation IS 'Rise: ZF_TalkOtherNation';
COMMENT ON COLUMN content.zone_definition.is_talk_same_nation IS 'Rise: ZF_TalkSameNation';
COMMENT ON COLUMN content.zone_definition.is_attack_same_nation IS 'Rise: ZF_AtackSameNation';
COMMENT ON COLUMN content.zone_definition.is_attack_other_nation IS 'Rise: ZF_AtackOtherNation';
COMMENT ON COLUMN content.zone_definition.is_war_zone IS 'Rise: ZF_WarZone';
COMMENT ON COLUMN content.zone_definition.is_friendly_npc IS 'Rise: ZF_FriendlyNpc';
COMMENT ON COLUMN content.zone_definition.is_clan_update IS 'Rise: ZF_ClanUpdate';
COMMENT ON COLUMN content.zone_definition.is_blink_enabled IS 'Rise: ZF_BlinkEnabled';
COMMENT ON COLUMN content.zone_definition.is_player_kill_zone IS 'Rise: ZF_PkZone';
COMMENT ON COLUMN content.zone_definition.is_player_kill_event_zone IS 'Rise: ZF_PkEventZone';
COMMENT ON COLUMN content.zone_definition.is_event_zone IS 'Rise: ZF_EventZone';
COMMENT ON COLUMN content.zone_definition.is_block_pawn IS 'Rise: ZF_BlockPawn';
COMMENT ON COLUMN content.zone_definition.main_zone_id IS 'Rise: MainZoneNumber';
COMMENT ON COLUMN content.zone_definition.maximum_users IS 'Rise: MaxUser';
COMMENT ON COLUMN content.zone_definition.maximum_logins IS 'Rise: MaxLogin';
COMMENT ON COLUMN content.zone_definition.premium_users_percent IS 'Rise: PremUsersPercent; unit: percent x 1';
COMMENT ON COLUMN content.zone_definition.zone_load IS 'Rise: IsZoneLoad';
COMMENT ON COLUMN content.zone_definition.row_status IS 'server: new';
COMMENT ON COLUMN content.zone_definition.row_basis IS 'server: new';

CREATE TABLE content.zone_map (
    zone_id integer NOT NULL,
    level_path text NOT NULL,
    map_name text,
    level_selection text NOT NULL,
    is_default boolean NOT NULL,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT zone_map_pkey PRIMARY KEY (zone_id, level_path)
);
COMMENT ON TABLE content.zone_map IS 'server: new; the levels a zone loads (level ChatArea zone numbers)';
COMMENT ON COLUMN content.zone_map.zone_id IS 'server: new';
COMMENT ON COLUMN content.zone_map.level_path IS 'server: new';
COMMENT ON COLUMN content.zone_map.map_name IS 'server: new';
COMMENT ON COLUMN content.zone_map.level_selection IS 'server: new';
COMMENT ON COLUMN content.zone_map.is_default IS 'server: new';
COMMENT ON COLUMN content.zone_map.row_status IS 'server: new';
COMMENT ON COLUMN content.zone_map.row_basis IS 'server: new';
ALTER TABLE content.zone_map ADD CONSTRAINT zone_map_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;
CREATE UNIQUE INDEX zone_map_zone_id_is_default_idx ON content.zone_map (zone_id) WHERE is_default;
CREATE INDEX zone_map_level_path_idx ON content.zone_map (level_path);

CREATE TABLE content.zone_channel_rule (
    zone_id integer NOT NULL,
    channel_id integer NOT NULL,
    is_row_enable boolean NOT NULL,
    is_crafting_disabled boolean NOT NULL,
    is_fishing_disabled boolean NOT NULL,
    is_all_drop_disabled boolean NOT NULL,
    is_item_drop_disabled boolean NOT NULL,
    is_gold_drop_disabled boolean NOT NULL,
    CONSTRAINT zone_channel_rule_pkey PRIMARY KEY (zone_id, channel_id)
);
COMMENT ON TABLE content.zone_channel_rule IS 'Rise: ChannelSpesificRulesData; rules per zone channel';
COMMENT ON COLUMN content.zone_channel_rule.zone_id IS 'Rise: m_nZoneNumber';
COMMENT ON COLUMN content.zone_channel_rule.channel_id IS 'Rise: ChannelId';
COMMENT ON COLUMN content.zone_channel_rule.is_row_enable IS 'Rise: IsRowEnable';
COMMENT ON COLUMN content.zone_channel_rule.is_crafting_disabled IS 'Rise: IsCraftingDisabled';
COMMENT ON COLUMN content.zone_channel_rule.is_fishing_disabled IS 'Rise: IsFishingDisabled';
COMMENT ON COLUMN content.zone_channel_rule.is_all_drop_disabled IS 'Rise: IsAllDropDisabled';
COMMENT ON COLUMN content.zone_channel_rule.is_item_drop_disabled IS 'Rise: IsItemDropDisabled';
COMMENT ON COLUMN content.zone_channel_rule.is_gold_drop_disabled IS 'Rise: IsGoldDropDisabled';
ALTER TABLE content.zone_channel_rule ADD CONSTRAINT zone_channel_rule_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

CREATE TABLE content.zone_requirement (
    zone_id integer NOT NULL,
    minimum_battle_point integer NOT NULL,
    maximum_battle_point integer NOT NULL,
    minimum_seasonal_battle_point integer NOT NULL,
    maximum_seasonal_battle_point integer NOT NULL,
    CONSTRAINT zone_requirement_pkey PRIMARY KEY (zone_id)
);
COMMENT ON TABLE content.zone_requirement IS 'Rise: ZoneRequirement; battle point limits per zone';
COMMENT ON COLUMN content.zone_requirement.zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.zone_requirement.minimum_battle_point IS 'Rise: MinBattlePoint';
COMMENT ON COLUMN content.zone_requirement.maximum_battle_point IS 'Rise: MaxBattlePoint';
COMMENT ON COLUMN content.zone_requirement.minimum_seasonal_battle_point IS 'Rise: MinSeasonalBattlePoint';
COMMENT ON COLUMN content.zone_requirement.maximum_seasonal_battle_point IS 'Rise: MaxSeasonalBattlePoint';
ALTER TABLE content.zone_requirement ADD CONSTRAINT zone_requirement_zone_id_fkey FOREIGN KEY (zone_id) REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

CREATE TABLE content.map_level_setting (
    level_name text NOT NULL,
    is_town_player boolean NOT NULL,
    is_teleport_skill boolean NOT NULL,
    is_weather_setting boolean NOT NULL,
    weather_season smallint NOT NULL,
    is_random_weather_season boolean NOT NULL,
    is_start_random_weather_a boolean NOT NULL,
    is_sky_setting boolean NOT NULL,
    is_reset_position boolean NOT NULL,
    is_mount_skill boolean NOT NULL,
    is_castle_defense_war_map boolean NOT NULL,
    is_skill_level_check boolean NOT NULL,
    is_always_spawn_town boolean NOT NULL,
    is_snow_war_skill boolean NOT NULL,
    is_roba_skill boolean NOT NULL,
    level_global_type smallint NOT NULL,
    CONSTRAINT map_level_setting_pkey PRIMARY KEY (level_name)
);
COMMENT ON TABLE content.map_level_setting IS 'Rise: MMODeveloperSettings.WorldGlobalSettings (DefaultGame.ini); one row per level';
COMMENT ON COLUMN content.map_level_setting.level_name IS 'Rise: WordName';
COMMENT ON COLUMN content.map_level_setting.is_town_player IS 'Rise: isTownPlayer';
COMMENT ON COLUMN content.map_level_setting.is_teleport_skill IS 'Rise: isTeleportSkill';
COMMENT ON COLUMN content.map_level_setting.is_weather_setting IS 'Rise: IsWeatherSetting';
COMMENT ON COLUMN content.map_level_setting.weather_season IS 'Rise: WeatherSezon';
COMMENT ON COLUMN content.map_level_setting.is_random_weather_season IS 'Rise: RandomWeatherSezon';
COMMENT ON COLUMN content.map_level_setting.is_start_random_weather_a IS 'Rise: StartRandomWeatherA';
COMMENT ON COLUMN content.map_level_setting.is_sky_setting IS 'Rise: IsSkySetting';
COMMENT ON COLUMN content.map_level_setting.is_reset_position IS 'Rise: IsResetPosition';
COMMENT ON COLUMN content.map_level_setting.is_mount_skill IS 'Rise: IsMountSkill';
COMMENT ON COLUMN content.map_level_setting.is_castle_defense_war_map IS 'Rise: IsCDWMap';
COMMENT ON COLUMN content.map_level_setting.is_skill_level_check IS 'Rise: IsSkillLevelCheck';
COMMENT ON COLUMN content.map_level_setting.is_always_spawn_town IS 'Rise: IsAlwaysSpawnTown';
COMMENT ON COLUMN content.map_level_setting.is_snow_war_skill IS 'Rise: IsSnowWarSkill';
COMMENT ON COLUMN content.map_level_setting.is_roba_skill IS 'Rise: IsRobaSkill';
COMMENT ON COLUMN content.map_level_setting.level_global_type IS 'Rise: LevelGlobalType; enum: ELevelGlobalType';

CREATE TABLE content.map_start_point (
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
    town_nation smallint NOT NULL,
    random_radius real NOT NULL,
    player_level_cap integer NOT NULL,
    is_zone_owner_area boolean NOT NULL,
    nation smallint NOT NULL,
    minimum_level integer NOT NULL,
    maximum_level integer NOT NULL,
    level_number integer NOT NULL,
    gate_name text NOT NULL,
    sphere_radius real NOT NULL,
    CONSTRAINT map_start_point_pkey PRIMARY KEY (level_path, actor_name)
);
COMMENT ON TABLE content.map_start_point IS 'Rise: PlayerTown_C (MMOPlayerStart) level actors; start, respawn and gate arrival points';
COMMENT ON COLUMN content.map_start_point.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_start_point.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_start_point.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_start_point.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_start_point.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_start_point.rotation_pitch IS 'Rise: Rotation.Pitch';
COMMENT ON COLUMN content.map_start_point.rotation_yaw IS 'Rise: Rotation.Yaw';
COMMENT ON COLUMN content.map_start_point.rotation_roll IS 'Rise: Rotation.Roll';
COMMENT ON COLUMN content.map_start_point.scale_x IS 'Rise: Scale3D.X';
COMMENT ON COLUMN content.map_start_point.scale_y IS 'Rise: Scale3D.Y';
COMMENT ON COLUMN content.map_start_point.scale_z IS 'Rise: Scale3D.Z';
COMMENT ON COLUMN content.map_start_point.town_nation IS 'Rise: TownNation; enum: Nation';
COMMENT ON COLUMN content.map_start_point.random_radius IS 'Rise: RandomRadius';
COMMENT ON COLUMN content.map_start_point.player_level_cap IS 'Rise: PlayerLevelCap';
COMMENT ON COLUMN content.map_start_point.is_zone_owner_area IS 'Rise: IsZoneOwnerArea';
COMMENT ON COLUMN content.map_start_point.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.map_start_point.minimum_level IS 'Rise: LvlMin';
COMMENT ON COLUMN content.map_start_point.maximum_level IS 'Rise: LvlMax';
COMMENT ON COLUMN content.map_start_point.level_number IS 'Rise: LevelNumber';
COMMENT ON COLUMN content.map_start_point.gate_name IS 'Rise: GateName';
COMMENT ON COLUMN content.map_start_point.sphere_radius IS 'Rise: Sphere.SphereRadius';
CREATE INDEX map_start_point_level_path_idx ON content.map_start_point (level_path);

CREATE TABLE content.map_gate (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    actor_class text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    rotation_pitch double precision NOT NULL,
    rotation_yaw double precision NOT NULL,
    rotation_roll double precision NOT NULL,
    scale_x double precision NOT NULL,
    scale_y double precision NOT NULL,
    scale_z double precision NOT NULL,
    gate_guid text NOT NULL,
    gate_location_name text NOT NULL,
    portal_name text NOT NULL,
    nation smallint NOT NULL,
    capsule_radius real NOT NULL,
    capsule_half_height real NOT NULL,
    click_distance real NOT NULL,
    CONSTRAINT map_gate_pkey PRIMARY KEY (level_path, actor_name)
);
COMMENT ON TABLE content.map_gate IS 'Rise: GateActor_* level actors; teleport gates';
COMMENT ON COLUMN content.map_gate.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gate.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gate.actor_class IS 'Rise: ActorClass';
COMMENT ON COLUMN content.map_gate.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_gate.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_gate.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_gate.rotation_pitch IS 'Rise: Rotation.Pitch';
COMMENT ON COLUMN content.map_gate.rotation_yaw IS 'Rise: Rotation.Yaw';
COMMENT ON COLUMN content.map_gate.rotation_roll IS 'Rise: Rotation.Roll';
COMMENT ON COLUMN content.map_gate.scale_x IS 'Rise: Scale3D.X';
COMMENT ON COLUMN content.map_gate.scale_y IS 'Rise: Scale3D.Y';
COMMENT ON COLUMN content.map_gate.scale_z IS 'Rise: Scale3D.Z';
COMMENT ON COLUMN content.map_gate.gate_guid IS 'Rise: GateGUID';
COMMENT ON COLUMN content.map_gate.gate_location_name IS 'Rise: GateLocationName';
COMMENT ON COLUMN content.map_gate.portal_name IS 'Rise: PortalName';
COMMENT ON COLUMN content.map_gate.nation IS 'Rise: Nation; enum: Nation';
COMMENT ON COLUMN content.map_gate.capsule_radius IS 'Rise: Capsule.CapsuleRadius';
COMMENT ON COLUMN content.map_gate.capsule_half_height IS 'Rise: Capsule.CapsuleHalfHeight';
COMMENT ON COLUMN content.map_gate.click_distance IS 'Rise: ClickDistance';
ALTER TABLE content.map_gate ADD CONSTRAINT map_gate_level_path_gate_guid_key UNIQUE (level_path, gate_guid);

CREATE TABLE content.map_gate_destination (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    list_index smallint NOT NULL,
    destination_name text NOT NULL,
    CONSTRAINT map_gate_destination_pkey PRIMARY KEY (level_path, actor_name, list_index)
);
COMMENT ON TABLE content.map_gate_destination IS 'Rise: GateActor_*.GateListName; one row per destination of a gate';
COMMENT ON COLUMN content.map_gate_destination.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_gate_destination.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_gate_destination.list_index IS 'Rise: GateListIndex';
COMMENT ON COLUMN content.map_gate_destination.destination_name IS 'Rise: GateListName';
ALTER TABLE content.map_gate_destination ADD CONSTRAINT map_gate_destination_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_gate (level_path, actor_name) ON DELETE RESTRICT;

CREATE TABLE content.map_region (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    actor_class text NOT NULL,
    location_x double precision NOT NULL,
    location_y double precision NOT NULL,
    location_z double precision NOT NULL,
    rotation_pitch double precision NOT NULL,
    rotation_yaw double precision NOT NULL,
    rotation_roll double precision NOT NULL,
    scale_x double precision NOT NULL,
    scale_y double precision NOT NULL,
    scale_z double precision NOT NULL,
    box_extent_x double precision,
    box_extent_y double precision,
    box_extent_z double precision,
    region_name text,
    is_fast_region boolean,
    region_info smallint,
    area_info_flag smallint,
    area_nation smallint,
    safe_nation smallint,
    is_team_safe boolean,
    team_id integer,
    safe_team integer,
    is_attack_disabled boolean,
    is_teleport_base boolean,
    quest_area_type smallint,
    area_in_message text,
    area_out_message text,
    protean_base_point_name text,
    lunaskar_base_point_name text,
    protean_base_radius real,
    lunaskar_base_radius real,
    room_number integer,
    CONSTRAINT map_region_pkey PRIMARY KEY (level_path, actor_name)
);
COMMENT ON TABLE content.map_region IS 'Rise: region level actors (Region_C, SafeTown_Base_C, RegionAreaEvent_C, special areas); one row per area';
COMMENT ON COLUMN content.map_region.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_region.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_region.actor_class IS 'Rise: ActorClass';
COMMENT ON COLUMN content.map_region.location_x IS 'Rise: Location.X';
COMMENT ON COLUMN content.map_region.location_y IS 'Rise: Location.Y';
COMMENT ON COLUMN content.map_region.location_z IS 'Rise: Location.Z';
COMMENT ON COLUMN content.map_region.rotation_pitch IS 'Rise: Rotation.Pitch';
COMMENT ON COLUMN content.map_region.rotation_yaw IS 'Rise: Rotation.Yaw';
COMMENT ON COLUMN content.map_region.rotation_roll IS 'Rise: Rotation.Roll';
COMMENT ON COLUMN content.map_region.scale_x IS 'Rise: Scale3D.X';
COMMENT ON COLUMN content.map_region.scale_y IS 'Rise: Scale3D.Y';
COMMENT ON COLUMN content.map_region.scale_z IS 'Rise: Scale3D.Z';
COMMENT ON COLUMN content.map_region.box_extent_x IS 'Rise: BoxExtent.X';
COMMENT ON COLUMN content.map_region.box_extent_y IS 'Rise: BoxExtent.Y';
COMMENT ON COLUMN content.map_region.box_extent_z IS 'Rise: BoxExtent.Z';
COMMENT ON COLUMN content.map_region.region_name IS 'Rise: RegionName';
COMMENT ON COLUMN content.map_region.is_fast_region IS 'Rise: isFastRegion';
COMMENT ON COLUMN content.map_region.region_info IS 'Rise: RegionInfo; enum: SpecialRegionInfo';
COMMENT ON COLUMN content.map_region.area_info_flag IS 'Rise: AreaInfoFlag; enum: SpecialAreaInfo';
COMMENT ON COLUMN content.map_region.area_nation IS 'Rise: AreaNation; enum: Nation';
COMMENT ON COLUMN content.map_region.safe_nation IS 'Rise: SafeNation; enum: Nation';
COMMENT ON COLUMN content.map_region.is_team_safe IS 'Rise: TeamSafe';
COMMENT ON COLUMN content.map_region.team_id IS 'Rise: TeamId';
COMMENT ON COLUMN content.map_region.safe_team IS 'Rise: SafeTeam';
COMMENT ON COLUMN content.map_region.is_attack_disabled IS 'Rise: AttackDisabled';
COMMENT ON COLUMN content.map_region.is_teleport_base IS 'Rise: TeleportBase';
COMMENT ON COLUMN content.map_region.quest_area_type IS 'Rise: QuestAreaType; enum: EQuestAreaType';
COMMENT ON COLUMN content.map_region.area_in_message IS 'Rise: AreaInMessage';
COMMENT ON COLUMN content.map_region.area_out_message IS 'Rise: AreaOutMessage';
COMMENT ON COLUMN content.map_region.protean_base_point_name IS 'Rise: ProteanBasePoint';
COMMENT ON COLUMN content.map_region.lunaskar_base_point_name IS 'Rise: LunaskarBasePoint';
COMMENT ON COLUMN content.map_region.protean_base_radius IS 'Rise: ProteanBaseRadius';
COMMENT ON COLUMN content.map_region.lunaskar_base_radius IS 'Rise: LunaskarBaseRadius';
COMMENT ON COLUMN content.map_region.room_number IS 'Rise: RoomNumber';
CREATE INDEX map_region_level_path_idx ON content.map_region (level_path);

CREATE TABLE content.map_region_point (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    curve text NOT NULL,
    point_index smallint NOT NULL,
    input_key real NOT NULL,
    interpolation_mode smallint NOT NULL,
    value_x double precision NOT NULL,
    value_y double precision NOT NULL,
    value_z double precision NOT NULL,
    value_w double precision,
    arrive_tangent_x double precision NOT NULL,
    arrive_tangent_y double precision NOT NULL,
    arrive_tangent_z double precision NOT NULL,
    leave_tangent_x double precision NOT NULL,
    leave_tangent_y double precision NOT NULL,
    leave_tangent_z double precision NOT NULL,
    arrive_tangent_w double precision,
    leave_tangent_w double precision,
    CONSTRAINT map_region_point_pkey PRIMARY KEY (level_path, actor_name, curve, point_index)
);
COMMENT ON TABLE content.map_region_point IS 'Rise: SplineCurves (Position, Rotation, Scale) of the region splines; one row per curve point';
COMMENT ON COLUMN content.map_region_point.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_region_point.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_region_point.curve IS 'Rise: Curve';
COMMENT ON COLUMN content.map_region_point.point_index IS 'Rise: PointIndex';
COMMENT ON COLUMN content.map_region_point.input_key IS 'Rise: InVal';
COMMENT ON COLUMN content.map_region_point.interpolation_mode IS 'Rise: InterpMode; enum: EInterpCurveMode';
COMMENT ON COLUMN content.map_region_point.value_x IS 'Rise: OutVal.X';
COMMENT ON COLUMN content.map_region_point.value_y IS 'Rise: OutVal.Y';
COMMENT ON COLUMN content.map_region_point.value_z IS 'Rise: OutVal.Z';
COMMENT ON COLUMN content.map_region_point.value_w IS 'Rise: OutVal.W';
COMMENT ON COLUMN content.map_region_point.arrive_tangent_x IS 'Rise: ArriveTangent.X';
COMMENT ON COLUMN content.map_region_point.arrive_tangent_y IS 'Rise: ArriveTangent.Y';
COMMENT ON COLUMN content.map_region_point.arrive_tangent_z IS 'Rise: ArriveTangent.Z';
COMMENT ON COLUMN content.map_region_point.leave_tangent_x IS 'Rise: LeaveTangent.X';
COMMENT ON COLUMN content.map_region_point.leave_tangent_y IS 'Rise: LeaveTangent.Y';
COMMENT ON COLUMN content.map_region_point.leave_tangent_z IS 'Rise: LeaveTangent.Z';
COMMENT ON COLUMN content.map_region_point.arrive_tangent_w IS 'Rise: ArriveTangent.W';
COMMENT ON COLUMN content.map_region_point.leave_tangent_w IS 'Rise: LeaveTangent.W';
ALTER TABLE content.map_region_point ADD CONSTRAINT map_region_point_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_region (level_path, actor_name) ON DELETE RESTRICT;

CREATE TABLE content.map_region_skill_rule (
    level_path text NOT NULL,
    actor_name text NOT NULL,
    rule_list text NOT NULL,
    class_list text NOT NULL,
    list_index smallint NOT NULL,
    magic_id integer NOT NULL,
    CONSTRAINT map_region_skill_rule_pkey PRIMARY KEY (level_path, actor_name, rule_list, class_list, list_index)
);
COMMENT ON TABLE content.map_region_skill_rule IS 'Rise: SpecialSkillArea.BlockedSkillList / EnabledSkillList; one row per listed skill';
COMMENT ON COLUMN content.map_region_skill_rule.level_path IS 'Rise: LevelPath';
COMMENT ON COLUMN content.map_region_skill_rule.actor_name IS 'Rise: ActorName';
COMMENT ON COLUMN content.map_region_skill_rule.rule_list IS 'Rise: RuleList';
COMMENT ON COLUMN content.map_region_skill_rule.class_list IS 'Rise: ClassList';
COMMENT ON COLUMN content.map_region_skill_rule.list_index IS 'Rise: ListIndex';
COMMENT ON COLUMN content.map_region_skill_rule.magic_id IS 'Rise: MagicId';
ALTER TABLE content.map_region_skill_rule ADD CONSTRAINT map_region_skill_rule_level_path_actor_name_fkey FOREIGN KEY (level_path, actor_name) REFERENCES content.map_region (level_path, actor_name) ON DELETE RESTRICT;
ALTER TABLE content.map_region_skill_rule ADD CONSTRAINT map_region_skill_rule_magic_id_fkey FOREIGN KEY (magic_id) REFERENCES content.magic (magic_id) ON DELETE RESTRICT;
-- Seed: zone_definition.md section 7 (30 rows). Rule values: the wire (TCP 0x35) for 7000, 2000, 6000;
-- otherwise the level ChatArea defaults (Zone Info, ZoneNetwork); row_basis names the source of each row.
INSERT INTO content.zone_definition (zone_id, zone_name, zone_packet_name, room_type, event_room_type, dungeon_type, zone_type, zone_flags, tariff, minimum_level, maximum_level, general_chat_id, trade_chat_id, loyalty_source, loyalty_target, is_pvp_coin_drop, is_add_loyalty_monthly, is_trade_other_nation, is_trade_same_nation, trade_player_merchant, is_talk_other_nation, is_talk_same_nation, is_attack_same_nation, is_attack_other_nation, is_war_zone, is_friendly_npc, is_clan_update, is_blink_enabled, is_player_kill_zone, is_player_kill_event_zone, is_event_zone, is_block_pawn, main_zone_id, maximum_users, maximum_logins, premium_users_percent, zone_load, row_status, row_basis) VALUES
    (7000, 'Dorion', 'New_Dorion', 5, NULL, NULL, 0, 0, 10, 1, 85, 7000, 7000, 50, -50, false, false, false, true, 1, false, false, false, false, false, false, false, true, false, false, false, false, -1, 1000, 1000, 100, 1, 'observed', 'wire 0x35, NMT_Welcome; gate table; level. Rules: TCP 0x35 ZONE_INFO of the Dorion capture (TCP 27000, "Dorion 1"); network values (inferred, not on the wire): level L_Dorion ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (2000, 'Lunaskar Kingdom', 'Map_Luferson', 5, NULL, NULL, 0, 0, 10, 1, 85, 2000, 2000, 0, 0, false, false, false, true, 1, false, false, false, false, false, false, false, true, false, false, false, true, 0, 1000, 0, 100, 1, 'observed', 'wire at TCP 22000; gate table; level. Rules: TCP 0x35 ZONE_INFO of the proxy capture at TCP 22000 ("Lunaskar Kingdom 1"); network values (inferred, not on the wire): level L_LunaskarKingdom ChatArea ZoneNetwork; room: inferred: no event room actor in the levels'),
    (6000, 'Death Valley', 'Death_Valley', 5, NULL, NULL, 0, 0, 10, 1, 85, 6000, 6000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, false, true, false, false, true, 0, 1000, 0, 100, 1, 'observed', 'wire at TCP 26000; gate table; levels; RANK_REWARDS. Rules: TCP 0x35 ZONE_INFO of the proxy capture at TCP 26000 ("Death Valley 1"); network values (inferred, not on the wire): level L_DeathValleyClassic ChatArea ZoneNetwork; room: inferred: no event room actor in the levels'),
    (1000, 'Protean Kingdom', 'Map_Elmorad', 5, NULL, NULL, 0, 0, 10, 1, 83, 1000, 1000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'verified', 'gate table; level; QUEST. Rules: level L_ProteanKingdom ChatArea Zone Info; network values (inferred, not on the wire): level L_ProteanKingdom ChatArea ZoneNetwork; room: inferred: no event room actor in the levels'),
    (5000, 'Narungard', 'Narungard_Map', 5, NULL, NULL, 0, 0, 10, 1, 83, 5000, 5000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'verified', 'gate table; level. Rules: level L_Narungard ChatArea Zone Info; network values (inferred, not on the wire): level L_Narungard ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (19000, 'Narun Tower', 'AbysAna', 5, NULL, NULL, 0, 0, 10, 1, 83, 19000, 19000, 0, 0, false, false, false, true, 1, false, false, false, false, false, false, false, false, false, false, false, false, 0, 1000, 0, 100, 1, 'verified', 'gate table; level; QUEST. Rules: level L_NarunTower ChatArea Zone Info; network values (inferred, not on the wire): level L_NarunTower ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (3500, 'Arden Valley', 'L_ArdenValley', 5, NULL, NULL, 0, 0, 10, 1, 83, 22, 22, 50, -50, true, false, false, true, 1, false, true, false, true, false, false, false, false, true, false, false, false, -1, 1000, 1000, 100, 1, 'verified', 'gate table; level ZoneInfo. Rules: level L_ArdenValley ChatArea Zone Info; network values (inferred, not on the wire): level L_ArdenValley ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (7500, 'Sevenfold', 'L_SevenFold', 5, NULL, NULL, 0, 0, 10, 1, 85, 0, 0, 0, 0, false, false, false, true, 1, false, true, false, false, false, false, false, true, false, false, false, false, -1, 1000, 1000, 100, 1, 'verified', 'all 47 spawner slots ZoneID 7500; quest NeedZones (14d); its ZoneNetwork says port 4500 (stale). Rules: level L_SevenFold ChatArea Zone Info; network values (inferred, not on the wire): level L_SevenFold ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (8000, 'Clan Boss', 'clan_boss', 4, NULL, 2, 0, 0, 10, 1, 85, 8000, 8000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, 0, 1000, 0, 100, 1, 'verified', 'DungeonsInfoDT; level. Rules: level L_ClanBoss ChatArea Zone Info; network values (inferred, not on the wire): level L_ClanBoss ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT clan players 50'),
    (9000, 'Kaleb''s Dungeon', 'Kaleb_Dungeon', 4, NULL, 1, 0, 0, 10, 1, 85, 9000, 9000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, -1, 1000, 1000, 100, 1, 'verified', 'DungeonsInfoDT; level. Rules: level L_KalebDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_KalebDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT group players 8'),
    (8500, 'Svaland', 'Svaland', 4, NULL, 0, 0, 0, 10, 1, 85, 8500, 8500, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, -1, 1000, 1000, 100, 1, 'verified', 'DungeonsInfoDT; level. Rules: level L_Svaland ChatArea Zone Info; network values (inferred, not on the wire): level L_Svaland ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT solo players 1'),
    (2500, 'Titan''s Arena', 'L_ClanBoss_5v5', 4, NULL, 2, 1, 0, 10, 1, 83, 2500, 2500, 0, 0, false, false, false, false, 1, false, false, true, true, true, false, false, false, true, false, false, false, -1, 1000, 1000, 100, 1, 'verified', 'DungeonsInfoDT; level. Rules: level L_ClanBoss_5v5 ChatArea Zone Info; network values (inferred, not on the wire): level L_ClanBoss_5v5 ChatArea ZoneNetwork; room: inferred: DungeonsInfoDT row (clan players 5); no event room actor in the level'),
    (16500, 'Arachne''s Den', 'L_LavaDungeon', 4, NULL, 0, 0, 0, 10, 1, 83, 16500, 16500, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'verified', 'DungeonsInfoDT; level ZoneInfo. Rules: level L_LavaDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_LavaDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT solo players 1'),
    (17500, 'Abandoners Cave', 'L_AbondenersCaveDungeon', 4, NULL, 0, 0, 0, 10, 1, 83, 17500, 17500, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'verified', 'DungeonsInfoDT; level ZoneInfo. Rules: level L_AbondenersCaveDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_AbondenersCaveDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT solo players 1'),
    (17000, 'Darkness Cavern', 'Swamp Dungeon', 4, NULL, 0, 0, 0, 10, 1, 83, 17000, 17000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, 0, 1000, 0, 100, 1, 'verified', 'DungeonsInfoDT; level ZoneInfo. Rules: level L_SwampDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_SwampDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT solo players 1'),
    (3000, 'Hagard or Haddar (conflict)', 'Eslant_Human', 5, NULL, NULL, 0, 0, 10, 1, 83, 3000, 3000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'guessed', 'level ZoneInfo + spawners: Hagard; gate table + PlayerTown LevelNumber: Haddar. Rules: level L_HagardCastle ChatArea Zone Info; network values (inferred, not on the wire): level L_HagardCastle ChatArea ZoneNetwork; room: inferred: no event room actor in the levels'),
    (4000, 'Haddar or Hagard (conflict)', 'Eslant_Karuss', 5, NULL, NULL, 0, 0, 10, 1, 83, 4000, 4000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'guessed', 'level ZoneInfo + spawners: Haddar; gate table + PlayerTown LevelNumber: Hagard. Rules: level L_HaddarLighlands ChatArea Zone Info; network values (inferred, not on the wire): level L_HaddarLighlands ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (10000, 'Crystal Fortress', 'Crystal_Fortress', 0, 4, NULL, 0, 0, 10, 1, 70, 0, 0, 0, 0, false, false, false, true, 1, false, false, false, true, false, false, false, false, true, false, true, false, 0, 1000, 0, 100, 1, 'guessed', 'level ZoneInfo (its ZoneNetwork says 8000). Rules: level L_CrystalFortress ChatArea Zone Info; network values (inferred, not on the wire): level L_CrystalFortress ChatArea ZoneNetwork; room: inferred: event level: EEVTRoomType::CrystalFortress by name'),
    (11000, 'Mount Race', 'Mount_Run', 0, 2, NULL, 0, 0, 10, 1, 70, 0, 0, 8, -8, false, false, false, false, 0, false, false, false, true, false, false, false, false, true, true, true, false, 0, 1000, 0, 100, 1, 'guessed', 'level ZoneInfo. Rules: level L_MountRace ChatArea Zone Info; network values (inferred, not on the wire): level L_MountRace ChatArea ZoneNetwork; room: inferred: event level: EEVTRoomType::MountRace by name'),
    (12000, 'Chateau Of Malignant', 'Chateau_Of_Malignant', 0, 5, NULL, 0, 0, 10, 1, 85, 12000, 12000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, -1, 1000, 1000, 100, 1, 'guessed', 'level. Rules: level L_InfernoTemple ChatArea Zone Info; network values (inferred, not on the wire): level L_InfernoTemple ChatArea ZoneNetwork; room: inferred: event level: EEVTRoomType::InfernoTemple by name'),
    (13000, 'PartyArena', 'Pvp_BigArena_Party', 2, NULL, NULL, 0, 0, 10, 1, 70, 0, 0, 0, 0, false, false, false, false, 1, false, false, false, true, false, false, false, false, true, false, false, true, -1, 1000, 1000, 100, 1, 'guessed', 'level. Rules: level L_8v8Arena ChatArea Zone Info; network values (inferred, not on the wire): level L_8v8Arena ChatArea ZoneNetwork; room: inferred: EventRoom_Bp_C RoomType PartyvsParty'),
    (5500, 'Exile Island', 'Jail_Island', 5, NULL, NULL, 0, 0, 10, 1, 86, 22, 22, 50, -50, true, false, false, true, 1, false, true, false, true, false, false, false, false, true, false, false, false, -1, 1000, 1000, 100, 1, 'guessed', 'level ZoneInfo. Rules: level L_JailIsland ChatArea Zone Info; network values (inferred, not on the wire): level L_JailIsland ChatArea ZoneNetwork; room: inferred: no event room actor in the level'),
    (16000, 'MonsterStone3', 'Bdv_Zone3', 4, NULL, NULL, 0, 0, 10, 1, 83, 16000, 16000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'guessed', 'level. Rules: level L_SoloDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_SoloDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; not in DungeonsInfoDT, so no dungeon type'),
    (18000, 'DeathMatch', 'DeathMatch', 0, NULL, NULL, 0, 0, 10, 1, 85, 18000, 18000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, -1, 1000, 1000, 100, 1, 'guessed', 'levels; DeathMatch MapPort 18000 (14h). Rules: level L_DeathMatch ChatArea Zone Info; network values (inferred, not on the wire): level L_DeathMatch ChatArea ZoneNetwork; room: inferred: event levels; the event picks EEVTRoomType::Deathmatch or SnowballWar, so no single event room type'),
    (15000, 'Land of Despair', 'Bdv_MapV001', 4, NULL, 0, 0, 0, 10, 1, 83, 0, 0, 0, 0, false, false, false, true, 1, false, false, false, false, false, false, false, false, false, false, false, false, 0, 0, 0, 0, 0, 'guessed', 'DungeonsInfoDT only. Rules: ChatArea_Base_C class default Zone Info (no level found); network values (inferred, not on the wire): ChatArea_Base_C class default ZoneNetwork (no level found); room: inferred: DungeonsInfoDT row (solo players 1)'),
    (-1, 'Blood Valley', 'blood_Valley_Rain_2', 0, 3, NULL, 0, 0, 10, 1, 83, 8000, 8000, 50, -50, true, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, 0, 1000, 1000, 100, 1, 'guessed', 'level says 8000 = Clan Boss. Rules: level L_BloodValley ChatArea Zone Info; network values (inferred, not on the wire): level L_BloodValley ChatArea ZoneNetwork; room: inferred: event level: EEVTRoomType::BloodValley by name'),
    (-2, 'Mage Tournament', 'Mage_tournement_map', 2, NULL, NULL, 0, 0, 10, 1, 85, 8500, 8500, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, true, -1, 1000, 1000, 100, 1, 'guessed', 'level says 8500 = Svaland. Rules: level L_MageTournement ChatArea Zone Info; network values (inferred, not on the wire): level L_MageTournement ChatArea ZoneNetwork; room: inferred: EventRoom_MageTournement_C RoomType PartyvsParty'),
    (-3, 'Dark Valley War', '', 5, NULL, NULL, 0, 0, 10, 50, 85, 0, 0, 0, 0, false, false, false, true, 1, false, false, false, false, false, false, false, false, false, false, false, false, 0, 0, 0, 0, 0, 'guessed', 'gate table says 17000 = Darkness Cavern. Rules: ChatArea_Base_C class default Zone Info (no level found); levels 50..85 from DT_TeleportGateInfoDB DarkValleyWAR; network values (inferred, not on the wire): ChatArea_Base_C class default ZoneNetwork (no level found); room: inferred: no level found'),
    (-4, 'Castle Defence War', 'Narungard_Map', 0, 1, NULL, 0, 0, 10, 1, 83, 5000, 5000, 50, -50, false, true, false, true, 1, false, false, false, true, false, false, false, true, true, false, false, false, 0, 1000, 0, 100, 1, 'guessed', 'level is a copy of Narungard (5000). Rules: level L_CastleDefenceWar ChatArea Zone Info; network values (inferred, not on the wire): level L_CastleDefenceWar ChatArea ZoneNetwork; room: inferred: event level: EEVTRoomType::CastleDefenseWar by name'),
    (-5, 'Dragon''s Lair', 'Dungeon_Final', 4, NULL, 1, 0, 0, 10, 1, 83, 9000, 9000, 0, 0, false, false, true, true, 1, true, false, false, false, false, true, false, false, false, false, false, false, 0, 1000, 1000, 100, 1, 'guessed', 'DungeonsInfoDT 15500, level says 9000 = Kaleb. Rules: level L_ClanDungeon ChatArea Zone Info; network values (inferred, not on the wire): level L_ClanDungeon ChatArea ZoneNetwork; room: inferred: EventRoom_Dungeon_C RoomType Dungeon; DungeonsInfoDT 15500 group players 8');

-- Seed: zone_map.md (34 rows, the 34 levels with a ChatArea). is_default only where the zone has one level
-- (level_selection only); candidate and event levels have no default until observed (zone_map.md section 5).
INSERT INTO content.zone_map (zone_id, level_path, map_name, level_selection, is_default, row_status, row_basis) VALUES
    (7000, '/Game/Maps/Dorion/L_Dorion', 'Dorion', 'only', true, 'observed', 'level ChatArea Zone Info says 7000; world map Dorion; level_selection only; NMT_Welcome LevelName in the Dorion capture'),
    (2000, '/Game/Maps/LunaskarKingdom/L_LunaskarKingdom', 'LunaskarKingdom', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 2000; world map LunaskarKingdom; level_selection candidate'),
    (2000, '/Game/Maps/LunaskarKingdomNew/L_LunaskarKingdomNew', NULL, 'candidate', false, 'guessed', 'level ChatArea Zone Info says 2000; no world map for this level; level_selection candidate'),
    (6000, '/Game/Maps/L_DeathValleyClassic', 'DeathValleyClassic', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 6000; world map DeathValleyClassic; level_selection candidate'),
    (6000, '/Game/Maps/DeathValley/L_IsleOfConquest_Revize', 'IsleOfConquest_Revize', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 6000; world map IsleOfConquest_Revize; level_selection candidate'),
    (6000, '/Game/Maps/ArdenValley/L_65LVLMap', '65LVLMap', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 6000; world map 65LVLMap; level_selection candidate'),
    (1000, '/Game/Maps/ProteanKingdom/L_ProteanKingdom', 'ProteanKingdomNew', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 1000; world map ProteanKingdomNew; level_selection candidate'),
    (1000, '/Game/Maps/REMAKE/ProteanKingdom/L_ProteanKingdomNew', NULL, 'candidate', false, 'guessed', 'level ChatArea Zone Info says 1000; no world map for this level; level_selection candidate'),
    (5000, '/Game/Maps/Narungard/L_Narungard', 'Narungard', 'only', true, 'verified', 'level ChatArea Zone Info says 5000; world map Narungard; level_selection only'),
    (19000, '/Game/Maps/NarunTower/L_NarunTower', NULL, 'only', true, 'verified', 'level ChatArea Zone Info says 19000; 20 world maps for this level (NarunTower_Kat1..), none is the level map; level_selection only'),
    (3500, '/Game/Maps/ArdenValley/L_ArdenValley', 'ArdenValley', 'only', true, 'verified', 'level ChatArea Zone Info says 3500; world map ArdenValley; level_selection only'),
    (7500, '/Game/Maps/SevenFold/L_SevenFold', 'SevenFold', 'only', true, 'verified', 'level ChatArea Zone Info says -1; zone 7500: all 47 spawner slots ZoneID 7500; quest NeedZones (14d); its ZoneNetwork says port 4500 (stale) (zone-ids.md section 3); world map SevenFold; level_selection only'),
    (8000, '/Game/Maps/ClanBoss/L_ClanBoss', 'ClanBoss', 'only', true, 'verified', 'level ChatArea Zone Info says 8000; world map ClanBoss; level_selection only'),
    (9000, '/Game/Maps/KalebDungeon/L_KalebDungeon', 'KalebDungeon', 'only', true, 'verified', 'level ChatArea Zone Info says 9000; world map KalebDungeon; level_selection only'),
    (8500, '/Game/Maps/Svaland/L_Svaland', 'Svaland', 'only', true, 'verified', 'level ChatArea Zone Info says 8500; world map Svaland; level_selection only'),
    (2500, '/Game/Maps/ClanBoss5v5/L_ClanBoss_5v5', 'ClanBoss_5v5', 'only', true, 'verified', 'level ChatArea Zone Info says 2500; world map ClanBoss_5v5; level_selection only'),
    (16500, '/Game/Maps/LavaDungeon/L_LavaDungeon', 'LavaDungeon', 'only', true, 'verified', 'level ChatArea Zone Info says 16500; world map LavaDungeon; level_selection only'),
    (17500, '/Game/Maps/AbondenersCave/MAP/L_AbondenersCaveDungeon', 'AbondenersCaveDungeon', 'only', true, 'verified', 'level ChatArea Zone Info says 17500; world map AbondenersCaveDungeon; level_selection only'),
    (17000, '/Game/Maps/SwampDungeon/L_SwampDungeon', 'SwampDungeon', 'only', true, 'verified', 'level ChatArea Zone Info says 17000; world map SwampDungeon; level_selection only'),
    (3000, '/Game/Maps/HagardCastle/L_HagardCastle', 'HagardCastle', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 3000; world map HagardCastle; level_selection candidate'),
    (3000, '/Game/Maps/REMAKE/HaddarHagard/L_HagardCastleNew', NULL, 'candidate', false, 'guessed', 'level ChatArea Zone Info says 3000; no world map for this level; level_selection candidate'),
    (4000, '/Game/Maps/HaddarLighlands/L_HaddarLighlands', 'HaddarLighlands', 'candidate', false, 'guessed', 'level ChatArea Zone Info says 4000; world map HaddarLighlands; level_selection candidate'),
    (10000, '/Game/Maps/CrystalFortress/L_CrystalFortress', 'CrystalFortress', 'only', true, 'guessed', 'level ChatArea Zone Info says 10000; world map CrystalFortress; level_selection only'),
    (11000, '/Game/Maps/MountRace/L_MountRace', 'MountRace', 'only', true, 'guessed', 'level ChatArea Zone Info says 11000; world map MountRace; level_selection only'),
    (12000, '/Game/Maps/Inferno/L_InfernoTemple', 'InfernoTemple', 'only', true, 'guessed', 'level ChatArea Zone Info says 12000; world map InfernoTemple; level_selection only'),
    (13000, '/Game/Maps/8v8/L_8v8Arena', '8v8Arena', 'only', true, 'guessed', 'level ChatArea Zone Info says 13000; world map 8v8Arena; level_selection only'),
    (5500, '/Game/Maps/JailIsland/L_JailIsland', NULL, 'only', true, 'guessed', 'level ChatArea Zone Info says 5500; no world map for this level; level_selection only'),
    (16000, '/Game/Maps/L_SoloDungeon', 'SoloDungeon', 'only', true, 'guessed', 'level ChatArea Zone Info says 16000; world map SoloDungeon; level_selection only'),
    (18000, '/Game/Maps/Deathmatch/MAP/L_DeathMatch', 'DeathMatch', 'event', false, 'guessed', 'level ChatArea Zone Info says 18000; world map DeathMatch; level_selection event'),
    (18000, '/Game/Maps/Deathmatch/MAP/L_SnowBall', 'SnowBall', 'event', false, 'guessed', 'level ChatArea Zone Info says 18000; world map SnowBall; level_selection event'),
    (-1, '/Game/Maps/BloodValley/L_BloodValley', 'BloodValley', 'only', true, 'guessed', 'level ChatArea Zone Info says 8000; zone -1: level says 8000 = Clan Boss (zone-ids.md section 3); world map BloodValley; level_selection only'),
    (-2, '/Game/Maps/Deathmatch/MAP/L_MageTournement', 'MageTournement', 'only', true, 'guessed', 'level ChatArea Zone Info says 8500; zone -2: level says 8500 = Svaland (zone-ids.md section 3); world map MageTournement; level_selection only'),
    (-4, '/Game/Maps/CastleDefenceWar/L_CastleDefenceWar', 'CastleDefenceWar', 'only', true, 'guessed', 'level ChatArea Zone Info says 5000; zone -4: level is a copy of Narungard (5000) (zone-ids.md section 3); world map CastleDefenceWar; level_selection only'),
    (-5, '/Game/Maps/ClanDungeon/L_ClanDungeon', 'ClanDungeon', 'only', true, 'guessed', 'level ChatArea Zone Info says 9000; zone -5: DungeonsInfoDT 15500, level says 9000 = Kaleb (zone-ids.md section 3); world map ClanDungeon; level_selection only');

-- Seed: npc_server_template.md (10 ids of the level event spawners, disjoint from content.npc_template).
INSERT INTO content.npc_server_template (npc_id, actor_class_path, name, row_status, row_basis) VALUES
    (4311, '/Game/MMO/AI/Buyuk_Kristal.Buyuk_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4311 in L_8v8Arena, L_CrystalFortress, L_KalebDungeon, L_MageTournement (5 spawners); ObjeType 0 = BuyukKristal in 4; ObjeType 2 (TeamAKristal) in 1 spawner(s); class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (4312, '/Game/MMO/AI/ATeam_Kristal.ATeam_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4312 in L_CrystalFortress, L_InfernoTemple, L_MageTournement (5 spawners); ObjeType 2 = TeamAKristal in 5; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (4313, '/Game/MMO/AI/BTeam_Kristal.BTeam_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4313 in L_CrystalFortress, L_InfernoTemple, L_MageTournement (5 spawners); ObjeType 3 = TeamBKristal in 5; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (4321, '/Game/MMO/AI/Buyuk_Kristal.Buyuk_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4321 in L_BloodValley (1 spawners); ObjeType 0 = BuyukKristal in 1; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (4322, '/Game/MMO/AI/BTeam_Kristal.BTeam_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4322 in L_BloodValley (1 spawners); ObjeType 3 = TeamBKristal in 1; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (4323, '/Game/MMO/AI/ATeam_Kristal.ATeam_Kristal_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 4323 in L_BloodValley (1 spawners); ObjeType 2 = TeamAKristal in 1; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (100010, '/Game/MMO/AI/AIAteamEventKule.AIAteamEventKule_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 100010 in L_CrystalFortress (2 spawners); ObjeType 4 = TeamAKule in 2; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (100011, '/Game/MMO/AI/AIBteamEventKule.AIBteamEventKule_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 100011 in L_CrystalFortress (2 spawners); ObjeType 5 = TeamBKule in 2; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (100110, '/Game/MMO/AI/AIAteamEventKule.AIAteamEventKule_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 100110 in L_CrystalFortress (4 spawners); ObjeType 4 = TeamAKule in 4; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)'),
    (100111, '/Game/MMO/AI/AIBteamEventKule.AIBteamEventKule_C', NULL, 'guessed', 'EvennRoomActorSpawner_C.SpawnSId 100111 in L_CrystalFortress (4 spawners); ObjeType 5 = TeamBKule in 4; class by the EventObjeType display name matched to the classes the spawner Blueprint imports (the spawn graph is not decoded)');

-- ==== archived 0007_economy.sql ====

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

-- ==== archived 0008_events_spawns.sql ====

-- Group 14h (events, schedules, spawns), content tables: docs/data/tables/{spawn_group,spawn_point,
-- spawn_point_entry,spawn_point_location,zone_spawn_group,event_definition,event_schedule,event_stage,
-- event_spawn,event_completion_reward}.md and docs/data/event-spawn-model.md. Approved 2026-12-07 (K64, K69).
-- Kind server_owned: no rows here. The spawn tables and the time-boss and hour-window events are filled by the
-- seed command `level_spawner` (spawn_point.md section 7, not built yet); the event and room rewards once their
-- events exist (event_completion_reward.md); the calendar schedules from 14g content.event_calendar (decision 6).
-- Foreign keys to tables of groups that are not merged when this was written are not created here (ruling
-- P64; added by the final cross-group migration, which also updates group_14h/schema.rs):
--   zone_spawn_group (zone_id, level_path) -> content.zone_map (zone_id, level_path)   (14f)
--   event_definition.zone_id                -> content.zone_definition (zone_id)       (14f)
--   event_schedule.zone_id                  -> content.zone_definition (zone_id)       (14f)
-- all ON DELETE RESTRICT. Booleans default to false, is_enabled to true (table documents section 3).

CREATE TABLE content.spawn_group (
    spawn_group_code text NOT NULL,
    level_path text NOT NULL,
    description text NOT NULL,
    channel_number smallint,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_group_pkey PRIMARY KEY (spawn_group_code),
    CONSTRAINT spawn_group_spawn_group_code_level_path_key UNIQUE (spawn_group_code, level_path),
    CONSTRAINT spawn_group_channel_number_check CHECK (channel_number IS NULL OR channel_number >= 1),
    CONSTRAINT spawn_group_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_group_level_path_idx ON content.spawn_group (level_path);
COMMENT ON TABLE content.spawn_group IS 'server: new; named set of spawn points in one level that zones and events switch on and off (K64)';
COMMENT ON COLUMN content.spawn_group.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.spawn_group.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_group.description IS 'server: new';
COMMENT ON COLUMN content.spawn_group.channel_number IS 'server: new';
COMMENT ON COLUMN content.spawn_group.is_enabled IS 'server: new';
COMMENT ON COLUMN content.spawn_group.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_group.row_basis IS 'server: new';

CREATE TABLE content.spawn_point (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    spawn_group_code text NOT NULL,
    spawner_class text NOT NULL,
    slot_name text,
    map_label text,
    slot_zone_id integer,
    position_x real NOT NULL,
    position_y real NOT NULL,
    position_z real NOT NULL,
    yaw real,
    radius double precision,
    is_enabled boolean NOT NULL DEFAULT true,
    is_map_npc boolean NOT NULL DEFAULT false,
    hide_on_world_map boolean NOT NULL DEFAULT false,
    is_final_boss boolean NOT NULL DEFAULT false,
    is_dungeon boolean NOT NULL DEFAULT false,
    is_swamp_monster boolean NOT NULL DEFAULT false,
    parameters jsonb NOT NULL,
    source_reference text,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_pkey PRIMARY KEY (level_path, slot_object_name),
    CONSTRAINT spawn_point_spawn_group_code_level_path_fkey FOREIGN KEY (spawn_group_code, level_path) REFERENCES content.spawn_group (spawn_group_code, level_path) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_source_reference_key UNIQUE (source_reference),
    CONSTRAINT spawn_point_radius_check CHECK (radius IS NULL OR radius > 0),
    CONSTRAINT spawn_point_parameters_check CHECK (jsonb_typeof(parameters) = 'object'),
    CONSTRAINT spawn_point_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_point_spawn_group_code_idx ON content.spawn_point (spawn_group_code);
COMMENT ON TABLE content.spawn_point IS 'Rise: level spawner actors (SpawnMosterSlotInfo) and placed towers; seeded by level_spawner (K64)';
COMMENT ON COLUMN content.spawn_point.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point.slot_object_name IS 'Rise: SlotObjeName';
COMMENT ON COLUMN content.spawn_point.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.spawn_point.spawner_class IS 'server: new';
COMMENT ON COLUMN content.spawn_point.slot_name IS 'Rise: SlotName';
COMMENT ON COLUMN content.spawn_point.map_label IS 'Rise: MapName';
COMMENT ON COLUMN content.spawn_point.slot_zone_id IS 'Rise: ZoneID';
COMMENT ON COLUMN content.spawn_point.position_x IS 'Rise: PosX';
COMMENT ON COLUMN content.spawn_point.position_y IS 'Rise: PosY';
COMMENT ON COLUMN content.spawn_point.position_z IS 'Rise: PosZ';
COMMENT ON COLUMN content.spawn_point.yaw IS 'server: new';
COMMENT ON COLUMN content.spawn_point.radius IS 'Rise: Radius';
COMMENT ON COLUMN content.spawn_point.is_enabled IS 'Rise: EnableSlot';
COMMENT ON COLUMN content.spawn_point.is_map_npc IS 'Rise: Map Npc';
COMMENT ON COLUMN content.spawn_point.hide_on_world_map IS 'Rise: BigMapHide';
COMMENT ON COLUMN content.spawn_point.is_final_boss IS 'Rise: IsFinalBoss';
COMMENT ON COLUMN content.spawn_point.is_dungeon IS 'Rise: Is Dungeon';
COMMENT ON COLUMN content.spawn_point.is_swamp_monster IS 'Rise: IsSwampMonster';
COMMENT ON COLUMN content.spawn_point.parameters IS 'server: new';
COMMENT ON COLUMN content.spawn_point.source_reference IS 'server: new';
COMMENT ON COLUMN content.spawn_point.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point.row_basis IS 'server: new';

CREATE TABLE content.spawn_point_entry (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    entry_number smallint NOT NULL,
    npc_id integer NOT NULL,
    count integer NOT NULL,
    difficulty smallint,
    respawn_time_seconds real,
    maximum_respawn_time_seconds real,
    disappear_time_seconds real,
    announce_spawn boolean NOT NULL DEFAULT false,
    announce_death boolean NOT NULL DEFAULT false,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_entry_pkey PRIMARY KEY (level_path, slot_object_name, entry_number),
    CONSTRAINT spawn_point_entry_level_path_fkey FOREIGN KEY (level_path, slot_object_name) REFERENCES content.spawn_point (level_path, slot_object_name) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_entry_count_check CHECK (count >= 1),
    CONSTRAINT spawn_point_entry_time_check CHECK ((respawn_time_seconds IS NULL OR respawn_time_seconds >= 0) AND (maximum_respawn_time_seconds IS NULL OR maximum_respawn_time_seconds >= 0) AND (disappear_time_seconds IS NULL OR disappear_time_seconds >= 0)),
    CONSTRAINT spawn_point_entry_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX spawn_point_entry_npc_id_idx ON content.spawn_point_entry (npc_id);
COMMENT ON TABLE content.spawn_point_entry IS 'Rise: SlotAIInfo (SIDSlotAIList) and SpawnMosterSlotInfo: what a spawn point spawns, how many and when';
COMMENT ON COLUMN content.spawn_point_entry.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.slot_object_name IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.entry_number IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.npc_id IS 'Rise: SSid';
COMMENT ON COLUMN content.spawn_point_entry.count IS 'Rise: Count';
COMMENT ON COLUMN content.spawn_point_entry.difficulty IS 'server: new; enum: EDungeonDifficulty';
COMMENT ON COLUMN content.spawn_point_entry.respawn_time_seconds IS 'Rise: RegTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.maximum_respawn_time_seconds IS 'Rise: MaxRegTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.disappear_time_seconds IS 'Rise: DisappearTime; unit: seconds';
COMMENT ON COLUMN content.spawn_point_entry.announce_spawn IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.announce_death IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point_entry.row_basis IS 'server: new';

CREATE TABLE content.spawn_point_location (
    level_path text NOT NULL,
    slot_object_name text NOT NULL,
    location_number smallint NOT NULL,
    position_x real NOT NULL,
    position_y real NOT NULL,
    position_z real NOT NULL,
    radius double precision NOT NULL,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT spawn_point_location_pkey PRIMARY KEY (level_path, slot_object_name, location_number),
    CONSTRAINT spawn_point_location_level_path_fkey FOREIGN KEY (level_path, slot_object_name) REFERENCES content.spawn_point (level_path, slot_object_name) ON DELETE RESTRICT,
    CONSTRAINT spawn_point_location_radius_check CHECK (radius >= 0),
    CONSTRAINT spawn_point_location_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.spawn_point_location IS 'Rise: bossPoint_C actors referenced by pointList (BossPointLocation): random positions of a spawn point';
COMMENT ON COLUMN content.spawn_point_location.level_path IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.slot_object_name IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.location_number IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_x IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_y IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.position_z IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.radius IS 'Rise: Radius';
COMMENT ON COLUMN content.spawn_point_location.row_status IS 'server: new';
COMMENT ON COLUMN content.spawn_point_location.row_basis IS 'server: new';

CREATE TABLE content.zone_spawn_group (
    zone_id integer NOT NULL,
    spawn_group_code text NOT NULL,
    level_path text NOT NULL,
    channel_number smallint,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT zone_spawn_group_pkey PRIMARY KEY (zone_id, spawn_group_code),
    CONSTRAINT zone_spawn_group_spawn_group_code_level_path_fkey FOREIGN KEY (spawn_group_code, level_path) REFERENCES content.spawn_group (spawn_group_code, level_path) ON DELETE RESTRICT,
    CONSTRAINT zone_spawn_group_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX zone_spawn_group_spawn_group_code_idx ON content.zone_spawn_group (spawn_group_code);
COMMENT ON TABLE content.zone_spawn_group IS 'server: new; spawn groups a zone level spawns by default';
COMMENT ON COLUMN content.zone_spawn_group.zone_id IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.level_path IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.channel_number IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.row_status IS 'server: new';
COMMENT ON COLUMN content.zone_spawn_group.row_basis IS 'server: new';

CREATE TABLE content.event_definition (
    event_id integer NOT NULL,
    code text NOT NULL,
    name text NOT NULL,
    module text NOT NULL,
    room_type smallint,
    zone_id integer,
    run_mode text NOT NULL,
    minimum_level integer,
    maximum_level integer,
    minimum_battle_point integer,
    duration_minutes integer,
    preparation_minutes integer,
    pause_minutes integer,
    winning_score integer,
    priority smallint NOT NULL,
    exclusive_group text,
    rule_override jsonb NOT NULL,
    configuration jsonb NOT NULL,
    configuration_version smallint NOT NULL,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_definition_pkey PRIMARY KEY (event_id),
    CONSTRAINT event_definition_code_key UNIQUE (code),
    CONSTRAINT event_definition_run_mode_check CHECK (run_mode IN ('attach', 'instance')),
    CONSTRAINT event_definition_level_check CHECK (minimum_level IS NULL OR maximum_level IS NULL OR minimum_level <= maximum_level),
    CONSTRAINT event_definition_minute_check CHECK ((duration_minutes IS NULL OR duration_minutes > 0) AND (preparation_minutes IS NULL OR preparation_minutes >= 0) AND (pause_minutes IS NULL OR pause_minutes >= 0) AND (minimum_battle_point IS NULL OR minimum_battle_point >= 0)),
    CONSTRAINT event_definition_json_check CHECK (jsonb_typeof(configuration) = 'object' AND jsonb_typeof(rule_override) = 'object'),
    CONSTRAINT event_definition_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_definition IS 'Rise: SDK NativeEVTRoomBase, MMOEventRoom, BeaconEventInfo; one event kind';
COMMENT ON COLUMN content.event_definition.event_id IS 'Rise: EventId';
COMMENT ON COLUMN content.event_definition.code IS 'server: new';
COMMENT ON COLUMN content.event_definition.name IS 'Rise: EventName';
COMMENT ON COLUMN content.event_definition.module IS 'server: new';
COMMENT ON COLUMN content.event_definition.room_type IS 'Rise: EventRoomType; enum: EEVTRoomType';
COMMENT ON COLUMN content.event_definition.zone_id IS 'Rise: MainZoneId';
COMMENT ON COLUMN content.event_definition.run_mode IS 'server: new';
COMMENT ON COLUMN content.event_definition.minimum_level IS 'Rise: RegisterMinLevel';
COMMENT ON COLUMN content.event_definition.maximum_level IS 'Rise: RegisterMaxLevel';
COMMENT ON COLUMN content.event_definition.minimum_battle_point IS 'Rise: MinBattlePoint';
COMMENT ON COLUMN content.event_definition.duration_minutes IS 'Rise: EventDurationMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.preparation_minutes IS 'Rise: EventPrepareMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.pause_minutes IS 'Rise: EventPauseMinute; unit: minutes';
COMMENT ON COLUMN content.event_definition.winning_score IS 'Rise: WinningScore';
COMMENT ON COLUMN content.event_definition.priority IS 'server: new';
COMMENT ON COLUMN content.event_definition.exclusive_group IS 'server: new';
COMMENT ON COLUMN content.event_definition.rule_override IS 'server: new';
COMMENT ON COLUMN content.event_definition.configuration IS 'server: new';
COMMENT ON COLUMN content.event_definition.configuration_version IS 'server: new';
COMMENT ON COLUMN content.event_definition.is_enabled IS 'Rise: IsDisabled';
COMMENT ON COLUMN content.event_definition.row_status IS 'server: new';
COMMENT ON COLUMN content.event_definition.row_basis IS 'server: new';

CREATE TABLE content.event_schedule (
    event_id integer NOT NULL,
    schedule_number smallint NOT NULL,
    kind text NOT NULL,
    weekday_mask smallint,
    start_minute_of_day smallint,
    end_minute_of_day smallint,
    start_at timestamptz,
    interval_minutes integer,
    interval_maximum_minutes integer,
    random_delay_maximum_minutes integer,
    duration_minutes integer,
    valid_from timestamptz,
    valid_until timestamptz,
    registration_lead_minutes integer,
    announcement_minutes_before_start jsonb,
    zone_id integer,
    channel_scope text NOT NULL,
    channel_number smallint,
    missed_start text NOT NULL,
    missed_grace_minutes integer,
    is_enabled boolean NOT NULL DEFAULT true,
    calendar_event_key text,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_schedule_pkey PRIMARY KEY (event_id, schedule_number),
    CONSTRAINT event_schedule_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_schedule_kind_check CHECK (CASE kind
        WHEN 'weekly' THEN weekday_mask IS NOT NULL AND start_minute_of_day IS NOT NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'daily' THEN weekday_mask IS NULL AND start_minute_of_day IS NOT NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'once' THEN weekday_mask IS NULL AND start_minute_of_day IS NULL AND end_minute_of_day IS NULL AND start_at IS NOT NULL AND interval_minutes IS NULL AND interval_maximum_minutes IS NULL
        WHEN 'interval' THEN weekday_mask IS NULL AND start_minute_of_day IS NULL AND end_minute_of_day IS NULL AND start_at IS NULL AND interval_minutes IS NOT NULL AND valid_from IS NOT NULL
        WHEN 'window' THEN weekday_mask IS NULL AND start_at IS NULL AND (NOT is_enabled OR (start_minute_of_day IS NOT NULL AND end_minute_of_day IS NOT NULL AND interval_minutes IS NOT NULL))
        ELSE false END),
    CONSTRAINT event_schedule_minute_check CHECK ((start_minute_of_day IS NULL OR start_minute_of_day BETWEEN 0 AND 1439) AND (end_minute_of_day IS NULL OR end_minute_of_day BETWEEN 0 AND 1439)),
    CONSTRAINT event_schedule_weekday_mask_check CHECK (weekday_mask IS NULL OR weekday_mask BETWEEN 1 AND 127),
    CONSTRAINT event_schedule_validity_check CHECK (valid_until IS NULL OR valid_from IS NULL OR valid_until > valid_from),
    CONSTRAINT event_schedule_interval_check CHECK ((interval_minutes IS NULL OR interval_minutes > 0) AND (interval_maximum_minutes IS NULL OR (interval_minutes IS NOT NULL AND interval_maximum_minutes >= interval_minutes))),
    CONSTRAINT event_schedule_missed_check CHECK (missed_start IN ('skip', 'run_late', 'run_if_within') AND (missed_start <> 'run_if_within' OR (missed_grace_minutes IS NOT NULL AND missed_grace_minutes > 0))),
    CONSTRAINT event_schedule_channel_check CHECK (channel_scope IN ('all', 'main', 'one') AND (channel_scope = 'one') = (channel_number IS NOT NULL)),
    CONSTRAINT event_schedule_announce_check CHECK (announcement_minutes_before_start IS NULL OR jsonb_typeof(announcement_minutes_before_start) = 'array'),
    CONSTRAINT event_schedule_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX event_schedule_zone_id_idx ON content.event_schedule (zone_id);
COMMENT ON TABLE content.event_schedule IS 'Rise: DT_EventCalender (EventDay, EventHour, EventMinute), BeaconEventInfo; when an event runs, local time in event_time_zone (K64)';
COMMENT ON COLUMN content.event_schedule.event_id IS 'server: new';
COMMENT ON COLUMN content.event_schedule.schedule_number IS 'server: new';
COMMENT ON COLUMN content.event_schedule.kind IS 'server: new';
COMMENT ON COLUMN content.event_schedule.weekday_mask IS 'Rise: EventDay';
COMMENT ON COLUMN content.event_schedule.start_minute_of_day IS 'Rise: EventHour, EventMinute';
COMMENT ON COLUMN content.event_schedule.end_minute_of_day IS 'server: new';
COMMENT ON COLUMN content.event_schedule.start_at IS 'server: new';
COMMENT ON COLUMN content.event_schedule.interval_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.interval_maximum_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.random_delay_maximum_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.duration_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.valid_from IS 'server: new';
COMMENT ON COLUMN content.event_schedule.valid_until IS 'server: new';
COMMENT ON COLUMN content.event_schedule.registration_lead_minutes IS 'Rise: RegisterStartTime; unit: minutes';
COMMENT ON COLUMN content.event_schedule.announcement_minutes_before_start IS 'server: new';
COMMENT ON COLUMN content.event_schedule.zone_id IS 'server: new';
COMMENT ON COLUMN content.event_schedule.channel_scope IS 'server: new';
COMMENT ON COLUMN content.event_schedule.channel_number IS 'server: new';
COMMENT ON COLUMN content.event_schedule.missed_start IS 'server: new';
COMMENT ON COLUMN content.event_schedule.missed_grace_minutes IS 'server: new; unit: minutes';
COMMENT ON COLUMN content.event_schedule.is_enabled IS 'server: new';
COMMENT ON COLUMN content.event_schedule.calendar_event_key IS 'server: new';
COMMENT ON COLUMN content.event_schedule.row_status IS 'server: new';
COMMENT ON COLUMN content.event_schedule.row_basis IS 'server: new';

CREATE TABLE content.event_stage (
    event_id integer NOT NULL,
    stage_number smallint NOT NULL,
    name text NOT NULL,
    advance_rule text NOT NULL,
    advance_value integer,
    duration_seconds integer,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_stage_pkey PRIMARY KEY (event_id, stage_number),
    CONSTRAINT event_stage_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_stage_rule_check CHECK (advance_rule IN ('time', 'kill_all', 'score', 'script', 'manual') AND (advance_rule <> 'time' OR (duration_seconds IS NOT NULL AND duration_seconds > 0)) AND (advance_rule <> 'score' OR (advance_value IS NOT NULL AND advance_value > 0))),
    CONSTRAINT event_stage_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_stage IS 'server: new; phases and waves inside an event';
COMMENT ON COLUMN content.event_stage.event_id IS 'server: new';
COMMENT ON COLUMN content.event_stage.stage_number IS 'server: new';
COMMENT ON COLUMN content.event_stage.name IS 'server: new';
COMMENT ON COLUMN content.event_stage.advance_rule IS 'server: new';
COMMENT ON COLUMN content.event_stage.advance_value IS 'server: new';
COMMENT ON COLUMN content.event_stage.duration_seconds IS 'server: new; unit: seconds';
COMMENT ON COLUMN content.event_stage.row_status IS 'server: new';
COMMENT ON COLUMN content.event_stage.row_basis IS 'server: new';

CREATE TABLE content.event_spawn (
    event_id integer NOT NULL,
    spawn_group_code text NOT NULL,
    action text NOT NULL,
    stage_from smallint,
    stage_to smallint,
    despawn_on_end boolean NOT NULL DEFAULT false,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_spawn_pkey PRIMARY KEY (event_id, spawn_group_code),
    CONSTRAINT event_spawn_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_spawn_group_code_fkey FOREIGN KEY (spawn_group_code) REFERENCES content.spawn_group (spawn_group_code) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_stage_from_fkey FOREIGN KEY (event_id, stage_from) REFERENCES content.event_stage (event_id, stage_number) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_stage_to_fkey FOREIGN KEY (event_id, stage_to) REFERENCES content.event_stage (event_id, stage_number) ON DELETE RESTRICT,
    CONSTRAINT event_spawn_action_check CHECK (action IN ('add', 'suppress')),
    CONSTRAINT event_spawn_stage_check CHECK (stage_to IS NULL OR stage_from IS NULL OR stage_to >= stage_from),
    CONSTRAINT event_spawn_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
CREATE INDEX event_spawn_spawn_group_code_idx ON content.event_spawn (spawn_group_code);
COMMENT ON TABLE content.event_spawn IS 'server: new; spawn groups an event adds or suppresses while it runs';
COMMENT ON COLUMN content.event_spawn.event_id IS 'server: new';
COMMENT ON COLUMN content.event_spawn.spawn_group_code IS 'server: new';
COMMENT ON COLUMN content.event_spawn.action IS 'server: new';
COMMENT ON COLUMN content.event_spawn.stage_from IS 'server: new';
COMMENT ON COLUMN content.event_spawn.stage_to IS 'server: new';
COMMENT ON COLUMN content.event_spawn.despawn_on_end IS 'server: new';
COMMENT ON COLUMN content.event_spawn.row_status IS 'server: new';
COMMENT ON COLUMN content.event_spawn.row_basis IS 'server: new';

CREATE TABLE content.event_completion_reward (
    event_id integer NOT NULL,
    reward_number smallint NOT NULL,
    result text NOT NULL,
    gift_group smallint,
    difficulty smallint,
    minimum_gear_score integer,
    maximum_gear_score integer,
    minimum_rank smallint,
    maximum_rank smallint,
    item_id integer NOT NULL,
    amount integer NOT NULL,
    duration integer NOT NULL,
    remaining_rental_time integer NOT NULL,
    expiration_time integer NOT NULL,
    flag smallint NOT NULL,
    drop_rate integer,
    rune_details jsonb,
    is_enabled boolean NOT NULL DEFAULT true,
    row_status text NOT NULL,
    row_basis text NOT NULL,
    CONSTRAINT event_completion_reward_pkey PRIMARY KEY (event_id, reward_number),
    CONSTRAINT event_completion_reward_event_id_fkey FOREIGN KEY (event_id) REFERENCES content.event_definition (event_id) ON DELETE RESTRICT,
    CONSTRAINT event_completion_reward_item_id_fkey FOREIGN KEY (item_id) REFERENCES content.item (item_id) ON DELETE RESTRICT,
    CONSTRAINT event_completion_reward_result_check CHECK (result IN ('any', 'win', 'lose', 'draw')),
    CONSTRAINT event_completion_reward_kind_check CHECK ((result <> 'any')::integer + (minimum_rank IS NOT NULL)::integer + (drop_rate IS NOT NULL)::integer = 1),
    CONSTRAINT event_completion_reward_rank_check CHECK ((minimum_rank IS NULL) = (maximum_rank IS NULL) AND (minimum_rank IS NULL OR (minimum_rank >= 1 AND maximum_rank >= minimum_rank))),
    CONSTRAINT event_completion_reward_bracket_check CHECK ((gift_group IS NULL OR gift_group BETWEEN 1 AND 5) AND (result <> 'any' OR (gift_group IS NULL AND difficulty IS NULL AND minimum_gear_score IS NULL AND maximum_gear_score IS NULL)) AND (minimum_gear_score IS NULL OR maximum_gear_score IS NULL OR maximum_gear_score >= minimum_gear_score)),
    CONSTRAINT event_completion_reward_amount_check CHECK (amount >= 1 AND (drop_rate IS NULL OR drop_rate >= 0)),
    CONSTRAINT event_completion_reward_row_status_check CHECK (row_status IN ('verified', 'observed', 'guessed') AND row_basis <> '')
);
COMMENT ON TABLE content.event_completion_reward IS 'Rise: EVENTGIFT_MANAGER and the EventRoom_* gift arrays; every non-calendar event and room reward (K64, K69)';
COMMENT ON COLUMN content.event_completion_reward.event_id IS 'Rise: EventID';
COMMENT ON COLUMN content.event_completion_reward.reward_number IS 'Rise: ID';
COMMENT ON COLUMN content.event_completion_reward.result IS 'Rise: GiftType';
COMMENT ON COLUMN content.event_completion_reward.gift_group IS 'Rise: GiftType';
COMMENT ON COLUMN content.event_completion_reward.difficulty IS 'Rise: Level; enum: EDungeonDifficulty';
COMMENT ON COLUMN content.event_completion_reward.minimum_gear_score IS 'Rise: GearScore.LowerBound';
COMMENT ON COLUMN content.event_completion_reward.maximum_gear_score IS 'Rise: GearScore.UpperBound';
COMMENT ON COLUMN content.event_completion_reward.minimum_rank IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.maximum_rank IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.item_id IS 'Rise: ItemNum';
COMMENT ON COLUMN content.event_completion_reward.amount IS 'Rise: Count';
COMMENT ON COLUMN content.event_completion_reward.duration IS 'Rise: Duration; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.remaining_rental_time IS 'Rise: RemainingRentalTime; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.expiration_time IS 'Rise: ExpirationTime';
COMMENT ON COLUMN content.event_completion_reward.flag IS 'Rise: Flag; enum: ItemFlag';
COMMENT ON COLUMN content.event_completion_reward.drop_rate IS 'Rise: Droprate; unit: unresolved';
COMMENT ON COLUMN content.event_completion_reward.rune_details IS 'Rise: RuneDetails';
COMMENT ON COLUMN content.event_completion_reward.is_enabled IS 'Rise: Status';
COMMENT ON COLUMN content.event_completion_reward.row_status IS 'server: new';
COMMENT ON COLUMN content.event_completion_reward.row_basis IS 'server: new';

-- ==== archived 0009_pak_datatables.sql ====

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

-- ==== archived 0010_professions.sql ====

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

-- ==== archived 0011_cross_group_keys.sql ====

-- Final cross-group migration, content side (ruling P64, task 14Z): the foreign keys between content tables
-- that a group could not create because the referenced table belonged to a group whose migration was not
-- merged yet. Merged migrations are never edited (checksums); the keys are added here, after all groups.
-- Each key is exactly as section 3 of the table document says (name, columns, target, ON DELETE RESTRICT,
-- not deferrable); the documents name the group that listed it:
--   monster_drop_info.npc_id                 -> content.npc_template (npc_id)                (14e -> 14f)
--   monster_drop_table.npc_id                -> content.npc_template (npc_id)                (14e -> 14f)
--   zone_bonus.zone_id                       -> content.zone_definition (zone_id)            (14e -> 14f)
--   zone_spawn_group (zone_id, level_path)   -> content.zone_map (zone_id, level_path)       (14h -> 14f)
--   event_definition.zone_id                 -> content.zone_definition (zone_id)            (14h -> 14f)
--   event_schedule.zone_id                   -> content.zone_definition (zone_id)            (14h -> 14f)
-- monster_drop_info is imported and refers to the imported npc_template: ro-import puts both in one linked
-- group and writes npc_template first (db/order.rs); 0 of 3,706 official rows name an unknown monster
-- (monster_drop_info.md section 3). The other children are server-owned or empty designs (no rows here).
-- Not keys, by ruling (checked references of the import report or of the content loader instead): every
-- zone reference of an imported table (class_start, quest_required_zone, teleport_gate, dungeon; R-DATA-4),
-- zone_map.map_name -> content.map (P70), map_gate_destination.destination_name -> content.teleport_gate
-- (case-insensitive in Rise), quest_registration.npc_id and map_poi.identifier -> content.npc_template
-- (0 = no NPC), npc_stat / spawn_point_entry npc_id (one of two template tables).
-- Index (N-28): event_definition.zone_id; the other key columns are already the first column of a key or
-- of an index (monster_drop_info_npc_id_idx, event_schedule_zone_id_idx, the primary keys).

ALTER TABLE content.monster_drop_info
    ADD CONSTRAINT monster_drop_info_npc_id_fkey FOREIGN KEY (npc_id)
        REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT;

ALTER TABLE content.monster_drop_table
    ADD CONSTRAINT monster_drop_table_npc_id_fkey FOREIGN KEY (npc_id)
        REFERENCES content.npc_template (npc_id) ON DELETE RESTRICT;

ALTER TABLE content.zone_bonus
    ADD CONSTRAINT zone_bonus_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE content.zone_spawn_group
    ADD CONSTRAINT zone_spawn_group_zone_id_level_path_fkey FOREIGN KEY (zone_id, level_path)
        REFERENCES content.zone_map (zone_id, level_path) ON DELETE RESTRICT;

ALTER TABLE content.event_definition
    ADD CONSTRAINT event_definition_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

ALTER TABLE content.event_schedule
    ADD CONSTRAINT event_schedule_zone_id_fkey FOREIGN KEY (zone_id)
        REFERENCES content.zone_definition (zone_id) ON DELETE RESTRICT;

CREATE INDEX event_definition_zone_id_idx ON content.event_definition (zone_id);

-- ==== archived 0012_event_completion_reward_item_index.sql ====

-- Gap G-P0-03 (Phase 0 cleanup): the index N-28 asks for on content.event_completion_reward.item_id, the
-- foreign key column that is not the first column of the primary key (event_id, reward_number). The 14h
-- migration (0008) and the cross-group migration (0011) added the other zone and key indexes; this one was
-- missing. Merged migrations are never edited (R-DATA-3), so it is a new file.

CREATE INDEX event_completion_reward_item_id_idx ON content.event_completion_reward (item_id);
