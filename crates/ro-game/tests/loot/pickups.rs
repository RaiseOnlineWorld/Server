//! The pick-up's item and its anti-dupe cases (fix round 1 of Task 30's review): the item row's
//! duration (review I-1), the same entry asked twice, the gold at the carry cap and a per-player
//! list (review m-5).

use glam::Vec3;
use ro_content::{BoxMode, DropRate, DropReward, DropSlotDef, RuneLayout};
use ro_game::instance::LootRpc;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::loot::GOLD_ITEM;
use ro_game::loot::container::{EntryState, TakeRefusal};
use ro_game::unit::PlayerId;
use ro_protocol::ue::ObjectRef;
use ro_util::ItemSerial;

use super::flow::{entries, kill, open, take};
use super::{CAP, POTION, SWORD, content, harness, loot_stat, next_job, the_box};
use crate::remote::{Harness, VIEWER};

/// The duration of the test items' rows (`main.rs`).
const ROW_DURATION: i32 = 7500;

/// The pieces of `item` the viewer holds, by slot: (amount, duration).
fn held(h: &Harness, player: PlayerId, item: ro_util::ItemId) -> Vec<(u32, i32)> {
    h.instance
        .player(player)
        .unwrap()
        .player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, i)| i.item == item)
        .map(|(_, i)| (i.amount, i.duration))
        .collect()
}

#[tokio::test]
async fn a_picked_up_item_gets_its_rows_duration() {
    // The official `Bone Crusher (+2)` showed duration 0 in its box and arrived with 7500, its
    // row's (official-session-mining §12): a sword dropped by a direct slot (the record has no
    // duration) arrives with the row's.
    let (mut h, npc, mut jobs) = harness(content(|b| {
        b.drop_slot(
            super::MONSTER.0,
            DropSlotDef {
                reward: DropReward::Item(SWORD),
                rate: Some(DropRate(10_000)),
                rune_layout: RuneLayout::None,
            },
        )
    }))
    .await;
    kill(&mut h, npc);
    let listed = entries(&h, h.viewer);
    assert_eq!(listed[2].0, SWORD);
    open(&mut h);
    take(&mut h, 2);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(held(&h, h.viewer, SWORD), [(1, ROW_DURATION)]);
}

#[tokio::test]
async fn a_looted_stack_joins_a_bought_stack() {
    // The shop makes an item with its row's duration (`shop::buy::bought_item`); a looted piece of
    // the same item stacks with it (`ItemInstance::stacks_with` compares the duration).
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    {
        let player = h.instance.player_mut(h.viewer).unwrap();
        let at = SlotRef::new(Container::Inventory, 5).unwrap();
        let bought = ItemInstance::plain(ItemSerial(77), POTION, 3, ROW_DURATION);
        player.inventory.place(at, bought, true).unwrap();
    }
    kill(&mut h, npc);
    open(&mut h);
    take(&mut h, 1);
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(held(&h, h.viewer, POTION), [(4, ROW_DURATION)]);
}

#[tokio::test]
async fn the_same_entry_asked_twice_is_one_pick_up() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    kill(&mut h, npc);
    open(&mut h);
    let viewer = h.viewer;
    // Twice in one apply pass.
    h.instance.loot_request(viewer, LootRpc::LootItem(1));
    h.instance.loot_request(viewer, LootRpc::LootItem(1));
    let job = next_job(&mut jobs);
    assert!(jobs.try_recv().is_err(), "one Exchange only");
    // Again on the next tick, before the commit lands.
    h.tick();
    h.instance.loot_request(viewer, LootRpc::LootItem(1));
    assert!(jobs.try_recv().is_err(), "still one Exchange");
    let (_, mut bx) = the_box(&h);
    assert_eq!(
        bx.claim(viewer, 1, bx.created_at).map(|_| ()),
        Err(TakeRefusal::Taken),
        "the held entry refuses another claim"
    );
    job.done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(held(&h, viewer, POTION).len(), 1);
    assert_eq!(entries(&h, viewer)[1].2, EntryState::Taken);
}

#[tokio::test]
async fn gold_at_the_carry_cap_is_refused_and_stays_in_the_box() {
    let (mut h, npc, mut jobs) = harness(content(|b| b)).await;
    h.instance.player_mut(h.viewer).unwrap().gold = CAP;
    kill(&mut h, npc);
    assert_eq!(entries(&h, h.viewer)[0].0, GOLD_ITEM);
    open(&mut h);
    take(&mut h, 0);
    assert!(jobs.try_recv().is_err(), "no Exchange");
    assert_eq!(entries(&h, h.viewer)[0].2, EntryState::Available);
    assert_eq!(h.instance.player(h.viewer).unwrap().player.gold, CAP);
}

#[tokio::test]
async fn a_player_takes_from_his_own_list_only() {
    let (mut h, npc, mut jobs) = harness(content(|b| {
        b.npc_stat(loot_stat(BoxMode::PerPlayer, 100.0))
    }))
    .await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    h.instance.player_mut(other).unwrap().weight.maximum = 5000;
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let target = ObjectRef::new(bx.net_guid.0);
    let viewer = h.viewer;
    let before = entries(&h, viewer);
    h.instance
        .loot_request(other, LootRpc::TryToLootBox(target));
    h.instance.loot_request(other, LootRpc::LootItem(1));
    next_job(&mut jobs).done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(entries(&h, other)[1].2, EntryState::Taken);
    assert_eq!(entries(&h, viewer), before, "the owner's list is untouched");
    assert!(
        before
            .iter()
            .all(|(_, _, state)| *state == EntryState::Available)
    );
    // A slot beyond the other player's own list is no slot of the owner's.
    let past = i32::try_from(entries(&h, other).len()).unwrap();
    h.instance.loot_request(other, LootRpc::LootItem(past));
    assert!(jobs.try_recv().is_err());
    assert_eq!(entries(&h, viewer), before);
}
