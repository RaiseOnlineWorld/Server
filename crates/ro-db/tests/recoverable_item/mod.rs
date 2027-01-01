//! The items kept for a buy-back (K319, `game.recoverable_item`): the same steps on Postgres (`item_repo.rs`)
//! and on the memory repository (`repo_memory.rs`). A kept row is listed by its source, newest first; a claim
//! marks it once and puts the item into the claimer's My Orders box (official forum F 31073: a recovered item
//! arrives through the Auction House inbox); a second claim, a claim of a row of an earlier month and a claim of
//! another character's row are refused and change nothing. A thrown-away item (source 3, K412 (1)) is kept,
//! listed and claimed like a sold one.

use jiff::Timestamp;
use ro_db::market::{ClaimContent, ClaimReason, MarketRepo};
use ro_db::{
    ItemRepo, ItemRepoError, ItemRune, ItemTxnRecord, KeptItem, MARKET_CLAIM_CONTAINER, NewItemRow,
    RECOVERY_NOT_CLAIMABLE, RecoverableItem, RecoverableItems, RecoverableSource, RecoveryWrite,
};

/// Seconds of the test clock: before anything was kept, the sale, the failed upgrade, the claim.
const BEFORE: i64 = 1_800_000_000;
const SOLD_AT: i64 = 1_800_000_100;
const LOST_AT: i64 = 1_800_000_200;
const THROWN_AT: i64 = 1_800_000_250;
const CLAIMED_AT: i64 = 1_800_000_300;
/// What buying back a thrown-away item costs (decided, K412 (1)).
const THROWN_PRICE: i64 = 1_000_000;
/// The serial the instance drew for the claimed item: a new one, never the kept row's.
const BOXED_SERIAL: i64 = 9_100_000_041;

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
/// one of another character; `sword` and `potion` are item numbers the repository accepts; `market` reads the
/// My Orders boxes of the same store.
pub async fn steps(
    items: &(impl ItemRepo + RecoverableItems),
    market: &impl MarketRepo,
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
    let thrown_sword = KeptItem {
        source: RecoverableSource::ThrownAway,
        item: item(44, sword, 1),
        sale_price: 0,
        price: THROWN_PRICE,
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
    items
        .apply_txn(&keep(vec![thrown_sword.clone()], THROWN_AT))
        .await
        .unwrap();
    let thrown = list(RecoverableSource::ThrownAway).await.unwrap();
    assert_eq!(
        without_ids(&thrown),
        [(thrown_sword.clone(), at(THROWN_AT), None)],
        "a thrown-away item is kept under its own source"
    );
    let thrown_id = thrown[0].id;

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
    // The limit and the start of the month served: a row kept at its first moment is served, one kept before
    // it is not (F 31073: the list starts again on the first day of each month).
    assert_eq!(
        items
            .kept(me, RecoverableSource::Sold, at(BEFORE), 1)
            .await
            .unwrap()
            .len(),
        1
    );
    assert_eq!(
        items
            .kept(me, RecoverableSource::Sold, at(SOLD_AT), 50)
            .await
            .unwrap()
            .len(),
        2,
        "a row kept at the start of the month served is served"
    );
    assert!(
        items
            .kept(me, RecoverableSource::Sold, at(SOLD_AT + 1), 50)
            .await
            .unwrap()
            .is_empty(),
        "a row kept before the start of the month served is not"
    );
    // Another character sees none of them.
    assert!(
        items
            .kept(other.character, RecoverableSource::Sold, at(BEFORE), 50)
            .await
            .unwrap()
            .is_empty()
    );

    let boxed = |serial| NewItemRow {
        serial,
        ..sold_sword.item.clone()
    };
    let claim = |record: &ItemTxnRecord, id, kept_since, serial| ItemTxnRecord {
        recovery: Some(RecoveryWrite::Claim {
            id,
            kept_since,
            item: Box::new(boxed(serial)),
        }),
        occurred_at: at(CLAIMED_AT),
        ..record.clone()
    };
    assert!(
        market.claims(me).await.unwrap().is_empty(),
        "vacuum guard: an empty box"
    );
    // The sword is claimed once.
    items
        .apply_txn(&claim(&txn, sword_id, at(BEFORE), BOXED_SERIAL))
        .await
        .unwrap();
    not_claimable(
        items
            .apply_txn(&claim(&txn, sword_id, at(BEFORE), BOXED_SERIAL + 1))
            .await,
    );
    // The potions were kept before the start of the month served.
    not_claimable(
        items
            .apply_txn(&claim(&txn, potions_id, at(SOLD_AT + 1), BOXED_SERIAL + 2))
            .await,
    );
    // Another character cannot claim them.
    not_claimable(
        items
            .apply_txn(&claim(&other, potions_id, at(BEFORE), BOXED_SERIAL + 3))
            .await,
    );
    // The thrown-away sword is claimed into the box the same way (K412 (1)).
    items
        .apply_txn(&claim(&txn, thrown_id, at(BEFORE), BOXED_SERIAL + 4))
        .await
        .unwrap();
    // The claimed swords wait in the claimer's box, whole, under their new serials, in the lowest free slots.
    let entries = market.claims(me).await.unwrap();
    let [first, second] = &entries[..] else {
        panic!("two entries in the box: {entries:?}");
    };
    for (entry, serial, slot) in [(first, BOXED_SERIAL, 0), (second, BOXED_SERIAL + 4, 1)] {
        assert_eq!(
            (entry.owner, entry.reason, entry.listing, entry.created_at),
            (me, ClaimReason::Recovered, None, at(CLAIMED_AT))
        );
        let ClaimContent::Item(goods) = &entry.content else {
            panic!("an item, not gold: {entry:?}");
        };
        assert_eq!(
            (
                goods.serial,
                goods.item_id,
                goods.amount,
                goods.container,
                goods.slot_number,
                goods.runes,
            ),
            (
                serial,
                sword,
                1,
                MARKET_CLAIM_CONTAINER.0,
                slot,
                sold_sword.item.runes
            ),
            "the lowest free slot of container 101"
        );
    }
    assert!(market.claims(other.character).await.unwrap().is_empty());
    let thrown = list(RecoverableSource::ThrownAway).await.unwrap();
    assert_eq!(
        without_ids(&thrown),
        [(thrown_sword, at(THROWN_AT), Some(at(CLAIMED_AT)))]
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
