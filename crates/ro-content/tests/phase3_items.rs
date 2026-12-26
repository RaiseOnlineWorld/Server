//! Items, shop lists, drop tables, drop caps and chests (Phase 3 Task 13) against a migrated test
//! database with hand-written rows. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_content::{
    ChestChance, ContentError, DropGroupId, DropRate, DropReward, Expiration, ItemDef, PremiumKind,
    RuneLayout, SellingGroupId, TEST_SHOP, load_content,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_util::{Gold, ItemId, NpcId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-04";
const KNIFE: i32 = 110_010_041;
const POTION: i32 = 389_020_000;
const SCROLL: i32 = 379_000_000;
const BAR: i32 = 379_107_000;
const CHEST: i32 = 820_000_001;

/// A database with the build row and nothing else.
async fn empty() -> TestDb {
    let db = TestDb::pooled().await;
    exec(
        db.pool(),
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_IMPORTED_NAMES
        ),
    )
    .await;
    db
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Inserts one row into `content.<table>`: every NOT NULL column without a default that `set` does not
/// name gets 0, '' or false (a column with a default, such as the member conditions of migration
/// content 0022, gets it); `set` holds `(column, SQL literal)` and may name nullable columns too.
async fn insert(pool: &PgPool, table: &str, set: &[(&str, &str)]) {
    let columns: Vec<(String, String)> = sqlx::query_as(
        "SELECT column_name::text, data_type::text FROM information_schema.columns \
         WHERE table_schema = 'content' AND table_name = $1 AND is_nullable = 'NO' \
         AND column_default IS NULL ORDER BY ordinal_position",
    )
    .bind(table)
    .fetch_all(pool)
    .await
    .unwrap();
    assert!(!columns.is_empty(), "no table content.{table}");
    let mut names = Vec::new();
    let mut values = Vec::new();
    for (name, data_type) in &columns {
        names.push(name.clone());
        values.push(match set.iter().find(|(n, _)| n == name) {
            Some((_, literal)) => (*literal).to_owned(),
            None if data_type == "text" => "''".to_owned(),
            None if data_type == "boolean" => "false".to_owned(),
            None => "0".to_owned(),
        });
    }
    for (name, literal) in set {
        if !names.iter().any(|n| n == name) {
            names.push((*name).to_owned());
            values.push((*literal).to_owned());
        }
    }
    exec(
        pool,
        &format!(
            "INSERT INTO content.{table} ({}) VALUES ({})",
            names.join(", "),
            values.join(", ")
        ),
    )
    .await;
}

async fn item(pool: &PgPool, item_id: i32, set: &[(&str, &str)]) {
    let id = item_id.to_string();
    let mut all = vec![("item_id", id.as_str())];
    all.extend_from_slice(set);
    insert(pool, "item", &all).await;
}

async fn plain_items(pool: &PgPool, ids: &[i32]) {
    for id in ids {
        item(pool, *id, &[]).await;
    }
}

#[tokio::test]
async fn item_number_resolves_through_item_base() {
    // E-2 / item.md 4: base = number / 1000 * 1000; the base names the ext table of the row.
    let db = empty().await;
    let pool = db.pool();
    insert(
        pool,
        "item_base",
        &[("item_base_id", "110010000"), ("extension_number", "0")],
    )
    .await;
    insert(
        pool,
        "item_base",
        &[("item_base_id", "136160000"), ("extension_number", "8")],
    )
    .await;
    item(pool, KNIFE, &[("extension_number", "0")]).await;
    // The row lies in ext table 4, its base names table 8: the client cannot reach it.
    item(pool, 136_160_041, &[("extension_number", "4")]).await;
    // No base at all.
    item(pool, 120_110_001, &[("extension_number", "0")]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().items, 3);
    assert_eq!(c.counts().item_bases, 2);
    assert!(c.items.is_reachable(ItemId(KNIFE)));
    assert!(!c.items.is_reachable(ItemId(136_160_041)));
    assert!(!c.items.is_reachable(ItemId(120_110_001)));
    assert!(!c.items.is_reachable(ItemId(110_010_042)));
    assert_eq!(
        c.items.base(ItemId(KNIFE)).unwrap().item_base_id,
        ItemId(110_010_000)
    );
    // Existence is the row (every foreign key points to it), reachability is separate.
    assert!(c.items.get(ItemId(136_160_041)).is_some());
    assert!(c.items.get(ItemId(110_010_042)).is_none());
}

#[tokio::test]
async fn unresolved_item_columns_are_not_loaded() {
    // The columns of item.md whose meaning is open carry values here; the loaded definition has no
    // field for them. The destructuring below names every field: a new field fails to compile until
    // this test (and the column's table document) says why it may be loaded.
    let db = empty().await;
    let pool = db.pool();
    item(
        pool,
        KNIFE,
        &[
            ("name", "'Basic Knife (+1)'"),
            ("kind", "11"),
            ("slot", "3"),
            ("race", "13"),
            ("class", "2"),
            ("required_level", "5"),
            ("required_strength", "10"),
            ("required_stamina", "11"),
            ("required_dexterity", "12"),
            ("required_intelligence", "13"),
            ("required_charisma", "14"),
            ("countable", "0"),
            ("weight", "7"),
            ("buy_price", "600"),
            ("sell_price", "1"),
            ("duration", "400"),
            ("damage", "15"),
            ("delay", "109"),
            ("range", "10"),
            ("defense", "3"),
            ("strength_bonus", "4"),
            ("maximum_health_bonus", "50"),
            ("maximum_mana_bonus", "60"),
            ("fire_resistance", "21"),
            ("cold_resistance", "22"),
            ("lightning_resistance", "23"),
            ("magic_resistance", "24"),
            ("poison_resistance", "25"),
            ("curse_resistance", "26"),
            // Resolved by the stat recalc (fad 1.2, Task 22).
            ("hit_rate", "41"),
            ("evasion_rate", "1"),
            ("dagger_defense", "31"),
            ("sword_defense", "32"),
            ("mace_defense", "33"),
            ("axe_defense", "34"),
            ("spear_defense", "35"),
            ("bow_defense", "36"),
            ("jamadar_defense", "1"),
            ("required_maximum_level", "90"),
            ("required_rank", "1"),
            ("required_title", "1"),
            // Resolved by GetMagicDamage (Phase 3 Task 24, formulas-skill-damage.md 4.3).
            ("fire_damage", "31"),
            ("ice_damage", "32"),
            ("lightning_damage", "33"),
            ("poison_damage", "34"),
            ("health_drain", "35"),
            ("mana_damage", "36"),
            ("mana_drain", "37"),
            ("mirror_damage", "38"),
            // Unresolved: meaning open (item.md 2a).
            ("effect1", "469137"),
            ("selling_group", "253137"),
            ("item_type", "5137"),
            ("drop_rate", "137"),
            // Phase 4 Task 12: the sets, the runes' quality and the gear score.
            ("item_class", "35"),
            ("set_number", "112"),
            ("set_extra_number", "183"),
            ("gear_score_warrior", "41"),
            ("gear_score_rogue", "42"),
            ("gear_score_mage", "43"),
            ("gear_score_priest", "44"),
            ("effect2", "-355"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let def = c.items.get(ItemId(KNIFE)).unwrap();
    let ItemDef {
        item: character_list,
        buy_price,
        sells_at_full_price,
        damage,
        attack_delay,
        range,
        required_strength,
        required_stamina,
        required_dexterity,
        required_intelligence,
        required_charisma,
        fire_resistance,
        cold_resistance,
        lightning_resistance,
        magic_resistance,
        poison_resistance,
        curse_resistance,
        hit_rate,
        evasion_rate,
        weapon_defense,
        required_maximum_level,
        required_rank,
        required_title,
        elemental,
        gear,
        effect_magic,
    } = def.clone();
    // `effect1` reaches only a mount or pet item (Phase 4 Task 13); the knife's sentinel does not.
    assert_eq!(effect_magic, 0);
    assert_eq!(
        gear,
        ro_content::ItemGear {
            quality: 35,
            set_number: 112,
            set_extra_number: 183,
            scores: [41, 42, 43, 44],
            score_bonus: -355,
        }
    );
    assert_eq!(
        elemental,
        ro_content::ElementalDamage {
            fire_damage: 31,
            ice_damage: 32,
            lightning_damage: 33,
            poison_damage: 34,
            health_drain: 35,
            mana_damage: 36,
            mana_drain: 37,
            mirror_damage: 38,
        }
    );
    // At runtime too: no value of an unresolved column reaches the loaded definition, whatever the
    // field is called (the sentinels end in 137 and appear nowhere in the resolved columns).
    let shown = format!("{def:?}");
    for sentinel in ["469137", "253137", "5137"] {
        assert!(!shown.contains(sentinel), "{sentinel} in {shown}");
    }
    let ro_content::Item {
        item_id,
        extension_number,
        name,
        kind,
        slot,
        race_code,
        class_code,
        required_level,
        weight,
        defense,
        strength_bonus,
        stamina_bonus,
        dexterity_bonus,
        intelligence_bonus,
        charisma_bonus,
        maximum_health_bonus,
        maximum_mana_bonus,
        duration,
        countable,
    } = character_list.clone();
    assert_eq!((item_id, extension_number), (ItemId(KNIFE), 0));
    assert_eq!(
        (
            stamina_bonus,
            dexterity_bonus,
            intelligence_bonus,
            charisma_bonus
        ),
        (0, 0, 0, 0)
    );
    let _ = (
        name,
        kind,
        slot,
        race_code,
        class_code,
        required_level,
        weight,
        defense,
    );
    let _ = (
        strength_bonus,
        maximum_health_bonus,
        maximum_mana_bonus,
        duration,
        countable,
    );
    assert_eq!(character_list.name, "Basic Knife (+1)");
    assert_eq!(
        (
            character_list.kind,
            character_list.slot,
            character_list.race_code
        ),
        (11, 3, 13)
    );
    assert_eq!(
        (character_list.class_code, character_list.required_level),
        (2, 5)
    );
    assert_eq!((character_list.weight, character_list.duration), (7, 400));
    assert_eq!(
        (character_list.defense, character_list.strength_bonus),
        (3, 4)
    );
    assert_eq!(
        (
            character_list.maximum_health_bonus,
            character_list.maximum_mana_bonus,
            character_list.countable
        ),
        (50, 60, 0)
    );
    assert_eq!(buy_price, Gold(600));
    assert!(sells_at_full_price);
    assert_eq!((damage, attack_delay, range), (15, 109, 10));
    assert_eq!((hit_rate, evasion_rate), (41, 1));
    assert_eq!(
        weapon_defense,
        ro_content::WeaponDefense {
            dagger: 31,
            sword: 32,
            mace: 33,
            axe: 34,
            spear: 35,
            bow: 36,
            jamadar: 1,
        }
    );
    assert_eq!(
        (required_maximum_level, required_rank, required_title),
        (90, 1, 1)
    );
    assert_eq!(
        (
            required_strength,
            required_stamina,
            required_dexterity,
            required_intelligence,
            required_charisma
        ),
        (10, 11, 12, 13, 14)
    );
    assert_eq!(
        (
            fire_resistance,
            cold_resistance,
            lightning_resistance,
            magic_resistance,
            poison_resistance,
            curse_resistance
        ),
        (21, 22, 23, 24, 25, 26)
    );
    // The flag is `sell_price` = 1 and nothing else: 0 and 2 are not the flag.
    exec(pool, "UPDATE content.item SET sell_price = 2;").await;
    let c = load_content(pool).await.unwrap();
    assert!(!c.items.get(ItemId(KNIFE)).unwrap().sells_at_full_price);
}

#[tokio::test]
async fn max_stack_is_the_client_constant_for_countable_items_only() {
    // R3-01: `StackMaximum` = 9999 in `MoveInventoryStackFunc`; the merge is gated by `Countable`.
    let db = empty().await;
    let pool = db.pool();
    item(pool, KNIFE, &[("countable", "0")]).await;
    item(pool, POTION, &[("countable", "1")]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.items.get(ItemId(KNIFE)).unwrap().max_stack(), None);
    assert_eq!(c.items.get(ItemId(POTION)).unwrap().max_stack(), Some(9999));
}

#[tokio::test]
async fn shop_list_offers_only_its_items() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION, SCROLL]).await;
    for (group, item) in [(201, KNIFE), (253, POTION), (253, SCROLL)] {
        insert(
            pool,
            "npc_shop_item",
            &[
                ("selling_group_id", &group.to_string()),
                ("item_id", &item.to_string()),
            ],
        )
        .await;
    }
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().shop_rows, 3);
    let weapons = c.shops.list(SellingGroupId(201)).unwrap();
    assert!(weapons.offers(ItemId(KNIFE)));
    assert!(!weapons.offers(ItemId(POTION)));
    let potions = c.shops.list(SellingGroupId(253)).unwrap();
    assert!(potions.offers(ItemId(POTION)) && potions.offers(ItemId(SCROLL)));
    assert_eq!(potions.len(), 2);
    assert!(c.shops.list(SellingGroupId(999)).is_none());
}

#[tokio::test]
async fn test_shop_is_list_1000() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION]).await;
    insert(
        pool,
        "npc_shop_item",
        &[
            ("selling_group_id", "1000"),
            ("item_id", &KNIFE.to_string()),
            ("sell_price", "5"),
        ],
    )
    .await;
    insert(
        pool,
        "npc_shop_item",
        &[
            ("selling_group_id", "1000"),
            ("item_id", &POTION.to_string()),
        ],
    )
    .await;
    insert(
        pool,
        "npc_shop_item",
        &[("selling_group_id", "201"), ("item_id", &KNIFE.to_string())],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(TEST_SHOP, SellingGroupId(1000));
    assert!(c.shops.is_test_shop(SellingGroupId(1000)));
    assert!(!c.shops.is_test_shop(SellingGroupId(201)));
    let test = c.shops.list(TEST_SHOP).unwrap();
    // The row's `sell_price` is the pieces handed out, 1 when 0; an NPC list never gives free items.
    assert_eq!(test.test_shop_pieces(ItemId(KNIFE)), Some(5));
    assert_eq!(test.test_shop_pieces(ItemId(POTION)), Some(1));
    assert_eq!(
        c.shops
            .list(SellingGroupId(201))
            .unwrap()
            .test_shop_pieces(ItemId(KNIFE)),
        None
    );
}

async fn offer(pool: &PgPool, group: i32, item_id: i32) {
    insert(
        pool,
        "npc_shop_item",
        &[
            ("selling_group_id", &group.to_string()),
            ("item_id", &item_id.to_string()),
        ],
    )
    .await;
}

/// Phase 4 Task 14: a premium value the client's bodies cannot hold, or one that would turn a bonus
/// into a loss, stops the boot; a kind's flags and its band are read as stored.
#[tokio::test]
async fn a_premium_value_out_of_range_stops_the_boot() {
    let db = empty().await;
    let pool = db.pool();
    insert(
        pool,
        "premium_type",
        &[
            ("premium_type", "3"),
            ("drop_percent", "100"),
            ("free_skill_redistribution", "1"),
            ("bonus_loyalty", "10"),
        ],
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.premium_exp VALUES (1, 3, 10, 20, 50);",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let row = c.premiums.row(PremiumKind(3)).unwrap();
    assert_eq!((row.drop_percent, row.bonus_loyalty), (100, 10));
    assert!(row.free_skill_redistribution && !row.free_stat_redistribution);
    let at = |level| c.premiums.experience_percent(PremiumKind(3), level);
    assert_eq!([at(9), at(10), at(20), at(21)], [0, 50, 50, 0]);
    let mut refused = 0;
    for (change, table, column) in [
        (
            "premium_type SET drop_percent = -1",
            "premium_type",
            "drop_percent",
        ),
        (
            "premium_type SET drop_percent = 65536",
            "premium_type",
            "drop_percent",
        ),
        (
            "premium_type SET bonus_loyalty = -1",
            "premium_type",
            "bonus_loyalty",
        ),
        ("premium_exp SET percent = -1", "premium_exp", "percent"),
    ] {
        let restore = format!("UPDATE content.{table} SET {column} = 1;");
        exec(pool, &format!("UPDATE content.{change};")).await;
        match load_content(pool).await.unwrap_err() {
            ContentError::InvalidValue {
                table: t,
                column: c,
                ..
            } => assert_eq!((t, c), (table, column)),
            other => panic!("{change}: {other}"),
        }
        exec(pool, &restore).await;
        refused += 1;
    }
    assert_eq!(refused, 4, "vacuum guard");
}

/// K52, K189: an override replaces only the columns it sets, only of its own row; one whose imported
/// row is gone stops the boot, as bands that contradict each other do.
#[tokio::test]
async fn a_premium_override_replaces_the_values_it_sets() {
    let db = empty().await;
    let pool = db.pool();
    for kind in ["3", "4"] {
        insert(
            pool,
            "premium_type",
            &[
                ("premium_type", kind),
                ("drop_percent", "7"),
                ("noah_percent", "8"),
            ],
        )
        .await;
    }
    exec(
        pool,
        "INSERT INTO content.premium_exp VALUES (70, 3, 1, 10, 50), (71, 3, 11, 20, 40);
         INSERT INTO content.premium_type_override (premium_type, drop_percent, source)
             VALUES (3, 0, 'test');
         INSERT INTO content.premium_exp_override (premium_exp_id, percent, source)
             VALUES (71, 30, 'test');",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let changed = c.premiums.row(PremiumKind(3)).unwrap();
    assert_eq!((changed.drop_percent, changed.noah_percent), (0, 8));
    assert_eq!(c.premiums.row(PremiumKind(4)).unwrap().drop_percent, 7);
    let at = |level| c.premiums.experience_percent(PremiumKind(3), level);
    assert_eq!([at(10), at(11), at(20), at(21)], [50, 30, 30, 0]);
    let mut stray = 0;
    for (table, key, columns, id) in [
        ("premium_type", "premium_type", "(99, 5, 'test')", 99),
        ("premium_exp", "premium_exp_id", "(999, 5, 'test')", 999),
    ] {
        let value = if table == "premium_exp" {
            "percent"
        } else {
            "drop_percent"
        };
        exec(
            pool,
            &format!(
                "INSERT INTO content.{table}_override ({key}, {value}, source) VALUES {columns};"
            ),
        )
        .await;
        let refused = load_content(pool).await.unwrap_err();
        assert_eq!(
            refused.to_string(),
            format!(
                "content.{table}_override: {key} {id} changes no row: content.{table} has no {key} {id}"
            )
        );
        exec(
            pool,
            &format!("DELETE FROM content.{table}_override WHERE {key} = {id};"),
        )
        .await;
        stray += 1;
    }
    assert_eq!(stray, 2, "vacuum guard");
    exec(
        pool,
        "UPDATE content.premium_exp_override SET minimum_level = 10 WHERE premium_exp_id = 71;",
    )
    .await;
    let refused = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            refused,
            ContentError::InvalidValue {
                table: "premium_exp",
                ..
            }
        ),
        "{refused}"
    );
}

#[tokio::test]
async fn a_list_that_buys_back_above_its_price_stops_the_boot() {
    // npc_shop_item.md 2d.1: 600 / 5 x (100 + 400) / 100 = 600 passes, at 401 it is 720.. > 600.
    let db = empty().await;
    let pool = db.pool();
    item(pool, KNIFE, &[("buy_price", "600")]).await;
    offer(pool, 201, KNIFE).await;
    insert(pool, "premium_type", &[("item_sell_percent", "400")]).await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.shops.highest_sell_percent(), 400);
    exec(
        pool,
        "UPDATE content.premium_type SET item_sell_percent = 401;",
    )
    .await;
    match load_content(pool).await.unwrap_err() {
        ContentError::ShopSellBack {
            selling_group,
            item_id,
            price,
            sell_percent,
        } => assert_eq!(
            (selling_group, item_id, price, sell_percent),
            (201, KNIFE, 600, 401)
        ),
        other => panic!("{other}"),
    }
}

#[tokio::test]
async fn the_test_shop_is_not_checked_for_sell_back() {
    // The same offender that stops the boot in an NPC list loads in list 1000 (it gives items away,
    // nothing is bought from it).
    let db = empty().await;
    let pool = db.pool();
    item(pool, KNIFE, &[("buy_price", "600")]).await;
    offer(pool, 1000, KNIFE).await;
    insert(pool, "premium_type", &[("item_sell_percent", "500")]).await;
    let c = load_content(pool).await.unwrap();
    assert!(c.shops.list(TEST_SHOP).unwrap().offers(ItemId(KNIFE)));
    offer(pool, 201, KNIFE).await;
    assert!(matches!(
        load_content(pool).await.unwrap_err(),
        ContentError::ShopSellBack {
            selling_group: 201,
            ..
        }
    ));
}

#[tokio::test]
async fn a_full_price_item_passes_at_any_percent_and_sell_price_2_does_not() {
    // 1,000,000 / 5 x 600 / 100 = 1,200,000 would exceed the price at 500 percent: only the flag
    // (`sell_price` = 1, client GetShopGold) keeps the bar at its price. `sell_price` 2 is not the
    // flag: the client tests only for 1 when it sells (E-6), so it takes the normal formula.
    let db = empty().await;
    let pool = db.pool();
    item(pool, BAR, &[("buy_price", "1000000"), ("sell_price", "1")]).await;
    offer(pool, 255, BAR).await;
    insert(pool, "premium_type", &[("item_sell_percent", "500")]).await;
    load_content(pool).await.unwrap();
    exec(pool, "UPDATE content.item SET sell_price = 2;").await;
    assert!(matches!(
        load_content(pool).await.unwrap_err(),
        ContentError::ShopSellBack {
            selling_group: 255,
            ..
        }
    ));
    exec(pool, "UPDATE content.item SET sell_price = 0;").await;
    assert!(matches!(
        load_content(pool).await.unwrap_err(),
        ContentError::ShopSellBack { .. }
    ));
}

#[tokio::test]
async fn a_group_member_of_weight_zero_is_refused() {
    // The table's check forbids it; the loader must not depend on the check being there.
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE]).await;
    exec(
        pool,
        "ALTER TABLE content.monster_drop_group_item DROP CONSTRAINT monster_drop_group_item_weight_check;",
    )
    .await;
    insert(pool, "monster_drop_group", &[("drop_group_id", "55001")]).await;
    insert(
        pool,
        "monster_drop_group_item",
        &[
            ("drop_group_id", "55001"),
            ("member_number", "1"),
            ("item_id", &KNIFE.to_string()),
            ("amount", "1"),
            ("weight", "0"),
        ],
    )
    .await;
    match load_content(pool).await.unwrap_err() {
        ContentError::InvalidValue { table, column, .. } => {
            assert_eq!((table, column), ("monster_drop_group_item", "weight"));
        }
        other => panic!("{other}"),
    }
}

#[tokio::test]
async fn drop_slot_without_rate_never_fires() {
    // NULL = nobody entered a chance; a stored 0 = "drops nothing" (K238, content 0160). Both are read as
    // the client reads `sPercent` 0: skipped without a draw (fpl 5.3).
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION, SCROLL]).await;
    insert(pool, "npc_template", &[("npc_id", "1001")]).await;
    insert(
        pool,
        "monster_drop_table",
        &[("npc_id", "1001"), ("drop_table_id", "1001")],
    )
    .await;
    // Slot 1: NULL rate; slot 2: stored 0; slot 3: a chance.
    for (slot, item, rate) in [
        (1, KNIFE, None),
        (2, POTION, Some("0")),
        (3, SCROLL, Some("2500")),
    ] {
        let mut set = vec![
            ("drop_table_id", "1001".to_owned()),
            ("slot_number", slot.to_string()),
            ("item_id", item.to_string()),
        ];
        if let Some(rate) = rate {
            set.push(("drop_rate", rate.to_owned()));
        }
        let set: Vec<(&str, &str)> = set.iter().map(|(n, v)| (*n, v.as_str())).collect();
        insert(pool, "monster_drop_slot", &set).await;
    }
    let c = load_content(pool).await.unwrap();
    let table = c.drops.table_for(NpcId(1001)).unwrap();
    assert_eq!(table.slots.len(), 3);
    assert_eq!(table.slots[0].rate, None);
    assert!(!table.slots[0].can_fire());
    assert_eq!(table.slots[1].rate, None);
    assert_eq!(table.slots[2].rate, Some(DropRate(2500)));
    assert!(table.slots[2].can_fire());
    assert!(c.drops.table_for(NpcId(1002)).is_none());
}

#[tokio::test]
async fn drop_slot_names_an_item_or_a_group() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION]).await;
    insert(pool, "monster_drop_group", &[("drop_group_id", "55001")]).await;
    insert(
        pool,
        "monster_drop_group_item",
        &[
            ("drop_group_id", "55001"),
            ("member_number", "1"),
            ("item_id", &POTION.to_string()),
            ("amount", "1"),
            ("weight", "1"),
        ],
    )
    .await;
    insert(pool, "npc_template", &[("npc_id", "1001")]).await;
    insert(
        pool,
        "monster_drop_table",
        &[("npc_id", "1001"), ("drop_table_id", "1001")],
    )
    .await;
    insert(
        pool,
        "monster_drop_slot",
        &[
            ("drop_table_id", "1001"),
            ("slot_number", "1"),
            ("item_id", &KNIFE.to_string()),
        ],
    )
    .await;
    insert(
        pool,
        "monster_drop_slot",
        &[
            ("drop_table_id", "1001"),
            ("slot_number", "2"),
            ("drop_group_id", "55001"),
            ("rune_type", "3"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let slots = &c.drops.table_for(NpcId(1001)).unwrap().slots;
    assert_eq!(slots[0].reward, DropReward::Item(ItemId(KNIFE)));
    assert_eq!(slots[1].reward, DropReward::Group(DropGroupId(55001)));
    assert_eq!(
        (slots[0].rune_layout, slots[1].rune_layout),
        (RuneLayout::None, RuneLayout::from_code(3))
    );
    // Exactly one of the two columns (the table's check refuses both and neither).
    let both = sqlx::raw_sql(AssertSqlSafe(format!(
        "UPDATE content.monster_drop_slot SET drop_group_id = 55001 WHERE slot_number = 1 \
         AND item_id = {KNIFE}"
    )))
    .execute(pool)
    .await;
    assert!(both.is_err());
}

#[tokio::test]
async fn group_member_weights_are_loaded() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION]).await;
    insert(pool, "monster_drop_group", &[("drop_group_id", "55001")]).await;
    insert(pool, "monster_drop_group", &[("drop_group_id", "55002")]).await;
    for (member, item, amount, duration, expiration, weight) in [
        (1, KNIFE, 1, 100, 0, 1),
        (2, POTION, 20, 0, 60, 9),
        (3, POTION, 1, 0, 1_800_000_000, 2),
    ] {
        let set = [
            ("drop_group_id", "55001".to_owned()),
            ("member_number", member.to_string()),
            ("item_id", item.to_string()),
            ("amount", amount.to_string()),
            ("duration", duration.to_string()),
            ("expiration_time", expiration.to_string()),
            ("weight", weight.to_string()),
        ];
        let set: Vec<(&str, &str)> = set.iter().map(|(n, v)| (*n, v.as_str())).collect();
        insert(pool, "monster_drop_group_item", &set).await;
    }
    let c = load_content(pool).await.unwrap();
    let members = c.drops.group(DropGroupId(55001)).unwrap();
    assert_eq!(
        members.iter().map(|m| m.member.weight).collect::<Vec<_>>(),
        [1, 9, 2]
    );
    assert_eq!(members[0].member.item, ItemId(KNIFE));
    assert_eq!(members[0].member.duration, 100);
    assert_eq!(members[1].member.amount, 20);
    assert_eq!(members[1].member.expiration, Expiration::Minutes(60));
    assert_eq!(
        members[2].member.expiration,
        Expiration::UnixSeconds(1_800_000_000)
    );
    assert_eq!(members[0].member.expiration, Expiration::Never);
    // A group without members exists and is empty (the three client pools that have none).
    assert_eq!(c.drops.group(DropGroupId(55002)).unwrap().len(), 0);
    assert!(c.drops.group(DropGroupId(1)).is_none());
}

#[tokio::test]
async fn drop_limit_is_loaded() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, POTION]).await;
    insert(
        pool,
        "item_drop_limit",
        &[
            ("item_id", &KNIFE.to_string()),
            ("item_maximum_drop", "3"),
            ("reset_minutes", "1440"),
            ("item_rune_maximum_drop", "1"),
            ("reset_rune_minutes", "60"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let limit = c.drop_limits.get(ItemId(KNIFE)).unwrap();
    assert_eq!(
        (
            limit.maximum_drop,
            limit.reset_minutes,
            limit.rune_maximum_drop,
            limit.rune_reset_minutes
        ),
        (3, 1440, 1, 60)
    );
    assert!(c.drop_limits.get(ItemId(POTION)).is_none());
    assert_eq!(c.counts().drop_limits, 1);
}

#[tokio::test]
async fn chest_lots_name_an_item_or_a_group_and_a_chance_is_optional() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[CHEST, KNIFE, POTION]).await;
    insert(pool, "exchange_reward_group", &[("drop_group_id", "7001")]).await;
    insert(
        pool,
        "exchange_reward_group_item",
        &[
            ("drop_group_id", "7001"),
            ("member_number", "1"),
            ("item_id", &POTION.to_string()),
            ("amount", "5"),
            ("weight", "1"),
        ],
    )
    .await;
    let chest = CHEST.to_string();
    // Lot 1: an item with a weight; lot 2: a group with a percent chance; lot 3: no chance.
    insert(
        pool,
        "exchange_reward",
        &[
            ("exchange_reward_id", "1"),
            ("required_item_id", &chest),
            ("slot_number", "1"),
            ("item_id", &KNIFE.to_string()),
            ("item_count", "2"),
            ("item_duration", "0"),
            ("item_expiration", "0"),
            ("weight", "30"),
            ("is_active", "true"),
        ],
    )
    .await;
    insert(
        pool,
        "exchange_reward",
        &[
            ("exchange_reward_id", "2"),
            ("required_item_id", &chest),
            ("slot_number", "2"),
            ("drop_group_id", "7001"),
            ("chance_basis_points", "5000"),
            ("is_active", "true"),
        ],
    )
    .await;
    insert(
        pool,
        "exchange_reward",
        &[
            ("exchange_reward_id", "3"),
            ("required_item_id", &chest),
            ("slot_number", "3"),
            ("item_id", &POTION.to_string()),
            ("item_count", "1"),
            ("item_duration", "0"),
            ("item_expiration", "0"),
            ("is_active", "true"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let lots = c.chests.lots(ItemId(CHEST)).unwrap();
    assert_eq!(lots.len(), 3);
    assert_eq!(lots[0].reward, DropReward::Item(ItemId(KNIFE)));
    assert_eq!(lots[0].count, Some(2));
    assert_eq!(lots[0].chance, Some(ChestChance::Weight(30)));
    assert_eq!(lots[1].reward, DropReward::Group(DropGroupId(7001)));
    assert_eq!(lots[1].count, None);
    assert_eq!(lots[1].chance, Some(ChestChance::BasisPoints(5000)));
    assert_eq!(lots[2].chance, None);
    assert!(lots[0].can_be_given() && !lots[2].can_be_given());
    assert_eq!(c.chests.group(DropGroupId(7001)).unwrap()[0].amount, 5);
    // A chest nobody entered gives nothing.
    assert!(c.chests.lots(ItemId(KNIFE)).is_none());
}

#[tokio::test]
async fn drop_coverage_counts_monsters_without_chances_on_hand_rows() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE]).await;
    for npc in [1001, 1002, 1003] {
        insert(pool, "npc_template", &[("npc_id", &npc.to_string())]).await;
        insert(
            pool,
            "monster_drop_table",
            &[
                ("npc_id", &npc.to_string()),
                ("drop_table_id", &npc.to_string()),
            ],
        )
        .await;
    }
    for (table, rate) in [(1001, None), (1002, Some("100")), (1003, None)] {
        let mut set = vec![
            ("drop_table_id", table.to_string()),
            ("slot_number", "1".to_owned()),
            ("item_id", KNIFE.to_string()),
        ];
        if let Some(rate) = rate {
            set.push(("drop_rate", rate.to_owned()));
        }
        let set: Vec<(&str, &str)> = set.iter().map(|(n, v)| (*n, v.as_str())).collect();
        insert(pool, "monster_drop_slot", &set).await;
    }
    let c = load_content(pool).await.unwrap();
    let report = c.drops.coverage();
    assert_eq!(report.monsters_with_table, 3);
    assert_eq!(report.monsters_without_chance, 2);
    assert_eq!((report.slots, report.slots_without_chance), (3, 2));
}

/// Phase 4 Task 12: both set tables load every column into the field of its name. Each column of the one
/// row holds its own number.
#[tokio::test]
async fn both_set_tables_load_every_column() {
    let db = empty().await;
    let pool = db.pool();
    let mut compared = 0;
    for (table, key) in [
        ("item_set", "item_set_id"),
        ("item_set_extra", "item_set_extra_id"),
    ] {
        let columns: Vec<String> = sqlx::query_scalar(
            "SELECT column_name::text FROM information_schema.columns \
             WHERE table_schema = 'content' AND table_name = $1 AND data_type = 'integer' \
             ORDER BY ordinal_position",
        )
        .bind(table)
        .fetch_all(pool)
        .await
        .unwrap();
        let numbers: Vec<String> = (1..=columns.len()).map(|n| (100 + n).to_string()).collect();
        let set: Vec<(&str, &str)> = columns
            .iter()
            .zip(&numbers)
            .map(|(column, number)| (column.as_str(), number.as_str()))
            .collect();
        insert(pool, table, &set).await;
        let c = load_content(pool).await.unwrap();
        assert_eq!(columns[0], key);
        let row = if table == "item_set" {
            c.set_bonuses.set(101)
        } else {
            c.set_bonuses.extra(101)
        };
        let shown = format!("{:?}", row.unwrap());
        for (column, number) in &set {
            if [key, "set_real_id"].contains(column) {
                continue;
            }
            let field = format!(" {column}: {number}");
            assert!(shown.contains(&field), "{table}.{field} in {shown}");
            compared += 1;
        }
    }
    assert_eq!(compared, 2 * 95, "the numeric columns of both tables");
}

#[tokio::test]
async fn rune_scores_and_title_bonuses_load() {
    use ro_protocol::enums::{EExternalBonusTypes, EPlayerRankingGroups, ERuinType};
    let db = empty().await;
    let pool = db.pool();
    exec(
        pool,
        "INSERT INTO content.item_rune_gear_score VALUES (0, 'STRSTAT', 5, 35, 1.5, 2.5, 3.5, 4.5); \
         INSERT INTO content.specific_title_bonus \
         (specific_title_bonus_id, title, rank_index, rank_type, description, status) \
         VALUES (7, 'Champion_SecondaryRank', 2, 2, '', 1); \
         INSERT INTO content.specific_title_bonus_effect VALUES (7, 7, 750, false), (7, 10, 3, true); \
         INSERT INTO content.bonus_clamp_limit \
         (bonus_type, description, minimum_clamp, maximum_clamp, minimum_clamp_percent, \
          maximum_clamp_percent) VALUES (7, 'MaxHp', 0, 500, 0, 5), (10, 'Attack', 0, 1, 0, 20)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    for (class, multiplier) in [1.5, 2.5, 3.5, 4.5].into_iter().enumerate() {
        assert_eq!(
            c.rune_scores.multiplier(ERuinType::Strstat, 35, class),
            Some(multiplier)
        );
    }
    let title = c
        .title_bonuses
        .title(EPlayerRankingGroups::SecondaryBpRanking, 2);
    let values: Vec<_> = title
        .iter()
        .map(|b| (b.kind, b.value, b.is_percent))
        .collect();
    assert_eq!(
        values,
        [
            (EExternalBonusTypes::MaxHpBonus, 500, false),
            (EExternalBonusTypes::PhysicalAttack, 3, true)
        ],
        "each bounded by its own clamp"
    );
    assert_eq!((c.counts().rune_scores, c.counts().titles), (1, 1));
}

#[tokio::test]
async fn an_item_whose_set_number_is_no_byte_stops_the_boot() {
    let db = empty().await;
    item(db.pool(), KNIFE, &[("set_number", "256")]).await;
    let error = load_content(db.pool()).await.unwrap_err();
    assert!(
        matches!(
            &error,
            ContentError::InvalidValue {
                table: "item",
                column: "set_number",
                ..
            }
        ),
        "{error:?}"
    );
}

/// Phase 4 Task 20: a table that lost all its child rows is a broken import, not content.
#[tokio::test]
async fn a_parent_table_without_any_child_row_stops_the_boot() {
    let refused = [
        (
            "item_cross_exchange",
            "item_cross_exchange_item",
            vec![("item_cross_exchange_asset", "'a'"), ("price_type", "1")],
        ),
        (
            "rewindable_upgrade",
            "rewindable_upgrade_material",
            vec![
                ("rewindable_upgrade_asset", "'a'"),
                ("item_id", "110010041"),
                ("booster_item_id", "110010041"),
                ("success_item_id", "110010041"),
                ("fail_item_id", "110010041"),
            ],
        ),
        (
            "crafting_recipe",
            "crafting_recipe_list",
            vec![("recipe_asset", "'/Game/A.A'")],
        ),
    ];
    for (parent, child, row) in refused {
        let db = empty().await;
        plain_items(db.pool(), &[KNIFE]).await;
        assert!(load_content(db.pool()).await.is_ok(), "vacuum guard");
        insert(db.pool(), parent, &row).await;
        match load_content(db.pool()).await {
            Err(ContentError::NoChildRows {
                table,
                parent: named,
            }) => assert_eq!((table, named), (child, parent)),
            other => panic!("{parent}: {other:?}"),
        }
    }
}

/// Phase 4 Task 20: a single useless row beside good ones is reported, and the server starts.
#[tokio::test]
async fn a_single_useless_row_is_reported() {
    let db = empty().await;
    let pool = db.pool();
    plain_items(pool, &[KNIFE, SCROLL]).await;
    exec(
        pool,
        "TRUNCATE content.cash_shop_product CASCADE; TRUNCATE content.upgrade_enchant_scroll",
    )
    .await;
    for (id, on_sale) in [
        ("1", "true"),
        ("2", "true"),
        ("3", "false"),
        ("4", "true"),
        ("5", "true"),
    ] {
        let row = [
            ("cash_shop_product_id", id),
            ("name", "'p'"),
            ("price", "1"),
            ("currency", "1"),
            ("is_on_sale", on_sale),
        ];
        insert(pool, "cash_shop_product", &row).await;
    }
    // 1 gives a knife; 2 gives nothing; 3 is not on sale; 4 names an unknown item; 5 an unknown premium.
    for (product, item) in [("1", "110010041"), ("4", "5")] {
        let row = [
            ("cash_shop_product_id", product),
            ("item_id", item),
            ("item_count", "1"),
            ("row_status", "'guessed'"),
            ("row_basis", "'x'"),
        ];
        insert(pool, "cash_shop_product_item", &row).await;
    }
    let premium = [
        ("cash_shop_product_id", "5"),
        ("premium_type", "99"),
        ("duration_hours", "1"),
        ("row_status", "'guessed'"),
        ("row_basis", "'x'"),
    ];
    insert(pool, "cash_shop_product_premium", &premium).await;
    for item_id in ["110010041", "379000000"] {
        let row = [
            ("rewindable_upgrade_asset", "'a'"),
            ("item_id", item_id),
            ("booster_item_id", item_id),
            ("success_item_id", item_id),
            ("fail_item_id", item_id),
        ];
        insert(pool, "rewindable_upgrade", &row).await;
    }
    let scroll = [
        ("rewindable_upgrade_asset", "'a'"),
        ("item_id", "110010041"),
        ("scroll_item_id", "379000000"),
    ];
    insert(pool, "rewindable_upgrade_material", &scroll).await;
    for asset in ["'full'", "'none'"] {
        let row = [("item_cross_exchange_asset", asset), ("price_type", "1")];
        insert(pool, "item_cross_exchange", &row).await;
    }
    let member = [
        ("item_cross_exchange_asset", "'full'"),
        ("item_id", "110010041"),
    ];
    insert(pool, "item_cross_exchange_item", &member).await;
    insert(pool, "upgrade_enchant_scroll", &[("scroll_item_id", "77")]).await;

    let gaps = load_content(pool).await.unwrap().gaps();
    let found: Vec<(&str, Vec<&str>)> = gaps
        .iter()
        .map(|gap| (gap.table, gap.rows.iter().map(String::as_str).collect()))
        .collect();
    assert_eq!(
        found,
        [
            ("cash_shop_product", vec!["2", "4", "5"]),
            ("rewindable_upgrade", vec!["379000000"]),
            ("item_cross_exchange", vec!["none"]),
            ("upgrade_enchant_scroll", vec!["77"]),
            // The list the migration seeds: its items are not imported here.
            ("sign_in_event", vec!["1"]),
        ]
    );
}

/// `effect1` is loaded for the three kinds of the "Pets & Mounts" window, the emotes (`Kind` 223)
/// included: play test 2026-12-23, an emote's registration was refused as "no mount or pet" because its
/// summon skill was never loaded. Another kind keeps 0.
#[tokio::test]
async fn effect1_is_loaded_for_the_emotes_too() {
    let db = empty().await;
    let pool = db.pool();
    // `Ill kill you` (emote, 800550090 → 30040906) and an item of kind 97 with the same column.
    let rows = [
        (800_550_090, "223", "30040906", 30_040_906),
        (800_550_999, "97", "30040906", 0),
    ];
    for (id, kind, effect, _) in rows {
        item(pool, id, &[("kind", kind), ("effect1", effect)]).await;
    }
    let c = load_content(pool).await.unwrap();
    for (id, kind, _, loaded) in rows {
        let def = c.items.get(ItemId(id)).unwrap();
        assert_eq!(def.effect_magic, loaded, "item {id} of kind {kind}");
    }
}
