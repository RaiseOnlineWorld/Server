//! The plan of one side of a trade (Phase 4 Task 10, `item::trade_side`): what it gives leaves first, so
//! its room counts for what it receives; gold is checked against the balance and the cap; an item handed
//! over whole keeps its serial; an untradeable item is refused even when an offer named it.

use ro_game::item::trade_side::{Handed, TradeSide};

use super::*;

fn side(give: Vec<Give>, receive: Vec<Handed>, gold_delta: i64) -> TxnAction {
    TxnAction::Trade(TradeSide {
        give,
        receive,
        gold_delta,
        partner: PARTNER,
    })
}

#[test]
fn a_trade_side_gives_first_and_checks_gold_both_ways() {
    let content = content();
    let full: Vec<(u16, ItemInstance)> = (0..32u16)
        .map(|i| (i, potions(100 + i64::from(i), 1)))
        .collect();
    let bag = inventory(&full, &content);
    let handed = Handed {
        item: sword(500),
        whole: true,
    };
    // A full inventory receives a sword when it gives one in the same trade; the sword keeps its serial.
    let txn = planned(
        &bag,
        100,
        &content,
        side(
            vec![Give {
                at: inv(3),
                count: 1,
            }],
            vec![handed],
            0,
        ),
    );
    let mut after = bag.clone();
    after.apply(&txn, &content.items).unwrap();
    assert!(after.all().any(|e| e.item.serial == ItemSerial(500)));
    assert!(after.all().all(|e| e.item.serial != ItemSerial(103)));
    assert_eq!(
        refused(&bag, 100, &content, side(Vec::new(), vec![handed], 0)),
        TxnError::NoRoom
    );
    // Gold: never below zero, never above the cap.
    let empty = inventory(&[], &content);
    let loses = |delta| side(Vec::new(), Vec::new(), delta);
    assert_eq!(
        planned(&empty, 100, &content, loses(-100)).gold_delta(),
        -100
    );
    assert_eq!(
        refused(&empty, 100, &content, loses(-101)),
        TxnError::NotEnoughGold
    );
    assert_eq!(
        refused(&empty, CAP.0, &content, loses(1)),
        TxnError::GoldCap
    );
    // An item that may not be traded is refused at the plan as well.
    let bound = ItemInstance {
        flag: ItemFlag::ItemFlagBound,
        ..sword(600)
    };
    let held = inventory(&[(0, bound)], &content);
    assert_eq!(
        refused(
            &held,
            100,
            &content,
            side(
                vec![Give {
                    at: inv(0),
                    count: 1
                }],
                Vec::new(),
                1
            )
        ),
        TxnError::Untradeable
    );
}
