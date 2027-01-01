//! The product tables of the cash shop (Phase 4 Task 25, K196, K199;
//! `docs/data/tables/cash_shop_product.md` and its four children): the rows migration content/0054
//! writes against their source of truth `data/cash-shop/products.json`, and against the items and
//! premiums of the real snapshot of build 2026-12-04. The read-only checks share ONE import
//! (`common/shared.rs`; `RO_TEST_DB_URL` is mandatory).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test helpers"
)]

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::fs;

use common::shared::{ImportedGroup, check};
use common::{count, exec, real_mapping_options, repository_root, texts, violated};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::extract::ExtractorRegistry;
use ro_import::mapping::parse_mapping;
use ro_import::run_import;
use serde::Deserialize;
use serde_json::{Value, json};

/// The imported tables the seeded rows refer to.
// the item rows of build 2026-12-23 (its ITEMEXT dumps; 29 more than 12-04, P9-460)
const IMPORTED: [(&str, i64); 2] = [("item", 27711), ("premium_type", 9)];

/// The five tables and their rows (table documents, field "Rows").
const TABLES: [(&str, i64); 5] = [
    ("cash_shop_product", 373),
    ("cash_shop_product_category", 470),
    ("cash_shop_product_image", 774),
    ("cash_shop_product_item", 543),
    ("cash_shop_product_premium", 15),
];
/// Products no page of the shop lists: Scroll of Valor (Rise Cash) and Watcher.
const IN_NO_PAGE: [i32; 2] = [331, 548];
/// The products content/1015 (WP-4.5, K411 (17); official guide F 16524) takes off the gift list: the premiums, Magic
/// Puppet, Power Up and Redemption Scroll.
const NOT_GIFTABLE_1015: [i32; 9] = [265, 285, 304, 305, 306, 307, 321, 329, 334];
/// The 370 of the data file and the Watcher of content/0292 (G-P8-71).
const ON_SALE: usize = 371;
/// The products K200 put on sale although a row of them stays `guessed` (content/0055).
const K200: [i32; 21] = [
    54, 162, 165, 166, 169, 182, 183, 184, 275, 276, 277, 278, 279, 284, 290, 329, 331, 427, 478,
    498, 507,
];

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Product {
    cash_shop_product_id: i32,
    name: String,
    description: String,
    price: i64,
    currency: String,
    old_price: Option<i64>,
    stock: Option<i32>,
    duration_days: Option<i32>,
    nation: Option<String>,
    class: Option<String>,
    gender: Option<String>,
    required_level: Option<i32>,
    is_on_sale: bool,
    not_on_sale_reason: Option<String>,
    sort_order: i32,
    categories: BTreeMap<String, i32>,
    images: Vec<String>,
    items: Vec<Item>,
    premiums: Vec<Premium>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Item {
    item_id: i32,
    item_count: i32,
    use_count: Option<i32>,
    duration_hours: Option<i32>,
    status: String,
    basis: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Premium {
    premium_type: String,
    duration_hours: i32,
    status: String,
    basis: String,
}

fn products() -> Vec<Product> {
    let path = repository_root().join("data/cash-shop/products.json");
    let mut products: Vec<Product> =
        serde_json::from_str(&fs::read_to_string(path).unwrap()).unwrap();
    assert_eq!(products.len(), 373, "vacuum guard");
    for (id, name, description, level, item, basis) in XP_SCROLLS_17 {
        let product = products
            .iter_mut()
            .find(|p| p.cash_shop_product_id == id)
            .unwrap();
        product.name = name.to_owned();
        product.description = description.to_owned();
        product.required_level = Some(level);
        let row = product
            .items
            .iter_mut()
            .find(|i| i.item_id == item)
            .unwrap();
        assert!(row.basis.starts_with(SCROLL_BASIS_K200), "{}", row.basis);
        row.basis = format!("{SCROLL_BASIS_K200}{SCROLL_BASIS_K272}{basis}");
    }
    // G-P8-71 (content/0292): the Watcher goes on sale with ten pieces of its item of client build 2026-12-17.
    let watcher = products
        .iter_mut()
        .find(|p| p.cash_shop_product_id == WATCHER)
        .unwrap();
    assert!(!watcher.is_on_sale && watcher.items.is_empty());
    watcher.is_on_sale = true;
    watcher.not_on_sale_reason = None;
    watcher.items.push(Item {
        item_id: WATCHER_ITEM,
        item_count: WATCHER_PIECES,
        use_count: None,
        duration_hours: None,
        status: "verified".to_owned(),
        basis: WATCHER_BASIS.to_owned(),
    });
    products
}

/// Product 548 "Watcher" (content/0054, off sale there) and what content/0292 gives it (G-P8-71, K258 (3)): item
/// 508220001 of client build 2026-12-17, ten pieces, the row `verified`.
const WATCHER: i32 = 548;
const WATCHER_ITEM: i32 = 508_220_001;
const WATCHER_PIECES: i32 = 10;
const WATCHER_BASIS: &str = "client build 2026-12-17, dump_ram_ITEMEXT_22 row Num 508220001: name and text; 10x = 10 pieces (Countable 1)";

/// The beginning of the item row's basis of the three XP Boost Scrolls (content/0054).
const SCROLL_BASIS_K200: &str = "K200 (user): 1 use; ";
/// What content/0176 puts behind it (K272).
const SCROLL_BASIS_K272: &str =
    "K272 (user): the text follows the item data of client build 2026-12-17, ";
/// K272 (content/0176, Phase 5 Task 1c): the texts of the three XP Boost Scrolls follow the item data of client
/// build 2026-12-17, not the shop copy of the data file: (product, name, description, required level, item, the
/// end of the item row's new basis).
const XP_SCROLLS_17: [(i32, &str, &str, i32, i32, &str); 3] = [
    (
        184,
        "XP Boost Scroll (Lv1-70)",
        "Increases XP gained by 50% between Lv1-70 for 1 hour.\nTrade available after 48h.\nRequired level: 1",
        1,
        810_411_500,
        "50 % from level 1 to 70",
    ),
    (
        275,
        "XP Boost Scroll (Lv1-75)",
        "Increases XP gained by 40% between Lv1-75 for 1 hour.\nTrade available after 48h.\nRequired level: 1",
        1,
        810_411_800,
        "40 % from level 1 to 75",
    ),
    (
        290,
        "XP Boost Scroll (Lv1-85)",
        "Increases XP gained by 30% between Lv1-85 for 1 hour.\nTrade available after 48h.\nRequired level: 1",
        1,
        810_411_900,
        "30 % from level 1 to 85",
    ),
];

/// The catalog number of a word of the data file.
fn number(word: &str, members: &[(&str, i32)]) -> i32 {
    members
        .iter()
        .find(|(name, _)| *name == word)
        .unwrap_or_else(|| panic!("{word}"))
        .1
}

/// `CashShopCurrency`.
const CURRENCY: [(&str, i32); 3] = [("rise_cash", 1), ("action_point", 2), ("coin", 3)];
/// `CashShopCategory`, the pages that list a product, and the column of popular products beside them
/// (content/0181).
const CATEGORY: [(&str, i32); 8] = [
    ("popular", 1),
    ("costumes", 2),
    ("pets", 3),
    ("mounts", 4),
    ("cosmetics", 5),
    ("glory_shop", 6),
    ("general", 7),
    ("popular_column", 11),
];
/// `Nation`: KARUS (Lunaskar) 1, ELMORAD (Protean) 2.
const NATION: [(&str, i32); 2] = [("lunaskar", 1), ("protean", 2)];
/// `ClassType`.
const CLASS: [(&str, i32); 4] = [("warrior", 1), ("rogue", 2), ("mage", 3), ("priest", 4)];
/// `ECharacterGender`.
const GENDER: [(&str, i32); 2] = [("male", 1), ("female", 2)];
/// `EPremiumType`.
const PREMIUM: [(&str, i32); 5] = [
    ("elite", 1),
    ("farm", 3),
    ("xp", 4),
    ("battle", 5),
    ("craft", 6),
];

/// What the data file says about one table.
struct Expected {
    table: &'static str,
    columns: &'static str,
    /// The first columns are the key.
    keys: usize,
    rows: Vec<Value>,
}

fn expected() -> [Expected; 5] {
    let products = products();
    let rows = |of: fn(&Product) -> Vec<Value>| products.iter().flat_map(of).collect();
    [
        Expected {
            table: "cash_shop_product",
            columns: "cash_shop_product_id, name, description, price, currency, old_price, stock, \
                      duration_days, nation, class, gender, required_level, is_on_sale, sort_order, \
                      is_giftable",
            keys: 1,
            rows: rows(|p| {
                vec![json!([
                    p.cash_shop_product_id,
                    p.name,
                    p.description,
                    p.price,
                    number(&p.currency, &CURRENCY),
                    p.old_price,
                    p.stock,
                    p.duration_days,
                    p.nation.as_deref().map(|n| number(n, &NATION)),
                    p.class.as_deref().map(|c| number(c, &CLASS)),
                    p.gender.as_deref().map(|g| number(g, &GENDER)),
                    p.required_level,
                    p.is_on_sale,
                    p.sort_order,
                    // The shop's own words: "this item cannot be given as a gift" (K212), and content/1015.
                    !p.description.contains("hediye edilemez")
                        && !NOT_GIFTABLE_1015.contains(&p.cash_shop_product_id)
                ])]
            }),
        },
        Expected {
            table: "cash_shop_product_category",
            columns: "cash_shop_product_id, category, sort_order",
            keys: 2,
            rows: rows(|p| {
                let row = |(name, order): (&String, &i32)| {
                    json!([p.cash_shop_product_id, number(name, &CATEGORY), order])
                };
                p.categories.iter().map(row).collect()
            }),
        },
        Expected {
            table: "cash_shop_product_image",
            columns: "cash_shop_product_id, sort_order, file_name",
            keys: 2,
            rows: rows(|p| {
                let row = |(order, file)| json!([p.cash_shop_product_id, order, file]);
                p.images.iter().enumerate().map(row).collect()
            }),
        },
        Expected {
            table: "cash_shop_product_item",
            columns: "cash_shop_product_id, item_id, item_count, use_count, duration_hours, row_status, row_basis",
            keys: 2,
            rows: rows(|p| {
                let row = |i: &Item| {
                    json!([
                        p.cash_shop_product_id,
                        i.item_id,
                        i.item_count,
                        i.use_count,
                        i.duration_hours,
                        i.status,
                        i.basis
                    ])
                };
                p.items.iter().map(row).collect()
            }),
        },
        Expected {
            table: "cash_shop_product_premium",
            columns: "cash_shop_product_id, premium_type, duration_hours, row_status, row_basis",
            keys: 2,
            rows: rows(|p| {
                let row = |i: &Premium| {
                    json!([
                        p.cash_shop_product_id,
                        number(&i.premium_type, &PREMIUM),
                        i.duration_hours,
                        i.status,
                        i.basis
                    ])
                };
                p.premiums.iter().map(row).collect()
            }),
        },
    ]
}

fn sorted(mut rows: Vec<Value>, keys: usize) -> Vec<Value> {
    rows.sort_by_key(|row| {
        (0..keys)
            .map(|k| row[k].as_i64().unwrap())
            .collect::<Vec<_>>()
    });
    rows
}

async fn the_rows_are_the_data_file(group: &ImportedGroup) {
    const GIFT_BAN: &str = include_str!("../../../migrations/content/1015_shop_gift_ban_list.sql");
    for id in NOT_GIFTABLE_1015 {
        assert!(
            GIFT_BAN.contains(&format!("    {id}")),
            "content/1015 names {id}"
        );
    }
    for ((table, rows), expected) in TABLES.into_iter().zip(expected()) {
        assert_eq!(table, expected.table);
        let stored: Vec<Value> = texts(
            group.db.pool(),
            &format!(
                "SELECT json_build_array({})::text FROM content.{table}",
                expected.columns
            ),
        )
        .await
        .iter()
        .map(|row| serde_json::from_str(row).unwrap())
        .collect();
        assert_eq!(i64::try_from(stored.len()).unwrap(), rows, "{table}");
        assert_eq!(
            sorted(stored, expected.keys),
            sorted(expected.rows, expected.keys),
            "{table}"
        );
    }
}

/// K196 (2): a product whose items are not certain is entered, but not on sale; the one exception is
/// the products the user decided in K200, whose guessed rows name the decision.
async fn nothing_guessed_is_on_sale(group: &ImportedGroup) {
    let guessed = texts(
        group.db.pool(),
        "SELECT DISTINCT g.cash_shop_product_id::text FROM content.cash_shop_product p \
         JOIN (SELECT cash_shop_product_id, row_status, row_basis FROM content.cash_shop_product_item \
               UNION ALL SELECT cash_shop_product_id, row_status, row_basis FROM content.cash_shop_product_premium) g \
              USING (cash_shop_product_id) \
         WHERE p.is_on_sale AND g.row_status = 'guessed' \
           AND (g.row_basis LIKE 'K200 (user): %' OR g.row_basis LIKE 'K199 (user): %') \
         ORDER BY 1",
    )
    .await;
    let mut k200: Vec<String> = K200.iter().map(i32::to_string).collect();
    k200.sort();
    assert_eq!(guessed, k200);
    let other = texts(
        group.db.pool(),
        "SELECT g.cash_shop_product_id || ' ' || g.row_basis FROM content.cash_shop_product p \
         JOIN (SELECT cash_shop_product_id, row_status, row_basis FROM content.cash_shop_product_item \
               UNION ALL SELECT cash_shop_product_id, row_status, row_basis FROM content.cash_shop_product_premium) g \
              USING (cash_shop_product_id) \
         WHERE p.is_on_sale AND g.row_status = 'guessed' \
           AND NOT (g.row_basis LIKE 'K200 (user): %' OR g.row_basis LIKE 'K199 (user): %')",
    )
    .await;
    assert!(other.is_empty(), "{other:?}");
    let on_sale = texts(
        group.db.pool(),
        "SELECT coalesce(string_agg(DISTINCT g.row_status, ',' ORDER BY g.row_status), 'nothing') \
         FROM content.cash_shop_product p \
         LEFT JOIN (SELECT cash_shop_product_id, row_status FROM content.cash_shop_product_item \
                    UNION ALL SELECT cash_shop_product_id, row_status FROM content.cash_shop_product_premium) g \
              USING (cash_shop_product_id) \
         WHERE p.is_on_sale GROUP BY p.cash_shop_product_id",
    )
    .await;
    assert_eq!(on_sale.len(), ON_SALE);
    let kinds: BTreeSet<&str> = on_sale.iter().map(String::as_str).collect();
    assert_eq!(
        kinds,
        BTreeSet::from([
            "guessed",
            "guessed,observed",
            "observed",
            "observed,verified",
            "verified"
        ])
    );
    for p in products() {
        // the list the user gets: a reason exactly for what is not on sale
        assert_eq!(p.is_on_sale, p.not_on_sale_reason.is_none(), "{}", p.name);
    }
}

async fn every_product_is_in_a_page_or_known_to_be_in_none(group: &ImportedGroup) {
    let in_none = texts(
        group.db.pool(),
        "SELECT p.cash_shop_product_id::text FROM content.cash_shop_product p \
         LEFT JOIN content.cash_shop_product_category c USING (cash_shop_product_id) \
         WHERE c.category IS NULL ORDER BY p.cash_shop_product_id",
    )
    .await;
    assert_eq!(in_none, IN_NO_PAGE.map(|id| id.to_string()));
    let without_image = texts(
        group.db.pool(),
        "SELECT p.cash_shop_product_id::text FROM content.cash_shop_product p \
         WHERE NOT EXISTS (SELECT FROM content.cash_shop_product_image i \
               WHERE i.cash_shop_product_id = p.cash_shop_product_id AND i.sort_order = 0)",
    )
    .await;
    assert!(without_image.is_empty(), "{without_image:?}");
}

async fn every_item_and_premium_exists(group: &ImportedGroup) {
    for (table, rows) in IMPORTED {
        assert_eq!(
            count(group.db.pool(), &format!("content.{table}")).await,
            rows,
            "vacuum guard: {table}"
        );
    }
    let counted: Vec<(&str, i64, Option<i64>, Vec<&str>)> = group
        .parity
        .references
        .iter()
        .map(|r| {
            let values = r.values.iter().map(String::as_str).collect();
            (r.table.as_str(), r.violations, r.expected, values)
        })
        .collect();
    // Every item row has its item: the served build 2026-12-23 has the Watcher's item 508220001
    // (content/0292, G-P8-71; P9-460 moved this test off build 2026-12-04, which lacked it).
    assert_eq!(
        counted,
        [
            ("content.cash_shop_product_item", 0, Some(0), vec![]),
            ("content.cash_shop_product_premium", 0, Some(0), vec![])
        ]
    );
    assert!(group.parity.pending_references.is_empty());
}

/// A costume fits the nation, class and gender the shop names: `item.race` is `ClassRace` + 10, and a
/// purchase gives its helmet (slot code 107) and its body (105). HP and defense are the sum of both,
/// as the description says.
async fn a_costume_is_a_helmet_and_a_body_of_the_named_race(group: &ImportedGroup) {
    let races = texts(
        group.db.pool(),
        "SELECT p.nation || ' ' || p.class || ' ' || p.gender || ' ' || string_agg(DISTINCT i.race::text, ',') \
             || ' ' || count(DISTINCT p.cash_shop_product_id) \
         FROM content.cash_shop_product p JOIN content.cash_shop_product_item l USING (cash_shop_product_id) \
         JOIN content.item i USING (item_id) WHERE p.nation IS NOT NULL \
         GROUP BY p.nation, p.class, p.gender ORDER BY p.nation, p.class, p.gender",
    )
    .await;
    assert_eq!(
        races.join(", "),
        "1 1 1 18 10, 1 1 2 25 10, 1 2 1 19 10, 1 2 2 24 10, \
         1 3 1 26 10, 1 3 2 21 10, 1 4 1 23 10, 1 4 2 22 10, \
         2 1 1 20 10, 2 1 2 10 10, 2 2 1 13 9, 2 2 2 12 10, \
         2 3 1 15 9, 2 3 2 14 9, 2 4 1 17 9, 2 4 2 16 9"
    );
    let sums = texts(
        group.db.pool(),
        "SELECT slots || ' ' || defense || ' ' || health || ' ' || count(*) FROM ( \
            SELECT string_agg(i.slot::text, '+' ORDER BY i.slot) slots, sum(i.defense) defense, \
                   sum(i.maximum_health_bonus) health \
            FROM content.cash_shop_product p JOIN content.cash_shop_product_item l USING (cash_shop_product_id) \
            JOIN content.item i USING (item_id) WHERE p.nation IS NOT NULL GROUP BY p.cash_shop_product_id) s \
         GROUP BY slots, defense, health ORDER BY defense",
    )
    .await;
    assert_eq!(sums, ["105+107 0 300 80", "105+107 50 0 75"]);
}

/// The time limit of an item is the one the product's text names, and a premium lasts 720 hours (K199).
async fn an_item_lasts_as_long_as_its_product(group: &ImportedGroup) {
    let limits = texts(
        group.db.pool(),
        "SELECT coalesce(p.duration_days::text, '-') || ' ' || coalesce(l.duration_hours::text, '-') || ' ' || count(*) \
         FROM content.cash_shop_product p JOIN content.cash_shop_product_item l USING (cash_shop_product_id) \
         GROUP BY p.duration_days, l.duration_hours",
    )
    .await;
    // "- 720 5": the material bag and Tekir of the two Craft Premium products, whose own text names no
    // limit beside them, and the Quiver of Eternity (K257 (1))
    let limits: BTreeSet<&str> = limits.iter().map(String::as_str).collect();
    assert_eq!(limits, BTreeSet::from(["- - 78", "- 720 5", "30 720 460"]));
    let premiums = texts(
        group.db.pool(),
        "SELECT cash_shop_product_id || ' ' || string_agg(premium_type || ':' || duration_hours, ' ' ORDER BY premium_type) \
         FROM content.cash_shop_product_premium GROUP BY cash_shop_product_id ORDER BY cash_shop_product_id",
    )
    .await;
    assert_eq!(
        premiums,
        [
            "285 1:720",             // Elite
            "304 3:720",             // Farm
            "305 5:720",             // Battle
            "306 4:720",             // XP
            "307 3:720 4:720 5:720", // Complete
            "329 6:720",             // Craft
            "504 3:720",             // the same five for action points
            "505 5:720",
            "506 4:720",
            "507 6:720",
            "508 3:720 4:720 5:720",
        ]
    );
}

/// The bound times: 168 hours on the pieces recorded as bound (K249); on every other row what the shop's own
/// text says (K252 (1)), and none where it says nothing. Not tradable: where the text opens a player's
/// stall ("Merchant") only.
async fn the_bound_times_are_the_recorded_and_the_official_ones(group: &ImportedGroup) {
    let pool = group.db.pool();
    let recorded = "(p.cash_shop_product_id IN (306, 506) \
                     AND l.item_id IN (810410700, 810410800, 810413000, 810417000))";
    let rows = "content.cash_shop_product p \
                JOIN content.cash_shop_product_item l USING (cash_shop_product_id)";
    let wrong = texts(
        pool,
        &format!(
            "SELECT p.cash_shop_product_id || ' ' || l.item_id || ' ' || l.bound_hours || ' ' || l.is_tradable \
             FROM {rows} \
             WHERE l.bound_hours <> CASE WHEN {recorded} THEN 168 ELSE \
                       coalesce(substring(p.description FROM '(?:Trade|Merchant) available after (\\d+)h')::int, 0) END \
                OR (p.description LIKE '%Merchant available after%' AND l.is_tradable) \
             ORDER BY 1"
        ),
    )
    .await;
    assert!(wrong.is_empty(), "{wrong:?}");
    // Vacuum guard: how many products carry each time.
    let counts = texts(
        pool,
        &format!(
            "SELECT l.bound_hours || ' ' || l.is_tradable || ' ' || count(DISTINCT p.cash_shop_product_id) \
             FROM {rows} WHERE l.bound_hours > 0 GROUP BY l.bound_hours, l.is_tradable ORDER BY 1"
        ),
    )
    .await;
    assert_eq!(counts, ["168 false 4", "168 true 4", "48 true 40"]);
}

/// K255 (1): the products that are never traded and what else their own text forbids; every other row is free
/// but the four Mega potions of K252 (1).
async fn nine_products_are_never_traded(group: &ImportedGroup) {
    let rows = texts(
        group.db.pool(),
        "SELECT cash_shop_product_id || ' ' || is_sellable || ' ' || is_bankable || ' ' \
                || CASE WHEN description LIKE '%Cannot be traded or sold or stored in the bank.%' THEN 'bank' \
                        WHEN description LIKE '%Cannot be traded or sold.%' THEN 'sold' \
                        WHEN description LIKE '%Non-tradable.%' THEN 'trade' ELSE '-' END \
         FROM content.cash_shop_product_item JOIN content.cash_shop_product USING (cash_shop_product_id) \
         WHERE NOT (is_tradable AND is_sellable AND is_bankable) AND bound_hours = 0 \
         ORDER BY cash_shop_product_id",
    )
    .await;
    assert_eq!(
        rows,
        [
            "173 true true trade",  // Faction Change Scroll
            "287 false false bank", // Quiver of Eternity
            "309 false true sold",  // Mega health potion (Plus)
            "310 false true sold",  // Mega mana potion (Plus)
            "312 false true sold",  // Eternal Heritage
            "487 false true sold",
            "489 false true sold",
            "490 false true sold",
            "503 true true trade",
        ]
    );
}

/// K200, product by product: what each of the 21 products gives now (item:count:uses:hours).
async fn the_products_of_k200_are_on_sale_as_decided(group: &ImportedGroup) {
    let given = texts(
        group.db.pool(),
        "SELECT p.cash_shop_product_id || ' ' || p.is_on_sale || ' ' || string_agg(l.item_id || ':' || l.item_count \
                || ':' || coalesce(l.use_count::text, '-') || ':' || coalesce(l.duration_hours::text, '-'), ' ' ORDER BY l.item_id) \
         FROM content.cash_shop_product p JOIN content.cash_shop_product_item l USING (cash_shop_product_id) \
         WHERE p.cash_shop_product_id = ANY($1) GROUP BY p.cash_shop_product_id, p.is_on_sale ORDER BY p.cash_shop_product_id"
            .replace("$1", &format!("ARRAY{K200:?}"))
            .as_str(),
    )
    .await;
    assert_eq!(
        given,
        [
            "54 true 508149200:1:-:720", // Kitty (Siamese): the item with the name
            "162 true 800010000:1:30:-", // Defense Scroll
            "165 true 800014000:1:10:-", // Attack Scroll, 50 Rise Cash
            "166 true 800014000:1:50:-", // Attack Scroll, 200
            "169 true 379129000:1:50:-", // Speed Scroll
            "182 true 810411300:1:1:-",  // XP Boost Scrolls
            "183 true 810411400:1:1:-",
            "184 true 810411500:1:1:-",
            "275 true 810411800:1:1:-",
            "276 true 800016000:1:10:-", // Great HP Scroll, 110
            "277 true 800016000:1:50:-", // Great HP Scroll, 495
            "278 true 800017000:1:10:-", // Great Defense Scroll, 110
            "279 true 800017000:1:50:-", // Great Defense Scroll, 495
            "284 true 800023000:1:20:-", // Heroism Scroll
            "290 true 810411900:1:1:-",
            "329 true 700012001:1:-:720 800450220:1:-:720", // Craft Premium: the bag and Tekir
            "331 true 800027000:1:10:-",                    // Scroll of Valor
            "427 true 807250001:1:-:720 807260001:1:-:720", // Rhino Armor (Male) (Defense)
            "478 true 800027000:1:10:-",
            "498 true 800023000:1:20:-",
            "507 true 700012001:1:-:720 800450220:1:-:720",
        ]
    );
    // the corrected text of the Rhino costume is the one of its Defense siblings
    let texts_of = texts(
        group.db.pool(),
        "SELECT count(DISTINCT description)::text FROM content.cash_shop_product WHERE cash_shop_product_id IN (427, 428)",
    )
    .await;
    assert_eq!(texts_of, ["1"]);
}

async fn a_second_import_changes_nothing(group: &ImportedGroup) {
    let all = |pool: PgPool| async move {
        let mut rows = Vec::new();
        for (table, _) in TABLES {
            let query = format!("SELECT t::text FROM content.{table} t ORDER BY t");
            rows.push(texts(&pool, &query).await);
        }
        rows
    };
    let pool = group.db.pool();
    // an operator's change survives as well
    exec(
        pool,
        "UPDATE content.cash_shop_product SET price = price + 1, stock = 7 WHERE cash_shop_product_id = 529",
    )
    .await;
    let before = all(pool.clone()).await;
    let (_dir, options) = options();
    let again = run_import(pool, &options).await.unwrap();
    assert_eq!(again.tables.len(), IMPORTED.len());
    for table in &again.tables {
        assert_eq!((table.inserted, table.updated, table.deleted), (0, 0, 0));
    }
    assert_eq!(all(pool.clone()).await, before);
}

fn options() -> (tempfile::TempDir, ro_import::ImportOptions) {
    let names: Vec<&str> = IMPORTED.iter().chain(&TABLES).map(|(t, _)| *t).collect();
    real_mapping_options(&names)
}

#[tokio::test]
async fn checks_of_the_products_beside_the_imported_items() {
    let (_dir, options) = options();
    let group = ImportedGroup::import(&options).await;
    check("rows", the_rows_are_the_data_file(&group)).await;
    check("sale", nothing_guessed_is_on_sale(&group)).await;
    check(
        "pages",
        every_product_is_in_a_page_or_known_to_be_in_none(&group),
    )
    .await;
    check("references", every_item_and_premium_exists(&group)).await;
    check(
        "costumes",
        a_costume_is_a_helmet_and_a_body_of_the_named_race(&group),
    )
    .await;
    check("durations", an_item_lasts_as_long_as_its_product(&group)).await;
    check(
        "bound times",
        the_bound_times_are_the_recorded_and_the_official_ones(&group),
    )
    .await;
    check("K255", nine_products_are_never_traded(&group)).await;
    check("K200", the_products_of_k200_are_on_sale_as_decided(&group)).await;
    check("re-import", a_second_import_changes_nothing(&group)).await;
}

// --- the migration ------------------------------------------------------------------------------------

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for (name, _) in TABLES {
        let path = repository_root().join(format!("docs/data/mapping/{name}.toml"));
        let text = fs::read_to_string(path).unwrap();
        let mapping = parse_mapping(name, &text, &ExtractorRegistry::builtin())
            .unwrap_or_else(|e| panic!("{name}: {e:?}"));
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let mut comment = "server: new".to_owned();
                if let Some(unit) = c.unit {
                    comment.push_str(&format!("; unit: {}", unit.comment_word()));
                }
                if let Some(name) = &c.enum_name {
                    comment.push_str(&format!("; enum: {name}"));
                }
                let null = if c.nullable { "null" } else { "not null" };
                format!("{} {} {null} | {comment}", c.target, c.ty.sql_name())
            })
            .collect();
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') FROM pg_attribute \
                 WHERE attrelid = 'content.{name}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        assert_eq!(stored, designed, "{name}");
        columns += designed.len();
    }
    // cash_shop_product_item: 7 + bound_hours and the three flags of content 0103 to 0105 (K252, K255)
    assert_eq!(columns, 15 + 3 + 3 + 11 + 5, "vacuum guard");
}

/// The inserts of the next test: table suffix, values, the constraint (its name without the table) that
/// refuses them, empty for an accepted row. Product 9000 is accepted first, 9001 never exists.
const INSERTS: [(&str, &str, &str); 39] = [
    ("", "9000, 'a', '', 1, 1, 2, 0, 1, 1, 0", ""),
    ("", "9000, 'a', '', 1, 1, NULL, NULL, NULL, NULL, 0", "pkey"),
    (
        "",
        "0, 'a', '', 1, 1, NULL, NULL, NULL, NULL, 0",
        "cash_shop_product_id_check",
    ),
    (
        "",
        "9001, ' ', '', 1, 1, NULL, NULL, NULL, NULL, 0",
        "name_check",
    ),
    (
        "",
        "9001, 'a', '', 0, 1, NULL, NULL, NULL, NULL, 0",
        "price_check",
    ),
    (
        "",
        "9001, 'a', '', 5, 1, 5, NULL, NULL, NULL, 0",
        "old_price_check",
    ),
    (
        "",
        "9001, 'a', '', 1, 1, NULL, -1, NULL, NULL, 0",
        "stock_check",
    ),
    (
        "",
        "9001, 'a', '', 1, 1, NULL, NULL, 0, NULL, 0",
        "duration_days_check",
    ),
    (
        "",
        "9001, 'a', '', 1, 1, NULL, NULL, NULL, 0, 0",
        "required_level_check",
    ),
    (
        "",
        "9001, 'a', '', 1, 1, NULL, NULL, NULL, NULL, -1",
        "sort_order_check",
    ),
    ("_category", "9000, 1, 0", ""),
    ("_category", "9000, 1, 1", "pkey"),
    ("_category", "9000, 2, -1", "sort_order_check"),
    ("_category", "9001, 1, 0", "cash_shop_product_id_fkey"),
    ("_image", "9000, 0, 'a.png'", ""),
    ("_image", "9000, 0, 'b.png'", "pkey"),
    (
        "_image",
        "9000, 1, 'a.png'",
        "cash_shop_product_id_file_name_key",
    ),
    ("_image", "9000, -1, 'b.png'", "sort_order_check"),
    // a name is never a path
    ("_image", "9000, 1, '../b.png'", "file_name_check"),
    ("_image", "9001, 0, 'a.png'", "cash_shop_product_id_fkey"),
    ("_item", "9000, 1, 1, NULL, NULL, 'guessed', 'test'", ""),
    ("_item", "9000, 1, 2, NULL, NULL, 'guessed', 'test'", "pkey"),
    (
        "_item",
        "9000, 2, 0, NULL, NULL, 'guessed', 'test'",
        "item_count_check",
    ),
    (
        "_item",
        "9000, 2, 1, 0, NULL, 'guessed', 'test'",
        "use_count_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, 0, 'guessed', 'test'",
        "duration_hours_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'guessed', 'test', -1",
        "bound_hours_check",
    ),
    // Sold never, yet tradable; sold never, yet with a time; kept from the bank, yet sellable.
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'guessed', 'test', 0, true, false",
        "limits_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'guessed', 'test', 1, false, false",
        "limits_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'guessed', 'test', 0, false, true, false",
        "limits_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'likely', 'test'",
        "row_status_check",
    ),
    (
        "_item",
        "9000, 2, 1, NULL, NULL, 'guessed', ' '",
        "row_basis_check",
    ),
    (
        "_item",
        "9001, 1, 1, NULL, NULL, 'guessed', 'test'",
        "cash_shop_product_id_fkey",
    ),
    ("_premium", "9000, 1, 720, 'guessed', 'test'", ""),
    ("_premium", "9000, 1, 1, 'guessed', 'test'", "pkey"),
    // 0 is no premium
    (
        "_premium",
        "9000, 0, 720, 'guessed', 'test'",
        "premium_type_check",
    ),
    (
        "_premium",
        "9000, 3, 0, 'guessed', 'test'",
        "duration_hours_check",
    ),
    (
        "_premium",
        "9000, 3, 720, 'likely', 'test'",
        "row_status_check",
    ),
    (
        "_premium",
        "9000, 3, 720, 'guessed', ' '",
        "row_basis_check",
    ),
    (
        "_premium",
        "9001, 3, 720, 'guessed', 'test'",
        "cash_shop_product_id_fkey",
    ),
];

#[tokio::test]
async fn the_constraints_refuse_what_the_documents_exclude() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    let mut refused = BTreeSet::new();
    for (child, values, constraint) in INSERTS {
        let columns = if child.is_empty() {
            "(cash_shop_product_id, name, description, price, currency, old_price, stock, duration_days, required_level, sort_order) "
        } else {
            ""
        };
        let table = format!("cash_shop_product{child}");
        let sql = format!("INSERT INTO content.{table} {columns}VALUES ({values})");
        let expected = (!constraint.is_empty()).then(|| format!("{table}_{constraint}"));
        assert_eq!(violated(pool, &sql).await, expected, "{sql}");
        refused.extend(expected);
    }
    // no constraint of the five tables is without its refused insert (NOT NULL: the mapping check)
    let named: BTreeSet<String> = texts(
        pool,
        "SELECT conname::text FROM pg_constraint \
         WHERE conrelid::regclass::text LIKE 'content.cash_shop_product%' AND contype <> 'n'",
    )
    .await
    .into_iter()
    .collect();
    assert_eq!(named, refused);
    // a product is not deleted under its rows, and a new one is not on sale until somebody says so
    let delete = "DELETE FROM content.cash_shop_product WHERE cash_shop_product_id = 9000";
    assert!(
        violated(pool, delete)
            .await
            .is_some_and(|c| c.ends_with("_cash_shop_product_id_fkey"))
    );
    assert_eq!(
        texts(
            pool,
            "SELECT is_on_sale::text FROM content.cash_shop_product WHERE cash_shop_product_id = 9000"
        )
        .await,
        ["false"]
    );
}

/// G-P8-71: since the switch to client build 2026-12-17 (content/0292) product 548 "Watcher" is on sale with ten
/// pieces of its item (508220001 of that build, the scroll of `/playerinfo`), and with nothing else.
#[tokio::test]
async fn the_watcher_is_on_sale_since_the_build_switch() {
    const PRODUCTS: &str = "SELECT cash_shop_product_id || ' ' || is_on_sale \
                            FROM content.cash_shop_product ORDER BY cash_shop_product_id";
    const ITEMS: &str = "SELECT cash_shop_product_id || ' ' || item_id || ' ' || item_count || ' ' \
                         || coalesce(use_count::text, '-') || ' ' || coalesce(duration_hours::text, '-') || ' ' \
                         || bound_hours || ' ' || is_tradable || ' ' || is_sellable || ' ' || is_bankable || ' ' \
                         || row_status || ' ' || row_basis \
                         FROM content.cash_shop_product_item ORDER BY cash_shop_product_id, item_id";
    let db = TestDb::tx().await;
    let pool = db.pool();
    let products = texts(pool, PRODUCTS).await;
    let items = texts(pool, ITEMS).await;
    assert_eq!(products.len(), 373, "vacuum guard");
    assert_eq!(items.len(), 543, "vacuum guard");
    assert!(products.contains(&format!("{WATCHER} true")));
    let watcher: Vec<&String> = items
        .iter()
        .filter(|row| row.starts_with(&format!("{WATCHER} ")))
        .collect();
    assert_eq!(
        watcher,
        [&format!(
            "{WATCHER} {WATCHER_ITEM} {WATCHER_PIECES} - - 0 true true true verified {WATCHER_BASIS}"
        )]
    );
}
