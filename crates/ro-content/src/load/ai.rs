//! Loading the AI tables (`content.npc_ai_setting`, `npc_ai_behavior`, `npc_ai_trigger`,
//! `npc_agree_mode`, `npc_agree_spawn`, the measured turn waits of `npc_turn_wait`, the skill waits of
//! `npc_template` and `npc_template_variant`) and flattening them into one profile per row
//! ([`crate::ai`]).

use std::collections::BTreeMap;
use std::time::Duration;

use ro_util::NpcId;
use sqlx::PgConnection;

use super::{enum_value, invalid_text};
use crate::ai::{
    AgreeNumbers, AgreeSpawn, AgreeTurn, AiProfileTable, AiRowParts, AiSettingRow, AiTriggerRow,
    GroupSetting, RawAiDelay, RawAiSpeed, SkillWait, Wander, config, flatten, list, overfull_stage,
};
use crate::magic::MagicId;
use crate::{ContentError, InvalidValue};

const SETTING: &str = "npc_ai_setting";
const BEHAVIOR: &str = "npc_ai_behavior";
const TRIGGER: &str = "npc_ai_trigger";
const MODE: &str = "npc_agree_mode";
const TURN_WAIT: &str = "npc_turn_wait";
const TEMPLATE: &str = "npc_template";

/// `npc_ai_behavior.animation_count` of a row imported before content migration 0038 added the
/// column: the migration's placeholder, which no list length can be. The content must be imported
/// again.
const ANIMATION_COUNT_NOT_IMPORTED: i16 = -1;
/// The content migration that added `npc_ai_behavior.animation_count`.
const ANIMATION_COUNT_MIGRATION: &str = "0038";

/// The largest leash the loader accepts, cm (10,000 km): a sanity bound far above every row (the
/// largest is 20,000), so that the whole-number conversion below cannot overflow.
const LEASH_MAXIMUM_CM: f32 = 1.0e9;

/// A setting distance in cm: finite and not negative, else the boot stops.
fn distance(column: &'static str, value: f32) -> Result<f32, ContentError> {
    if value.is_finite() && value >= 0.0 {
        Ok(value)
    } else {
        Err(invalid_text(SETTING, column, &value.to_string()))
    }
}

/// A NULL where the trigger's list needs a value: the boot stops, no default is taken.
fn missing(
    column: &'static str,
    row: &str,
    configuration: &str,
    list: &str,
    index: i16,
) -> ContentError {
    invalid_text(
        TRIGGER,
        column,
        &format!("{row} {configuration} {list} {index}: NULL"),
    )
}

/// `idle_maximum_slot_distance` as a whole number of cm; 0 = the row sets no leash.
fn leash(value: f32) -> Result<Option<u32>, ContentError> {
    if !value.is_finite() || value < 0.0 || value.fract() != 0.0 || value > LEASH_MAXIMUM_CM {
        return Err(invalid_text(
            SETTING,
            "idle_maximum_slot_distance",
            &value.to_string(),
        ));
    }
    #[allow(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "whole, not negative and below LEASH_MAXIMUM_CM (checked above)"
    )]
    let cm = value as u32;
    Ok((cm != 0).then_some(cm))
}

/// Every AI profile, templates and variants.
pub(super) async fn read_ai_profiles(
    conn: &mut PgConnection,
) -> Result<AiProfileTable, ContentError> {
    let mut waits: BTreeMap<String, SkillWait> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT npc_id::text AS \"row_name!\", melee_skill_wait_delay_minimum, \
         melee_skill_wait_delay_maximum, range_skill_delay_minimum, range_skill_delay_maximum \
         FROM content.npc_template \
         UNION ALL SELECT row_name, melee_skill_wait_delay_minimum, melee_skill_wait_delay_maximum, \
         range_skill_delay_minimum, range_skill_delay_maximum FROM content.npc_template_variant"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        // The four columns are NOT NULL in both tables; the UNION only hides that from the
        // query's type check.
        let (Some(melee_min), Some(melee_max), Some(ranged_min), Some(ranged_max)) = (
            r.melee_skill_wait_delay_minimum,
            r.melee_skill_wait_delay_maximum,
            r.range_skill_delay_minimum,
            r.range_skill_delay_maximum,
        ) else {
            return Err(invalid_text(TEMPLATE, "melee_skill_wait_delay_minimum", &r.row_name));
        };
        waits.insert(
            r.row_name,
            SkillWait {
                melee_min: RawAiDelay(melee_min),
                melee_max: RawAiDelay(melee_max),
                ranged_min: RawAiDelay(ranged_min),
                ranged_max: RawAiDelay(ranged_max),
            },
        );
    }

    let mut speeds: BTreeMap<String, Vec<(String, RawAiSpeed)>> = BTreeMap::new();
    let mut melee_montages: BTreeMap<String, u8> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT row_name, behavior_configuration, movement_speed, animation_count \
         FROM content.npc_ai_behavior ORDER BY row_name, behavior_configuration"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        // Content 0038 gave the rows of an earlier import a placeholder, not a length: a 0 would
        // silently send no s2c 0x26, so the boot stops and names the re-import.
        if r.animation_count == ANIMATION_COUNT_NOT_IMPORTED {
            return Err(ContentError::ImportedBeforeMigration {
                table: BEHAVIOR,
                column: "animation_count",
                row: r.row_name,
                migration: ANIMATION_COUNT_MIGRATION,
            });
        }
        if r.behavior_configuration == config::ATTACK_MELEE {
            // The length of a montage list: a negative or oversized one is refused, never clamped.
            let count =
                u8::try_from(r.animation_count).map_err(|_| ContentError::InvalidValue {
                    table: BEHAVIOR,
                    column: "animation_count",
                    value: InvalidValue::Number(i64::from(r.animation_count)),
                })?;
            melee_montages.insert(r.row_name.clone(), count);
        }
        speeds
            .entry(r.row_name)
            .or_default()
            .push((r.behavior_configuration, RawAiSpeed(r.movement_speed)));
    }

    let mut triggers: BTreeMap<String, Vec<AiTriggerRow>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT row_name, behavior_configuration, trigger_list, trigger_index, actor_tag, \
         behavior_to, distance, line_of_sight, scan_type, message_tag FROM content.npc_ai_trigger \
         ORDER BY row_name, behavior_configuration, trigger_list, trigger_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let at = |column| {
            missing(
                column,
                &r.row_name,
                &r.behavior_configuration,
                &r.trigger_list,
                r.trigger_index,
            )
        };
        match r.trigger_list.as_str() {
            list::WITHIN | list::BEYOND => {
                if r.actor_tag.is_none() {
                    return Err(at("actor_tag"));
                }
                if !r.distance.is_some_and(|d| d.is_finite() && d >= 0.0) {
                    return Err(at("distance"));
                }
                if r.line_of_sight.is_none() {
                    return Err(at("line_of_sight"));
                }
                if r.scan_type.is_none() {
                    return Err(at("scan_type"));
                }
            }
            list::MESSAGE => {
                if r.message_tag.is_none() {
                    return Err(at("message_tag"));
                }
            }
            other => return Err(invalid_text(TRIGGER, "trigger_list", other)),
        }
        triggers.entry(r.row_name).or_default().push(AiTriggerRow {
            configuration: r.behavior_configuration,
            list: r.trigger_list,
            actor_tag: r.actor_tag,
            to: enum_value(TRIGGER, "behavior_to", r.behavior_to)?,
            distance_cm: r.distance,
            line_of_sight: r.line_of_sight,
            scan_type: r
                .scan_type
                .map(|v| enum_value(TRIGGER, "scan_type", v))
                .transpose()?,
            message: r
                .message_tag
                .map(|v| enum_value(TRIGGER, "message_tag", v))
                .transpose()?,
        });
    }

    let mut spawns: BTreeMap<(String, i16, i16), Vec<AgreeSpawn>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT row_name, turn_index, mode_index, spawn_npc_id, spawn_monster_count \
         FROM content.npc_agree_spawn ORDER BY row_name, turn_index, mode_index, spawn_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        spawns
            .entry((r.row_name, r.turn_index, r.mode_index))
            .or_default()
            .push(AgreeSpawn {
                npc: NpcId(r.spawn_npc_id),
                count: r.spawn_monster_count,
            });
    }
    // The measured waits (K407 (4)), by row name and skill. A row that names no turn of the build changes
    // nothing: a database without the import still boots.
    let mut measured: BTreeMap<String, BTreeMap<i32, (Duration, Duration)>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT row_name, magic_id, minimum_wait_milliseconds, maximum_wait_milliseconds \
         FROM content.npc_turn_wait ORDER BY row_name, magic_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let ms = |column: &'static str, value: i32| {
            u64::try_from(value)
                .ok()
                .filter(|ms| *ms > 0)
                .map(Duration::from_millis)
                .ok_or(ContentError::InvalidValue {
                    table: TURN_WAIT,
                    column,
                    value: InvalidValue::Number(i64::from(value)),
                })
        };
        let low = ms("minimum_wait_milliseconds", r.minimum_wait_milliseconds)?;
        let high = ms("maximum_wait_milliseconds", r.maximum_wait_milliseconds)?;
        if low > high {
            return Err(invalid_text(
                TURN_WAIT,
                "maximum_wait_milliseconds",
                &format!("{} {}: below the minimum", r.row_name, r.magic_id),
            ));
        }
        measured
            .entry(r.row_name)
            .or_default()
            .insert(r.magic_id, (low, high));
    }
    let mut turns: BTreeMap<String, Vec<AgreeTurn>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT row_name, turn_index, mode_index, trigger_info, mode, magic_id, \
         maximum_trigger_count, is_debuff_agree_mode, health_threshold, minimum_health_threshold, \
         health_trigger_minimum_wait_seconds, \
         health_trigger_maximum_wait_seconds, trigger_wait_seconds, random_minimum_wait_seconds, \
         random_maximum_wait_seconds, range_agree_distance, range_agree_minimum_wait_seconds, \
         range_agree_maximum_wait_seconds, region_skill_count, trigger_radius, \
         trigger_animation_path, trigger_effect_path, trigger_niagara_path \
         FROM content.npc_agree_mode \
         ORDER BY row_name, turn_index, mode_index"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let list = spawns
            .remove(&(r.row_name.clone(), r.turn_index, r.mode_index))
            .unwrap_or_default();
        let measured_waits = measured
            .get(&r.row_name)
            .and_then(|skills| skills.get(&r.magic_id))
            .copied();
        turns.entry(r.row_name).or_default().push(AgreeTurn {
            turn_index: r.turn_index,
            mode_index: r.mode_index,
            trigger: enum_value(MODE, "trigger_info", r.trigger_info)?,
            mode: enum_value(MODE, "mode", r.mode)?,
            magic: (r.magic_id != 0).then_some(MagicId(r.magic_id)),
            maximum_trigger_count: r.maximum_trigger_count,
            spawns: list,
            animation: r.trigger_animation_path.map(Into::into),
            mark: crate::ai::GroundMark {
                particle: r.trigger_effect_path.map(Into::into),
                niagara: r.trigger_niagara_path.map(Into::into),
            },
            numbers: AgreeNumbers {
                debuff_mode: r.is_debuff_agree_mode,
                health_high: r.health_threshold,
                health_low: r.minimum_health_threshold,
                health_waits_s: (
                    r.health_trigger_minimum_wait_seconds,
                    r.health_trigger_maximum_wait_seconds,
                ),
                wait_s: r.trigger_wait_seconds,
                random_waits_s: (r.random_minimum_wait_seconds, r.random_maximum_wait_seconds),
                reach_cm: r.range_agree_distance,
                range_waits_s: (
                    r.range_agree_minimum_wait_seconds,
                    r.range_agree_maximum_wait_seconds,
                ),
                places: r.region_skill_count,
                radius_cm: r.trigger_radius,
                measured_waits,
            },
        });
    }

    let rows = sqlx::query!(
        "SELECT row_name, npc_id, initial_behavior, attack_melee_distance, attack_ranged_distance, \
         flee_distance, idle_maximum_slot_distance, idle_type, \
         idle_maximum_random_location_distance, idle_random_location_delay, idle_group_type, \
         idle_group_radius, targets_consideration_radius, attack_require_line_of_sight \
         FROM content.npc_ai_setting ORDER BY row_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut profiles = Vec::with_capacity(rows.len());
    for r in rows {
        let setting = AiSettingRow {
            npc_id: NpcId(r.npc_id),
            initial_behavior: enum_value(SETTING, "initial_behavior", r.initial_behavior)?,
            melee_distance_cm: distance("attack_melee_distance", r.attack_melee_distance)?,
            ranged_distance_cm: distance("attack_ranged_distance", r.attack_ranged_distance)?,
            flee_distance_cm: distance("flee_distance", r.flee_distance)?,
            leash_cm: leash(r.idle_maximum_slot_distance)?,
            wander: Wander {
                kind: enum_value(SETTING, "idle_type", r.idle_type)?,
                radius_cm: distance(
                    "idle_maximum_random_location_distance",
                    r.idle_maximum_random_location_distance,
                )?,
                delay: RawAiDelay(r.idle_random_location_delay),
            },
            group: GroupSetting {
                kind: enum_value(SETTING, "idle_group_type", r.idle_group_type)?,
                radius_cm: distance("idle_group_radius", r.idle_group_radius)?,
            },
            consideration_radius_cm: distance(
                "targets_consideration_radius",
                r.targets_consideration_radius,
            )?,
            attack_requires_line_of_sight: r.attack_require_line_of_sight,
            row_name: r.row_name,
        };
        let npc = setting.npc_id;
        let row = setting.row_name.clone();
        // Every MonsterInfoDb row has an AttackMelee configuration (group 14f, all 1104). A row
        // without one has no montage list to bound the s2c 0x26 index: a refusal, never a default.
        let melee_attack_montage_count = melee_montages.remove(&row).ok_or_else(|| {
            invalid_text(
                BEHAVIOR,
                "behavior_configuration",
                &format!("{row}: no {} row", config::ATTACK_MELEE),
            )
        })?;
        let profile = flatten(AiRowParts {
            speeds: speeds.remove(&row).unwrap_or_default(),
            triggers: triggers.remove(&row).unwrap_or_default(),
            skill_wait: waits.get(&row).copied(),
            turns: turns.remove(&row).unwrap_or_default(),
            melee_attack_montage_count,
            setting,
        });
        // The AI keeps a fixed number of clocks for a health stage: a row beyond them would never
        // fire, so the boot names it.
        if let Some(stage) = overfull_stage(&profile.casts) {
            return Err(invalid_text(
                MODE,
                "turn_index",
                &format!("{row}: turn {stage}"),
            ));
        }
        profiles.push((npc, profile));
    }
    Ok(AiProfileTable::new(profiles))
}
