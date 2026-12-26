//! Loading the mounts, the pets, the items and the shops.

use ro_util::{Gold, ItemId, NpcId};
use sqlx::PgConnection;

use super::edits::lay;
use super::{invalid_text, unsigned};
use crate::ContentError;
use crate::item::{
    ElementalDamage, Item, ItemBase, ItemDef, ItemGear, ItemTable, SELL_AT_FULL_PRICE,
    WeaponDefense,
};
use crate::mount::{Mount, MountTable, valid_speed};
use crate::overrides::{OverrideLayer, RowKey};
use crate::pet::{Pet, PetTable, valid_radius};
use crate::shop::{SellingGroupId, ShopTable};

/// `content.mount`: a speed that is not finite or not above zero cannot be a movement speed and is
/// refused.
pub(super) async fn read_mounts(conn: &mut PgConnection) -> Result<MountTable, ContentError> {
    let rows = sqlx::query!("SELECT item_id, speed FROM content.mount ORDER BY item_id")
        .fetch_all(&mut *conn)
        .await?;
    let mut mounts = Vec::with_capacity(rows.len());
    for r in rows {
        if !valid_speed(r.speed) {
            return Err(invalid_text("mount", "speed", &r.speed.to_string()));
        }
        mounts.push(Mount {
            item_id: ItemId(r.item_id),
            speed_cm_per_s: r.speed,
        });
    }
    Ok(MountTable::new(mounts))
}

/// `content.pet`: a radius that is not finite or not above zero cannot be a distance and is refused.
pub(super) async fn read_pets(conn: &mut PgConnection) -> Result<PetTable, ContentError> {
    let rows =
        sqlx::query!("SELECT item_id, npc_id, loot_radius FROM content.pet ORDER BY item_id")
            .fetch_all(&mut *conn)
            .await?;
    let mut pets = Vec::with_capacity(rows.len());
    for r in rows {
        if !valid_radius(r.loot_radius) {
            return Err(invalid_text(
                "pet",
                "loot_radius",
                &r.loot_radius.to_string(),
            ));
        }
        pets.push(Pet {
            item_id: ItemId(r.item_id),
            npc_id: NpcId(r.npc_id),
            loot_radius_cm: r.loot_radius,
        });
    }
    Ok(PetTable::new(pets))
}

pub(super) async fn read_items(
    conn: &mut PgConnection,
    layer: &mut OverrideLayer<'_>,
) -> Result<ItemTable, ContentError> {
    let items = sqlx::query!(
        "SELECT item_id, extension_number, name, kind, slot, race, class, required_level, weight, \
         defense, strength_bonus, stamina_bonus, dexterity_bonus, intelligence_bonus, charisma_bonus, \
         maximum_health_bonus, maximum_mana_bonus, duration, countable, buy_price, sell_price, damage, \
         delay, range, required_strength, required_stamina, required_dexterity, required_intelligence, \
         required_charisma, fire_resistance, cold_resistance, lightning_resistance, magic_resistance, \
         poison_resistance, curse_resistance, hit_rate, evasion_rate, dagger_defense, sword_defense, \
         mace_defense, axe_defense, spear_defense, bow_defense, jamadar_defense, \
         required_maximum_level, required_rank, required_title \
         FROM content.item ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|mut r| {
        lay!(
            layer,
            Item RowKey::one(r.item_id),
            r {
                i32: damage delay range weight defense required_level required_maximum_level
                    required_rank required_title required_strength required_stamina
                    required_dexterity required_intelligence required_charisma hit_rate
                    evasion_rate dagger_defense sword_defense mace_defense axe_defense
                    spear_defense bow_defense jamadar_defense strength_bonus stamina_bonus
                    dexterity_bonus intelligence_bonus charisma_bonus maximum_health_bonus
                    maximum_mana_bonus fire_resistance cold_resistance lightning_resistance
                    magic_resistance poison_resistance curse_resistance;
                i64: buy_price sell_price;
            }
        );
        ItemDef {
            item: Item {
                item_id: ItemId(r.item_id),
                extension_number: r.extension_number,
                name: r.name,
                kind: r.kind,
                slot: r.slot,
                race_code: r.race,
                class_code: r.class,
                required_level: r.required_level,
                weight: r.weight,
                defense: r.defense,
                strength_bonus: r.strength_bonus,
                stamina_bonus: r.stamina_bonus,
                dexterity_bonus: r.dexterity_bonus,
                intelligence_bonus: r.intelligence_bonus,
                charisma_bonus: r.charisma_bonus,
                maximum_health_bonus: r.maximum_health_bonus,
                maximum_mana_bonus: r.maximum_mana_bonus,
                duration: r.duration,
                countable: r.countable,
            },
            buy_price: Gold(r.buy_price),
            sells_at_full_price: r.sell_price == SELL_AT_FULL_PRICE,
            damage: r.damage,
            attack_delay: r.delay,
            range: r.range,
            required_strength: r.required_strength,
            required_stamina: r.required_stamina,
            required_dexterity: r.required_dexterity,
            required_intelligence: r.required_intelligence,
            required_charisma: r.required_charisma,
            fire_resistance: r.fire_resistance,
            cold_resistance: r.cold_resistance,
            lightning_resistance: r.lightning_resistance,
            magic_resistance: r.magic_resistance,
            poison_resistance: r.poison_resistance,
            curse_resistance: r.curse_resistance,
            hit_rate: r.hit_rate,
            evasion_rate: r.evasion_rate,
            weapon_defense: WeaponDefense {
                dagger: r.dagger_defense,
                sword: r.sword_defense,
                mace: r.mace_defense,
                axe: r.axe_defense,
                spear: r.spear_defense,
                bow: r.bow_defense,
                jamadar: r.jamadar_defense,
            },
            required_maximum_level: r.required_maximum_level,
            required_rank: r.required_rank,
            required_title: r.required_title,
            elemental: ElementalDamage::default(),
            gear: ItemGear::default(),
            effect_magic: 0,
        }
    })
    .collect();
    let items = with_elemental(conn, items, layer).await?;
    let items = with_gear(conn, items, layer).await?;
    let items = with_effect_magic(conn, items).await?;
    let bases = sqlx::query!(
        "SELECT item_base_id, extension_number FROM content.item_base ORDER BY item_base_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|r| ItemBase {
        item_base_id: ItemId(r.item_base_id),
        extension_number: r.extension_number,
    })
    .collect();
    Ok(ItemTable::new(items, bases))
}

/// The eight elemental and drain columns of every item (Phase 3 Task 24, `ElementalDamage`): read
/// by a query of their own, in the same item order, and set on the loaded definitions.
async fn with_elemental(
    conn: &mut PgConnection,
    mut items: Vec<ItemDef>,
    layer: &mut OverrideLayer<'_>,
) -> Result<Vec<ItemDef>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_id, fire_damage, ice_damage, lightning_damage, poison_damage, health_drain,          mana_damage, mana_drain, mirror_damage FROM content.item ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let by_id: std::collections::HashMap<i32, ElementalDamage> = rows
        .into_iter()
        .map(|mut r| {
            lay!(
                layer,
                Item RowKey::one(r.item_id),
                r {
                    i32: fire_damage ice_damage lightning_damage poison_damage health_drain
                        mana_damage mana_drain mirror_damage;
                }
            );
            (
                r.item_id,
                ElementalDamage {
                    fire_damage: r.fire_damage,
                    ice_damage: r.ice_damage,
                    lightning_damage: r.lightning_damage,
                    poison_damage: r.poison_damage,
                    health_drain: r.health_drain,
                    mana_damage: r.mana_damage,
                    mana_drain: r.mana_drain,
                    mirror_damage: r.mirror_damage,
                },
            )
        })
        .collect();
    for def in &mut items {
        if let Some(elemental) = by_id.get(&def.item.item_id.0) {
            def.elemental = *elemental;
        }
    }
    Ok(items)
}

/// The set, quality and gear score columns of every item (Phase 4 Task 12, [`ItemGear`]): read by a
/// query of their own, as [`with_elemental`]. A set number outside the client's byte is refused.
async fn with_gear(
    conn: &mut PgConnection,
    mut items: Vec<ItemDef>,
    layer: &mut OverrideLayer<'_>,
) -> Result<Vec<ItemDef>, ContentError> {
    let set_byte = |column, value: i32| {
        u8::try_from(value).map_err(|_| ContentError::InvalidValue {
            table: "item",
            column,
            value: crate::InvalidValue::Number(i64::from(value)),
        })
    };
    let rows = sqlx::query!(
        "SELECT item_id, item_class, set_number, set_extra_number, gear_score_warrior, \
         gear_score_rogue, gear_score_mage, gear_score_priest, effect2 \
         FROM content.item ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut by_id = std::collections::HashMap::with_capacity(rows.len());
    for mut r in rows {
        lay!(
            layer,
            Item RowKey::one(r.item_id),
            r {
                i32: set_number set_extra_number gear_score_warrior gear_score_rogue
                    gear_score_mage gear_score_priest;
            }
        );
        by_id.insert(
            r.item_id,
            ItemGear {
                quality: r.item_class,
                set_number: set_byte("set_number", r.set_number)?,
                set_extra_number: set_byte("set_extra_number", r.set_extra_number)?,
                scores: [
                    r.gear_score_warrior,
                    r.gear_score_rogue,
                    r.gear_score_mage,
                    r.gear_score_priest,
                ],
                score_bonus: r.effect2,
            },
        );
    }
    for def in &mut items {
        if let Some(gear) = by_id.get(&def.item.item_id.0) {
            def.gear = *gear;
        }
    }
    Ok(items)
}

/// The `effect1` column of the mount and pet items (Phase 4 Task 13, `ItemDef::effect_magic`): read by
/// a query of its own, as [`with_elemental`]. Its meaning is resolved for these two kinds only, so no
/// other item gets it (item.md: guessed in general).
async fn with_effect_magic(
    conn: &mut PgConnection,
    mut items: Vec<ItemDef>,
) -> Result<Vec<ItemDef>, ContentError> {
    let rows = sqlx::query!("SELECT item_id, effect1 FROM content.item ORDER BY item_id")
        .fetch_all(&mut *conn)
        .await?;
    let by_id: std::collections::HashMap<i32, i32> =
        rows.into_iter().map(|r| (r.item_id, r.effect1)).collect();
    for def in &mut items {
        if !crate::item::summons(def.item.kind) {
            continue;
        }
        if let Some(effect) = by_id.get(&def.item.item_id.0) {
            def.effect_magic = *effect;
        }
    }
    Ok(items)
}

pub(super) async fn read_shops(
    conn: &mut PgConnection,
    highest_sell_percent: i32,
    layer: &mut OverrideLayer<'_>,
) -> Result<ShopTable, ContentError> {
    const TABLE: &str = "npc_shop_item";
    let rows = sqlx::query!(
        "SELECT selling_group_id, item_id, sell_price FROM content.npc_shop_item \
         ORDER BY selling_group_id, item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for mut r in rows {
        lay!(
            layer,
            NpcShopItem RowKey::two(r.selling_group_id, r.item_id),
            r {
                i64: sell_price;
            }
        );
        out.push((
            SellingGroupId(r.selling_group_id),
            ItemId(r.item_id),
            unsigned(TABLE, "sell_price", r.sell_price)?,
        ));
    }
    Ok(ShopTable::new(out, highest_sell_percent))
}
