//! The castle's owner and tax balance in the database (Phase 7 Task 23b;
//! `docs/data/tables/event_state.md`): the balance changes only by relative writes that name the owner, so
//! no write brings back gold that was taken and nobody but the owner takes any.
//!
//! Rollback-mode database (`TestDb::tx`); the test with two connections leases a pool database.
//! `RO_TEST_DB_URL` is mandatory (db category, never skipped).
#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    reason = "test code"
)]

use jiff::Timestamp;
use ro_db::test_support::TestDb;
use ro_db::{
    CastleState, EventRunId, EventStateKey, EventStateRepo, OwnerChange, PgPool, RunMemory,
    TaxDeposit, withdraw_tax,
};
use ro_util::{ClanId, EventId, Gold, ZoneId};

/// A zone and an event no import has.
const CASTLE: EventStateKey = EventStateKey {
    event: EventId(-9101),
    zone: Some(ZoneId(-9101)),
    channel_number: 0,
};
/// The same event when it runs on the whole server (K289: no zone).
const EVERYWHERE: EventStateKey = EventStateKey {
    zone: None,
    ..CASTLE
};
const OWNER: ClanId = ClanId(11);
const RIVAL: ClanId = ClanId(12);
const WAITING: i16 = 1;

fn at(seconds: i64) -> Timestamp {
    Timestamp::from_second(1_765_000_000 + seconds).unwrap()
}

/// A castle without an owner and with an empty balance.
async fn castle(pool: &PgPool) -> EventStateRepo {
    let statements = [
        format!(
            "INSERT INTO content.zone_definition VALUES ({}, 'z', 'z', 0, NULL, NULL, 0, 0, 0, 1, \
             100, 0, 0, 0, 0, false, false, false, false, 0, false, false, false, false, false, \
             false, false, false, false, false, false, false, NULL, 100, NULL, 0, 0, 'guessed', \
             'test') ON CONFLICT DO NOTHING",
            CASTLE.zone.map_or(0, |zone| zone.0)
        ),
        format!(
            "INSERT INTO content.event_definition (event_id, code, name, module, room_type, run_mode, \
             priority, exclusive_group, rule_override, configuration, configuration_version, row_status, \
             row_basis) VALUES ({}, 'test_castle', 'Test', 'castle_war', 1, 'instance', 0, NULL, '{{}}', \
             '{{}}', 1, 'guessed', 'test') ON CONFLICT DO NOTHING",
            CASTLE.event.0
        ),
    ];
    for sql in statements {
        sqlx::raw_sql(sqlx::AssertSqlSafe(sql.clone()))
            .execute(pool)
            .await
            .unwrap_or_else(|e| panic!("{sql}: {e}"));
    }
    let repo = EventStateRepo::new(pool.clone());
    repo.create_missing(CASTLE, WAITING, at(0)).await.unwrap();
    repo
}

async fn owned(pool: &PgPool) -> EventStateRepo {
    let repo = castle(pool).await;
    assert!(change(&repo, None, Some(OWNER)).await);
    repo
}

async fn change(repo: &EventStateRepo, from: Option<ClanId>, to: Option<ClanId>) -> bool {
    let change = OwnerChange {
        from,
        to,
        alliance: None,
    };
    repo.change_owner(CASTLE, &change, at(1)).await.unwrap()
}

/// The weeks the helpers assign, one more each time: every [`collect`] is followed by its own weekly assignment.
static WEEK: std::sync::atomic::AtomicI64 = std::sync::atomic::AtomicI64::new(1);

/// A collection and the weekly assignment after it (K409 (7)): the balance then; `None` = nothing was collected.
async fn collect(repo: &EventStateRepo, owner: ClanId, gold: i64, cap: Option<i64>) -> Option<i64> {
    share(repo, owner, gold, cap).await?;
    let week = WEEK.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let balance = repo
        .assign_tax(CASTLE, week, cap.map(Gold), at(2))
        .await
        .unwrap();
    Some(balance.expect("a new week is assigned").0)
}

/// A collection alone: the share not yet assigned then.
async fn share(repo: &EventStateRepo, owner: ClanId, gold: i64, cap: Option<i64>) -> Option<i64> {
    let deposit = TaxDeposit {
        owner,
        gold: Gold(gold),
        cap: cap.map(Gold),
    };
    repo.collect_tax(CASTLE, &deposit, at(2))
        .await
        .unwrap()
        .map(|pending| pending.0)
}

/// A withdrawal in a transaction of its own.
async fn withdraw(pool: &PgPool, clan: ClanId, gold: i64) -> Option<i64> {
    let mut tx = pool.begin().await.unwrap();
    let left = withdraw_tax(&mut tx, CASTLE, clan, Gold(gold), at(3))
        .await
        .unwrap();
    tx.commit().await.unwrap();
    left.map(|left| left.0)
}

async fn balance(repo: &EventStateRepo) -> i64 {
    repo.castle(CASTLE).await.unwrap().unwrap().balance.0
}

#[tokio::test]
async fn a_castle_begins_without_an_owner_and_keeps_its_row() {
    let db = TestDb::tx().await;
    let repo = castle(db.pool()).await;
    assert_eq!(
        repo.castle(CASTLE).await.unwrap(),
        Some(CastleState {
            owner: None,
            alliance: None,
            balance: Gold(0),
        })
    );
    assert!(change(&repo, None, Some(OWNER)).await);
    assert_eq!(collect(&repo, OWNER, 70, None).await, Some(70));
    // The next boot asks for the row again: owner and gold stay.
    repo.create_missing(CASTLE, WAITING, at(9)).await.unwrap();
    assert_eq!(
        repo.castle(CASTLE).await.unwrap(),
        Some(CastleState {
            owner: Some(OWNER),
            alliance: None,
            balance: Gold(70),
        })
    );
}

/// K409 (7), PN 10.0.6: the share is assigned to the balance once a week: a second assignment of the same week moves
/// nothing, the next week moves what came since; balance and share never pass the cap together.
#[tokio::test]
async fn the_share_reaches_the_balance_once_a_week() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    const MONDAY: i64 = 1_797_800_400;
    const NEXT_MONDAY: i64 = MONDAY + 7 * 24 * 3600;
    let cap = Some(Gold(1000));
    assert_eq!(share(&repo, OWNER, 600, Some(1000)).await, Some(600));
    assert_eq!(balance(&repo).await, 0, "not assigned yet");
    assert_eq!(
        repo.assign_tax(CASTLE, MONDAY, cap, at(3)).await.unwrap(),
        Some(Gold(600))
    );
    assert_eq!(share(&repo, OWNER, 300, Some(1000)).await, Some(300));
    assert_eq!(
        repo.assign_tax(CASTLE, MONDAY, cap, at(4)).await.unwrap(),
        None,
        "the week is assigned already"
    );
    assert_eq!(
        repo.assign_tax(CASTLE, MONDAY - 1, cap, at(4))
            .await
            .unwrap(),
        None,
        "an older week neither"
    );
    assert_eq!(balance(&repo).await, 600);
    // 600 assigned and 300 waiting: only 100 more fit under the cap.
    assert_eq!(share(&repo, OWNER, 500, Some(1000)).await, Some(400));
    assert_eq!(
        repo.assign_tax(CASTLE, NEXT_MONDAY, cap, at(5))
            .await
            .unwrap(),
        Some(Gold(1000))
    );
    assert_eq!(
        share(&repo, OWNER, 1, Some(1000)).await,
        Some(0),
        "at the cap"
    );
}

#[tokio::test]
async fn no_owner_collects_nothing() {
    let db = TestDb::tx().await;
    let repo = castle(db.pool()).await;
    assert_eq!(collect(&repo, OWNER, 100, None).await, None);
    assert_eq!(balance(&repo).await, 0);
}

#[tokio::test]
async fn flush_after_a_withdrawal_does_not_restore_the_balance() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    assert_eq!(collect(&repo, OWNER, 1000, None).await, Some(1000));
    assert_eq!(withdraw(db.pool(), OWNER, 900).await, Some(100));
    assert_eq!(collect(&repo, OWNER, 5, None).await, Some(105));
    assert_eq!(balance(&repo).await, 105);
}

#[tokio::test]
async fn a_withdrawal_takes_what_there_is_and_no_more() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    collect(&repo, OWNER, 100, None).await;
    assert_eq!(withdraw(db.pool(), OWNER, 101).await, None);
    assert_eq!(withdraw(db.pool(), OWNER, 0).await, None);
    assert_eq!(withdraw(db.pool(), OWNER, -50).await, None);
    assert_eq!(
        balance(&repo).await,
        100,
        "a refusal takes and adds nothing"
    );
    assert_eq!(withdraw(db.pool(), OWNER, 100).await, Some(0));
    assert_eq!(withdraw(db.pool(), OWNER, 1).await, None);
}

/// The leader's transaction is rolled back: the balance is whole again.
#[tokio::test]
async fn a_withdrawal_that_is_rolled_back_took_nothing() {
    let db = TestDb::pooled().await;
    let repo = owned(db.pool()).await;
    collect(&repo, OWNER, 100, None).await;
    let mut tx = db.pool().begin().await.unwrap();
    let left = withdraw_tax(&mut tx, CASTLE, OWNER, Gold(60), at(3)).await;
    assert_eq!(left.unwrap(), Some(Gold(40)));
    tx.rollback().await.unwrap();
    assert_eq!(balance(&repo).await, 100);
}

#[tokio::test]
async fn former_owner_cannot_withdraw() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    collect(&repo, OWNER, 100, None).await;
    assert!(change(&repo, Some(OWNER), Some(RIVAL)).await);
    assert_eq!(withdraw(db.pool(), OWNER, 1).await, None);
    // A write of the director that was under way for the former owner comes too late.
    assert_eq!(collect(&repo, OWNER, 10, None).await, None);
    // The gold stayed with the castle: the new owner takes it (K299 (2)).
    assert_eq!(withdraw(db.pool(), RIVAL, 100).await, Some(0));
}

#[tokio::test]
async fn an_owner_changes_only_from_the_owner_the_caller_knows() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    assert!(!change(&repo, None, Some(RIVAL)).await);
    assert!(!change(&repo, Some(RIVAL), None).await);
    assert_eq!(
        repo.castle(CASTLE).await.unwrap().unwrap().owner,
        Some(OWNER)
    );
    assert!(change(&repo, Some(OWNER), None).await);
    assert_eq!(repo.castle(CASTLE).await.unwrap().unwrap().owner, None);
}

#[tokio::test]
async fn balance_stops_at_the_cap() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    assert_eq!(collect(&repo, OWNER, 80, Some(100)).await, Some(80));
    assert_eq!(collect(&repo, OWNER, 80, Some(100)).await, Some(100));
    assert_eq!(collect(&repo, OWNER, 80, Some(100)).await, Some(100));
    // A cap that was lowered takes nothing away.
    assert_eq!(collect(&repo, OWNER, 80, Some(50)).await, Some(100));
    // Without a cap the column's own range is the end, not an error.
    assert_eq!(collect(&repo, OWNER, i64::MAX, None).await, Some(i64::MAX));
    // A broken amount takes nothing.
    assert_eq!(collect(&repo, OWNER, -5, None).await, Some(i64::MAX));
}

/// The second withdrawal waits for the first one's row lock and then sees what it left.
#[tokio::test]
async fn two_withdrawals_never_exceed_the_balance() {
    let db = TestDb::pooled().await;
    let repo = owned(db.pool()).await;
    collect(&repo, OWNER, 100, None).await;
    let mut first = db.pool().begin().await.unwrap();
    assert_eq!(
        withdraw_tax(&mut first, CASTLE, OWNER, Gold(60), at(3))
            .await
            .unwrap(),
        Some(Gold(40))
    );
    let pool = db.pool().clone();
    let second = tokio::spawn(async move { withdraw(&pool, OWNER, 60).await });
    // The director adds while the first one is open; it waits as well.
    let director = repo.clone();
    let added = tokio::spawn(async move { collect(&director, OWNER, 5, None).await });
    first.commit().await.unwrap();
    assert_eq!(second.await.unwrap(), None);
    assert_eq!(added.await.unwrap(), Some(45));
    assert_eq!(balance(&repo).await, 45);
}

/// What a run keeps over a restart belongs to that run alone, and the castle's owner and balance beside it
/// stay as they are.
#[tokio::test]
async fn run_values_survive_a_restart_of_an_attached_event() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    let (run, next) = (EventRunId(41), EventRunId(42));
    assert_eq!(
        repo.run_memory(CASTLE, run).await.unwrap(),
        RunMemory::default()
    );
    let mut memory = RunMemory {
        stage: Some(2),
        values: [("gifts".to_owned(), 7), ("wave".to_owned(), -3)].into(),
    };
    repo.keep_run_memory(CASTLE, run, WAITING, &memory, at(1))
        .await
        .unwrap();
    assert_eq!(repo.run_memory(CASTLE, run).await.unwrap(), memory);
    memory = RunMemory {
        stage: None,
        values: [("gifts".to_owned(), 8)].into(),
    };
    repo.keep_run_memory(CASTLE, run, WAITING, &memory, at(2))
        .await
        .unwrap();
    assert_eq!(repo.run_memory(CASTLE, run).await.unwrap(), memory);
    assert_eq!(
        repo.run_memory(CASTLE, next).await.unwrap(),
        RunMemory::default()
    );
    let castle = repo.castle(CASTLE).await.unwrap().unwrap();
    assert_eq!((castle.owner, castle.balance), (Some(OWNER), Gold(0)));
}

/// P9-281, K289: an event of the whole server keeps its run's memory over a restart in the row without a zone,
/// apart from the row of the same event in a zone.
#[tokio::test]
async fn a_whole_server_event_keeps_its_memory_over_a_restart() {
    let db = TestDb::tx().await;
    let repo = owned(db.pool()).await;
    let run = EventRunId(51);
    let everywhere = RunMemory {
        stage: Some(1),
        values: [("bells".to_owned(), 3)].into(),
    };
    repo.keep_run_memory(EVERYWHERE, run, WAITING, &everywhere, at(1))
        .await
        .unwrap();
    assert_eq!(repo.run_memory(EVERYWHERE, run).await.unwrap(), everywhere);
    // The zone's row of the same event knows nothing of it, and a second write takes the same row.
    assert_eq!(
        repo.run_memory(CASTLE, run).await.unwrap(),
        RunMemory::default()
    );
    let later = RunMemory {
        stage: Some(2),
        values: [("bells".to_owned(), 4)].into(),
    };
    repo.keep_run_memory(EVERYWHERE, run, WAITING, &later, at(2))
        .await
        .unwrap();
    assert_eq!(repo.run_memory(EVERYWHERE, run).await.unwrap(), later);
    let rows: i64 = sqlx::query_scalar(
        "SELECT count(*) FROM game.event_state WHERE event_id = $1 AND zone_id IS NULL",
    )
    .bind(EVERYWHERE.event.0)
    .fetch_one(db.pool())
    .await
    .unwrap();
    assert_eq!(rows, 1);
}
