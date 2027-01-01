//! The Exchange of an upgrade attempt (Phase 4 Task 11b, `ro_game::item::become_item`): one transaction
//! that takes the materials and the gold and changes or destroys the item, its economy rows, and what
//! the planner refuses.

use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::item::{Upgrade, UpgradeOutcome};

use super::*;

/// A better sword of the test content, heavier than [`SWORD`].
const BETTER: ItemId = ItemId(120_010_042);

fn with_better() -> Content {
    common::content_builder(common::dorion())
        .item(item(POTION, 1, POTION_WEIGHT))
        .item(item(SWORD, 0, SWORD_WEIGHT))
        .item(item(BETTER, 0, SWORD_WEIGHT + 10))
        .item(item(ORPHAN, 0, 1))
        .item_base(base(POTION))
        .item_base(base(SWORD))
        .build()
        .unwrap()
}

fn becomes(item: ItemId) -> UpgradeOutcome {
    UpgradeOutcome::Becomes {
        item,
        duration: 77,
        flag: ItemFlag::ItemFlagSoulbound,
    }
}

/// The sword of slot 1 with three potions of slot 0 as its material, for 10 gold.
fn upgrade(outcome: UpgradeOutcome) -> Upgrade {
    Upgrade {
        at: inv(1),
        outcome,
        take: vec![Give {
            at: inv(0),
            count: 3,
        }],
        gold: Gold(10),
        second_piece: false,
    }
}

fn held(content: &Content) -> Inventory {
    inventory(&[(0, potions(1, 40)), (1, sword(2))], content)
}

fn record(txn: &ItemTxn, before: &Inventory, content: &Content) -> ro_db::ItemTxnRecord {
    txn.to_record(
        before,
        &content.items,
        Some(CAP),
        jiff::Timestamp::UNIX_EPOCH,
    )
    .unwrap()
}

/// Economy rows: item, pieces, reason; and gold, reason.
type Rows = (Vec<(i32, i32, i16)>, Vec<(i64, i16)>);

/// The economy rows of `txn` as (item, pieces, reason) and (gold, reason).
fn rows(txn: &ItemTxn, before: &Inventory, content: &Content) -> Rows {
    let record = record(txn, before, content);
    let (mut items, mut gold) = (Vec::new(), Vec::new());
    for row in &record.log {
        match row {
            EconomyLogEntry::Item {
                item_id,
                amount,
                reason,
                ..
            } => items.push((*item_id, amount.get(), reason.get())),
            EconomyLogEntry::Gold { delta, reason } => gold.push((delta.get(), reason.get())),
            EconomyLogEntry::Currency { .. } => panic!("an upgrade writes no currency row"),
        }
    }
    items.sort_unstable();
    (items, gold)
}

/// `EItemDeleteOperationType::DeleteOperationUpgrade`, `ServerEconomyReason::ItemUpgraded` and
/// `EGoldLossType::ItemUpgrade`.
const USED: i16 = 9;
const MADE: i16 = 1004;
const PAID: i16 = 8;

#[test]
fn an_upgrade_writes_the_old_the_new_and_the_material_in_one_exchange() {
    let content = with_better();
    let before = held(&content);
    let txn = planned(
        &before,
        100,
        &content,
        TxnAction::Upgrade(upgrade(becomes(BETTER))),
    );
    assert_eq!(txn.class(), TxnClass::Exchange);
    assert_eq!(txn.gold_delta(), -10);
    assert_eq!(
        rows(&txn, &before, &content),
        (
            vec![
                (SWORD.0, -1, USED),
                (BETTER.0, 1, MADE),
                (POTION.0, -3, USED)
            ],
            vec![(-10, PAID)]
        )
    );
    let mut after = before;
    after.apply(&txn, &content.items).unwrap();
    let upgraded = after.get(inv(1)).unwrap();
    assert_eq!(
        (
            upgraded.serial,
            upgraded.item,
            upgraded.duration,
            upgraded.flag
        ),
        (ItemSerial(2), BETTER, 77, ItemFlag::ItemFlagSoulbound)
    );
    assert_eq!(after.get(inv(0)).unwrap().amount, 37);
}

/// A success that splits the item (an accessory degrade, F 21292): the item becomes the result in its slot
/// and keeps its serial; a second piece of the result with the same duration and flag takes the first free
/// slot with a draft serial, written as one more item made by the upgrade.
#[test]
fn a_split_gives_a_second_piece_in_the_first_free_slot() {
    let content = with_better();
    let before = held(&content);
    let txn = planned(
        &before,
        100,
        &content,
        TxnAction::Upgrade(Upgrade {
            second_piece: true,
            ..upgrade(becomes(BETTER))
        }),
    );
    assert_eq!(
        rows(&txn, &before, &content),
        (
            vec![
                (SWORD.0, -1, USED),
                (BETTER.0, 1, MADE),
                (BETTER.0, 1, MADE),
                (POTION.0, -3, USED)
            ],
            vec![(-10, PAID)]
        )
    );
    let mut after = before;
    after.apply(&txn, &content.items).unwrap();
    assert_eq!(after.get(inv(1)).unwrap().serial, ItemSerial(2));
    let twin = after.get(inv(2)).unwrap();
    assert_eq!(
        (twin.item, twin.amount, twin.duration, twin.flag),
        (BETTER, 1, 77, ItemFlag::ItemFlagSoulbound)
    );
}

/// A failure never splits: the item is destroyed and nothing is made.
#[test]
fn a_destroyed_item_gives_no_second_piece() {
    let content = with_better();
    let before = held(&content);
    let txn = planned(
        &before,
        100,
        &content,
        TxnAction::Upgrade(Upgrade {
            second_piece: true,
            ..upgrade(UpgradeOutcome::Destroyed)
        }),
    );
    assert_eq!(
        rows(&txn, &before, &content),
        (
            vec![(SWORD.0, -1, USED), (POTION.0, -3, USED)],
            vec![(-10, PAID)]
        )
    );
}

#[test]
fn a_destroyed_item_leaves_with_its_material() {
    let content = with_better();
    let before = held(&content);
    let txn = planned(
        &before,
        100,
        &content,
        TxnAction::Upgrade(upgrade(UpgradeOutcome::Destroyed)),
    );
    assert_eq!(
        rows(&txn, &before, &content),
        (
            vec![(SWORD.0, -1, USED), (POTION.0, -3, USED)],
            vec![(-10, PAID)]
        )
    );
    let record = record(&txn, &before, &content);
    assert!(
        record
            .ops
            .iter()
            .any(|op| matches!(op, ItemOpRecord::Delete { serial: 2, .. }))
    );
    let mut after = before;
    after.apply(&txn, &content.items).unwrap();
    assert!(after.get(inv(1)).is_none());
}

/// K59 in the item core: a marked piece is used up by a marked item alone, whatever the outcome.
#[test]
fn a_marked_piece_goes_into_a_marked_item_only() {
    let content = with_better();
    let mut checked = 0;
    for outcome in [becomes(BETTER), UpgradeOutcome::Destroyed] {
        for (main, piece, allowed) in [
            (false, true, false),
            (true, true, true),
            (true, false, true),
            (false, false, true),
        ] {
            let mut potions = potions(1, 40);
            potions.is_test_shop_item = piece;
            let mut item = sword(2);
            item.is_test_shop_item = main;
            let before = inventory(&[(0, potions), (1, item)], &content);
            let result = plan(
                &before,
                Gold(100),
                &content.items,
                &LIMITS,
                request(TxnAction::Upgrade(upgrade(outcome))),
            );
            assert_eq!(
                result.as_ref().err(),
                (!allowed).then_some(&TxnError::TestShopItem),
                "{main} {piece}"
            );
            if let (Ok(txn), UpgradeOutcome::Becomes { .. }) = (result, outcome) {
                let mut after = before;
                after.apply(&txn, &content.items).unwrap();
                assert_eq!(after.get(inv(1)).unwrap().is_test_shop_item, main);
            }
            checked += 1;
        }
    }
    assert_eq!(checked, 8);
}

/// K193 (1) in the item core: a protected item is neither upgraded, destroyed nor used up.
#[test]
fn a_protected_item_is_never_part_of_an_attempt() {
    let content = with_better();
    let protected = ItemFlag::ItemFlagSealedSoulbound;
    let mut checked = 0;
    for outcome in [becomes(BETTER), UpgradeOutcome::Destroyed] {
        for (main, piece) in [(true, false), (false, true), (false, false)] {
            let (mut potions, mut item) = (potions(1, 40), sword(2));
            if piece {
                potions.flag = protected;
            }
            if main {
                item.flag = protected;
            }
            let result = plan(
                &inventory(&[(0, potions), (1, item)], &content),
                Gold(100),
                &content.items,
                &LIMITS,
                request(TxnAction::Upgrade(upgrade(outcome))),
            );
            assert_eq!(
                result.err(),
                (main || piece).then_some(TxnError::Protected),
                "{main} {piece}"
            );
            checked += 1;
        }
    }
    assert_eq!(checked, 6);
}

#[test]
fn the_planner_refuses_what_no_attempt_may_do() {
    let content = with_better();
    let inventory = held(&content);
    let mut on_itself = upgrade(becomes(BETTER));
    on_itself.take[0].at = inv(1);
    let mut too_many = upgrade(becomes(BETTER));
    too_many.take[0].count = 41;
    let mut pays_the_player = upgrade(becomes(BETTER));
    pays_the_player.gold = Gold(-1);
    let mut empty = upgrade(becomes(BETTER));
    empty.at = inv(5);
    let mut errors = Vec::new();
    for wrong in [
        on_itself,
        too_many,
        pays_the_player,
        empty,
        upgrade(becomes(ORPHAN)),
        upgrade(becomes(ItemId(1))),
    ] {
        errors.push(refused(
            &inventory,
            100,
            &content,
            TxnAction::Upgrade(wrong),
        ));
    }
    assert_eq!(errors[0], TxnError::SameSlot);
    assert_eq!(errors[2], TxnError::ZeroGold);
    assert_eq!(errors[4], TxnError::UnreachableItem(ORPHAN));
    assert_eq!(errors.len(), 6);
    assert_eq!(
        refused(
            &inventory,
            9,
            &content,
            TxnAction::Upgrade(upgrade(becomes(BETTER)))
        ),
        TxnError::NotEnoughGold
    );
    // The better sword weighs 10 more: 80 + 30 + 10 units.
    let tight = TxnLimits {
        max_weight: 119,
        ..LIMITS
    };
    let heavy = request(TxnAction::Upgrade(upgrade(becomes(BETTER))));
    assert_eq!(
        plan(&inventory, Gold(100), &content.items, &tight, heavy.clone()).unwrap_err(),
        TxnError::Overweight
    );
    let enough = TxnLimits {
        max_weight: 120,
        ..LIMITS
    };
    assert!(plan(&inventory, Gold(100), &content.items, &enough, heavy).is_ok());
}
