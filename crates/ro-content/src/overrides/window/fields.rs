//! Which member of the client's row struct is which column of ours (Phase 8 Task 22). The pairs are those
//! of `docs/data/mapping/` (`source` and `target` of each column): the client's window works on the rows of
//! its own tables, which our tables were imported from.

use ro_protocol::structs::{
    Itemtable, MagicTable, MagicTrigger, MagicType1, MagicType2, MagicType3, MagicType4,
    MagicType5, MagicType6, MagicType7, MagicType8, MagicType9, MagicType18, SetItems,
};
use serde_json::{Map, Value};

use super::{Compared, DoesNotFit, PageRow, take};

/// The members of `$wire` and their columns; after the semicolon a
/// member that no table of the client has: 0.
macro_rules! page {
    ($wire:ident: $($member:ident $column:ident,)+ ; $($extra:ident)?) => {
        impl PageRow for $wire {
            fn read(row: &Map<String, Value>) -> Result<Self, DoesNotFit> {
                Ok(Self {
                    $($member: take(row, stringify!($column))?,)+
                    $($extra: 0,)?
                })
            }

            fn compare(&self, wanted: &Self, out: &mut Compared) {
                $(out.field(stringify!($column), &self.$member, &wanted.$member);)+
                $(out.field(stringify!($extra), &self.$extra, &wanted.$extra);)?
            }
        }
    };
}

page! {
    Itemtable:
    num item_id,
    ext extension_number,
    str_name name,
    str_desc description,
    icon_id icon_id,
    kind kind,
    slot slot,
    race race,
    class class,
    damage damage,
    delay delay,
    range range,
    weight weight,
    duration duration,
    buy_price buy_price,
    sell_price sell_price,
    ac defense,
    countable countable,
    effect1 effect1,
    effect2 effect2,
    req_level required_level,
    req_level_max required_maximum_level,
    req_rank required_rank,
    req_title required_title,
    req_str required_strength,
    req_sta required_stamina,
    req_dex required_dexterity,
    req_intel required_intelligence,
    req_cha required_charisma,
    selling_group selling_group,
    item_type item_type,
    hitrate hit_rate,
    evasionrate evasion_rate,
    dagger_ac dagger_defense,
    sword_ac sword_defense,
    mace_ac mace_defense,
    axe_ac axe_defense,
    spear_ac spear_defense,
    bow_ac bow_defense,
    jamadar_ac jamadar_defense,
    fire_damage fire_damage,
    ice_damage ice_damage,
    lightning_damage lightning_damage,
    poison_damage poison_damage,
    hp_drain health_drain,
    mp_damage mana_damage,
    mp_drain mana_drain,
    mirror_damage mirror_damage,
    droprate drop_rate,
    str_b strength_bonus,
    sta_b stamina_bonus,
    dex_b dexterity_bonus,
    intel_b intelligence_bonus,
    cha_b charisma_bonus,
    max_hp_b maximum_health_bonus,
    max_mp_b maximum_mana_bonus,
    fire_r fire_resistance,
    cold_r cold_resistance,
    lightning_r lightning_resistance,
    magic_r magic_resistance,
    poison_r poison_resistance,
    curse_r curse_resistance,
    item_class item_class,
    item_set_id set_number,
    give_item given_item_flag,
    gear_score_warrior gear_score_warrior,
    gear_score_rogue gear_score_rogue,
    gear_score_mage gear_score_mage,
    gear_score_priest gear_score_priest,
    item_set_extra_id set_extra_number,
    ;
}

page! {
    SetItems:
    set_index item_set_id,
    set_real_id set_real_id,
    set_name set_name,
    hp_bonus health_bonus,
    mp_bonus mana_bonus,
    strength_bonus strength_bonus,
    stamina_bonus stamina_bonus,
    dexterity_bonus dexterity_bonus,
    intel_bonus intelligence_bonus,
    charisma_bonus charisma_bonus,
    flame_resistance flame_resistance,
    glacier_resistance glacier_resistance,
    lightning_resistance lightning_resistance,
    poison_resistance poison_resistance,
    magic_resistance magic_resistance,
    curse_resistance curse_resistance,
    xp_bonus_percent experience_bonus_percent,
    coin_bonus_percent coin_bonus_percent,
    ap_bonus_percent attack_bonus_percent,
    ap_bonus_class_type attack_bonus_class_type,
    ap_bonus_class_percent attack_bonus_class_percent,
    ac_bonus defense_bonus,
    ac_bonus_class_type defense_bonus_class_type,
    ac_bonus_class_percent defense_bonus_class_percent,
    max_weight_bonus maximum_weight_bonus,
    np_bonus national_point_bonus,
    family_ap1 attack_bonus_family_1,
    family_ap_bonus1 attack_bonus_against_family_1,
    family_ap2 attack_bonus_family_2,
    family_ap_bonus2 attack_bonus_against_family_2,
    family_ap3 attack_bonus_family_3,
    family_ap_bonus3 attack_bonus_against_family_3,
    family_ap4 attack_bonus_family_4,
    family_ap_bonus4 attack_bonus_against_family_4,
    family_ac1 defense_bonus_family_1,
    family_ac_bonus1 defense_bonus_against_family_1,
    family_ac2 defense_bonus_family_2,
    family_ac_bonus2 defense_bonus_against_family_2,
    family_ac3 defense_bonus_family_3,
    family_ac_bonus3 defense_bonus_against_family_3,
    family_ac4 defense_bonus_family_4,
    family_ac_bonus4 defense_bonus_against_family_4,
    family_all_ap_bonus all_family_attack_bonus,
    family_all_ac_bonus all_family_defense_bonus,
    family_boss_ap_bonus boss_attack_bonus,
    family_boss_ac_bonus boss_defense_bonus,
    warrior_ap_bonus warrior_attack_bonus,
    warrior_ac_bonus warrior_defense_bonus,
    rougue_ap_bonus rogue_attack_bonus,
    rougue_ac_bonus rogue_defense_bonus,
    mage_ap_bonus mage_attack_bonus,
    mage_ac_bonus mage_defense_bonus,
    prest_ap_bonus priest_attack_bonus,
    prest_ac_bonus priest_defense_bonus,
    hp_drain_bonus health_drain_bonus,
    mp_drain_bonus mana_drain_bonus,
    mp_damage_bonus mana_damage_bonus,
    inc_drop_rate increase_drop_rate,
    inc_speed_debuff_rate increase_speed_debuff_rate,
    dec_speed_debuff_rate decrease_speed_debuff_rate,
    inc_hp_regen_value increase_health_regeneration_value,
    inc_hp_potion_recovery_success_rate increase_health_potion_recovery_success_rate,
    inc_hp_potion_recovery increase_health_potion_recovery,
    inc_mp_regen_value increase_mana_regeneration_value,
    inc_mp_potion_recovery_success_rate increase_mana_potion_recovery_success_rate,
    inc_mp_potion_recovery increase_mana_potion_recovery,
    inc_damage_success_rate increase_damage_success_rate,
    inc_damage_rate increase_damage_rate,
    inc_mount_speed increase_mount_speed,
    inc_hp_regen_success_rate increase_health_regeneration_success_rate,
    inc_hp_regen_rate increase_health_regeneration_rate,
    inc_mp_regen_success_rate increase_mana_regeneration_success_rate,
    inc_mp_regen_rate increase_mana_regeneration_rate,
    inc_upgrade_rate increase_upgrade_rate,
    inc_rewindable_upgrade_rate increase_rewindable_upgrade_rate,
    inc_dungeon_monster_damage_rate increase_dungeon_monster_damage_rate,
    increase_xp_party_member_rate increase_party_member_experience_rate,
    trigger_extras_id trigger_extras_id,
    use_skill_hp10 use_skill_at_health_10,
    use_skill_hp20 use_skill_at_health_20,
    receive_damage_skill_monster receive_damage_skill_monster,
    receive_damage_success_rate_monster receive_damage_success_rate_monster,
    receive_damage_skill_player receive_damage_skill_player,
    receive_damage_success_rate_player receive_damage_success_rate_player,
    cause_damage_skill_monster cause_damage_skill_monster,
    cause_damage_success_rate_monster cause_damage_success_rate_monster,
    cause_damage_skill_player cause_damage_skill_player,
    cause_damage_success_rate_player cause_damage_success_rate_player,
    use_automatic_anti_def_skill use_automatic_anti_defense_skill,
    reduce_debuff_duration_pct reduce_debuff_duration_percent,
    hp_leech_success_rate health_leech_success_rate,
    mp_leech_success_rate mana_leech_success_rate,
    mp_burn_success_rate mana_burn_success_rate,
    gathering_bonus_group gathering_bonus_group,
    gathering_bonus_rate gathering_bonus_rate,
    gathering_double_drop_rate gathering_double_drop_rate,
    gathering_double_xp_rate gathering_double_experience_rate,
    crafting_double_xp_rate crafting_double_experience_rate,
    ;
}

page! {
    MagicTable:
    i_num magic_id,
    magic_icon icon_id,
    en_name english_name,
    kr_name korean_name,
    description description,
    before_action before_action,
    target_action target_action,
    self_effect self_effect,
    flying_effect flying_effect,
    target_effect target_effect,
    moral target_type,
    skill_level required_skill_points,
    skill skill_page_id,
    msp mana_cost,
    hp health_cost,
    item_group item_group,
    use_item required_item_id,
    cast_time cast_time,
    re_cast_time cooldown_seconds,
    success_rate success_rate,
    type1 first_effect_type,
    type2 second_effect_type,
    range cast_range,
    etc special_type,
    use_standing use_standing,
    m_stamina stamina_cost,
    anim_break_success_rate animation_break_success_rate,
    ;reg_item
}

page! {
    MagicTrigger:
    base_num base_id,
    base_type base_type,
    need_charge_count required_charge_count,
    charge_cooldown charge_cooldown_seconds,
    reset_charge_after_dead reset_charge_after_death,
    charge_type charge_type,
    trigger_success_rate trigger_success_rate,
    execute_type execution_type,
    execute_magic_num executed_magic_id,
    charge_life_time charge_lifetime_seconds,
    ;
}

page! {
    MagicType1:
    i_num magic_id,
    type_value attack_type,
    hitrate hit_rate,
    hit hit,
    delay delay,
    add_damage additional_damage,
    combo_count combo_count,
    combo_damage combo_damage,
    combo_type combo_type,
    range area_range,
    s_hit_for_warriors hit_against_warriors,
    s_hit_for_rogues hit_against_rogues,
    s_hit_for_mages hit_against_mages,
    s_hit_for_priests hit_against_priests,
    s_hit_for_kurians hit_against_kurians,
    s_hit_for_priest_attacker hit_against_attacker_priests,
    s_add_for_warriors additional_damage_against_warriors,
    s_add_for_rogues additional_damage_against_rogues,
    s_add_for_mages additional_damage_against_mages,
    s_add_for_priests additional_damage_against_priests,
    s_add_for_kurians additional_damage_against_kurians,
    s_add_for_priest_attacker additional_damage_against_attacker_priests,
    ;
}

page! {
    MagicType2:
    i_num magic_id,
    hit_type hit_type,
    hitrate hit_rate,
    add_damage additional_damage,
    add_range additional_range,
    need_arrow required_arrow_count,
    s_add_damage_warriors additional_damage_against_warriors,
    s_add_damage_rogues additional_damage_against_rogues,
    s_add_damage_mages additional_damage_against_mages,
    s_add_damage_priests additional_damage_against_priests,
    s_add_damage_kurians additional_damage_against_kurians,
    ;
}

page! {
    MagicType3:
    i_num magic_id,
    direct_type direct_type,
    angle angle,
    first_damage first_damage,
    end_damage end_damage,
    time_damage damage_over_time,
    radius radius,
    duration duration_seconds,
    attribute element,
    ;
}

page! {
    MagicType4:
    i_num magic_id,
    buff_type buff_type,
    radius radius,
    duration duration_seconds,
    attack_speed attack_speed_percent,
    speed movement_speed_percent,
    ac defense,
    ac_pct defense_percent,
    attack attack,
    magic_attack magic_attack,
    max_hp maximum_health,
    max_hp_pct maximum_health_percent,
    max_mp maximum_mana,
    max_mp_pct maximum_mana_percent,
    hitrate hit_rate,
    avoid_rate avoid_rate,
    str strength,
    sta stamina,
    dex dexterity,
    intel intelligence,
    cha charisma,
    fire_r fire_resistance,
    cold_r cold_resistance,
    lightning_r lightning_resistance,
    magic_r magic_resistance,
    disease_r disease_resistance,
    poison_r poison_resistance,
    exp_pct experience_percent,
    special_amount special_amount,
    special_warrior_amount special_warrior_amount,
    special_rogue_amount special_rogue_amount,
    special_mage_amount special_mage_amount,
    special_priest_amount special_priest_amount,
    special_priest_attacker_amount special_priest_attacker_amount,
    ;
}

page! {
    MagicType5:
    i_num magic_id,
    type_value recover_type,
    exp_recover experience_recovery_percent,
    need_stone required_stone_count,
    ;
}

page! {
    MagicType7:
    n_index magic_id,
    str_name name,
    str_note note,
    by_valid_group valid_group,
    by_natoin_change nation_change,
    sh_monster_num monster_id,
    by_target_change target_change,
    by_state_change state_change,
    by_radius radius,
    sh_hitrate hit_rate,
    sh_duration duration_seconds,
    sh_damage damage,
    by_visoin vision,
    n_need_item required_item_id,
    ;
}

page! {
    MagicType6:
    i_num magic_id,
    name name,
    description description,
    size size,
    transform_id transform_id,
    duration duration,
    max_hp maximum_health,
    max_mp maximum_mana,
    speed movement_speed,
    attack_speed attack_speed,
    total_hit total_hit,
    total_ac total_defense,
    total_hit_rate total_hit_rate,
    total_evasion_rate total_evasion_rate,
    total_fire_r total_fire_resistance,
    total_cold_r total_cold_resistance,
    total_lightning_r total_lightning_resistance,
    total_magic_r total_magic_resistance,
    total_disease_r total_disease_resistance,
    total_poison_r total_poison_resistance,
    class allowed_classes,
    user_skill_use own_skill_use,
    need_item required_item_code,
    skill_success_rate skill_success_rate,
    monster_friendly monster_friendly,
    nation allowed_nation,
    ;
}

page! {
    MagicType8:
    i_num magic_id,
    name name,
    description description,
    target target,
    radius radius,
    warp_type warp_type,
    exp_recover experience_recovery,
    kick_distance knockback_distance,
    ;
}

page! {
    MagicType9:
    i_num magic_id,
    name name,
    description description,
    valid_group valid_group,
    nation_change nation_change,
    monster_num monster_id,
    target_change target_change,
    state_change state_change,
    radius radius,
    hitrate hit_rate,
    duration duration_seconds,
    add_damage additional_damage,
    vision vision,
    need_item required_item_id,
    ;
}

page! {
    MagicType18:
    i_num magic_id,
    skill_id action_id,
    skill_type action_type,
    lifre_time lifetime,
    radious radius,
    ;
}
