//! The planner: splits, merges, moves, the slot locks, consumes, the weight and gold limits and the
//! counts it refuses.

use super::*;

// ---------------------------------------------------------------- the planner

#[test]
fn split_keeps_the_total() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 40))], &content);
    let txn = planned(
        &bag,
        0,
        &content,
        TxnAction::Split {
            from: inv(0),
            to: inv(5),
            count: 15,
        },
    );
    assert_eq!(txn.class(), TxnClass::Rearrange);
    assert_eq!((txn.gold_delta(), txn.reason()), (0, None));
    bag.apply(&txn, &content.items).unwrap();
    assert_eq!(
        bag.get(inv(0)).map(|i| (i.serial.0, i.amount)),
        Some((1, 25))
    );
    assert_eq!(
        bag.get(inv(5)).map(|i| (i.serial.0, i.amount)),
        Some((FIRST_DRAFT, 15))
    );
    assert_eq!(
        total(&bag, POTION),
        40,
        "a split neither makes nor loses a piece"
    );

    // The whole stack cannot be split off, a single item cannot be split, the target must be
    // empty.
    let whole = TxnAction::Split {
        from: inv(0),
        to: inv(6),
        count: 25,
    };
    assert_eq!(
        refused(&bag, 0, &content, whole),
        TxnError::NotEnough(inv(0))
    );
    let onto = TxnAction::Split {
        from: inv(0),
        to: inv(5),
        count: 1,
    };
    assert_eq!(
        refused(&bag, 0, &content, onto),
        TxnError::SlotFilled(inv(5))
    );
    let single = inventory(&[(0, sword(9))], &content);
    let split_single = TxnAction::Split {
        from: inv(0),
        to: inv(1),
        count: 1,
    };
    assert_eq!(
        refused(&single, 0, &content, split_single),
        TxnError::NotStackable
    );
}

#[test]
fn merge_stops_at_the_stack_maximum() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 700)), (1, potions(2, 9500))], &content);
    let txn = planned(
        &bag,
        0,
        &content,
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
    );
    bag.apply(&txn, &content.items).unwrap();
    // The target is filled to the maximum, the rest stays in the source.
    assert_eq!(bag.get(inv(1)).map(|i| i.amount), Some(MAX_STACK));
    assert_eq!(bag.get(inv(0)).map(|i| i.amount), Some(201));
    assert_eq!(total(&bag, POTION), 10_200);
}

#[test]
fn move_onto_a_filled_slot_swaps_or_merges() {
    let content = content();
    let mut bag = inventory(
        &[(0, potions(1, 30)), (1, potions(2, 20)), (2, sword(3))],
        &content,
    );
    // Onto a stack of the same kind with room: a merge that uses the source up.
    let merge = planned(
        &bag,
        0,
        &content,
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
    );
    bag.apply(&merge, &content.items).unwrap();
    assert_eq!(bag.get(inv(0)), None);
    assert_eq!(
        bag.get(inv(1)).map(|i| (i.serial.0, i.amount)),
        Some((2, 50))
    );

    // Onto another item: the two change places.
    let swap = planned(
        &bag,
        0,
        &content,
        TxnAction::Move {
            from: inv(1),
            to: inv(2),
        },
    );
    assert_eq!(
        swap.ops(),
        [ItemOp::Swap {
            a: inv(1),
            b: inv(2)
        }]
    );
    bag.apply(&swap, &content.items).unwrap();
    assert_eq!(bag.get(inv(1)).map(|i| i.serial.0), Some(3));
    assert_eq!(bag.get(inv(2)).map(|i| i.serial.0), Some(2));

    // Onto an empty slot: a move. Onto a full stack of the same kind: a swap, never a loss.
    let moved = planned(
        &bag,
        0,
        &content,
        TxnAction::Move {
            from: inv(1),
            to: inv(9),
        },
    );
    bag.apply(&moved, &content.items).unwrap();
    assert_eq!(bag.get(inv(9)).map(|i| i.serial.0), Some(3));
    let mut full = inventory(&[(0, potions(1, 5)), (1, potions(2, MAX_STACK))], &content);
    let onto_full = planned(
        &full,
        0,
        &content,
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
    );
    full.apply(&onto_full, &content.items).unwrap();
    assert_eq!(full.get(inv(0)).map(|i| i.amount), Some(MAX_STACK));
    assert_eq!(full.get(inv(1)).map(|i| i.amount), Some(5));
}

#[test]
fn locked_slot_refuses_a_second_transaction() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 40)), (1, sword(2))], &content);
    // A sale of 10 potions is pending: its slot is locked.
    let sale = planned(&bag, 0, &content, sell(inv(0), 10, 50));
    bag.lock(&sale, 0).unwrap();
    assert!(bag.is_locked(inv(0)));
    assert!(!bag.is_locked(inv(1)));

    let locked = TxnError::SlotLocked(inv(0));
    for action in [
        TxnAction::Move {
            from: inv(0),
            to: inv(3),
        },
        TxnAction::Move {
            from: inv(1),
            to: inv(0),
        },
        TxnAction::Split {
            from: inv(0),
            to: inv(3),
            count: 1,
        },
        TxnAction::Destroy { at: inv(0) },
        TxnAction::Use {
            at: inv(0),
            count: 1,
        },
        sell(inv(0), 5, 25),
        give_away(inv(0), 1),
    ] {
        assert_eq!(refused(&bag, 0, &content, action), locked);
    }
    // A received stack never merges into the locked one: it takes a free slot.
    let received = planned(&bag, 100, &content, buy(new_potions(3), 10, 7));
    assert_eq!(
        received.ops(),
        [ItemOp::Create {
            at: inv(2),
            instance: potions(FIRST_DRAFT, 3)
        }]
    );
    assert_eq!(bag.find_stack(&potions(5, 3), MAX_STACK), None);
    // Locking the same slot again is refused, and nothing is locked twice.
    assert!(bag.lock(&sale, 0).is_err());

    // The reply arrived: the lock is gone and the slot is usable again.
    bag.unlock(&sale, 0);
    assert!(!bag.has_locks());
    planned(
        &bag,
        0,
        &content,
        TxnAction::Use {
            at: inv(0),
            count: 1,
        },
    );
}

#[test]
fn a_pending_receive_keeps_its_slot_and_its_gold() {
    let content = content();
    let mut bag = inventory(&[(0, sword(1))], &content);
    // Buying a sword for 60 of 100 gold is pending: slot 1 and 60 gold are held.
    let first = planned(&bag, 100, &content, buy(new_sword(), 60, 7));
    let weight = first.weight_in(&bag, &content.items);
    assert_eq!(weight, u32::try_from(SWORD_WEIGHT).unwrap());
    bag.lock(&first, weight).unwrap();
    assert_eq!(bag.first_free(Container::Inventory), Some(inv(2)));
    assert_eq!(bag.reserve().gold_out, 60);

    // A second purchase of the same tick cannot spend the held gold...
    assert_eq!(
        refused(&bag, 100, &content, buy(new_sword(), 60, 7)),
        TxnError::NotEnoughGold
    );
    // ...but one the rest covers is planned into the next free slot.
    let second = planned(&bag, 100, &content, buy(new_sword(), 40, 7));
    assert_eq!(
        second.ops(),
        [ItemOp::Create {
            at: inv(2),
            instance: sword(FIRST_DRAFT)
        }]
    );
}

#[test]
fn consume_never_goes_below_zero() {
    let content = content();
    let mut bag = inventory(&[(0, potions(1, 3))], &content);
    let take = |count| TxnAction::Use { at: inv(0), count };
    assert_eq!(
        refused(&bag, 0, &content, take(4)),
        TxnError::NotEnough(inv(0))
    );
    let two = planned(&bag, 0, &content, take(2));
    assert_eq!(two.class(), TxnClass::Consume);
    assert_eq!(
        two.ops(),
        [ItemOp::Decrement {
            at: inv(0),
            serial: ItemSerial(1),
            by: 2
        }]
    );
    bag.apply(&two, &content.items).unwrap();
    assert_eq!(bag.get(inv(0)).map(|i| i.amount), Some(1));
    // The plan was made for a stack of three: against the stack of one it changes nothing.
    assert!(bag.apply(&two, &content.items).is_err());
    assert_eq!(bag.get(inv(0)).map(|i| i.amount), Some(1));
    // The last piece removes the stack; it is never kept with amount 0.
    let last = planned(&bag, 0, &content, take(1));
    bag.apply(&last, &content.items).unwrap();
    assert!(bag.is_empty());

    // Gold: a cost above the balance is refused, never clamped to the balance.
    let pay = |amount| TxnAction::Pay {
        amount: Gold(amount),
        reason: EGoldLossType::GateTeleport,
    };
    assert_eq!(
        refused(&bag, 99, &content, pay(100)),
        TxnError::NotEnoughGold
    );
    let paid = planned(&bag, 100, &content, pay(100));
    assert_eq!(
        (paid.class(), paid.gold_delta(), paid.counterpart()),
        (TxnClass::Consume, -100, Counterpart::None)
    );
}

#[test]
fn receive_over_the_weight_limit_is_refused() {
    let content = content();
    // 30 of 500 carried; a potion weighs 2.
    let bag = inventory(&[(0, sword(1))], &content);
    assert_eq!(bag.total_weight(&content.items), Ok(30));
    planned(&bag, 0, &content, buy(new_potions(235), 0, 7));
    assert_eq!(
        refused(&bag, 0, &content, buy(new_potions(236), 0, 7)),
        TxnError::Overweight
    );
    // What a pending exchange will add counts too.
    let mut held = bag.clone();
    let pending = planned(&held, 0, &content, buy(new_potions(200), 0, 7));
    let weight = pending.weight_in(&held, &content.items);
    assert_eq!(weight, 400);
    held.lock(&pending, weight).unwrap();
    assert_eq!(
        refused(&held, 0, &content, buy(new_potions(36), 0, 7)),
        TxnError::Overweight
    );
    planned(&held, 0, &content, buy(new_potions(35), 0, 7));
}

#[test]
fn gold_over_the_cap_is_refused_not_clamped() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10))], &content);
    // 990 + 10 is exactly the cap; one more is refused, and nothing is planned for "the part
    // that fits".
    let at_cap = planned(&bag, 990, &content, sell(inv(0), 1, 10));
    assert_eq!(at_cap.gold_delta(), 10);
    assert_eq!(
        refused(&bag, 990, &content, sell(inv(0), 1, 11)),
        TxnError::GoldCap
    );
    assert_eq!(
        refused(&bag, i64::MAX, &content, sell(inv(0), 1, 1)),
        TxnError::GoldCap,
        "an overflowing sum is a refusal, never a wrapped balance"
    );
    // What a pending exchange will give counts against the cap.
    let mut held = bag.clone();
    held.lock(&at_cap, 0).unwrap();
    let more = TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: Vec::new(),
        gold_delta: 1,
        reason: EconomyReason::Gold(EGoldLossType::NpcDrop),
        counterpart: Counterpart::Ground,
    });
    assert_eq!(refused(&held, 990, &content, more), TxnError::GoldCap);
}

#[test]
fn zero_negative_or_overflowing_counts_are_refused() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10)), (1, sword(2))], &content);
    // On the wire a count is an i32.
    assert_eq!(count_from_wire(0), Err(TxnError::ZeroCount));
    assert_eq!(count_from_wire(-1), Err(TxnError::NegativeCount));
    assert_eq!(count_from_wire(i32::MIN), Err(TxnError::NegativeCount));
    assert_eq!(count_from_wire(9999), Ok(9999));

    for action in [
        TxnAction::Use {
            at: inv(0),
            count: 0,
        },
        TxnAction::Split {
            from: inv(0),
            to: inv(3),
            count: 0,
        },
        sell(inv(0), 0, 1),
        buy(new_potions(0), 1, 7),
    ] {
        assert_eq!(refused(&bag, 100, &content, action), TxnError::ZeroCount);
    }
    // More than the stack holds, and counts that would overflow.
    assert_eq!(
        refused(&bag, 0, &content, sell(inv(0), 11, 1)),
        TxnError::NotEnough(inv(0))
    );
    assert_eq!(
        refused(&bag, 0, &content, sell(inv(0), u32::MAX, 1)),
        TxnError::NotEnough(inv(0))
    );
    assert_eq!(
        refused(&bag, 100, &content, buy(new_potions(MAX_STACK + 1), 1, 7)),
        TxnError::StackOverflow
    );
    assert_eq!(
        refused(&bag, 100, &content, buy(new_potions(u32::MAX), 1, 7)),
        TxnError::StackOverflow
    );
    // A single item is one piece.
    let two_swords = NewItem {
        amount: 2,
        ..new_sword()
    };
    assert_eq!(
        refused(&bag, 100, &content, buy(two_swords, 1, 7)),
        TxnError::NotStackable
    );
    // Gold amounts.
    for amount in [0, -5, i64::MIN] {
        let pay = TxnAction::Pay {
            amount: Gold(amount),
            reason: EGoldLossType::ItemRepair,
        };
        assert_eq!(refused(&bag, 100, &content, pay), TxnError::ZeroGold);
    }
    assert_eq!(
        refused(&bag, 100, &content, buy(new_potions(1), i64::MAX, 7)),
        TxnError::NotEnoughGold
    );
}
