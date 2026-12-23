//! Loading the web shop's products (`content.cash_shop_product` and its children, K196, K199).

use std::collections::BTreeMap;

use ro_util::ItemId;
use sqlx::PgConnection;

use crate::cash_shop::{
    CashShopItem, CashShopLimits, CashShopPremium, CashShopProduct, CashShopProductId,
    CashShopTable,
};
use crate::{ContentError, InvalidValue, PremiumKind};

const PRODUCT: &str = "cash_shop_product";
const ITEM: &str = "cash_shop_product_item";

fn invalid(table: &'static str, column: &'static str, value: i64) -> ContentError {
    ContentError::InvalidValue {
        table,
        column,
        value: InvalidValue::Number(value),
    }
}

/// A stored number as the catalog enum `E` whose byte it is.
fn byte_enum<E: TryFrom<u8>>(
    table: &'static str,
    column: &'static str,
    value: i64,
) -> Result<E, ContentError> {
    u8::try_from(value)
        .ok()
        .and_then(|byte| E::try_from(byte).ok())
        .ok_or_else(|| invalid(table, column, value))
}

/// A stored count or duration that must be above 0.
fn positive(table: &'static str, column: &'static str, value: i32) -> Result<u32, ContentError> {
    u32::try_from(value)
        .ok()
        .filter(|v| *v > 0)
        .ok_or_else(|| invalid(table, column, i64::from(value)))
}

/// Every product with its pages, pictures, items and premiums.
pub(super) async fn read_cash_shop(conn: &mut PgConnection) -> Result<CashShopTable, ContentError> {
    let mut categories: BTreeMap<i32, Vec<_>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT cash_shop_product_id, category, sort_order FROM content.cash_shop_product_category \
         ORDER BY cash_shop_product_id, category"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let category = byte_enum(
            "cash_shop_product_category",
            "category",
            i64::from(r.category),
        )?;
        categories
            .entry(r.cash_shop_product_id)
            .or_default()
            .push((category, r.sort_order));
    }
    let mut images: BTreeMap<i32, Vec<String>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT cash_shop_product_id, file_name FROM content.cash_shop_product_image \
         ORDER BY cash_shop_product_id, sort_order"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        images
            .entry(r.cash_shop_product_id)
            .or_default()
            .push(r.file_name);
    }
    let mut items: BTreeMap<i32, Vec<CashShopItem>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT cash_shop_product_id, item_id, item_count, use_count, duration_hours, \
                bound_hours, is_tradable, is_sellable, is_bankable \
         FROM content.cash_shop_product_item ORDER BY cash_shop_product_id, item_id"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        items
            .entry(r.cash_shop_product_id)
            .or_default()
            .push(CashShopItem {
                item: ItemId(r.item_id),
                count: positive(ITEM, "item_count", r.item_count)?,
                use_count: r.use_count,
                duration_hours: r
                    .duration_hours
                    .map(|h| positive(ITEM, "duration_hours", h))
                    .transpose()?,
                bound_hours: u32::try_from(r.bound_hours)
                    .map_err(|_| invalid(ITEM, "bound_hours", i64::from(r.bound_hours)))?,
                is_tradable: r.is_tradable,
                is_sellable: r.is_sellable,
                is_bankable: r.is_bankable,
            });
    }
    let mut premiums: BTreeMap<i32, Vec<CashShopPremium>> = BTreeMap::new();
    for r in sqlx::query!(
        "SELECT cash_shop_product_id, premium_type, duration_hours \
         FROM content.cash_shop_product_premium ORDER BY cash_shop_product_id, premium_type"
    )
    .fetch_all(&mut *conn)
    .await?
    {
        let kind = u8::try_from(r.premium_type).map(PremiumKind).map_err(|_| {
            invalid(
                "cash_shop_product_premium",
                "premium_type",
                i64::from(r.premium_type),
            )
        })?;
        premiums
            .entry(r.cash_shop_product_id)
            .or_default()
            .push(CashShopPremium {
                kind,
                hours: positive(
                    "cash_shop_product_premium",
                    "duration_hours",
                    r.duration_hours,
                )?,
            });
    }
    let rows = sqlx::query!(
        "SELECT cash_shop_product_id, name, description, price, currency, old_price, stock, \
                nation, class, gender, required_level, is_on_sale, is_giftable, sort_order \
         FROM content.cash_shop_product ORDER BY cash_shop_product_id"
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut products = Vec::with_capacity(rows.len());
    for r in rows {
        let id = r.cash_shop_product_id;
        products.push(CashShopProduct {
            id: CashShopProductId(id),
            name: r.name,
            description: r.description,
            price: r.price,
            currency: byte_enum(PRODUCT, "currency", i64::from(r.currency))?,
            old_price: r.old_price,
            stock: r.stock,
            limits: CashShopLimits {
                nation: r
                    .nation
                    .map(|v| byte_enum(PRODUCT, "nation", i64::from(v)))
                    .transpose()?,
                class: r
                    .class
                    .map(|v| byte_enum(PRODUCT, "class", i64::from(v)))
                    .transpose()?,
                gender: r
                    .gender
                    .map(|v| byte_enum(PRODUCT, "gender", i64::from(v)))
                    .transpose()?,
                required_level: r.required_level,
            },
            is_on_sale: r.is_on_sale,
            is_giftable: r.is_giftable,
            sort_order: r.sort_order,
            categories: categories.remove(&id).unwrap_or_default(),
            images: images.remove(&id).unwrap_or_default(),
            items: items.remove(&id).unwrap_or_default(),
            premiums: premiums.remove(&id).unwrap_or_default(),
        });
    }
    Ok(CashShopTable::new(products))
}
