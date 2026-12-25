//! The friend repository (Phase 6 Task 3): a friendship is two rows or none. The same steps run on
//! Postgres and in memory. `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

mod social_support;

use ro_db::{FriendChange, FriendRepo, PgFriendRepo};
use ro_util::CharacterId;
use social_support::*;

async fn friends(repo: &impl FriendRepo, of: CharacterId) -> Vec<(CharacterId, String)> {
    let rows = repo.load(of).await.unwrap();
    rows.into_iter().map(|r| (r.friend, r.name)).collect()
}

async fn steps(repo: &impl FriendRepo, cast: &Cast) {
    let (a, b, c) = (cast.a.id, cast.b.id, cast.c.id);
    let add = |a, b| FriendChange::Add {
        a,
        b,
        limit: 1,
        at: at(5),
    };
    repo.commit(add(a, b)).await.unwrap();
    assert_eq!(friends(repo, a).await, [(b, "SocialB".to_owned())]);
    assert_eq!(friends(repo, b).await, [(a, "SocialA".to_owned())]);
    let row = repo.load(a).await.unwrap().remove(0);
    assert_eq!((row.level, row.zone_id, row.created_at), (1, ZONE, at(5)));
    // Twice, from either side, with itself, or into a full list: nothing changes.
    conflict(repo.commit(add(a, b)).await);
    conflict(repo.commit(add(b, a)).await);
    conflict(repo.commit(add(c, c)).await);
    conflict(repo.commit(add(c, a)).await);
    assert!(friends(repo, c).await.is_empty(), "half a friendship");
    assert_eq!(friends(repo, a).await.len(), 1);
    // A removal is mutual, and once.
    repo.commit(FriendChange::Remove { a: b, b: a })
        .await
        .unwrap();
    assert!(friends(repo, a).await.is_empty() && friends(repo, b).await.is_empty());
    conflict(repo.commit(FriendChange::Remove { a, b }).await);
}

#[tokio::test]
async fn friend_pair_is_written_or_not_at_all() {
    let world = pg().await;
    steps(&world.friends, &world.cast).await;
    // The table itself refuses one half.
    let half = sqlx::query(
        "INSERT INTO game.character_friend (character_id, friend_character_id, created_at)
         VALUES ($1, $2, now())",
    )
    .bind(world.cast.a.id.0)
    .bind(world.cast.b.id.0)
    .execute(world.db.pool())
    .await;
    let error = half.unwrap_err();
    assert_eq!(
        error.as_database_error().and_then(|e| e.constraint()),
        Some("character_friend_mirror_fkey")
    );
}

#[tokio::test]
async fn friends_in_memory_follow_the_same_steps() {
    let world = mem().await;
    steps(&world.friends, &world.cast).await;
}

/// Two friends at once into a list with one free place: one gets in.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_additions_never_overfill_a_list() {
    let world = pg().await;
    let (a, b, c) = (world.cast.a.id, world.cast.b.id, world.cast.c.id);
    let mut tasks = Vec::new();
    for other in [b, c] {
        let repo = PgFriendRepo::new(world.db.pool().clone());
        tasks.push(tokio::spawn(async move {
            repo.commit(FriendChange::Add {
                a,
                b: other,
                limit: 1,
                at: at(0),
            })
            .await
        }));
    }
    let mut added = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => added += 1,
            refused => conflict(refused),
        }
    }
    assert_eq!(added, 1);
    assert_eq!(friends(&world.friends, a).await.len(), 1);
}

/// The read after an unknown outcome sees how the running change ended.
#[tokio::test]
async fn a_settled_read_waits_for_a_change_that_still_runs() {
    let world = pg().await;
    let (a, b) = (world.cast.a.id, world.cast.b.id);
    let add = FriendChange::Add {
        a,
        b,
        limit: 5,
        at: at(0),
    };
    world.friends.commit(add).await.unwrap();
    let mut running = world.db.pool().begin().await.unwrap();
    // What a removal holds and has done before its commit.
    sqlx::query(
        "SELECT character_id FROM game.character WHERE character_id = ANY($1) FOR NO KEY UPDATE",
    )
    .bind(vec![a.0, b.0])
    .execute(&mut *running)
    .await
    .unwrap();
    sqlx::query("DELETE FROM game.character_friend")
        .execute(&mut *running)
        .await
        .unwrap();
    let repo = PgFriendRepo::new(world.db.pool().clone());
    let reading = tokio::spawn(async move { repo.load_settled(a).await });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    assert!(!reading.is_finished());
    // The plain read does not wait: it still shows the friend.
    assert_eq!(world.friends.load(a).await.unwrap().len(), 1);
    running.commit().await.unwrap();
    assert!(reading.await.unwrap().unwrap().is_empty());
}
