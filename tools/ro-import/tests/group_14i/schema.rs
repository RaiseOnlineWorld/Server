//! The migrations of group 14i (`archive/content/0010_professions.sql`, `archive/game/0009_professions.sql`) against the
//! mappings and the table documents (section 3): columns, comments, keys and indexes, and the refusals
//! of the constraints. Each test has its own database.

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Column, ValueSource};

use super::common::{exec, texts};
use super::{GROUP, mapping};

/// Table comments (N-24): the Rise name of each table document.
const TABLE_COMMENTS: [(&str, &str); 25] = [
    (
        "content.profession",
        "Rise: data asset class MMOCraftInfoLevel",
    ),
    (
        "content.profession_level",
        "Rise: MMOCraftInfoLevel.ExpLevel (CareerLevelUP)",
    ),
    (
        "game.character_profession",
        "Rise: SDK PlayerCraftInfo (PlayerControllerNative.PlayerCraftArrayDb)",
    ),
    (
        "content.crafting_recipe",
        "Rise: data asset class CraftingExchangeAsset",
    ),
    (
        "content.crafting_recipe_input",
        "Rise: CraftingExchangeAsset.NeedItemArray (ExchangeNeedItemInfo)",
    ),
    (
        "content.crafting_recipe_profession",
        "Rise: CraftingExchangeAsset.NeedCraftTypeAndXPInfo (PlayerCraftInfo)",
    ),
    (
        "content.crafting_recipe_reward",
        "Rise: CraftingExchangeAsset.RewardItemArray, RewardItemExArray (ExchangeRewardItemInfo)",
    ),
    (
        "content.crafting_recipe_list",
        "Rise: DT_CraftExchange_*DB, DT_NonCareer_Craft_ExchangeDB (CraftExchangeList)",
    ),
    (
        "content.dismantle_rule",
        "Rise: data asset class DismantleExchangeAsset",
    ),
    (
        "content.dismantle_rule_reward",
        "Rise: DismantleExchangeAsset.RewardItemArray (ExchangeRewardItemInfo)",
    ),
    (
        "content.gathering_object",
        "Rise: DT_GatheringObjectInfo (MMOCraftObjectInfo)",
    ),
    (
        "content.map_gathering_node",
        "Rise: placed NativeObjeActor nodes (level actors)",
    ),
    (
        "content.map_gathering_node_tool",
        "Rise: NativeObjeActor.PlayerEquipItems (CareerRequiredItems)",
    ),
    (
        "content.map_gathering_node_drop",
        "Rise: CareerRequiredItems.DropItem (CarftDropItem)",
    ),
    (
        "content.gathering_equipment",
        "Rise: data asset class CareerRequiredItemsEquip",
    ),
    (
        "content.gathering_item",
        "Rise: server database table GATHERING_ITEM; operator rows (K52)",
    ),
    (
        "content.gathering_item_group",
        "Rise: server database table GATHERING_ITEM_GROUP; operator rows (K52)",
    ),
    (
        "content.map_gathering_point",
        "Rise: ObjetRandomPoint_C (level actor)",
    ),
    (
        "content.map_gathering_spawner",
        "Rise: ObjectSpawner_C (level actor)",
    ),
    ("content.fish", "Rise: data asset class MMOFishInfo"),
    ("content.fishing_rod", "Rise: data asset class MMOFishEquip"),
    (
        "content.map_fishing_area",
        "Rise: FishArea_C (MMOFishingArea, level actor)",
    ),
    (
        "content.map_fishing_area_fish",
        "Rise: MMOFishingArea.Level1Drop .. Level4Drop (FishDropSetting)",
    ),
    (
        "content.map_fishing_area_rod",
        "Rise: MMOFishingArea.EquipItem",
    ),
    (
        "content.map_fishing_area_spline_point",
        "Rise: FishArea_C SplineComponent.SplineCurves.Position",
    ),
];

/// The Rise name of the source keys the extractors write themselves (table documents, column
/// "Original"); `None` for a position the export does not name.
const WRITTEN_BY_THE_EXTRACTOR: [(&str, Option<&str>); 9] = [
    ("_asset", Some("asset object path")),
    ("_object", Some("asset object path")),
    ("_index", Some("array position")),
    ("_array", Some("array name")),
    ("_table", Some("DataTable name")),
    ("_row", Some("row key")),
    ("_level_number", Some("N of LevelNDrop")),
    ("_tool_index", None),
    ("$line", None),
];

/// The comment N-24 asks for: the original name or `server: new`, then unit and enum.
fn expected_comment(column: &Column) -> String {
    let original = match &column.value {
        ValueSource::Key { name, .. } => {
            match WRITTEN_BY_THE_EXTRACTOR.iter().find(|(k, _)| k == name) {
                Some((_, original)) => original.map(ToOwned::to_owned),
                None if name.starts_with('_') => {
                    panic!("{}: unknown extractor field {name}", column.target)
                }
                None => Some(name.clone()),
            }
        }
        ValueSource::NotImported { original } => original.clone(),
        // a column without a client source (`null_reason`): the client has no Rise name for it
        ValueSource::AlwaysNull { .. } => None,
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

#[tokio::test]
async fn every_table_and_column_is_as_its_mapping_says_with_its_rise_name() {
    let db = TestDb::tx().await;
    let mut columns = 0;
    for name in GROUP {
        let mapping = mapping(name);
        let table = mapping.target.to_string();
        let comment = TABLE_COMMENTS.iter().find(|(t, _)| *t == table).unwrap().1;
        assert_eq!(
            texts(
                db.pool(),
                &format!("SELECT coalesce(obj_description('{table}'::regclass, 'pg_class'), '')")
            )
            .await,
            [comment]
        );
        let stored = texts(
            db.pool(),
            &format!(
                "SELECT attname || ' ' || format_type(atttypid, atttypmod) || ' ' || CASE WHEN attnotnull THEN 'not null' ELSE 'null' END \
                 || ' | ' || coalesce(col_description(attrelid, attnum), '') FROM pg_attribute \
                 WHERE attrelid = '{table}'::regclass AND attnum > 0 AND NOT attisdropped ORDER BY attnum"
            ),
        )
        .await;
        let designed: Vec<String> = mapping
            .columns
            .iter()
            .map(|c| {
                let null = if c.nullable { "null" } else { "not null" };
                format!(
                    "{} {} {null} | {}",
                    c.target,
                    c.ty.sql_name(),
                    expected_comment(c)
                )
            })
            .collect();
        assert_eq!(stored, designed, "{table}");
        columns += designed.len();
    }
    // vacuum guard: 3 + 5 + 4 + 18 + 4 + 4 + 38 + 3 + 8 + 36 + 5 + 27 + 7 + 9 + 5 + 10 + 13 + 8 + 11
    // + 8 + 8 + 18 + 6 + 4 + 14 (map_fishing_area: 15, and 3 since K264; gathering_item_group: 12, and
    // verified_on of content 0290 since K239, commit c2af08cf0; map_gathering_point: 8, and package_path of
    // content 0903, P9-460)
    assert_eq!(columns, 277);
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
            "SELECT indexdef FROM pg_indexes i WHERE schemaname || '.' || tablename = '{table}' AND NOT EXISTS (SELECT FROM pg_constraint c WHERE c.conrelid = '{table}'::regclass AND c.conname = i.indexname) ORDER BY indexdef COLLATE \"C\""
        ),
    )
    .await
}

const R: &str = "ON DELETE RESTRICT";

#[tokio::test]
async fn keys_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let fk = |name: &str, columns: &str, target: &str| {
        format!("{name} FOREIGN KEY ({columns}) REFERENCES {target} {R}")
    };
    let expected: Vec<(&str, Vec<String>)> = vec![
        ("content.profession", vec![
            "profession_crafting_type_key UNIQUE (crafting_type)".to_owned(),
            "profession_pkey PRIMARY KEY (profession_asset)".to_owned(),
        ]),
        ("content.profession_level", vec![
            "profession_level_pkey PRIMARY KEY (profession_asset, level)".to_owned(),
            fk("profession_level_profession_asset_fkey", "profession_asset", "content.profession(profession_asset)"),
        ]),
        ("content.crafting_recipe", vec![
            "crafting_recipe_asset_hash_key UNIQUE (asset_hash)".to_owned(),
            fk("crafting_recipe_main_item_id_fkey", "main_item_id", "content.item(item_id)"),
            "crafting_recipe_pkey PRIMARY KEY (recipe_asset)".to_owned(),
            fk("crafting_recipe_profession_asset_fkey", "profession_asset", "content.profession(profession_asset)"),
        ]),
        ("content.crafting_recipe_input", vec![
            fk("crafting_recipe_input_item_id_fkey", "item_id", "content.item(item_id)"),
            "crafting_recipe_input_pkey PRIMARY KEY (recipe_asset, \"position\")".to_owned(),
            fk("crafting_recipe_input_recipe_asset_fkey", "recipe_asset", "content.crafting_recipe(recipe_asset)"),
        ]),
        ("content.crafting_recipe_profession", vec![
            "crafting_recipe_profession_pkey PRIMARY KEY (recipe_asset, \"position\")".to_owned(),
            fk("crafting_recipe_profession_recipe_asset_fkey", "recipe_asset", "content.crafting_recipe(recipe_asset)"),
        ]),
        ("content.crafting_recipe_reward", vec![
            fk("crafting_recipe_reward_item_id_fkey", "item_id", "content.item(item_id)"),
            "crafting_recipe_reward_pkey PRIMARY KEY (recipe_asset, reward_array, \"position\")".to_owned(),
            fk("crafting_recipe_reward_recipe_asset_fkey", "recipe_asset", "content.crafting_recipe(recipe_asset)"),
        ]),
        ("content.crafting_recipe_list", vec![
            "crafting_recipe_list_pkey PRIMARY KEY (list_table, row_name)".to_owned(),
            fk("crafting_recipe_list_recipe_asset_fkey", "recipe_asset", "content.crafting_recipe(recipe_asset)"),
        ]),
        ("content.dismantle_rule", vec![
            "dismantle_rule_equip_type_owner_item_class_key UNIQUE (equip_type, owner_item_class)".to_owned(),
            "dismantle_rule_pkey PRIMARY KEY (dismantle_asset)".to_owned(),
        ]),
        ("content.dismantle_rule_reward", vec![
            fk("dismantle_rule_reward_dismantle_asset_fkey", "dismantle_asset", "content.dismantle_rule(dismantle_asset)"),
            fk("dismantle_rule_reward_item_id_fkey", "item_id", "content.item(item_id)"),
            "dismantle_rule_reward_pkey PRIMARY KEY (dismantle_asset, \"position\")".to_owned(),
        ]),
        ("content.gathering_object", vec![
            "gathering_object_pkey PRIMARY KEY (gathering_object_id)".to_owned(),
            "gathering_object_row_name_key UNIQUE (row_name)".to_owned(),
        ]),
        ("content.gathering_equipment", vec![
            fk("gathering_equipment_item_id_fkey", "item_id", "content.item(item_id)"),
            "gathering_equipment_item_id_key UNIQUE (item_id)".to_owned(),
            "gathering_equipment_pkey PRIMARY KEY (equipment_asset)".to_owned(),
        ]),
        ("content.map_gathering_node", vec![
            "map_gathering_node_pkey PRIMARY KEY (level_path, actor_name)".to_owned(),
            fk("map_gathering_node_profession_asset_fkey", "profession_asset", "content.profession(profession_asset)"),
        ]),
        ("content.map_gathering_node_tool", vec![
            fk("map_gathering_node_tool_equipment_asset_fkey", "equipment_asset", "content.gathering_equipment(equipment_asset)"),
            fk("map_gathering_node_tool_level_path_actor_name_fkey", "level_path, actor_name", "content.map_gathering_node(level_path, actor_name)"),
            "map_gathering_node_tool_pkey PRIMARY KEY (level_path, actor_name, \"position\")".to_owned(),
        ]),
        ("content.map_gathering_node_drop", vec![
            fk("map_gathering_node_drop_item_id_fkey", "item_id", "content.item(item_id)"),
            fk("map_gathering_node_drop_level_path_actor_name_tool_fkey", "level_path, actor_name, tool_position", "content.map_gathering_node_tool(level_path, actor_name, \"position\")"),
            "map_gathering_node_drop_pkey PRIMARY KEY (level_path, actor_name, tool_position, \"position\")".to_owned(),
        ]),
        ("content.gathering_item", vec![
            fk("gathering_item_gathering_object_id_fkey", "gathering_object_id", "content.gathering_object(gathering_object_id)"),
            "gathering_item_pkey PRIMARY KEY (gathering_item_id)".to_owned(),
        ]),
        ("content.gathering_item_group", vec![
            fk("gathering_item_group_item_id_fkey", "item_id", "content.item(item_id)"),
            "gathering_item_group_pkey PRIMARY KEY (gathering_item_group_id)".to_owned(),
        ]),
        ("content.map_gathering_point", vec![
            "map_gathering_point_pkey PRIMARY KEY (level_path, actor_name, package_path)".to_owned(),
        ]),
        ("content.map_gathering_spawner", vec![
            "map_gathering_spawner_pkey PRIMARY KEY (level_path, actor_name)".to_owned(),
        ]),
        ("content.fish", vec![
            fk("fish_drop_item_id_fkey", "drop_item_id", "content.item(item_id)"),
            "fish_drop_item_id_key UNIQUE (drop_item_id)".to_owned(),
            "fish_pkey PRIMARY KEY (fish_asset)".to_owned(),
        ]),
        ("content.fishing_rod", vec![
            fk("fishing_rod_item_id_fkey", "item_id", "content.item(item_id)"),
            "fishing_rod_item_id_key UNIQUE (item_id)".to_owned(),
            "fishing_rod_pkey PRIMARY KEY (fishing_rod_asset)".to_owned(),
        ]),
        ("content.map_fishing_area", vec![
            "map_fishing_area_pkey PRIMARY KEY (level_path, actor_name)".to_owned(),
            fk("map_fishing_area_use_item_id_fkey", "use_item_id", "content.item(item_id)"),
        ]),
        ("content.map_fishing_area_fish", vec![
            fk("map_fishing_area_fish_fish_asset_fkey", "fish_asset", "content.fish(fish_asset)"),
            fk("map_fishing_area_fish_level_path_actor_name_fkey", "level_path, actor_name", "content.map_fishing_area(level_path, actor_name)"),
            "map_fishing_area_fish_pkey PRIMARY KEY (level_path, actor_name, tier, \"position\")".to_owned(),
        ]),
        ("content.map_fishing_area_rod", vec![
            fk("map_fishing_area_rod_fishing_rod_asset_fkey", "fishing_rod_asset", "content.fishing_rod(fishing_rod_asset)"),
            fk("map_fishing_area_rod_level_path_actor_name_fkey", "level_path, actor_name", "content.map_fishing_area(level_path, actor_name)"),
            "map_fishing_area_rod_pkey PRIMARY KEY (level_path, actor_name, \"position\")".to_owned(),
        ]),
        ("content.map_fishing_area_spline_point", vec![
            fk("map_fishing_area_spline_point_level_path_actor_name_fkey", "level_path, actor_name", "content.map_fishing_area(level_path, actor_name)"),
            "map_fishing_area_spline_point_pkey PRIMARY KEY (level_path, actor_name, point_index)".to_owned(),
        ]),
        ("game.character_profession", vec![
            fk("character_profession_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "character_profession_pkey PRIMARY KEY (character_id, crafting_type)".to_owned(),
        ]),
    ];
    assert_eq!(expected.len(), GROUP.len());
    for (table, designed) in &expected {
        assert_eq!(&constraints(pool, table).await, designed, "{table}");
    }
    // map_gathering_node.gathering_object_id has an index but no foreign key (objects 3005 / 3007)
    let extra = [
        (
            "content.crafting_recipe",
            vec![
                "CREATE INDEX crafting_recipe_main_item_id_idx ON content.crafting_recipe USING btree (main_item_id)",
                "CREATE INDEX crafting_recipe_profession_asset_idx ON content.crafting_recipe USING btree (profession_asset)",
            ],
        ),
        (
            "content.crafting_recipe_input",
            vec![
                "CREATE INDEX crafting_recipe_input_item_id_idx ON content.crafting_recipe_input USING btree (item_id)",
            ],
        ),
        (
            "content.crafting_recipe_list",
            vec![
                "CREATE INDEX crafting_recipe_list_recipe_asset_idx ON content.crafting_recipe_list USING btree (recipe_asset)",
            ],
        ),
        (
            "content.crafting_recipe_reward",
            vec![
                "CREATE INDEX crafting_recipe_reward_item_id_idx ON content.crafting_recipe_reward USING btree (item_id)",
            ],
        ),
        (
            "content.dismantle_rule_reward",
            vec![
                "CREATE INDEX dismantle_rule_reward_item_id_idx ON content.dismantle_rule_reward USING btree (item_id)",
            ],
        ),
        (
            "content.gathering_item",
            vec![
                "CREATE INDEX gathering_item_gathering_object_id_idx ON content.gathering_item USING btree (gathering_object_id)",
            ],
        ),
        (
            "content.gathering_item_group",
            vec![
                "CREATE INDEX gathering_item_group_item_id_idx ON content.gathering_item_group USING btree (item_id)",
            ],
        ),
        (
            "content.map_fishing_area",
            vec![
                "CREATE INDEX map_fishing_area_use_item_id_idx ON content.map_fishing_area USING btree (use_item_id)",
            ],
        ),
        (
            "content.map_fishing_area_fish",
            vec![
                "CREATE INDEX map_fishing_area_fish_fish_asset_idx ON content.map_fishing_area_fish USING btree (fish_asset)",
            ],
        ),
        (
            "content.map_fishing_area_rod",
            vec![
                "CREATE INDEX map_fishing_area_rod_fishing_rod_asset_idx ON content.map_fishing_area_rod USING btree (fishing_rod_asset)",
            ],
        ),
        (
            "content.map_gathering_node",
            vec![
                "CREATE INDEX map_gathering_node_gathering_object_id_idx ON content.map_gathering_node USING btree (gathering_object_id)",
                "CREATE INDEX map_gathering_node_profession_asset_idx ON content.map_gathering_node USING btree (profession_asset)",
            ],
        ),
        (
            "content.map_gathering_node_drop",
            vec![
                "CREATE INDEX map_gathering_node_drop_item_id_idx ON content.map_gathering_node_drop USING btree (item_id)",
            ],
        ),
        (
            "content.map_gathering_node_tool",
            vec![
                "CREATE INDEX map_gathering_node_tool_equipment_asset_idx ON content.map_gathering_node_tool USING btree (equipment_asset)",
            ],
        ),
        (
            "game.character_profession",
            vec![
                "CREATE INDEX character_profession_character_id_idx ON game.character_profession USING btree (character_id)",
            ],
        ),
    ];
    let mut checked = 0;
    for (table, _) in &expected {
        let mut designed: Vec<String> = extra
            .iter()
            .find(|(t, _)| t == table)
            .map(|(_, i)| i.iter().map(|s| (*s).to_owned()).collect())
            .unwrap_or_default();
        designed.sort();
        assert_eq!(indexes(pool, table).await, designed, "{table}");
        checked += designed.len();
    }
    assert_eq!(checked, 16);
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
/// `ON DELETE RESTRICT`
const RESTRICT: &str = "23001";

#[tokio::test]
async fn the_tables_refuse_what_breaks_their_keys() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    // a character's profession experience: one row per profession, only for a character that exists
    let character = texts(pool, "SELECT count(*)::text FROM game.character").await;
    assert_eq!(character, ["0"]);
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO game.character_profession VALUES (1, 8, 0)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    // the operator tables: a drop rule names a gathering object, a group row an item
    exec(
        pool,
        "INSERT INTO content.gathering_object (gathering_object_id, row_name, name, crafting_type, object_level)          VALUES (5001, 'Dill(Lv2)', 'Dill', 18, 2)",
    )
    .await;
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.gathering_item VALUES (1, 5002, 2, 18, 0, 0, 0, 0, 0, 0)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.gathering_item VALUES (1, 5001, 2, 18, 0, 0, 0, 0, 0, 0)"
        )
        .await,
        None
    );
    assert_eq!(
        refusal(
            pool,
            "DELETE FROM content.gathering_object WHERE gathering_object_id = 5001"
        )
        .await
        .as_deref(),
        Some(RESTRICT)
    );
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.gathering_item_group VALUES (1, 1, 18, 1000, 17000, 650004040, 0, 1, 0, 0, 0, 10000)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    // a placed node may name an object the client lacks (3005 / 3007): no foreign key, only a report
    exec(
        pool,
        "INSERT INTO content.profession VALUES ('/Game/C/Harvesting.Harvesting', 13, 1), ('/Game/C/Alchemy.Alchemy', 8, 0)",
    )
    .await;
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.map_gathering_node VALUES ('/Game/Maps/L', 'Node_1', 'Toplama_Patates_Lv1_2_C',              0, 0, 0, 0, 0, 0, 3005, 1000, 13, '/Game/C/Harvesting.Harvesting', 1, 2, 0, 10, true, 60, 1, 10, 0, 0, 0, 0, 0, 0)"
        )
        .await,
        None
    );
    // one career asset per profession
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.profession VALUES ('/Game/C/Alchemy2.Alchemy2', 8, 0)"
        )
        .await
        .as_deref(),
        Some(UNIQUE)
    );
    // a recipe names its career; a tool row needs its node
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.crafting_recipe VALUES ('/Game/R/A.A', 1, true, 8, '/Game/C/Missing.Missing', 0, 1, 1, 0,              false, 0, 0, 0, 0, 0, false, 0, NULL)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.map_gathering_node_drop VALUES ('/Game/Maps/L', 'Node_1', 0, 0, NULL, 0, 0, 0, 0)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
}
