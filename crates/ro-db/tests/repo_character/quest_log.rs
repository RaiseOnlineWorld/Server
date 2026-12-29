//! K388 (P9-356): the quest log keeps an accept and an abandon as they were written, refuses an event outside the
//! client's two and an abandon with an NPC, and its purge removes only the rows older than the period through
//! `game.purge_quest_log`, refusing a period under one day.

use super::*;
use ro_db::{PgQuestLog, QuestLogRow};

const QUEST: i32 = 1_001;
const NPC: i32 = 14_031;
const ZONE: i32 = 21;

async fn with_character() -> (TestDb, CharacterId) {
    let db = TestDb::tx().await;
    seed(&db).await;
    let owner = account(&db, "QuestLogOwner").await;
    let character = PgCharacterRepo::new(db.pool().clone())
        .create(&new_character(owner.id, "QuestLogHero", KARUS))
        .await
        .unwrap()
        .id;
    (db, character)
}

fn row(character: CharacterId, second: i64, event: i16, npc: Option<i32>) -> QuestLogRow {
    QuestLogRow {
        at: jiff::Timestamp::from_second(second).unwrap(),
        character,
        quest: QUEST,
        event,
        npc,
        zone: ZONE,
    }
}

#[tokio::test]
async fn an_accept_and_an_abandon_are_kept_as_written() {
    let (db, character) = with_character().await;
    let log = PgQuestLog::new(db.pool().clone());
    let accepted = row(character, 1_000, 1, Some(NPC));
    let abandoned = row(character, 2_000, 2, None);
    log.record(&accepted).await.unwrap();
    log.record(&abandoned).await.unwrap();
    assert_eq!(log.rows_of(character).await.unwrap(), [accepted, abandoned]);
}

/// Each refusal in a database of its own: a refused statement ends the test's transaction.
#[tokio::test]
async fn an_unknown_event_and_an_abandon_with_an_npc_are_refused() {
    for (event, npc) in [(0, None), (3, None), (2, Some(NPC))] {
        let (db, character) = with_character().await;
        let log = PgQuestLog::new(db.pool().clone());
        assert!(
            log.record(&row(character, 1_000, event, npc))
                .await
                .is_err(),
            "event {event}, npc {npc:?}"
        );
    }
    // Vacuum guard: an accept without an NPC (a quest item, a script) is a row.
    let (db, character) = with_character().await;
    let log = PgQuestLog::new(db.pool().clone());
    log.record(&row(character, 1_000, 1, None)).await.unwrap();
    assert_eq!(log.rows_of(character).await.unwrap().len(), 1);
}

/// Rows `days_ago` days old (and a minute, so the bound is not on a row).
async fn aged(db: &TestDb, character: CharacterId, days: &[i32]) {
    for days_ago in days {
        sqlx::query(
            "INSERT INTO game.quest_log (occurred_at, character_id, quest_id, event, zone_id)
             VALUES (now() - make_interval(days => $2, mins => 1), $1, 1001, 2, 21)",
        )
        .bind(character.0)
        .bind(*days_ago)
        .execute(db.pool())
        .await
        .unwrap();
    }
}

#[tokio::test]
async fn the_purge_removes_only_the_rows_past_the_period() {
    let (db, character) = with_character().await;
    aged(&db, character, &[120, 91, 90, 89, 0]).await;
    let log = PgQuestLog::new(db.pool().clone());
    // Vacuum guard: all five are there.
    assert_eq!(log.rows_of(character).await.unwrap().len(), 5);
    // Batches of one: three full ones and an empty one end the purge.
    assert_eq!(log.purge_in_batches(90, 1).await.unwrap(), 3);
    assert_eq!(log.rows_of(character).await.unwrap().len(), 2);
    assert_eq!(
        log.purge(90).await.unwrap(),
        0,
        "nothing more is old enough"
    );
}

#[tokio::test]
async fn a_period_under_one_day_and_a_bad_batch_are_refused() {
    for (keep_days, batch) in [(0, 10), (90, 0), (90, 100_001)] {
        let (db, character) = with_character().await;
        aged(&db, character, &[120]).await;
        let log = PgQuestLog::new(db.pool().clone());
        assert!(
            log.purge_in_batches(keep_days, batch).await.is_err(),
            "{keep_days} days, batch {batch}"
        );
    }
}
