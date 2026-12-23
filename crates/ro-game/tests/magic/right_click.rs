//! K287 (1): the 17.0.0 client sends the right-click of an item that is not worn as an equip (c2s
//! 0x29). It works as the item's own use: a scroll casts its magic and uses one piece; neither it nor a
//! chest is a violation, and nothing is worn. The chest's opening is `loot::right_click` (this world
//! has no source of item serials, so it creates no item).

use std::time::Duration;

use ro_content::{ItemDef, MagicBase, MagicEffect};
use ro_game::effect::Effect;
use ro_game::item::{Container, SlotRef, TxnLimits};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{EquipmentType, SkillMoral};
use ro_protocol::tcp::SendEquipItem;
use ro_util::Gold;

use crate::harness::{CASTER, Cast, stackable};
use crate::rows::{base, buff};

/// `HP Scroll` (2500 HP, its own magic 30028187), slot code 15 as the scrolls of the build.
const SCROLL: (i32, i32) = (800_016_000, 30_028_187);
/// A chest of slot code 17 (the code the build's chests carry).
const CHEST: i32 = 810_020_000;
const SCROLL_SLOT: u16 = 0;
const CHEST_SLOT: u16 = 1;

fn not_worn(id: i32, slot: i32) -> ItemDef {
    let mut def = stackable(id);
    def.item.slot = slot;
    def
}

fn scroll() -> (MagicBase, Vec<MagicEffect>) {
    let (item, magic) = SCROLL;
    let base = base(
        magic,
        0,
        0,
        0,
        item,
        5.0,
        2.0,
        30.0,
        SkillMoral::MoralSelf,
        (4, 0),
        100,
        9,
    );
    (base, vec![buff(magic, 1, 100, 3600)])
}

/// The caster with five scrolls and two chests.
fn caster() -> Cast {
    let mut c = Cast::with_content(vec![scroll()], 20_000, |b| {
        b.item_def(not_worn(SCROLL.0, 15))
            .item_def(not_worn(CHEST, 17))
    });
    c.give(SCROLL_SLOT, SCROLL.0, 5, 9_000_201);
    c.give(CHEST_SLOT, CHEST, 2, 9_000_202);
    c
}

fn right_click(c: &mut Cast, slot: u16) {
    c.w.send(
        CASTER,
        TcpMessage::SendEquipItem(SendEquipItem {
            inv_index: i32::from(slot),
            equip_type: EquipmentType::None,
        }),
    );
    c.w.step();
}

fn worn(c: &Cast) -> usize {
    c.w.instance
        .player(c.p)
        .unwrap()
        .player
        .inventory
        .iter(Container::Equipment)
        .count()
}

/// The compute of the request: a bag use of the slot, no violation.
#[test]
fn the_equip_of_an_item_that_is_not_worn_is_a_bag_use_and_no_violation() {
    let c = caster();
    for slot in [SCROLL_SLOT, CHEST_SLOT] {
        let player = &c.w.instance.player(c.p).unwrap().player;
        let effects = ro_game::equipment::equip_request(
            player,
            c.p,
            &SendEquipItem {
                inv_index: i32::from(slot),
                equip_type: EquipmentType::None,
            },
            &c.w.content.items,
            &TxnLimits::for_player(player, Gold(2_100_000_000)),
            false,
        );
        let at = SlotRef::new(Container::Inventory, slot).unwrap();
        assert!(
            effects
                .iter()
                .any(|e| matches!(e, Effect::BagUse { at: a, .. } if *a == at)),
            "slot {slot}: {effects:?}"
        );
        assert!(
            !effects.iter().any(|e| matches!(e, Effect::Violation(_))),
            "slot {slot}: no violation"
        );
    }
}

// covers: tcp:0x29:send_equip_item
#[test]
fn a_right_click_of_a_scroll_over_the_equip_request_uses_it_once() {
    let mut c = caster();
    right_click(&mut c, SCROLL_SLOT);
    c.w.step();
    assert_eq!(c.count(SCROLL.0), 4, "one scroll used");
    assert_eq!(worn(&c), 0, "nothing worn");
    // Its buff runs: a second right-click is refused by the cast and takes nothing.
    c.wait(Duration::from_millis(2500));
    right_click(&mut c, SCROLL_SLOT);
    c.w.step();
    assert_eq!(c.count(SCROLL.0), 4, "the running buff refuses the second");
}
