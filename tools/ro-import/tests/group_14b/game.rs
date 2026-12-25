//! The game tables of the group (`item_instance.md`, `inventory_slot.md`): structure, comments and the
//! constraints that keep an item in exactly one place. They are dynamic: no rows after the migration.

use std::borrow::Cow;

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Kind, ValueSource};
use ro_import::run_import;
use sqlx::AssertSqlSafe;

use super::common::{add_owners, count, texts, violated};
use super::{GROUP, group_options, mapping};

/// Table comments (N-24).
const TABLE_COMMENTS: [(&str, &str); 8] = [
    ("content.item", "Rise: ITEMEXT_0 .. ITEMEXT_41"),
    ("content.item_base", "Rise: ITEMBASE"),
    ("content.item_set", "Rise: SET_ITEM"),
    ("content.item_set_extra", "Rise: SET_ITEMEXTRA"),
    ("content.item_change", "Rise: CHANGE_ITEM"),
    ("content.item_rune_gear_score", "Rise: ITEM_RUNEGEARSCORE"),
    ("game.item_instance", "Rise: SDK InventorySlotInfo"),
    (
        "game.inventory_slot",
        "Rise: SDK MMO_Native_Player InventoryArray, EquipmentArray, BagsArray, BankaArray",
    ),
];

/// Columns without a Rise original whose idea comes from HDKO (N-24: `HDKO: <name>`).
const HDKO_COLUMNS: [(&str, &str, &str); 1] = [(
    "game.inventory_slot",
    "account_id",
    "HDKO: warehouses.account_id",
)];

/// The comment N-24 asks for: the original name, then unit and enum.
fn expected_comment(table: &str, column: &ro_import::mapping::Column) -> String {
    let mut parts = vec![match &column.value {
        ValueSource::Key { name, .. } => format!("Rise: {name}"),
        ValueSource::NotImported {
            original: Some(original),
        } => format!("Rise: {original}"),
        ValueSource::NotImported { original: None } => HDKO_COLUMNS
            .iter()
            .find(|(t, c, _)| *t == table && *c == column.target)
            .map_or_else(
                || "server: new".to_owned(),
                |(_, _, text)| (*text).to_owned(),
            ),
        other => panic!("{table}.{}: {other:?}", column.target),
    }];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

#[tokio::test]
async fn every_table_and_column_carries_its_rise_name() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        let comment = TABLE_COMMENTS
            .iter()
            .find(|(t, _)| *t == table)
            .map(|(_, c)| *c)
            .unwrap();
        assert_eq!(
            texts(
                db.pool(),
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [comment]
        );
        for column in &mapping.columns {
            let stored = texts(
                db.pool(),
                &format!(
                    "SELECT coalesce(col_description('{table}'::regclass, attnum), '') FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attname = '{}'",
                    column.target
                ),
            )
            .await;
            assert_eq!(
                stored,
                [expected_comment(&table, column)],
                "{table}.{}",
                column.target
            );
            columns += 1;
        }
    }
    // Vacuum guard: 70 + 10 + 98 + 98 + 51 + 8 + 36 + 6 columns.
    assert_eq!(columns, 377);
}

#[tokio::test]
async fn game_tables_have_the_designed_columns_and_no_rows() {
    let db = TestDb::tx().await;
    for name in ["item_instance", "inventory_slot"] {
        let mapping = mapping(name);
        assert_eq!(mapping.kind, Kind::Dynamic);
        let table = mapping.target.to_string();
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                format!(
                    "{} {} {}",
                    c.target,
                    c.ty.sql_name(),
                    if c.nullable { "null" } else { "not null" }
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        assert_eq!(count(db.pool(), &table).await, 0, "{table}");
    }
}

#[tokio::test]
async fn game_constraints_and_indexes_are_as_designed() {
    let db = TestDb::tx().await;
    let constraints = |table: &str| {
        format!(
            "SELECT conname || ' ' || contype::text || ' ' || CASE WHEN contype = 'f' THEN confrelid::regclass::text || ' ' || confdeltype::text ELSE '-' END || ' ' || CASE WHEN condeferrable THEN CASE WHEN condeferred THEN 'deferred' ELSE 'immediate' END ELSE 'not-deferrable' END FROM pg_constraint WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
        )
    };
    assert_eq!(
        texts(db.pool(), &constraints("game.item_instance")).await,
        [
            "item_instance_amount_check c - not-deferrable",
            "item_instance_duration_check c - not-deferrable",
            "item_instance_item_id_fkey f content.item r not-deferrable",
            "item_instance_item_serial_check c - not-deferrable",
            "item_instance_item_serial_fkey f game.inventory_slot a deferred",
            "item_instance_pkey p - not-deferrable",
        ]
    );
    assert_eq!(
        texts(db.pool(), &constraints("game.inventory_slot")).await,
        [
            "inventory_slot_account_id_container_slot_number_key u - immediate",
            // the two owner keys come with the cross-group migration (game 0010, ruling P64)
            "inventory_slot_account_id_fkey f game.account r not-deferrable",
            "inventory_slot_character_id_container_slot_number_key u - immediate",
            "inventory_slot_character_id_fkey f game.\"character\" r not-deferrable",
            // the Clan Bank (game 0510)
            "inventory_slot_clan_id_container_slot_number_key u - immediate",
            "inventory_slot_clan_id_fkey f game.clan r not-deferrable",
            "inventory_slot_item_serial_fkey f game.item_instance r not-deferrable",
            "inventory_slot_owner_check c - not-deferrable",
            "inventory_slot_pkey p - not-deferrable",
            "inventory_slot_slot_number_check c - not-deferrable",
        ]
    );
    let indexes = |table: &str| {
        format!(
            "SELECT indexname || ': ' || indexdef FROM pg_indexes WHERE schemaname || '.' || tablename = '{table}' ORDER BY indexname"
        )
    };
    assert_eq!(
        texts(db.pool(), &indexes("game.item_instance")).await,
        [
            "item_instance_expires_at_idx: CREATE INDEX item_instance_expires_at_idx ON game.item_instance USING btree (expires_at) WHERE (expires_at IS NOT NULL)",
            "item_instance_item_id_idx: CREATE INDEX item_instance_item_id_idx ON game.item_instance USING btree (item_id)",
            "item_instance_pkey: CREATE UNIQUE INDEX item_instance_pkey ON game.item_instance USING btree (item_serial)",
        ]
    );
    assert_eq!(
        texts(db.pool(), &indexes("game.inventory_slot")).await,
        [
            "inventory_slot_account_id_container_slot_number_key: CREATE UNIQUE INDEX inventory_slot_account_id_container_slot_number_key ON game.inventory_slot USING btree (account_id, container, slot_number)",
            "inventory_slot_character_id_container_slot_number_key: CREATE UNIQUE INDEX inventory_slot_character_id_container_slot_number_key ON game.inventory_slot USING btree (character_id, container, slot_number)",
            "inventory_slot_clan_id_container_slot_number_key: CREATE UNIQUE INDEX inventory_slot_clan_id_container_slot_number_key ON game.inventory_slot USING btree (clan_id, container, slot_number)",
            "inventory_slot_pkey: CREATE UNIQUE INDEX inventory_slot_pkey ON game.inventory_slot USING btree (item_serial)",
        ]
    );
}

// --- behaviour of the constraints (item_instance.md section 4) ----------------------------------------------

/// Item numbers of the snapshot: two that exist and one that does not.
const KNIFE: i64 = 110010041;
const POTION: i64 = 389020000;
const NO_ITEM: i64 = 1;

const CHECK: &str = "23514";
const FOREIGN_KEY: &str = "23503";
const UNIQUE: &str = "23505";
/// `ON DELETE RESTRICT`
const RESTRICT: &str = "23001";

/// Runs the statements in one transaction and commits; the SQLSTATE of the first failure.
async fn transaction(pool: &PgPool, statements: &[String]) -> Result<(), String> {
    fn code(error: &sqlx::Error) -> String {
        match error {
            sqlx::Error::Database(e) => e.code().map_or_else(String::new, Cow::into_owned),
            other => panic!("{other}"),
        }
    }
    let mut tx = pool.begin().await.unwrap();
    for statement in statements {
        if let Err(e) = sqlx::raw_sql(AssertSqlSafe(statement.clone()))
            .execute(&mut *tx)
            .await
        {
            return Err(code(&e));
        }
    }
    tx.commit().await.map_err(|e| code(&e))
}

fn item(serial: i64, item_id: i64, amount: i64) -> String {
    format!(
        "INSERT INTO game.item_instance (item_serial, item_id, amount) VALUES ({serial}, {item_id}, {amount})"
    )
}

/// A slot row; `owner` is `character_id` or `account_id`.
fn slot(serial: i64, container: i64, owner: &str, id: i64, slot_number: i64) -> String {
    format!(
        "INSERT INTO game.inventory_slot (item_serial, container, {owner}, slot_number) VALUES ({serial}, {container}, {id}, {slot_number})"
    )
}

/// The owner of every place below: account 7 and its character 7 (with the 14a content they refer to).
async fn add_owner(pool: &PgPool) {
    add_owners(pool, &[(7, &[(7, "Owner_7")])]).await;
}

/// An item and its place, which must succeed.
async fn place(pool: &PgPool, serial: i64, container: i64, owner: &str, slot_number: i64) {
    let statements = [
        item(serial, KNIFE, 1),
        slot(serial, container, owner, 7, slot_number),
    ];
    assert_eq!(
        transaction(pool, &statements).await,
        Ok(()),
        "{statements:?}"
    );
}

#[tokio::test]
async fn new_items_take_the_designed_defaults() {
    let db = TestDb::pooled().await;
    let (_dir, options) = group_options(Some("content.item"));
    run_import(db.pool(), &options).await.unwrap();
    add_owner(db.pool()).await;
    place(db.pool(), 1, 2, "character_id", 0).await;
    assert_eq!(
        texts(
            db.pool(),
            "SELECT concat_ws(' ', duration, remaining_rental_time, item_flag, is_test_shop_item, \
             is_rune1_slot_empty, is_rune1_slot_open, rune1_type, rune1_value, rune1_limited_slot, rune1_flag, coalesce(rune1_expires_at::text, 'null'), \
             is_rune2_slot_empty, is_rune2_slot_open, rune2_type, rune2_value, rune2_limited_slot, rune2_flag, coalesce(rune2_expires_at::text, 'null'), \
             is_rune3_slot_empty, is_rune3_slot_open, rune3_type, rune3_value, rune3_limited_slot, rune3_flag, coalesce(rune3_expires_at::text, 'null'), \
             is_rune4_slot_empty, is_rune4_slot_open, rune4_type, rune4_value, rune4_limited_slot, rune4_flag, coalesce(rune4_expires_at::text, 'null'), \
             coalesce(expires_at::text, 'null')) FROM game.item_instance"
        )
        .await,
        ["0 0 0 f f f 0 0 0 0 null f f 0 0 0 0 null f f 0 0 0 0 null f f 0 0 0 0 null null"]
    );
}

#[tokio::test]
async fn constraints_keep_every_item_in_exactly_one_valid_place() {
    let db = TestDb::pooled().await;
    let (_dir, options) = group_options(Some("content.item"));
    run_import(db.pool(), &options).await.unwrap();
    let pool = db.pool();
    add_owner(pool).await;

    // Positive cases: one place per container, at the edges of the slot ranges.
    place(pool, 10, 2, "character_id", 31).await;
    place(pool, 11, 3, "character_id", 39).await;
    place(pool, 12, 4, "character_id", 99).await;
    place(pool, 13, 5, "account_id", 159).await;
    place(pool, 14, 2, "character_id", 0).await;
    let stack = [item(15, POTION, 20), slot(15, 2, "character_id", 7, 1)];
    assert_eq!(transaction(pool, &stack).await, Ok(()));

    let cases: [(&str, Vec<String>, &str); 15] = [
        ("serial 0", vec![item(0, KNIFE, 1), slot(0, 2, "character_id", 7, 2)], CHECK),
        ("negative serial", vec![item(-5, KNIFE, 1), slot(-5, 2, "character_id", 7, 2)], CHECK),
        ("amount 0", vec![item(20, KNIFE, 0), slot(20, 2, "character_id", 7, 2)], CHECK),
        (
            "negative duration",
            vec![
                "INSERT INTO game.item_instance (item_serial, item_id, amount, duration) VALUES (21, 110010041, 1, -1)".to_owned(),
                slot(21, 2, "character_id", 7, 2),
            ],
            CHECK,
        ),
        ("unknown item", vec![item(22, NO_ITEM, 1), slot(22, 2, "character_id", 7, 2)], FOREIGN_KEY),
        ("no place at commit", vec![item(23, KNIFE, 1)], FOREIGN_KEY),
        ("place without an item", vec![slot(24, 2, "character_id", 7, 2)], FOREIGN_KEY),
        ("a second place", vec![slot(10, 2, "character_id", 7, 3)], UNIQUE),
        ("an occupied slot", vec![item(25, KNIFE, 1), slot(25, 2, "character_id", 7, 31)], UNIQUE),
        ("an occupied bank slot", vec![item(26, KNIFE, 1), slot(26, 5, "account_id", 7, 159)], UNIQUE),
        ("bank owned by a character", vec![item(27, KNIFE, 1), slot(27, 5, "character_id", 7, 0)], CHECK),
        ("inventory owned by an account", vec![item(28, KNIFE, 1), slot(28, 2, "account_id", 7, 2)], CHECK),
        ("slot above the inventory", vec![item(29, KNIFE, 1), slot(29, 2, "character_id", 7, 32)], CHECK),
        ("negative slot", vec![item(30, KNIFE, 1), slot(30, 4, "character_id", 7, -1)], CHECK),
        ("unknown container", vec![item(31, KNIFE, 1), slot(31, 1, "character_id", 7, 0)], CHECK),
    ];
    for (case, statements, code) in &cases {
        assert_eq!(
            transaction(pool, statements).await,
            Err((*code).to_owned()),
            "{case}"
        );
    }
    // The upper bounds of the other containers.
    for (container, owner, slot_number) in [
        (3, "character_id", 40),
        (4, "character_id", 100),
        (5, "account_id", 160),
    ] {
        let statements = [
            item(32, KNIFE, 1),
            slot(32, container, owner, 7, slot_number),
        ];
        assert_eq!(
            transaction(pool, &statements).await,
            Err(CHECK.to_owned()),
            "container {container} slot {slot_number}"
        );
    }

    // Only real owners hold places (inventory_slot_character_id_fkey, inventory_slot_account_id_fkey):
    // character 8 and account 8 do not exist, and a character with items cannot be deleted. (Deleting
    // account 7 would first meet the key of its character, so it shows nothing about the slot key.)
    let owners = [
        (
            format!(
                "{}; {}",
                item(33, KNIFE, 1),
                slot(33, 2, "character_id", 8, 2)
            ),
            "inventory_slot_character_id_fkey",
        ),
        (
            format!(
                "{}; {}",
                item(34, KNIFE, 1),
                slot(34, 5, "account_id", 8, 0)
            ),
            "inventory_slot_account_id_fkey",
        ),
        (
            "DELETE FROM game.character WHERE character_id = 7".to_owned(),
            "inventory_slot_character_id_fkey",
        ),
    ];
    for (statement, constraint) in &owners {
        assert_eq!(
            violated(pool, statement).await.as_deref(),
            Some(*constraint),
            "{statement}"
        );
    }

    // Two items change places in one statement (deferrable unique key).
    let swap = ["UPDATE game.inventory_slot SET slot_number = CASE item_serial WHEN 14 THEN 1 ELSE 0 END WHERE item_serial IN (14, 15)".to_owned()];
    assert_eq!(transaction(pool, &swap).await, Ok(()));
    assert_eq!(
        texts(pool, "SELECT item_serial || ':' || slot_number FROM game.inventory_slot WHERE item_serial IN (14, 15) ORDER BY item_serial").await,
        ["14:1", "15:0"]
    );
    // Moving an item to the bank changes its owner.
    let to_bank = ["UPDATE game.inventory_slot SET container = 5, character_id = NULL, account_id = 7, slot_number = 0 WHERE item_serial = 14".to_owned()];
    assert_eq!(transaction(pool, &to_bank).await, Ok(()));

    // A content row in use cannot be deleted by a re-import.
    let delete_content = [format!("DELETE FROM content.item WHERE item_id = {KNIFE}")];
    assert_eq!(
        transaction(pool, &delete_content).await,
        Err(RESTRICT.to_owned())
    );
    // Deleting an instance before its place is refused; place, then instance, in one transaction works.
    let instance_first = ["DELETE FROM game.item_instance WHERE item_serial = 10".to_owned()];
    assert_eq!(
        transaction(pool, &instance_first).await,
        Err(RESTRICT.to_owned())
    );
    let delete = [
        "DELETE FROM game.inventory_slot WHERE item_serial = 10".to_owned(),
        "DELETE FROM game.item_instance WHERE item_serial = 10".to_owned(),
    ];
    assert_eq!(transaction(pool, &delete).await, Ok(()));
    // Removing only the place leaves an item without a place at commit.
    let place_only = ["DELETE FROM game.inventory_slot WHERE item_serial = 11".to_owned()];
    assert_eq!(
        transaction(pool, &place_only).await,
        Err(FOREIGN_KEY.to_owned())
    );

    assert_eq!(count(pool, "game.item_instance").await, 5);
    assert_eq!(count(pool, "game.inventory_slot").await, 5);
}
