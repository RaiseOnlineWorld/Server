//! K191: an item whose time has passed is deleted wherever it lies: worn, in the inventory, in a bag
//! (the end of a worn bag itself is `expiry.rs`).

use std::time::Duration;

use jiff::SignedDuration;
use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::effect::Effect;
use ro_game::item::{
    Counterpart, EconomyReason, Exchange, Give, ItemTxnFailure, TxnAction, TxnId, TxnNotice,
    TxnRequest, plan,
};
use ro_protocol::enums::{EItemDeleteOperationType, EquipmentType, ItemFlag, MmoBagInvOpr};

use super::*;

fn ends(item: ItemInstance, at: Timestamp) -> ItemInstance {
    ItemInstance {
        expires_at: Some(at),
        ..item
    }
}

fn flagged(item: ItemInstance, flag: ItemFlag) -> ItemInstance {
    ItemInstance { flag, ..item }
}

/// The serials a removal's ops delete, sorted.
fn deleted(job: &ItemTxnJob) -> Vec<i64> {
    let mut serials: Vec<i64> = job
        .record
        .ops
        .iter()
        .map(|op| match op {
            ItemOpRecord::Delete { serial, .. } => *serial,
            other => panic!("only deletes: {other:?}"),
        })
        .collect();
    serials.sort_unstable();
    serials
}

/// Worn, in the inventory and in a bag (its tab without a bag): every expired item goes in one
/// Exchange with one economy row each, a sealed, bound, protected or rented one like any other; what
/// has no end or a later one stays. Nothing changes before the commit. Then the client hears each
/// slot: s2c 0x29/0x01 (worn), `UpdateInventoryNativeRobItemClinet` (inventory) and
/// `ClinetBagProcess` with operation 4 and target -1, which clears one bag slot (the client's own
/// handler, 0x145780110).
// covers: rpc:ModularPlayerCharacter_C.ClinetBagProcess rpc:ModularPlayerCharacter_C.UpdateInventoryNativeRobItemClinet tcp:0x29:equip_item_result
#[tokio::test]
async fn every_expired_item_goes_wherever_it_lies() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_secs(5);
    let later = w.now() + SignedDuration::from_hours(1);
    let right = worn(EquipmentType::WeaponRight);
    w.set_items(&[
        (right, ends(sword(1), end)),
        (inv(2), ends(potions(2, 40), end)),
        (
            inv(3),
            ends(flagged(sword(3), ItemFlag::ItemFlagSealed), end),
        ),
        (
            inv(4),
            ends(flagged(sword(4), ItemFlag::ItemFlagSoulboundlock), end),
        ),
        (
            inv(5),
            ends(flagged(sword(5), ItemFlag::ItemFlagLockall), end),
        ),
        (
            inv(6),
            ends(flagged(sword(6), ItemFlag::ItemFlagRented), end),
        ),
        (bag(1, 4), ends(arrows(7, 12), end)),
        (inv(7), ends(arrows(8, 3), later)),
        (inv(8), potions(9, 5)),
        (bag(1, 5), ends(sword(10), later)),
    ]);
    w.pass(Duration::from_secs(3));
    w.no_job();
    w.h.tcp.drain().await;

    let before = w.state();
    w.pass(Duration::from_secs(3));
    let job = w.next_job();
    w.no_job();
    assert_eq!(deleted(&job), vec![1, 2, 3, 4, 5, 6, 7]);
    let reason = i16::from(u8::from(
        EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut,
    ));
    let mut rows: Vec<(i64, i32)> = job
        .record
        .log
        .iter()
        .map(|entry| match entry {
            EconomyLogEntry::Item {
                serial,
                amount,
                reason: code,
                ..
            } => {
                assert_eq!(code.get(), reason);
                (*serial, amount.get())
            }
            EconomyLogEntry::Gold { .. } | EconomyLogEntry::Currency { .. } => {
                panic!("no gold moves")
            }
        })
        .collect();
    rows.sort_unstable();
    assert_eq!(
        rows,
        vec![
            (1, -1),
            (2, -40),
            (3, -1),
            (4, -1),
            (5, -1),
            (6, -1),
            (7, -12)
        ]
    );
    assert_eq!(w.state(), before, "applied after the commit");

    let mark = w.mark();
    job.done.send(Ok(())).unwrap();
    w.h.tick();
    let left: Vec<i64> = w.state().iter().map(|s| s.2).collect();
    assert_eq!(left, vec![8, 9, 10]);
    assert_eq!(w.player().weight.carried, 3 + 5 * POTION_WEIGHT);
    let records: Vec<_> = expiry::equipment_records(&w.h.tcp.drain().await);
    assert_eq!(records.len(), 1);
    assert_eq!(
        (
            records[0].skip_inventory_write,
            records[0].equipped_item.item_num,
            records[0].equipped_item.slot_number
        ),
        (true, 0, i32::from(right.index()))
    );
    let mut robbed: Vec<(Option<i32>, Option<i32>, bool)> = w
        .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
        .into_iter()
        .map(|r| (r.slot, r.amount, r.is_remove))
        .collect();
    robbed.sort_unstable();
    let gone = |slot| (Some(slot), None, true);
    assert_eq!(robbed, vec![gone(2), gone(3), gone(4), gone(5), gone(6)]);
    let cleared = w.calls::<pawn::ClinetBagProcessParams>(mark);
    assert_eq!(cleared.len(), 1);
    assert_eq!(
        addressing(&cleared[0]),
        (MmoBagInvOpr::BagItemRemove, 1, 29, -1),
        "the client clears BagsArray[29] only for the target -1"
    );
}

/// An item a pending exchange holds waits: the sweep leaves it alone until the exchange ended, then
/// deletes what is left of it.
#[tokio::test]
async fn an_item_held_by_a_pending_exchange_waits() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_secs(2);
    w.set_items(&[
        (inv(0), ends(potions(1, 40), end)),
        (inv(1), ends(sword(2), end)),
    ]);
    let player = w.player();
    let txn = plan(
        &player.inventory,
        player.gold,
        &w.content.items,
        &w.h.instance.txn_limits(w.h.viewer).unwrap(),
        TxnRequest {
            id: TxnId::DRAFT,
            character: player.character,
            action: TxnAction::Exchange(Exchange {
                receive: Vec::new(),
                give: vec![Give {
                    at: inv(0),
                    count: 10,
                }],
                gold_delta: 0,
                reason: EconomyReason::Trade,
                counterpart: Counterpart::Player(ro_util::CharacterId(99)),
            }),
        },
    )
    .unwrap();
    let viewer = w.h.viewer;
    w.h.instance.apply(&mut vec![Effect::ItemTxnNoticed {
        player: viewer,
        txn,
        notice: TxnNotice::Changed,
    }]);
    let held = w.next_job();
    w.pass(Duration::from_secs(3));
    let free = w.next_job();
    assert_eq!(deleted(&free), vec![2], "only the free one");
    free.done.send(Ok(())).unwrap();
    w.pass(Duration::from_secs(2));
    w.no_job();
    held.done.send(Ok(())).unwrap();
    // The answer is applied after this tick's sweep, which still sees the held slot.
    w.h.tick();
    w.pass(Duration::from_secs(2));
    let rest = w.next_job();
    assert!(matches!(
        rest.record.ops[..],
        [ItemOpRecord::Delete {
            serial: 1,
            amount: 30,
            ..
        }]
    ));
    rest.done.send(Ok(())).unwrap();
    w.h.tick();
    assert!(w.state().is_empty());
}

/// After a worn item went: its bonus is gone (the maximum HP falls and is sent), the owner and the
/// players who see it get the empty visual of the slot.
// covers: tcp:0x29:equip_item_visual_multicast
#[tokio::test]
async fn an_expired_worn_item_takes_its_bonus_and_its_looks_along() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_secs(2);
    let torso = worn(EquipmentType::Torso);
    w.set_items(&[]);
    let bare = w.player().unit.max_health;
    w.set_items(&[(torso, ends(vest(1), end))]);
    let content = content();
    let now_s = w.now().as_second();
    let viewer = w.h.viewer;
    w.h.instance
        .player_mut(viewer)
        .unwrap()
        .refresh_stats(&content, now_s)
        .unwrap();
    assert_eq!(
        w.player().unit.max_health,
        bare + VEST_HEALTH,
        "vacuum guard: the vest counts"
    );
    // Someone the viewer sees wears one that ends as well.
    let at = w.h.viewer_at() + glam::Vec3::X * 300.0;
    let (other, _) = w.h.subject(at);
    let seen = w.h.instance.player_mut(other).unwrap();
    seen.inventory = Inventory::new();
    seen.inventory
        .place(torso, ends(vest(50), end), false)
        .unwrap();
    let seen_actor = seen.actor_id;
    w.h.update();
    w.h.tcp.drain().await;

    w.pass(Duration::from_secs(3));
    for _ in 0..2 {
        w.next_job().done.send(Ok(())).unwrap();
    }
    w.h.tick();
    assert!(w.player().inventory.get(torso).is_none());
    assert_eq!(w.player().unit.max_health, bare);
    let msgs = w.h.tcp.drain().await;
    assert!(
        msgs.iter()
            .any(|m| matches!(m, TcpMessage::PartyMemberHpUpdate(_))),
        "the lowered maximum is sent"
    );
    let own_actor = w.player().actor_id;
    let mut visuals: Vec<(u64, i32)> = msgs
        .iter()
        .filter_map(|m| match m {
            TcpMessage::EquipItemVisualMulticast(v) => Some((v.actor_id, v.item_id)),
            _ => None,
        })
        .collect();
    visuals.sort_unstable();
    let mut expected = vec![(own_actor.get(), 0), (seen_actor.get(), 0)];
    expected.sort_unstable();
    assert_eq!(visuals, expected, "the emptied slot of both");
}

/// A removal the database refused changes nothing. From then on every item is asked for in a removal of
/// its own, a second later, so one the database goes on refusing (its stack there is another one after a
/// lost save, anti-dupe.md section 7) holds back no other. An item whose own removal the database refuses
/// as a conflict stays until the next entry and is not asked for again (Phase 4 closing audit A-13,
/// P9-325, K171); an item that ends later is still removed.
#[tokio::test]
async fn an_item_the_database_refuses_holds_back_no_other() {
    let mut w = wire().await;
    let end = w.now();
    w.set_items(&[
        (inv(0), ends(potions(1, 4), end)),
        (inv(3), ends(potions(3, 4), end)),
        (bag(0, 0), ends(sword(2), end)),
        // Ends after the refusals below.
        (inv(5), ends(sword(4), end + SignedDuration::from_secs(20))),
    ]);
    let before = w.state();
    w.pass(Duration::from_secs(2));
    let job = w.next_job();
    assert_eq!(deleted(&job), vec![1, 2, 3], "all of them in one");
    w.no_job();
    job.done.send(Err(ItemTxnFailure::Conflict)).unwrap();
    w.h.tick();
    assert_eq!(w.state(), before);
    for round in 0..2 {
        w.pass(Duration::from_secs(2));
        if round == 0 {
            for expected in [1, 3, 2] {
                let job = w.next_job();
                assert_eq!(deleted(&job), vec![expected]);
                let answer = if expected == 3 {
                    Err(ItemTxnFailure::Conflict)
                } else {
                    Ok(())
                };
                job.done.send(answer).unwrap();
            }
            w.no_job();
            w.h.tick();
            let left: Vec<i64> = w.state().iter().map(|s| s.2).collect();
            assert_eq!(left, vec![3, 4]);
        } else {
            w.no_job();
        }
    }
    // Every second until the sword ends: the refused stack is not asked for again.
    for _ in 0..8 {
        w.pass(Duration::from_secs(1));
        w.no_job();
    }
    w.pass(Duration::from_secs(6));
    assert_eq!(
        deleted(&w.next_job()),
        vec![4],
        "vacuum guard: the sweep runs, the refused stack stays out"
    );
    w.no_job();
    let left: Vec<i64> = w.state().iter().map(|s| s.2).collect();
    assert_eq!(
        left,
        vec![3, 4],
        "the refused stack stays until the next entry"
    );
}

/// A removal of one expired item that the database fails to write (not a conflict) is asked for again a
/// second later: only a conflict is remembered (P9-325).
#[tokio::test]
async fn an_item_whose_removal_failed_is_asked_for_again() {
    let mut w = wire().await;
    let end = w.now();
    w.set_items(&[(inv(0), ends(potions(1, 4), end))]);
    w.pass(Duration::from_secs(2));
    let job = w.next_job();
    assert_eq!(deleted(&job), vec![1]);
    job.done.send(Err(ItemTxnFailure::Database)).unwrap();
    w.h.tick();
    w.pass(Duration::from_secs(2));
    assert_eq!(deleted(&w.next_job()), vec![1], "asked for again");
    w.no_job();
}

/// The entry point every store of items calls: from what the store holds, the one Exchange that removes
/// what has ended, whole stacks, under the expiry's reason and with no other side. The second the end
/// names counts as passed; a held slot is left out; nothing ended, nothing to do.
#[test]
fn a_store_gets_one_removal_for_everything_that_ended() {
    let at = |s| Timestamp::from_second(s).unwrap();
    let held = [
        (inv(0), ends(potions(1, 40), at(100))),
        (inv(1), ends(sword(2), at(101))),
        (bag(3, 24), ends(arrows(3, 7), at(50))),
        (bag(0, 0), sword(4)),
        (inv(2), ends(sword(5), at(1))),
    ];
    let of = |now| {
        ro_game::item::expiry::removal(
            held.iter().map(|(slot, item)| (*slot, item)),
            |slot| slot == inv(2),
            at(now),
        )
    };
    assert_eq!(of(49), None);
    let give = |at, count| Give { at, count };
    assert_eq!(
        of(100),
        Some(TxnAction::Exchange(Exchange {
            receive: Vec::new(),
            give: vec![give(inv(0), 40), give(bag(3, 24), 7)],
            gold_delta: 0,
            reason: EconomyReason::ItemRemoval(
                EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut
            ),
            counterpart: Counterpart::None,
        }))
    );
}
