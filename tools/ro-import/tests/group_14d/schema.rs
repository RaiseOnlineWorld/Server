//! The migrations of group 14d (`archive/content/0005_quests.sql`, `archive/game/0004_quests.sql`) against the mappings
//! and the table documents (section 3): columns, comments, keys, checks and indexes, and the refusals of
//! the constraints that hold the game rules. Each test has its own database.

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::mapping::{Column, ValueSource};

use super::common::{add_owners, exec, texts, violated};
use super::{GROUP, mapping};

/// Table comments (N-24).
const TABLE_COMMENTS: [(&str, &str); 23] = [
    (
        "content.quest_map",
        "server: new; our quest number and its Rise identities (K50), written only by the registry step",
    ),
    (
        "content.quest_map_former_path",
        "server: new; paths of quests before a declared move (K50), written only by the registry step",
    ),
    ("content.quest", "Rise: asset class Quest"),
    ("content.quest_registration", "Rise: QUEST_MANAGER"),
    (
        "content.quest_kill_task",
        "Rise: Quest.KillTasks (QuestTaskKill)",
    ),
    (
        "content.quest_kill_task_slot",
        "Rise: QuestTaskKill.SlotName",
    ),
    (
        "content.quest_bring_task",
        "Rise: Quest.BringTasks (QuestTaskBring)",
    ),
    (
        "content.quest_bring_task_slot",
        "Rise: QuestTaskBring.SlotName",
    ),
    (
        "content.quest_reward_item",
        "Rise: Quest.RewardsItemList (QuestRewardsItem)",
    ),
    (
        "content.quest_required_equipment",
        "Rise: Quest.NeedEquipments (QuestNeedEquipments)",
    ),
    ("content.quest_required_premium", "Rise: Quest.NeedPremiums"),
    ("content.quest_required_zone", "Rise: Quest.NeedZones"),
    ("content.skill_quest", "Rise: asset class SkillQuest"),
    (
        "content.skill_quest_cost_item",
        "Rise: SkillQuest.RewardItem, SkillQuest.SecondaryRewardItem",
    ),
    ("game.quest_progress", "Rise: SDK QuestDb"),
    (
        "game.character_skill_quest",
        "Rise: SDK PlayerControllerNative.SkillQuestDb",
    ),
    ("game.player_event_timing", "Rise: SDK PLAYER_EVENT_TIMING"),
    (
        "game.character_quest_reset",
        "server: new; last daily quest reset of a character (EQuestDailyResetType Character)",
    ),
    (
        "game.account_quest_reset",
        "server: new; last daily quest reset of an account (EQuestDailyResetType Account)",
    ),
    (
        "content.quest_reset_hash",
        "Rise: console commands quest.addresetquesthash, quest.clearresetquesthash, quest.dumpresetquesthash; no rows (K27)",
    ),
    (
        "content.quest_disabled_hash",
        "Rise: client list of disabled quest hashes (0x14C33F8E8); no rows (K27)",
    ),
    (
        "content.quest_offer_switch",
        "server: switches a quest on or off at an NPC or on the wheel, over content.quest_registration; never changed by the import",
    ),
    (
        "content.quest_rule_override",
        "server: rules of a quest changed against content.quest, with the reason; never changed by the import",
    ),
];

/// Source keys the extractor writes itself: list positions and the way of paying. No Rise column.
const WRITTEN_BY_THE_EXTRACTOR: [&str; 6] = [
    "task_number",
    "slot_number",
    "reward_number",
    "requirement_number",
    "item_number",
    "item_group",
];

/// The comment N-24 asks for: the original name or `server: new`, then unit and enum.
fn expected_comment(column: &Column) -> String {
    let original = match &column.value {
        ValueSource::Key { name, .. } if !WRITTEN_BY_THE_EXTRACTOR.contains(&name.as_str()) => {
            Some(name.clone())
        }
        ValueSource::NotImported { original } => original.clone(),
        ValueSource::Key { .. } => None,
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
    // vacuum guard: 8 + 3 + 43 + 8 + 18 + 4 + 5 + 4 + 9 + 4 + 2 + 2 + 7 + 5 + 16 + 4 + 6 + 2 + 2 + 1 + 1 + 6 + 3
    assert_eq!(columns, 163);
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
async fn keys_checks_and_indexes_are_as_the_table_documents_say() {
    let db = TestDb::tx().await;
    let pool = db.pool();
    let fk = |name: &str, columns: &str, target: &str| {
        format!("{name} FOREIGN KEY ({columns}) REFERENCES {target} {R}")
    };
    let expected: Vec<(&str, Vec<String>)> = vec![
        ("content.quest_map", vec![
            "quest_map_pkey PRIMARY KEY (quest_id)".to_owned(),
            "quest_map_quest_path_key UNIQUE (quest_path)".to_owned(),
        ]),
        ("content.quest_map_former_path", vec![
            "quest_map_former_path_pkey PRIMARY KEY (quest_path, replaced_in_build)".to_owned(),
            fk("quest_map_former_path_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
        ]),
        ("content.quest", vec![
            fk("quest_lock_quest_id_fkey", "lock_quest_id", "content.quest_map(quest_id)"),
            "quest_pkey PRIMARY KEY (quest_id)".to_owned(),
            fk("quest_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
        ]),
        ("content.quest_registration", vec![
            "quest_registration_pkey PRIMARY KEY (quest_registration_id)".to_owned(),
            fk("quest_registration_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
        ]),
        ("content.quest_kill_task", vec![
            "quest_kill_task_pkey PRIMARY KEY (quest_id, task_number)".to_owned(),
            fk("quest_kill_task_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.quest_kill_task_slot", vec![
            "quest_kill_task_slot_pkey PRIMARY KEY (quest_id, task_number, slot_number)".to_owned(),
            fk("quest_kill_task_slot_quest_id_fkey", "quest_id, task_number", "content.quest_kill_task(quest_id, task_number)"),
        ]),
        ("content.quest_bring_task", vec![
            "quest_bring_task_pkey PRIMARY KEY (quest_id, task_number)".to_owned(),
            fk("quest_bring_task_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.quest_bring_task_slot", vec![
            "quest_bring_task_slot_pkey PRIMARY KEY (quest_id, task_number, slot_number)".to_owned(),
            fk("quest_bring_task_slot_quest_id_fkey", "quest_id, task_number", "content.quest_bring_task(quest_id, task_number)"),
        ]),
        ("content.quest_reward_item", vec![
            fk("quest_reward_item_item_id_fkey", "item_id", "content.item(item_id)"),
            "quest_reward_item_pkey PRIMARY KEY (quest_id, reward_number)".to_owned(),
            fk("quest_reward_item_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.quest_required_equipment", vec![
            fk("quest_required_equipment_item_id_fkey", "item_id", "content.item(item_id)"),
            "quest_required_equipment_pkey PRIMARY KEY (quest_id, requirement_number, equipment_slot, item_id)".to_owned(),
            fk("quest_required_equipment_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.quest_required_premium", vec![
            "quest_required_premium_pkey PRIMARY KEY (quest_id, premium_type)".to_owned(),
            fk("quest_required_premium_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.quest_required_zone", vec![
            "quest_required_zone_pkey PRIMARY KEY (quest_id, zone_id)".to_owned(),
            fk("quest_required_zone_quest_id_fkey", "quest_id", "content.quest(quest_id)"),
        ]),
        ("content.skill_quest", vec![
            "skill_quest_asset_path_key UNIQUE (asset_path)".to_owned(),
            fk("skill_quest_magic_id_fkey", "magic_id", "content.magic(magic_id)"),
            "skill_quest_pkey PRIMARY KEY (magic_id)".to_owned(),
        ]),
        ("content.skill_quest_cost_item", vec![
            fk("skill_quest_cost_item_item_id_fkey", "item_id", "content.item(item_id)"),
            fk("skill_quest_cost_item_magic_id_fkey", "magic_id", "content.skill_quest(magic_id)"),
            "skill_quest_cost_item_pkey PRIMARY KEY (magic_id, item_group, item_number)".to_owned(),
        ]),
        ("content.quest_reset_hash", vec!["quest_reset_hash_pkey PRIMARY KEY (quest_hash)".to_owned()]),
        ("content.quest_disabled_hash", vec!["quest_disabled_hash_pkey PRIMARY KEY (quest_hash)".to_owned()]),
        // migration content 0200 (Phase 5 Task 2)
        ("content.quest_offer_switch", vec![
            "quest_offer_switch_npc_id_check CHECK (((npc_id >= 0) AND ((npc_id = 0) = (quest_type >= 10))))".to_owned(),
            "quest_offer_switch_pkey PRIMARY KEY (quest_id, quest_type, npc_id, zone_base_id)".to_owned(),
            fk("quest_offer_switch_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
            "quest_offer_switch_quest_type_check CHECK ((quest_type = ANY (ARRAY[1, 2, 10, 11])))".to_owned(),
            "quest_offer_switch_zone_base_id_check CHECK (((zone_base_id >= 0) AND ((zone_base_id % 1000) = 0)))".to_owned(),
        ]),
        // migration content 0201 (Phase 5 Task 2)
        ("content.quest_rule_override", vec![
            "quest_rule_override_pkey PRIMARY KEY (quest_id)".to_owned(),
            fk("quest_rule_override_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
            "quest_rule_override_reason_check CHECK ((reason <> ''::text))".to_owned(),
            "quest_rule_override_repeat_hours_check CHECK ((repeat_hours > 0))".to_owned(),
        ]),
        // the keys to game.character and game.account come with the cross-group migration (game 0010, P64)
        ("game.quest_progress", vec![
            fk("quest_progress_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "quest_progress_count_check CHECK ((count >= 0))".to_owned(),
            "quest_progress_owed_battle_points_check CHECK ((owed_battle_points >= 0))".to_owned(),
            "quest_progress_owed_experience_check CHECK ((owed_experience >= 0))".to_owned(),
            "quest_progress_pkey PRIMARY KEY (character_id, quest_id)".to_owned(),
            fk("quest_progress_quest_id_fkey", "quest_id", "content.quest_map(quest_id)"),
            "quest_progress_task1_check CHECK ((task1 >= 0))".to_owned(),
            "quest_progress_task2_check CHECK ((task2 >= 0))".to_owned(),
            "quest_progress_task3_check CHECK ((task3 >= 0))".to_owned(),
            "quest_progress_task4_check CHECK ((task4 >= 0))".to_owned(),
            "quest_progress_task5_check CHECK ((task5 >= 0))".to_owned(),
        ]),
        ("game.character_skill_quest", vec![
            fk("character_skill_quest_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            fk("character_skill_quest_magic_id_fkey", "magic_id", "content.skill_quest(magic_id)"),
            "character_skill_quest_pkey PRIMARY KEY (character_id, magic_id)".to_owned(),
            "character_skill_quest_unlock_source_check CHECK (((unlock_source >= 1) AND (unlock_source <= 3)))".to_owned(),
        ]),
        ("game.player_event_timing", vec![
            fk("player_event_timing_account_id_fkey", "account_id", "game.account(account_id)"),
            fk("player_event_timing_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "player_event_timing_owner_check CHECK (((character_id IS NOT NULL) OR (account_id IS NOT NULL)))".to_owned(),
            "player_event_timing_pkey PRIMARY KEY (player_event_timing_id)".to_owned(),
        ]),
        ("game.character_quest_reset", vec![
            fk("character_quest_reset_character_id_fkey", "character_id", "game.\"character\"(character_id)"),
            "character_quest_reset_pkey PRIMARY KEY (character_id)".to_owned(),
        ]),
        ("game.account_quest_reset", vec![
            fk("account_quest_reset_account_id_fkey", "account_id", "game.account(account_id)"),
            "account_quest_reset_pkey PRIMARY KEY (account_id)".to_owned(),
        ]),
    ];
    assert_eq!(expected.len(), GROUP.len());
    for (table, designed) in &expected {
        assert_eq!(&constraints(pool, table).await, designed, "{table}");
    }

    // indexes besides those of the keys (table documents, section 3; N-28)
    let extra = [
        (
            "content.quest_map",
            vec![
                "CREATE UNIQUE INDEX quest_map_lower_quest_path_key ON content.quest_map USING btree (lower(quest_path))",
                "CREATE INDEX quest_map_quest_hash_idx ON content.quest_map USING btree (quest_hash)",
            ],
        ),
        (
            "content.quest_map_former_path",
            vec![
                "CREATE INDEX quest_map_former_path_lower_quest_path_idx ON content.quest_map_former_path USING btree (lower(quest_path))",
                "CREATE INDEX quest_map_former_path_quest_id_idx ON content.quest_map_former_path USING btree (quest_id)",
            ],
        ),
        (
            "content.quest",
            vec![
                "CREATE INDEX quest_lock_quest_id_idx ON content.quest USING btree (lock_quest_id)",
                "CREATE INDEX quest_quest_hash_idx ON content.quest USING btree (quest_hash)",
            ],
        ),
        (
            "content.quest_registration",
            vec![
                "CREATE INDEX quest_registration_npc_id_idx ON content.quest_registration USING btree (npc_id)",
                "CREATE INDEX quest_registration_quest_id_idx ON content.quest_registration USING btree (quest_id)",
            ],
        ),
        (
            "content.quest_bring_task",
            vec![
                "CREATE INDEX quest_bring_task_item_id_idx ON content.quest_bring_task USING btree (item_id)",
            ],
        ),
        // covering indexes of foreign keys (content 0015, K109)
        (
            "content.quest_required_equipment",
            vec![
                "CREATE INDEX quest_required_equipment_item_id_fk_idx ON content.quest_required_equipment USING btree (item_id)",
            ],
        ),
        (
            "content.skill_quest_cost_item",
            vec![
                "CREATE INDEX skill_quest_cost_item_item_id_fk_idx ON content.skill_quest_cost_item USING btree (item_id)",
            ],
        ),
        (
            "content.quest_reward_item",
            vec![
                "CREATE INDEX quest_reward_item_item_id_idx ON content.quest_reward_item USING btree (item_id)",
            ],
        ),
        (
            "game.quest_progress",
            vec![
                "CREATE UNIQUE INDEX quest_progress_character_id_quest_hash_key ON game.quest_progress USING btree (character_id, quest_hash) WHERE (completed = 0)",
                "CREATE INDEX quest_progress_quest_id_idx ON game.quest_progress USING btree (quest_id)",
            ],
        ),
        (
            "game.character_skill_quest",
            vec![
                "CREATE INDEX character_skill_quest_magic_id_idx ON game.character_skill_quest USING btree (magic_id)",
            ],
        ),
        (
            "game.player_event_timing",
            vec![
                "CREATE INDEX player_event_timing_account_id_idx ON game.player_event_timing USING btree (account_id)",
                "CREATE INDEX player_event_timing_character_id_idx ON game.player_event_timing USING btree (character_id)",
                "CREATE UNIQUE INDEX player_event_timing_character_id_data_type_key ON game.player_event_timing USING btree (character_id, data_type) WHERE (character_id IS NOT NULL)",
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
    // vacuum guard: 15 designed with the tables, 2 covering indexes of foreign keys (K109), and the one wheel
    // record per character of game 0220 (Phase 5 Task 8, player_event_timing.md)
    assert_eq!(checked, 17 + 1);
    let identity = texts(
        pool,
        "SELECT attidentity::text FROM pg_attribute WHERE attrelid = 'game.player_event_timing'::regclass AND attname = 'player_event_timing_id'",
    )
    .await;
    // GENERATED ALWAYS AS IDENTITY: the database assigns the id
    assert_eq!(identity, ["a"]);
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
/// A value for a `GENERATED ALWAYS` identity column.
const GENERATED_ALWAYS: &str = "428C9";

fn progress(
    character: i64,
    quest: i32,
    hash: i32,
    completed: i32,
    task1: i32,
    count: i32,
) -> String {
    format!(
        "INSERT INTO game.quest_progress (character_id, quest_id, quest_hash, completed, task1, task2, task3, task4, task5, accepted_at, count) \
         VALUES ({character}, {quest}, {hash}, {completed}, {task1}, 0, 0, 0, 0, now(), {count})"
    )
}

#[tokio::test]
async fn the_game_tables_refuse_what_breaks_the_quest_rules() {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    // the owners: account 3 with characters 7, 8 and 9 (keys of the cross-group migration, P64)
    add_owners(
        pool,
        &[(3, &[(7, "Owner_7"), (8, "Owner_8"), (9, "Owner_9")])],
    )
    .await;
    exec(
        pool,
        "INSERT INTO content.quest_map (quest_id, quest_path, first_build, last_seen_build) VALUES \
         (1, '/Game/Q/A.A', 'b', 'b'), (2, '/Game/Q/A2.A2', 'b', 'b'), (3, '/Game/Q/B.B', 'b', 'b')",
    )
    .await;
    // the hash rule: one open quest per hash and character; completed rows of the same hash are fine
    assert_eq!(refusal(pool, &progress(7, 1, 100, 0, 0, 0)).await, None);
    assert_eq!(
        refusal(pool, &progress(7, 2, 100, 0, 0, 0))
            .await
            .as_deref(),
        Some(UNIQUE)
    );
    assert_eq!(refusal(pool, &progress(7, 2, 100, 1, 0, 1)).await, None);
    assert_eq!(refusal(pool, &progress(8, 2, 100, 0, 0, 0)).await, None);
    assert_eq!(
        refusal(pool, &progress(7, 1, 100, 1, 0, 1))
            .await
            .as_deref(),
        Some(UNIQUE)
    );
    // counters never negative
    assert_eq!(
        refusal(pool, &progress(9, 3, 1, 0, -1, 0)).await.as_deref(),
        Some(CHECK)
    );
    assert_eq!(
        refusal(pool, &progress(9, 3, 1, 0, 0, -1)).await.as_deref(),
        Some(CHECK)
    );
    // the quest must have a registry id, which can never be deleted while progress refers to it
    assert_eq!(
        refusal(pool, &progress(9, 99, 1, 0, 0, 0)).await.as_deref(),
        Some(FOREIGN_KEY)
    );
    assert_eq!(
        refusal(pool, "DELETE FROM content.quest_map WHERE quest_id = 1")
            .await
            .as_deref(),
        Some(RESTRICT)
    );
    // two paths that differ only in case are one asset on a case-insensitive file system
    assert_eq!(
        refusal(pool, "INSERT INTO content.quest_map (quest_id, quest_path, first_build, last_seen_build) VALUES (4, '/game/q/a.a', 'b', 'b')")
            .await
            .as_deref(),
        Some(UNIQUE)
    );
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO content.quest_map_former_path VALUES ('/Game/Q/Old.Old', 99, 'b')"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    // only skill quests unlock skills
    assert_eq!(
        refusal(
            pool,
            "INSERT INTO game.character_skill_quest (character_id, magic_id, unlock_source) VALUES (7, 30162744, 1)"
        )
        .await
        .as_deref(),
        Some(FOREIGN_KEY)
    );
    // every event timing has an owner, and its id comes from the database
    assert_eq!(
        refusal(pool, "INSERT INTO game.player_event_timing (data_type, dynamic_wheel_time, random_anti_defence_time) VALUES (1, 0, 0)")
            .await
            .as_deref(),
        Some(CHECK)
    );
    assert_eq!(
        refusal(pool, "INSERT INTO game.player_event_timing (player_event_timing_id, data_type, character_id, dynamic_wheel_time, random_anti_defence_time) VALUES (5, 1, 7, 0, 0)")
            .await
            .as_deref(),
        Some(GENERATED_ALWAYS)
    );
    // character_skill_quest_character_id_fkey (G-P0-04): content.skill_quest is empty here, so an insert
    // would meet the skill key first. One skill quest row is written with the key checks off for that
    // transaction only (its magic key is not under test); every later statement runs with the checks on.
    exec(
        pool,
        "BEGIN; SET LOCAL session_replication_role = replica;          INSERT INTO content.skill_quest VALUES (30162744, '/Game/S/Skill.Skill', 1, 1, 1, 0, 0); COMMIT;",
    )
    .await;
    assert_eq!(
        violated(
            pool,
            "INSERT INTO game.character_skill_quest (character_id, magic_id, unlock_source) VALUES (99, 30162744, 1)"
        )
        .await
        .as_deref(),
        Some("character_skill_quest_character_id_fkey")
    );
    exec(
        pool,
        "INSERT INTO game.character_skill_quest (character_id, magic_id, unlock_source) VALUES (9, 30162744, 1)",
    )
    .await;
    assert_eq!(
        violated(pool, "DELETE FROM game.character WHERE character_id = 9")
            .await
            .as_deref(),
        Some("character_skill_quest_character_id_fkey")
    );
    exec(
        pool,
        "DELETE FROM game.character_skill_quest WHERE character_id = 9;          DELETE FROM content.skill_quest WHERE magic_id = 30162744;",
    )
    .await;
    // only real characters and accounts own quest rows (game 0010, P64); character 99 and account 99 do
    // not exist.
    let owners = [
        (progress(99, 3, 1, 0, 0, 0), "quest_progress_character_id_fkey"),
        (
            "INSERT INTO game.player_event_timing (data_type, character_id, dynamic_wheel_time, random_anti_defence_time) VALUES (1, 99, 0, 0)".to_owned(),
            "player_event_timing_character_id_fkey",
        ),
        (
            "INSERT INTO game.player_event_timing (data_type, account_id, dynamic_wheel_time, random_anti_defence_time) VALUES (1, 99, 0, 0)".to_owned(),
            "player_event_timing_account_id_fkey",
        ),
        (
            "INSERT INTO game.character_quest_reset VALUES (99, now())".to_owned(),
            "character_quest_reset_character_id_fkey",
        ),
        (
            "INSERT INTO game.account_quest_reset VALUES (99, now())".to_owned(),
            "account_quest_reset_account_id_fkey",
        ),
        (
            "DELETE FROM game.character WHERE character_id = 8".to_owned(),
            "quest_progress_character_id_fkey",
        ),
    ];
    for (sql, constraint) in &owners {
        assert_eq!(
            violated(pool, sql).await.as_deref(),
            Some(*constraint),
            "{sql}"
        );
    }
    assert_eq!(
        texts(
            pool,
            "INSERT INTO game.player_event_timing (data_type, account_id, dynamic_wheel_time, random_anti_defence_time) VALUES (1, 3, 0, 0) RETURNING (player_event_timing_id > 0)::text"
        )
        .await,
        ["true"]
    );
}
