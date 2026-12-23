//! The Magical Looter (plan Phase 4 Task 31; `docs/phase-4/re-mount-pet.md` §17): a player who wears
//! the item (ITEMTABLE `Slot` 13, `udp.magic_loot.item_slot_code`) sends `TyLooatMagic(TargetBox)`
//! once per box that appears within its reach (`udp.magic_loot.range_cm`), and the server picks up the
//! whole box through the Phase 3 pick-up: one Exchange per entry of the player's list, the same
//! answers as `LootItem` (`ClientReceiveLoot` / `ChangeGoldClinetSend`, then `DropItemSucces`), the
//! same loot rights and the same entry claims, so no entry is taken twice.

use std::time::Duration;

use glam::Vec3;
use ro_content::{Item, ItemBase, ItemDef};
use ro_game::instance::LootRpc;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::loot::GOLD_ITEM;
use ro_game::loot::container::EntryState;
use ro_game::unit::PlayerId;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::structs::AutoLootSettings;
use ro_protocol::ue::ObjectRef;
use ro_util::{ItemId, ItemSerial};

use super::flow::{calls, entries, kill, open, pawn_rpc, take};
use super::{CAP, POTION, SWORD, content, harness, later, next_job, the_box};
use crate::remote::{Harness, VIEWER};

/// The Magical Looter.
const LOOTER: ItemId = ItemId(800_751_000);
/// Its ITEMTABLE `Slot` code (`udp.magic_loot.item_slot_code`).
const LOOTER_SLOT_CODE: i32 = 13;
/// The equipment slot the code gives (`EquipmentType::Shoulder`, the live `EquipmentArray` index).
const SHOULDER: u16 = 5;
/// `EquipmentType::WeaponRight`.
const RIGHT_HAND: u16 = 6;
/// Just inside the magic loot range (3300 cm) and past the own loot range (1100 cm).
const INSIDE_CM: f32 = 3299.0;
/// The magic loot range itself: the server body asks for less. The tests go west of the box, away from
/// the body of the monster, which counts too.
const PAST_CM: f32 = 3300.0;

/// The looter's row and base.
fn with_looter(
    b: ro_content::test_support::ContentBuilder,
) -> ro_content::test_support::ContentBuilder {
    b.item_base(ItemBase {
        item_base_id: LOOTER,
        extension_number: 22,
    })
    .item_def(ItemDef::from_item(Item {
        item_id: LOOTER,
        extension_number: 22,
        name: String::new(),
        kind: 0,
        slot: LOOTER_SLOT_CODE,
        race_code: 0,
        class_code: 0,
        required_level: 0,
        weight: 1,
        defense: 0,
        strength_bonus: 0,
        stamina_bonus: 0,
        dexterity_bonus: 0,
        intelligence_bonus: 0,
        charisma_bonus: 0,
        maximum_health_bonus: 0,
        maximum_mana_bonus: 0,
        duration: 1,
        countable: 0,
    }))
}

/// `player` holds a looter of `serial` at `index` of `container`.
fn hold_looter(h: &mut Harness, player: PlayerId, container: Container, index: u16, serial: i64) {
    let at = SlotRef::new(container, index).unwrap();
    let looter = ItemInstance::plain(ItemSerial(serial), LOOTER, 1, 1);
    h.instance
        .player_mut(player)
        .unwrap()
        .inventory
        .place(at, looter, true)
        .unwrap();
}

/// `player` wears the looter.
fn wear_looter(h: &mut Harness, player: PlayerId) {
    hold_looter(h, player, Container::Equipment, SHOULDER, 91);
}

/// The reference of the only box.
fn target(h: &Harness) -> ObjectRef {
    ObjectRef::new(the_box(h).1.net_guid.0)
}

/// `TyLooatMagic` of `player` for the only box, in the apply phase.
fn magic(h: &mut Harness, player: PlayerId) {
    let target = target(h);
    h.instance.loot_request(player, LootRpc::MagicLoot(target));
}

/// The transactions queued so far.
fn queued(jobs: &mut tokio::sync::mpsc::Receiver<ro_game::persist::PersistJob>) -> usize {
    let mut n = 0;
    while let Ok(ro_game::persist::PersistJob::ItemTxn(_)) = jobs.try_recv() {
        n += 1;
    }
    n
}

// covers: rpc:ModularPlayerCharacter_C.TyLooatMagic
#[tokio::test]
async fn a_magic_loot_picks_up_the_whole_box_with_the_pick_up_answers() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    let listed = entries(&h, viewer);
    assert_eq!(listed.len(), 2, "gold and the potion");
    assert_eq!((listed[0].0, listed[1].0), (GOLD_ITEM, POTION));
    let gold_before = h.instance.player(viewer).unwrap().player.gold;
    let mark = h.client.delivered.len();
    let target_box = Some(target(&h));
    pawn_rpc(&mut h, &pawn::TyLooatMagicParams { target_box });
    // One Exchange per entry, in the box's order; the window is never opened.
    let gold = next_job(&mut jobs);
    let potion = next_job(&mut jobs);
    assert!(jobs.try_recv().is_err(), "one Exchange per entry");
    assert!(calls::<pawn::OpenLootContainerParams>(&h, mark).is_empty());
    assert!(
        listed
            .iter()
            .zip(entries(&h, viewer))
            .all(|(_, (_, _, state))| state == EntryState::Claimed { player: viewer }),
        "every entry is held by its pick-up"
    );
    gold.done.send(Ok(())).unwrap();
    potion.done.send(Ok(())).unwrap();
    h.tick();
    // The engine sends no zero parameter: slot 0 arrives absent.
    let taken: Vec<i32> = calls::<pawn::DropItemSuccesParams>(&h, mark)
        .iter()
        .map(|p| p.slot.unwrap_or(0))
        .collect();
    assert_eq!(taken, [0, 1]);
    let received = calls::<pawn::ClientReceiveLootParams>(&h, mark);
    assert_eq!(received.len(), 1);
    assert_eq!(received[0].new_item.as_ref().unwrap().item_num, POTION.0);
    assert_eq!(calls::<pawn::ChangeGoldClinetSendParams>(&h, mark).len(), 1);
    assert!(h.instance.player(viewer).unwrap().player.gold.0 > gold_before.0);
    assert!(
        entries(&h, viewer)
            .iter()
            .all(|(_, _, state)| *state == EntryState::Taken)
    );
}

/// The official server keeps a box emptied by hand until its life ends (official session 2026-12-12,
/// `official-session-mining.md` §12); one emptied by magic goes the same way.
#[tokio::test]
async fn a_box_emptied_by_magic_or_by_hand_stays_until_its_life_ends() {
    for by_magic in [true, false] {
        let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
        let viewer = h.viewer;
        wear_looter(&mut h, viewer);
        kill(&mut h, npc);
        if by_magic {
            magic(&mut h, viewer);
        } else {
            open(&mut h);
            take(&mut h, 0);
            take(&mut h, 1);
        }
        for _ in 0..2 {
            next_job(&mut jobs).done.send(Ok(())).unwrap();
        }
        h.tick();
        // `entries` reads the only box, so it is still there, and empty.
        assert!(
            entries(&h, viewer)
                .iter()
                .all(|(_, _, state)| *state == EntryState::Taken),
            "by magic: {by_magic}"
        );
        later(&mut h, Duration::from_secs(29));
        assert_eq!(h.instance.loot_boxes().count(), 1, "by magic: {by_magic}");
        later(&mut h, Duration::from_secs(2));
        assert_eq!(h.instance.loot_boxes().count(), 0, "by magic: {by_magic}");
    }
}

#[tokio::test]
async fn a_magic_loot_needs_the_looter_worn() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    kill(&mut h, npc);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0, "nothing without the looter");
    // Another worn item (a sword, slot code 0): still nothing.
    let hand = SlotRef::new(Container::Equipment, RIGHT_HAND).unwrap();
    let sword = ItemInstance::plain(ItemSerial(93), SWORD, 1, 1);
    let player = h.instance.player_mut(viewer).unwrap();
    player.inventory.place(hand, sword, true).unwrap();
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0, "nothing with another worn item");
    // Carried in the bag, not worn: still nothing.
    hold_looter(&mut h, viewer, Container::Inventory, 7, 92);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0, "nothing with the looter in the bag");
    assert!(
        entries(&h, viewer)
            .iter()
            .all(|(_, _, state)| *state == EntryState::Available)
    );
    // Vacuum guard: worn, the same request is served.
    wear_looter(&mut h, viewer);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 2);
}

#[tokio::test]
async fn a_magic_loot_reaches_less_than_33_m() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    h.move_to(viewer, bx.position - Vec3::X * PAST_CM);
    let at = h.instance.player(viewer).unwrap().player.unit.position;
    assert!(
        at.distance(bx.position) >= PAST_CM,
        "vacuum guard: not nearer"
    );
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0, "at 33 m");
    // Past the own loot range (1100 cm) but inside the magic one.
    h.move_to(viewer, bx.position - Vec3::X * INSIDE_CM);
    take(&mut h, 1);
    assert_eq!(
        queued(&mut jobs),
        0,
        "vacuum guard: a manual pick-up is too far"
    );
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 2, "nearer than 33 m");
}

/// The body of the monster counts as the box does: from behind it the box itself is out of reach.
#[tokio::test]
async fn a_magic_loot_reaches_the_box_from_the_body_of_its_monster() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    let (_, bx) = the_box(&h);
    let body = h.instance.npc(npc).unwrap().unit.position;
    let behind = body + (body - bx.position).normalize() * INSIDE_CM;
    assert!(behind.distance(bx.position) > PAST_CM, "vacuum guard");
    h.move_to(viewer, behind);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 2);
}

/// A player without rights gets nothing and does not use the box up for its owner.
#[tokio::test]
async fn a_magic_loot_keeps_the_loot_rights() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let other = h.subject(VIEWER + Vec3::Y * 200.0).0;
    h.instance.player_mut(other).unwrap().weight.maximum = 5000;
    wear_looter(&mut h, other);
    kill(&mut h, npc);
    magic(&mut h, other);
    assert_eq!(
        queued(&mut jobs),
        0,
        "another player's box inside the window"
    );
    assert!(
        entries(&h, h.viewer)
            .iter()
            .all(|(_, _, state)| *state == EntryState::Available)
    );
    // Vacuum guard: the owner wearing it is served.
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 2);
}

#[tokio::test]
async fn two_magic_loots_of_one_box_take_each_entry_once() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    magic(&mut h, viewer);
    magic(&mut h, viewer);
    let gold = next_job(&mut jobs);
    let potion = next_job(&mut jobs);
    assert!(
        jobs.try_recv().is_err(),
        "the second call finds every entry held"
    );
    h.tick();
    magic(&mut h, viewer);
    assert!(jobs.try_recv().is_err(), "still held on the next tick");
    gold.done.send(Ok(())).unwrap();
    potion.done.send(Ok(())).unwrap();
    h.tick();
    magic(&mut h, viewer);
    assert!(
        jobs.try_recv().is_err(),
        "taken entries are never taken again"
    );
    let potions = h
        .instance
        .player(viewer)
        .unwrap()
        .player
        .inventory
        .iter(Container::Inventory)
        .filter(|(_, i)| i.item == POTION)
        .count();
    assert_eq!(potions, 1);
}

#[tokio::test]
async fn a_magic_loot_and_a_manual_pick_up_at_once_take_each_entry_once() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    open(&mut h);
    h.instance.loot_request(viewer, LootRpc::LootItem(1));
    magic(&mut h, viewer);
    // The potion by hand, the gold by magic: two Exchanges, not three.
    assert_eq!(queued(&mut jobs), 2);
    h.instance.loot_request(viewer, LootRpc::LootItem(0));
    assert_eq!(queued(&mut jobs), 0, "the gold is held by the magic loot");
}

#[tokio::test]
async fn a_magic_loot_of_a_vanished_box_takes_nothing() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    kill(&mut h, npc);
    let gone = target(&h);
    later(&mut h, Duration::from_secs(31));
    assert_eq!(
        h.instance.loot_boxes().count(),
        0,
        "vacuum guard: the box expired"
    );
    h.instance.loot_request(viewer, LootRpc::MagicLoot(gone));
    assert_eq!(queued(&mut jobs), 0);
}

#[tokio::test]
async fn a_refused_entry_of_a_magic_loot_stays_in_the_box() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    h.instance.player_mut(viewer).unwrap().gold = CAP;
    kill(&mut h, npc);
    magic(&mut h, viewer);
    // The gold passes the carry cap: refused, offered again; the potion is picked up.
    let potion = next_job(&mut jobs);
    assert!(jobs.try_recv().is_err());
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Available);
    potion.done.send(Ok(())).unwrap();
    h.tick();
    assert_eq!(entries(&h, viewer)[1].2, EntryState::Taken);
    assert_eq!(h.instance.player(viewer).unwrap().player.gold, CAP);
}

/// The player's auto-loot filter decides per entry (the server body asks `CheckLootOptions`): with
/// countable items off, the potion stays in the box and everything else is taken.
#[tokio::test]
async fn a_magic_loot_takes_what_the_filter_lets_through() {
    for (takes_countable, expected) in [(true, 2), (false, 1)] {
        let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
        let viewer = h.viewer;
        wear_looter(&mut h, viewer);
        h.instance
            .player_mut(viewer)
            .unwrap()
            .auto_loot
            .replace(AutoLootSettings {
                item_kind_list: Vec::new(),
                item_class_list: Vec::new(),
                is_counteable_loot: takes_countable,
                min_sell_price: 0,
            })
            .unwrap();
        kill(&mut h, npc);
        let listed: Vec<ItemId> = entries(&h, viewer).iter().map(|entry| entry.0).collect();
        assert_eq!(listed, [GOLD_ITEM, POTION], "vacuum guard");
        magic(&mut h, viewer);
        assert_eq!(queued(&mut jobs), expected, "{takes_countable}");
        let held: Vec<bool> = entries(&h, viewer)
            .iter()
            .map(|(_, _, state)| *state == EntryState::Claimed { player: viewer })
            .collect();
        assert_eq!(held, [true, takes_countable]);
    }
}

/// The first magic loot uses the box up for every magic: what it left (the filter) or could not take
/// (the gold cap) is not taken by a second one, only by hand.
#[tokio::test]
async fn a_box_is_looted_by_magic_once() {
    let (mut h, npc, mut jobs) = harness(content(with_looter)).await;
    let viewer = h.viewer;
    wear_looter(&mut h, viewer);
    let purse = h.instance.player(viewer).unwrap().player.gold;
    h.instance.player_mut(viewer).unwrap().gold = CAP;
    kill(&mut h, npc);
    // Out of reach: refused, and the box is not used up.
    let (_, bx) = the_box(&h);
    h.move_to(viewer, bx.position - Vec3::X * PAST_CM);
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0);
    h.move_to(viewer, bx.position);
    magic(&mut h, viewer);
    let potion = next_job(&mut jobs);
    assert_eq!(queued(&mut jobs), 0, "the gold passes the cap");
    potion.done.send(Ok(())).unwrap();
    h.tick();
    h.instance.player_mut(viewer).unwrap().gold = purse;
    magic(&mut h, viewer);
    assert_eq!(queued(&mut jobs), 0, "the box was looted by magic already");
    assert_eq!(entries(&h, viewer)[0].2, EntryState::Available);
    // Vacuum guard: the gold can be taken now, by hand.
    open(&mut h);
    h.instance.loot_request(viewer, LootRpc::LootItem(0));
    assert_eq!(queued(&mut jobs), 1);
}
