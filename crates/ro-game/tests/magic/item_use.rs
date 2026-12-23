//! The use of an item by its own magic (Phase 4 Task 38c): the levels of the item row, and the damage of a
//! thrown stone.

use ro_content::{ItemDef, MagicBase, MagicEffect};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::{SkillFailedType, SkillMoral};
use ro_util::{ItemId, ItemSerial};

use crate::harness::{CASTING, Cast, on_self, result_of, stackable, targeted};
use crate::rows::{base, buff, vital};

/// `Small health potion` (levels 0 to 40) and the 2500 HP scroll (from level 60).
const POTION: (i32, i32) = (389_011_000, 30_075_588);
const SCROLL: (i32, i32) = (800_016_000, 30_028_187);
/// `Stone`: `FirstDamage` -10, 30 m, no level.
const STONE: (i32, i32) = (389_043_000, 30_075_620);

fn skill(
    ids: (i32, i32),
    moral: SkillMoral,
    kind: u8,
    row: MagicEffect,
) -> (MagicBase, Vec<MagicEffect>) {
    let (item, magic) = ids;
    let base = base(
        magic,
        0,
        0,
        0,
        item,
        5.0,
        2.0,
        30.0,
        moral,
        (kind, 0),
        100,
        9,
    );
    (base, vec![row])
}

fn levels(item: i32, least: i32, most: i32) -> ItemDef {
    let mut def = stackable(item);
    def.item.required_level = least;
    def.required_maximum_level = most;
    def
}

/// The caster of `level` with five pieces of every item.
fn caster(level: i32) -> Cast {
    let own = SkillMoral::MoralSelf;
    let skills = vec![
        skill(POTION, own, 3, vital(POTION.1, 111, 100, 0, 0, 0, 0)),
        skill(SCROLL, own, 4, buff(SCROLL.1, 1, 100, 3600)),
        skill(
            STONE,
            SkillMoral::MoralEnemy,
            3,
            vital(STONE.1, 1, -10, 0, 0, 0, 0),
        ),
    ];
    let items = [
        levels(POTION.0, 0, 40),
        levels(SCROLL.0, 60, 100),
        stackable(STONE.0),
    ];
    let mut c = Cast::with_items(skills, 20_000, items);
    let player = c.player_mut();
    player.level = level;
    for (index, item) in (0u16..).zip([POTION.0, SCROLL.0, STONE.0]) {
        let at = SlotRef::new(Container::Inventory, index).unwrap();
        let piece = ItemInstance::plain(ItemSerial(i64::from(index) + 1), ItemId(item), 5, 0);
        player.inventory.place(at, piece, true).unwrap();
    }
    c
}

#[test]
fn an_item_is_used_only_inside_its_levels() {
    for (ids, level, used) in [
        (POTION, 1, true),
        (POTION, 40, true),
        (POTION, 41, false),
        (SCROLL, 59, false),
        (SCROLL, 60, true),
    ] {
        let mut c = caster(level);
        let answer = result_of(&c.judge(&on_self(CASTING, ids.1)));
        let expected = (!used).then_some(SkillFailedType::UnknowFailed);
        assert_eq!(answer, Some(expected), "{ids:?} at {level}");
        c.send(on_self(CASTING, ids.1));
        assert_eq!(
            c.count(ids.0),
            if used { 4 } else { 5 },
            "{ids:?} at {level}"
        );
    }
}

/// The row's 10, not the formula of the class skills.
#[test]
fn a_stone_deals_the_amount_of_its_row() {
    let mut c = caster(82);
    let request = targeted(CASTING, STONE.1, c.w.monster_actor());
    c.send(request);
    assert_eq!(c.count(STONE.0), 4, "vacuum guard: it was thrown");
    assert_eq!(c.monster_hp(), 20_000 - 10);
}
