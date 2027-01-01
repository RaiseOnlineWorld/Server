//! K319: the claim of a kept item (`ro_game::item_recovery::claim`): one Exchange that takes its price and carries
//! the conditional mark of its row with the item, which the database puts into the claimer's Auction House box
//! (official forum F 31073: a recovered item arrives through the Auction House inbox); and its refusals. That the
//! database takes a row's mark once and fills the box is `ro-db`'s `tests/recoverable_item` (Postgres and memory).

use jiff::Timestamp;
use ro_db::{RecoverableItem, RecoveryWrite};
use ro_game::item_recovery::{BOX_DRAFT_SERIAL, ClaimRefusal, THROWN_PRICE, claim, sold, thrown};

use super::*;

/// The claim's clock, the time the sword was sold (an hour before) and the start of the month served (ten days
/// before; the month itself is `ro_game::item_recovery`'s unit tests).
const NOW: i64 = 1_800_000_000;
const SOLD: i64 = NOW - 3_600;
const SINCE: i64 = NOW - 10 * 24 * 3_600;
/// The kept row's number.
const KEPT: i64 = 17;

fn at(second: i64) -> Timestamp {
    Timestamp::from_second(second).unwrap()
}

/// The sword of serial 5, sold for 300 gold at `kept_at`.
fn kept_sword(content: &Content, kept_at: Timestamp) -> RecoverableItem {
    let def = content.items.get(SWORD).unwrap();
    RecoverableItem {
        id: KEPT,
        kept: sold(&sword(5), def, 1, 300).unwrap(),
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
        at(SINCE),
    )
}

#[test]
fn a_claim_lands_in_the_auction_house_box() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10))], &content);
    let entry = kept_sword(&content, at(SOLD));
    let txn = claimed(&bag, 1_000, &content, &entry).unwrap();
    assert_eq!(txn.class(), TxnClass::Exchange);
    assert_eq!(txn.gold_delta(), -300);
    // The item as it was sold, under the draft serial the instance replaces with a drawn one (K58).
    let item = ro_db::NewItemRow {
        serial: BOX_DRAFT_SERIAL.0,
        ..entry.kept.item.clone()
    };
    assert_ne!(item.serial, 5, "never the sold serial");
    assert_eq!(
        txn.recovery(),
        Some(&RecoveryWrite::Claim {
            id: KEPT,
            kept_since: at(SINCE),
            item: Box::new(item),
        })
    );
    assert!(txn.creates(), "the box item needs a drawn serial");
    let record = txn
        .to_record(&bag, &content.items, Some(CAP), at(NOW))
        .unwrap();
    assert!(
        record.ops.is_empty(),
        "nothing enters the bags: {:?}",
        record.ops
    );
    let rows: Vec<_> = record
        .log
        .iter()
        .map(|row| match row {
            EconomyLogEntry::Item { amount, reason, .. } => (amount.get().into(), reason.get()),
            EconomyLogEntry::Gold { delta, reason } => (delta.get(), reason.get()),
            EconomyLogEntry::Currency { .. } => panic!("a claim writes no currency row"),
        })
        .collect();
    // EGoldLossType::ItemRecoveryModule 24; the item is logged when it is taken out of the box.
    assert_eq!(rows, [(-300_i64, 24_i16)]);
    assert_eq!(record.counterpart, None);
    assert_eq!(record.recovery, txn.recovery().cloned());
}

#[test]
fn a_claim_is_refused_when_claimed_of_an_earlier_month_or_unaffordable() {
    let content = content();
    let empty = inventory(&[], &content);
    assert!(
        claimed(&empty, 300, &content, &kept_sword(&content, at(SOLD))).is_ok(),
        "vacuum guard: exactly the price, kept an hour ago"
    );
    let taken = RecoverableItem {
        claimed_at: Some(at(SOLD + 60)),
        ..kept_sword(&content, at(SOLD))
    };
    assert_eq!(
        claimed(&empty, 1_000, &content, &taken).unwrap_err(),
        ClaimRefusal::Claimed
    );
    // Kept at the first moment of the month served: served; a second before it: of the last month.
    assert!(claimed(&empty, 1_000, &content, &kept_sword(&content, at(SINCE))).is_ok());
    assert_eq!(
        claimed(
            &empty,
            1_000,
            &content,
            &kept_sword(&content, at(SINCE - 1))
        )
        .unwrap_err(),
        ClaimRefusal::TooOld
    );
    assert_eq!(
        claimed(&empty, 299, &content, &kept_sword(&content, at(SOLD))).unwrap_err(),
        ClaimRefusal::NotEnoughGold
    );
}

/// K412 (1): a thrown-away row is bought back for a flat 1,000,000 gold and lands in the Auction House box like a
/// sold one; a gold short refuses it.
#[test]
fn a_claim_of_a_thrown_away_row_costs_one_million_and_lands_in_the_box() {
    let content = content();
    let empty = inventory(&[], &content);
    let def = content.items.get(SWORD).unwrap();
    let entry = RecoverableItem {
        id: KEPT,
        kept: thrown(&sword(5), def).unwrap(),
        kept_at: at(SOLD),
        claimed_at: None,
    };
    let txn = claimed(&empty, THROWN_PRICE.0, &content, &entry).unwrap();
    assert_eq!(txn.gold_delta(), -1_000_000);
    let item = ro_db::NewItemRow {
        serial: BOX_DRAFT_SERIAL.0,
        ..entry.kept.item.clone()
    };
    assert_eq!(
        txn.recovery(),
        Some(&RecoveryWrite::Claim {
            id: KEPT,
            kept_since: at(SINCE),
            item: Box::new(item),
        })
    );
    let record = txn
        .to_record(&empty, &content.items, Some(CAP), at(NOW))
        .unwrap();
    assert!(record.ops.is_empty(), "nothing enters the bags");
    assert_eq!(
        claimed(&empty, THROWN_PRICE.0 - 1, &content, &entry).unwrap_err(),
        ClaimRefusal::NotEnoughGold
    );
}

/// The item waits in the box, so a full or heavy bag does not stop a claim.
#[test]
fn a_heavy_bag_does_not_stop_a_claim() {
    let content = content();
    // 16 swords weigh 480 of 500: a 17th would not fit in the bag.
    let swords: Vec<_> = (0..16).map(|i| (i, sword(100 + i64::from(i)))).collect();
    let heavy = inventory(&swords, &content);
    let txn = claimed(&heavy, 1_000, &content, &kept_sword(&content, at(SOLD))).unwrap();
    assert_eq!(txn.gold_delta(), -300);
}

#[test]
fn a_kept_item_whose_item_is_gone_is_not_given() {
    let content = content();
    let empty = inventory(&[], &content);
    let mut entry = kept_sword(&content, at(SOLD));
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
