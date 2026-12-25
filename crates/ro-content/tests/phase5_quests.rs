//! The quest loader (Phase 5 Task 2) against a migrated test database with hand-written rows: what
//! the queries read, what stops the boot, and the server's own table `content.quest_offer_switch`
//! (migration content 0200). `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_content::quest::{
    EquipmentRequirement, KillTarget, Limits, QuestProblem, RewardClass, RewardItem,
    SkillQuestCost, SlotTeleport,
};
use ro_content::{
    CharacterClass, ContentError, Expiration, MagicId, Nation, PlayerClass, load_content,
};
use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_protocol::enums::{EPremiumType, EQuestAreaType, ItemFlag};
use ro_util::{Exp, Gold, ItemId, NpcId, QuestHash, QuestId, ZoneId};
use sqlx::AssertSqlSafe;

const BUILD: &str = "2026-12-04";
const DORION: ZoneId = ZoneId(7000);
const GIVER: NpcId = NpcId(7114);
const POTION: ItemId = ItemId(389_020_000);

/// A database with the build row, one potion and three monster templates.
async fn empty() -> TestDb {
    let db = TestDb::pooled().await;
    let pool = db.pool();
    exec(
        pool,
        &format!(
            "INSERT INTO content.build_info VALUES (1, '{BUILD}'); {}",
            ro_content::test_support::NO_PREMIUM_OVERRIDES
        ),
    )
    .await;
    insert(pool, "item", &[("item_id", "389020000")]).await;
    for npc in ["70033", "70034", "7114"] {
        insert(pool, "npc_template", &[("npc_id", npc)]).await;
    }
    db
}

async fn exec(pool: &PgPool, sql: &str) {
    sqlx::raw_sql(AssertSqlSafe(sql.to_owned()))
        .execute(pool)
        .await
        .unwrap_or_else(|e| panic!("{sql}: {e}"));
}

/// Inserts one row into `content.<table>`: every NOT NULL column without a default that `set` does not
/// name gets 0, '' or false; `set` holds `(column, SQL literal)` and may name nullable columns too.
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
    let mut names: Vec<String> = Vec::new();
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

/// The registry row and the quest row of quest `id` at `/Game/MMO/Quests/Dorion/Quest<id>`, with the
/// hash `1000 + id`; `set` as in [`insert`].
async fn quest(pool: &PgPool, id: i32, set: &[(&str, &str)]) {
    let number = id.to_string();
    let hash = (1000 + id).to_string();
    let path = format!("'/Game/MMO/Quests/Dorion/Quest{id}.Quest{id}'");
    let mapped = [
        ("quest_id", number.as_str()),
        ("quest_path", path.as_str()),
        ("quest_hash", hash.as_str()),
    ];
    insert(pool, "quest_map", &mapped).await;
    let mut row = vec![
        ("quest_id", number.as_str()),
        ("quest_hash", hash.as_str()),
        ("quest_system_type", "1"),
    ];
    row.extend_from_slice(set);
    insert(pool, "quest", &row).await;
}

async fn kill_task(pool: &PgPool, id: i32, target: &str) {
    let number = id.to_string();
    let row = [
        ("quest_id", number.as_str()),
        ("character_to_kill_id", target),
        ("number_of_kills", "5"),
    ];
    insert(pool, "quest_kill_task", &row).await;
}

#[tokio::test]
async fn every_column_of_a_quest_arrives_with_its_meaning() {
    let db = empty().await;
    let pool = db.pool();
    quest(pool, 1, &[]).await;
    kill_task(pool, 1, "70033").await;
    quest(
        pool,
        2,
        &[
            ("name", "'Bael Hunt'"),
            ("minimum_level", "74"),
            ("maximum_level", "76"),
            ("maximum_gear_score", "900"),
            ("minimum_monthly_battle_points", "5000000000"),
            ("repeat_hours", "9"),
            ("experience", "100"),
            ("experience_with_premium", "150"),
            ("gold", "7"),
            ("battle_point", "8"),
            ("lock_quest_id", "1"),
            ("quest_nation", "2"),
            ("regional_limit", "1"),
            ("quest_expiration_minute", "240"),
            ("is_repeatable_quest", "true"),
            ("is_auto_complete_quest", "true"),
            ("is_teleportable_slot_quest", "true"),
            ("slot_teleport_item_id", "389020000"),
            ("slot_teleport_add_cooldown", "30"),
            ("friend_quest_hash", "-1406204906"),
        ],
    )
    .await;
    for (task, target, second, kills) in [("0", "70033", "70034", "20"), ("1", "1", "0", "3")] {
        let row = [
            ("quest_id", "2"),
            ("task_number", task),
            ("character_to_kill_id", target),
            ("secondary_alternative_character_to_kill_id", second),
            ("number_of_kills", kills),
            // The client never asks for the class counts (0x14573D370).
            ("number_of_kills_rogue_class_assassin", "16"),
        ];
        insert(pool, "quest_kill_task", &row).await;
    }
    for (slot, name) in [("1", "'Bael_2'"), ("0", "'Bael_1'")] {
        let row = [
            ("quest_id", "2"),
            ("slot_number", slot),
            ("slot_name", name),
        ];
        insert(pool, "quest_kill_task_slot", &row).await;
    }
    for (number, class, amount, expiration) in [("0", "1", "2", "1440"), ("1", "0", "1", "0")] {
        let row = [
            ("quest_id", "2"),
            ("reward_number", number),
            ("item_id", "389020000"),
            ("amount", amount),
            ("player_class_type", class),
            ("give_flag", "10"),
            ("expiration_time", expiration),
        ];
        insert(pool, "quest_reward_item", &row).await;
    }
    for premium in ["5", "3"] {
        let row = [("quest_id", "2"), ("premium_type", premium)];
        insert(pool, "quest_required_premium", &row).await;
    }
    let row = [("quest_id", "2"), ("zone_id", "5000")];
    insert(pool, "quest_required_zone", &row).await;
    let row = [
        ("quest_id", "2"),
        ("equipment_slot", "21"),
        ("item_id", "389020000"),
    ];
    insert(pool, "quest_required_equipment", &row).await;
    exec(
        pool,
        "INSERT INTO content.quest_map_former_path VALUES \
         ('/Game/MMO/Quests/Old/Bael.Bael', 2, '2026-01-01'); \
         INSERT INTO content.quest_disabled_hash VALUES (1001); \
         INSERT INTO content.quest_reset_hash VALUES (1002)",
    )
    .await;

    let c = load_content(pool).await.unwrap();
    assert_eq!(c.counts().quests, 2);
    let q = c.quests.quest(QuestId(2)).unwrap();
    assert_eq!(q.key.as_str(), "Dorion/Quest2");
    assert_eq!(q.name, "Bael Hunt");
    assert_eq!((q.hash, q.nation), (QuestHash(1002), Nation::Elmorad));
    assert_eq!(q.friend_hash, Some(QuestHash(-1_406_204_906)));
    let previous = q.previous.unwrap();
    assert_eq!(
        (previous.quest, previous.hash),
        (QuestId(1), Some(QuestHash(1001)))
    );
    let limits = &q.conditions;
    assert_eq!(limits.level, Limits::from_stored(74, 76));
    assert!(!limits.level.allow(73) && limits.level.allow(74));
    assert!(limits.level.allow(76) && !limits.level.allow(77));
    assert_eq!(limits.gear_score.minimum, None);
    assert!(limits.gear_score.allow(0) && !limits.gear_score.allow(901));
    assert_eq!(limits.monthly_battle_points.minimum, Some(5_000_000_000));
    assert_eq!(limits.area, EQuestAreaType::EnemyPlayerKillArea);
    assert_eq!(limits.zones, [ZoneId(5000)]);
    assert_eq!(
        limits.premiums,
        [EPremiumType::FarmPremium, EPremiumType::BattlePremium]
    );
    assert_eq!(
        limits.equipment,
        [EquipmentRequirement {
            any_of: vec![(21, POTION)]
        }]
    );
    assert_eq!((q.repeat_hours, q.expiration_minutes), (Some(9), Some(240)));
    assert!(q.is_repeatable && q.is_auto_complete);
    assert_eq!(
        q.slot_teleport,
        Some(SlotTeleport {
            price: Gold(0),
            item: Some(POTION),
            cooldown_seconds: 30
        })
    );
    let tasks: Vec<_> = q.tasks.kill_tasks().map(|(_, task)| task).collect();
    assert_eq!(
        tasks[0].targets,
        [70033, 70034].map(|npc| KillTarget::Monster(NpcId(npc)))
    );
    assert_eq!((tasks[0].kills, tasks[1].kills), (20, 3));
    assert_eq!(tasks[0].slot_names, ["Bael_1", "Bael_2"]);
    assert_eq!(tasks[1].targets, [KillTarget::LunaskarPlayer]);
    assert_eq!(tasks.len(), 2);
    let rewards = &q.rewards;
    assert_eq!(rewards.experience_for(false), Exp(100));
    assert_eq!(rewards.experience_for(true), Exp(150));
    assert_eq!((rewards.gold, rewards.battle_points), (Gold(7), 8));
    assert!(!rewards.gives_all_items);
    assert_eq!(rewards.items.len(), 2);
    assert_eq!(
        rewards.items[0],
        RewardItem {
            item: POTION,
            amount: 2,
            duration: None,
            class: RewardClass::Family(CharacterClass::Warrior),
            flag: ItemFlag::ItemFlagNotTrademerchant,
            expiration: Expiration::Minutes(1440),
        }
    );
    assert_eq!(rewards.items[1].class, RewardClass::All);
    // A quest of zeros has no limit, no repetition and no teleport.
    let plain = c.quests.quest(QuestId(1)).unwrap();
    assert_eq!((plain.repeat_hours, plain.expiration_minutes), (None, None));
    assert_eq!((plain.slot_teleport, plain.friend_hash), (None, None));
    assert!(plain.conditions.level.allow(1) && plain.conditions.level.allow(85));

    assert_eq!(
        c.quests.by_path("/Game/MMO/Quests/Old/Bael.Bael"),
        Some(QuestId(2))
    );
    assert!(c.quests.is_disabled_hash(QuestHash(1001)));
    assert!(!c.quests.is_disabled_hash(QuestHash(1002)));
    assert_eq!(
        c.quests.reset_hashes().collect::<Vec<_>>(),
        [QuestHash(1002)]
    );
}

/// One boot names every broken quest, not only the first.
#[tokio::test]
async fn broken_quests_stop_the_boot_with_their_numbers_and_reasons() {
    let db = empty().await;
    let pool = db.pool();
    quest(pool, 1, &[]).await;
    quest(pool, 2, &[]).await;
    kill_task(pool, 2, "900554").await;
    quest(pool, 3, &[]).await;
    kill_task(pool, 3, "70033").await;
    let bring = [
        ("quest_id", "3"),
        ("item_id", "389020000"),
        ("amount_to_bring", "1"),
    ];
    insert(pool, "quest_bring_task", &bring).await;
    quest(pool, 4, &[]).await;
    let bring = [
        ("quest_id", "4"),
        ("item_id", "5"),
        ("amount_to_bring", "1"),
    ];
    insert(pool, "quest_bring_task", &bring).await;
    quest(pool, 5, &[]).await;
    kill_task(pool, 5, "70033").await;

    let err = load_content(pool).await.unwrap_err();
    let ContentError::Quests(broken) = &err else {
        panic!("{err}");
    };
    let found: Vec<(i32, &str, QuestProblem)> = broken
        .0
        .iter()
        .map(|b| (b.quest.0, b.key.as_str(), b.problem.clone()))
        .collect();
    assert_eq!(
        found,
        [
            (1, "Dorion/Quest1", QuestProblem::NoTask),
            (
                2,
                "Dorion/Quest2",
                QuestProblem::UnknownMonster {
                    task: 0,
                    npc: NpcId(900_554)
                }
            ),
            (3, "Dorion/Quest3", QuestProblem::KillAndBring),
            (
                4,
                "Dorion/Quest4",
                QuestProblem::UnknownBringItem {
                    task: 0,
                    item: ItemId(5)
                }
            ),
        ]
    );
}

#[tokio::test]
async fn a_path_that_gives_no_key_and_a_reward_gap_are_refused() {
    let db = empty().await;
    let pool = db.pool();
    quest(pool, 1, &[]).await;
    kill_task(pool, 1, "70033").await;
    exec(
        pool,
        "UPDATE content.quest_map SET quest_path = '/Game/MMO/Quests/Dorion/A.B'",
    )
    .await;
    let reward = [
        ("quest_id", "1"),
        ("reward_number", "1"),
        ("item_id", "389020000"),
        ("amount", "1"),
    ];
    insert(pool, "quest_reward_item", &reward).await;
    let err = load_content(pool).await.unwrap_err();
    assert_eq!(
        err.to_string(),
        "content.quest: \
         quest 1 (/Game/MMO/Quests/Dorion/A.B): its path \"/Game/MMO/Quests/Dorion/A.B\" gives no key; \
         quest 1 (/Game/MMO/Quests/Dorion/A.B): its reward numbers are [1], not 0, 1, 2 …"
    );
}

/// K219 (3), migration content 0200: the row works on a loaded quest, and the table refuses rows that
/// could never work.
#[tokio::test]
async fn a_switch_row_offers_a_quest_without_a_registration() {
    let db = empty().await;
    let pool = db.pool();
    for id in [1, 2] {
        quest(pool, id, &[]).await;
        kill_task(pool, id, "70033").await;
    }
    exec(
        pool,
        "INSERT INTO content.quest_registration VALUES (11, '0', 7000, 7114, 0, 1, 2, 1)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.quests.offered_by(GIVER, DORION), [QuestId(2)]);

    // A new row is off until somebody says otherwise.
    exec(
        pool,
        "INSERT INTO content.quest_offer_switch (quest_id, quest_type, npc_id, zone_base_id) \
         VALUES (1, 1, 7114, 7000), (2, 1, 7114, 7000)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.quests.offered_by(GIVER, DORION), []);
    exec(
        pool,
        "UPDATE content.quest_offer_switch SET is_offered = true WHERE quest_id = 1",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    assert_eq!(c.quests.offered_by(GIVER, DORION), [QuestId(1)]);

    for (values, constraint) in [
        ("(1, 1, 0, 7000)", "quest_offer_switch_npc_id_check"),
        ("(1, 2, -1, 7000)", "quest_offer_switch_npc_id_check"),
        ("(1, 10, 7114, 0)", "quest_offer_switch_npc_id_check"),
        ("(1, 12, 0, 0)", "quest_offer_switch_quest_type_check"),
        (
            "(1, 1, 7114, 7001)",
            "quest_offer_switch_zone_base_id_check",
        ),
        (
            "(1, 1, 7114, -1000)",
            "quest_offer_switch_zone_base_id_check",
        ),
        ("(99, 1, 7114, 7000)", "quest_offer_switch_quest_id_fkey"),
        ("(1, 1, 7114, 7000)", "quest_offer_switch_pkey"),
    ] {
        let sql = format!(
            "INSERT INTO content.quest_offer_switch (quest_id, quest_type, npc_id, zone_base_id) VALUES {values}"
        );
        let err = sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap_err();
        let refused = err.as_database_error().and_then(|e| e.constraint());
        assert_eq!(refused, Some(constraint), "{values}: {err}");
    }
}

/// K228 (3), migration content 0201: a rule changed against the data, never without a reason.
#[tokio::test]
async fn an_override_row_changes_the_repetition_of_a_loaded_quest() {
    let db = empty().await;
    let pool = db.pool();
    for id in [1, 2] {
        quest(pool, id, &[("repeat_hours", "1")]).await;
        kill_task(pool, id, "70033").await;
    }
    exec(
        pool,
        "INSERT INTO content.quest_rule_override (quest_id, repeat_hours, reason) \
         VALUES (1, 168, 'weekly by its title'), (2, NULL, 'as the data')",
    )
    .await;
    // The wheel row of the other table has no NPC.
    exec(
        pool,
        "INSERT INTO content.quest_offer_switch VALUES (1, 10, 0, 0, true)",
    )
    .await;
    let c = load_content(pool).await.unwrap();
    let hours = |id: i32| c.quests.quest(QuestId(id)).unwrap().repeat_hours;
    assert_eq!((hours(1), hours(2)), (Some(168), Some(1)));
    assert_eq!(c.quests.wheel(false), [QuestId(1)]);

    exec(pool, "DELETE FROM content.quest_rule_override").await;
    for (values, constraint) in [
        ("(1, 0, 'x')", "quest_rule_override_repeat_hours_check"),
        ("(1, 24, '')", "quest_rule_override_reason_check"),
        ("(99, 24, 'x')", "quest_rule_override_quest_id_fkey"),
    ] {
        let sql = format!(
            "INSERT INTO content.quest_rule_override (quest_id, repeat_hours, reason) VALUES {values}"
        );
        let err = sqlx::raw_sql(AssertSqlSafe(sql))
            .execute(pool)
            .await
            .unwrap_err();
        let refused = err.as_database_error().and_then(|e| e.constraint());
        assert_eq!(refused, Some(constraint), "{values}: {err}");
    }
}

#[tokio::test]
async fn a_skill_quest_has_two_ways_to_pay() {
    let db = empty().await;
    let pool = db.pool();
    let magic = [("magic_id", "30156912"), ("target_type", "1")];
    insert(pool, "magic", &magic).await;
    let row = [
        ("magic_id", "30156912"),
        ("asset_path", "'/Game/MMO/Quests/Skill/A.A'"),
        ("quest_nation", "1"),
        ("quest_class_player", "106"),
        ("quest_player_level", "80"),
        ("gold_cost", "1000000"),
    ];
    insert(pool, "skill_quest", &row).await;

    let err = load_content(pool).await.unwrap_err();
    assert!(
        matches!(
            err,
            ContentError::NoChildRows {
                table: "skill_quest_cost_item",
                parent: "skill_quest"
            }
        ),
        "{err}"
    );
    for (group, amount) in [("1", "15"), ("2", "1")] {
        let row = [
            ("magic_id", "30156912"),
            ("item_group", group),
            ("item_id", "389020000"),
            ("amount", amount),
        ];
        insert(pool, "skill_quest_cost_item", &row).await;
    }
    let c = load_content(pool).await.unwrap();
    let skill = c.quests.skill_quest(MagicId(30_156_912)).unwrap();
    assert_eq!(
        c.quests.skill_quest_by_path("/Game/MMO/Quests/Skill/A.A"),
        Some(skill)
    );
    assert_eq!(
        (skill.nation, skill.class, skill.minimum_level),
        (Nation::Karus, PlayerClass::Warlord, 80)
    );
    let cost = |gold: i64, amount: u32| SkillQuestCost {
        gold: Gold(gold),
        items: vec![(POTION, amount)],
    };
    assert_eq!(skill.primary, cost(1_000_000, 15));
    assert_eq!(skill.secondary, cost(0, 1));
}
