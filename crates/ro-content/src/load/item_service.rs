//! Loading the tables of the item services beside the upgrade (Phase 4 Task 11c,
//! [`crate::item_service`]).

use std::collections::BTreeMap;

use ro_util::{Gold, ItemId};
use sqlx::PgConnection;

use super::{enum_value, unsigned};
use crate::item_service::{
    CostumeRune, CrossExchangeGroup, ItemChange, ItemRecovery, ItemServiceTable,
};
use crate::{ContentError, InvalidValue};

/// The four lists.
pub(super) async fn read_item_services(
    conn: &mut PgConnection,
) -> Result<ItemServiceTable, ContentError> {
    let groups = read_groups(conn).await?;
    let recoveries = read_recoveries(conn).await?;
    let changes = read_changes(conn).await?;
    let costume_runes = read_costume_runes(conn).await?;
    Ok(ItemServiceTable::new(groups, recoveries, changes)?.with_costume_runes(costume_runes))
}

async fn read_costume_runes(conn: &mut PgConnection) -> Result<Vec<CostumeRune>, ContentError> {
    const TABLE: &str = "costume_rune";
    sqlx::query!(
        "SELECT coupon_item_id, bonus_place, useable_item_kind, cost_price, rune_type, rune_value, \
         rune_flag, limited_slot FROM content.costume_rune ORDER BY coupon_item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        let place = usize::try_from(row.bonus_place).ok();
        Ok(CostumeRune {
            coupon: ItemId(row.coupon_item_id),
            slot_index: place.and_then(|place| place.checked_sub(1)).ok_or(
                ContentError::InvalidValue {
                    table: TABLE,
                    column: "bonus_place",
                    value: InvalidValue::Number(i64::from(row.bonus_place)),
                },
            )?,
            item_kind: row.useable_item_kind,
            price: Gold(i64::from(row.cost_price)),
            kind: enum_value(TABLE, "rune_type", row.rune_type)?,
            value: row.rune_value,
            flag: enum_value(TABLE, "rune_flag", row.rune_flag)?,
            limited: enum_value(TABLE, "limited_slot", row.limited_slot)?,
        })
    })
    .collect()
}

async fn read_groups(conn: &mut PgConnection) -> Result<Vec<CrossExchangeGroup>, ContentError> {
    let mut items: BTreeMap<String, Vec<ItemId>> = BTreeMap::new();
    for row in sqlx::query!(
        "SELECT item_cross_exchange_asset, item_id FROM content.item_cross_exchange_item \
         ORDER BY item_cross_exchange_asset, position"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let group = items.entry(row.item_cross_exchange_asset).or_default();
        group.push(ItemId(row.item_id));
    }
    let rows = sqlx::query!(
        "SELECT item_cross_exchange_asset, price_type, price FROM content.item_cross_exchange \
         ORDER BY item_cross_exchange_asset"
    )
    .fetch_all(&mut *conn)
    .await?;
    if !rows.is_empty() && items.is_empty() {
        return Err(ContentError::NoChildRows {
            table: "item_cross_exchange_item",
            parent: "item_cross_exchange",
        });
    }
    rows.into_iter()
        .map(|row| {
            Ok(CrossExchangeGroup {
                items: items
                    .remove(&row.item_cross_exchange_asset)
                    .unwrap_or_default()
                    .into_iter()
                    .collect(),
                asset: row.item_cross_exchange_asset,
                price_type: enum_value("item_cross_exchange", "price_type", row.price_type)?,
                price: Gold(i64::from(row.price)),
            })
        })
        .collect()
}

async fn read_recoveries(conn: &mut PgConnection) -> Result<Vec<ItemRecovery>, ContentError> {
    const TABLE: &str = "item_recovery";
    sqlx::query!(
        "SELECT item_recovery_asset, item_id, item_flag, recovered_item_id, recovered_item_flag, \
         gold_cost FROM content.item_recovery ORDER BY item_recovery_asset, item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|row| {
        Ok(ItemRecovery {
            asset: row.item_recovery_asset,
            item: ItemId(row.item_id),
            flag: enum_value(TABLE, "item_flag", row.item_flag)?,
            recovered: ItemId(row.recovered_item_id),
            recovered_flag: enum_value(TABLE, "recovered_item_flag", row.recovered_item_flag)?,
            price: Gold(i64::from(row.gold_cost)),
            // `NeedPremiumForExchange` is stored by no asset of the build: the class default false
            // (`docs/data/tables/item_recovery.md` 2a).
            needs_premium: false,
        })
    })
    .collect()
}

/// The recipes. What no row of the build uses and the server does not serve must be 0: a second
/// output, an output of several pieces, a bonus, and a zone, nation or level.
async fn read_changes(conn: &mut PgConnection) -> Result<Vec<ItemChange>, ContentError> {
    const TABLE: &str = "item_change";
    let rows = sqlx::query!(
        r#"SELECT item_change_id,
                  ARRAY[required_item_id1, required_item_id2, required_item_id3, required_item_id4,
                        required_item_id5, required_item_id6, required_item_id7, required_item_id8,
                        required_item_id9, required_item_id10] AS "items!",
                  ARRAY[required_item_count1, required_item_count2, required_item_count3,
                        required_item_count4, required_item_count5, required_item_count6,
                        required_item_count7, required_item_count8, required_item_count9,
                        required_item_count10] AS "counts!",
                  given_item_id1, given_item_count1,
                  greatest(given_item_id2, given_item_id3, given_item_id4, given_item_id5,
                           given_item_id6, given_item_id7, given_item_id8, given_item_id9,
                           given_item_id10) AS "other_given!",
                  greatest(zone_id, nation, minimum_level, maximum_level) AS "condition!",
                  rate, bonus_rate, recover_item_id, recover_item_count
           FROM content.item_change ORDER BY item_change_id"#
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut changes = Vec::with_capacity(rows.len());
    for row in rows {
        let constants = [
            ("given_item_id2", row.other_given, 0),
            ("given_item_count1", row.given_item_count1, 1),
            ("zone_id", row.condition, 0),
            ("bonus_rate", row.bonus_rate, 0),
            (
                "recover_item_count",
                row.recover_item_count,
                i32::from(row.recover_item_id != 0),
            ),
        ];
        if let Some((column, value, _)) = constants
            .into_iter()
            .find(|(_, value, served)| value != served)
        {
            return Err(ContentError::InvalidValue {
                table: TABLE,
                column,
                value: InvalidValue::Number(i64::from(value)),
            });
        }
        let mut required = Vec::new();
        for (item, count) in row.items.iter().zip(&row.counts) {
            let count = unsigned(TABLE, "required_item_count1", *count)?;
            if *item != 0 {
                required.extend((0..count).map(|_| ItemId(*item)));
            }
        }
        changes.push(ItemChange {
            id: row.item_change_id,
            required,
            given: ItemId(row.given_item_id1),
            rate: unsigned(TABLE, "rate", row.rate)?,
            kept_on_failure: (row.recover_item_id != 0).then_some(ItemId(row.recover_item_id)),
        });
    }
    Ok(changes)
}
