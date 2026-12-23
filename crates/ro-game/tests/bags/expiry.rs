//! The end of a worn bag's rental: its equipment slot is emptied through one logged transaction, the
//! contents of its tab stay where they are (`docs/phase-4/re-bags.md` QB-2).

use std::num::NonZeroI32;
use std::time::Duration;

use jiff::SignedDuration;
use ro_db::{EconomyLogEntry, ItemOpRecord};
use ro_game::item::ItemTxnFailure;
use ro_protocol::enums::{EItemDeleteOperationType, EquipmentType, MmoBagInvOpr};
use ro_protocol::tcp::EquipItemResult;

use super::*;

/// The equipment records (s2c 0x29/0x01) among `msgs`.
pub fn equipment_records(msgs: &[TcpMessage]) -> Vec<EquipItemResult> {
    msgs.iter()
        .filter_map(|msg| match msg {
            TcpMessage::EquipItemResult(r) => Some(r.clone()),
            _ => None,
        })
        .collect()
}

impl Wire {
    /// `by` passes, then one tick.
    pub fn pass(&mut self, by: Duration) {
        self.h.clock.advance(by);
        self.h.tick();
    }
}

/// A bag whose end has come leaves its slot once the database committed it: one Exchange with no
/// other side, one economy row (the expiry's removal code), s2c 0x29/0x01 with the emptied equipment
/// slot that leaves the inventory alone. The tab's contents stay: they come out, nothing goes in,
/// and a new bag fits the slot.
// covers: tcp:0x29:equip_item_result rpc:ModularPlayerCharacter_C.ServerBagProcess
#[tokio::test]
async fn an_expired_worn_bag_leaves_its_slot_and_its_contents_stay() {
    let mut w = wire().await;
    let end = w.now() + SignedDuration::from_secs(5);
    let slot = worn(EquipmentType::CospBag1);
    w.set_items(&[
        (slot, worn_bag(1, BAG, end)),
        (bag(0, 3), potions(2, 30)),
        (inv(0), arrows(3, 10)),
        (inv(1), expansion(4, BAG)),
    ]);
    w.pass(Duration::from_secs(3));
    w.no_job();
    assert!(
        w.player().inventory.get(slot).is_some(),
        "not before its end"
    );
    w.h.tcp.drain().await;

    w.pass(Duration::from_secs(3));
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [ItemOpRecord::Delete {
                serial: 1,
                amount: 1,
                ..
            }]
        ),
        "{:?}",
        job.record.ops
    );
    let reason = u16::from(u8::from(
        EItemDeleteOperationType::DeleteOperationExpirationItemTimeOut,
    ));
    let [
        EconomyLogEntry::Item {
            serial: 1,
            item_id,
            amount,
            reason: code,
        },
    ] = job.record.log[..]
    else {
        panic!("one item row: {:?}", job.record.log);
    };
    assert_eq!((item_id, amount), (BAG.0, NonZeroI32::new(-1).unwrap()));
    assert_eq!(code.get(), i16::try_from(reason).unwrap());
    assert!(job.record.counterpart.is_none() && job.record.gold.is_none());
    assert!(
        w.player().inventory.get(slot).is_some(),
        "an Exchange is applied after its commit"
    );
    w.pass(Duration::from_secs(2));
    w.no_job();

    job.done.send(Ok(())).unwrap();
    w.h.tcp.drain().await;
    w.h.tick();
    assert!(
        w.player().inventory.get(slot).is_none(),
        "the slot is empty"
    );
    assert_eq!(w.player().inventory.get(bag(0, 3)).unwrap().amount, 30);
    let records = equipment_records(&w.h.tcp.drain().await);
    assert_eq!(records.len(), 1);
    assert!(
        records[0].skip_inventory_write,
        "no inventory slot is written"
    );
    assert_eq!(
        (
            records[0].equipped_item.item_num,
            records[0].equipped_item.slot_number
        ),
        (0, 19)
    );
    // Nothing goes in, the contents come out, a new bag opens the tab again.
    let (answers, texts) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 0, 9, 10)).await;
    assert!(answers.is_empty() && texts.is_empty());
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagtoToInv, 0, 3, 5, 30)).await;
    assert_eq!(answers.len(), 1);
    w.next_job().done.send(Ok(())).unwrap();
    let (answers, _) = w.bag(&request(MmoBagInvOpr::BagItemInit, 0, 1, 0, 0)).await;
    assert_eq!(answers.len(), 1);
    w.next_job().done.send(Ok(())).unwrap();
    let (answers, _) = w.bag(&request(MmoBagInvOpr::InvToBag, 0, 0, 9, 10)).await;
    assert_eq!(answers.len(), 1);
}

/// All four worn bags end in one transaction, a test-shop bag like any other. A bag without an end
/// and one that still runs stay; an expired bag that is not worn goes too (K191).
#[tokio::test]
async fn every_bag_past_its_end_is_removed() {
    let mut w = wire().await;
    let (past, later) = (
        w.now() + SignedDuration::from_secs(1),
        w.now() + SignedDuration::from_hours(1),
    );
    let test_shop = ItemInstance {
        is_test_shop_item: true,
        ..worn_bag(4, CRAFTED_BAG, past)
    };
    w.set_items(&[
        (worn(EquipmentType::CospBag1), worn_bag(1, BAG, past)),
        (worn(EquipmentType::CospBag2), worn_bag(2, BAG, past)),
        (
            worn(EquipmentType::CospBag3),
            worn_bag(3, MATERIAL_BAG, past),
        ),
        (worn(EquipmentType::CospBag4), test_shop),
    ]);
    w.pass(Duration::from_secs(2));
    let job = w.next_job();
    assert_eq!((job.record.ops.len(), job.record.log.len()), (4, 4));
    w.no_job();
    job.done.send(Ok(())).unwrap();
    w.h.tick();
    assert!(w.state().is_empty());

    let past = w.now();
    w.set_items(&[
        (worn(EquipmentType::CospBag1), worn_bag(1, BAG, later)),
        (worn(EquipmentType::CospBag2), expansion(2, BAG)),
        (inv(0), worn_bag(4, BAG, past)),
        (bag(0, 0), worn_bag(5, BAG, past)),
    ]);
    w.pass(Duration::from_secs(5));
    w.next_job().done.send(Ok(())).unwrap();
    w.h.tick();
    let left: Vec<i64> = w.state().iter().map(|s| s.2).collect();
    assert_eq!(left, vec![1, 2]);
}

/// A removal the database refused changes nothing and is tried again, at most once per second
/// (K171: the sweep itself reads memory only).
#[tokio::test]
async fn a_refused_removal_is_tried_again_once_per_second() {
    let mut w = wire().await;
    let end = w.now();
    let slot = worn(EquipmentType::CospBag1);
    w.set_items(&[(slot, worn_bag(1, BAG, end))]);
    w.pass(Duration::from_secs(2));
    w.next_job()
        .done
        .send(Err(ItemTxnFailure::Database))
        .unwrap();
    for _ in 0..5 {
        w.pass(Duration::from_millis(50));
        w.no_job();
    }
    assert!(w.player().inventory.get(slot).is_some(), "nothing changed");
    w.pass(Duration::from_secs(1));
    w.next_job().done.send(Ok(())).unwrap();
    w.h.tick();
    assert!(w.player().inventory.get(slot).is_none());
}
