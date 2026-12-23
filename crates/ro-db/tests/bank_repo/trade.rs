//! Trades of two characters in the item repository (Phase 4 Task 10, `ro_db::repo::trade`): both sides or
//! nothing, on Postgres and in memory alike, and two trades or a trade and a sale never deadlock.

use std::num::NonZeroI32;

use ro_db::TradeRecord;

use super::races::*;
use super::*;

/// `EGiveItemType::Trade`, `ServerEconomyReason::TradeGiven`, `EGoldLossType::TradeGold`.
const RECEIVED: u16 = 3;
const GIVEN: u16 = 1005;
const GOLD: u16 = 1;

fn row(serial: i64, item_id: i32, amount: i32, reason: u16) -> EconomyLogEntry {
    EconomyLogEntry::Item {
        serial,
        item_id,
        amount: NonZeroI32::new(amount).unwrap(),
        reason: ReasonCode::new(reason).unwrap(),
    }
}

fn gold_row(delta: i64) -> EconomyLogEntry {
    EconomyLogEntry::Gold {
        delta: NonZeroI64::new(delta).unwrap(),
        reason: ReasonCode::new(GOLD).unwrap(),
    }
}

/// `giver`'s sword `serial` in its slot `from` goes to `taker`'s slot `to`, `gold` the other way.
fn sword_for_gold(
    giver: CharacterId,
    taker: CharacterId,
    serial: i64,
    from: i32,
    to: i32,
    gold: i64,
) -> TradeRecord {
    let side = |character, ops, log, delta: i64| ItemTxnRecord {
        gold: change(delta),
        log,
        ..txn(character, ops)
    };
    TradeRecord {
        sides: [
            side(
                giver,
                vec![ItemOpRecord::Delete {
                    at: inventory(from),
                    serial,
                    amount: 1,
                }],
                vec![row(serial, SWORD, -1, GIVEN), gold_row(gold)],
                gold,
            ),
            side(
                taker,
                vec![ItemOpRecord::Create {
                    at: inventory(to),
                    item: item(serial, SWORD, 1),
                }],
                vec![row(serial, SWORD, 1, RECEIVED), gold_row(-gold)],
                -gold,
            ),
        ],
    }
}

async fn trade_steps(items: &impl ItemRepo, characters: &impl CharacterRepo, cast: &Cast) {
    let (a, c) = (cast.first.id, cast.stranger.id);
    items
        .apply_txn(&txn(
            a,
            vec![ItemOpRecord::Create {
                at: inventory(0),
                item: item(41, SWORD, 1),
            }],
        ))
        .await
        .unwrap();
    // A sword for 30 gold: both sides, the serial kept.
    items
        .apply_trade(&sword_for_gold(a, c, 41, 0, 3, 30))
        .await
        .unwrap();
    assert_eq!(entry(characters, a).await, (130, 0, vec![]));
    assert_eq!(
        entry(characters, c).await,
        (70, 0, vec![(41, INVENTORY, 3, 1)])
    );
    // The same again: the sword is not there any more, nothing of either side is written.
    conflict(items.apply_trade(&sword_for_gold(a, c, 41, 0, 4, 30)).await);
    // Back for more gold than the giver... receiver carries: refused whole.
    conflict(
        items
            .apply_trade(&sword_for_gold(c, a, 41, 3, 0, 200))
            .await,
    );
    assert_eq!(entry(characters, a).await, (130, 0, vec![]));
    assert_eq!(
        entry(characters, c).await,
        (70, 0, vec![(41, INVENTORY, 3, 1)])
    );
    // A record whose sides do not cancel out is no trade.
    let mut made = sword_for_gold(c, a, 41, 3, 0, 10);
    made.sides[1].gold = change(-9);
    conflict(items.apply_trade(&made).await);
    // Back for 10.
    items
        .apply_trade(&sword_for_gold(c, a, 41, 3, 0, 10))
        .await
        .unwrap();
    assert_eq!(
        entry(characters, a).await,
        (120, 0, vec![(41, INVENTORY, 0, 1)])
    );
    assert_eq!(entry(characters, c).await, (80, 0, vec![]));
}

#[tokio::test]
async fn a_trade_writes_both_sides_or_nothing() {
    let (_db, items, characters, cast) = pg().await;
    trade_steps(&items, &characters, &cast).await;
}

#[tokio::test]
async fn the_memory_repository_trades_like_postgres() {
    let (characters, cast) = memory().await;
    trade_steps(&characters, &characters, &cast).await;
}

/// Two trades of the same two characters in opposite orders and the sales of both, at once on
/// connections of their own: each one waits for the other's rows and none deadlocks; every sword ends
/// with one character and no gold is made.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn two_trades_and_the_sales_of_their_characters_never_deadlock() {
    let (db, items, characters, cast) = pg().await;
    let (a, c) = (cast.first.id, cast.stranger.id);
    for (who, serial) in [(a, 51), (c, 52)] {
        items
            .apply_txn(&txn(
                who,
                vec![ItemOpRecord::Create {
                    at: inventory(0),
                    item: item(serial, SWORD, 1),
                }],
            ))
            .await
            .unwrap();
    }
    let mut tasks = Vec::new();
    for round in 0..RACERS {
        let slot = i32::try_from(round).unwrap() + 1;
        let trades = [
            sword_for_gold(a, c, 51, 0, slot, 1),
            sword_for_gold(c, a, 52, 0, slot, 1),
        ];
        for trade in trades {
            let repo = PgItemRepo::new(db.pool().clone());
            tasks.push(tokio::spawn(async move { repo.apply_trade(&trade).await }));
        }
        for who in [a, c] {
            let repo = PgItemRepo::new(db.pool().clone());
            let sale = ItemTxnRecord {
                gold: change(1),
                log: vec![gold_row(1)],
                ..txn(who, Vec::new())
            };
            tasks.push(tokio::spawn(async move { repo.apply_txn(&sale).await }));
        }
    }
    let mut committed = 0;
    for task in tasks {
        match task.await.unwrap() {
            Ok(()) => committed += 1,
            Err(ItemRepoError::Conflict(_)) => {}
            Err(other) => panic!("a deadlock or another error: {other:?}"),
        }
    }
    assert!(
        committed >= 2 * RACERS,
        "vacuum guard: the sales commit, {committed}"
    );
    let (gold_a, _, held_a) = entry(&characters, a).await;
    let (gold_c, _, held_c) = entry(&characters, c).await;
    assert_eq!(held_a.len() + held_c.len(), 2, "{held_a:?} {held_c:?}");
    assert_eq!(
        gold_a + gold_c,
        200 + 2 * i64::try_from(RACERS).unwrap(),
        "only the sales made gold"
    );
}

/// The lock order: a trade takes both characters' rows, in the order of their ids, before it touches an
/// item. While another transaction holds the second character's row, the trade waits holding the first
/// one's row only: the giver's sword is still free.
#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_trade_locks_both_characters_before_any_item() {
    let (db, items, characters, cast) = pg().await;
    let (a, c) = (cast.first.id, cast.stranger.id);
    assert!(a.0 < c.0, "vacuum guard: the giver's row comes first");
    items
        .apply_txn(&txn(
            a,
            vec![ItemOpRecord::Create {
                at: inventory(0),
                item: item(61, SWORD, 1),
            }],
        ))
        .await
        .unwrap();
    let mut holder = db.pool().begin().await.unwrap();
    let pid: i32 = sqlx::query_scalar("SELECT pg_backend_pid()")
        .fetch_one(&mut *holder)
        .await
        .unwrap();
    sqlx::query("SELECT 1 FROM game.character WHERE character_id = $1 FOR NO KEY UPDATE")
        .bind(c.0)
        .execute(&mut *holder)
        .await
        .unwrap();
    let repo = PgItemRepo::new(db.pool().clone());
    let trade = sword_for_gold(a, c, 61, 0, 2, 5);
    let task = tokio::spawn(async move { repo.apply_trade(&trade).await });
    let pool = db.pool().clone();
    let waits = async {
        while !task.is_finished() {
            let waiting: i64 = sqlx::query_scalar(
                "SELECT count(*) FROM pg_stat_activity WHERE $1 = ANY(pg_blocking_pids(pid))",
            )
            .bind(pid)
            .fetch_one(&pool)
            .await
            .unwrap();
            if waiting > 0 {
                break;
            }
            tokio::time::sleep(std::time::Duration::from_millis(5)).await;
        }
    };
    tokio::time::timeout(std::time::Duration::from_secs(30), waits)
        .await
        .expect("the trade neither waits nor ends");
    assert!(
        !task.is_finished(),
        "the trade did not wait for the second character"
    );
    let free =
        sqlx::query("SELECT 1 FROM game.item_instance WHERE item_serial = 61 FOR UPDATE NOWAIT")
            .execute(&mut *holder)
            .await;
    assert!(
        free.is_ok(),
        "the trade touched an item before it held both characters: {free:?}"
    );
    holder.rollback().await.unwrap();
    task.await.unwrap().unwrap();
    assert_eq!(entry(&characters, c).await.2, vec![(61, INVENTORY, 2, 1)]);
}
