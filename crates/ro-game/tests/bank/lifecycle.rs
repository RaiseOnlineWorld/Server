//! The bank beside the rest of the character: pieces used in memory, wear, the saves, the 0x31 list, an
//! item whose time passes.

use std::time::Duration;

use ro_game::effect::Effect;
use ro_game::item::{TxnAction, TxnId, TxnRequest, plan};
use ro_game::magic::Landing;
use ro_game::magic::landing::LandingItem;
use ro_game::unit::UnitRef;
use ro_protocol::enums::{EItemDeleteOperationType, EquipmentType};

use super::*;

/// K173 (1), G-P3-144: pieces used in memory of the stack deposited, and of the stack a withdrawal
/// joins, are written first in the operation's own transaction.
#[tokio::test]
async fn a_bank_operation_carries_the_pieces_used_in_memory() {
    let mut b = at_the_bank().await;
    b.set_items(&[(inv(0), potions(1, 40)), (bank(0), potions(2, 5))]);
    use_potions(&mut b, 3);
    assert_eq!(b.player().inventory.get(inv(0)).unwrap().amount, 37);
    let (record, _) = b.carried_out((DEPOSIT, 0, 0, 10)).await;
    let carried: Vec<(i64, i32, i32)> = record
        .carried
        .iter()
        .map(|c| (c.serial, c.at.slot_number, c.by))
        .collect();
    assert_eq!(carried, [(1, 0, 3)]);
    assert!(b.player().consumed().is_empty(), "written, not kept");
    use_potions(&mut b, 2);
    let (record, _) = b.carried_out((WITHDRAW, 0, 0, 15)).await;
    assert_eq!(record.carried.len(), 1);
    assert_eq!(record.carried[0].by, 2);
    assert_eq!(b.player().inventory.get(inv(0)).unwrap().amount, 40);
    // A refused commit gives them back for the next write.
    use_potions(&mut b, 4);
    assert!(b.ask((DEPOSIT, 0, 0, 1)).await.is_empty());
    b.answer(Err(ItemTxnFailure::Conflict));
    assert_eq!(b.player().consumed().pending_of(ItemSerial(1)), 4);
}

/// Uses `count` potions in memory, as a cast's landing does.
fn use_potions(b: &mut Bank, count: u32) {
    let (viewer, now) = (b.h.viewer, b.h.clock.now());
    let landing = Landing {
        caster: UnitRef::Player(viewer),
        // A magic the content does not hold: the landing judges and takes its item alone.
        magic: ro_content::MagicId(1),
        at: now,
        mana_cost: 0,
        item: Some(LandingItem {
            player: viewer,
            item: POTION,
            count,
            slot: None,
            records_at: 0,
        }),
        buff_gate: None,
        revives_caster: false,
        effects: Vec::new(),
        open_cast: None,
        release: false,
    };
    b.h.instance
        .apply(&mut vec![Effect::CastLanding(Box::new(landing))]);
    b.no_job();
}

fn planned(b: &Bank, action: TxnAction) -> ro_game::item::ItemTxn {
    let player = b.player();
    plan(
        &player.inventory,
        player.gold,
        &b.content.items,
        &b.h.instance.txn_limits(b.h.viewer).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action,
        },
    )
    .unwrap()
}

/// K171 (1): the wear of an item is kept in memory for the character's saves, and no save reaches the
/// bank: the deposit writes the duration with the item, or the sword would come back unworn.
#[tokio::test]
async fn a_worn_item_takes_its_wear_into_the_bank() {
    let mut b = at_the_bank().await;
    let worn = ItemInstance {
        duration: 40,
        ..sword(1)
    };
    b.set_items(&[(inv(0), worn)]);
    b.player_mut().duration_changed(ItemSerial(1));
    assert_eq!(b.player().changed_durations().len(), 1, "vacuum guard");
    let (record, answer) = b.carried_out((DEPOSIT, 0, 0, 1)).await;
    assert!(
        matches!(
            record.ops[..],
            [
                ro_db::ItemOpRecord::SetDuration {
                    serial: 1,
                    to: 40,
                    ..
                },
                ro_db::ItemOpRecord::Move { serial: 1, .. },
            ]
        ),
        "{:?}",
        record.ops
    );
    assert_eq!(answer.bank_item.unwrap().duration, 40);
    assert!(
        b.player().changed_durations().is_empty(),
        "a save names no item of the bank"
    );
    b.carried_out((WITHDRAW, 0, 0, 1)).await;
    assert_eq!(b.player().inventory.get(inv(0)).unwrap().duration, 40);
    assert_eq!(b.player().changed_durations().len(), 1);
}

/// A save beside a waiting deposit names no duration of the deposited item: the deposit writes it, and
/// after its commit the item is the account's. A refused deposit leaves it to the next save.
#[tokio::test]
async fn a_save_beside_a_waiting_deposit_leaves_its_duration_alone() {
    for (answer, named) in [(Ok(()), vec![]), (Err(ItemTxnFailure::Conflict), vec![1])] {
        let mut b = at_the_bank().await;
        let worn = ItemInstance {
            duration: 40,
            ..sword(1)
        };
        b.set_items(&[(inv(0), worn), (inv(1), sword(2))]);
        b.player_mut().duration_changed(ItemSerial(1));
        b.player_mut().duration_changed(ItemSerial(2));
        let serials = |b: &Bank| -> Vec<i64> {
            let changed = b.player().changed_durations();
            changed.iter().map(|set| set.serial).collect()
        };
        assert_eq!(serials(&b), [1, 2], "vacuum guard");
        assert!(b.ask((DEPOSIT, 0, 0, 1)).await.is_empty());
        assert_eq!(serials(&b), [2], "while the deposit waits");
        b.answer(answer);
        let expected: Vec<i64> = named.into_iter().chain([2]).collect();
        assert_eq!(serials(&b), expected, "{answer:?}");
    }
}

/// A repair is written behind: until its answer its duration may never have been paid for. The sword
/// stays out of the bank meanwhile, where that duration would be written with it.
#[tokio::test]
async fn a_sword_whose_repair_is_unanswered_stays_out_of_the_bank() {
    let mut b = at_the_bank().await;
    let worn = ItemInstance {
        duration: 40,
        ..sword(1)
    };
    b.set_items(&[(inv(0), worn), (inv(1), sword(2))]);
    let txn = planned(
        &b,
        TxnAction::Repair {
            at: inv(0),
            to: 100,
            price: Gold(5),
        },
    );
    let viewer = b.h.viewer;
    b.h.instance.apply(&mut vec![Effect::ItemTxn {
        player: viewer,
        txn,
    }]);
    let repair = b.next_job();
    assert!(!b.player().is_busy(), "the busy check does not decide");
    b.refused((DEPOSIT, 0, 0, 1), Some("You are busy right now!"))
        .await;
    // The other sword goes in; a player's answers are read oldest first, so the repair's comes before.
    assert!(b.ask((DEPOSIT, 0, 1, 1)).await.is_empty());
    let other = b.next_job();
    repair.done.send(Ok(())).unwrap();
    other.done.send(Ok(())).unwrap();
    b.h.tick();
    assert!(b.player().inventory.get(bank(0)).is_some());
    b.carried_out((DEPOSIT, 1, 0, 1)).await;
    assert_eq!(b.player().inventory.get(bank(1)).unwrap().duration, 100);
}

/// The 0x31 list carries every filled bank slot with its index and the gold as decimal text.
// covers: tcp:0x31:inventory_full_sync
#[tokio::test]
async fn the_inventory_sync_lists_the_bank() {
    let mut b = at_the_bank().await;
    b.set_items(&[
        (inv(0), arrows(1, 10)),
        (bank(3), potions(2, 30)),
        (bank(159), sword(3)),
    ]);
    b.player_mut().bank_money = Gold(4321);
    let sync = b.player().inventory_sync().unwrap();
    let listed: Vec<(i32, i32, i32, i64)> = sync
        .bank_inventory_list
        .iter()
        .map(|i| (i.item_num, i.amount, i.slot_number, i.serial_num))
        .collect();
    assert_eq!(listed, [(POTION.0, 30, 3, 0), (SWORD.0, 1, 159, 3)]);
    assert_eq!(sync.bank_money.to_ascii(), Some("4321"));
    assert_eq!((sync.inventory_list.len(), sync.bags_list.len()), (1, 0));
}

/// A costume that ends `secs` seconds from now.
fn timed_cape(b: &Bank, serial: i64, secs: i64) -> ItemInstance {
    ItemInstance {
        expires_at: Some(b.now() + jiff::SignedDuration::from_secs(secs)),
        ..cape(serial)
    }
}

/// K191: a timed item ends in the bank as anywhere else, in the same sweep: one Exchange, one economy
/// row with the expiry's reason, applied after its commit. The client's bank slot is emptied by a swap
/// of the slot with itself, an inventory slot by its own record; the rest of the bank stays.
// covers: rpc:ModularPlayerCharacter_C.SendClinetBankaIslem
#[tokio::test]
async fn a_timed_item_ends_in_the_bank() {
    let mut b = at_the_bank().await;
    let (first, second) = (timed_cape(&b, 7, 2), timed_cape(&b, 8, 2));
    b.set_items(&[
        (bank(70), first),
        (bank(159), second),
        (bank(71), timed_cape(&b, 9, 3600)),
        (bank(72), sword(10)),
        (inv(3), timed_cape(&b, 11, 2)),
    ]);
    b.pass(Duration::from_secs(1));
    b.no_job();
    b.pass(Duration::from_secs(2));
    let before = b.state();
    let mark = b.mark();
    let record = b.answer(Ok(()));
    assert_eq!(before.len(), 5, "nothing went before the commit");
    let expired = i16::from(u8::from(
        EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut,
    ));
    let mut rows: Vec<(i64, i32, i16)> = record
        .log
        .iter()
        .map(|entry| match entry {
            ro_db::EconomyLogEntry::Item {
                serial,
                amount,
                reason,
                ..
            } => (*serial, amount.get(), reason.get()),
            other @ (ro_db::EconomyLogEntry::Gold { .. }
            | ro_db::EconomyLogEntry::Currency { .. }) => panic!("no gold moves: {other:?}"),
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        [(7, -1, expired), (8, -1, expired), (11, -1, expired)]
    );
    let told: Vec<Told> = b
        .calls::<pawn::SendClinetBankaIslemParams>(mark)
        .iter()
        .map(told)
        .collect();
    assert_eq!(
        told,
        [(SWAP, 70, 70, EMPTY, EMPTY), (SWAP, 159, 159, EMPTY, EMPTY)]
    );
    let robbed = b.calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark);
    assert_eq!(robbed.len(), 1);
    assert_eq!((robbed[0].slot, robbed[0].is_remove), (Some(3), true));
    let left: Vec<i64> = b.state().iter().map(|held| held.2).collect();
    assert_eq!(left, [9, 10]);
    assert!(b.player().bank_item_gone(bank(70)).is_ok());
    assert!(
        b.player().bank_item_gone(inv(3)).is_err(),
        "the record names bank slots only"
    );
    b.pass(Duration::from_secs(3));
    b.no_job();
}

/// A timed item a withdrawal holds waits for the withdrawal: it ends in the inventory afterwards, or
/// in the bank when the database refused the withdrawal.
#[tokio::test]
async fn a_timed_item_a_withdrawal_holds_ends_after_it() {
    for (answer, at) in [(Ok(()), inv(0)), (Err(ItemTxnFailure::Conflict), bank(70))] {
        let mut b = at_the_bank().await;
        b.set_items(&[(bank(70), timed_cape(&b, 7, 2))]);
        assert!(b.ask((WITHDRAW, 70, 0, 1)).await.is_empty());
        let withdrawal = b.next_job();
        b.pass(Duration::from_secs(4));
        b.no_job();
        withdrawal.done.send(answer).unwrap();
        b.h.tick();
        assert!(b.player().inventory.get(at).is_some(), "vacuum guard");
        b.pass(Duration::from_secs(2));
        let mark = b.mark();
        let record = b.answer(Ok(()));
        assert_eq!(record.log.len(), 1, "{at:?}");
        assert!(b.state().is_empty());
        let in_bank = b.calls::<pawn::SendClinetBankaIslemParams>(mark).len();
        let in_inventory = b
            .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
            .len();
        let expected = if at == bank(70) { (1, 0) } else { (0, 1) };
        assert_eq!((in_bank, in_inventory), expected, "{at:?}");
    }
}

/// The item a withdrawal holds stops no other one: the removal of what else ended is asked for at its
/// own second and applied after the withdrawal, since a player's exchanges end in their order.
#[tokio::test]
async fn a_held_item_keeps_no_other_ended_item_in_the_bank() {
    let mut b = at_the_bank().await;
    b.set_items(&[
        (bank(70), timed_cape(&b, 7, 2)),
        (bank(71), timed_cape(&b, 8, 2)),
    ]);
    assert!(b.ask((WITHDRAW, 70, 0, 1)).await.is_empty());
    let withdrawal = b.next_job();
    b.pass(Duration::from_secs(4));
    let removal = b.next_job();
    let serials: Vec<i64> = removal
        .record
        .log
        .iter()
        .filter_map(|entry| match entry {
            ro_db::EconomyLogEntry::Item { serial, .. } => Some(*serial),
            ro_db::EconomyLogEntry::Gold { .. } | ro_db::EconomyLogEntry::Currency { .. } => None,
        })
        .collect();
    assert_eq!(serials, [8], "only the free one");
    let mark = b.mark();
    withdrawal.done.send(Ok(())).unwrap();
    removal.done.send(Ok(())).unwrap();
    b.h.tick();
    let told: Vec<Told> = b
        .calls::<pawn::SendClinetBankaIslemParams>(mark)
        .iter()
        .map(told)
        .collect();
    assert_eq!(told.len(), 2, "{told:?}");
    assert_eq!(told[1], (SWAP, 71, 71, EMPTY, EMPTY));
}

/// Nothing but the bank's own requests reaches the bank: an item in it is not worn and weighs
/// nothing, and the equipment stays out of it.
#[tokio::test]
async fn the_bank_is_neither_carried_nor_worn() {
    let mut b = at_the_bank().await;
    let hand = ro_game::equipment::equipment_slot(EquipmentType::WeaponRight).unwrap();
    b.set_items(&[(bank(6), sword(1)), (hand, sword(2))]);
    assert_eq!(b.player().weight.carried, SWORD_WEIGHT);
    assert_eq!(b.player().wire_equipment().unwrap()[6].serial, 2);
    assert!(
        b.player()
            .update_inventory()
            .unwrap()
            .items_array
            .unwrap()
            .is_empty()
    );
}
