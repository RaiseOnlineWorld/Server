//! The reset's payment (review I-2; `fpl` §3.1, §3.3, `0x1457CCC30`): a held 810410600 is consumed
//! before any gold, the gold falls by exactly the cost with its `ChangeGoldClinetSend(Type 1, cost,
//! balance)`, and a worn item with a stat requirement answers code 1 and changes nothing. Through the
//! simulated engine client, the reset command on the controller's `SocialSystemComponent`.

use ro_content::{Item, ItemBase, ItemDef};
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef};
use ro_game::progression::points::{RESET_ITEM, reset_cost};
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_util::{Gold, ItemId, ItemSerial};

use crate::harness::{Wire, wire_with};
use crate::{common, with_levels};

/// A worn sword whose row asks for STR 50 (`ReqStr`).
const SWORD: ItemId = ItemId(120_010_041);
/// The right-hand slot of the equipment (`EquipmentType` 6).
const RIGHT_HAND: u16 = 6;
/// The balance the tests start with.
const BALANCE: i64 = 10_000_000;

pub(crate) fn row(id: ItemId, countable: i32, required_strength: i32) -> ItemDef {
    ItemDef {
        required_strength,
        ..ItemDef::from_item(Item {
            item_id: id,
            extension_number: 0,
            name: String::new(),
            kind: 0,
            slot: 0,
            race_code: 0,
            class_code: 0,
            required_level: 0,
            weight: 0,
            defense: 0,
            strength_bonus: 0,
            stamina_bonus: 0,
            dexterity_bonus: 0,
            intelligence_bonus: 0,
            charisma_bonus: 0,
            maximum_health_bonus: 0,
            maximum_mana_bonus: 0,
            duration: 0,
            countable,
        })
    }
}

pub(crate) fn base(id: ItemId) -> ItemBase {
    ItemBase {
        item_base_id: ItemId(id.0 / 1000 * 1000),
        extension_number: 0,
    }
}

/// A joined level-45 viewer with STR 150, no free stat point and [`BALANCE`] gold; the reset item
/// and the sword are content rows.
async fn reset_wire() -> Wire {
    let builder = with_levels(common::content_builder(common::dorion()))
        .item_base(base(RESET_ITEM))
        .item_def(row(RESET_ITEM, 1, 0))
        .item_base(base(SWORD))
        .item_def(row(SWORD, 0, 50));
    let mut w = wire_with(builder).await;
    w.set(45, 0);
    let p = w.player_mut();
    p.stats.strength = 150;
    p.stat_points = 0;
    p.gold = Gold(BALANCE);
    w
}

/// Places `item` × `amount` in `at` of the viewer's inventory.
pub(crate) fn hold(w: &mut Wire, at: SlotRef, item: ItemId, amount: u32, is_stack: bool) {
    let mut inventory: Inventory = w.player().inventory.clone();
    inventory
        .place(
            at,
            ItemInstance::plain(ItemSerial(7_000 + i64::from(at.index())), item, amount, 0),
            is_stack,
        )
        .unwrap();
    w.player_mut().inventory = inventory;
}

fn reset(w: &mut Wire) {
    w.social_rpc(&social::ServerSocialCommandResetPointsParams {
        b_is_stat: true,
        b_is_free: false,
    });
}

/// The gold records after `mark` as (Type, newGold, CurrentGold), absent values as 0.
pub(crate) fn gold_records(w: &Wire, mark: usize) -> Vec<(u8, u64, u64)> {
    w.calls::<pawn::ChangeGoldClinetSendParams>(mark)
        .into_iter()
        .map(|c| {
            (
                c.type_value.unwrap_or(0),
                c.new_gold.unwrap_or(0),
                c.current_gold.unwrap_or(0),
            )
        })
        .collect()
}

pub(crate) fn reset_codes(w: &Wire, mark: usize) -> Vec<u8> {
    w.calls::<pawn::AllPointChangeClinetParams>(mark)
        .into_iter()
        .map(|c| c.succes.unwrap_or(0))
        .collect()
}

#[tokio::test]
async fn a_paid_reset_takes_exactly_the_cost_in_gold() {
    let mut w = reset_wire().await;
    let cost = reset_cost(45, false);
    assert_eq!(cost, Gold(3_661_745));
    let mark = w.mark();
    reset(&mut w);
    assert_eq!(reset_codes(&w, mark), [0]);
    assert_eq!(w.player().gold, Gold(BALANCE - 3_661_745));
    assert_eq!(
        gold_records(&w, mark),
        [(1, 3_661_745, u64::try_from(BALANCE - 3_661_745).unwrap())]
    );
    assert_eq!(w.player().stats.strength, 70);
    assert_eq!(w.player().stat_points, 3 * 45 + 7);
}

#[tokio::test]
async fn the_reset_item_is_consumed_before_any_gold() {
    let mut w = reset_wire().await;
    let slot = SlotRef::new(Container::Inventory, 0).unwrap();
    hold(&mut w, slot, RESET_ITEM, 2, true);
    let mark = w.mark();
    reset(&mut w);
    assert_eq!(reset_codes(&w, mark), [0]);
    // One piece of 810410600 went, the gold is untouched and no gold record was sent.
    let left: Vec<(i32, u32)> = w
        .player()
        .inventory
        .iter(Container::Inventory)
        .map(|(_, item)| (item.item.0, item.amount))
        .collect();
    assert_eq!(left, [(RESET_ITEM.0, 1)]);
    assert_eq!(w.player().gold, Gold(BALANCE));
    assert!(gold_records(&w, mark).is_empty());
    assert_eq!(w.player().stats.strength, 70);
    // The client hears the consumed piece: the item consume's `UpdateInventory` (`TxnNotice::Changed`,
    // re-review n-3) with the one piece left.
    let updates = w.calls::<pawn::UpdateInventoryParams>(mark);
    assert_eq!(updates.len(), 1);
    let slots: Vec<(i32, i32)> = updates[0]
        .items_array
        .iter()
        .flatten()
        .map(|slot| (slot.item_num, slot.amount))
        .collect();
    assert_eq!(slots, [(RESET_ITEM.0, 1)]);
}

/// The last reset item leaves an empty slot, which `UpdateInventory` does not show: the client is told
/// to clear it.
#[tokio::test]
async fn the_last_reset_item_disappears_from_the_client_too() {
    let mut w = reset_wire().await;
    let slot = SlotRef::new(Container::Inventory, 4).unwrap();
    hold(&mut w, slot, RESET_ITEM, 1, true);
    let mark = w.mark();
    reset(&mut w);
    assert_eq!(reset_codes(&w, mark), [0]);
    assert!(w.player().inventory.get(slot).is_none(), "vacuum guard");
    let removed: Vec<(Option<i32>, bool)> = w
        .calls::<pawn::UpdateInventoryNativeRobItemClinetParams>(mark)
        .into_iter()
        .map(|r| (r.slot, r.is_remove))
        .collect();
    assert_eq!(removed, [(Some(4), true)]);
}

#[tokio::test]
async fn a_worn_item_with_a_stat_requirement_answers_code_one() {
    let mut w = reset_wire().await;
    let hand = SlotRef::new(Container::Equipment, RIGHT_HAND).unwrap();
    hold(&mut w, hand, SWORD, 1, false);
    let mark = w.mark();
    reset(&mut w);
    // `fpl` §3.1: an equipped item whose row has a non-zero `ReqStr` … `ReqCha` → 1, nothing changes.
    assert_eq!(reset_codes(&w, mark), [1]);
    assert_eq!(w.player().stats.strength, 150);
    assert_eq!(w.player().stat_points, 0);
    assert_eq!(w.player().gold, Gold(BALANCE));
    assert!(gold_records(&w, mark).is_empty());
}
