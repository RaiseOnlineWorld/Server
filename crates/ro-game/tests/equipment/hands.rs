//! Hands, arrows, tools and costumes after the E2E-A fix round (2026-12-15;
//! `docs/phase-3/task-e2e-a-shop-inventory-equip.md` Q3, Q4 and its live read): a two-handed weapon
//! takes the other hand's item off (the client expects the server's unequip record, it does not
//! empty the hand itself), arrows go to `ArrowSlot` (108) and never to a hand, a crafting or
//! gathering tool goes to a `CRAFTITEM_*` slot (24..=30) but a fishing rod to the right hand, and the costume codes observed one to one
//! go to their costume slots.

use ro_content::ItemDef;
use ro_db::ItemOpRecord;
use ro_game::equipment::{self, EquipRefusal};
use ro_game::item::{Inventory, ItemInstance};
use ro_protocol::TcpMessage;
use ro_protocol::enums::EquipmentType;
use ro_util::{ItemId, ItemSerial};

use super::item_rows::{def, equip_at};
use super::{equip_results, inv, kinds, wire};

/// `Basic Knife (+1)`: kind 11, slot code 0 (either hand).
const DAGGER: ItemId = ItemId(110_010_041);
/// `Mystic Bow (+1)`: kind 70, slot code 4 (two-handed, left hand).
const BOW: ItemId = ItemId(169_101_231);
/// `Arbalet 1`: kind 71, slot code 3 (two-handed, right hand).
const CROSSBOW: ItemId = ItemId(169_114_231);
/// `Arrow`: kind 120 (`EItemClass::ITEM_CLASS_ARROW`), slot code 15, countable.
const ARROW: ItemId = ItemId(391_010_000);
/// `Rare Sickle`: kind 154 (`ITEM_CLASS_GATHERINGTOOL_HARVESTING`), slot code 113.
const SICKLE: ItemId = ItemId(191_331_000);
/// `Rare Fishing Rod`: kind 153 (`ITEM_CLASS_GATHERINGTOOL_FISHING`), slot code 3.
const FISHING_ROD: ItemId = ItemId(191_381_000);
/// A weapon of slot code 113 that is no tool (kind 21): the right hand.
const CODE_113_WEAPON: ItemId = ItemId(121_130_000);
/// `Nyxwings`: kind 252, slot code 110 (observed in `COSP_WINGS`, 14).
const WINGS: ItemId = ItemId(501_100_000);

/// The rows of this module, added to the wire content.
pub fn rows() -> Vec<ItemDef> {
    let row = |id: ItemId, kind: i32, slot: i32| {
        def(id.0, |d| {
            d.item.kind = kind;
            d.item.slot = slot;
            d.item.weight = 1;
        })
    };
    vec![
        row(DAGGER, 11, 0),
        row(BOW, 70, 4),
        row(CROSSBOW, 71, 3),
        def(ARROW.0, |d| {
            d.item.kind = 120;
            d.item.slot = 15;
            d.item.countable = 1;
        }),
        row(SICKLE, 154, 113),
        row(FISHING_ROD, 153, 3),
        row(CODE_113_WEAPON, 21, 113),
        row(WINGS, 252, 110),
    ]
}

fn row_of(id: ItemId) -> ItemDef {
    rows().into_iter().find(|d| d.item.item_id == id).unwrap()
}

fn one(serial: i64, item: ItemId) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), item, 1, 100)
}

/// The (slot, item) of every s2c 0x29/0x02 in order.
fn visuals(msgs: &[TcpMessage]) -> Vec<(EquipmentType, i32)> {
    msgs.iter()
        .filter_map(|m| match m {
            TcpMessage::EquipItemVisualMulticast(v) => Some((v.equip_slot_type, v.item_id)),
            _ => None,
        })
        .collect()
}

/// A take-off record: ((item, bag slot number, serial) of the bag slot, (item, slot number) of the
/// freed hand).
type TakeOff = ((i32, i32, i64), (i32, i32));

/// The take-off records: every s2c 0x29/0x01 whose equipped slot is emptied ([`TakeOff`]), in
/// order (E2E-A m-1: the only record the client writes `EquipmentArray` from).
fn take_offs(msgs: &[TcpMessage]) -> Vec<TakeOff> {
    equip_results(msgs)
        .into_iter()
        .filter(|r| r.equipped_item.item_num == 0)
        .map(|r| {
            (
                (
                    r.inventory_slot_item.item_num,
                    r.inventory_slot_item.slot_number,
                    r.inventory_slot_item.serial_num,
                ),
                (r.equipped_item.item_num, r.equipped_item.slot_number),
            )
        })
        .collect()
}

/// Two daggers worn, then a bow (two-handed, left hand): the left dagger comes out where the bow
/// was (the swap of an equip into a filled slot), the right one goes to the first free inventory
/// slot with its s2c 0x29/0x01 (the bag slot and the freed hand: E2E-A m-1, no 0x29/0x03) and the
/// visual of the emptied hand; one Rearrange.
// covers: tcp:0x29:send_equip_item tcp:0x29:equip_item_result
#[tokio::test]
async fn a_bow_takes_both_daggers_off_with_their_take_off_records() {
    let mut w = wire().await;
    w.set_items(&[
        (equip_at(6), one(11, DAGGER)),
        (equip_at(8), one(12, DAGGER)),
        (inv(1), one(13, BOW)),
    ]);
    w.h.tcp.drain().await;
    w.equip(1, EquipmentType::None);
    assert_eq!(
        w.worn(),
        [(8, BOW.0)],
        "the bow alone, the right hand emptied"
    );
    assert_eq!(
        w.held(),
        [(0, DAGGER.0), (1, DAGGER.0)],
        "both daggers back in the bag"
    );
    let p = w.player();
    assert_eq!(
        p.inventory.get(inv(0)).unwrap().serial.0,
        11,
        "the right hand's"
    );
    assert_eq!(
        p.inventory.get(inv(1)).unwrap().serial.0,
        12,
        "the left hand's"
    );
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        [
            "0x12",
            "0x29/0x01",
            "0x29/0x02",
            "0x29/0x02",
            "0x29/0x01",
            "0x13/0x02"
        ]
    );
    assert_eq!(take_offs(&msgs), [((DAGGER.0, 0, 11), (0, 6))]);
    assert_eq!(
        visuals(&msgs),
        [
            (EquipmentType::WeaponRight, 0),
            (EquipmentType::WeaponLeft, BOW.0)
        ]
    );
    let r = &equip_results(&msgs)[1];
    assert_eq!(
        (
            r.inventory_slot_item.item_num,
            r.inventory_slot_item.slot_number,
            r.inventory_slot_item.serial_num
        ),
        (DAGGER.0, 1, 12),
        "the swapped dagger"
    );
    assert_eq!(
        (r.equipped_item.item_num, r.equipped_item.slot_number),
        (BOW.0, 8)
    );
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [
                ItemOpRecord::Move { serial: 11, .. },
                ItemOpRecord::Swap { .. }
            ]
        ),
        "one transaction: {:?}",
        job.record.ops
    );
    job.done.send(Ok(())).unwrap();
    assert_eq!(w.violations("unexpected_message"), 0.0);
}

/// A one-hand weapon while a two-handed weapon is worn in the other hand takes the two-handed one
/// off.
#[tokio::test]
async fn a_one_hand_weapon_takes_a_worn_two_handed_weapon_off() {
    let mut w = wire().await;
    w.set_items(&[(equip_at(6), one(21, CROSSBOW)), (inv(1), one(22, DAGGER))]);
    w.h.tcp.drain().await;
    w.equip(1, EquipmentType::WeaponLeft);
    assert_eq!(w.worn(), [(8, DAGGER.0)]);
    assert_eq!(w.held(), [(0, CROSSBOW.0)]);
    let msgs = w.h.tcp.drain().await;
    assert_eq!(take_offs(&msgs), [((CROSSBOW.0, 0, 21), (0, 6))]);
    assert_eq!(
        visuals(&msgs),
        [
            (EquipmentType::WeaponRight, 0),
            (EquipmentType::WeaponLeft, DAGGER.0)
        ]
    );
    let job = w.next_job();
    assert!(
        matches!(
            job.record.ops[..],
            [
                ItemOpRecord::Move { serial: 21, .. },
                ItemOpRecord::Move { serial: 22, .. }
            ]
        ),
        "{:?}",
        job.record.ops
    );
    job.done.send(Ok(())).unwrap();
}

/// A bow with daggers in both hands and no free inventory slot for the right hand's dagger is
/// refused whole: nothing moves, nothing is sent, nothing is written.
#[tokio::test]
async fn a_two_handed_equip_without_room_for_the_other_hand_is_refused_whole() {
    let mut w = wire().await;
    let mut items = vec![
        (equip_at(6), one(11, DAGGER)),
        (equip_at(8), one(12, DAGGER)),
        (inv(1), one(13, BOW)),
    ];
    for index in (0..32).filter(|i| *i != 1) {
        items.push((inv(index), one(100 + i64::from(index), DAGGER)));
    }
    w.set_items(&items);
    w.h.tcp.drain().await;
    let before = (w.worn(), w.held());
    w.equip(1, EquipmentType::None);
    assert_eq!((w.worn(), w.held()), before, "nothing moved");
    assert!(w.h.tcp.drain().await.is_empty(), "nothing sent");
    w.no_job();
    assert_eq!(w.violations("unexpected_message"), 0.0);
    // Vacuum guard: one free slot is enough.
    items.retain(|(at, _)| *at != inv(5));
    w.set_items(&items);
    w.equip(1, EquipmentType::None);
    assert_eq!(w.worn(), [(8, BOW.0)]);
}

/// Arrows go to `ArrowSlot` (108), never to a hand: the slot resolves to 108, a hand is the wrong
/// slot. 108 is none of the 40 `EquipmentArray` slots, so the arrows stay in the inventory, where
/// the arrow skills take them; the worn bow keeps its hand and nothing is recorded.
#[tokio::test]
async fn arrows_go_to_the_arrow_slot_never_a_hand() {
    let arrow = row_of(ARROW);
    let empty = Inventory::new();
    assert_eq!(
        equipment::resolve_slot(&arrow, EquipmentType::None, &empty),
        Ok(EquipmentType::ArrowSlot)
    );
    assert_eq!(
        equipment::resolve_slot(&arrow, EquipmentType::ArrowSlot, &empty),
        Ok(EquipmentType::ArrowSlot)
    );
    for hand in [EquipmentType::WeaponRight, EquipmentType::WeaponLeft] {
        assert_eq!(
            equipment::resolve_slot(&arrow, hand, &empty),
            Err(EquipRefusal::WrongSlot(hand))
        );
    }
    let mut w = wire().await;
    w.set_items(&[
        (equip_at(8), one(31, BOW)),
        (inv(1), ItemInstance::plain(ItemSerial(32), ARROW, 100, 0)),
    ]);
    w.h.tcp.drain().await;
    for asked in [
        EquipmentType::None,
        EquipmentType::ArrowSlot,
        EquipmentType::WeaponRight,
    ] {
        w.equip(1, asked);
        assert_eq!(w.worn(), [(8, BOW.0)], "{asked:?}: the bow keeps its hand");
        assert_eq!(w.held(), [(1, ARROW.0)], "{asked:?}: the arrows stay");
    }
    assert!(w.h.tcp.drain().await.is_empty());
    w.no_job();
    assert_eq!(w.violations("unexpected_message"), 0.0);
}

/// A crafting or gathering tool (`IsCraftingEquipment`: kind 150..=157) equips into the one slot of its kind
/// (24..=30, the 71 worn tools of the captures), never into a hand, whatever its slot code (the sickle's
/// 113); its record carries the slot. The fishing rod alone goes by its code, two-handed into the right
/// hand, where the fishing looks for it (Phase 4 Task 20 I-1), and takes the left hand's item off.
// covers: tcp:0x29:equip_item_result
#[tokio::test]
async fn a_gathering_tool_equips_into_its_craft_slot_and_a_rod_into_the_hand() {
    let mut w = wire().await;
    w.set_items(&[
        (equip_at(8), one(43, DAGGER)),
        (inv(1), one(41, SICKLE)),
        (inv(2), one(42, FISHING_ROD)),
    ]);
    w.h.tcp.drain().await;
    // The client names no slot.
    w.equip(1, EquipmentType::None);
    assert_eq!(w.worn(), [(8, DAGGER.0), (24, SICKLE.0)]);
    let msgs = w.h.tcp.drain().await;
    assert_eq!(
        kinds(&msgs),
        ["0x12", "0x29/0x02", "0x29/0x01", "0x13/0x02"]
    );
    let r = &equip_results(&msgs)[0];
    assert_eq!(
        (r.equipped_item.item_num, r.equipped_item.slot_number),
        (SICKLE.0, 24)
    );
    w.next_job().done.send(Ok(())).unwrap();
    for other in [EquipmentType::CraftitemWood, EquipmentType::WeaponLeft] {
        w.equip(2, other);
        assert_eq!(w.worn(), [(8, DAGGER.0), (24, SICKLE.0)], "{other:?}");
        w.no_job();
    }
    w.equip(2, EquipmentType::None);
    assert_eq!(w.worn(), [(6, FISHING_ROD.0), (24, SICKLE.0)]);
    assert_eq!(take_offs(&w.h.tcp.drain().await).len(), 1, "the dagger");
    w.next_job().done.send(Ok(())).unwrap();
    assert_eq!(w.violations("unexpected_message"), 0.0);
}

/// Every kind of tool has one slot (`docs/phase-4/re-fishing-rod-equip-slot.md` §1); every other is refused,
/// also when its own is taken: the worn tool is swapped then.
#[test]
fn every_tool_kind_has_one_slot() {
    use EquipmentType as Slot;
    let table = [
        (154, Slot::CraftitemType1, 24),
        (157, Slot::CraftitemType2, 25),
        (156, Slot::CraftitemType3, 26),
        (155, Slot::CraftitemType4, 27),
        (150, Slot::CraftitemType5, 28),
        (152, Slot::CraftitemMining, 29),
        (151, Slot::CraftitemWood, 30),
        (153, Slot::WeaponRight, 6),
    ];
    let rod_code = |kind| if kind == 153 { 3 } else { 113 };
    for (kind, slot, number) in table {
        let mut tool = row_of(SICKLE);
        tool.item.kind = kind;
        tool.item.slot = rod_code(kind);
        assert_eq!(u8::from(slot), number);
        let mut worn = Inventory::new();
        worn.place(equip_at(u16::from(number)), one(1, SICKLE), false)
            .unwrap();
        for inventory in [Inventory::new(), worn] {
            for asked in [Slot::None, slot] {
                let resolved = equipment::resolve_slot(&tool, asked, &inventory);
                assert_eq!(resolved, Ok(slot), "kind {kind}");
            }
            for (_, other, _) in table.iter().filter(|(k, ..)| *k != kind) {
                assert_eq!(
                    equipment::resolve_slot(&tool, *other, &inventory),
                    Err(EquipRefusal::WrongSlot(*other)),
                    "kind {kind}"
                );
            }
        }
    }
}

/// A rod or a tool that the rule before Phase 4 Task 20 put into another craft slot is worn there after a
/// login; it comes off as any item and goes to its own slot then.
#[tokio::test]
async fn a_tool_left_in_another_slot_comes_off_and_goes_to_its_own() {
    for (item, own) in [(FISHING_ROD, 6), (SICKLE, 24)] {
        let mut w = wire().await;
        w.set_items(&[(equip_at(30), one(42, item))]);
        assert_eq!(w.worn(), [(30, item.0)]);
        w.unequip(item, EquipmentType::CraftitemWood);
        assert!(w.worn().is_empty());
        assert_eq!(w.held(), [(0, item.0)]);
        w.next_job().done.send(Ok(())).unwrap();
        w.equip(0, EquipmentType::None);
        assert_eq!(w.worn(), [(own, item.0)]);
        assert_eq!(w.violations("unexpected_message"), 0.0);
    }
}

/// A sword (code 1) is never accepted into a craft slot, and a weapon of code 113 that is no tool
/// goes to the right hand (`ItemEquipmentType`: 113..=119 → `WeaponRight`).
#[tokio::test]
async fn a_weapon_never_goes_into_a_craft_slot() {
    let empty = Inventory::new();
    let weapon = row_of(CODE_113_WEAPON);
    assert_eq!(
        equipment::resolve_slot(&weapon, EquipmentType::None, &empty),
        Ok(EquipmentType::WeaponRight)
    );
    assert_eq!(
        equipment::resolve_slot(&weapon, EquipmentType::CraftitemType1, &empty),
        Err(EquipRefusal::WrongSlot(EquipmentType::CraftitemType1))
    );
    let mut w = wire().await;
    w.equip(1, EquipmentType::CraftitemType1);
    assert!(w.worn().is_empty(), "the sword stays in the bag");
    assert!(w.h.tcp.drain().await.is_empty());
    w.no_job();
}

/// A costume of a code observed one to one (wings, 110) equips into its costume slot (14); an item
/// of a code observed only as a group (a regalia, 121) is refused and recorded (D-3).
#[tokio::test]
async fn a_costume_equips_into_its_costume_slot() {
    let mut w = wire().await;
    w.set_items(&[(inv(1), one(51, WINGS)), (inv(3), one(53, super::CAPE))]);
    w.h.tcp.drain().await;
    w.equip(1, EquipmentType::CospWings);
    assert_eq!(w.worn(), [(14, WINGS.0)]);
    let r = &equip_results(&w.h.tcp.drain().await)[0];
    assert_eq!(r.equipped_item.slot_number, 14);
    w.next_job().done.send(Ok(())).unwrap();
    w.equip(3, EquipmentType::CospitemBadge1);
    assert_eq!(w.worn(), [(14, WINGS.0)], "the regalia is refused");
    assert_eq!(w.violations("unexpected_message"), 1.0);
}
