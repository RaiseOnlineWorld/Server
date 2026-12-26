//! Loading what worn gear gives besides the item row: the set tables, the rune gear score table and the
//! title bonuses (Phase 4 Task 12).

use ro_protocol::enums::EExternalBonusTypes;
use sqlx::PgConnection;

use crate::ContentError;
use crate::rune_score::{RuneScore, RuneScoreTable};
use crate::set_bonus::{SetBonus, SetBonusTable};
use crate::title_bonus::{BonusClamp, TitleBonus, TitleBonusTable};

use super::edits::lay;
use super::enum_value;
use crate::overrides::{OverrideLayer, RowKey};

/// A row of either set table as a [`SetBonus`]: both tables have the same columns.
macro_rules! set_bonus {
    ($r:expr) => {
        SetBonus {
            health_bonus: $r.health_bonus,
            mana_bonus: $r.mana_bonus,
            strength_bonus: $r.strength_bonus,
            stamina_bonus: $r.stamina_bonus,
            dexterity_bonus: $r.dexterity_bonus,
            intelligence_bonus: $r.intelligence_bonus,
            charisma_bonus: $r.charisma_bonus,
            flame_resistance: $r.flame_resistance,
            glacier_resistance: $r.glacier_resistance,
            lightning_resistance: $r.lightning_resistance,
            poison_resistance: $r.poison_resistance,
            magic_resistance: $r.magic_resistance,
            curse_resistance: $r.curse_resistance,
            experience_bonus_percent: $r.experience_bonus_percent,
            coin_bonus_percent: $r.coin_bonus_percent,
            attack_bonus_percent: $r.attack_bonus_percent,
            attack_bonus_class_type: $r.attack_bonus_class_type,
            attack_bonus_class_percent: $r.attack_bonus_class_percent,
            defense_bonus: $r.defense_bonus,
            defense_bonus_class_type: $r.defense_bonus_class_type,
            defense_bonus_class_percent: $r.defense_bonus_class_percent,
            maximum_weight_bonus: $r.maximum_weight_bonus,
            national_point_bonus: $r.national_point_bonus,
            attack_bonus_family_1: $r.attack_bonus_family_1,
            attack_bonus_against_family_1: $r.attack_bonus_against_family_1,
            attack_bonus_family_2: $r.attack_bonus_family_2,
            attack_bonus_against_family_2: $r.attack_bonus_against_family_2,
            attack_bonus_family_3: $r.attack_bonus_family_3,
            attack_bonus_against_family_3: $r.attack_bonus_against_family_3,
            attack_bonus_family_4: $r.attack_bonus_family_4,
            attack_bonus_against_family_4: $r.attack_bonus_against_family_4,
            defense_bonus_family_1: $r.defense_bonus_family_1,
            defense_bonus_against_family_1: $r.defense_bonus_against_family_1,
            defense_bonus_family_2: $r.defense_bonus_family_2,
            defense_bonus_against_family_2: $r.defense_bonus_against_family_2,
            defense_bonus_family_3: $r.defense_bonus_family_3,
            defense_bonus_against_family_3: $r.defense_bonus_against_family_3,
            defense_bonus_family_4: $r.defense_bonus_family_4,
            defense_bonus_against_family_4: $r.defense_bonus_against_family_4,
            all_family_attack_bonus: $r.all_family_attack_bonus,
            all_family_defense_bonus: $r.all_family_defense_bonus,
            boss_attack_bonus: $r.boss_attack_bonus,
            boss_defense_bonus: $r.boss_defense_bonus,
            warrior_attack_bonus: $r.warrior_attack_bonus,
            warrior_defense_bonus: $r.warrior_defense_bonus,
            rogue_attack_bonus: $r.rogue_attack_bonus,
            rogue_defense_bonus: $r.rogue_defense_bonus,
            mage_attack_bonus: $r.mage_attack_bonus,
            mage_defense_bonus: $r.mage_defense_bonus,
            priest_attack_bonus: $r.priest_attack_bonus,
            priest_defense_bonus: $r.priest_defense_bonus,
            health_drain_bonus: $r.health_drain_bonus,
            mana_drain_bonus: $r.mana_drain_bonus,
            mana_damage_bonus: $r.mana_damage_bonus,
            increase_drop_rate: $r.increase_drop_rate,
            increase_speed_debuff_rate: $r.increase_speed_debuff_rate,
            decrease_speed_debuff_rate: $r.decrease_speed_debuff_rate,
            increase_health_regeneration_value: $r.increase_health_regeneration_value,
            increase_health_potion_recovery_success_rate: $r
                .increase_health_potion_recovery_success_rate,
            increase_health_potion_recovery: $r.increase_health_potion_recovery,
            increase_mana_regeneration_value: $r.increase_mana_regeneration_value,
            increase_mana_potion_recovery_success_rate: $r
                .increase_mana_potion_recovery_success_rate,
            increase_mana_potion_recovery: $r.increase_mana_potion_recovery,
            increase_damage_success_rate: $r.increase_damage_success_rate,
            increase_damage_rate: $r.increase_damage_rate,
            increase_mount_speed: $r.increase_mount_speed,
            increase_health_regeneration_success_rate: $r.increase_health_regeneration_success_rate,
            increase_health_regeneration_rate: $r.increase_health_regeneration_rate,
            increase_mana_regeneration_success_rate: $r.increase_mana_regeneration_success_rate,
            increase_mana_regeneration_rate: $r.increase_mana_regeneration_rate,
            increase_upgrade_rate: $r.increase_upgrade_rate,
            increase_rewindable_upgrade_rate: $r.increase_rewindable_upgrade_rate,
            increase_dungeon_monster_damage_rate: $r.increase_dungeon_monster_damage_rate,
            increase_party_member_experience_rate: $r.increase_party_member_experience_rate,
            trigger_extras_id: $r.trigger_extras_id,
            use_skill_at_health_10: $r.use_skill_at_health_10,
            use_skill_at_health_20: $r.use_skill_at_health_20,
            receive_damage_skill_monster: $r.receive_damage_skill_monster,
            receive_damage_success_rate_monster: $r.receive_damage_success_rate_monster,
            receive_damage_skill_player: $r.receive_damage_skill_player,
            receive_damage_success_rate_player: $r.receive_damage_success_rate_player,
            cause_damage_skill_monster: $r.cause_damage_skill_monster,
            cause_damage_success_rate_monster: $r.cause_damage_success_rate_monster,
            cause_damage_skill_player: $r.cause_damage_skill_player,
            cause_damage_success_rate_player: $r.cause_damage_success_rate_player,
            use_automatic_anti_defense_skill: $r.use_automatic_anti_defense_skill,
            reduce_debuff_duration_percent: $r.reduce_debuff_duration_percent,
            health_leech_success_rate: $r.health_leech_success_rate,
            mana_leech_success_rate: $r.mana_leech_success_rate,
            mana_burn_success_rate: $r.mana_burn_success_rate,
            gathering_bonus_group: $r.gathering_bonus_group,
            gathering_bonus_rate: $r.gathering_bonus_rate,
            gathering_double_drop_rate: $r.gathering_double_drop_rate,
            gathering_double_experience_rate: $r.gathering_double_experience_rate,
            crafting_double_experience_rate: $r.crafting_double_experience_rate,
        }
    };
}

/// Lays the edited values of `$table` over its row `$r`, whose key is `$key`.
macro_rules! lay_set {
    ($layer:expr, $table:ident $key:expr, $r:ident) => {
        lay!(
            $layer,
            $table RowKey::one($key),
            $r {
                i32:
                    health_bonus mana_bonus strength_bonus stamina_bonus dexterity_bonus
                    intelligence_bonus charisma_bonus flame_resistance glacier_resistance
                    lightning_resistance poison_resistance magic_resistance curse_resistance
                    experience_bonus_percent coin_bonus_percent attack_bonus_percent
                    attack_bonus_class_percent defense_bonus defense_bonus_class_percent
                    maximum_weight_bonus attack_bonus_against_family_1
                    attack_bonus_against_family_2 attack_bonus_against_family_3
                    attack_bonus_against_family_4 defense_bonus_against_family_1
                    defense_bonus_against_family_2 defense_bonus_against_family_3
                    defense_bonus_against_family_4 all_family_attack_bonus
                    all_family_defense_bonus boss_attack_bonus boss_defense_bonus
                    warrior_attack_bonus warrior_defense_bonus rogue_attack_bonus
                    rogue_defense_bonus mage_attack_bonus mage_defense_bonus priest_attack_bonus
                    priest_defense_bonus health_drain_bonus mana_drain_bonus mana_damage_bonus
                    increase_drop_rate increase_speed_debuff_rate decrease_speed_debuff_rate
                    increase_health_regeneration_value
                    increase_health_potion_recovery_success_rate increase_health_potion_recovery
                    increase_mana_regeneration_value increase_mana_potion_recovery_success_rate
                    increase_mana_potion_recovery increase_damage_success_rate
                    increase_damage_rate increase_mount_speed
                    increase_health_regeneration_success_rate increase_health_regeneration_rate
                    increase_mana_regeneration_success_rate increase_mana_regeneration_rate
                    increase_upgrade_rate increase_rewindable_upgrade_rate
                    increase_dungeon_monster_damage_rate increase_party_member_experience_rate
                    receive_damage_success_rate_monster receive_damage_success_rate_player
                    cause_damage_success_rate_monster cause_damage_success_rate_player
                    reduce_debuff_duration_percent health_leech_success_rate
                    mana_leech_success_rate mana_burn_success_rate gathering_bonus_rate
                    gathering_double_drop_rate gathering_double_experience_rate
                    crafting_double_experience_rate;
            }
        );
    };
}

/// `content.item_set` and `content.item_set_extra`, with the values GMs edited.
pub(super) async fn read_set_bonuses(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<SetBonusTable, ContentError> {
    let sets = sqlx::query!(
        "SELECT item_set_id, health_bonus, mana_bonus, strength_bonus, stamina_bonus, dexterity_bonus, \
         intelligence_bonus, charisma_bonus, flame_resistance, glacier_resistance, \
         lightning_resistance, poison_resistance, magic_resistance, curse_resistance, \
         experience_bonus_percent, coin_bonus_percent, attack_bonus_percent, \
         attack_bonus_class_type, attack_bonus_class_percent, defense_bonus, \
         defense_bonus_class_type, defense_bonus_class_percent, maximum_weight_bonus, \
         national_point_bonus, attack_bonus_family_1, attack_bonus_against_family_1, \
         attack_bonus_family_2, attack_bonus_against_family_2, attack_bonus_family_3, \
         attack_bonus_against_family_3, attack_bonus_family_4, attack_bonus_against_family_4, \
         defense_bonus_family_1, defense_bonus_against_family_1, defense_bonus_family_2, \
         defense_bonus_against_family_2, defense_bonus_family_3, defense_bonus_against_family_3, \
         defense_bonus_family_4, defense_bonus_against_family_4, all_family_attack_bonus, \
         all_family_defense_bonus, boss_attack_bonus, boss_defense_bonus, warrior_attack_bonus, \
         warrior_defense_bonus, rogue_attack_bonus, rogue_defense_bonus, mage_attack_bonus, \
         mage_defense_bonus, priest_attack_bonus, priest_defense_bonus, health_drain_bonus, \
         mana_drain_bonus, mana_damage_bonus, increase_drop_rate, increase_speed_debuff_rate, \
         decrease_speed_debuff_rate, increase_health_regeneration_value, \
         increase_health_potion_recovery_success_rate, increase_health_potion_recovery, \
         increase_mana_regeneration_value, increase_mana_potion_recovery_success_rate, \
         increase_mana_potion_recovery, increase_damage_success_rate, increase_damage_rate, \
         increase_mount_speed, increase_health_regeneration_success_rate, \
         increase_health_regeneration_rate, increase_mana_regeneration_success_rate, \
         increase_mana_regeneration_rate, increase_upgrade_rate, \
         increase_rewindable_upgrade_rate, increase_dungeon_monster_damage_rate, \
         increase_party_member_experience_rate, trigger_extras_id, use_skill_at_health_10, \
         use_skill_at_health_20, receive_damage_skill_monster, \
         receive_damage_success_rate_monster, receive_damage_skill_player, \
         receive_damage_success_rate_player, cause_damage_skill_monster, \
         cause_damage_success_rate_monster, cause_damage_skill_player, \
         cause_damage_success_rate_player, use_automatic_anti_defense_skill, \
         reduce_debuff_duration_percent, health_leech_success_rate, mana_leech_success_rate, \
         mana_burn_success_rate, gathering_bonus_group, gathering_bonus_rate, \
         gathering_double_drop_rate, gathering_double_experience_rate, \
         crafting_double_experience_rate \
         FROM content.item_set ORDER BY item_set_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let extras = sqlx::query!(
        "SELECT item_set_extra_id, health_bonus, mana_bonus, strength_bonus, stamina_bonus, dexterity_bonus, \
         intelligence_bonus, charisma_bonus, flame_resistance, glacier_resistance, \
         lightning_resistance, poison_resistance, magic_resistance, curse_resistance, \
         experience_bonus_percent, coin_bonus_percent, attack_bonus_percent, \
         attack_bonus_class_type, attack_bonus_class_percent, defense_bonus, \
         defense_bonus_class_type, defense_bonus_class_percent, maximum_weight_bonus, \
         national_point_bonus, attack_bonus_family_1, attack_bonus_against_family_1, \
         attack_bonus_family_2, attack_bonus_against_family_2, attack_bonus_family_3, \
         attack_bonus_against_family_3, attack_bonus_family_4, attack_bonus_against_family_4, \
         defense_bonus_family_1, defense_bonus_against_family_1, defense_bonus_family_2, \
         defense_bonus_against_family_2, defense_bonus_family_3, defense_bonus_against_family_3, \
         defense_bonus_family_4, defense_bonus_against_family_4, all_family_attack_bonus, \
         all_family_defense_bonus, boss_attack_bonus, boss_defense_bonus, warrior_attack_bonus, \
         warrior_defense_bonus, rogue_attack_bonus, rogue_defense_bonus, mage_attack_bonus, \
         mage_defense_bonus, priest_attack_bonus, priest_defense_bonus, health_drain_bonus, \
         mana_drain_bonus, mana_damage_bonus, increase_drop_rate, increase_speed_debuff_rate, \
         decrease_speed_debuff_rate, increase_health_regeneration_value, \
         increase_health_potion_recovery_success_rate, increase_health_potion_recovery, \
         increase_mana_regeneration_value, increase_mana_potion_recovery_success_rate, \
         increase_mana_potion_recovery, increase_damage_success_rate, increase_damage_rate, \
         increase_mount_speed, increase_health_regeneration_success_rate, \
         increase_health_regeneration_rate, increase_mana_regeneration_success_rate, \
         increase_mana_regeneration_rate, increase_upgrade_rate, \
         increase_rewindable_upgrade_rate, increase_dungeon_monster_damage_rate, \
         increase_party_member_experience_rate, trigger_extras_id, use_skill_at_health_10, \
         use_skill_at_health_20, receive_damage_skill_monster, \
         receive_damage_success_rate_monster, receive_damage_skill_player, \
         receive_damage_success_rate_player, cause_damage_skill_monster, \
         cause_damage_success_rate_monster, cause_damage_skill_player, \
         cause_damage_success_rate_player, use_automatic_anti_defense_skill, \
         reduce_debuff_duration_percent, health_leech_success_rate, mana_leech_success_rate, \
         mana_burn_success_rate, gathering_bonus_group, gathering_bonus_rate, \
         gathering_double_drop_rate, gathering_double_experience_rate, \
         crafting_double_experience_rate \
         FROM content.item_set_extra ORDER BY item_set_extra_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_set = Vec::with_capacity(sets.len());
    for mut r in sets {
        lay_set!(layer, ItemSet r.item_set_id, r);
        by_set.push((r.item_set_id, set_bonus!(r)));
    }
    let mut by_extra = Vec::with_capacity(extras.len());
    for mut r in extras {
        lay_set!(layer, ItemSetExtra r.item_set_extra_id, r);
        by_extra.push((r.item_set_extra_id, set_bonus!(r)));
    }
    Ok(SetBonusTable::new(by_set, by_extra))
}

/// `content.item_rune_gear_score`.
pub(super) async fn read_rune_scores(
    conn: &mut PgConnection,
) -> Result<RuneScoreTable, ContentError> {
    const TABLE: &str = "item_rune_gear_score";
    let rows = sqlx::query!(
        "SELECT rune_type, item_class, warrior_gear_score_multiplier, rogue_gear_score_multiplier, \
         mage_gear_score_multiplier, priest_gear_score_multiplier \
         FROM content.item_rune_gear_score ORDER BY item_rune_gear_score_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(RuneScore {
            rune: enum_value(TABLE, "rune_type", r.rune_type)?,
            quality: r.item_class,
            multipliers: [
                r.warrior_gear_score_multiplier,
                r.rogue_gear_score_multiplier,
                r.mage_gear_score_multiplier,
                r.priest_gear_score_multiplier,
            ],
        });
    }
    Ok(RuneScoreTable::new(out))
}

/// `content.specific_title_bonus` with its effects, and `content.bonus_clamp_limit`.
pub(super) async fn read_title_bonuses(
    conn: &mut PgConnection,
) -> Result<TitleBonusTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT t.rank_type, t.rank_index, e.bonus_type, e.value, e.is_percent \
         FROM content.specific_title_bonus t \
         JOIN content.specific_title_bonus_effect e USING (specific_title_bonus_id) \
         ORDER BY t.specific_title_bonus_id, e.bonus_type"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut titles = Vec::with_capacity(rows.len());
    for r in rows {
        titles.push((
            enum_value("specific_title_bonus", "rank_type", r.rank_type)?,
            r.rank_index,
            TitleBonus {
                kind: enum_value("specific_title_bonus_effect", "bonus_type", r.bonus_type)?,
                value: r.value,
                is_percent: r.is_percent,
            },
        ));
    }
    Ok(TitleBonusTable::new(titles, read_bonus_clamps(conn).await?))
}

/// `content.bonus_clamp_limit`: the bounds of the bonuses of titles, kings and clans.
pub(super) async fn read_bonus_clamps(
    conn: &mut PgConnection,
) -> Result<Vec<(EExternalBonusTypes, BonusClamp)>, ContentError> {
    let rows = sqlx::query!(
        "SELECT bonus_type, minimum_clamp, maximum_clamp, minimum_clamp_percent, \
         maximum_clamp_percent FROM content.bonus_clamp_limit ORDER BY bonus_type"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut clamps = Vec::with_capacity(rows.len());
    for r in rows {
        clamps.push((
            enum_value("bonus_clamp_limit", "bonus_type", r.bonus_type)?,
            BonusClamp {
                flat: (r.minimum_clamp, r.maximum_clamp),
                percent: (r.minimum_clamp_percent, r.maximum_clamp_percent),
            },
        ));
    }
    Ok(clamps)
}
