//! The items kept for a buy-back (K319, `game.recoverable_item`): the same steps on Postgres (`item_repo.rs`)
//! and on the memory repository (`repo_memory.rs`). A kept row is listed by its source, newest first; a claim
//! marks it once; a second claim, a claim of a row too old and a claim of another character's row are refused
//! and change nothing.

use jiff::Timestamp;
use ro_db::{
    ItemRepo, ItemRepoError, ItemRune, ItemTxnRecord, KeptItem, NewItemRow, RECOVERY_NOT_CLAIMABLE,
    RecoverableItem, RecoverableItems, RecoverableSource, RecoveryWrite,
};

/// Seconds of the test clock: before anything was kept, the sale, the failed upgrade, the claim.
const BEFORE: i64 = 1_800_000_000;
const SOLD_AT: i64 = 1_800_000_100;
const LOST_AT: i64 = 1_800_000_200;
const CLAIMED_AT: i64 = 1_800_000_300;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// `amount` pieces of `item_id` with the serial `serial`; a rune in the first socket, so the runes travel too.
fn item(serial: i64, item_id: i32, amount: i32) -> NewItemRow {
    let mut runes = [ItemRune::default(); 4];
    runes[0] = ItemRune {
        is_empty: false,
        is_open: true,
        kind: 7,
        value: 35,
        limited_slot: 2,
        flag: 1,
        expires_at: Some(at(1_900_000_000)),
    };
    NewItemRow {
        serial,
        item_id,
        amount,
        duration: 4_000,
        remaining_rental_time: 0,
        expires_at: None,
        item_flag: 6,
        is_test_shop_item: false,
        runes,
    }
}

/// What the listed rows hold, the ids aside (a rollback-mode database never asserts ids).
fn without_ids(rows: &[RecoverableItem]) -> Vec<(KeptItem, Timestamp, Option<Timestamp>)> {
    rows.iter()
        .map(|row| (row.kept.clone(), row.kept_at, row.claimed_at))
        .collect()
}

fn not_claimable(result: Result<(), ItemRepoError>) {
    assert!(
        matches!(result, Err(ItemRepoError::Conflict(RECOVERY_NOT_CLAIMABLE))),
        "expected the claim to be refused, got {result:?}"
    );
}

/// `txn` is any item transaction of a character that applies more than once (no item, no gold), `other`
/// one of another character; `sword` and `potion` are item numbers the repository accepts.
pub async fn steps(
    items: &(impl ItemRepo + RecoverableItems),
    txn: ItemTxnRecord,
    other: ItemTxnRecord,
    sword: i32,
    potion: i32,
) {
    let me = txn.character;
    let list = |source| items.kept(me, source, at(BEFORE), 50);
    assert!(
        list(RecoverableSource::Sold).await.unwrap().is_empty(),
        "vacuum guard"
    );
    assert!(
        list(RecoverableSource::LostInUpgrade)
            .await
            .unwrap()
            .is_empty()
    );

    // A sale of a sword and four potions keeps both lines, a failed upgrade the sword it destroyed.
    let sold_sword = KeptItem {
        source: RecoverableSource::Sold,
        item: item(41, sword, 1),
        sale_price: 7_680,
        price: 7_680,
    };
    let sold_potions = KeptItem {
        source: RecoverableSource::Sold,
        item: item(42, potion, 4),
        sale_price: 160,
        price: 160,
    };
    let lost_sword = KeptItem {
        source: RecoverableSource::LostInUpgrade,
        item: item(43, sword, 1),
        sale_price: 0,
        price: 90_000,
    };
    let keep = |kept: Vec<KeptItem>, second| ItemTxnRecord {
        recovery: Some(RecoveryWrite::Keep(kept)),
        occurred_at: at(second),
        ..txn.clone()
    };
    items
        .apply_txn(&keep(
            vec![sold_sword.clone(), sold_potions.clone()],
            SOLD_AT,
        ))
        .await
        .unwrap();
    items
        .apply_txn(&keep(vec![lost_sword.clone()], LOST_AT))
        .await
        .unwrap();

    let sold = list(RecoverableSource::Sold).await.unwrap();
    // Kept at the same time: the later row first.
    assert_eq!(
        without_ids(&sold),
        [
            (sold_potions.clone(), at(SOLD_AT), None),
            (sold_sword.clone(), at(SOLD_AT), None),
        ]
    );
    let [potions_id, sword_id] = [sold[0].id, sold[1].id];
    assert!(potions_id > sword_id);
    let lost = list(RecoverableSource::LostInUpgrade).await.unwrap();
    assert_eq!(
        without_ids(&lost),
        [(lost_sword.clone(), at(LOST_AT), None)]
    );
    // The limit and the oldest time served.
    assert_eq!(
        items
            .kept(me, RecoverableSource::Sold, at(BEFORE), 1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert!(
        items
            .kept(me, RecoverableSource::Sold, at(SOLD_AT), 50)
            .await
            .unwrap()
            .is_empty(),
        "a row kept at the oldest time served is too old"
    );
    // Another character sees none of them.
    assert!(
        items
            .kept(other.character, RecoverableSource::Sold, at(BEFORE), 50)
            .await
            .unwrap()
            .is_empty()
    );

    let claim = |record: &ItemTxnRecord, id, kept_after| ItemTxnRecord {
        recovery: Some(RecoveryWrite::Claim { id, kept_after }),
        occurred_at: at(CLAIMED_AT),
        ..record.clone()
    };
    // The sword is claimed once.
    items
        .apply_txn(&claim(&txn, sword_id, at(BEFORE)))
        .await
        .unwrap();
    not_claimable(items.apply_txn(&claim(&txn, sword_id, at(BEFORE))).await);
    // The potions were kept at the oldest time served: too old.
    not_claimable(items.apply_txn(&claim(&txn, potions_id, at(SOLD_AT))).await);
    // Another character cannot claim them.
    not_claimable(
        items
            .apply_txn(&claim(&other, potions_id, at(BEFORE)))
            .await,
    );
    let sold = list(RecoverableSource::Sold).await.unwrap();
    assert_eq!(
        without_ids(&sold),
        [
            (sold_potions, at(SOLD_AT), None),
            (sold_sword, at(SOLD_AT), Some(at(CLAIMED_AT))),
        ]
    );
    // The refused claims left the lost sword as it was.
    let lost = list(RecoverableSource::LostInUpgrade).await.unwrap();
    assert_eq!(without_ids(&lost), [(lost_sword, at(LOST_AT), None)]);
}
