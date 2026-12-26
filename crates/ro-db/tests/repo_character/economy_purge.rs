//! K276 (3): the economy log keeps its rows `keep_days` days; `PgEconomyLog::purge` removes the older
//! ones in batches through `game.purge_economy_log`, and refuses a period under one day.

use super::*;
use ro_db::PgEconomyLog;

/// One gold row of `character`, `days_ago` days old (and a minute, so the bound is not on the row).
async fn gold_row(db: &TestDb, character: CharacterId, days_ago: i32) {
    sqlx::query(
        "INSERT INTO game.economy_log (occurred_at, character_id, kind, reason, gold_delta)
         VALUES (now() - make_interval(days => $2, mins => 1), $1, 2, 1000, 5)",
    )
    .bind(character.0)
    .bind(days_ago)
    .execute(db.pool())
    .await
    .unwrap();
}

async fn ages(db: &TestDb, character: CharacterId) -> Vec<i32> {
    sqlx::query_scalar(
        "SELECT extract(day FROM now() - occurred_at)::int FROM game.economy_log
         WHERE character_id = $1 ORDER BY log_id",
    )
    .bind(character.0)
    .fetch_all(db.pool())
    .await
    .unwrap()
}

/// A database of its own (rollback mode: no other test's rows), with five rows of one character.
async fn with_rows() -> (TestDb, CharacterId) {
    let db = TestDb::tx().await;
    seed(&db).await;
    let owner = account(&db, "PurgeOwner").await;
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&new_character(owner.id, "PurgeHero", KARUS))
        .await
        .unwrap()
        .id;
    for days in [45, 31, 30, 29, 0] {
        gold_row(&db, character, days).await;
    }
    (db, character)
}

#[tokio::test]
async fn the_rows_older_than_the_period_go_and_the_others_stay() {
    let (db, character) = with_rows().await;
    // Vacuum guard: all five are there.
    assert_eq!(ages(&db, character).await, [45, 31, 30, 29, 0]);
    let log = PgEconomyLog::new(db.pool().clone());
    assert_eq!(log.purge(30).await.unwrap(), 3);
    assert_eq!(ages(&db, character).await, [29, 0]);
    assert_eq!(
        log.purge(30).await.unwrap(),
        0,
        "nothing more is old enough"
    );
    assert_eq!(ages(&db, character).await, [29, 0]);
}

#[tokio::test]
async fn the_purge_goes_batch_after_batch() {
    let (db, character) = with_rows().await;
    let log = PgEconomyLog::new(db.pool().clone());
    // Batches of one: three full ones and an empty one end the purge.
    assert_eq!(log.purge_in_batches(30, 1).await.unwrap(), 3);
    assert_eq!(ages(&db, character).await, [29, 0]);
}

/// Each refusal in a database of its own: a refused statement ends the test's transaction.
#[tokio::test]
async fn a_period_under_one_day_and_a_bad_batch_are_refused() {
    for (keep_days, batch) in [(0, 10), (30, 0), (30, 100_001)] {
        let (db, _) = with_rows().await;
        let log = PgEconomyLog::new(db.pool().clone());
        assert!(
            log.purge_in_batches(keep_days, batch).await.is_err(),
            "{keep_days} days, batch {batch}"
        );
    }
    // Vacuum guard: one day is a period, and a batch of 100,000 is one.
    let (db, character) = with_rows().await;
    let log = PgEconomyLog::new(db.pool().clone());
    assert_eq!(log.purge_in_batches(1, 100_000).await.unwrap(), 4);
    assert_eq!(ages(&db, character).await, [0]);
}
