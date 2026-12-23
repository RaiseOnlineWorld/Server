//! The items that repair what their user wears (`MAGIC_TYPE3.DirectType` 35, Phase 4 Task 37):
//! `Repair Hammer` 30075397 (`FirstDamage` 100) and the foods, by the percent of their rows.

use ro_content::{MagicBase, MagicEffect};
use ro_game::effect::Effect;
use ro_game::equipment::{WearKind, wear_effect};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::SkillMoral;
use ro_util::{Gold, ItemId, ItemSerial};

use crate::harness::{CASTER, CASTING, Cast, FOOD, WORN_CLUB, WORN_VEST, on_self, result_of};
use crate::rows::{base, vital};

const HAMMER: i32 = 810_417_000;
const HAMMER_MAGIC: i32 = 30_075_397;
/// `Meat Skewer`: 25 %, no cast time, no cooldown.
const FOOD_MAGIC: i32 = 30_029_296;

fn skill(
    magic: i32,
    item: i32,
    cast: f32,
    cooldown: f32,
    percent: i32,
) -> (MagicBase, Vec<MagicEffect>) {
    let moral = SkillMoral::MoralSelf;
    (
        base(
            magic,
            0,
            0,
            0,
            item,
            cast,
            cooldown,
            25.0,
            moral,
            (3, 0),
            100,
            9,
        ),
        vec![vital(magic, 35, percent, 0, 0, 0, 0)],
    )
}

fn worn(index: u16) -> SlotRef {
    SlotRef::new(Container::Equipment, index).unwrap()
}

fn bag(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// The caster in the club and the vest with `durations` left, a hammer of 20 uses in slot 0, two foods in
/// slot 1 and a second worn-out vest in slot 2.
fn caster(durations: (i32, i32), food_percent: i32) -> Cast {
    let skills = vec![
        skill(HAMMER_MAGIC, HAMMER, 5.0, 1.0, 100),
        skill(FOOD_MAGIC, FOOD, 0.0, 0.0, food_percent),
    ];
    let mut c = Cast::new(skills, 20_000);
    let inventory = &mut c.player_mut().inventory;
    for (serial, at, item, amount, duration) in [
        (1, worn(6), WORN_CLUB, 1, durations.0),
        (2, worn(4), WORN_VEST, 1, durations.1),
        (3, bag(0), HAMMER, 1, 20),
        (4, bag(1), FOOD, 2, 0),
        (5, bag(2), WORN_VEST, 1, 7),
    ] {
        let piece = ItemInstance::plain(ItemSerial(serial), ItemId(item), amount, duration);
        inventory.place(at, piece, item == FOOD).unwrap();
    }
    c
}

/// The durations of the club, the vest and the vest in the bag, the hammer's uses and the foods.
fn state(c: &mut Cast) -> [i32; 5] {
    let foods = i32::try_from(c.count(FOOD)).unwrap();
    let inventory = &c.player_mut().inventory;
    let left = |at| inventory.get(at).map_or(0, |item| item.duration);
    [
        left(worn(6)),
        left(worn(4)),
        left(bag(2)),
        left(bag(0)),
        foods,
    ]
}

#[test]
fn the_hammer_repairs_everything_worn_for_one_use_and_no_gold() {
    let mut c = caster((0, 4000), 25);
    c.player_mut().gold = Gold(5);
    let effects = c.judge(&on_self(CASTING, HAMMER_MAGIC));
    assert_eq!(result_of(&effects), Some(None));
    c.send(on_self(CASTING, HAMMER_MAGIC));
    assert_eq!(state(&mut c), [10_000, 10_000, 7, 19, 2]);
    assert_eq!(c.player_mut().gold, Gold(5));
}

#[test]
fn a_hammer_with_nothing_to_repair_is_refused_and_keeps_its_use() {
    let mut c = caster((10_000, 10_000), 25);
    let effects = c.judge(&on_self(CASTING, HAMMER_MAGIC));
    assert!(matches!(result_of(&effects), Some(Some(_))));
    c.send(on_self(CASTING, HAMMER_MAGIC));
    assert_eq!(state(&mut c), [10_000, 10_000, 7, 20, 2]);
    // No cooldown was stamped: once a hit wore the club, the next one lands at once.
    let player = c.player_mut().clone();
    let limits = c.w.instance.txn_limits(c.p).unwrap();
    let items = &c.w.instance.view().content().items;
    let hit = wear_effect(&player, c.p, items, &limits, WearKind::Dealt, 80).unwrap();
    c.w.apply(vec![hit]);
    assert_eq!(state(&mut c), [9_998, 10_000, 7, 20, 2]);
    c.send(on_self(CASTING, HAMMER_MAGIC));
    assert_eq!(state(&mut c), [10_000, 10_000, 7, 19, 2]);
}

#[test]
fn a_food_gives_its_percent_of_the_maximum_and_never_more() {
    let mut c = caster((0, 9_000), 25);
    c.send(on_self(CASTING, FOOD_MAGIC));
    assert_eq!(state(&mut c), [2_500, 10_000, 7, 20, 1]);
    c.send(on_self(CASTING, FOOD_MAGIC));
    assert_eq!(state(&mut c), [5_000, 10_000, 7, 20, 0]);
}

/// Two uses in one tick, both judged against the damaged items: the second finds nothing to repair when it
/// lands, and takes nothing.
#[test]
fn the_second_use_of_one_tick_takes_nothing() {
    let mut c = caster((0, 4000), 100);
    let cast = || ro_protocol::TcpMessage::SkillCast(on_self(CASTING, FOOD_MAGIC));
    let landing = c.judge(&on_self(CASTING, FOOD_MAGIC));
    let lands = |effects: &[Effect]| {
        effects
            .iter()
            .filter(|e| matches!(e, Effect::CastLanding(landing) if landing.item.is_some()))
            .count()
    };
    assert_eq!(lands(&landing), 1, "vacuum guard: a paying landing");
    c.w.send(CASTER, cast());
    c.w.send(CASTER, cast());
    c.w.step();
    assert_eq!(state(&mut c), [10_000, 10_000, 7, 20, 1]);
    // Planned twice against the same state, as two requests of one tick are.
    let mut c = caster((0, 4000), 100);
    let mut twice = c.judge(&on_self(CASTING, FOOD_MAGIC));
    twice.extend(c.judge(&on_self(CASTING, FOOD_MAGIC)));
    assert_eq!(lands(&twice), 2, "vacuum guard");
    c.w.apply(twice);
    assert_eq!(state(&mut c), [10_000, 10_000, 7, 20, 1]);
}
