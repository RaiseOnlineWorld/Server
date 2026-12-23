//! The Quiver of Eternity (K241, web shop product 287): with it and at least five arrows in the bag a
//! shot takes no arrow; everything else of the shot stays.

use jiff::{SignedDuration, Timestamp};
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_protocol::enums::SkillFailedType;
use ro_util::{ItemId, ItemSerial};

use crate::arrows::open_and_release;
use crate::harness::{CASTING, Cast, result_of, targeted};
use crate::rows::{self, ARROW_ITEM, QUIVER_ITEM, SPEAR_ITEM};

/// An arrow skill of three arrows.
const SKILL: i32 = 30_900_061;
/// The MP before a shot.
const MANA: i32 = 3336;

/// A caster of [`SKILL`] with `arrows` arrows.
fn archer(arrows: u32) -> Cast {
    let mut c = Cast::new(
        vec![rows::paladin_arrow(SKILL, 3, 100, 35, 0.0)],
        10_000_000,
    );
    c.give(0, ARROW_ITEM, arrows, 9_000_002);
    c
}

/// The server's wall clock of the caster's instance.
fn wall(c: &Cast) -> Timestamp {
    Timestamp::from_second(c.w.instance.view().unix_s()).unwrap()
}

/// Puts a quiver that ends `end` from now (`None`: without an end) into slot 1.
fn quiver(c: &mut Cast, end: Option<SignedDuration>) {
    let mut item = ItemInstance::plain(ItemSerial(9_000_003), ItemId(QUIVER_ITEM), 1, 1);
    item.expires_at = end.map(|d| wall(c).checked_add(d).unwrap());
    let at = SlotRef::new(Container::Inventory, 1).unwrap();
    c.player_mut().inventory.place(at, item, false).unwrap();
}

fn shoot(c: &mut Cast) {
    let monster = c.w.monster_actor();
    open_and_release(c, SKILL, Some(monster));
}

#[test]
fn a_shot_with_the_quiver_takes_no_arrow_and_still_costs_and_hits() {
    let mut c = archer(5);
    quiver(&mut c, None);
    shoot(&mut c);
    assert_eq!(c.count(ARROW_ITEM), 5, "eternal");
    assert_eq!(c.count(QUIVER_ITEM), 1, "the quiver is not used up");
    assert_eq!(c.unit().mana, MANA - 35, "the MP is paid");
    assert_eq!(c.unit().combat.arrows.len(), 3, "all three arrows fly");
    let hp = c.monster_hp();
    c.w.step();
    assert!(c.monster_hp() < hp, "they land");
    // The next shot as well: nothing was used up in secret.
    c.wait(std::time::Duration::from_secs(1));
    shoot(&mut c);
    assert_eq!(c.count(ARROW_ITEM), 5);
}

#[test]
fn a_shot_with_the_quiver_and_fewer_than_five_arrows_takes_them() {
    let mut c = archer(4);
    quiver(&mut c, None);
    shoot(&mut c);
    assert_eq!(c.count(ARROW_ITEM), 1);
}

#[test]
fn the_quiver_creates_no_arrows() {
    let mut c = archer(2);
    quiver(&mut c, None);
    let monster = c.w.monster_actor();
    let effects = c.judge(&targeted(CASTING, SKILL, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed)),
        "two arrows of three"
    );
}

/// The premium package gives a quiver of 30 days: it works until its end, not after.
#[test]
fn a_quiver_works_only_until_its_end() {
    let mut c = archer(10);
    quiver(&mut c, Some(SignedDuration::from_hours(720)));
    shoot(&mut c);
    assert_eq!(c.count(ARROW_ITEM), 10, "running");
    let mut c = archer(10);
    quiver(&mut c, Some(SignedDuration::from_secs(-1)));
    shoot(&mut c);
    assert_eq!(c.count(ARROW_ITEM), 7, "ended");
}

/// A thrown spear is no arrow: it is used up beside the quiver.
#[test]
fn the_quiver_keeps_nothing_but_arrows() {
    let (mut base, effects) = rows::paladin_arrow(SKILL, 1, 100, 35, 0.0);
    base.required_item = Some(ItemId(SPEAR_ITEM));
    let mut c = Cast::new(vec![(base, effects)], 10_000_000);
    c.give(0, SPEAR_ITEM, 10, 9_000_002);
    c.give(2, ARROW_ITEM, 10, 9_000_004);
    quiver(&mut c, None);
    shoot(&mut c);
    assert_eq!(c.count(SPEAR_ITEM), 9);
    assert_eq!(c.count(ARROW_ITEM), 10);
}
