//! The values GMs edited (`content.imported_value_override`, Phase 8 Task 22c) in a load.

use super::*;
use ro_content::overrides::window::rows::{drop_slots, window_row};
use ro_content::overrides::window::{DropSlot, WindowRow};
use ro_content::overrides::{AsideReason, CellValue, ColumnKind, EditTable, RowKey, Store};
use ro_content::{Content, load_content_in};

const KNIFE: i32 = 110_010_041;
const SKILL: i32 = 900_001;
const MONSTER: i32 = 40021;

/// Stores `value` for one column, as a GM's edit does.
async fn edit(pool: &PgPool, table: EditTable, key: RowKey, column: &str, value: &str) {
    exec(
        pool,
        &format!(
            "INSERT INTO content.imported_value_override \
             (table_name, row_key, column_name, value, is_enabled, changed_by_account_id, updated_at) \
             VALUES ('{}', '{}', '{column}', '{value}', true, 1, now());",
            table.name(),
            table.key_to_json(key).unwrap()
        ),
    )
    .await;
}

/// The columns an edit was set aside for, with the reason.
fn set_aside(content: &Content) -> Vec<(String, AsideReason)> {
    let aside = content.edits.set_aside.iter();
    aside
        .map(|a| (a.column.clone(), a.reason.clone()))
        .collect()
}

/// Every column an edit may name is laid over by the loader: none is accepted and then forgotten.
#[tokio::test]
async fn every_editable_column_reaches_the_content() {
    let db = empty().await;
    let pool = db.pool();
    let skill = SKILL.to_string();
    let knife = KNIFE.to_string();
    let mut expected = 0;
    for table in EditTable::ALL {
        if table.store() != Store::Override {
            continue;
        }
        let key = match table {
            EditTable::Item => {
                insert(pool, "item", &[("item_id", knife.as_str())]).await;
                RowKey::one(KNIFE)
            }
            EditTable::NpcShopItem => {
                let row = [("selling_group_id", "201"), ("item_id", knife.as_str())];
                insert(pool, "npc_shop_item", &row).await;
                RowKey::two(201, KNIFE)
            }
            EditTable::NpcStat => {
                let row: Vec<_> = table
                    .columns()
                    .iter()
                    .map(|c| (c.name, "2", "guessed"))
                    .collect();
                npc_stat(pool, MONSTER, &row).await;
                RowKey::one(MONSTER)
            }
            EditTable::Magic => {
                magic(pool, SKILL, &[]).await;
                RowKey::one(SKILL)
            }
            other => {
                insert(
                    pool,
                    other.name(),
                    &[(other.key_columns()[0], skill.as_str())],
                )
                .await;
                RowKey::one(SKILL)
            }
        };
        for column in table.columns() {
            // 1 is allowed everywhere; a real gets one too.
            assert!(!matches!(column.kind, ColumnKind::Codes(_)), "{column:?}");
            edit(pool, table, key, column.name, "1").await;
            expected += 1;
        }
    }
    let c = load_content(pool).await.unwrap();
    assert_eq!(set_aside(&c), []);
    assert_eq!(c.edits.applied.len(), expected);
    assert!(expected > 100, "vacuum guard: {expected}");
    // One of each query that reads them.
    let item = c.items.get(ItemId(KNIFE)).unwrap();
    assert_eq!((item.damage, item.item.weight), (1, 1));
    assert_eq!(item.elemental.fire_damage, 1);
    assert_eq!(item.gear.set_number, 1);
    assert_eq!(c.magic.get(MagicId(SKILL)).unwrap().base.mana_cost, 1);
    assert_eq!(c.set_bonuses.set(SKILL).unwrap().strength_bonus, 1);
    assert_eq!(c.set_bonuses.extra(SKILL).unwrap().boss_attack_bonus, 1);
    // Twelve pages of a skill and its trigger (the transformation's since P9-464): the rows the clients are
    // told of.
    assert_eq!(c.client_rows.len(), 12);
    let monster = c.npc_stats.get(NpcId(MONSTER)).unwrap();
    assert_eq!(monster.maximum_health.unwrap().value, 1);
}

/// The next import writes other values: the edited one stays, the others follow the import.
#[tokio::test]
async fn an_edit_lies_over_whatever_the_import_writes() {
    let db = empty().await;
    let pool = db.pool();
    let knife = KNIFE.to_string();
    insert(
        pool,
        "item",
        &[
            ("item_id", knife.as_str()),
            ("damage", "8"),
            ("delay", "100"),
        ],
    )
    .await;
    edit(pool, EditTable::Item, RowKey::one(KNIFE), "damage", "12").await;
    let values = |c: &Content| {
        let item = c.items.get(ItemId(KNIFE)).unwrap();
        (item.damage, item.attack_delay)
    };
    let c = load_content(pool).await.unwrap();
    assert_eq!(values(&c), (12, 100));

    // As an import does it: the row is written anew.
    exec(pool, "DELETE FROM content.item;").await;
    insert(
        pool,
        "item",
        &[
            ("item_id", knife.as_str()),
            ("damage", "9"),
            ("delay", "110"),
        ],
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(values(&c), (12, 110));
    assert_eq!(c.edits.applied[0].imported, CellValue::Integer(9));

    exec(
        pool,
        "UPDATE content.imported_value_override SET is_enabled = false;",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(values(&c), (9, 110), "taken back");

    // The new build no longer has the item.
    exec(
        pool,
        "UPDATE content.imported_value_override SET is_enabled = true; DELETE FROM content.item;",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(set_aside(&c), [("damage".to_owned(), AsideReason::RowGone)]);
}

/// Without the full-price flag the list would buy the knife back above its price
/// (`a_list_that_buys_back_above_its_price_stops_the_boot`). As an edit that costs only the edit.
#[tokio::test]
async fn an_edit_that_breaks_a_rule_stops_only_itself() {
    let db = empty().await;
    let pool = db.pool();
    let knife = KNIFE.to_string();
    let sold = [
        ("item_id", knife.as_str()),
        ("buy_price", "1000000"),
        ("sell_price", "1"),
    ];
    insert(pool, "item", &sold).await;
    let offer = [("selling_group_id", "201"), ("item_id", knife.as_str())];
    insert(pool, "npc_shop_item", &offer).await;
    insert(pool, "premium_type", &[("item_sell_percent", "500")]).await;
    for (column, value) in [("damage", "12"), ("sell_price", "0"), ("weight", "7")] {
        edit(pool, EditTable::Item, RowKey::one(KNIFE), column, value).await;
    }
    let c = load_content(pool).await.unwrap();
    let item = c.items.get(ItemId(KNIFE)).unwrap();
    assert_eq!(
        (item.damage, item.item.weight),
        (12, 7),
        "the others are in force"
    );
    assert!(item.sells_at_full_price, "the imported value applies");
    let [aside] = c.edits.set_aside.as_slice() else {
        panic!("{:?}", c.edits.set_aside);
    };
    let line = aside.to_string();
    for part in ["content.item.sell_price", "110010041", "breaks a rule"] {
        assert!(line.contains(part), "{line}");
    }

    // The GM's own transaction hears of it before anything is committed.
    let mut tx = pool.begin().await.unwrap();
    sqlx::query("SET TRANSACTION ISOLATION LEVEL REPEATABLE READ")
        .execute(&mut *tx)
        .await
        .unwrap();
    let inside = load_content_in(&mut tx).await.unwrap();
    assert_eq!(inside.edits.set_aside.len(), 1);
    tx.rollback().await.unwrap();

    // The same fault in the import is no edit's: it stops the start as before.
    exec(pool, "UPDATE content.item SET sell_price = 0;").await;
    let err = load_content(pool).await.unwrap_err();
    assert!(matches!(err, ContentError::ShopSellBack { .. }), "{err}");
}

/// The clients are told of an edited skill with the value in force, and of the old value once the edit is taken
/// back; of an item they are told nothing.
#[tokio::test]
async fn an_edited_skill_goes_to_the_clients_and_so_does_its_undo() {
    let db = empty().await;
    let pool = db.pool();
    let knife = KNIFE.to_string();
    insert(pool, "item", &[("item_id", knife.as_str())]).await;
    magic(pool, SKILL, &[]).await;
    assert!(load_content(pool).await.unwrap().client_rows.is_empty());
    edit(pool, EditTable::Item, RowKey::one(KNIFE), "damage", "12").await;
    edit(
        pool,
        EditTable::Magic,
        RowKey::one(SKILL),
        "mana_cost",
        "33",
    )
    .await;
    let mana = |content: &Content| {
        let [told] = content.client_rows.as_slice() else {
            panic!("{:?}", content.client_rows);
        };
        let WindowRow::Magic(skill) = told.as_ref() else {
            panic!("{told:?}");
        };
        assert_eq!(skill.i_num, SKILL);
        skill.msp
    };
    let imported = {
        let magic = load_content(pool).await.unwrap();
        assert_eq!(mana(&magic), 33);
        let mut conn = pool.acquire().await.unwrap();
        let shown = window_row(&mut conn, EditTable::Magic, SKILL)
            .await
            .unwrap();
        assert_eq!(shown.unwrap().unwrap(), *magic.client_rows[0]);
        sqlx::query_scalar::<_, i32>("SELECT mana_cost FROM content.magic")
            .fetch_one(pool)
            .await
            .unwrap()
    };
    assert_ne!(imported, 33, "vacuum guard");
    exec(
        pool,
        "UPDATE content.imported_value_override SET is_enabled = false;",
    )
    .await;
    assert_eq!(mana(&load_content(pool).await.unwrap()), imported);
}

#[tokio::test]
async fn the_window_reads_a_drop_table() {
    let db = empty().await;
    let pool = db.pool();
    let knife = KNIFE.to_string();
    insert(pool, "item", &[("item_id", knife.as_str())]).await;
    exec(
        pool,
        &format!(
            "ALTER TABLE content.monster_drop_table DROP CONSTRAINT monster_drop_table_npc_id_fkey; \
             INSERT INTO content.monster_drop_table (npc_id, drop_table_id) VALUES (750, 750), (751, 751); \
             INSERT INTO content.monster_drop_group (drop_group_id) VALUES (3); \
             INSERT INTO content.monster_drop_slot \
                 (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type) \
             VALUES (750, 2, NULL, 3, NULL, 0), (750, 1, {KNIFE}, NULL, 300, 5)"
        ),
    )
    .await;
    let mut conn = pool.acquire().await.unwrap();
    let slots = drop_slots(&mut conn, 750).await.unwrap().unwrap();
    let slot = |number, gives, rate, runes| DropSlot {
        number,
        gives,
        rate,
        runes,
    };
    assert_eq!(slots, [slot(1, KNIFE, Some(300), 5), slot(2, 3, None, 0)]);
    // A table without a slot is there; an unknown one is not.
    assert_eq!(drop_slots(&mut conn, 751).await.unwrap(), Some(Vec::new()));
    assert_eq!(drop_slots(&mut conn, 752).await.unwrap(), None);
}
