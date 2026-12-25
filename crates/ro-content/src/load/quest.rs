//! Loading the quests ([`crate::quest`]): `content.quest_map`, `quest` with its child tables, the
//! registrations and the server's switches, the two hash lists and the skill quests.

use std::collections::BTreeMap;

use ro_protocol::enums::EPremiumType;
use ro_util::{Exp, Gold, ItemId, NpcId, QuestHash, QuestId, QuestKey, ZoneId};
use sqlx::PgConnection;

use super::{enum_value, unsigned};
use crate::drop::Expiration;
use crate::item::ItemTable;
use crate::magic::MagicId;
use crate::npc::NpcTable;
use crate::quest::{
    BringTaskRow, BrokenQuest, EquipmentRequirement, KillTaskRow, Limits, PreviousQuest, Quest,
    QuestCatalog, QuestConditions, QuestOverride, QuestProblem, QuestRegistration, QuestRewards,
    QuestRows, QuestSwitch, QuestTasks, RawHourWindow, RegistrationType, RewardClass, RewardItem,
    SkillQuest, SkillQuestCost, SlotTeleport, ZoneBase,
};
use crate::{ContentError, InvalidValue, Nation};

/// The rows of a child table by quest, in the order of the query.
type ByQuest<T> = BTreeMap<i32, Vec<T>>;
/// The slot names of each task: (quest, task number) → names in slot order.
type SlotNames = BTreeMap<(i32, i16), Vec<String>>;

fn invalid(table: &'static str, column: &'static str, value: impl Into<i64>) -> ContentError {
    ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(value.into()),
    }
}

/// A stored number whose 0 means "none"; a negative one is refused.
fn optional(
    table: &'static str,
    column: &'static str,
    value: i32,
) -> Result<Option<u32>, ContentError> {
    Ok(Some(unsigned(table, column, value)?).filter(|number| *number != 0))
}

/// A stored reward or price; a negative one is refused.
fn amount(table: &'static str, column: &'static str, value: i64) -> Result<i64, ContentError> {
    if value < 0 {
        return Err(invalid(table, column, value));
    }
    Ok(value)
}

/// Every quest with what the catalog needs to answer for it.
pub(super) async fn read_quests(
    conn: &mut PgConnection,
    items: &ItemTable,
    npcs: &NpcTable,
) -> Result<QuestCatalog, ContentError> {
    let mut rows = QuestRows::default();
    read_quest_rows(conn, &mut rows).await?;
    rows.former_paths = sqlx::query!(
        "SELECT quest_path, quest_id FROM content.quest_map_former_path \
         ORDER BY replaced_in_build, quest_path"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| (row.quest_path, QuestId(row.quest_id)))
    .collect();
    rows.registrations = read_registrations(conn).await?;
    rows.switches = sqlx::query!(
        "SELECT quest_id, quest_type, npc_id, zone_base_id, is_offered \
         FROM content.quest_offer_switch ORDER BY quest_id, quest_type, npc_id, zone_base_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        // The table's check allows only the types the switch knows.
        let kind = RegistrationType::from_stored(i32::from(row.quest_type))
            .ok_or_else(|| invalid("quest_offer_switch", "quest_type", row.quest_type))?;
        Ok(QuestSwitch {
            quest: QuestId(row.quest_id),
            kind,
            npc: (row.npc_id != 0).then_some(NpcId(row.npc_id)),
            zone: ZoneBase(row.zone_base_id),
            is_offered: row.is_offered,
        })
    })
    .collect::<Result<_, ContentError>>()?;
    for row in sqlx::query!(
        "SELECT quest_id, repeat_hours FROM content.quest_rule_override ORDER BY quest_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let hours = row.repeat_hours;
        rows.overrides.push(QuestOverride {
            quest: QuestId(row.quest_id),
            repeat_hours: hours
                .map(|hours| unsigned("quest_rule_override", "repeat_hours", hours))
                .transpose()?,
        });
    }
    rows.disabled_hashes =
        sqlx::query_scalar!("SELECT quest_hash FROM content.quest_disabled_hash")
            .fetch_all(&mut *conn)
            .await?
            .into_iter()
            .map(QuestHash)
            .collect();
    rows.reset_hashes = sqlx::query_scalar!("SELECT quest_hash FROM content.quest_reset_hash")
        .fetch_all(&mut *conn)
        .await?
        .into_iter()
        .map(QuestHash)
        .collect();
    rows.skill_quests = read_skill_quests(conn).await?;
    QuestCatalog::new(rows, items, npcs)
}

/// `content.quest` with its children. A quest that is broken in its own rows goes into
/// [`QuestRows::broken`] with every reason instead of stopping at the first one.
async fn read_quest_rows(
    conn: &mut PgConnection,
    rows: &mut QuestRows,
) -> Result<(), ContentError> {
    const TABLE: &str = "quest";
    let mut kills = read_kill_tasks(conn).await?;
    let mut brings = read_bring_tasks(conn).await?;
    let mut rewards = read_rewards(conn).await?;
    let mut equipment = read_equipment(conn).await?;
    let mut premiums: ByQuest<EPremiumType> = ByQuest::new();
    for row in sqlx::query!(
        "SELECT quest_id, premium_type FROM content.quest_required_premium \
         ORDER BY quest_id, premium_type"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let premium = enum_value("quest_required_premium", "premium_type", row.premium_type)?;
        premiums.entry(row.quest_id).or_default().push(premium);
    }
    let mut zones: ByQuest<ZoneId> = ByQuest::new();
    for row in sqlx::query!(
        "SELECT quest_id, zone_id FROM content.quest_required_zone ORDER BY quest_id, zone_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let list = zones.entry(row.quest_id).or_default();
        list.push(ZoneId(row.zone_id));
    }

    let quests = sqlx::query!(
        r#"SELECT q.quest_id, m.quest_path, q.name, q.minimum_level, q.maximum_level,
                  q.repeat_hours, q.experience, q.experience_with_premium, q.gold, q.battle_point,
                  q.is_other_npc, q.is_party, q.is_only_solo, q.is_all_item_give, q.lock_quest_id,
                  (SELECT p.quest_hash FROM content.quest_map p
                   WHERE p.quest_id = q.lock_quest_id) AS "lock_quest_hash?",
                  q.quest_nation, q.is_account_quest,
                  q.regional_limit, q.quest_system_type, q.quest_expiration_minute,
                  q.is_auto_complete_quest, q.minimum_gear_score, q.maximum_gear_score,
                  q.minimum_action_points, q.maximum_action_points,
                  q.minimum_monthly_battle_points, q.maximum_monthly_battle_points,
                  q.is_repeatable_quest, q.is_teleportable_slot_quest, q.slot_teleport_cost_price,
                  q.slot_teleport_item_id, q.slot_teleport_add_cooldown, q.quest_hash,
                  q.friend_quest_hash
           FROM content.quest q
           JOIN content.quest_map m ON m.quest_id = q.quest_id
           ORDER BY q.quest_id"#
    )
    .fetch_all(&mut *conn)
    .await?;
    for row in quests {
        let id = row.quest_id;
        let (reward_numbers, reward_items) = rewards.remove(&id).unwrap_or_default();
        let tasks = QuestTasks::from_rows(
            kills.remove(&id).unwrap_or_default(),
            brings.remove(&id).unwrap_or_default(),
        );
        let key = QuestKey::from_asset_path(&row.quest_path);
        let mut problems = Vec::new();
        if key.is_err() {
            problems.push(QuestProblem::Path(row.quest_path.clone()));
        }
        if !(0_i16..).zip(&reward_numbers).all(|(place, n)| place == *n) {
            problems.push(QuestProblem::RewardNumbers(reward_numbers));
        }
        let (Ok(key), Ok(tasks), true) = (&key, &tasks, problems.is_empty()) else {
            problems.extend(tasks.err().unwrap_or_default());
            let key = key.map_or(row.quest_path, |key| key.to_string());
            rows.broken
                .extend(problems.into_iter().map(|problem| BrokenQuest {
                    quest: QuestId(id),
                    key: key.clone(),
                    problem,
                }));
            continue;
        };
        rows.quests.push(Quest {
            id: QuestId(id),
            key: key.clone(),
            asset_path: row.quest_path,
            name: row.name,
            hash: QuestHash(row.quest_hash),
            friend_hash: (row.friend_quest_hash != 0).then_some(QuestHash(row.friend_quest_hash)),
            nation: quest_nation(TABLE, row.quest_nation)?,
            previous: row.lock_quest_id.map(|previous| PreviousQuest {
                quest: QuestId(previous),
                hash: row.lock_quest_hash.map(QuestHash),
            }),
            conditions: QuestConditions {
                level: Limits::from_stored(row.minimum_level, row.maximum_level),
                gear_score: Limits::from_stored(row.minimum_gear_score, row.maximum_gear_score),
                action_points: Limits::from_stored(
                    row.minimum_action_points,
                    row.maximum_action_points,
                ),
                monthly_battle_points: Limits::from_stored(
                    row.minimum_monthly_battle_points,
                    row.maximum_monthly_battle_points,
                ),
                equipment: equipment.remove(&id).unwrap_or_default(),
                premiums: premiums.remove(&id).unwrap_or_default(),
                zones: zones.remove(&id).unwrap_or_default(),
                area: enum_value(TABLE, "regional_limit", row.regional_limit)?,
            },
            tasks: tasks.clone(),
            rewards: QuestRewards {
                experience: Exp(amount(TABLE, "experience", row.experience)?),
                premium_experience: Some(amount(
                    TABLE,
                    "experience_with_premium",
                    row.experience_with_premium,
                )?)
                .filter(|experience| *experience != 0)
                .map(Exp),
                gold: Gold(amount(TABLE, "gold", row.gold)?),
                battle_points: amount(TABLE, "battle_point", row.battle_point)?,
                gives_all_items: row.is_all_item_give,
                items: reward_items,
            },
            ends_at_other_npc: row.is_other_npc,
            system: enum_value(TABLE, "quest_system_type", row.quest_system_type)?,
            is_party: row.is_party,
            is_only_solo: row.is_only_solo,
            is_account_quest: row.is_account_quest,
            is_auto_complete: row.is_auto_complete_quest,
            is_repeatable: row.is_repeatable_quest,
            repeat_hours: optional(TABLE, "repeat_hours", row.repeat_hours)?,
            expiration_minutes: optional(
                TABLE,
                "quest_expiration_minute",
                row.quest_expiration_minute,
            )?,
            slot_teleport: if row.is_teleportable_slot_quest {
                let item = row.slot_teleport_item_id;
                Some(SlotTeleport {
                    price: Gold(amount(
                        TABLE,
                        "slot_teleport_cost_price",
                        row.slot_teleport_cost_price,
                    )?),
                    item: (item != 0).then_some(ItemId(item)),
                    cooldown_seconds: unsigned(
                        TABLE,
                        "slot_teleport_add_cooldown",
                        row.slot_teleport_add_cooldown,
                    )?,
                })
            } else {
                None
            },
        });
    }
    Ok(())
}

/// A quest belongs to one nation or to both; `Nation::None` (3) is no value of a quest.
fn quest_nation(table: &'static str, value: i16) -> Result<Nation, ContentError> {
    match enum_value::<Nation>(table, "quest_nation", value)? {
        Nation::None => Err(invalid(table, "quest_nation", value)),
        nation => Ok(nation),
    }
}

async fn read_kill_tasks(conn: &mut PgConnection) -> Result<ByQuest<KillTaskRow>, ContentError> {
    let mut slots = SlotNames::new();
    for row in sqlx::query!(
        "SELECT quest_id, task_number, slot_name FROM content.quest_kill_task_slot \
         ORDER BY quest_id, task_number, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let names = slots.entry((row.quest_id, row.task_number)).or_default();
        names.push(row.slot_name);
    }
    let mut tasks: ByQuest<KillTaskRow> = ByQuest::new();
    for row in sqlx::query!(
        "SELECT quest_id, task_number, character_to_kill_id, \
         secondary_alternative_character_to_kill_id, tertiary_alternative_character_to_kill_id, \
         quaternary_alternative_character_to_kill_id, fifth_alternate_character_to_kill_id, \
         sixth_alternate_character_to_kill_id, number_of_kills, is_hour_limited, \
         minimum_hour_limit, maximum_hour_limit \
         FROM content.quest_kill_task ORDER BY quest_id, task_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        tasks.entry(row.quest_id).or_default().push(KillTaskRow {
            number: row.task_number,
            targets: [
                row.character_to_kill_id,
                row.secondary_alternative_character_to_kill_id,
                row.tertiary_alternative_character_to_kill_id,
                row.quaternary_alternative_character_to_kill_id,
                row.fifth_alternate_character_to_kill_id,
                row.sixth_alternate_character_to_kill_id,
            ],
            kills: row.number_of_kills,
            hours: row.is_hour_limited.then_some(RawHourWindow {
                minimum: row.minimum_hour_limit,
                maximum: row.maximum_hour_limit,
            }),
            slot_names: slots
                .remove(&(row.quest_id, row.task_number))
                .unwrap_or_default(),
        });
    }
    Ok(tasks)
}

async fn read_bring_tasks(conn: &mut PgConnection) -> Result<ByQuest<BringTaskRow>, ContentError> {
    let mut slots = SlotNames::new();
    for row in sqlx::query!(
        "SELECT quest_id, task_number, slot_name FROM content.quest_bring_task_slot \
         ORDER BY quest_id, task_number, slot_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let names = slots.entry((row.quest_id, row.task_number)).or_default();
        names.push(row.slot_name);
    }
    let mut tasks: ByQuest<BringTaskRow> = ByQuest::new();
    for row in sqlx::query!(
        "SELECT quest_id, task_number, item_id, amount_to_bring FROM content.quest_bring_task \
         ORDER BY quest_id, task_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        tasks.entry(row.quest_id).or_default().push(BringTaskRow {
            number: row.task_number,
            item: row.item_id,
            amount: row.amount_to_bring,
            slot_names: slots
                .remove(&(row.quest_id, row.task_number))
                .unwrap_or_default(),
        });
    }
    Ok(tasks)
}

/// The reward items of each quest with their stored numbers.
async fn read_rewards(
    conn: &mut PgConnection,
) -> Result<BTreeMap<i32, (Vec<i16>, Vec<RewardItem>)>, ContentError> {
    const TABLE: &str = "quest_reward_item";
    let mut rewards: BTreeMap<i32, (Vec<i16>, Vec<RewardItem>)> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT quest_id, reward_number, item_id, amount, duration, player_class_type, give_flag, \
         expiration_time FROM content.quest_reward_item ORDER BY quest_id, reward_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let item = RewardItem {
            item: ItemId(row.item_id),
            amount: optional(TABLE, "amount", row.amount)?
                .ok_or_else(|| invalid(TABLE, "amount", row.amount))?,
            duration: optional(TABLE, "duration", row.duration)?,
            class: RewardClass::from_stored(row.player_class_type)
                .ok_or_else(|| invalid(TABLE, "player_class_type", row.player_class_type))?,
            flag: enum_value(TABLE, "give_flag", row.give_flag)?,
            expiration: Expiration::from_stored(row.expiration_time)
                .ok_or_else(|| invalid(TABLE, "expiration_time", row.expiration_time))?,
        };
        let (numbers, items) = rewards.entry(row.quest_id).or_default();
        numbers.push(row.reward_number);
        items.push(item);
    }
    Ok(rewards)
}

async fn read_equipment(
    conn: &mut PgConnection,
) -> Result<ByQuest<EquipmentRequirement>, ContentError> {
    const TABLE: &str = "quest_required_equipment";
    let mut requirements: BTreeMap<(i32, i16), Vec<(u8, ItemId)>> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT quest_id, requirement_number, equipment_slot, item_id \
         FROM content.quest_required_equipment \
         ORDER BY quest_id, requirement_number, equipment_slot, item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let slot = u8::try_from(row.equipment_slot)
            .map_err(|_| invalid(TABLE, "equipment_slot", row.equipment_slot))?;
        requirements
            .entry((row.quest_id, row.requirement_number))
            .or_default()
            .push((slot, ItemId(row.item_id)));
    }
    let mut by_quest: ByQuest<EquipmentRequirement> = ByQuest::new();
    for ((quest, _), any_of) in requirements {
        let list = by_quest.entry(quest).or_default();
        list.push(EquipmentRequirement { any_of });
    }
    Ok(by_quest)
}

async fn read_registrations(
    conn: &mut PgConnection,
) -> Result<Vec<QuestRegistration>, ContentError> {
    const TABLE: &str = "quest_registration";
    /// `server_id` of a row that holds on every server.
    const EVERY_SERVER: &str = "0";
    sqlx::query!(
        "SELECT quest_registration_id, server_id, zone_base_id, npc_id, quest_type, quest_id, \
         status FROM content.quest_registration ORDER BY quest_registration_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        let kind = RegistrationType::from_stored(row.quest_type)
            .ok_or_else(|| invalid(TABLE, "quest_type", row.quest_type))?;
        let npc = (row.npc_id != 0).then_some(NpcId(row.npc_id));
        if npc.is_none() && matches!(kind, RegistrationType::Start | RegistrationType::End) {
            return Err(invalid(TABLE, "npc_id", row.npc_id));
        }
        Ok(QuestRegistration {
            id: row.quest_registration_id,
            quest: QuestId(row.quest_id),
            kind,
            npc,
            zone: ZoneBase(row.zone_base_id),
            is_every_server: row.server_id.trim() == EVERY_SERVER,
            is_enabled: match row.status {
                0 => false,
                1 => true,
                other => return Err(invalid(TABLE, "status", other)),
            },
        })
    })
    .collect()
}

async fn read_skill_quests(conn: &mut PgConnection) -> Result<Vec<SkillQuest>, ContentError> {
    const TABLE: &str = "skill_quest";
    const COST: &str = "skill_quest_cost_item";
    /// `item_group` of the two ways to pay.
    const PRIMARY: i16 = 1;
    const SECONDARY: i16 = 2;
    let mut costs: BTreeMap<(i32, i16), Vec<(ItemId, u32)>> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT magic_id, item_group, item_id, amount FROM content.skill_quest_cost_item \
         ORDER BY magic_id, item_group, item_number"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        if ![PRIMARY, SECONDARY].contains(&row.item_group) {
            return Err(invalid(COST, "item_group", row.item_group));
        }
        let amount = optional(COST, "amount", row.amount)?
            .ok_or_else(|| invalid(COST, "amount", row.amount))?;
        costs
            .entry((row.magic_id, row.item_group))
            .or_default()
            .push((ItemId(row.item_id), amount));
    }
    let rows = sqlx::query!(
        "SELECT magic_id, asset_path, quest_nation, quest_class_player, quest_player_level, \
         gold_cost, secondary_gold_cost FROM content.skill_quest ORDER BY magic_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    if !rows.is_empty() && costs.is_empty() {
        return Err(ContentError::NoChildRows {
            table: COST,
            parent: TABLE,
        });
    }
    let mut skill_quests = Vec::with_capacity(rows.len());
    for row in rows {
        let mut cost = |group: i16, column: &'static str, gold: i64| {
            Ok::<_, ContentError>(SkillQuestCost {
                gold: Gold(amount(TABLE, column, gold)?),
                items: costs.remove(&(row.magic_id, group)).unwrap_or_default(),
            })
        };
        skill_quests.push(SkillQuest {
            magic: MagicId(row.magic_id),
            primary: cost(PRIMARY, "gold_cost", row.gold_cost)?,
            secondary: cost(SECONDARY, "secondary_gold_cost", row.secondary_gold_cost)?,
            asset_path: row.asset_path,
            nation: quest_nation(TABLE, row.quest_nation)?,
            class: enum_value(TABLE, "quest_class_player", row.quest_class_player)?,
            minimum_level: row.quest_player_level,
        });
    }
    Ok(skill_quests)
}
