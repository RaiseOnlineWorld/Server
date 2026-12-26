//! The daily sign-in (Phase 7 Task 27, K217, K250, `game.account_sign_in`): the same steps on Postgres
//! (`item_repo.rs`) and on the memory repository (`repo_memory.rs`).

use jiff::{SignedDuration, Timestamp};
use ro_db::{
    AccountSignIn, CharacterRepo, ItemOpRecord, ItemRepo, ItemRepoError, ItemTxnRecord, NewItemRow,
    Place, SignInClaim,
};
use ro_util::CharacterId;

/// The event the content migration seeds: `account_sign_in` refers to it.
pub const EVENT: i32 = 1;

/// The day a transaction's own time stands for: [`claimed_at`] puts day `n` `n - BASE_DAY` days after it.
const BASE_DAY: i32 = 100;

/// The time of a claim on `day`: `base` on [`BASE_DAY`], a full day later per day (K303 (2): the next gift
/// opens 24 hours after the last one, so a later day is always open and the same day never is).
pub fn claimed_at(base: Timestamp, day: i32) -> Timestamp {
    base.checked_add(SignedDuration::from_hours(24 * i64::from(day - BASE_DAY)))
        .unwrap()
}

pub const fn claim(reward_index: i16, day: i32) -> SignInClaim {
    SignInClaim {
        event: EVENT,
        reward_index,
        day,
    }
}

/// `txn` (one without changes) that gives the item `item_id` with the place `claim`, at the time of its day
/// ([`claimed_at`]).
pub fn gift(txn: &ItemTxnRecord, item_id: i32, serial: i64, claim: SignInClaim) -> ItemTxnRecord {
    ItemTxnRecord {
        ops: vec![ItemOpRecord::Create {
            at: Place {
                container: 2,
                slot_number: i32::from(claim.reward_index),
            },
            item: NewItemRow {
                serial,
                item_id,
                amount: 1,
                duration: 1,
                remaining_rental_time: 0,
                expires_at: None,
                item_flag: 0,
                is_test_shop_item: false,
                runes: [ro_db::ItemRune::default(); 4],
            },
        }],
        sign_in: Some(claim),
        occurred_at: claimed_at(txn.occurred_at, claim.day),
        ..txn.clone()
    }
}

/// The place and the number of items a character holds.
pub async fn stored(
    characters: &impl CharacterRepo,
    id: CharacterId,
) -> (Vec<AccountSignIn>, usize) {
    let entry = characters.load_entry(id).await.unwrap().unwrap();
    (entry.sign_ins, entry.items.len())
}

/// `txn` is a transaction without changes of a character without items; `item_id` a single item.
pub async fn steps(
    characters: &impl CharacterRepo,
    items: &impl ItemRepo,
    txn: ItemTxnRecord,
    item_id: i32,
) {
    let id = txn.character;
    let place = |claimed_count, last_claimed_day| AccountSignIn {
        event: EVENT,
        claimed_count,
        last_claimed_day,
        last_claimed_at: claimed_at(txn.occurred_at, last_claimed_day),
    };
    assert_eq!(stored(characters, id).await, (vec![], 0), "vacuum guard");
    let mut serial = 9_000;
    // (gift, day, given, place after)
    for (index, day, given, after) in [
        (1, 100, false, None),
        (0, 100, true, Some((1, 100))),
        // The same gift again, the next one less than a day later, and after a clock that stepped back.
        (0, 100, false, Some((1, 100))),
        (0, 101, false, Some((1, 100))),
        (1, 100, false, Some((1, 100))),
        (1, 99, false, Some((1, 100))),
        // Out of order.
        (2, 101, false, Some((1, 100))),
        // Nine days missed: the next gift, one.
        (1, 110, true, Some((2, 110))),
        (2, 110, false, Some((2, 110))),
        (2, 111, true, Some((3, 111))),
    ] {
        serial += 1;
        let result = items
            .apply_txn(&gift(&txn, item_id, serial, claim(index, day)))
            .await;
        match (&result, given) {
            (Ok(()), true) | (Err(ItemRepoError::Conflict(_)), false) => {}
            _ => panic!("gift {index} on day {day}: {result:?}"),
        }
        let rows: Vec<AccountSignIn> = after.map(|(n, d)| place(n, d)).into_iter().collect();
        let held = after.map_or(0, |(n, _)| usize::try_from(n).unwrap());
        assert_eq!(
            stored(characters, id).await,
            (rows, held),
            "gift {index} on day {day}: a place for every item, an item for every place"
        );
    }
    // A transaction refused for its item takes no place: the slot of the first gift is filled.
    let mut filled = gift(&txn, item_id, 9_900, claim(3, 112));
    if let Some(ItemOpRecord::Create { at, .. }) = filled.ops.first_mut() {
        at.slot_number = 0;
    }
    assert!(items.apply_txn(&filled).await.is_err());
    assert_eq!(stored(characters, id).await, (vec![place(3, 111)], 3));
    // The time is the transaction's.
    let later = gift(&txn, item_id, 9_901, claim(3, 112));
    items.apply_txn(&later).await.unwrap();
    let (rows, _) = stored(characters, id).await;
    assert_eq!(rows[0].last_claimed_at, later.occurred_at);
}

/// After [`steps`], which leaves the account with four gifts: `first` and `second` belong to two characters of
/// one account (K250). What one of them takes, the other cannot take that day.
pub async fn one_place_for_the_account(
    characters: &impl CharacterRepo,
    items: &impl ItemRepo,
    first: ItemTxnRecord,
    second: ItemTxnRecord,
    item_id: i32,
) {
    let (a, b) = (first.character, second.character);
    assert_ne!(a, b, "vacuum guard");
    let (places, before) = stored(characters, a).await;
    assert_eq!(places[0].claimed_count, 4, "vacuum guard");
    assert_eq!(stored(characters, b).await, (places, 0));
    items
        .apply_txn(&gift(&second, item_id, 9_910, claim(4, 113)))
        .await
        .unwrap();
    // The same gift, and the next one on the same day.
    for index in [4, 5] {
        let refused = items
            .apply_txn(&gift(&first, item_id, 9_911, claim(index, 113)))
            .await;
        assert!(
            matches!(refused, Err(ItemRepoError::Conflict(_))),
            "gift {index}: {refused:?}"
        );
    }
    items
        .apply_txn(&gift(&first, item_id, 9_912, claim(5, 114)))
        .await
        .unwrap();
    let (places, held) = stored(characters, a).await;
    assert_eq!((places[0].claimed_count, held), (6, before + 1));
    assert_eq!(stored(characters, b).await, (places, 1));
}
