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
