//! Loading the upgrade tables (Phase 4 Task 11b; `docs/phase-4/upgrade-tables.md`).

use std::collections::HashMap;

use ro_util::{Gold, ItemId};
use sqlx::PgConnection;

use super::{enum_value, invalid_text, unsigned};
use crate::ContentError;
use crate::item::ItemTable;
use crate::upgrade::{
    AccessoryRow, BoosterRow, CostRow, EVERY_SERVER, EnchantRow, ExternalBooster, MaterialRow,
    RateRow, RecipeScroll, RewindableRecipe, UpgradeMaterial, UpgradeRate, UpgradeRows,
    UpgradeTable,
};

/// The upgrade tables with the result items of `items`.
pub(super) async fn read_upgrades(
    conn: &mut PgConnection,
    items: &ItemTable,
) -> Result<UpgradeTable, ContentError> {
    let rows = UpgradeRows {
        rates: read_rates(conn).await?,
        costs: read_costs(conn).await?,
        materials: read_materials(conn).await?,
        enchants: read_enchants(conn).await?,
        accessories: read_accessories(conn).await?,
        recipes: read_recipes(conn).await?,
        boosters: read_boosters(conn).await?,
        links: read_links(conn).await?,
    };
    UpgradeTable::new(rows, items)
}

/// `content.upgrade_rate`. A chance for some servers only (`server_id` other than `0`) is refused: no
/// such row exists, and serving it on every server would be wrong.
async fn read_rates(conn: &mut PgConnection) -> Result<Vec<RateRow>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_type, item_class, item_grade, item_sub_grade, required_item_id, \
         rate_basis_points, boosted_rate_basis_points, server_id \
         FROM content.upgrade_rate ORDER BY upgrade_rate_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if r.server_id != EVERY_SERVER {
            return Err(invalid_text("upgrade_rate", "server_id", &r.server_id));
        }
        out.push(RateRow {
            group: r.item_type,
            class: r.item_class,
            grade: r.item_grade,
            sub_grade: r.item_sub_grade,
            scroll: ItemId(r.required_item_id),
            rate: UpgradeRate {
                base: r.rate_basis_points,
                booster: r.boosted_rate_basis_points,
            },
        });
    }
    Ok(out)
}

async fn read_costs(conn: &mut PgConnection) -> Result<Vec<CostRow>, ContentError> {
    let rows = sqlx::query!(
        "SELECT scroll_item_id, item_class, item_grade, required_item_sub_grade, gold_cost \
         FROM content.upgrade_cost ORDER BY scroll_item_id, item_class, item_grade"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| CostRow {
            scroll: ItemId(r.scroll_item_id),
            class: i32::from(r.item_class),
            grade: i32::from(r.item_grade),
            sub_grade: r.required_item_sub_grade.map(i32::from),
            gold: Gold(i64::from(r.gold_cost)),
        })
        .collect())
}

async fn read_materials(conn: &mut PgConnection) -> Result<Vec<MaterialRow>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_type, item_class, item_grade, material_item_id, material_count \
         FROM content.upgrade_material ORDER BY item_type, item_class, item_grade"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(MaterialRow {
            group: i32::from(r.item_type),
            class: i32::from(r.item_class),
            grade: i32::from(r.item_grade),
            material: UpgradeMaterial {
                item: ItemId(r.material_item_id),
                count: unsigned("upgrade_material", "material_count", r.material_count)?,
            },
        });
    }
    Ok(out)
}

async fn read_enchants(conn: &mut PgConnection) -> Result<Vec<EnchantRow>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_class, item_kind, scroll_item_id, gold_cost \
         FROM content.upgrade_enchant_scroll ORDER BY item_class, item_kind, scroll_item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| EnchantRow {
            class: i32::from(r.item_class),
            kind: i32::from(r.item_kind),
            scroll: ItemId(r.scroll_item_id),
            gold: Gold(i64::from(r.gold_cost)),
        })
        .collect())
}

async fn read_accessories(conn: &mut PgConnection) -> Result<Vec<AccessoryRow>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_class, item_grade, is_degrade, scroll_item_id, gold_cost, material_item_id, \
         material_count FROM content.jewelry_upgrade ORDER BY item_class, item_grade, is_degrade"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        out.push(AccessoryRow {
            class: i32::from(r.item_class),
            grade: i32::from(r.item_grade),
            is_degrade: r.is_degrade,
            scroll: ItemId(r.scroll_item_id),
            gold: Gold(i64::from(r.gold_cost)),
            material: UpgradeMaterial {
                item: ItemId(r.material_item_id),
                count: unsigned("jewelry_upgrade", "material_count", r.material_count)?,
            },
        });
    }
    Ok(out)
}

/// `content.rewindable_upgrade` with its materials. Each item is in one of the two lists (65 distinct
/// items), so the recipe is found by the item alone.
async fn read_recipes(conn: &mut PgConnection) -> Result<Vec<RewindableRecipe>, ContentError> {
    let rows = sqlx::query!(
        "SELECT rewindable_upgrade_asset, item_id, scroll_item_id, success_rate_basis_points, \
         booster_rate_basis_points, gold_cost FROM content.rewindable_upgrade_material \
         ORDER BY rewindable_upgrade_asset, item_id, scroll_item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut scrolls: HashMap<(String, i32), Vec<RecipeScroll>> = HashMap::new();
    for r in rows {
        scrolls
            .entry((r.rewindable_upgrade_asset, r.item_id))
            .or_default()
            .push(RecipeScroll {
                scroll: ItemId(r.scroll_item_id),
                rate: UpgradeRate {
                    base: r.success_rate_basis_points,
                    booster: r.booster_rate_basis_points,
                },
                gold: Gold(i64::from(r.gold_cost)),
            });
    }
    let rows = sqlx::query!(
        "SELECT rewindable_upgrade_asset, item_id, next_grade, booster_item_id, success_item_id, \
         fail_item_id FROM content.rewindable_upgrade ORDER BY rewindable_upgrade_asset, item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    if !rows.is_empty() && scrolls.is_empty() {
        return Err(ContentError::NoChildRows {
            table: "rewindable_upgrade_material",
            parent: "rewindable_upgrade",
        });
    }
    let mut seen: HashMap<i32, String> = HashMap::new();
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        if let Some(other) = seen.insert(r.item_id, r.rewindable_upgrade_asset.clone()) {
            return Err(invalid_text(
                "rewindable_upgrade",
                "item_id",
                &format!("{} in two lists, one of them {other}", r.item_id),
            ));
        }
        out.push(RewindableRecipe {
            item: ItemId(r.item_id),
            next_grade: i32::from(r.next_grade),
            booster: ItemId(r.booster_item_id),
            success: ItemId(r.success_item_id),
            fail: ItemId(r.fail_item_id),
            scrolls: scrolls
                .remove(&(r.rewindable_upgrade_asset, r.item_id))
                .unwrap_or_default(),
        });
    }
    Ok(out)
}

async fn read_boosters(conn: &mut PgConnection) -> Result<Vec<BoosterRow>, ContentError> {
    const TABLE: &str = "upgrade_external_booster";
    let rows = sqlx::query!(
        "SELECT upgrade_external_booster_id, price_type, maximum_price, maximum_bonus \
         FROM content.upgrade_external_booster ORDER BY upgrade_external_booster_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut out = Vec::with_capacity(rows.len());
    for r in rows {
        // The bonus raises a chance: a value that is no percent would be a free success.
        if !(0.0..=100.0).contains(&r.maximum_bonus) {
            return Err(invalid_text(
                TABLE,
                "maximum_bonus",
                &r.maximum_bonus.to_string(),
            ));
        }
        out.push(BoosterRow {
            id: r.upgrade_external_booster_id,
            price: enum_value(TABLE, "price_type", r.price_type)?,
            booster: ExternalBooster {
                maximum_price: r.maximum_price,
                maximum_bonus: r.maximum_bonus,
            },
        });
    }
    Ok(out)
}

/// `effect1` of the items whose name carries a grade (the tie break of `upgrade_rate.md` §7d).
async fn read_links(conn: &mut PgConnection) -> Result<Vec<(ItemId, i32)>, ContentError> {
    let rows = sqlx::query!(
        "SELECT item_id, effect1 FROM content.item \
         WHERE effect1 <> 0 AND name LIKE '%(+%' ORDER BY item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    Ok(rows
        .into_iter()
        .map(|r| (ItemId(r.item_id), r.effect1))
        .collect())
}
