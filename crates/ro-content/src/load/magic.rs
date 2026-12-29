//! Loading the skills (`content.magic` with `magic_server_setting`), their effect rows
//! (`magic_type_*` with their `*_server_setting`), the charge triggers (`magic_trigger`) and the
//! skill-tree pages (`skill_tree_page_skill`).

use std::collections::BTreeMap;
use std::time::Duration;

use ro_util::ItemId;
use sqlx::PgConnection;

use super::edits::lay;
use super::{enum_value, invalid_text, unsigned};
use crate::ContentError;
use crate::magic::{
    CastRange, MagicBase, MagicId, MagicServerSetting, MagicSpeedEffect, MagicTable, RawCastTime,
    RawItemGroup, RawSuccessRate, SKILL_PAGES_PER_CLASS,
};
use crate::magic_effect::{
    BuffResistances, DamagePercentSetting, EffectRows, MagicType1, MagicType2, MagicType3,
    MagicType4, MagicType5, MagicType6, MagicType7, MagicType8, MagicType9, MagicType18, PerClass,
    RawActorLifetime, RawActorRadius, RawAreaRange, RawDetectionRadius, RawWarpDistance,
    SkillActorDef,
};
use crate::magic_trigger::{MagicTrigger, MagicTriggerId, MagicTriggerTable, SkillTreeTable};
use crate::overrides::{OverrideLayer, RowKey};
use crate::trigger_pool::{PoolSkill, TriggerPoolId, TriggerPoolTable};

const MAGIC: &str = "magic";
const TRIGGER: &str = "magic_trigger";

/// `required_item_id` 1: "not an item" (132 monster and event skills; `magic.md` §2).
const NOT_AN_ITEM: i32 = 1;

/// `target_action` of a skill that must be unlocked first.
const NEEDS_UNLOCK: i32 = 1;

/// A stored duration in seconds; a negative or non-finite one stops the boot.
fn seconds(
    table: &'static str,
    column: &'static str,
    value: f32,
) -> Result<Duration, ContentError> {
    Duration::try_from_secs_f32(value).map_err(|_| invalid_text(table, column, &value.to_string()))
}

/// A stored effect-type number as a byte.
fn type_number(column: &'static str, value: i32) -> Result<u8, ContentError> {
    u8::try_from(value).map_err(|_| invalid_text(MAGIC, column, &value.to_string()))
}

/// The skills, their effect rows, the charge triggers and the skill points.
pub(super) async fn read_magic(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<(MagicTable, MagicTriggerTable, SkillTreeTable), ContentError> {
    let rows = sqlx::query!(
        "SELECT m.magic_id, m.english_name, m.skill_page_id, m.required_skill_points, m.target_action, m.mana_cost, \
         m.required_item_id, m.cast_time, m.cooldown_seconds, m.cast_range, m.target_type, \
         m.special_type, m.first_effect_type, m.second_effect_type, m.success_rate, \
         m.item_group, s.ice_lightning_status_rate AS \"ice_lightning_status_rate?\", \
         s.is_operator_skill AS \"is_operator_skill?\" \
         FROM content.magic m LEFT JOIN content.magic_server_setting s USING (magic_id) \
         ORDER BY m.magic_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut bases = Vec::with_capacity(rows.len());
    for mut r in rows {
        lay!(
            layer,
            Magic RowKey::one(r.magic_id),
            r {
                i32: required_skill_points mana_cost;
                f32: cast_time cooldown_seconds cast_range;
            }
        );
        let page = r.skill_page_id;
        let class = u8::try_from(page / SKILL_PAGES_PER_CLASS)
            .ok()
            .and_then(|c| crate::PlayerClass::try_from(c).ok());
        let category = u8::try_from(page % SKILL_PAGES_PER_CLASS)
            .ok()
            .and_then(|c| crate::SkillPointCategory::try_from(c).ok());
        bases.push(MagicBase {
            magic_id: MagicId(r.magic_id),
            english_name: r.english_name,
            skill_page_id: page,
            class,
            category: class.and(category),
            required_skill_points: r.required_skill_points,
            needs_unlock: r.target_action == NEEDS_UNLOCK,
            mana_cost: r.mana_cost,
            required_item: (r.required_item_id != 0 && r.required_item_id != NOT_AN_ITEM)
                .then_some(ItemId(r.required_item_id)),
            cast_time: RawCastTime(r.cast_time),
            cooldown: seconds(MAGIC, "cooldown_seconds", r.cooldown_seconds)?,
            cast_range: CastRange::from_stored(r.cast_range)
                .ok_or_else(|| invalid_text(MAGIC, "cast_range", &r.cast_range.to_string()))?,
            target: enum_value(MAGIC, "target_type", r.target_type)?,
            special_type: enum_value(MAGIC, "special_type", r.special_type)?,
            first_effect_type: type_number("first_effect_type", r.first_effect_type)?,
            second_effect_type: type_number("second_effect_type", r.second_effect_type)?,
            success_rate: RawSuccessRate(r.success_rate),
            item_group: RawItemGroup(r.item_group),
            setting: MagicServerSetting {
                ice_lightning_status_rate: r.ice_lightning_status_rate,
                is_operator_skill: r.is_operator_skill,
            },
        });
    }
    super::magic_correction::set_success_rates(conn, &mut bases).await?;
    let mut effects = read_effects(conn, layer).await?;
    super::magic_correction::copy_missing_rows(conn, &mut effects).await?;
    let speed_effects: Vec<(i32, MagicSpeedEffect)> = effects
        .buff
        .iter()
        .filter(|b| b.movement_speed_percent != crate::magic::SPEED_PERCENT_NEUTRAL)
        .map(|b| {
            (
                b.magic_id.0,
                MagicSpeedEffect {
                    duration_seconds: b.duration_seconds,
                    movement_speed_percent: b.movement_speed_percent,
                },
            )
        })
        .collect();
    let table = MagicTable::build(bases, &effects, speed_effects);

    let mut triggers = Vec::new();
    for mut r in sqlx::query!(
        "SELECT base_id, base_type, required_charge_count, charge_cooldown_seconds, \
         reset_charge_after_death, charge_type, trigger_success_rate, execution_type, \
         executed_magic_id, charge_lifetime_seconds FROM content.magic_trigger ORDER BY base_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicTrigger RowKey::one(r.base_id),
            r {
                i32: required_charge_count trigger_success_rate;
                f32: charge_cooldown_seconds charge_lifetime_seconds;
            }
        );
        let resets_on_death = match r.reset_charge_after_death {
            0 => false,
            1 => true,
            other => {
                return Err(invalid_text(
                    TRIGGER,
                    "reset_charge_after_death",
                    &other.to_string(),
                ));
            }
        };
        triggers.push(MagicTrigger {
            base_id: MagicTriggerId(r.base_id),
            base_type: enum_value(TRIGGER, "base_type", r.base_type)?,
            required_charge_count: r.required_charge_count,
            charge_cooldown: seconds(
                TRIGGER,
                "charge_cooldown_seconds",
                r.charge_cooldown_seconds,
            )?,
            resets_on_death,
            charge_type: enum_value(TRIGGER, "charge_type", r.charge_type)?,
            trigger_success_rate: r.trigger_success_rate,
            execution_type: enum_value(TRIGGER, "execution_type", r.execution_type)?,
            executed_magic: (r.executed_magic_id != 0).then_some(MagicId(r.executed_magic_id)),
            charge_lifetime: seconds(
                TRIGGER,
                "charge_lifetime_seconds",
                r.charge_lifetime_seconds,
            )?,
        });
    }

    let mut pages: BTreeMap<i32, Vec<MagicId>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT skill_page_id, magic_id FROM content.skill_tree_page_skill \
         ORDER BY skill_page_id, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        pages
            .entry(r.skill_page_id)
            .or_default()
            .push(MagicId(r.magic_id));
    }
    let tree = SkillTreeTable::new(table.defs(), pages).map_err(|(magic_id, points)| {
        invalid_text(
            MAGIC,
            "required_skill_points",
            &format!("magic {} needs {points}", magic_id.0),
        )
    })?;
    Ok((table, MagicTriggerTable::new(triggers), tree))
}

fn setting(player: Option<i32>, monster: Option<i32>) -> DamagePercentSetting {
    DamagePercentSetting {
        player_damage_percent: player,
        monster_damage_percent: monster,
    }
}

/// Every effect row with its operator settings.
async fn read_effects(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<EffectRows, ContentError> {
    let mut e = EffectRows::default();
    for mut r in sqlx::query!(
        "SELECT t.magic_id, t.attack_type, t.hit_rate, t.hit, t.hit_against_warriors, \
         t.hit_against_rogues, t.hit_against_mages, t.hit_against_priests, t.hit_against_kurians, \
         t.hit_against_attacker_priests, t.area_range, t.additional_damage, \
         t.additional_damage_against_warriors, t.additional_damage_against_rogues, \
         t.additional_damage_against_mages, t.additional_damage_against_priests, \
         t.additional_damage_against_kurians, t.additional_damage_against_attacker_priests, \
         t.combo_damage, t.combo_type, \
         s.player_damage_percent AS \"player_damage_percent?\", \
         s.monster_damage_percent AS \"monster_damage_percent?\" FROM content.magic_type_1 t \
         LEFT JOIN content.magic_type_1_server_setting s USING (magic_id) ORDER BY t.magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType1 RowKey::one(r.magic_id),
            r {
                i32: hit_rate hit hit_against_warriors hit_against_rogues hit_against_mages
                    hit_against_priests hit_against_kurians hit_against_attacker_priests
                    area_range;
            }
        );
        e.melee.push(MagicType1 {
            magic_id: MagicId(r.magic_id),
            attack_type: u8::try_from(r.attack_type).map_err(|_| {
                invalid_text("magic_type_1", "attack_type", &r.attack_type.to_string())
            })?,
            hit_rate: r.hit_rate,
            hit_percent: r.hit,
            hit_against: PerClass {
                warriors: r.hit_against_warriors,
                rogues: r.hit_against_rogues,
                mages: r.hit_against_mages,
                priests: r.hit_against_priests,
                kurians: r.hit_against_kurians,
            },
            hit_against_attacker_priests: r.hit_against_attacker_priests,
            area_range: RawAreaRange(r.area_range),
            additional_damage: r.additional_damage,
            additional_damage_against: PerClass {
                warriors: r.additional_damage_against_warriors,
                rogues: r.additional_damage_against_rogues,
                mages: r.additional_damage_against_mages,
                priests: r.additional_damage_against_priests,
                kurians: r.additional_damage_against_kurians,
            },
            additional_damage_against_attacker_priests: r
                .additional_damage_against_attacker_priests,
            combo_damage: r.combo_damage,
            combo_type: r.combo_type,
            setting: setting(r.player_damage_percent, r.monster_damage_percent),
        });
    }
    for mut r in sqlx::query!(
        "SELECT t.magic_id, t.hit_type, t.hit_rate, t.additional_range, t.required_arrow_count, \
         t.additional_damage_against_warriors, t.additional_damage_against_rogues, \
         t.additional_damage_against_mages, t.additional_damage_against_priests, \
         t.additional_damage_against_kurians, \
         s.player_damage_percent AS \"player_damage_percent?\", \
         s.monster_damage_percent AS \"monster_damage_percent?\" FROM content.magic_type_2 t \
         LEFT JOIN content.magic_type_2_server_setting s USING (magic_id) ORDER BY t.magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType2 RowKey::one(r.magic_id),
            r {
                i32: hit_rate additional_range required_arrow_count
                    additional_damage_against_warriors additional_damage_against_rogues
                    additional_damage_against_mages additional_damage_against_priests
                    additional_damage_against_kurians;
            }
        );
        e.arrow.push(MagicType2 {
            magic_id: MagicId(r.magic_id),
            hit_type: r.hit_type,
            hit_rate: r.hit_rate,
            additional_range: r.additional_range,
            required_arrow_count: r.required_arrow_count,
            additional_damage_against: PerClass {
                warriors: r.additional_damage_against_warriors,
                rogues: r.additional_damage_against_rogues,
                mages: r.additional_damage_against_mages,
                priests: r.additional_damage_against_priests,
                kurians: r.additional_damage_against_kurians,
            },
            setting: setting(r.player_damage_percent, r.monster_damage_percent),
        });
    }
    for mut r in sqlx::query!(
        "SELECT t.magic_id, t.direct_type, t.first_damage, t.damage_over_time, t.radius, \
         t.duration_seconds, t.element, t.end_damage, \
         s.player_damage_percent AS \"player_damage_percent?\", \
         s.monster_damage_percent AS \"monster_damage_percent?\" FROM content.magic_type_3 t \
         LEFT JOIN content.magic_type_3_server_setting s USING (magic_id) ORDER BY t.magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType3 RowKey::one(r.magic_id),
            r {
                i32: first_damage end_damage damage_over_time radius duration_seconds;
            }
        );
        e.vital.push(MagicType3 {
            magic_id: MagicId(r.magic_id),
            direct_type: r.direct_type,
            first_damage: r.first_damage,
            damage_over_time: r.damage_over_time,
            radius_cm: unsigned("magic_type_3", "radius", r.radius)?,
            duration_seconds: unsigned("magic_type_3", "duration_seconds", r.duration_seconds)?,
            element: r.element,
            end_damage: r.end_damage,
            setting: setting(r.player_damage_percent, r.monster_damage_percent),
        });
    }
    for mut r in sqlx::query!(
        "SELECT t.magic_id, t.buff_type, t.radius, t.duration_seconds, t.attack_speed_percent, \
         t.movement_speed_percent, t.defense, t.defense_percent, t.maximum_health, \
         t.maximum_health_percent, t.maximum_mana, t.maximum_mana_percent, \
         t.strength, t.stamina, t.dexterity, \
         t.intelligence, t.charisma, t.fire_resistance, t.cold_resistance, \
         t.lightning_resistance, t.magic_resistance, t.disease_resistance, t.poison_resistance, \
         t.attack, t.magic_attack, t.special_amount, t.hit_rate, t.avoid_rate, \
         t.experience_percent, \
         s.is_passive_ability AS \"is_passive_ability?\" FROM content.magic_type_4 t \
         LEFT JOIN content.magic_type_4_server_setting s USING (magic_id) ORDER BY t.magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType4 RowKey::one(r.magic_id),
            r {
                i32: radius duration_seconds attack_speed_percent movement_speed_percent defense
                    defense_percent maximum_health maximum_health_percent maximum_mana strength
                    stamina dexterity intelligence charisma fire_resistance cold_resistance
                    lightning_resistance magic_resistance disease_resistance poison_resistance
                    attack magic_attack special_amount;
            }
        );
        e.buff.push(MagicType4 {
            magic_id: MagicId(r.magic_id),
            buff_type: r.buff_type,
            radius_cm: unsigned("magic_type_4", "radius", r.radius)?,
            duration_seconds: unsigned("magic_type_4", "duration_seconds", r.duration_seconds)?,
            attack_speed_percent: r.attack_speed_percent,
            movement_speed_percent: r.movement_speed_percent,
            defense: r.defense,
            defense_percent: r.defense_percent,
            maximum_health: r.maximum_health,
            maximum_health_percent: r.maximum_health_percent,
            maximum_mana: r.maximum_mana,
            maximum_mana_percent: r.maximum_mana_percent,
            strength: r.strength,
            stamina: r.stamina,
            dexterity: r.dexterity,
            intelligence: r.intelligence,
            charisma: r.charisma,
            resistances: BuffResistances {
                fire: r.fire_resistance,
                cold: r.cold_resistance,
                lightning: r.lightning_resistance,
                magic: r.magic_resistance,
                disease: r.disease_resistance,
                poison: r.poison_resistance,
            },
            attack: r.attack,
            magic_attack: r.magic_attack,
            special_amount: r.special_amount,
            hit_rate: r.hit_rate,
            avoid_rate: r.avoid_rate,
            experience_percent: r.experience_percent,
            is_passive_ability: r.is_passive_ability,
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, recover_type, experience_recovery_percent, required_stone_count \
         FROM content.magic_type_5 ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType5 RowKey::one(r.magic_id),
            r {
                i32: experience_recovery_percent required_stone_count;
            }
        );
        e.cure.push(MagicType5 {
            magic_id: MagicId(r.magic_id),
            recover_type: r.recover_type,
            experience_recovery_percent: r.experience_recovery_percent,
            required_stone_count: r.required_stone_count,
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, name, size, duration, skill_success_rate FROM content.magic_type_6 \
         ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType6 RowKey::one(r.magic_id),
            r {
                i32: size duration skill_success_rate;
            }
        );
        e.transform.push(MagicType6 {
            magic_id: MagicId(r.magic_id),
            name: r.name,
            size_percent: r.size,
            duration_seconds: r.duration,
            skill_success_rate_percent: r.skill_success_rate,
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, target_change, radius, duration_seconds FROM content.magic_type_7 \
         ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType7 RowKey::one(r.magic_id),
            r {
                i32: radius duration_seconds;
            }
        );
        e.control.push(MagicType7 {
            magic_id: MagicId(r.magic_id),
            target_change: r.target_change,
            radius_cm: unsigned("magic_type_7", "radius", r.radius)?,
            duration_seconds: unsigned("magic_type_7", "duration_seconds", r.duration_seconds)?,
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, warp_type, radius FROM content.magic_type_8 ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType8 RowKey::one(r.magic_id),
            r {
                i32: radius;
            }
        );
        e.warp.push(MagicType8 {
            magic_id: MagicId(r.magic_id),
            warp_type: r.warp_type,
            distance: RawWarpDistance(r.radius),
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, state_change, radius, vision, duration_seconds FROM content.magic_type_9 \
         ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType9 RowKey::one(r.magic_id),
            r {
                i32: duration_seconds;
            }
        );
        e.stealth.push(MagicType9 {
            magic_id: MagicId(r.magic_id),
            state_change: r.state_change,
            radius: RawDetectionRadius(r.radius),
            vision: r.vision,
            duration_seconds: unsigned("magic_type_9", "duration_seconds", r.duration_seconds)?,
        });
    }
    for mut r in sqlx::query!(
        "SELECT magic_id, action_id, action_type, lifetime, radius FROM content.magic_type_18 \
         ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        lay!(
            layer,
            MagicType18 RowKey::one(r.magic_id),
            r {
                f32: lifetime;
            }
        );
        e.actor.push(MagicType18 {
            magic_id: MagicId(r.magic_id),
            action_id: r.action_id,
            action_type: r.action_type,
            lifetime: RawActorLifetime(r.lifetime),
            radius: RawActorRadius(r.radius),
        });
    }
    for r in sqlx::query!(
        "SELECT action_id, actor_type, actor_class FROM content.skill_actor ORDER BY action_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        e.skill_actor.push(SkillActorDef {
            action_id: r.action_id,
            actor_type: r.actor_type,
            shape: crate::blueprint_shape(&r.actor_class),
        });
    }
    Ok(e)
}

/// The skill pools of the item triggers (`content.trigger_skill_pool_skill`); a negative share stops the boot.
pub(super) async fn read_trigger_pools(
    conn: &mut PgConnection,
) -> Result<TriggerPoolTable, ContentError> {
    let mut rows = Vec::new();
    for r in sqlx::query!(
        "SELECT trigger_pool_id, position, magic_id, trigger_rate \
         FROM content.trigger_skill_pool_skill ORDER BY trigger_pool_id, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        rows.push((
            TriggerPoolId(r.trigger_pool_id),
            r.position,
            PoolSkill {
                magic: MagicId(r.magic_id),
                share: unsigned("trigger_skill_pool_skill", "trigger_rate", r.trigger_rate)?,
            },
        ));
    }
    Ok(TriggerPoolTable::new(rows))
}
