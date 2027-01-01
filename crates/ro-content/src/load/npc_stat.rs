//! Loading `content.npc_stat` with the status of every loaded value (`npc_stat_value_status`).

use std::collections::BTreeMap;

use ro_util::NpcId;
use sqlx::PgConnection;

use super::edits::lay;
use super::{enum_value, status};
use crate::drop::BoxMode;
use crate::magic::MagicId;
use crate::npc_stat::{
    DropLevelLimit, NpcResistances, NpcStat, NpcStatTable, NpcWeaponResistances, RawAttackDelay,
    RawNpcSpeed, Stat,
};
use crate::overrides::{OverrideLayer, RowKey};
use crate::{ContentError, InvalidValue, ValueStatus};

const TABLE: &str = "npc_stat";
const STATUS_TABLE: &str = "npc_stat_value_status";

/// The status rows of every NPC: (npc, column) → status.
struct Statuses(BTreeMap<(i32, String), ValueStatus>);

impl Statuses {
    /// `value` of `npc`'s `column` with its status; a value without a status row stops the boot (a
    /// missing guessed row must never read as observed, R-PROTO-10).
    fn stat<S, T>(
        &self,
        npc: i32,
        column: &'static str,
        value: Option<S>,
        convert: impl FnOnce(S) -> Result<T, ContentError>,
    ) -> Result<Option<Stat<T>>, ContentError> {
        let Some(stored) = value else {
            return Ok(None);
        };
        let status = self
            .0
            .get(&(npc, column.to_owned()))
            .copied()
            .ok_or_else(|| ContentError::InvalidValue {
                table: STATUS_TABLE,
                column: "column_name",
                value: InvalidValue::Text(format!("npc {npc} has no status row for {column}")),
            })?;
        Ok(Some(Stat {
            value: convert(stored)?,
            status,
        }))
    }
}

fn same<T>(value: T) -> Result<T, ContentError> {
    Ok(value)
}

fn byte(column: &'static str) -> impl FnOnce(i16) -> Result<u8, ContentError> {
    move |value| {
        u8::try_from(value).map_err(|_| ContentError::InvalidValue {
            table: TABLE,
            column,
            value: InvalidValue::Number(i64::from(value)),
        })
    }
}

/// Every `content.npc_stat` row with the status of each value it loads (npc_stat.md).
pub(super) async fn read_npc_stats(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<NpcStatTable, ContentError> {
    let rows = sqlx::query!(
        "SELECT npc_id, column_name, value_status FROM content.npc_stat_value_status \
         ORDER BY npc_id, column_name"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut statuses = BTreeMap::new();
    for r in rows {
        statuses.insert(
            (r.npc_id, r.column_name),
            status(STATUS_TABLE, "value_status", &r.value_status)?,
        );
    }
    let s = Statuses(statuses);
    let rows = sqlx::query!(
        "SELECT npc_id, name, npc_type, family_type, npc_rank, title, selling_group, level, experience, \
         loyalty, maximum_health, maximum_mana, attack, defense, hit_rate, evade_rate, damage, \
         attack_delay, speed, speed_1, speed_2, speed_3, magic_1_id, magic_2_id, magic_3_id, \
         fire_resistance, cold_resistance, lightning_resistance, magic_resistance, \
         disease_resistance, poison_resistance, search_range, attack_range, tracing_range, money, \
         item, dagger_resistance, sword_resistance, axe_resistance, mace_resistance, \
         spear_resistance, bow_resistance, jamadar_resistance, mage_magic_resistance, \
         maximum_gold_drop_level, maximum_experience_drop_level, action_point, box_drop_type, \
         quest_task_up_type \
         FROM content.npc_stat ORDER BY npc_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut stats = Vec::with_capacity(rows.len());
    for mut r in rows {
        let n = r.npc_id;
        lay!(
            layer,
            NpcStat RowKey::one(n),
            r {
                optional_i32: level maximum_health maximum_mana defense hit_rate evade_rate damage
                    fire_resistance cold_resistance lightning_resistance magic_resistance
                    disease_resistance poison_resistance dagger_resistance sword_resistance
                    axe_resistance mace_resistance spear_resistance bow_resistance
                    jamadar_resistance mage_magic_resistance maximum_gold_drop_level
                    maximum_experience_drop_level action_point;
                optional_f32: experience loyalty attack_range money;
            }
        );
        // `(f32) m_sHitRate`: the client's own conversion of the integer rate (fpl §9.2).
        let rate = |v: i32| -> Result<f32, ContentError> { Ok(v as f32) };
        stats.push(NpcStat {
            npc_id: NpcId(n),
            name: s.stat(n, "name", r.name.take(), same)?,
            npc_type: s.stat(n, "npc_type", r.npc_type, byte("npc_type"))?,
            family_type: s.stat(n, "family_type", r.family_type, |v| Ok(i32::from(v)))?,
            rank: s.stat(n, "npc_rank", r.npc_rank, |v| Ok(i32::from(v)))?,
            title: s.stat(n, "title", r.title, |v| Ok(i32::from(v)))?,
            selling_group: s.stat(n, "selling_group", r.selling_group, same)?,
            level: s.stat(n, "level", r.level, same)?,
            experience: s.stat(n, "experience", r.experience, same)?,
            loyalty: s.stat(n, "loyalty", r.loyalty, same)?,
            maximum_health: s.stat(n, "maximum_health", r.maximum_health, same)?,
            maximum_mana: s.stat(n, "maximum_mana", r.maximum_mana, same)?,
            attack: s.stat(n, "attack", r.attack, same)?,
            defense: s.stat(n, "defense", r.defense, same)?,
            hit_rate: s.stat(n, "hit_rate", r.hit_rate, rate)?,
            evade_rate: s.stat(n, "evade_rate", r.evade_rate, rate)?,
            damage: s.stat(n, "damage", r.damage, same)?,
            attack_delay: s.stat(n, "attack_delay", r.attack_delay, |v| Ok(RawAttackDelay(v)))?,
            speeds: [
                s.stat(n, "speed", r.speed, |v| Ok(RawNpcSpeed(v)))?,
                s.stat(n, "speed_1", r.speed_1, |v| Ok(RawNpcSpeed(v)))?,
                s.stat(n, "speed_2", r.speed_2, |v| Ok(RawNpcSpeed(v)))?,
                s.stat(n, "speed_3", r.speed_3, |v| Ok(RawNpcSpeed(v)))?,
            ],
            magic: [
                s.stat(n, "magic_1_id", r.magic_1_id, |v| Ok(MagicId(v)))?,
                s.stat(n, "magic_2_id", r.magic_2_id, |v| Ok(MagicId(v)))?,
                s.stat(n, "magic_3_id", r.magic_3_id, |v| Ok(MagicId(v)))?,
            ],
            resistances: NpcResistances {
                fire: s.stat(n, "fire_resistance", r.fire_resistance, same)?,
                cold: s.stat(n, "cold_resistance", r.cold_resistance, same)?,
                lightning: s.stat(n, "lightning_resistance", r.lightning_resistance, same)?,
                magic: s.stat(n, "magic_resistance", r.magic_resistance, same)?,
                disease: s.stat(n, "disease_resistance", r.disease_resistance, same)?,
                poison: s.stat(n, "poison_resistance", r.poison_resistance, same)?,
            },
            weapon_resistances: NpcWeaponResistances {
                dagger: s.stat(n, "dagger_resistance", r.dagger_resistance, same)?,
                sword: s.stat(n, "sword_resistance", r.sword_resistance, same)?,
                axe: s.stat(n, "axe_resistance", r.axe_resistance, same)?,
                mace: s.stat(n, "mace_resistance", r.mace_resistance, same)?,
                spear: s.stat(n, "spear_resistance", r.spear_resistance, same)?,
                bow: s.stat(n, "bow_resistance", r.bow_resistance, same)?,
                jamadar: s.stat(n, "jamadar_resistance", r.jamadar_resistance, same)?,
                mage_magic: s.stat(n, "mage_magic_resistance", r.mage_magic_resistance, same)?,
            },
            search_range_cm: s.stat(n, "search_range", r.search_range, same)?,
            attack_range_cm: s.stat(n, "attack_range", r.attack_range, same)?,
            tracing_range_cm: s.stat(n, "tracing_range", r.tracing_range, same)?,
            money: s.stat(n, "money", r.money, same)?,
            box_mode: s.stat(n, "item", r.item, |v| Ok(BoxMode::from_stored(v)))?,
            maximum_gold_drop_level: s.stat(
                n,
                "maximum_gold_drop_level",
                r.maximum_gold_drop_level,
                |v| Ok(DropLevelLimit::from_stored(v)),
            )?,
            maximum_experience_drop_level: s.stat(
                n,
                "maximum_experience_drop_level",
                r.maximum_experience_drop_level,
                |v| Ok(DropLevelLimit::from_stored(v)),
            )?,
            action_point: s.stat(n, "action_point", r.action_point, same)?,
            box_drop_type: s.stat(n, "box_drop_type", r.box_drop_type, byte("box_drop_type"))?,
            quest_task_up_type: s.stat(n, "quest_task_up_type", r.quest_task_up_type, |v| {
                enum_value(TABLE, "quest_task_up_type", v)
            })?,
        });
    }
    Ok(NpcStatTable::new(stats))
}
