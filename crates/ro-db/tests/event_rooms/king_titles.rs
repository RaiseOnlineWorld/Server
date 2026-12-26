//! The holders of the king's titles (`game.king_title_holder`, Phase 7 Task 26): one holder per title, one
//! title per character, and what a deletion, a change of nation and the end of a reign leave.

use ro_db::{KingNote, KingTitleHolder, KingTitleRepo};
use ro_util::CharacterId;

use crate::{KARUS, World, at, world};

const ELMORAD: i32 = 2;
const KING: i16 = 1;
const QUEEN: i16 = 2;
const SCHOLAR: i16 = 15;

const fn holder(title: i16, character: CharacterId) -> KingTitleHolder {
    KingTitleHolder {
        nation: KARUS,
        title,
        character,
    }
}

fn repo(w: &World) -> KingTitleRepo {
    KingTitleRepo::new(w.db.pool().clone())
}

async fn set(w: &World, character: CharacterId, change: &str) {
    // runtime: test support (K81)
    sqlx::query(sqlx::AssertSqlSafe(format!(
        "UPDATE game.character SET {change} WHERE character_id = $1"
    )))
    .bind(character.0)
    .execute(w.db.pool())
    .await
    .unwrap();
}

#[tokio::test]
async fn one_title_has_one_holder() {
    let w = world().await;
    let titles = repo(&w);
    let (king, a, b) = (
        w.character("King", 0).await,
        w.character("First", 0).await,
        w.character("Second", 0).await,
    );
    assert!(
        titles
            .assign(holder(KING, king), None, at(0))
            .await
            .unwrap()
    );
    let queen = holder(QUEEN, a);
    assert!(titles.assign(queen, Some(king), at(1)).await.unwrap());
    // Taken, and a second title for one character.
    for refused in [holder(QUEEN, b), holder(SCHOLAR, a)] {
        assert!(!titles.assign(refused, Some(king), at(2)).await.unwrap());
    }
    // The other nation's title is not for this character.
    let foreign = KingTitleHolder {
        nation: ELMORAD,
        ..holder(SCHOLAR, b)
    };
    assert!(!titles.assign(foreign, None, at(2)).await.unwrap());
    assert_eq!(titles.holders().await.unwrap(), [holder(KING, king), queen]);
    // Only the holder's own title is taken, once.
    assert!(!titles.take(holder(QUEEN, b)).await.unwrap());
    assert!(titles.take(queen).await.unwrap());
    assert!(!titles.take(queen).await.unwrap());
    assert!(
        titles
            .assign(holder(QUEEN, b), Some(king), at(3))
            .await
            .unwrap()
    );
}

#[tokio::test]
async fn a_holder_that_is_gone_frees_its_title() {
    let w = world().await;
    let titles = repo(&w);
    let (deleted, moved, next) = (
        w.character("Deleted", 0).await,
        w.character("Moved", 0).await,
        w.character("Next", 0).await,
    );
    assert!(
        titles
            .assign(holder(QUEEN, deleted), None, at(0))
            .await
            .unwrap()
    );
    assert!(
        titles
            .assign(holder(SCHOLAR, moved), None, at(0))
            .await
            .unwrap()
    );
    set(&w, deleted, "deleted_at = now()").await;
    // One nation per account: the account and its character change it together, in one transaction (both keys
    // are deferrable), with a start row of the class in the other nation.
    let change = format!(
        "CREATE TEMPORARY TABLE other_nation AS SELECT * FROM content.class_start WHERE nation = 1; \
         UPDATE other_nation SET nation = 2; \
         INSERT INTO content.class_start SELECT * FROM other_nation ON CONFLICT DO NOTHING; \
         DROP TABLE other_nation; \
         SET CONSTRAINTS ALL DEFERRED; \
         UPDATE game.account SET nation = 2 WHERE account_id = \
             (SELECT account_id FROM game.character WHERE character_id = {0}); \
         UPDATE game.character SET nation = 2 WHERE character_id = {0};",
        moved.0
    );
    sqlx::raw_sql(sqlx::AssertSqlSafe(change))
        .execute(w.db.pool())
        .await
        .unwrap();
    assert_eq!(titles.holders().await.unwrap(), []);
    assert!(
        titles
            .assign(holder(QUEEN, next), None, at(1))
            .await
            .unwrap()
    );
    // The one that changed its nation may be given a title there.
    let there = KingTitleHolder {
        nation: ELMORAD,
        ..holder(SCHOLAR, moved)
    };
    assert!(titles.assign(there, None, at(1)).await.unwrap());
}

#[tokio::test]
async fn titles_end_with_the_reign() {
    let w = world().await;
    let titles = repo(&w);
    let (old, queen, new) = (
        w.character("Old", 0).await,
        w.character("Queen", 0).await,
        w.character("New", 0).await,
    );
    assert!(titles.assign(holder(KING, old), None, at(0)).await.unwrap());
    assert!(
        titles
            .assign(holder(QUEEN, queen), Some(old), at(0))
            .await
            .unwrap()
    );
    let mut tx = w.db.pool().begin().await.unwrap();
    KingTitleRepo::crown(&mut tx, KARUS, Some(new), at(10))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(titles.holders().await.unwrap(), [holder(KING, new)]);
    // Nobody was elected.
    let mut tx = w.db.pool().begin().await.unwrap();
    KingTitleRepo::crown(&mut tx, KARUS, None, at(20))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(titles.holders().await.unwrap(), []);
}

/// K325, K331: the king writes a note of his own on his row; only he, only on the king's title, 1 to 255 characters;
/// the next reign starts without it.
#[tokio::test]
async fn the_king_writes_his_own_note_until_the_next_reign() {
    let w = world().await;
    let titles = repo(&w);
    let (king, queen, next) = (
        w.character("King", 0).await,
        w.character("Queen", 0).await,
        w.character("Next", 0).await,
    );
    assert!(
        titles
            .assign(holder(KING, king), None, at(0))
            .await
            .unwrap()
    );
    assert!(
        titles
            .assign(holder(QUEEN, queen), Some(king), at(0))
            .await
            .unwrap()
    );
    assert_eq!(titles.notes().await.unwrap(), []);
    assert!(
        titles
            .set_note(KARUS, king, Some("For the realm"), at(1))
            .await
            .unwrap()
    );
    let written = KingNote {
        nation: KARUS,
        king,
        note: "For the realm".to_owned(),
    };
    assert_eq!(
        titles.notes().await.unwrap(),
        std::slice::from_ref(&written)
    );
    // Not the king (the queen), not the other nation: nothing is written.
    assert!(
        !titles
            .set_note(KARUS, queen, Some("Mine"), at(2))
            .await
            .unwrap()
    );
    assert!(
        !titles
            .set_note(ELMORAD, king, Some("Mine"), at(2))
            .await
            .unwrap()
    );
    // The table refuses an empty note and one of 256 characters. Each in a savepoint of its own: a refused
    // statement would end the test's own transaction (`TestDb::tx`).
    for refused in [String::new(), "x".repeat(256)] {
        let mut tx = w.db.pool().begin().await.unwrap();
        let outcome = sqlx::query(
            "UPDATE game.king_title_holder SET note = $1 WHERE nation = $2 AND character_id = $3",
        )
        .bind(&refused)
        .bind(KARUS)
        .bind(king.0)
        .execute(&mut *tx)
        .await;
        assert!(outcome.is_err(), "{} characters", refused.chars().count());
        tx.rollback().await.unwrap();
    }
    assert_eq!(titles.notes().await.unwrap(), [written]);
    // Taken away, written again, then the next reign.
    assert!(titles.set_note(KARUS, king, None, at(4)).await.unwrap());
    assert_eq!(titles.notes().await.unwrap(), []);
    assert!(
        titles
            .set_note(KARUS, king, Some("Again"), at(5))
            .await
            .unwrap()
    );
    let mut tx = w.db.pool().begin().await.unwrap();
    KingTitleRepo::crown(&mut tx, KARUS, Some(next), at(10))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    assert_eq!(titles.notes().await.unwrap(), []);
}

/// The winner is deleted between the count and the crown: the throne stays empty, and the old titles fall all the same.
#[tokio::test]
async fn a_deleted_winner_is_not_crowned() {
    let w = world().await;
    let titles = repo(&w);
    let (old, gone) = (w.character("Old", 0).await, w.character("Gone", 0).await);
    assert!(titles.assign(holder(KING, old), None, at(0)).await.unwrap());
    set(&w, gone, "deleted_at = now()").await;
    let mut tx = w.db.pool().begin().await.unwrap();
    KingTitleRepo::crown(&mut tx, KARUS, Some(gone), at(10))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    let rows: i64 = sqlx::query_scalar("SELECT count(*) FROM game.king_title_holder")
        .fetch_one(w.db.pool())
        .await
        .unwrap();
    assert_eq!(rows, 0);
}
