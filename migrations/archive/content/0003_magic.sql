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
