//! The 31 items of build 2026-12-04 that hold several uses (`Kind` 255, `Duration` above 1) and are
//! used up by a magic, each through its own skill row (`dump_ram_MAGIC`, `dump_ram_MAGIC_TYPE3`,
//! `dump_ram_MAGIC_TYPE4`; final review C-1): a cast takes one use of the piece, a refused cast takes
//! none, and the last use removes the piece.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::SkillMoral;
use ro_util::{ItemId, ItemSerial};

use crate::harness::{CASTING, Cast, on_self, result_of};
use crate::rows::{PACKS, base, buff, vital};

/// The first effect of a row: `BuffType` and seconds, or `DirectType` and `FirstDamage`.
#[derive(Debug, Clone, Copy)]
enum First {
    Buff(i32, u32),
    Vital(i32, i32),
}
use First::{Buff, Vital};

/// Item, its uses, the magic, `CastTime`, `ReCastTime`, `SuccessRate`, the first effect.
type Row = (i32, i32, i32, f32, f32, i32, First);

const ROWS: [Row; 32] = [
    (379_129_000, 30, 30_028_284, 0.0, 0.0, 0, Buff(6, 3600)),
    (379_129_000, 30, 30_028_519, 0.0, 0.0, 0, Buff(6, 3600)),
    (800_010_000, 30, 30_028_257, 0.0, 0.0, 100, Buff(2, 3600)),
    (800_013_000, 30, 30_028_190, 0.0, 60.0, 100, Buff(1, 3600)),
    (800_014_000, 30, 30_028_189, 0.0, 0.0, 100, Buff(4, 3600)),
    (800_016_000, 30, 30_028_187, 0.0, 60.0, 100, Buff(1, 3600)),
    (800_017_000, 30, 30_028_186, 0.0, 0.0, 100, Buff(2, 3600)),
    (800_020_000, 30, 30_028_181, 0.0, 60.0, 100, Buff(1, 3600)),
    (800_021_000, 30, 30_028_184, 0.0, 0.0, 100, Buff(1, 3600)),
    (800_022_000, 30, 30_028_183, 0.0, 0.0, 100, Buff(2, 3600)),
    (800_023_000, 20, 30_028_182, 0.0, 0.0, 100, Buff(7, 3600)),
    (800_024_000, 30, 30_028_484, 0.0, 0.0, 100, Buff(4, 3600)),
    (800_025_000, 30, 30_028_482, 0.0, 0.0, 100, Buff(1, 3600)),
    (800_026_000, 50, 30_028_480, 0.0, 0.0, 100, Buff(4, 1800)),
    (800_027_000, 10, 30_028_180, 0.0, 0.0, 100, Buff(55, 3600)),
    (800_031_000, 30, 30_028_434, 0.0, 0.0, 100, Buff(226, 1200)),
    (800_032_000, 30, 30_028_433, 0.0, 0.0, 100, Buff(230, 1200)),
    (800_033_000, 30, 30_028_432, 0.0, 0.0, 100, Buff(227, 1200)),
    (800_034_000, 30, 30_028_431, 0.0, 0.0, 100, Buff(228, 1200)),
    (800_035_000, 30, 30_028_430, 0.0, 0.0, 100, Buff(229, 1200)),
    (800_036_000, 30, 30_028_429, 0.0, 0.0, 100, Buff(233, 1200)),
    (800_037_000, 30, 30_028_428, 0.0, 0.0, 100, Buff(231, 1200)),
    (800_038_000, 30, 30_028_427, 0.0, 0.0, 100, Buff(232, 1200)),
    (800_039_000, 30, 30_028_426, 0.0, 0.0, 100, Buff(234, 1200)),
    (800_040_000, 2, 30_028_425, 0.0, 0.0, 100, Buff(234, 1200)),
    (
        810_410_700,
        1000,
        30_075_584,
        5.0,
        2.0,
        100,
        Vital(111, 800),
    ),
    (
        810_410_800,
        1000,
        30_075_642,
        5.0,
        2.0,
        100,
        Vital(112, 2000),
    ),
    (
        810_415_500,
        1000,
        30_075_541,
        5.0,
        2.0,
        100,
        Vital(111, 1000),
    ),
    (
        810_415_600,
        1000,
        30_075_540,
        5.0,
        2.0,
        100,
        Vital(112, 3000),
    ),
    (
        810_415_700,
        1000,
        30_075_539,
        5.0,
        2.0,
        100,
        Vital(111, 1000),
    ),
    (
        810_415_800,
        1000,
        30_075_538,
        5.0,
        2.0,
        100,
        Vital(112, 3000),
    ),
    (REPAIR_HAMMER, 20, 30_075_397, 5.0, 1.0, 100, Vital(35, 100)),
];

/// `Repair Hammer`: refused here, where nothing worn misses durability; `repair.rs` has its effect.
const REPAIR_HAMMER: i32 = 810_417_000;

fn skill(&(item, _, magic, cast, recast, success, first): &Row) -> (MagicBase, Vec<MagicEffect>) {
    let (kind, range, row) = match first {
        Buff(kind, seconds) => (4, 0.0, buff(magic, kind, 100, seconds)),
        Vital(direct, amount) => (3, 25.0, vital(magic, direct, amount, 0, 0, 0, 0)),
    };
    (
        base(
            magic,
            0,
            0,
            0,
            item,
            cast,
            recast,
            range,
            SkillMoral::MoralSelf,
            (kind, 0),
            success,
            9,
        ),
        vec![row],
    )
}

fn slot() -> SlotRef {
    SlotRef::new(Container::Inventory, 0).unwrap()
}

/// The caster with one piece of the row's item that holds `uses`.
fn holding(row: &Row, uses: i32) -> Cast {
    let mut c = Cast::new(vec![skill(row)], 20_000);
    let piece = ItemInstance::plain(ItemSerial(9_000_001), ItemId(row.0), 1, uses);
    c.player_mut()
        .inventory
        .place(slot(), piece, false)
        .unwrap();
    c
}

fn left(c: &mut Cast) -> Option<i32> {
    c.player_mut().inventory.get(slot()).map(|item| {
        assert_eq!(item.amount, 1);
        item.duration
    })
}

/// The staff defence scroll, whose effect has no input (G-P3-112): the cast is refused and takes no use (K222).
const WITHOUT_AN_EFFECT: i32 = 233;

#[test]
fn every_pack_of_the_build_pays_one_use_per_cast() {
    let mut items = ROWS.map(|(item, uses, ..)| (item, uses)).to_vec();
    items.dedup();
    assert_eq!(items, PACKS);
    let (mut paid, mut refused) = (0, 0);
    for row in &ROWS {
        let (item, uses, magic) = (row.0, row.1, row.2);
        let mut c = holding(row, uses);
        c.player_mut().unit.health = 1000;
        c.player_mut().unit.mana = 100;
        let effects = c.judge(&on_self(CASTING, magic));
        let no_effect = matches!(row.6, Buff(WITHOUT_AN_EFFECT, _));
        if item == REPAIR_HAMMER || no_effect {
            assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
            c.send(on_self(CASTING, magic));
            assert_eq!(left(&mut c), Some(uses), "a refused cast takes no use");
            assert!(c.unit().buffs.is_empty());
            refused += 1;
            continue;
        }
        assert_eq!(result_of(&effects), Some(None), "{item} is accepted");
        c.send(on_self(CASTING, magic));
        assert_eq!(left(&mut c), Some(uses - 1), "{item}");
        // At once again: the cooldown or the running buff refuses it, nothing is taken.
        c.send(on_self(CASTING, magic));
        assert_eq!(left(&mut c), Some(uses - 1), "{item}: refused");
        if let Vital(..) = row.6 {
            c.wait(Duration::from_secs(3));
            c.send(on_self(CASTING, magic));
            assert_eq!(left(&mut c), Some(uses - 2), "{item}: the next one");
        }
        paid += 1;
    }
    assert_eq!((paid, refused), (30, 2), "vacuum guard");
}

#[test]
fn the_last_use_of_a_pack_lands_and_a_pack_without_uses_is_refused() {
    let row = &ROWS[25];
    let mut c = holding(row, 1);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, row.2));
    assert_eq!(c.unit().health, 1800, "the last use heals");
    assert_eq!(left(&mut c), None, "and the piece is gone");
    let mut c = holding(row, 0);
    c.player_mut().unit.health = 1000;
    let effects = c.judge(&on_self(CASTING, row.2));
    assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
    c.send(on_self(CASTING, row.2));
    assert_eq!((c.unit().health, left(&mut c)), (1000, Some(0)));
}

/// Final review M-6: a pack whose time is over is refused by the cast's own check, before a cast bar or an
/// animation starts, also while the sweep that would remove it waits for the database.
#[test]
fn a_pack_whose_time_is_over_is_refused_at_the_gate() {
    let row = &ROWS[25];
    for (seconds_left, accepted) in [(0, false), (1, true)] {
        let mut c = holding(row, 5);
        let now = c.w.instance.view().unix_s();
        let end = jiff::Timestamp::from_second(now + seconds_left).unwrap();
        let inventory = &mut c.player_mut().inventory;
        let mut piece = *inventory.get(slot()).unwrap();
        piece.expires_at = Some(end);
        *inventory = ro_game::item::Inventory::new();
        inventory.place(slot(), piece, false).unwrap();
        let effects = c.judge(&on_self(CASTING, row.2));
        assert_eq!(
            result_of(&effects) == Some(None),
            accepted,
            "{seconds_left}"
        );
    }
}
