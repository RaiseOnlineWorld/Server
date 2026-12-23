//! Items that hold several uses in one piece (`Kind` 255, a scroll of 30 or a potion pack of 1000):
//! the official consume takes the count from `Duration` (0x1457AF1B0; K141, final review C-1).

use super::*;

fn pack(serial: i64, uses: i32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), PACK, 1, uses)
}

/// A world whose hero holds `packs` from slot 0 on.
fn world_with(packs: &[ItemInstance]) -> World {
    let mut w = world();
    let content = content();
    let items: Vec<(u16, ItemInstance)> = (0..).zip(packs.iter().copied()).collect();
    let hero = w.hero;
    w.instance.player_mut(hero).unwrap().inventory = inventory(&items, &content);
    w
}

/// The packs in the inventory: slot, serial, uses left.
fn packs(w: &World) -> Vec<(u16, i64, i32)> {
    w.player()
        .inventory
        .iter(Container::Inventory)
        .inspect(|(_, item)| assert_eq!(item.amount, 1))
        .map(|(at, item)| (at.index(), item.serial.0, item.duration))
        .collect()
}

fn durations(w: &World) -> Vec<(i64, i32)> {
    w.player()
        .snapshot()
        .item_durations
        .iter()
        .map(|set| (set.serial, set.duration))
        .collect()
}

#[test]
fn a_use_takes_one_of_the_uses_a_piece_holds_and_queues_no_job() {
    let mut w = world_with(&[pack(1, 1000)]);
    w.land_item(PACK, 1, Some(inv(0)));
    assert_eq!(packs(&w), [(0, 1, 999)]);
    w.land_item(PACK, 1, None);
    assert_eq!(packs(&w), [(0, 1, 998)]);
    w.no_job();
    assert!(w.kept().is_empty(), "no piece left the slot");
    assert_eq!(durations(&w), [(1, 998)], "the saves write what is left");
}

#[test]
fn the_last_use_removes_the_piece() {
    let mut w = world_with(&[pack(1, 2)]);
    w.land_item(PACK, 1, Some(inv(0)));
    w.land_item(PACK, 1, Some(inv(0)));
    assert!(packs(&w).is_empty());
    w.no_job();
    assert_eq!(w.kept(), [(1, 0, 1)], "the next write removes its row");
    assert!(durations(&w).is_empty());
    // A use of nothing changes nothing.
    w.land_item(PACK, 1, None);
    assert_eq!(w.kept(), [(1, 0, 1)]);
}

#[test]
fn uses_come_from_the_lowest_piece_first_and_never_from_more_than_there_are() {
    let mut w = world_with(&[pack(1, 2), pack(2, 5)]);
    w.land_item(PACK, 8, None);
    assert_eq!(packs(&w), [(0, 1, 2), (1, 2, 5)], "7 uses pay no 8");
    w.land_item(PACK, 3, Some(inv(0)));
    assert_eq!(packs(&w), [(0, 1, 2), (1, 2, 5)], "the named piece alone");
    w.land_item(PACK, 3, None);
    assert_eq!(packs(&w), [(1, 2, 4)]);
    // A piece without a use left pays nothing.
    let mut w = world_with(&[pack(1, 0)]);
    w.land_item(PACK, 1, None);
    w.land_item(PACK, 1, Some(inv(0)));
    assert_eq!(packs(&w), [(0, 1, 0)]);
}

/// The record the client writes into the slot's `Duration` for a kind-255 item (0x1457C4900).
#[test]
fn the_client_hears_the_uses_that_are_left() {
    let content = content();
    let mut held = inventory(&[(0, pack(1, 1000)), (1, potions(2, 40))], &content);
    let mut player = common::player(&common::warrior_row(), 1);
    let mut heard = Vec::new();
    for item in [PACK, POTION] {
        let txn = planned(&held, 0, &content, TxnAction::UseOf { item, count: 1 });
        let changes = held.apply(&txn, &content.items).unwrap();
        player.inventory = held.clone();
        for change in &changes {
            let call = player.item_robbed(change).unwrap();
            heard.push((call.slot, call.amount, call.is_remove));
        }
    }
    assert_eq!(
        heard,
        [(Some(0), Some(999), false), (Some(1), Some(39), false)]
    );
}

#[test]
fn two_pieces_with_uses_never_become_one() {
    for (first, second) in [(1000, 500), (1000, 1000)] {
        let mut w = world_with(&[pack(1, first), pack(2, second)]);
        w.start(TxnAction::Move {
            from: inv(0),
            to: inv(1),
        });
        assert_eq!(packs(&w), [(0, 2, second), (1, 1, first)], "they swap");
        let player = w.player();
        let merge = TxnAction::Merge {
            from: inv(0),
            to: inv(1),
        };
        assert_eq!(
            refused(&player.inventory, 0, &w.content, merge),
            TxnError::NotStackable
        );
        let split = TxnAction::Split {
            from: inv(0),
            to: inv(5),
            count: 1,
        };
        assert_eq!(
            refused(&player.inventory, 0, &w.content, split),
            TxnError::NotStackable
        );
    }
}

/// A use that travels as a queued Consume (a reset item, a revive stone): the stored duration
/// becomes what is left, the last use deletes the row; no economy row either way.
#[test]
fn a_queued_use_writes_the_uses_left() {
    let mut w = world_with(&[pack(1, 2)]);
    let one = || TxnAction::UseOf {
        item: PACK,
        count: 1,
    };
    w.start(one());
    let used = w.next_job();
    assert!(
        matches!(
            used.record.ops[..],
            [ItemOpRecord::SetDuration {
                serial: 1,
                to: 1,
                ..
            }]
        ),
        "{:?}",
        used.record.ops
    );
    assert!(used.record.log.is_empty());
    used.done.send(Ok(())).unwrap();
    w.tick();
    w.start(one());
    let last = w.next_job();
    assert!(
        matches!(
            last.record.ops[..],
            [ItemOpRecord::Delete {
                serial: 1,
                amount: 1,
                ..
            }]
        ),
        "{:?}",
        last.record.ops
    );
    assert!(last.record.log.is_empty());
    assert!(packs(&w).is_empty());
}

/// Two uses planned against one state both count: the second one is no free use.
#[test]
fn two_uses_planned_in_one_tick_take_two() {
    let mut w = world_with(&[pack(1, 10)]);
    let one = TxnAction::UseOf {
        item: PACK,
        count: 1,
    };
    let txns = [(); 2].map(|()| planned(&w.player().inventory, 100, &w.content, one.clone()));
    for txn in txns {
        w.propose(txn);
    }
    assert_eq!(packs(&w), [(0, 1, 8)]);
}

/// M-6: the sweep of ended items waits while the database is unreachable; a stack whose time is
/// over pays no use meanwhile, whoever asks.
#[test]
fn a_stack_whose_time_is_over_pays_no_use() {
    let mut w = world();
    let now = jiff::Timestamp::from_millisecond(w.clock.unix_millis()).unwrap();
    let ended = |serial, at| ItemInstance {
        expires_at: Some(at),
        ..potions(serial, 5)
    };
    let later = now + jiff::SignedDuration::from_secs(1);
    let content = content();
    let hero = w.hero;
    w.instance.player_mut(hero).unwrap().inventory =
        inventory(&[(0, ended(1, now)), (1, ended(2, later))], &content);
    w.land_item(POTION, 1, None);
    assert_eq!(w.kept(), [(2, 1, 1)], "the ended stack is passed over");
    w.land_item(POTION, 5, None);
    assert_eq!(w.kept(), [(2, 1, 1)], "four are left, not nine");
}
