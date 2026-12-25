//! Loading what a clan can build (`content.clan_building_*`, Phase 6 Task 12b): both official price lists.

use std::collections::BTreeMap;

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::clan_building::{
    ClanBuildingPrice, ClanBuildingRows, ClanBuildingTable, ClanBuildingType, ClanCostVersion,
    ClanEffect,
};
use crate::{ContentError, InvalidValue};

fn version(table: &'static str, code: i16) -> Result<ClanCostVersion, ContentError> {
    ClanCostVersion::from_code(code).ok_or(ContentError::InvalidValue {
        table,
        column: "cost_version",
        value: InvalidValue::Number(i64::from(code)),
    })
}

/// The five tables.
pub(super) async fn read_clan_buildings(
    conn: &mut PgConnection,
) -> Result<ClanBuildingTable, ContentError> {
    let types = sqlx::query!(
        "SELECT building_id, name_protean, name_lunaskar, maximum_level \
         FROM content.clan_building_type ORDER BY building_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let needs = sqlx::query!(
        "SELECT building_id, level, required_building_id, required_level \
         FROM content.clan_building_requirement ORDER BY building_id, level, required_building_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let levels = sqlx::query!(
        "SELECT cost_version, building_id, level, gold, battle_points, blueprints, upgrade_seconds \
         FROM content.clan_building_level ORDER BY cost_version, building_id, level"
    )
    .fetch_all(&mut *conn)
    .await?;
    let materials = sqlx::query!(
        "SELECT cost_version, building_id, level, is_repair, item_id, amount \
         FROM content.clan_building_material \
         ORDER BY cost_version, building_id, level, is_repair, item_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let stored = sqlx::query!(
        "SELECT building_id, level, effect_kind, value \
         FROM content.clan_building_effect ORDER BY building_id, level, effect_kind"
    )
    .fetch_all(&mut *conn)
    .await?;

    let mut prices = BTreeMap::new();
    for r in levels {
        let price = ClanBuildingPrice {
            gold: r.gold,
            battle_points: r.battle_points,
            blueprints: r.blueprints,
            upgrade_seconds: r.upgrade_seconds,
            ..ClanBuildingPrice::default()
        };
        let version = version("clan_building_level", r.cost_version)?;
        prices.insert((version, r.building_id, r.level), price);
    }
    for r in materials {
        let version = version("clan_building_material", r.cost_version)?;
        // A foreign key: every material belongs to a level.
        if let Some(price) = prices.get_mut(&(version, r.building_id, r.level)) {
            let list = if r.is_repair {
                &mut price.repair
            } else {
                &mut price.materials
            };
            list.push((ItemId(r.item_id), r.amount));
        }
    }
    let mut effects = Vec::with_capacity(stored.len());
    for r in stored {
        let effect = ClanEffect::from_code(r.effect_kind).ok_or(ContentError::InvalidValue {
            table: "clan_building_effect",
            column: "effect_kind",
            value: InvalidValue::Number(i64::from(r.effect_kind)),
        })?;
        effects.push((r.building_id, r.level, effect, r.value));
    }
    ClanBuildingTable::new(ClanBuildingRows {
        types: types
            .into_iter()
            .map(|r| {
                let kind = ClanBuildingType {
                    name_protean: r.name_protean,
                    name_lunaskar: r.name_lunaskar,
                    maximum_level: r.maximum_level,
                };
                (r.building_id, kind)
            })
            .collect(),
        needs: needs
            .into_iter()
            .map(|r| {
                let need = (r.required_building_id, r.required_level);
                (r.building_id, r.level, need)
            })
            .collect(),
        prices: prices
            .into_iter()
            .map(|((version, building, level), price)| (version, building, level, price))
            .collect(),
        effects,
    })
}
