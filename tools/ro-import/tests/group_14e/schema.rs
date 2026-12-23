//! The migrations of group 14e (`archive/content/0007_economy.sql`, `archive/game/0006_economy.sql`) against the mappings
//! and the table documents (section 3): columns, comments, keys, checks and indexes, the refusals of the
//! constraints that hold the economy rules, and the seeded server setting. Each test has its own
//! database.

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Column, ValueSource};

use super::common::{exec, texts};
use super::{GROUP, mapping};

const OPERATOR: &str = "operator table (K61), never written by the import";

/// Table comments (N-24).
fn table_comment(table: &str) -> String {
    let comment = match table {
        "npc_shop_item" => "Rise: SELLINGITEM",
        "premium_type" => "Rise: PREMIUM_ITEM",
        "premium_exp" => "Rise: PREMIUM_ITEM_EXP",
        "monster_drop_info" => "Rise: RATE_INFO_MONSTER",
        "monster_drop_pool_item" => "Rise: RATE_INFO_MONSTER_POOL",
        "exchange_reward_info" => "Rise: RATE_INFO_EXCHANGE",
        "exchange_pool_item" => "Rise: RATE_INFO_EXCHANGE_POOL",
        "gathering_tool" => "Rise: GATHERING_TOOLS",
        "gathering_class_bonus" => "Rise: GATHERING_BONUS",
        "class_reduce" => "Rise: CLASS_REDUCE",
        "bonus_clamp_limit" => "Rise: BONUS_CLAMPLIMIT",
        "bonus_max_limit" => "Rise: BONUS_MAXLIMIT",
        "rank_reward" => "Rise: RANK_REWARDS",
        "specific_title_bonus" => "Rise: SPESIFIC_TITLE_BONUS",
        "specific_title_bonus_effect" => "Rise: SPESIFIC_TITLE_BONUS.bonus (titleBonuses)",
        "zone_bonus" => "Rise: ZONE_BONUS; no rows (K27)",
        "gathering_tool_bonus" => "Rise: GATHERING_TOOLBONUS",
        "item_list" => "Rise: ItemList; no rows (K27)",
        "upgrade_rate" => return format!("Rise: RATE_INFO_UPGRADE; {OPERATOR}"),
        // monster_drop_table.md section 2 (K143): the comment of content 0022
        "monster_drop_table" => {
            return format!(
                "Rise: drop table of a monster; the client finds KMONSTERITEMTABLE by NpcTable.m_sSid (fpl 5.3); {OPERATOR}"
            );
        }
        "monster_drop_slot" => return format!("Rise: SDK KMONSTERITEMTABLE; {OPERATOR}"),
        "monster_drop_group" => {
            return format!("server: new; drop groups of the monster drop slots (K56); {OPERATOR}");
        }
        "monster_drop_group_item" => {
            return format!(
                "server: new; members of a monster drop group, with weights (K56); {OPERATOR}"
            );
        }
        "exchange_reward" => return format!("Rise: SDK EXCHANGE_ITEM_GROUP; {OPERATOR}"),
        "exchange_reward_group" => {
            return format!("server: new; groups of the chest lots (K56); {OPERATOR}");
        }
        "exchange_reward_group_item" => {
            return format!(
                "server: new; members of a chest group, with weights (K56); {OPERATOR}"
            );
        }
        "item_drop_limit" => return format!("Rise: SDK DopLimit; {OPERATOR}"),
        other => panic!("no comment for {other}"),
    };
    comment.to_owned()
}

/// The comment N-24 asks for: the Rise name (source key or `original`) or `server: new`, then unit and
/// enum.
fn expected_comment(column: &Column) -> String {
    let original = match &column.value {
        ValueSource::Key { name, .. } => Some(name.clone()),
        ValueSource::NotImported { original } => original.clone(),
        other => panic!("{}: {other:?}", column.target),
    };
    let mut parts =
        vec![original.map_or_else(|| "server: new".to_owned(), |o| format!("Rise: {o}"))];
    if let Some(unit) = column.unit {
        parts.push(format!("unit: {}", unit.comment_word()));
    }
    if let Some(name) = &column.enum_name {
        parts.push(format!("enum: {name}"));
    }
    parts.join("; ")
}

/// The member field the client's drop generator reads for a column added by content 0022.
const GENERATOR: &str = "(generator 0x1457921B0, fpl 5.3)";

/// The column comments section 2 of the drop table documents gives (K143, K144): the N-24 form
/// plus what the client's drop generator settles. Every other column has the comment its mapping
/// gives ([`expected_comment`]).
fn amended_comment(table: &str, column: &str) -> Option<String> {
    let member = |offset: &str, rest: &str| {
        Some(format!(
            "Rise: unnamed group member field {offset} {GENERATOR}; {rest}"
        ))
    };
    match (table, column) {
        ("monster_drop_table", "drop_table_id") => {
            Some("Rise: KMONSTERITEMTABLE.sIndex; equals npc_id (K143)".to_owned())
        }
        ("monster_drop_slot", "drop_rate") => Some("Rise: sPercent; unit: basis points".to_owned()),
        ("monster_drop_slot", "rune_type") => {
            Some("Rise: RuinType; rune layout code (fpl 5.4)".to_owned())
        }
        ("monster_drop_slot" | "exchange_reward", "verified_on") => Some(
            "server: new; the day of the recording the chance was measured in; NULL = not measured by a recording (K239)"
                .to_owned(),
        ),
        ("monster_drop_slot", "measured_kills") => Some(
            "server: new; kills of this monster in the recordings the chance was measured from; NULL = not measured from looted boxes (K266)"
                .to_owned(),
        ),
        ("monster_drop_slot", "measured_boxes") => Some(
            "server: new; looted boxes the chance was measured on, pooled over the monsters that share it; NULL = not measured from looted boxes (K266)"
                .to_owned(),
        ),
        ("monster_drop_slot", "measured_finds") => Some(
            "server: new; boxes among measured_boxes that held what the slot gives; NULL = not measured from looted boxes (K266)"
                .to_owned(),
        ),
        ("monster_drop_group_item", "verified_on") => Some(
            "server: new; the day of the recording the weight was measured in; NULL = not measured by a recording (K239, K266)"
                .to_owned(),
        ),
        ("monster_drop_group_item", "zone_id") => member("+0x18", "0 = no condition"),
        ("monster_drop_group_item", "nation") => member("+0x1C", "0 = no condition; enum: Nation"),
        ("monster_drop_group_item", "level_minimum") => member("+0x1D", "0 = no condition"),
        ("monster_drop_group_item", "level_maximum") => member("+0x1E", "0 = no condition"),
        ("monster_drop_group_item", "minimum_party_size") => Some(format!(
            "Rise: unnamed group member fields +0x1F, +0x20 {GENERATOR}; 0 = no condition"
        )),
        ("monster_drop_group_item", "minimum_gear_score") => member("+0x48", "0 = no condition"),
        ("monster_drop_group_item", "minimum_action_points") => member("+0x4C", "0 = no condition"),
        ("monster_drop_group_item", "item_flag") => member("+0x34", "0 = no flag; enum: ItemFlag"),
        ("monster_drop_group_item", "rune_type") => {
            member("+0x30", "rune layout code (fpl 5.4); 0 = no rune slot")
        }
        ("monster_drop_group_item", "is_active") => member("+0x44", "false = never drops"),
        _ => None,
    }
}

/// The columns with a default: the member conditions of content 0022, "no condition" (K144).
fn has_default(table: &str, column: &str) -> bool {
    table == "monster_drop_group_item"
        && [
            "zone_id",
            "nation",
            "level_minimum",
            "level_maximum",
            "minimum_party_size",
            "minimum_gear_score",
            "minimum_action_points",
            "item_flag",
            "rune_type",
            "is_active",
        ]
        .contains(&column)
}

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says_with_its_rise_name() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        assert_eq!(
            texts(
                db.pool(),
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [table_comment(name)]
        );
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') || ' | ' || CASE WHEN atthasdef THEN 'default' ELSE '-' END \
                 FROM pg_attribute WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                let comment =
                    amended_comment(name, &c.target).unwrap_or_else(|| expected_comment(c));
                let default = if has_default(name, &c.target) {
                    "default"
                } else {
                    "-"
                };
                format!(
                    "{} {} {null} | {comment} | {default}",
                    c.target,
                    c.ty.sql_name(),
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // vacuum guard: 124 imported columns, 4 + 6 + 2 in the empty designs (zone_bonus, gathering_tool_bonus,
    // item_list) and 11 + 2 + 7 + 2 + 17 + 19 + 2 + 7 + 5 = 72 in the operator tables (the member table
    // gained 10 condition columns in content 0022, K144; upgrade_rate its row status in 0045; the
    // slot and the chest reward their day of measurement in 0160; the slot its evidence and the member its day of
    // measurement in 0174, K266): 212
    assert_eq!(columns, 212);
}

async fn constraints(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT conname || ' ' || pg_get_constraintdef(oid) FROM pg_constraint \
             WHERE conrelid = '{table}'::regclass AND contype <> 'n' ORDER BY conname"
        ),
    )
    .await
}

async fn indexes(pool: &PgPool, table: &str) -> Vec<String> {
    texts(
        pool,
        &format!(
            "SELECT indexdef FROM pg_indexes i WHERE schemaname || '.' || tablename = '{table}' AND NOT EXISTS \
             (SELECT FROM pg_constraint c WHERE c.conrelid = '{table}'::regclass AND c.conname = i.indexname) \
             ORDER BY indexdef COLLATE \"C\""
        ),
    )
    .await
}

fn fk(table: &str, column: &str, target: &str) -> String {
    format!("{table}_{column}_fkey FOREIGN KEY ({column}) REFERENCES {target} ON DELETE RESTRICT")
}

const ITEM: &str = "content.item(item_id)";
const NPC: &str = "content.npc_template(npc_id)";

fn pk(table: &str, columns: &str) -> String {
    format!("{table}_pkey PRIMARY KEY ({columns})")
}

fn check(name: &str, definition: &str) -> String {
    format!("{name} CHECK ({definition})")
}

/// The rune layout codes of the client (`fpl` 5.4) as Postgres prints the `IN` list of content 0022.
const RUNE_CODES: &str =
    "ANY (ARRAY[0, 1, 2, 3, 5, 6, 7, 8, 10, 11, 12, 20, 21, 22, 30, 31, 32, 40, 41, 51, 52, 53])";

#[tokio::test]
async fn keys_checks_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let expected: Vec<(&str, Vec<String>)> = vec![
        ("npc_shop_item", vec![
            fk("npc_shop_item", "item_id", ITEM),
            pk("npc_shop_item", "selling_group_id, item_id"),
        ]),
        ("premium_type", vec![pk("premium_type", "premium_type")]),
        ("premium_exp", vec![
            pk("premium_exp", "premium_exp_id"),
            fk("premium_exp", "premium_type", "content.premium_type(premium_type)"),
        ]),
        // npc_id -> content.npc_template (14f): cross-group migration content 0011 (P64)
        ("monster_drop_info", vec![
            fk("monster_drop_info", "npc_id", NPC),
            pk("monster_drop_info", "monster_drop_info_id"),
        ]),
        ("monster_drop_pool_item", vec![
            fk("monster_drop_pool_item", "item_id", ITEM),
            pk("monster_drop_pool_item", "monster_drop_pool_item_id"),
        ]),
        ("exchange_reward_info", vec![
            fk("exchange_reward_info", "exchange_item_id", ITEM),
            pk("exchange_reward_info", "exchange_reward_info_id"),
        ]),
        ("exchange_pool_item", vec![
            fk("exchange_pool_item", "item_id", ITEM),
            pk("exchange_pool_item", "exchange_pool_item_id"),
        ]),
        ("gathering_tool", vec![
            fk("gathering_tool", "item_id", ITEM),
            pk("gathering_tool", "item_id"),
        ]),
        ("gathering_class_bonus", vec![
            "gathering_class_bonus_gathering_class_bonus_id_key UNIQUE (gathering_class_bonus_id)".to_owned(),
            pk("gathering_class_bonus", "gathering_type"),
        ]),
        ("class_reduce", vec![pk("class_reduce", "class_type")]),
        ("bonus_clamp_limit", vec![pk("bonus_clamp_limit", "bonus_type")]),
        ("bonus_max_limit", vec![pk("bonus_max_limit", "limit_type")]),
        ("rank_reward", vec![
            fk("rank_reward", "item_id", ITEM),
            pk("rank_reward", "rank_reward_id"),
        ]),
        ("specific_title_bonus", vec![
            pk("specific_title_bonus", "specific_title_bonus_id"),
            "specific_title_bonus_rank_type_rank_index_key UNIQUE (rank_type, rank_index)".to_owned(),
        ]),
        ("specific_title_bonus_effect", vec![
            pk("specific_title_bonus_effect", "specific_title_bonus_id, bonus_type"),
            fk(
                "specific_title_bonus_effect",
                "specific_title_bonus_id",
                "content.specific_title_bonus(specific_title_bonus_id)",
            ),
        ]),
        // zone_id -> content.zone_definition (14f): cross-group migration content 0011 (P64)
        ("zone_bonus", vec![
            fk("zone_bonus", "zone_id", "content.zone_definition(zone_id)"),
            check("zone_bonus_experience_percent_check", "(experience_percent >= 0)"),
            check("zone_bonus_loyalty_percent_check", "(loyalty_percent >= 0)"),
            check("zone_bonus_noah_percent_check", "(noah_percent >= 0)"),
            pk("zone_bonus", "zone_id"),
        ]),
        ("gathering_tool_bonus", vec![
            check(
                "gathering_tool_bonus_experience_bonus_percent_check",
                "(experience_bonus_percent >= 0)",
            ),
            check(
                "gathering_tool_bonus_item_grade_check",
                "((item_grade >= 0) AND (item_grade <= 10))",
            ),
            pk("gathering_tool_bonus", "item_id"),
            check(
                "gathering_tool_bonus_speed_bonus_percent_check",
                "(speed_bonus_percent >= 0)",
            ),
        ]),
        ("item_list", vec![fk("item_list", "item_id", ITEM), pk("item_list", "item_id")]),
        ("upgrade_rate", vec![
            check(
                "upgrade_rate_boosted_rate_basis_points_check",
                "((boosted_rate_basis_points >= 0) AND (boosted_rate_basis_points <= 10000))",
            ),
            check("upgrade_rate_item_grade_check", "((item_grade >= 0) AND (item_grade <= 10))"),
            check(
                "upgrade_rate_item_sub_grade_check",
                "(((item_sub_grade >= 0) AND (item_sub_grade <= 10)) AND ((item_sub_grade = 0) OR (item_class = ANY (ARRAY[5, 35, 38, 41]))))",
            ),
            check("upgrade_rate_item_type_check", "((item_type >= 1) AND (item_type <= 4))"),
            "upgrade_rate_lookup_key UNIQUE (item_type, item_class, item_grade, item_sub_grade, required_item_id, server_id)".to_owned(),
            pk("upgrade_rate", "upgrade_rate_id"),
            check(
                "upgrade_rate_rate_basis_points_check",
                "((rate_basis_points >= 0) AND (rate_basis_points <= 10000))",
            ),
            check(
                "upgrade_rate_row_status_check",
                "((row_status = ANY (ARRAY['verified'::text, 'observed'::text, 'guessed'::text])) AND (row_basis <> ''::text))",
            ),
            check("upgrade_rate_server_id_check", "(server_id ~ '^[0-9]+(,[0-9]+)*$'::text)"),
        ]),
        // npc_id -> content.npc_template (14f): cross-group migration content 0011 (P64)
        ("monster_drop_table", vec![
            fk("monster_drop_table", "npc_id", NPC),
            pk("monster_drop_table", "npc_id"),
        ]),
        // the bounds of the client's drop generator, content 0022 (K143, K144; the drop table
        // documents, section 3)
        ("monster_drop_group", vec![
            check(
                "monster_drop_group_drop_group_id_check",
                "((drop_group_id >= 1) AND (drop_group_id <= 1000000))",
            ),
            pk("monster_drop_group", "drop_group_id"),
        ]),
        ("monster_drop_slot", vec![
            check(
                "monster_drop_slot_drop_group_id_check",
                "((drop_group_id >= 1) AND (drop_group_id <= 1000000))",
            ),
            fk("monster_drop_slot", "drop_group_id", "content.monster_drop_group(drop_group_id)"),
            check(
                "monster_drop_slot_drop_rate_check",
                "((drop_rate >= 0) AND (drop_rate <= 10000))",
            ),
            check("monster_drop_slot_item_id_check", "(item_id > 1000000)"),
            fk("monster_drop_slot", "item_id", ITEM),
            pk("monster_drop_slot", "drop_table_id, slot_number"),
            check("monster_drop_slot_rune_type_check", &format!("(rune_type = {RUNE_CODES})")),
            check(
                "monster_drop_slot_slot_number_check",
                "((slot_number >= 1) AND (slot_number <= 12))",
            ),
            check(
                "monster_drop_slot_target_check",
                "(num_nonnulls(item_id, drop_group_id) = 1)",
            ),
        ]),
        ("monster_drop_group_item", vec![
            check(
                "monster_drop_group_item_amount_check",
                "((amount >= 1) AND (amount <= 9999))",
            ),
            fk(
                "monster_drop_group_item",
                "drop_group_id",
                "content.monster_drop_group(drop_group_id)",
            ),
            fk("monster_drop_group_item", "item_id", ITEM),
            check(
                "monster_drop_group_item_level_maximum_check",
                "(((level_maximum >= 0) AND (level_maximum <= 255)) AND ((level_maximum = 0) OR (level_maximum >= level_minimum)))",
            ),
            check(
                "monster_drop_group_item_level_minimum_check",
                "((level_minimum >= 0) AND (level_minimum <= 255))",
            ),
            check("monster_drop_group_item_member_number_check", "(member_number >= 1)"),
            check(
                "monster_drop_group_item_minimum_action_points_check",
                "(minimum_action_points >= 0)",
            ),
            check(
                "monster_drop_group_item_minimum_gear_score_check",
                "(minimum_gear_score >= 0)",
            ),
            check(
                "monster_drop_group_item_minimum_party_size_check",
                "((minimum_party_size >= 0) AND (minimum_party_size <= 255))",
            ),
            pk("monster_drop_group_item", "drop_group_id, member_number"),
            check(
                "monster_drop_group_item_rune_type_check",
                &format!("(rune_type = {RUNE_CODES})"),
            ),
            check(
                "monster_drop_group_item_weight_check",
                "((weight >= 1) AND (weight <= 10000))",
            ),
            check("monster_drop_group_item_zone_id_check", "(zone_id >= 0)"),
        ]),
        ("exchange_reward_group", vec![
            check("exchange_reward_group_drop_group_id_check", "(drop_group_id >= 1)"),
            pk("exchange_reward_group", "drop_group_id"),
        ]),
        ("exchange_reward", vec![
            check(
                "exchange_reward_chance_basis_points_check",
                "((chance_basis_points >= 1) AND (chance_basis_points <= 10000))",
            ),
            check(
                "exchange_reward_chance_or_weight_check",
                "(NOT ((weight IS NOT NULL) AND (chance_basis_points IS NOT NULL)))",
            ),
            fk("exchange_reward", "drop_group_id", "content.exchange_reward_group(drop_group_id)"),
            check(
                "exchange_reward_item_attributes_check",
                "(((item_id IS NULL) AND (num_nonnulls(item_count, item_duration, item_expiration) = 0)) OR ((item_id IS NOT NULL) AND (num_nulls(item_count, item_duration, item_expiration) = 0)))",
            ),
            check("exchange_reward_item_count_check", "(item_count >= 1)"),
            fk("exchange_reward", "item_id", ITEM),
            check("exchange_reward_level_minimum_check", "(level_minimum <= level_maximum)"),
            pk("exchange_reward", "exchange_reward_id"),
            fk("exchange_reward", "required_item_id", ITEM),
            "exchange_reward_required_item_id_slot_number_key UNIQUE (required_item_id, slot_number)".to_owned(),
            check(
                "exchange_reward_target_check",
                "(num_nonnulls(item_id, drop_group_id) = 1)",
            ),
            check("exchange_reward_weight_check", "(weight > 0)"),
        ]),
        ("exchange_reward_group_item", vec![
            check("exchange_reward_group_item_amount_check", "(amount >= 1)"),
            fk(
                "exchange_reward_group_item",
                "drop_group_id",
                "content.exchange_reward_group(drop_group_id)",
            ),
            fk("exchange_reward_group_item", "item_id", ITEM),
            check("exchange_reward_group_item_member_number_check", "(member_number >= 1)"),
            pk("exchange_reward_group_item", "drop_group_id, member_number"),
            check("exchange_reward_group_item_weight_check", "(weight > 0)"),
        ]),
        ("item_drop_limit", vec![
            fk("item_drop_limit", "item_id", ITEM),
            check("item_drop_limit_item_maximum_drop_check", "(item_maximum_drop >= 0)"),
            check(
                "item_drop_limit_item_rune_maximum_drop_check",
                "(item_rune_maximum_drop >= 0)",
            ),
            pk("item_drop_limit", "item_id"),
            check("item_drop_limit_reset_minutes_check", "(reset_minutes > 0)"),
            check("item_drop_limit_reset_rune_minutes_check", "(reset_rune_minutes > 0)"),
        ]),
    ];
    assert_eq!(expected.len(), GROUP.len());
    let mut total = 0;
    for (table, designed) in &expected {
        let mut designed = designed.clone();
        designed.sort();
        assert_eq!(
            constraints(pool, &format!("content.{table}")).await,
            designed,
            "{table}"
        );
        total += designed.len();
    }
    // vacuum guard: the 88 keys, checks and foreign keys of section 3 of the 27 documents; three of them
    // come with the cross-group migration (content 0011, P64): monster_drop_info_npc_id_fkey and
    // monster_drop_table_npc_id_fkey (-> content.npc_template) and zone_bonus_zone_id_fkey
    // (-> content.zone_definition), all to group 14f; content 0022 adds 3 slot and 7 member checks
    // (K144): 98
    assert_eq!(total, 98);

    // indexes besides those of the keys (table documents, section 3; N-28)
    let index = |table: &str, columns: &str| {
        format!(
            "CREATE INDEX {table}_{}_idx ON content.{table} USING btree ({columns})",
            columns.replace(", ", "_")
        )
    };
    let mut designed = vec![
        index("npc_shop_item", "item_id"),
        index("premium_exp", "premium_type"),
        index("monster_drop_info", "npc_id"),
        index("monster_drop_info", "item_or_pool_id"),
        index("monster_drop_pool_item", "monster_drop_pool_id"),
        index("monster_drop_pool_item", "item_id"),
        index("exchange_reward_info", "exchange_item_id"),
        index("exchange_reward_info", "item_or_pool_id"),
        index("exchange_pool_item", "exchange_pool_id"),
        index("exchange_pool_item", "item_id"),
        index("rank_reward", "item_id"),
        index("upgrade_rate", "required_item_id"),
        index("monster_drop_table", "drop_table_id"),
        index("monster_drop_slot", "item_id"),
        index("monster_drop_slot", "drop_group_id"),
        index("monster_drop_group_item", "item_id"),
        index("exchange_reward", "item_id"),
        index("exchange_reward", "drop_group_id"),
        index("exchange_reward_group_item", "item_id"),
    ];
    designed.sort();
    let mut stored = Vec::new();
    for name in GROUP {
        stored.extend(indexes(pool, &format!("content.{name}")).await);
    }
    stored.sort();
    assert_eq!(stored, designed);
    assert_eq!(stored.len(), 19);
}

/// The SQLSTATE of the statement's error; `None` if it succeeded.
async fn refusal(pool: &PgPool, sql: &str) -> Option<String> {
    match sqlx::raw_sql(sqlx::AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
    {
        Ok(_) => None,
        Err(sqlx::Error::Database(e)) => e.code().map(|c| c.into_owned()),
        Err(other) => panic!("{sql}: {other}"),
    }
}

const UNIQUE: &str = "23505";
const FOREIGN_KEY: &str = "23503";
const CHECK: &str = "23514";
/// `ON DELETE RESTRICT`
const RESTRICT: &str = "23001";

/// Inserts an item with the number `item_id` whose other columns are 0, false or empty text.
async fn insert_item(pool: &PgPool, item_id: i64) {
    exec(
        pool,
        &format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'item_id' THEN '{item_id}' WHEN data_type = 'text' THEN '''''' \
                    WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' AND table_name = 'item' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.item (%s) VALUES (%s)', c, v); END $$"
        ),
    )
    .await;
}

/// Inserts the monster `npc_id` into `content.npc_template` with every other column 0, false or empty
/// text (the target of the monster keys; the import is not needed for a constraint test).
async fn insert_monster(pool: &PgPool, npc_id: i64) {
    exec(
        pool,
        &format!(
            "DO $$ DECLARE c text; v text; BEGIN \
             SELECT string_agg(quote_ident(column_name), ', ' ORDER BY ordinal_position), \
                    string_agg(CASE WHEN column_name = 'npc_id' THEN '{npc_id}' WHEN data_type = 'text' THEN '''''' \
                    WHEN data_type = 'boolean' THEN 'false' ELSE '0' END, ', ' ORDER BY ordinal_position) INTO c, v \
             FROM information_schema.columns WHERE table_schema = 'content' AND table_name = 'npc_template' AND is_nullable = 'NO'; \
             EXECUTE format('INSERT INTO content.npc_template (%s) VALUES (%s)', c, v); END $$"
        ),
    )
    .await;
}

/// The statements and the SQLSTATE each must end with (`None` = accepted), in order.
async fn assert_outcomes(pool: &PgPool, cases: &[(&str, Option<&str>)]) {
    for (sql, expected) in cases {
        assert_eq!(refusal(pool, sql).await.as_deref(), *expected, "{sql}");
    }
}

const SCROLL: i64 = 379_016_000;
const REWARD: i64 = 391_010_000;
const CHEST: i64 = 379_101_000;

#[tokio::test]
async fn the_empty_and_operator_tables_refuse_what_breaks_the_economy_rules() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    for item in [SCROLL, REWARD, CHEST] {
        insert_item(pool, item).await;
    }
    insert_monster(pool, 55001).await;
    let cases: Vec<(String, Option<&str>)> = vec![
        // zone_bonus: no negative percentage; only a zone of content.zone_definition (15000 and 2000 are
        // seeded, 21 is none: zone_bonus_zone_id_fkey, P64); 15000 has no zone_map row, so only the bonus
        // holds it
        (
            "INSERT INTO content.zone_bonus VALUES (15000, 100, 100, 100)".to_owned(),
            None,
        ),
        (
            "INSERT INTO content.zone_bonus VALUES (15000, 100, 100, 100)".to_owned(),
            Some(UNIQUE),
        ),
        (
            "INSERT INTO content.zone_bonus VALUES (21, 100, 100, 100)".to_owned(),
            Some(FOREIGN_KEY),
        ),
        (
            "DELETE FROM content.zone_definition WHERE zone_id = 15000".to_owned(),
            Some(RESTRICT),
        ),
        (
            "INSERT INTO content.zone_bonus VALUES (2000, -1, 100, 100)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.zone_bonus VALUES (2000, 100, -1, 100)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.zone_bonus VALUES (2000, 100, 100, -1)".to_owned(),
            Some(CHECK),
        ),
        // gathering_tool_bonus: grades 0..10, no negative bonus
        (
            "INSERT INTO content.gathering_tool_bonus VALUES (1, 154, 2, 10, 0, 0)".to_owned(),
            None,
        ),
        (
            "INSERT INTO content.gathering_tool_bonus VALUES (1, 154, 2, 0, 0, 0)".to_owned(),
            Some(UNIQUE),
        ),
        (
            "INSERT INTO content.gathering_tool_bonus VALUES (2, 154, 2, 11, 0, 0)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.gathering_tool_bonus VALUES (2, 154, 2, 0, -1, 0)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.gathering_tool_bonus VALUES (2, 154, 2, 0, 0, -1)".to_owned(),
            Some(CHECK),
        ),
        // item_list: a real item, once
        (
            format!("INSERT INTO content.item_list VALUES ({SCROLL}, NULL)"),
            None,
        ),
        (
            format!("INSERT INTO content.item_list VALUES ({SCROLL}, 'again')"),
            Some(UNIQUE),
        ),
        (
            "INSERT INTO content.item_list VALUES (1, 'no item')".to_owned(),
            Some(FOREIGN_KEY),
        ),
        // upgrade_rate: item groups 1..4, grades, sub grades of regenerated items only, the 10000 scale,
        // the server list format, one row per lookup, a status with its source; the start values of content
        // 0045 make room first (the scroll has a checked reference, no key: P70)
        ("DELETE FROM content.upgrade_rate".to_owned(), None),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (1, 2, 1, 1, 0, {SCROLL}, 10000, 10000, '0', 'guessed', 'test')"
            ),
            None,
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (2, 1, 5, 9, 10, {SCROLL}, 0, 0, '1,3', 'guessed', 'test')"
            ),
            None,
        ),
        // a second row with the id of the first, for another lookup
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (1, 3, 2, 2, 0, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 2, 1, 1, 0, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 0, 1, 1, 0, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 5, 1, 1, 0, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 11, 0, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 1, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 35, 1, 11, {SCROLL}, 1, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 10001, 1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 1, -1, '0', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 1, 1, '1,', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 1, 1, '', 'guessed', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 1, 1, '0', 'sure', 'test')"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.upgrade_rate VALUES (3, 1, 1, 1, 0, {SCROLL}, 1, 1, '0', 'guessed', '')"
            ),
            Some(CHECK),
        ),
        // monster drop groups, slots and members: an item or a group, never both or none
        (
            "INSERT INTO content.monster_drop_group VALUES (0, NULL)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.monster_drop_group VALUES (1, NULL), (2, 'empty')".to_owned(),
            None,
        ),
        (
            "INSERT INTO content.monster_drop_table VALUES (55001, 55001)".to_owned(),
            None,
        ),
        (
            "INSERT INTO content.monster_drop_table VALUES (55001, 7)".to_owned(),
            Some(UNIQUE),
        ),
        // only a monster of content.npc_template (monster_drop_table_npc_id_fkey, P64), which then cannot
        // be deleted
        (
            "INSERT INTO content.monster_drop_table VALUES (55002, 55002)".to_owned(),
            Some(FOREIGN_KEY),
        ),
        (
            "DELETE FROM content.npc_template WHERE npc_id = 55001".to_owned(),
            Some(RESTRICT),
        ),
        (
            "INSERT INTO content.monster_drop_group VALUES (2, 'again')".to_owned(),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_slot VALUES (55001, 1, {REWARD}, NULL, NULL, 0)"
            ),
            None,
        ),
        (
            "INSERT INTO content.monster_drop_slot VALUES (55001, 2, NULL, 1, 100, 0)".to_owned(),
            None,
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_slot VALUES (55001, 3, {REWARD}, 1, NULL, 0)"
            ),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.monster_drop_slot VALUES (55001, 3, NULL, NULL, NULL, 0)"
                .to_owned(),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_slot VALUES (55001, 0, {REWARD}, NULL, NULL, 0)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_slot VALUES (55001, 3, {REWARD}, NULL, -1, 0)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_slot VALUES (55001, 1, {REWARD}, NULL, NULL, 0)"
            ),
            Some(UNIQUE),
        ),
        (
            "INSERT INTO content.monster_drop_slot VALUES (55001, 3, NULL, 9, NULL, 0)".to_owned(),
            Some(FOREIGN_KEY),
        ),
        // an item number above the generator's group range (content 0022) that content.item lacks
        (
            "INSERT INTO content.monster_drop_slot VALUES (55001, 3, 1000001, NULL, NULL, 0)"
                .to_owned(),
            Some(FOREIGN_KEY),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (1, 1, {REWARD}, 1, 0, 0, 1)"
            ),
            None,
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (1, 1, {REWARD}, 1, 0, 0, 1)"
            ),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (1, 2, {REWARD}, 1, 0, 0, 0)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (1, 2, {REWARD}, 0, 0, 0, 1)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (1, 0, {REWARD}, 1, 0, 0, 1)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.monster_drop_group_item VALUES (9, 1, {REWARD}, 1, 0, 0, 1)"
            ),
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.monster_drop_group_item VALUES (1, 2, 1, 1, 0, 0, 1)".to_owned(),
            Some(FOREIGN_KEY),
        ),
        (
            "DELETE FROM content.monster_drop_group WHERE drop_group_id = 1".to_owned(),
            Some(RESTRICT),
        ),
        // chest groups, lots and members
        (
            "INSERT INTO content.exchange_reward_group VALUES (0, NULL)".to_owned(),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.exchange_reward_group VALUES (1, NULL)".to_owned(),
            None,
        ),
        (
            "INSERT INTO content.exchange_reward_group VALUES (1, 'again')".to_owned(),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (1, 1, {REWARD}, 1, 0, 0, 1)"
            ),
            None,
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (1, 1, {REWARD}, 2, 0, 0, 1)"
            ),
            Some(UNIQUE),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (1, 2, {REWARD}, 1, 0, 0, 0)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (1, 2, {REWARD}, 0, 0, 0, 1)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (1, 0, {REWARD}, 1, 0, 0, 1)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward_group_item VALUES (9, 1, {REWARD}, 1, 0, 0, 1)"
            ),
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.exchange_reward_group_item VALUES (1, 2, 1, 1, 0, 0, 1)"
                .to_owned(),
            Some(FOREIGN_KEY),
        ),
        (
            "DELETE FROM content.exchange_reward_group WHERE drop_group_id = 1".to_owned(),
            Some(RESTRICT),
        ),
        // an item lot with a percent chance and a group lot with a weight (exchange_reward.md 2c, 2d)
        (
            lot(1, 1, &format!("{REWARD}, NULL, 0, 50"), "0", "NULL, 10000"),
            None,
        ),
        (lot(2, 2, "NULL, 1, NULL, NULL", "NULL", "1, NULL"), None),
        // a second lot with the id of the first
        (
            lot(1, 5, &format!("{REWARD}, NULL, 0, 1"), "0", "1, NULL"),
            Some(UNIQUE),
        ),
        (
            lot(3, 2, &format!("{REWARD}, NULL, 0, 1"), "0", "1, NULL"),
            Some(UNIQUE),
        ),
        (
            lot(3, 3, &format!("{REWARD}, 1, 0, 1"), "0", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, "NULL, NULL, NULL, NULL", "NULL", "1, NULL"),
            Some(CHECK),
        ),
        // an item lot carries all three of its attributes, a group lot none (K76): an item lot with one,
        // two or all three of item_duration, item_count, item_expiration missing is refused
        (
            lot(3, 3, &format!("{REWARD}, NULL, NULL, 1"), "0", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, NULL"), "0", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "NULL", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, NULL, NULL"), "0", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, NULL, 1"), "NULL", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, NULL"), "NULL", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(
                3,
                3,
                &format!("{REWARD}, NULL, NULL, NULL"),
                "NULL",
                "1, NULL",
            ),
            Some(CHECK),
        ),
        (
            lot(3, 3, "NULL, 1, NULL, NULL", "0", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, "NULL, 1, NULL, 1", "NULL", "1, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 0"), "0", "1, NULL"),
            Some(CHECK),
        ),
        // a percent or a weight, never both; weight above 0; chance 1..10000
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "0", "1, 10000"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "0", "0, NULL"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "0", "NULL, 0"),
            Some(CHECK),
        ),
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "0", "NULL, 10001"),
            Some(CHECK),
        ),
        // a lot without chance and weight is accepted: it never takes part until the operator fills it
        (
            lot(3, 3, &format!("{REWARD}, NULL, 0, 1"), "0", "NULL, NULL"),
            None,
        ),
        (
            lot(4, 4, "NULL, 9, NULL, NULL", "NULL", "1, NULL"),
            Some(FOREIGN_KEY),
        ),
        (
            lot(4, 4, "1, NULL, 0, 1", "0", "1, NULL"),
            Some(FOREIGN_KEY),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward VALUES (4, {CHEST}, 4, '', 0, 0, 10, 9, {REWARD}, NULL, 0, 1, 0, 0, 0, 1, NULL, true)"
            ),
            Some(CHECK),
        ),
        (
            format!(
                "INSERT INTO content.exchange_reward VALUES (4, 1, 1, '', 0, 0, 0, 255, {REWARD}, NULL, 0, 1, 0, 0, 0, 1, NULL, true)"
            ),
            Some(FOREIGN_KEY),
        ),
        // item_drop_limit: a real item, no negative cap, a period above 0
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({REWARD}, 0, 1, 0, 1)"),
            None,
        ),
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({REWARD}, 0, 1, 0, 1)"),
            Some(UNIQUE),
        ),
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({SCROLL}, -1, 1, 0, 1)"),
            Some(CHECK),
        ),
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({SCROLL}, 0, 0, 0, 1)"),
            Some(CHECK),
        ),
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({SCROLL}, 0, 1, -1, 1)"),
            Some(CHECK),
        ),
        (
            format!("INSERT INTO content.item_drop_limit VALUES ({SCROLL}, 0, 1, 0, 0)"),
            Some(CHECK),
        ),
        (
            "INSERT INTO content.item_drop_limit VALUES (1, 0, 1, 0, 1)".to_owned(),
            Some(FOREIGN_KEY),
        ),
        // an item that an operator table names cannot be deleted (ON DELETE RESTRICT)
        (
            format!("DELETE FROM content.item WHERE item_id = {REWARD}"),
            Some(RESTRICT),
        ),
    ];
    let cases: Vec<(&str, Option<&str>)> = cases.iter().map(|(s, e)| (s.as_str(), *e)).collect();
    // vacuum guard: the number of statements above
    assert_eq!(cases.len(), 99);
    assert_outcomes(pool, &cases).await;
}

/// A lot of chest `CHEST`: id, slot, `item_id, drop_group_id, item_duration, item_count`, the
/// expiration, `weight, chance_basis_points`.
fn lot(id: i64, slot: i64, target: &str, expiration: &str, chance: &str) -> String {
    format!(
        "INSERT INTO content.exchange_reward VALUES ({id}, {CHEST}, {slot}, '', 0, 0, 0, 255, {target}, 0, 0, {expiration}, {chance}, true)"
    )
}

#[tokio::test]
async fn the_imported_tables_refuse_rows_without_their_parent() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    insert_item(pool, REWARD).await;
    let cases = [
        (
            "INSERT INTO content.premium_type (premium_type, experience_restore_percent, noah_percent, drop_percent, bonus_loyalty, \
          repair_discount_percent, item_sell_percent, upgrade_cost_discount_percent, teleport_cost_discount_percent, \
          rune_cost_discount_percent, crafting_cost_discount_percent, free_stat_redistribution, free_skill_redistribution, \
          maximum_weight_bonus_percent, auction_house_usage_limit, auction_house_expiration_hours, daily_row_assistant_gift_hours, \
          solace_item_bonus_percent, crafting_mix_speed_bonus_percent, crafting_mix_experience_bonus_percent, \
          gathering_turn_rate_bonus_percent, gathering_experience_percent_bonus, gathering_different_tick_rate_seconds, \
          gathering_teleport_skill_tick_rate_seconds, gathering_channel_change_tick_rate_seconds, crafting_cooldown_reduce_percent, \
          fishing_speed_rate_bonus_percent, fishing_experience_bonus_percent, fishing_success_rate_bonus_percent, \
          gathering_double_drop_rate_bonus_percent, gathering_double_experience_rate_bonus_percent, \
          crafting_double_experience_rate_bonus_percent) VALUES (2, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0)",
            None,
        ),
        (
            "INSERT INTO content.premium_exp VALUES (1, 2, 1, 30, 300)",
            None,
        ),
        (
            "INSERT INTO content.premium_exp VALUES (2, 7, 1, 30, 300)",
            Some(FOREIGN_KEY),
        ),
        (
            "DELETE FROM content.premium_type WHERE premium_type = 2",
            Some(RESTRICT),
        ),
        (
            "INSERT INTO content.npc_shop_item VALUES (253, 1, 0, 0)",
            Some(FOREIGN_KEY),
        ),
        // a display list names only monsters of content.npc_template (monster_drop_info_npc_id_fkey, P64)
        (
            "INSERT INTO content.monster_drop_info VALUES (1, 55001, 391010000, 1, 1, 0, '0')",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.monster_drop_pool_item VALUES (1, 1, 1, 1, 0, 0, '0')",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.exchange_reward_info VALUES (1, 1, 391010000, 1, 0, 0, '0')",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.exchange_pool_item VALUES (1, 1, 1, 1, 0, 0, '0')",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.gathering_tool VALUES (1, 154, 2, 0, 10, 60, 100, 10, 60, 13, 0, 0, 0)",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.rank_reward VALUES (14, 0, 3, 6000, 0, 0, 1, 1000, 1, 0, 10, 0, 10000)",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.specific_title_bonus_effect VALUES (1, 7, 100, false)",
            Some(FOREIGN_KEY),
        ),
        (
            "INSERT INTO content.specific_title_bonus VALUES (1, 'Legend_PrimaryRank', 1, 1, '', 1)",
            None,
        ),
        (
            "INSERT INTO content.specific_title_bonus VALUES (2, 'Other', 1, 1, '', 1)",
            Some(UNIQUE),
        ),
        (
            "INSERT INTO content.specific_title_bonus_effect VALUES (1, 7, 100, false)",
            None,
        ),
        (
            "INSERT INTO content.specific_title_bonus_effect VALUES (1, 7, 50, true)",
            Some(UNIQUE),
        ),
    ];
    assert_outcomes(pool, &cases).await;
}

#[tokio::test]
async fn the_test_shop_setting_is_seeded_open() {
    // npc_shop_item.md 2d.4 (K55): the test shop is open by default; `false` closes it
    let db = TestDb::tx().await;
    assert_eq!(
        texts(
            db.pool(),
            "SELECT value || ' | ' || description FROM game.server_settings WHERE key = 'test_shop_open'"
        )
        .await,
        ["true | K55: the developer test shop (selling list 1000) is open; false refuses and records every test-shop request (npc_shop_item.md 2d.4)"]
    );
}
