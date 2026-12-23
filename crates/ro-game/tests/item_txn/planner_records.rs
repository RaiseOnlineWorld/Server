//! The planner, continued: the test shop marker, pseudo items, serial zero, the reason and
//! counterpart of a record, and the rows an exchange writes.

use super::*;
use ro_protocol::enums::ServerEconomyReason;

#[test]
fn test_shop_item_cannot_be_sold_or_dropped() {
    let content = content();
    let marked = ItemInstance {
        is_test_shop_item: true,
        flag: ItemFlag::ItemFlagNotTrademerchant,
        ..potions(1, 10)
    };
    let mut bag = inventory(&[(0, marked), (1, potions(2, 10))], &content);
    assert_eq!(
        refused(&bag, 0, &content, sell(inv(0), 1, 5)),
        TxnError::TestShopItem
    );
    assert_eq!(
        refused(&bag, 0, &content, give_away(inv(0), 1)),
        TxnError::TestShopItem
    );
    // The same requests for the unmarked stack pass.
    planned(&bag, 0, &content, sell(inv(1), 1, 5));
    planned(&bag, 0, &content, give_away(inv(1), 1));
    // Its owner may use, move and destroy it, and a GM may take it.
    planned(
        &bag,
        0,
        &content,
        TxnAction::Use {
            at: inv(0),
            count: 1,
        },
    );
    planned(&bag, 0, &content, TxnAction::Destroy { at: inv(0) });
    let gm_takes = TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: vec![Give {
            at: inv(0),
            count: 10,
        }],
        gold_delta: 0,
        reason: EconomyReason::ItemRemoval(EItemDeleteOperationType::DELETE_OPERATION_GM),
        counterpart: Counterpart::Gm,
    });
    planned(&bag, 0, &content, gm_takes);
    // A stack is found for the pieces that may join it only (review M4).
    assert_eq!(bag.find_stack(&marked, MAX_STACK), Some(inv(0)));
    assert_eq!(bag.find_stack(&potions(9, 1), MAX_STACK), Some(inv(1)));
    // The marker never mixes with unmarked pieces: a move onto the plain stack swaps.
    let onto_plain = planned(
        &bag,
        0,
        &content,
        TxnAction::Move {
            from: inv(0),
            to: inv(1),
        },
    );
    assert_eq!(
        onto_plain.ops(),
        [ItemOp::Swap {
            a: inv(0),
            b: inv(1)
        }]
    );
    // A received test-shop stack does not fill the plain stack either.
    let given = TxnAction::Exchange(Exchange {
        receive: vec![Receive::New(NewItem {
            is_test_shop_item: true,
            flag: ItemFlag::ItemFlagNotTrademerchant,
            ..new_potions(10)
        })],
        give: Vec::new(),
        gold_delta: 0,
        reason: EconomyReason::ItemGain(EGiveItemType::FreeShopReward),
        counterpart: Counterpart::TestShop,
    });
    let txn = planned(&bag, 0, &content, given);
    bag.apply(&txn, &content.items).unwrap();
    assert_eq!(
        bag.get(inv(1)).map(|i| i.amount),
        Some(10),
        "the plain stack"
    );
    assert_eq!(
        bag.get(inv(0)).map(|i| (i.amount, i.is_test_shop_item)),
        Some((20, true)),
        "the marked stack took the marked pieces"
    );
}

#[test]
fn a_pseudo_item_is_never_held_in_a_slot() {
    let content = content();
    let bag = Inventory::new();
    // Coin (`countable` = 2) names gold in content lists: it is received as gold, never as an
    // item instance.
    let coin = NewItem::plain(COIN, 50, 0);
    assert_eq!(
        refused(&bag, 0, &content, buy(coin, 0, 7)),
        TxnError::PseudoItem(COIN)
    );
    let as_gold = TxnAction::Exchange(Exchange {
        receive: Vec::new(),
        give: Vec::new(),
        gold_delta: 50,
        reason: EconomyReason::Gold(EGoldLossType::NpcDrop),
        counterpart: Counterpart::Ground,
    });
    let txn = planned(&bag, 0, &content, as_gold);
    assert!(txn.ops().is_empty());
    assert_eq!(txn.gold_delta(), 50);
    // A row the client cannot reach, an unknown item, a forbidden flag and a bad serial.
    let orphan = NewItem::plain(ORPHAN, 1, 0);
    assert_eq!(
        refused(&bag, 0, &content, buy(orphan, 0, 7)),
        TxnError::UnreachableItem(ORPHAN)
    );
    let unknown = NewItem::plain(ItemId(1), 1, 0);
    assert_eq!(
        refused(&bag, 0, &content, buy(unknown, 0, 7)),
        TxnError::UnknownItem(ItemId(1))
    );
    let unsaved = NewItem {
        flag: ItemFlag::ItemFlagNosaveitem,
        ..new_sword()
    };
    assert_eq!(
        refused(&bag, 0, &content, buy(unsaved, 0, 7)),
        TxnError::ForbiddenFlag
    );
    // An item that exists keeps its serial: one outside 1 ..= 2^63 - 1 is no item.
    for serial in [0, -1] {
        assert_eq!(
            refused(&bag, 0, &content, take_over(sword(serial))),
            TxnError::InvalidSerial
        );
    }
}

#[test]
fn serial_zero_is_never_drawn() {
    let mut counting = CountingSerials::starting_at(0);
    assert_eq!(counting.draw(), ItemSerial(1), "0 is not a serial");
    let mut wrapping = CountingSerials::starting_at(i64::MAX);
    assert_eq!(wrapping.draw(), ItemSerial(i64::MAX));
    assert_eq!(wrapping.draw(), ItemSerial(1), "it wraps past 0");

    let rng = rand::rngs::StdRng::seed_from_u64(58);
    let mut csprng = CsprngSerials::new(Box::new(rng));
    let mut seen = std::collections::BTreeSet::new();
    for _ in 0..10_000 {
        let serial = csprng.draw();
        assert!(serial.is_valid(), "{serial:?} is outside 1 ..= 2^63 - 1");
        seen.insert(serial);
    }
    // 63 random bits: ten thousand draws do not repeat and are not small numbers.
    assert_eq!(seen.len(), 10_000);
    assert!(seen.iter().all(|s| s.0 > 1 << 32));
}

#[test]
fn reason_must_fit_the_sign_of_the_change() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10))], &content);
    let exchange = |receive: bool, give: bool, gold_delta: i64, reason: EconomyReason| {
        TxnAction::Exchange(Exchange {
            receive: if receive {
                vec![Receive::New(new_potions(1))]
            } else {
                Vec::new()
            },
            give: if give {
                vec![Give {
                    at: inv(0),
                    count: 1,
                }]
            } else {
                Vec::new()
            },
            gold_delta,
            reason,
            counterpart: Counterpart::Npc(NpcId(7)),
        })
    };
    let shop = EconomyReason::ItemGain(EGiveItemType::NpcShop);
    let selling = EconomyReason::ItemRemoval(EItemDeleteOperationType::DeleteOperationNpcSelling);
    let drop = EconomyReason::ItemGain(EGiveItemType::MonsterDrop);
    let trade = EconomyReason::Trade;
    let (bank_in, bank_out) = (
        EconomyReason::Server(ServerEconomyReason::BankDeposit),
        EconomyReason::Server(ServerEconomyReason::BankWithdrawal),
    );
    let npc_buy = EconomyReason::Gold(EGoldLossType::NpcBuy);
    let npc_sell = EconomyReason::Gold(EGoldLossType::NpcSell);

    // What fits: (receives, gives, gold, reason).
    for (receive, give, gold, reason) in [
        (true, false, -5, shop),
        (true, false, 0, shop),
        (false, true, 5, selling),
        (false, true, 0, selling),
        (true, false, 0, drop),
        (false, true, 0, bank_in),
        (true, false, 0, bank_out),
        (false, true, 5, trade),
        (true, false, -5, trade),
        (true, true, 0, trade),
        (false, false, -5, trade),
        (false, false, -5, npc_buy),
        (false, false, 5, npc_sell),
    ] {
        let action = exchange(receive, give, gold, reason);
        assert!(
            plan(&bag, Gold(100), &content.items, &LIMITS, request(action)).is_ok(),
            "{reason:?} with receive={receive} give={give} gold={gold} must fit"
        );
    }
    // What does not: a gain reason on a removal, a removal reason on a gain, the wrong gold
    // direction, gold under a reason that moves none, a gold reason with an item, and a change
    // of nothing.
    for (receive, give, gold, reason) in [
        (false, true, 0, shop),
        (true, false, 0, selling),
        (true, false, 5, shop),
        (false, true, -5, selling),
        (true, false, -5, drop),
        (true, false, 0, bank_in),
        (false, true, 0, bank_out),
        (false, true, 5, bank_in),
        (false, false, 0, trade),
        (false, false, 5, npc_buy),
        (false, false, -5, npc_sell),
        (true, false, -5, npc_buy),
        (false, false, 0, npc_buy),
        (true, true, 0, shop),
        (false, false, 0, shop),
    ] {
        let action = exchange(receive, give, gold, reason);
        assert_eq!(
            plan(&bag, Gold(100), &content.items, &LIMITS, request(action)).unwrap_err(),
            TxnError::ReasonMismatch,
            "{reason:?} with receive={receive} give={give} gold={gold} must not fit"
        );
    }
    // A cost is a loss: a reason that names a gain cannot be paid.
    let pay = TxnAction::Pay {
        amount: Gold(5),
        reason: EGoldLossType::NpcSell,
    };
    assert_eq!(refused(&bag, 100, &content, pay), TxnError::ReasonMismatch);
}

// Task 9 review M9: the log rows a transaction writes are typed, so the malformed rows the
// table's check lets through cannot be built.

#[test]
fn a_counterpart_id_exists_only_with_its_kind() {
    assert_eq!(Counterpart::None.log(), None, "no kind, so no id either");
    let npc = Counterpart::Npc(NpcId(77)).log().unwrap();
    assert_eq!(
        (npc.kind, npc.id),
        (u8::from(EconomyCounterpartKind::Npc), Some(77))
    );
    for (counterpart, kind) in [
        (Counterpart::Ground, EconomyCounterpartKind::Ground),
        (Counterpart::Gm, EconomyCounterpartKind::Gm),
        (Counterpart::TestShop, EconomyCounterpartKind::TestShop),
    ] {
        let log = counterpart.log().unwrap();
        assert_eq!((log.kind, log.id), (u8::from(kind), None));
    }
    let player = Counterpart::Player(PARTNER).log().unwrap();
    assert_eq!(
        (player.kind, player.id),
        (u8::from(EconomyCounterpartKind::Player), Some(PARTNER.0))
    );
}

#[test]
fn an_exchange_writes_an_item_row_and_a_gold_row_and_a_rearrange_none() {
    let content = content();
    let bag = inventory(&[(0, potions(1, 10))], &content);
    let at = jiff::Timestamp::from_second(1_800_000_000).unwrap();
    // A purchase that fills the stack and pays 60: one item row with the gain reason, one gold
    // row with the paired gold reason.
    let purchase = planned(&bag, 100, &content, buy(new_potions(5), 60, 77));
    let record = purchase
        .to_record(&bag, &content.items, Some(CAP), at)
        .unwrap();
    assert_eq!(
        record.ops,
        [ItemOpRecord::SetAmount {
            at: ro_db::Place {
                container: 2,
                slot_number: 0
            },
            serial: 1,
            from: 10,
            to: 15
        }]
    );
    let rows: Vec<(bool, i64, i16)> = record
        .log
        .iter()
        .map(|entry| match *entry {
            EconomyLogEntry::Item { amount, reason, .. } => {
                (true, i64::from(amount.get()), reason.get())
            }
            EconomyLogEntry::Gold { delta, reason } => (false, delta.get(), reason.get()),
            EconomyLogEntry::Currency { .. } => panic!("no currency row here"),
        })
        .collect();
    assert_eq!(
        rows,
        [
            (true, 5, i16::from(u8::from(EGiveItemType::NpcShop))),
            (false, -60, i16::from(u8::from(EGoldLossType::NpcBuy))),
        ]
    );
    assert_eq!(
        record.gold.map(|g| (g.delta.get(), g.cap)),
        Some((-60, CAP.0))
    );
    assert_eq!(record.counterpart, Counterpart::Npc(NpcId(77)).log());
    assert_eq!(record.occurred_at, at);

    // A sale: a negative amount with the removal reason and the gold it pays.
    let sale = planned(&bag, 100, &content, sell(inv(0), 10, 50));
    let record = sale.to_record(&bag, &content.items, Some(CAP), at).unwrap();
    assert!(matches!(
        record.log[..],
        [
            EconomyLogEntry::Item { amount, .. },
            EconomyLogEntry::Gold { delta, .. }
        ] if amount.get() == -10 && delta.get() == 50
    ));
    // A server reason is stored in its own range.
    let given = planned(&bag, 100, &content, give_away(inv(0), 4));
    let record = given
        .to_record(&bag, &content.items, Some(CAP), at)
        .unwrap();
    assert!(matches!(
        record.log[..],
        [EconomyLogEntry::Item { amount, reason, .. }]
            if amount.get() == -4 && reason.get() == 1005
    ));
    assert_eq!(record.gold, None);

    // A Rearrange and a Consume of items are not logged (D-8); a Consume of gold is.
    for action in [
        TxnAction::Destroy { at: inv(0) },
        TxnAction::Use {
            at: inv(0),
            count: 1,
        },
    ] {
        let txn = planned(&bag, 100, &content, action);
        let record = txn.to_record(&bag, &content.items, Some(CAP), at).unwrap();
        assert!(record.log.is_empty(), "{:?} is not logged", txn.class());
        assert_eq!(record.counterpart, None);
    }
    let cost = planned(
        &bag,
        100,
        &content,
        TxnAction::Pay {
            amount: Gold(30),
            reason: EGoldLossType::GateTeleport,
        },
    );
    let record = cost.to_record(&bag, &content.items, Some(CAP), at).unwrap();
    assert!(matches!(
        record.log[..],
        [EconomyLogEntry::Gold { delta, reason }]
            if delta.get() == -30 && reason.get() == i16::from(u8::from(EGoldLossType::GateTeleport))
    ));
    // Without a known carry cap a gold change is not written at all.
    assert_eq!(
        cost.to_record(&bag, &content.items, None, at),
        Err(ItemTxnFailure::Unavailable)
    );
}
