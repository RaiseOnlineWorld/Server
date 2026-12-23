//! The table checks of migration content 0022: one refused statement per bound, each the last
//! statement of its own rollback database (`TestDb::tx`), asserted by SQLSTATE and constraint name;
//! accepted rows at each bound; the defaults and comments of the new columns.

use super::*;

/// Inserts `content.item` row `item_id` with every other NOT NULL column at its zero value.
fn item_sql(item_id: i32) -> String {
    format!(
        "DO $$ DECLARE c text; v text; BEGIN \
         SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                string_agg(CASE WHEN column_name = 'item_id' THEN '{item_id}' \
                WHEN data_type = 'text' THEN '''''' WHEN data_type = 'boolean' THEN 'false' \
                ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
         FROM information_schema.columns WHERE table_schema = 'content' \
         AND table_name = 'item' AND is_nullable = 'NO'; \
         EXECUTE format('INSERT INTO content.item (%s) VALUES (%s)', c, v); END $$"
    )
}

/// The rows every check case stands on: two items (one at the item bound), the groups 1 and
/// 1,000,000.
fn seed_sql() -> Vec<String> {
    vec![
        item_sql(KNIFE),
        item_sql(1_000_001),
        "INSERT INTO content.monster_drop_group (drop_group_id) VALUES (1), (1000000)".to_owned(),
    ]
}

/// Runs the seed and `statements` in a fresh rollback database; every statement must succeed.
async fn accepted(statements: &[String]) {
    let db = TestDb::tx().await;
    for sql in seed_sql().iter().chain(statements) {
        exec(db.pool(), sql).await;
    }
}

/// Runs the seed and then `sql` as the last statement of a fresh rollback database; `sql` must be
/// refused by `constraint` with a CHECK violation.
async fn refused(sql: &str, constraint: &str) {
    let db = TestDb::tx().await;
    for seed in seed_sql() {
        exec(db.pool(), &seed).await;
    }
    match sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(db.pool())
        .await
    {
        Ok(_) => panic!("{sql}: accepted"),
        Err(sqlx::Error::Database(e)) => assert_eq!(
            (e.code().as_deref(), e.constraint()),
            (Some(CHECK_VIOLATION), Some(constraint)),
            "{sql}: {e}"
        ),
        Err(other) => panic!("{sql}: {other}"),
    }
}

fn slot_sql(slot_number: i32, item: &str, group: &str, rate: &str, rune: i32) -> String {
    format!(
        "INSERT INTO content.monster_drop_slot \
         (drop_table_id, slot_number, item_id, drop_group_id, drop_rate, rune_type) \
         VALUES ({MONSTER}, {slot_number}, {item}, {group}, {rate}, {rune})"
    )
}

#[tokio::test]
async fn slot_bounds_are_checked_by_the_table() {
    let knife = KNIFE.to_string();
    accepted(&[
        slot_sql(12, &knife, "NULL", "1", 53),
        slot_sql(1, "1000001", "NULL", "10000", 0),
        slot_sql(2, "NULL", "1000000", "NULL", 41),
        slot_sql(3, "NULL", "1", "5000", 12),
        // 0 = never, since content 0160 (K238)
        slot_sql(4, "NULL", "1", "0", 0),
    ])
    .await;
    let cases = [
        (
            slot_sql(13, &knife, "NULL", "1", 0),
            "monster_drop_slot_slot_number_check",
        ),
        (
            slot_sql(0, &knife, "NULL", "1", 0),
            "monster_drop_slot_slot_number_check",
        ),
        (
            slot_sql(1, "1000000", "NULL", "1", 0),
            "monster_drop_slot_item_id_check",
        ),
        (
            slot_sql(1, "NULL", "1000001", "1", 0),
            "monster_drop_slot_drop_group_id_check",
        ),
        (
            slot_sql(1, "NULL", "0", "1", 0),
            "monster_drop_slot_drop_group_id_check",
        ),
        (
            slot_sql(1, &knife, "NULL", "-1", 0),
            "monster_drop_slot_drop_rate_check",
        ),
        (
            slot_sql(1, &knife, "NULL", "10001", 0),
            "monster_drop_slot_drop_rate_check",
        ),
        (
            slot_sql(1, &knife, "NULL", "1", 4),
            "monster_drop_slot_rune_type_check",
        ),
        (
            slot_sql(1, &knife, "NULL", "1", 54),
            "monster_drop_slot_rune_type_check",
        ),
    ];
    // vacuum guard: both ends of each new or replaced slot check of monster_drop_slot.md section 3
    // (the item check has one end)
    assert_eq!(cases.len(), 9);
    for (sql, constraint) in &cases {
        refused(sql, constraint).await;
    }
}

#[tokio::test]
async fn group_bounds_are_checked_by_the_table() {
    accepted(&[
        "INSERT INTO content.monster_drop_group (drop_group_id) VALUES (999999)".to_owned(),
    ])
    .await;
    for bad in [1_000_001, 0] {
        refused(
            &format!("INSERT INTO content.monster_drop_group (drop_group_id) VALUES ({bad})"),
            "monster_drop_group_drop_group_id_check",
        )
        .await;
    }
}

/// A member of group 1, number `number`, with the columns in `set` (others: amount 1, weight 1, the
/// defaults).
fn member_sql(number: i32, set: &[(&str, &str)]) -> String {
    let mut columns = vec![
        "drop_group_id",
        "member_number",
        "item_id",
        "duration",
        "expiration_time",
    ];
    let number = number.to_string();
    let knife = KNIFE.to_string();
    let mut values = vec!["1", number.as_str(), knife.as_str(), "0", "0"];
    for required in ["amount", "weight"] {
        if !set.iter().any(|(c, _)| *c == required) {
            columns.push(required);
            values.push("1");
        }
    }
    for (column, value) in set {
        columns.push(*column);
        values.push(*value);
    }
    format!(
        "INSERT INTO content.monster_drop_group_item ({}) VALUES ({})",
        columns.join(", "),
        values.join(", ")
    )
}

#[tokio::test]
async fn member_bounds_are_checked_by_the_table() {
    accepted(&[
        member_sql(1, &[("amount", "1"), ("weight", "1")]),
        member_sql(2, &[("amount", "9999"), ("weight", "10000")]),
        member_sql(3, &[("level_minimum", "50"), ("level_maximum", "0")]),
        member_sql(4, &[("level_minimum", "50"), ("level_maximum", "50")]),
        member_sql(5, &[("level_minimum", "255"), ("level_maximum", "255")]),
        member_sql(6, &[("rune_type", "0")]),
        member_sql(7, &[("rune_type", "53")]),
        member_sql(8, &[("minimum_party_size", "255"), ("zone_id", "7000")]),
        member_sql(
            9,
            &[
                ("minimum_gear_score", "2147483647"),
                ("minimum_action_points", "2147483647"),
                ("nation", "2"),
                ("item_flag", "18"),
                ("is_active", "false"),
            ],
        ),
    ])
    .await;
    let cases = [
        (
            member_sql(1, &[("amount", "0")]),
            "monster_drop_group_item_amount_check",
        ),
        (
            member_sql(1, &[("amount", "10000")]),
            "monster_drop_group_item_amount_check",
        ),
        (
            member_sql(1, &[("weight", "0")]),
            "monster_drop_group_item_weight_check",
        ),
        (
            member_sql(1, &[("weight", "10001")]),
            "monster_drop_group_item_weight_check",
        ),
        (
            member_sql(1, &[("zone_id", "-1")]),
            "monster_drop_group_item_zone_id_check",
        ),
        (
            member_sql(1, &[("level_minimum", "256")]),
            "monster_drop_group_item_level_minimum_check",
        ),
        (
            member_sql(1, &[("level_minimum", "-1")]),
            "monster_drop_group_item_level_minimum_check",
        ),
        (
            member_sql(1, &[("level_maximum", "256")]),
            "monster_drop_group_item_level_maximum_check",
        ),
        (
            member_sql(1, &[("level_maximum", "-1")]),
            "monster_drop_group_item_level_maximum_check",
        ),
        (
            member_sql(1, &[("level_minimum", "50"), ("level_maximum", "49")]),
            "monster_drop_group_item_level_maximum_check",
        ),
        (
            member_sql(1, &[("minimum_party_size", "256")]),
            "monster_drop_group_item_minimum_party_size_check",
        ),
        (
            member_sql(1, &[("minimum_party_size", "-1")]),
            "monster_drop_group_item_minimum_party_size_check",
        ),
        (
            member_sql(1, &[("minimum_gear_score", "-1")]),
            "monster_drop_group_item_minimum_gear_score_check",
        ),
        (
            member_sql(1, &[("minimum_action_points", "-1")]),
            "monster_drop_group_item_minimum_action_points_check",
        ),
        (
            member_sql(1, &[("rune_type", "4")]),
            "monster_drop_group_item_rune_type_check",
        ),
    ];
    // vacuum guard: one refused value per bound of monster_drop_group_item.md section 3
    assert_eq!(cases.len(), 15);
    for (sql, constraint) in &cases {
        refused(sql, constraint).await;
    }
}

#[tokio::test]
async fn new_member_columns_default_to_no_condition() {
    // monster_drop_group_item.md section 6: a member inserted without the new columns reads back with the
    // "no condition" defaults (the copy names its columns, so its rows get them too).
    let db = TestDb::tx().await;
    for sql in seed_sql() {
        exec(db.pool(), &sql).await;
    }
    exec(db.pool(), &member_sql(1, &[])).await;
    let row: String = sqlx::query_scalar(
        "SELECT zone_id || ' ' || nation || ' ' || level_minimum || ' ' || level_maximum || ' ' \
         || minimum_party_size || ' ' || minimum_gear_score || ' ' || minimum_action_points || ' ' \
         || item_flag || ' ' || rune_type || ' ' || is_active \
         FROM content.monster_drop_group_item WHERE drop_group_id = 1",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(row, "0 0 0 0 0 0 0 0 0 true");
}

#[tokio::test]
async fn amended_comments_name_the_client_generator() {
    // monster_drop_table.md 2 (the drop table is found by m_sSid; m_iItem is the box mode) and the
    // slot columns whose unit or meaning the body settles (monster_drop_slot.md 2).
    let db = TestDb::tx().await;
    let comments: Vec<String> = sqlx::query_scalar(
        "SELECT ARRAY[\
         coalesce(obj_description('content.monster_drop_table'::regclass, 'pg_class'), ''), \
         coalesce(col_description('content.monster_drop_table'::regclass, 2), ''), \
         coalesce(col_description('content.monster_drop_slot'::regclass, 5), ''), \
         coalesce(col_description('content.monster_drop_slot'::regclass, 6), '')]",
    )
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(
        comments,
        [
            "Rise: drop table of a monster; the client finds KMONSTERITEMTABLE by NpcTable.m_sSid (fpl 5.3); operator table (K61), never written by the import",
            "Rise: KMONSTERITEMTABLE.sIndex; equals npc_id (K143)",
            "Rise: sPercent; unit: basis points",
            "Rise: RuinType; rune layout code (fpl 5.4)",
        ]
    );
}
