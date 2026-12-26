//! The operator's local event values in the database (Phase 7 Task 3, K220 (4)). `RO_TEST_DB_URL` is
//! mandatory.
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use ro_db::PgPool;
use ro_db::test_support::TestDb;
use ro_import::local_values::{
    EventValues, LocalValues, LocalValuesError, TitleBonusValues, TitleValues, apply_local_values,
    read_local_values,
};
use sqlx::AssertSqlSafe;

async fn text(pool: &PgPool, sql: &str) -> String {
    sqlx::query_scalar(AssertSqlSafe(sql.to_owned()))
        .fetch_one(pool)
        .await
        .unwrap()
}

/// Two events; the first is `observed`, so that a changed status shows.
async fn events() -> TestDb {
    let db = TestDb::pooled().await;
    sqlx::raw_sql(
        "INSERT INTO content.event_definition (event_id, code, name, module, run_mode, duration_minutes, priority, \
         rule_override, configuration, configuration_version, row_status, row_basis) VALUES \
         (-1, 'cave', 'Cave', 'dungeon', 'instance', 30, 0, '{}', \
          '{\"entry\": {\"daily\": 1}, \"minimum_players\": 1}', 1, 'observed', 'seen'), \
         (-2, 'other', 'Other', 'dungeon', 'instance', 30, 0, '{}', '{}', 1, 'observed', 'seen')",
    )
    .execute(db.pool())
    .await
    .unwrap();
    db
}

const ALL: &str =
    "SELECT string_agg(t::text, '|' ORDER BY event_id) FROM content.event_definition t";

fn values(code: &str) -> EventValues {
    EventValues {
        code: code.to_owned(),
        minimum_level: None,
        maximum_level: None,
        minimum_battle_point: None,
        duration_minutes: None,
        preparation_minutes: None,
        winning_score: None,
        configuration: None,
    }
}

#[tokio::test]
async fn without_the_folder_nothing_changes() {
    let db = events().await;
    let before = text(db.pool(), ALL).await;
    let values = read_local_values(None).unwrap();
    assert_eq!(apply_local_values(db.pool(), &values).await.unwrap(), 0);
    assert_eq!(text(db.pool(), ALL).await, before);
}

#[tokio::test]
async fn a_local_value_is_marked_guessed() {
    let db = events().await;
    let file = LocalValues {
        events: vec![EventValues {
            duration_minutes: Some(45),
            configuration: Some(r#"{"entry": {"daily": 2}}"#.to_owned()),
            ..values("cave")
        }],
        ..LocalValues::default()
    };
    let row = "SELECT concat_ws(' ', duration_minutes, configuration::text, row_status, row_basis) \
               FROM content.event_definition WHERE code = ";
    let expected = r#"45 {"entry": {"daily": 2}, "minimum_players": 1} guessed seen; values of the operator's local file (guessed)"#;
    // twice: the second run changes nothing more
    for _ in 0..2 {
        assert_eq!(apply_local_values(db.pool(), &file).await.unwrap(), 1);
        assert_eq!(text(db.pool(), &format!("{row}'cave'")).await, expected);
    }
    assert_eq!(
        text(db.pool(), &format!("{row}'other'")).await,
        "30 {} observed seen"
    );
}

#[tokio::test]
async fn an_unknown_event_leaves_every_event_as_it_was() {
    let db = events().await;
    let before = text(db.pool(), ALL).await;
    let file = LocalValues {
        events: vec![
            EventValues {
                duration_minutes: Some(45),
                ..values("cave")
            },
            values("nowhere"),
        ],
        ..LocalValues::default()
    };
    let error = apply_local_values(db.pool(), &file).await.unwrap_err();
    assert!(
        matches!(&error, LocalValuesError::UnknownEvent(code) if code == "nowhere"),
        "{error}"
    );
    assert_eq!(text(db.pool(), ALL).await, before);
}

/// A title of the king is replaced whole: a value that is gone from the file is gone from the table. An
/// unknown title writes nothing.
#[tokio::test]
async fn the_kings_titles_come_from_the_file() {
    const TITLES: &str = "SELECT concat_ws(' ', \
             (SELECT concat_ws('/', required_class, required_gender) FROM content.king_title \
              WHERE title_id = 5), \
             (SELECT string_agg(concat_ws('/', bonus_type, value, is_percent), ',' ORDER BY bonus_type) \
              FROM content.king_title_bonus WHERE title_id = 5))";
    let db = TestDb::pooled().await;
    let bonus = |bonus_type, value| TitleBonusValues {
        bonus_type,
        value,
        is_percent: false,
    };
    let file = |title_id, bonuses| LocalValues {
        king_titles: vec![TitleValues {
            title_id,
            required_class: Some(1),
            required_gender: None,
            bonuses,
        }],
        ..LocalValues::default()
    };
    let first = file(5, vec![bonus(7, 11), bonus(9, 12)]);
    assert_eq!(apply_local_values(db.pool(), &first).await.unwrap(), 1);
    assert_eq!(text(db.pool(), TITLES).await, "1 7/11/f,9/12/f");
    let second = file(5, vec![bonus(7, 13)]);
    assert_eq!(apply_local_values(db.pool(), &second).await.unwrap(), 1);
    assert_eq!(text(db.pool(), TITLES).await, "1 7/13/f");
    let unknown = file(17, vec![bonus(7, 1)]);
    assert!(matches!(
        apply_local_values(db.pool(), &unknown).await.unwrap_err(),
        LocalValuesError::UnknownTitle(17)
    ));
    assert_eq!(text(db.pool(), TITLES).await, "1 7/13/f");
}
