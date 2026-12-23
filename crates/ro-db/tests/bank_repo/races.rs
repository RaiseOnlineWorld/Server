//! Two characters of one account at one bank. World never lets both play; should it ever fail, the
//! account's row lock and the conditional writes are what is left.

use std::time::Duration;

use sqlx::{Postgres, Transaction};
use tokio::task::JoinHandle;

use super::*;

/// How many transactions of each character race.
pub(super) const RACERS: usize = 6;

/// Runs `txns` at the same time on connections of their own; (committed, refused as a conflict).
async fn race(pool: &PgPool, txns: Vec<ItemTxnRecord>) -> (usize, usize) {
    let mut tasks = Vec::with_capacity(txns.len());
    for txn in txns {
        let repo = PgItemRepo::new(pool.clone());
        tasks.push(tokio::spawn(async move { repo.apply_txn(&txn).await }));
    }
    let (mut committed, mut refused) = (0, 0);
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => committed += 1,
            Err(ItemRepoError::Conflict(_)) => refused += 1,
            Err(other) => panic!("unexpected error: {other:?}"),
        }
    }
    (committed, refused)
}

/// Two characters of one account never are in the game together (World). Should they ever be, the
/// account's row lock and the conditional writes let one of them take a bank item, once.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_characters_of_an_account_never_take_the_same_item() {
    let (db, items, characters, cast) = pg().await;
    let (a, b) = (cast.first.id, cast.second.id);
    items
        .apply_txn(&txn(
            a,
            vec![ItemOpRecord::Create {
                at: bank(0),
                item: item(21, SWORD, 1),
            }],
        ))
        .await
        .unwrap();
    let take = |who, slot| txn(who, vec![moved(21, bank(0), inventory(slot))]);
    let txns = (0..i32::try_from(RACERS).unwrap())
        .flat_map(|slot| [take(a, slot), take(b, slot)])
        .collect();
    assert_eq!(race(db.pool(), txns).await, (1, 2 * RACERS - 1));
    let held = [a, b].map(|who| entry(&characters, who));
    let [first, second] = held;
    let (first, second) = (first.await.2, second.await.2);
    assert_eq!(first.len() + second.len(), 1, "{first:?} {second:?}");
}

/// The same for the bank's gold: three withdrawals of 30 fit into 100, whoever asks.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_characters_of_an_account_never_take_the_same_gold() {
    let (db, items, characters, cast) = pg().await;
    let (a, b) = (cast.first.id, cast.second.id);
    items.apply_txn(&bank_gold(a, -100)).await.unwrap();
    let txns = (0..RACERS)
        .flat_map(|_| [bank_gold(a, 30), bank_gold(b, 30)])
        .collect();
    assert_eq!(race(db.pool(), txns).await, (3, 2 * RACERS - 3));
    let (first, left, _) = entry(&characters, a).await;
    let (second, _, _) = entry(&characters, b).await;
    assert_eq!(left, 10);
    assert_eq!(first + second + left, 200, "no gold made, none lost");
}

/// Starts `txn` on a connection of its own and returns once it waits for a lock that `holder` has, or
/// once it ended without waiting.
async fn blocked_by(
    holder: &mut Transaction<'static, Postgres>,
    pool: &PgPool,
    txn: ItemTxnRecord,
) -> JoinHandle<Result<(), ItemRepoError>> {
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut **holder)
        .await
        .unwrap();
    let repo = PgItemRepo::new(pool.clone());
    let task = tokio::spawn(async move { repo.apply_txn(&txn).await });
    let waits = async {
        while !task.is_finished() {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))",
            )
            .bind(pid)
            .fetch_one(pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(Duration::from_secs(30), waits)
        .await
        .expect("the transaction neither waits nor ends");
    task
}

/// A stack of 10 potions (serial 31) and a sword (32) in the bank, 20 potions (33) with the second
/// character.
async fn stocked(items: &PgItemRepo, cast: &Cast) {
    let put = |at, item| ItemOpRecord::Create { at, item };
    for (who, ops) in [
        (
            cast.first.id,
            vec![
                put(bank(0), item(31, POTION, 10)),
                put(bank(1), item(32, SWORD, 1)),
            ],
        ),
        (
            cast.second.id,
            vec![put(inventory(0), item(33, POTION, 20))],
        ),
    ] {
        items.apply_txn(&txn(who, ops)).await.unwrap();
    }
}

/// The withdrawal of the whole bank stack onto the second character's own.
fn take_all(cast: &Cast) -> ItemTxnRecord {
    txn(
        cast.second.id,
        vec![
            ItemOpRecord::SetAmount {
                at: inventory(0),
                serial: 33,
                from: 20,
                to: 30,
            },
            ItemOpRecord::Delete {
                at: bank(0),
                serial: 31,
                amount: 10,
            },
        ],
    )
}

/// The first barrier: a transaction that names a bank slot waits for the account's row before it reads
/// anything of the bank. A withdrawal and a swap write nothing that needs that row, so only the lock
/// makes them wait (a deposit would wait through its foreign key, gold through its `UPDATE`).
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_withdrawal_and_a_swap_wait_for_the_account_row() {
    let (db, items, characters, cast) = pg().await;
    stocked(&items, &cast).await;
    let swap = txn(
        cast.second.id,
        vec![ItemOpRecord::Swap {
            a: (bank(0), 31),
            b: (bank(1), 32),
        }],
    );
    let swapped = [(33, 2, 0, 20), (32, 5, 0, 1), (31, 5, 1, 10)];
    let withdraw = txn(cast.second.id, vec![moved(32, bank(0), inventory(1))]);
    let withdrawn = [(33, 2, 0, 20), (32, 2, 1, 1), (31, 5, 1, 10)];
    for (name, change, expected) in [("swap", swap, swapped), ("withdrawal", withdraw, withdrawn)] {
        let before = entry(&characters, cast.second.id).await;
        let mut holder = db.pool().begin().await.unwrap();
        let held = sqlx::query(
            "SELECT 1 FROM game.account a JOIN game.character c USING (account_id) \
             WHERE c.character_id = $1 FOR UPDATE OF a",
        )
        .bind(cast.first.id.0)
        .execute(&mut *holder)
        .await
        .unwrap();
        assert_eq!(held.rows_affected(), 1, "vacuum guard");
        let task = blocked_by(&mut holder, db.pool(), change).await;
        assert!(!task.is_finished(), "the {name} did not wait");
        assert_eq!(entry(&characters, cast.second.id).await, before, "{name}");
        holder.commit().await.unwrap();
        task.await.unwrap().unwrap();
        assert_eq!(
            entry(&characters, cast.second.id).await.2,
            expected,
            "{name}"
        );
    }
}

/// The second barrier: a stack that grew while its removal waited for the row is not removed. The
/// writer here does not take the account's lock, as if the first barrier were gone.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_stack_that_grew_under_its_removal_is_kept() {
    let (db, items, characters, cast) = pg().await;
    stocked(&items, &cast).await;
    let mut holder = db.pool().begin().await.unwrap();
    let grown = sqlx::query("UPDATE game.item_instance SET amount = 15 WHERE item_serial = 31")
        .execute(&mut *holder)
        .await
        .unwrap();
    assert_eq!(grown.rows_affected(), 1, "vacuum guard");
    let task = blocked_by(&mut holder, db.pool(), take_all(&cast)).await;
    assert!(!task.is_finished(), "vacuum guard: the removal waits");
    holder.commit().await.unwrap();
    conflict(task.await.unwrap());
    assert_eq!(
        entry(&characters, cast.second.id).await.2,
        [(33, 2, 0, 20), (31, 5, 0, 15), (32, 5, 1, 1)],
        "no piece is lost"
    );
}
