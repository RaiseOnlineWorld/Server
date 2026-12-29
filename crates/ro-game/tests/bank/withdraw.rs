//! Operations 0 (`BankaToInventory`) and 1 (`BankaToBanka`).

use super::*;

const BAG: Container = Container::Inventory;
const VAULT: Container = Container::Bank;

/// A single item goes to the wished slot or the first empty one; a stack joins its kind or takes the
/// first empty slot whatever was wished; a part of a stack is split off.
// covers: rpc:ModularPlayerCharacter_C.ServerBankaIslem rpc:ModularPlayerCharacter_C.SendClinetBankaIslem
#[tokio::test]
async fn a_withdrawal_moves_splits_and_merges() {
    let mut b = at_the_bank().await;
    b.set_items(&[
        (bank(9), sword(1)),
        (bank(10), sword(2)),
        (bank(40), potions(3, 40)),
    ]);
    let (record, answer) = b.carried_out((WITHDRAW, 9, 6, 1)).await;
    assert_eq!(told(&answer), (WITHDRAW, 9, 6, EMPTY, (SWORD.0, 1, 1)));
    assert_eq!(
        answer.target_item.as_ref().unwrap().slot_number,
        6,
        "the client writes a withdrawn item to its SlotNumber"
    );
    assert_eq!(rows(&record), [(1, 1)]);
    let (_, answer) = b.carried_out((WITHDRAW, 10, 6, 1)).await;
    assert_eq!(answer.target_slot.unwrap_or(0), 0, "slot 6 is taken");
    assert_eq!(b.player().weight.carried, 2 * SWORD_WEIGHT);

    // 15 of 40, wished into slot 20: the first empty slot, a new serial.
    let (record, answer) = b.carried_out((WITHDRAW, 40, 20, 15)).await;
    assert_eq!(
        told(&answer),
        (WITHDRAW, 40, 1, (POTION.0, 25, 0), (POTION.0, 15, 0))
    );
    assert_eq!(rows(&record), [(5_000, 15)]);
    // The rest joins that stack, whatever slot was wished.
    let (record, _) = b.carried_out((WITHDRAW, 40, 20, 25)).await;
    assert_eq!(rows(&record), [(5_000, 25)]);
    assert_eq!(
        b.state(),
        [
            (BAG, 0, 2, SWORD.0, 1),
            (BAG, 1, 5_000, POTION.0, 40),
            (BAG, 6, 1, SWORD.0, 1),
        ]
    );
}

/// Protected items (flags 100, 112, 113) leave the bank as they entered it, the user's decision
/// K193 (1); they stay protected.
#[tokio::test]
async fn a_protected_item_leaves_the_bank_protected() {
    let mut b = at_the_bank().await;
    for flag in [
        ItemFlag::ItemFlagSealedNone,
        ItemFlag::ItemFlagSealedSoulbound,
        ItemFlag::ItemFlagSealedSoulboundlock,
    ] {
        b.set_items(&[(bank(9), flagged(sword(1), flag))]);
        b.carried_out((WITHDRAW, 9, 6, 1)).await;
        let held = b.player().inventory.get(inv(6)).expect("withdrawn");
        assert_eq!(held.flag, flag);
        assert!(b.player().inventory.get(bank(9)).is_none());
    }
}

/// The test-shop mark and its flag go with every piece, through a split on the way in and one on the
/// way out, and marked pieces never join unmarked ones.
#[tokio::test]
async fn test_shop_pieces_keep_their_mark_through_the_bank() {
    let mut b = at_the_bank().await;
    let marked = ItemInstance {
        is_test_shop_item: true,
        ..flagged(potions(1, 40), ItemFlag::ItemFlagNotTrademerchant)
    };
    b.set_items(&[(inv(0), marked), (inv(1), potions(2, 5))]);
    b.carried_out((DEPOSIT, 0, 0, 15)).await;
    b.carried_out((DEPOSIT, 0, 1, 5)).await;
    b.carried_out((WITHDRAW, 0, 0, 6)).await;
    let marks = |container| -> Vec<(u32, bool, bool)> {
        b.player()
            .inventory
            .iter(container)
            .map(|(_, item)| {
                let flag = item.flag == ItemFlag::ItemFlagNotTrademerchant;
                (item.amount, item.is_test_shop_item, flag)
            })
            .collect()
    };
    assert_eq!(marks(VAULT), [(9, true, true), (5, false, false)]);
    assert_eq!(marks(BAG), [(31, true, true)]);
}

/// Until its commit a withdrawal reserves the weight it adds, so nothing else takes the room beside
/// it: a whole item, a part of a stack, and pieces that join a stack. A deposit and a swap add none.
#[tokio::test]
async fn a_waiting_withdrawal_reserves_its_weight() {
    let mut b = at_the_bank().await;
    let (swords, potion) = (SWORD_WEIGHT.unsigned_abs(), POTION_WEIGHT.unsigned_abs());
    for (ask, reserved) in [
        ((WITHDRAW, 0, 5, 1), swords),
        ((WITHDRAW, 1, 5, 7), 7 * potion),
        ((DEPOSIT, 9, 0, 1), 0),
        ((SWAP, 0, 1, 0), 0),
    ] {
        for joined in [false, true] {
            let mut items = vec![
                (bank(0), sword(1)),
                (bank(1), potions(2, 10)),
                (inv(0), sword(3)),
            ];
            if joined {
                items.push((inv(1), potions(4, 10)));
            }
            b.set_items(&items);
            assert!(b.ask(ask).await.is_empty(), "{ask:?}");
            assert_eq!(
                b.player().inventory.reserve().weight_in,
                reserved,
                "{ask:?}"
            );
            b.answer(Ok(()));
            assert_eq!(b.player().inventory.reserve().weight_in, 0, "{ask:?}");
        }
    }
}

/// The item rows of a withdrawal as (serial, pieces).
fn rows(record: &ItemTxnRecord) -> Vec<(i64, i32)> {
    record
        .log
        .iter()
        .map(|entry| match entry {
            ro_db::EconomyLogEntry::Item {
                serial,
                amount,
                reason,
                ..
            } => {
                assert_eq!(reason.get(), 1003, "ServerEconomyReason::BankWithdrawal");
                (*serial, amount.get())
            }
            other @ (ro_db::EconomyLogEntry::Gold { .. }
            | ro_db::EconomyLogEntry::Currency { .. }) => panic!("no gold moved: {other:?}"),
        })
        .collect()
}

/// Every refusal of a withdrawal, in the official order.
#[tokio::test]
async fn a_bad_withdrawal_is_refused_with_the_official_text() {
    let mut b = at_the_bank().await;
    let bank_index = Some("Your bank item's index is not correct");
    let bag_index = Some("Your bag item's index is not correct");
    let count = Some("Your inventory item count is not correct");
    let heavy = Some("Item weight is too much!");
    b.set_items(&[(bank(0), potions(1, 300)), (bank(1), arrows(2, 10))]);
    for (ask, expected) in [
        ((WITHDRAW, -1, 0, 1), bank_index),
        ((WITHDRAW, 160, 0, 1), bank_index),
        ((WITHDRAW, 0, -1, 1), bag_index),
        ((WITHDRAW, 0, 32, 1), bag_index),
        ((WITHDRAW, 0, 0, 0), None),
        ((WITHDRAW, 0, 0, -5), None),
        ((WITHDRAW, 0, 0, 301), count),
        ((WITHDRAW, 7, 0, 1), count),
        // 251 potions weigh 502 of 500.
        ((WITHDRAW, 0, 0, 251), heavy),
    ] {
        b.refused(ask, expected).await;
    }
    assert!((b.violations("malformed_packet") - 4.0).abs() < 0.5);
    b.carried_out((WITHDRAW, 0, 0, 250)).await;

    // No slot: 32 capes without weight fill the inventory.
    let full = |item: fn(i64) -> ItemInstance| {
        (0..32u16)
            .map(|i| (inv(i), item(100 + i64::from(i))))
            .collect::<Vec<_>>()
    };
    let mut items = full(cape);
    items.extend([(bank(0), cape(1)), (bank(1), arrows(2, 10))]);
    b.set_items(&items);
    b.refused((WITHDRAW, 0, 0, 1), heavy).await;
    b.refused((WITHDRAW, 1, 0, 1), heavy).await;

    // The stack of the kind has no room: nothing is put beside it.
    b.set_items(&[(inv(3), arrows(1, MAX_STACK - 4)), (bank(0), arrows(2, 10))]);
    b.refused((WITHDRAW, 0, 0, 5), heavy).await;
    // The pieces of the wished slot count whatever lies there.
    b.refused((WITHDRAW, 0, 3, 5), heavy).await;
    b.set_items(&[
        (
            inv(3),
            flagged(arrows(1, MAX_STACK - 4), ItemFlag::ItemFlagNotSelling),
        ),
        (bank(0), potions(2, 10)),
    ]);
    b.refused((WITHDRAW, 0, 3, 5), Some("Item Max Limit!"))
        .await;
    b.carried_out((WITHDRAW, 0, 3, 4)).await;
    assert_eq!(b.player().inventory.get(inv(0)).unwrap().amount, 4);
}

/// K403 (1): beside `SendClinetBankaIslem` each carried-out move sends its own record with the same two slots:
/// `BankaToBankaMoveClinet` for a swap in the bank, `ClientBankaToInventory` for pieces between the bank and
/// the inventory, either way. A refusal sends neither.
// covers: rpc:ModularPlayerCharacter_C.BankaToBankaMoveClinet rpc:ModularPlayerCharacter_C.ClientBankaToInventory
#[tokio::test]
async fn each_move_also_sends_its_own_record() {
    let mut b = at_the_bank().await;
    b.set_items(&[(bank(0), potions(1, 5)), (bank(33), potions(2, 7))]);

    let mark = b.mark();
    let (_, answer) = b.carried_out((SWAP, 0, 33, 0)).await;
    let swaps = b.calls::<pawn::BankaToBankaMoveClinetParams>(mark);
    let [swap] = &swaps[..] else {
        panic!("one swap record: {swaps:?}");
    };
    assert_eq!(
        (swap.drop_banka_slot, swap.slot),
        (answer.bank_slot_index, answer.target_slot)
    );
    assert_eq!(
        (&swap.drop_slot_info, &swap.slot_info),
        (&answer.bank_item, &answer.target_item)
    );
    assert_eq!(swap.drop_slot_info.as_ref().unwrap().item_num, POTION.0);
    assert!(
        b.calls::<pawn::ClientBankaToInventoryParams>(mark)
            .is_empty(),
        "a swap in the bank is no bank-and-bag move"
    );

    let mark = b.mark();
    let (_, answer) = b.carried_out((WITHDRAW, 33, 6, 5)).await;
    let moves = b.calls::<pawn::ClientBankaToInventoryParams>(mark);
    let [taken] = &moves[..] else {
        panic!("one bank-and-bag record: {moves:?}");
    };
    assert_eq!(
        (taken.bank_slot_index, taken.inventory_slot_index),
        (answer.bank_slot_index, answer.target_slot)
    );
    assert_eq!(
        (&taken.bank_item, &taken.inventory_item),
        (&answer.bank_item, &answer.target_item)
    );
    assert!(
        b.calls::<pawn::BankaToBankaMoveClinetParams>(mark)
            .is_empty()
    );

    let mark = b.mark();
    b.carried_out((DEPOSIT, 33, 0, 5)).await;
    assert_eq!(
        b.calls::<pawn::ClientBankaToInventoryParams>(mark).len(),
        1,
        "a deposit too"
    );

    let mark = b.mark();
    b.refused((SWAP, 34, 34, 0), None).await;
    assert!(
        b.calls::<pawn::BankaToBankaMoveClinetParams>(mark)
            .is_empty()
    );
    assert!(
        b.calls::<pawn::ClientBankaToInventoryParams>(mark)
            .is_empty()
    );
}

/// Two bank slots change places whatever they hold: two items, one and none; stacks never merge here.
#[tokio::test]
async fn two_bank_slots_change_places() {
    let mut b = at_the_bank().await;
    b.set_items(&[(bank(0), potions(1, 5)), (bank(33), potions(2, 7))]);
    let (record, answer) = b.carried_out((SWAP, 0, 33, 0)).await;
    assert_eq!(
        told(&answer),
        (SWAP, 0, 33, (POTION.0, 7, 0), (POTION.0, 5, 0))
    );
    assert!(record.log.is_empty(), "the owner stays: no log row");
    let (_, answer) = b.carried_out((SWAP, 159, 0, 0)).await;
    assert_eq!(told(&answer), (SWAP, 159, 0, (POTION.0, 7, 0), EMPTY));
    let (_, answer) = b.carried_out((SWAP, 33, 34, 3)).await;
    assert_eq!(told(&answer), (SWAP, 33, 34, EMPTY, (POTION.0, 5, 0)));
    assert_eq!(
        b.state(),
        [(VAULT, 34, 1, POTION.0, 5), (VAULT, 159, 2, POTION.0, 7)]
    );
    let bank_index = Some("Your bank item's index is not correct");
    for (ask, expected) in [
        ((SWAP, 34, 34, 0), None),
        ((SWAP, 1, 2, 0), None),
        ((SWAP, -1, 34, 0), bank_index),
        ((SWAP, 160, 34, 0), bank_index),
        ((SWAP, 34, -1, 0), bank_index),
        ((SWAP, 34, 160, 0), bank_index),
    ] {
        b.refused(ask, expected).await;
    }
}

/// Phase 4 closing audit A-11 (P9-323): "Your Inventory is full" (`udp.bank.text.inventory_full`) answers a
/// withdrawal that passes the weight and the bag's room check but finds no slot: a full inventory whose
/// stack of the kind does not stack with the bank's pieces (another flag). The weight is judged first: the
/// same withdrawal one piece heavier is told "too heavy". With one slot free it is carried out (vacuum
/// guard).
#[tokio::test]
async fn a_withdrawal_without_a_slot_is_told_the_inventory_is_full_after_the_weight() {
    let mut b = at_the_bank().await;
    let heavy = Some(ro_protocol::facts::UDP_BANK_TEXT_TOO_HEAVY);
    let full = Some(ro_protocol::facts::UDP_BANK_TEXT_INVENTORY_FULL);
    // 5 potions carried (10 of 500): 245 more reach 500, 246 pass it.
    let (fits, too_many) = (245, 246);
    let items = |free_slot: bool| {
        let last = if free_slot { 31u16 } else { 32 };
        let mut items: Vec<(SlotRef, ItemInstance)> = (1..last)
            .map(|i| (inv(i), cape(100 + i64::from(i))))
            .collect();
        items.push((inv(0), potions(1, 5)));
        items.push((
            bank(0),
            flagged(potions(2, 300), ItemFlag::ItemFlagNotSelling),
        ));
        items
    };
    b.set_items(&items(false));
    b.refused((WITHDRAW, 0, 0, too_many), heavy).await;
    b.refused((WITHDRAW, 0, 0, fits), full).await;
    b.set_items(&items(true));
    b.carried_out((WITHDRAW, 0, 0, fits)).await;
    assert_eq!(
        b.player().inventory.get(inv(31)).map(|held| held.amount),
        Some(u32::try_from(fits).unwrap()),
        "vacuum guard: the free slot takes the pieces"
    );
}
