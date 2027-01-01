//! The New Year pool of broken items (K412 (3), `game.event_broken_item`): the same steps on Postgres
//! (`item_repo.rs`) and on the memory repository (`repo_memory.rs`). A failed upgrade's transaction puts its item into
//! the pool of its occurrence as the +1 form; a box reads the oldest undrawn item and its transaction marks it drawn
//! once: a second draw of the same row is refused and changes nothing; an empty pool reads `None`.

use jiff::Timestamp;
use ro_db::{
    BrokenItem, BrokenItemPool, BrokenPoolWrite, EventRunId, ItemRepo, ItemRepoError,
    ItemTxnRecord, POOL_ITEM_TAKEN, PooledItem,
};

/// Seconds of the test clock: the two failed upgrades and the two boxes.
const FIRST_BROKEN_AT: i64 = 1_800_000_100;
const SECOND_BROKEN_AT: i64 = 1_800_000_200;
const FIRST_DRAW_AT: i64 = 1_800_000_300;
const SECOND_DRAW_AT: i64 = 1_800_000_400;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

fn taken(result: Result<(), ItemRepoError>) {
    assert!(
        matches!(result, Err(ItemRepoError::Conflict(POOL_ITEM_TAKEN))),
        "expected the draw to be refused, got {result:?}"
    );
}

/// `txn` is any item transaction of a character that applies more than once (no item, no gold), `other` one of
/// another character; `run` and `other_run` are two occurrences of the New Year event; `broken` (a +6 that broke on
/// its way to +7) and `plus_one` (its +1 form) are item numbers the repository accepts.
#[allow(clippy::too_many_arguments, reason = "the fixture of two repositories")]
pub async fn steps(
    items: &(impl ItemRepo + BrokenItemPool),
    txn: ItemTxnRecord,
    other: ItemTxnRecord,
    run: EventRunId,
    other_run: EventRunId,
    broken: i32,
    plus_one: i32,
) {
    assert_eq!(
        items.oldest_undrawn(run).await.unwrap(),
        None,
        "vacuum guard: an empty pool"
    );
    let pooled = BrokenItem {
        run,
        broken_item_id: broken,
        pool_item_id: plus_one,
    };
    let write = |record: &ItemTxnRecord, write, second| ItemTxnRecord {
        broken_pool: Some(write),
        occurred_at: at(second),
        ..record.clone()
    };
    // Two failed upgrades, the second by another character: the pool is server-wide.
    items
        .apply_txn(&write(&txn, BrokenPoolWrite::Pool(pooled), FIRST_BROKEN_AT))
        .await
        .unwrap();
    items
        .apply_txn(&write(
            &other,
            BrokenPoolWrite::Pool(pooled),
            SECOND_BROKEN_AT,
        ))
        .await
        .unwrap();
    // Another occurrence's pool is its own.
    assert_eq!(items.oldest_undrawn(other_run).await.unwrap(), None);

    let Some(PooledItem {
        id: first,
        pool_item_id,
    }) = items.oldest_undrawn(run).await.unwrap()
    else {
        panic!("the pool holds the first broken item");
    };
    assert_eq!(pool_item_id, plus_one, "a draw gives the +1 form");

    // The first box draws the oldest; a second box that read the same row is refused and changes nothing.
    items
        .apply_txn(&write(
            &other,
            BrokenPoolWrite::Draw { id: first },
            FIRST_DRAW_AT,
        ))
        .await
        .unwrap();
    taken(
        items
            .apply_txn(&write(
                &txn,
                BrokenPoolWrite::Draw { id: first },
                SECOND_DRAW_AT,
            ))
            .await,
    );
    let Some(PooledItem { id: second, .. }) = items.oldest_undrawn(run).await.unwrap() else {
        panic!("the second broken item is still in the pool");
    };
    assert_ne!(second, first, "a drawn item left the pool");
    items
        .apply_txn(&write(
            &txn,
            BrokenPoolWrite::Draw { id: second },
            SECOND_DRAW_AT,
        ))
        .await
        .unwrap();
    assert_eq!(
        items.oldest_undrawn(run).await.unwrap(),
        None,
        "every pooled item was drawn once"
    );
    taken(
        items
            .apply_txn(&write(
                &other,
                BrokenPoolWrite::Draw { id: second },
                SECOND_DRAW_AT,
            ))
            .await,
    );
}
