//! K319: the claim of a kept item (`ro_game::item_recovery::claim`): one Exchange that gives the item back with a
//! new serial and takes its price, carrying the conditional mark of its row; and its refusals. That the database
//! takes a row's mark once is `ro-db`'s `tests/recoverable_item` (Postgres and memory).

use jiff::Timestamp;
use ro_db::{RecoverableItem, RecoveryWrite};
use ro_game::item_recovery::{ClaimRefusal, KEPT_FOR, claim, kept_after, sold};

use super::*;

/// The claim's clock, and the time the sword was sold (an hour before).
const NOW: i64 = 1_800_000_000;
const SOLD: i64 = NOW - 3_600;
/// The kept row's number.
const KEPT: i64 = 17;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// The sword of serial 5, sold for 300 gold at `kept_at`.
fn kept_sword(kept_at: Timestamp) -> RecoverableItem {
    RecoverableItem {
        id: KEPT,
        kept: sold(&sword(5), 1, 300).unwrap(),
        kept_at,
        claimed_at: None,
    }
}

fn claimed(
    bag: &Inventory,
    gold: i64,
    content: &Content,
    entry: &RecoverableItem,
) -> Result<ItemTxn, ClaimRefusal> {
    claim(
        bag,
        Gold(gold),
        &content.items,
        &LIMITS,
        HERO,
        entry,
        at(NOW),
    )
}

#[test]
fn a_claim_gives_the_kept_item_back_with_a_new_serial_and_takes_its_price() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10))], &content);
    let txn = claimed(&bag, 1_000, &content, &kept_sword(at(SOLD))).unwrap();
    assert_eq!(txn.class(), TxnClass::Exchange);
    assert_eq!(txn.gold_delta(), -300);
    assert_eq!(
        txn.recovery(),
        Some(&RecoveryWrite::Claim {
            id: KEPT,
            kept_after: at(NOW - 7 * 24 * 3_600),
        })
    );
    let record = txn
        .to_record(&bag, &content.items, Some(CAP), at(NOW))
        .unwrap();
    let [ItemOpRecord::Create { item, .. }] = &record.ops[..] else {
        panic!("one new item: {:?}", record.ops);
    };
    // A new serial (the instance draws the final one); everything else as it was sold.
    assert_eq!(
        (item.serial, item.item_id, item.amount, item.duration),
        (FIRST_DRAFT, SWORD.0, 1, 100)
    );
    assert_ne!(item.serial, 5);
    let rows: Vec<_> = record
        .log
        .iter()
        .map(|row| match row {
            EconomyLogEntry::Item { amount, reason, .. } => (amount.get().into(), reason.get()),
            EconomyLogEntry::Gold { delta, reason } => (delta.get(), reason.get()),
            EconomyLogEntry::Currency { .. } => panic!("a claim writes no currency row"),
        })
        .collect();
    // EGiveItemType::ItemRecoveryModule and EGoldLossType::ItemRecoveryModule, both 24.
    assert_eq!(rows, [(1_i64, 24_i16), (-300, 24)]);
    assert_eq!(record.counterpart, None);
    assert_eq!(record.recovery, txn.recovery().cloned());
}

#[test]
fn a_claim_is_refused_when_claimed_too_old_unaffordable_or_without_room() {
    let content = content();
    let empty = inventory(&[], &content);
    assert!(
        claimed(&empty, 300, &content, &kept_sword(at(SOLD))).is_ok(),
        "vacuum guard: exactly the price, kept an hour ago"
    );
    let taken = RecoverableItem {
        claimed_at: Some(at(SOLD + 60)),
        ..kept_sword(at(SOLD))
    };
    assert_eq!(
        claimed(&empty, 1_000, &content, &taken).unwrap_err(),
        ClaimRefusal::Claimed
    );
    // Kept exactly KEPT_FOR ago: no longer served; a second later it still is.
    let edge = kept_after(at(NOW)).unwrap();
    assert_eq!(edge, at(NOW - KEPT_FOR.as_secs()));
    assert_eq!(
        claimed(&empty, 1_000, &content, &kept_sword(edge)).unwrap_err(),
        ClaimRefusal::TooOld
    );
    assert!(
        claimed(
            &empty,
            1_000,
            &content,
            &kept_sword(at(edge.as_second() + 1))
        )
        .is_ok()
    );
    assert_eq!(
        claimed(&empty, 299, &content, &kept_sword(at(SOLD))).unwrap_err(),
        ClaimRefusal::NotEnoughGold
    );
    // 16 swords weigh 480 of 500: a 17th does not fit.
    let swords: Vec<_> = (0..16).map(|i| (i, sword(100 + i64::from(i)))).collect();
    let heavy = inventory(&swords, &content);
    assert_eq!(
        claimed(&heavy, 1_000, &content, &kept_sword(at(SOLD))).unwrap_err(),
        ClaimRefusal::NoRoom
    );
}

#[test]
fn a_kept_item_whose_item_is_gone_is_not_given() {
    let content = content();
    let empty = inventory(&[], &content);
    let mut entry = kept_sword(at(SOLD));
    entry.kept.item.item_id = 555_000_999;
    assert_eq!(
        claimed(&empty, 1_000, &content, &entry).unwrap_err(),
        ClaimRefusal::Unusable
    );
    entry.kept.item.item_flag = 250;
    assert_eq!(
        claimed(&empty, 1_000, &content, &entry).unwrap_err(),
        ClaimRefusal::Unusable
    );
}
