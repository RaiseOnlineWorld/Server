//! Loading the professions, the recipes and the dismantle rules (Phase 4 Task 32,
//! [`crate::profession`]).

use std::collections::BTreeMap;

use ro_protocol::FString;
use ro_protocol::enums::{CraftSytemType, EDismantleEquipType, ItemFlag};
use ro_protocol::structs::Itemtable;
use ro_util::{Gold, ItemId};
use sqlx::PgConnection;

use super::{enum_value, invalid_text, unsigned};
use crate::ContentError;
use crate::profession::{
    CraftingRecipe, DismantleRule, ProfessionLevel, ProfessionReward, ProfessionRows,
    ProfessionTable, RecipeInput, RewardList, RewardRune,
};

const RECIPE: &str = "crafting_recipe";
const REWARD: &str = "crafting_recipe_reward";
const RULE: &str = "dismantle_rule";
const RULE_REWARD: &str = "dismantle_rule_reward";

pub(super) async fn read_professions(
    conn: &mut PgConnection,
) -> Result<ProfessionTable, ContentError> {
    let kinds = sqlx::query!(
        "SELECT profession_asset, crafting_type FROM content.profession ORDER BY crafting_type"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let kind = enum_value("profession", "crafting_type", r.crafting_type)?;
        Ok((kind, r.profession_asset))
    })
    .collect::<Result<_, ContentError>>()?;
    let levels = sqlx::query!(
        "SELECT profession_asset, level, minimum_experience, maximum_experience \
         FROM content.profession_level ORDER BY profession_asset, level"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let level = ProfessionLevel {
            level: r.level,
            minimum_experience: r.minimum_experience,
            maximum_experience: r.maximum_experience,
        };
        (r.profession_asset, level)
    })
    .collect();
    let class_speeds = sqlx::query!(
        "SELECT gathering_type, warrior_turn_speed_percent, rogue_turn_speed_percent, \
         mage_turn_speed_percent, priest_turn_speed_percent \
         FROM content.gathering_class_bonus ORDER BY gathering_type"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let kind: CraftSytemType =
            enum_value("gathering_class_bonus", "gathering_type", r.gathering_type)?;
        let speeds = [
            r.warrior_turn_speed_percent,
            r.rogue_turn_speed_percent,
            r.mage_turn_speed_percent,
            r.priest_turn_speed_percent,
        ];
        Ok((kind, speeds))
    })
    .collect::<Result<_, ContentError>>()?;
    let recipes = read_recipes(conn).await?;
    let lists = read_lists(conn).await?;
    if !recipes.is_empty() && lists.is_empty() {
        return Err(ContentError::NoChildRows {
            table: "crafting_recipe_list",
            parent: RECIPE,
        });
    }
    Ok(ProfessionTable::new(ProfessionRows {
        kinds,
        levels,
        recipes,
        lists,
        dismantle_rules: read_rules(conn).await?,
        class_speeds,
        reward_items: read_reward_items(conn).await?,
    }))
}

/// `content.crafting_recipe_list`: which recipe each list table of the client holds. The one row of
/// the non-career list without a recipe is left out.
async fn read_lists(conn: &mut PgConnection) -> Result<Vec<(String, String)>, ContentError> {
    Ok(sqlx::query!(
        r#"SELECT list_table, recipe_asset AS "recipe_asset!" FROM content.crafting_recipe_list
           WHERE recipe_asset IS NOT NULL ORDER BY list_table, row_name"#
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| (r.list_table, r.recipe_asset))
    .collect())
}

async fn read_recipes(conn: &mut PgConnection) -> Result<Vec<CraftingRecipe>, ContentError> {
    let mut inputs: BTreeMap<String, Vec<RecipeInput>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT recipe_asset, item_id, amount FROM content.crafting_recipe_input \
         ORDER BY recipe_asset, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        inputs.entry(r.recipe_asset).or_default().push(RecipeInput {
            item: ItemId(r.item_id),
            amount: unsigned("crafting_recipe_input", "amount", r.amount)?,
        });
    }
    let mut required: BTreeMap<String, Vec<(CraftSytemType, i64)>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT recipe_asset, crafting_type, required_experience \
         FROM content.crafting_recipe_profession ORDER BY recipe_asset, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let kind = enum_value(
            "crafting_recipe_profession",
            "crafting_type",
            r.crafting_type,
        )?;
        let list = required.entry(r.recipe_asset).or_default();
        list.push((kind, r.required_experience));
    }
    let (mut rewards, mut extra) = read_recipe_rewards(conn).await?;
    sqlx::query!(
        "SELECT recipe_asset, is_active, crafting_type, profession_asset, required_weight, \
         minimum_crafting_level, success_time, time_minutes, is_give_all_reward, \
         gain_crafting_experience, lose_crafting_experience, lose_crafting_type, lose_gold, \
         is_give_all_reward_extra, required_level \
         FROM content.crafting_recipe ORDER BY recipe_asset"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let asset = r.recipe_asset;
        Ok(CraftingRecipe {
            crafting_type: enum_value(RECIPE, "crafting_type", r.crafting_type)?,
            profession_asset: r.profession_asset,
            required_weight: r.required_weight,
            is_active: r.is_active,
            minimum_crafting_level: r.minimum_crafting_level,
            success_time_s: r.success_time,
            cooldown_minutes: r.time_minutes,
            required_level: i32::from(r.required_level),
            gained_experience: r.gain_crafting_experience,
            lost_experience: r.lose_crafting_experience,
            lost_crafting_type: enum_value(RECIPE, "lose_crafting_type", r.lose_crafting_type)?,
            price: Gold(r.lose_gold),
            inputs: inputs.remove(&asset).unwrap_or_default(),
            required_experience: required.remove(&asset).unwrap_or_default(),
            rewards: RewardList {
                gives_all: r.is_give_all_reward,
                rewards: rewards.remove(&asset).unwrap_or_default(),
            },
            extra_rewards: RewardList {
                gives_all: r.is_give_all_reward_extra,
                rewards: extra.remove(&asset).unwrap_or_default(),
            },
            asset,
        })
    })
    .collect()
}

/// The rewards of each asset in their order.
type Rewards = BTreeMap<String, Vec<ProfessionReward>>;

/// The two reward arrays of every recipe.
async fn read_recipe_rewards(conn: &mut PgConnection) -> Result<(Rewards, Rewards), ContentError> {
    let mut rewards = Rewards::new();
    let mut extra = Rewards::new();
    for r in sqlx::query!(
        "SELECT recipe_asset, reward_array, item_id, amount, duration, remaining_rental_time, \
         expiration_time, drop_rate, item_flag, \
         is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value, \
         rune1_limited_slot, rune1_flag, rune1_expiration_time, \
         is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value, \
         rune2_limited_slot, rune2_flag, rune2_expiration_time, \
         is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value, \
         rune3_limited_slot, rune3_flag, rune3_expiration_time, \
         is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value, \
         rune4_limited_slot, rune4_flag, rune4_expiration_time \
         FROM content.crafting_recipe_reward ORDER BY recipe_asset, reward_array, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let list = match r.reward_array.as_str() {
            "RewardItemArray" => &mut rewards,
            "RewardItemExArray" => &mut extra,
            other => return Err(invalid_text(REWARD, "reward_array", other)),
        };
        list.entry(r.recipe_asset)
            .or_default()
            .push(ProfessionReward {
                item: r.item_id.map(ItemId),
                amount: unsigned(REWARD, "amount", r.amount)?,
                duration: r.duration,
                remaining_rental_time: r.remaining_rental_time,
                expiration_time: r.expiration_time,
                flag: enum_value(REWARD, "item_flag", r.item_flag)?,
                runes: [
                    rune(
                        REWARD,
                        r.is_rune1_slot_empty,
                        r.is_rune1_slot_open,
                        (r.rune1_type, r.rune1_limited_slot, r.rune1_flag),
                        r.rune1_value,
                        r.rune1_expiration_time,
                    )?,
                    rune(
                        REWARD,
                        r.is_rune2_slot_empty,
                        r.is_rune2_slot_open,
                        (r.rune2_type, r.rune2_limited_slot, r.rune2_flag),
                        r.rune2_value,
                        r.rune2_expiration_time,
                    )?,
                    rune(
                        REWARD,
                        r.is_rune3_slot_empty,
                        r.is_rune3_slot_open,
                        (r.rune3_type, r.rune3_limited_slot, r.rune3_flag),
                        r.rune3_value,
                        r.rune3_expiration_time,
                    )?,
                    rune(
                        REWARD,
                        r.is_rune4_slot_empty,
                        r.is_rune4_slot_open,
                        (r.rune4_type, r.rune4_limited_slot, r.rune4_flag),
                        r.rune4_value,
                        r.rune4_expiration_time,
                    )?,
                ],
                drop_rate: r.drop_rate,
            });
    }
    Ok((rewards, extra))
}

async fn read_rules(conn: &mut PgConnection) -> Result<Vec<DismantleRule>, ContentError> {
    let mut rewards = Rewards::new();
    for r in sqlx::query!(
        "SELECT dismantle_asset, item_id, amount, duration, remaining_rental_time, \
         expiration_time, drop_rate, \
         is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value, \
         rune1_limited_slot, rune1_flag, rune1_expiration_time, \
         is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value, \
         rune2_limited_slot, rune2_flag, rune2_expiration_time, \
         is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value, \
         rune3_limited_slot, rune3_flag, rune3_expiration_time, \
         is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value, \
         rune4_limited_slot, rune4_flag, rune4_expiration_time \
         FROM content.dismantle_rule_reward ORDER BY dismantle_asset, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        rewards
            .entry(r.dismantle_asset)
            .or_default()
            .push(ProfessionReward {
                item: r.item_id.map(ItemId),
                amount: unsigned(RULE_REWARD, "amount", r.amount)?,
                duration: r.duration,
                remaining_rental_time: r.remaining_rental_time,
                expiration_time: r.expiration_time,
                // `bFlag` is 0 in every rule of the build and no column of the table.
                flag: ItemFlag::ItemFlagNone,
                runes: [
                    rune(
                        RULE_REWARD,
                        r.is_rune1_slot_empty,
                        r.is_rune1_slot_open,
                        (r.rune1_type, r.rune1_limited_slot, r.rune1_flag),
                        r.rune1_value,
                        r.rune1_expiration_time,
                    )?,
                    rune(
                        RULE_REWARD,
                        r.is_rune2_slot_empty,
                        r.is_rune2_slot_open,
                        (r.rune2_type, r.rune2_limited_slot, r.rune2_flag),
                        r.rune2_value,
                        r.rune2_expiration_time,
                    )?,
                    rune(
                        RULE_REWARD,
                        r.is_rune3_slot_empty,
                        r.is_rune3_slot_open,
                        (r.rune3_type, r.rune3_limited_slot, r.rune3_flag),
                        r.rune3_value,
                        r.rune3_expiration_time,
                    )?,
                    rune(
                        RULE_REWARD,
                        r.is_rune4_slot_empty,
                        r.is_rune4_slot_open,
                        (r.rune4_type, r.rune4_limited_slot, r.rune4_flag),
                        r.rune4_value,
                        r.rune4_expiration_time,
                    )?,
                ],
                drop_rate: r.drop_rate,
            });
    }
    sqlx::query!(
        "SELECT dismantle_asset, is_active, is_give_all_reward, equip_type, required_weight, \
         owner_item_class, lose_gold FROM content.dismantle_rule ORDER BY dismantle_asset"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        let equip_type: EDismantleEquipType = enum_value(RULE, "equip_type", r.equip_type)?;
        Ok(DismantleRule {
            is_active: r.is_active && u8::from(equip_type) != 0,
            item_class: i32::from(r.owner_item_class),
            required_weight: r.required_weight,
            price: Gold(r.lose_gold),
            rewards: RewardList {
                gives_all: r.is_give_all_reward,
                rewards: rewards.remove(&r.dismantle_asset).unwrap_or_default(),
            },
            asset: r.dismantle_asset,
        })
    })
    .collect()
}

fn rune(
    table: &'static str,
    is_empty: bool,
    is_open: bool,
    (kind, limited, flag): (i16, i16, i16),
    value: i32,
    expiration_time: i32,
) -> Result<RewardRune, ContentError> {
    Ok(RewardRune {
        is_empty,
        is_open,
        kind: enum_value(table, "rune_type", kind)?,
        value,
        limited: enum_value(table, "rune_limited_slot", limited)?,
        flag: enum_value(table, "rune_flag", flag)?,
        expiration_time,
    })
}

/// The client's own `ITEMTABLE` row of every item a recipe gives: the craft's answer carries whole rows.
async fn read_reward_items(conn: &mut PgConnection) -> Result<Vec<Itemtable>, ContentError> {
    fn number(column: &'static str, value: impl Into<i64>) -> Result<i32, ContentError> {
        let value = value.into();
        i32::try_from(value).map_err(|_| out_of_range(column, value))
    }
    fn byte(column: &'static str, value: impl Into<i64>) -> Result<u8, ContentError> {
        let value = value.into();
        u8::try_from(value).map_err(|_| out_of_range(column, value))
    }
    fn out_of_range(column: &'static str, value: i64) -> ContentError {
        ContentError::InvalidValue {
            table: "item",
            column,
            value: crate::InvalidValue::Number(value),
        }
    }
    sqlx::query!(
        "SELECT item_id, extension_number, name, description, icon_id, kind, slot, race, class, \
         damage, delay, range, weight, duration, buy_price, sell_price, defense, countable, \
         effect1, effect2, required_level, required_maximum_level, required_rank, \
         required_title, required_strength, required_stamina, required_dexterity, \
         required_intelligence, required_charisma, selling_group, item_type, hit_rate, \
         evasion_rate, dagger_defense, sword_defense, mace_defense, axe_defense, \
         spear_defense, bow_defense, jamadar_defense, fire_damage, ice_damage, \
         lightning_damage, poison_damage, health_drain, mana_damage, mana_drain, \
         mirror_damage, drop_rate, strength_bonus, stamina_bonus, dexterity_bonus, \
         intelligence_bonus, charisma_bonus, maximum_health_bonus, maximum_mana_bonus, \
         fire_resistance, cold_resistance, lightning_resistance, magic_resistance, \
         poison_resistance, curse_resistance, item_class, set_number, given_item_flag, \
         gear_score_warrior, gear_score_rogue, gear_score_mage, gear_score_priest, \
         set_extra_number \
         FROM content.item WHERE item_id IN \
         (SELECT item_id FROM content.crafting_recipe_reward WHERE item_id IS NOT NULL) \
         ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| {
        Ok(Itemtable {
            num: number("item_id", r.item_id)?,
            ext: byte("extension_number", r.extension_number)?,
            str_name: FString::new(&r.name),
            str_desc: FString::new(&r.description),
            icon_id: number("icon_id", r.icon_id)?,
            kind: byte("kind", r.kind)?,
            slot: byte("slot", r.slot)?,
            race: byte("race", r.race)?,
            class: byte("class", r.class)?,
            damage: number("damage", r.damage)?,
            delay: number("delay", r.delay)?,
            range: number("range", r.range)?,
            weight: number("weight", r.weight)?,
            duration: number("duration", r.duration)?,
            buy_price: number("buy_price", r.buy_price)?,
            sell_price: number("sell_price", r.sell_price)?,
            ac: number("defense", r.defense)?,
            countable: byte("countable", r.countable)?,
            effect1: number("effect1", r.effect1)?,
            effect2: number("effect2", r.effect2)?,
            req_level: byte("required_level", r.required_level)?,
            req_level_max: byte("required_maximum_level", r.required_maximum_level)?,
            req_rank: byte("required_rank", r.required_rank)?,
            req_title: byte("required_title", r.required_title)?,
            req_str: byte("required_strength", r.required_strength)?,
            req_sta: byte("required_stamina", r.required_stamina)?,
            req_dex: byte("required_dexterity", r.required_dexterity)?,
            req_intel: byte("required_intelligence", r.required_intelligence)?,
            req_cha: byte("required_charisma", r.required_charisma)?,
            selling_group: number("selling_group", r.selling_group)?,
            item_type: byte("item_type", r.item_type)?,
            hitrate: number("hit_rate", r.hit_rate)?,
            evasionrate: number("evasion_rate", r.evasion_rate)?,
            dagger_ac: number("dagger_defense", r.dagger_defense)?,
            sword_ac: number("sword_defense", r.sword_defense)?,
            mace_ac: number("mace_defense", r.mace_defense)?,
            axe_ac: number("axe_defense", r.axe_defense)?,
            spear_ac: number("spear_defense", r.spear_defense)?,
            bow_ac: number("bow_defense", r.bow_defense)?,
            jamadar_ac: number("jamadar_defense", r.jamadar_defense)?,
            fire_damage: byte("fire_damage", r.fire_damage)?,
            ice_damage: byte("ice_damage", r.ice_damage)?,
            lightning_damage: byte("lightning_damage", r.lightning_damage)?,
            poison_damage: byte("poison_damage", r.poison_damage)?,
            hp_drain: byte("health_drain", r.health_drain)?,
            mp_damage: byte("mana_damage", r.mana_damage)?,
            mp_drain: byte("mana_drain", r.mana_drain)?,
            mirror_damage: byte("mirror_damage", r.mirror_damage)?,
            droprate: byte("drop_rate", r.drop_rate)?,
            str_b: number("strength_bonus", r.strength_bonus)?,
            sta_b: number("stamina_bonus", r.stamina_bonus)?,
            dex_b: number("dexterity_bonus", r.dexterity_bonus)?,
            intel_b: number("intelligence_bonus", r.intelligence_bonus)?,
            cha_b: number("charisma_bonus", r.charisma_bonus)?,
            max_hp_b: number("maximum_health_bonus", r.maximum_health_bonus)?,
            max_mp_b: number("maximum_mana_bonus", r.maximum_mana_bonus)?,
            fire_r: number("fire_resistance", r.fire_resistance)?,
            cold_r: number("cold_resistance", r.cold_resistance)?,
            lightning_r: number("lightning_resistance", r.lightning_resistance)?,
            magic_r: number("magic_resistance", r.magic_resistance)?,
            poison_r: number("poison_resistance", r.poison_resistance)?,
            curse_r: number("curse_resistance", r.curse_resistance)?,
            item_class: byte("item_class", r.item_class)?,
            item_set_id: byte("set_number", r.set_number)?,
            give_item: byte("given_item_flag", r.given_item_flag)?,
            gear_score_warrior: number("gear_score_warrior", r.gear_score_warrior)?,
            gear_score_rogue: number("gear_score_rogue", r.gear_score_rogue)?,
            gear_score_mage: number("gear_score_mage", r.gear_score_mage)?,
            gear_score_priest: number("gear_score_priest", r.gear_score_priest)?,
            item_set_extra_id: byte("set_extra_number", r.set_extra_number)?,
        })
    })
    .collect()
}
