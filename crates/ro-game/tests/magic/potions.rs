//! The potions after the E2E-A fix round (2026-12-15; `docs/phase-3/official-session-mining.md`
//! "Potion refusals re-examined"; K164, K166, K168, K170): a potion is usable at full HP or MP; the
//! lock is the bucket of the skill table's fields (`Skill` 0, a consumable; `Type1` 3; the
//! `MAGIC_TYPE3.DirectType` family): the health and mana rows (111, 112), potions and fish foods
//! alike, share the normal lock, the rejuvenation potions (114) have their own; the lock runs for
//! the used row's own `ReCastTime`, stamped exactly (observed for the health and mana potions: all
//! 10 official refusals lie 0.66-2.01 s after the last accepted potion, every accepted one at least
//! 2.15 s after it); a rejuvenation row with an over-time part restores HP and MP in steps. The one
//! consumable heal over time of K168 and K170 is `heals_over_time.rs`.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect};
use ro_game::effect::Effect;
use ro_game::item::{Container, Inventory, ItemInstance, SlotRef};
use ro_protocol::enums::{SkillFailedType, SkillMoral};
use ro_util::{ItemId, ItemSerial};

use crate::harness::{CASTING, Cast, every_skill, has_violation, on_self, result_of};
use crate::rows::{
    FOOD_ITEM, GREAT_HEALTH_POTION, HEALTH_POTION_ITEM, MANA_POTION_ITEM, REJUVENATION_ITEM,
    SPRINT_112, base, vital,
};

/// `Great mana potion` 30075643: type 3 direct 112, +2000; self, item 389020000, `CastTime` 5,
/// `ReCastTime` 2.0, `ItemGroup` 9 (the re-mine's row table).
const GREAT_MANA_POTION: i32 = 30_075_643;
/// `Medium Rejuvenation Potion` 30029861: type 3 direct 114, +400 HP and MP, `ReCastTime` 60; its
/// item is left out here (a stand-in: the lock is what the test reads).
const REJUVENATION_POTION: i32 = 30_029_861;
/// `Big Rejuvenation Potion` 30029860: type 3 direct 114, +800, `ReCastTime` 60 (item left out).
const BIG_REJUVENATION_POTION: i32 = 30_029_860;
/// `Superior Rejuvenation Potion` 30029196: type 3 direct 114, `FirstDamage` 0, `TimeDamage` 1500
/// over `Duration` 20 s ("Restores 1500 HP and 1500 MP in 20s. CD: 60s."), item 650012271.
const SUPERIOR_REJUVENATION_POTION: i32 = 30_029_196;
/// `Pigfish` 30029268: type 3 direct 111, +320, `ReCastTime` 2.5 (a fish food; item left out).
const PIGFISH: i32 = 30_029_268;
/// `Seabass` 30029269: type 3 direct 111, +240, `ReCastTime` 2.5 (item left out).
const SEABASS: i32 = 30_029_269;

fn great_mana_potion() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            GREAT_MANA_POTION,
            0,
            0,
            0,
            MANA_POTION_ITEM,
            5.0,
            2.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(GREAT_MANA_POTION, 112, 2000, 0, 0, 0, 0)],
    )
}

fn rejuvenation_potion(id: i32, amount: i32) -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            id,
            0,
            0,
            0,
            FOOD_ITEM,
            5.0,
            60.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(id, 114, amount, 0, 0, 0, 0)],
    )
}

/// A self-cast type-3 row of `direct` with `first` at once, `over_time` over `duration_s`, the item
/// `item` (0: [`FOOD_ITEM`]) and `ReCastTime` `recast_s`.
pub(crate) fn potion_row(
    id: i32,
    direct: i32,
    first: i32,
    over_time: i32,
    duration_s: u32,
    item: i32,
    recast_s: f32,
) -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            id,
            0,
            0,
            0,
            if item == 0 { FOOD_ITEM } else { item },
            5.0,
            recast_s,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(id, direct, first, over_time, 0, duration_s, 0)],
    )
}

/// The fish foods as the build holds them: direct type 111, `ReCastTime` 2.5.
fn fish(recast_s: f32) -> Vec<(MagicBase, Vec<MagicEffect>)> {
    vec![
        potion_row(PIGFISH, 111, 320, 0, 0, 0, recast_s),
        potion_row(SEABASS, 111, 240, 0, 0, 0, recast_s),
    ]
}

/// The caster with the health, mana and rejuvenation potions and ten of each potion item.
fn potions() -> Cast {
    potions_with(fish(2.5))
}

/// [`potions`] with the rows `extra` added.
pub(crate) fn potions_with(extra: Vec<(MagicBase, Vec<MagicEffect>)>) -> Cast {
    let mut skills = every_skill();
    skills.push(great_mana_potion());
    skills.push(rejuvenation_potion(REJUVENATION_POTION, 400));
    skills.push(rejuvenation_potion(BIG_REJUVENATION_POTION, 800));
    skills.push(potion_row(
        SUPERIOR_REJUVENATION_POTION,
        114,
        0,
        1500,
        20,
        REJUVENATION_ITEM,
        60.0,
    ));
    skills.extend(extra);
    let mut c = Cast::new(skills, 20_000);
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_001);
    c.give(1, MANA_POTION_ITEM, 10, 9_000_002);
    c
}

pub(crate) fn landed(effects: &[Effect]) -> bool {
    effects.iter().any(|e| matches!(e, Effect::CastLanding(_)))
}

/// A health potion at full HP and a mana potion at full MP are accepted and consumed (the full-HP
/// refusal lost its evidence: the D4-D refusals were inside the normal potion lock).
#[test]
fn potions_at_full_hp_and_mp_are_accepted_and_consumed() {
    let mut c = potions();
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (4154, 3336),
        "vacuum guard: full HP and MP"
    );
    let effects = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(result_of(&effects), Some(None), "accepted at full HP");
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9, "consumed");
    assert_eq!(c.unit().health, 4154, "the heal stops at the maximum");
    c.wait(Duration::from_secs(3));
    let effects = c.judge(&on_self(CASTING, GREAT_MANA_POTION));
    assert_eq!(result_of(&effects), Some(None), "accepted at full MP");
    c.send(on_self(CASTING, GREAT_MANA_POTION));
    assert_eq!(c.count(MANA_POTION_ITEM), 9, "consumed");
    assert_eq!(c.unit().mana, 3336);
}

/// A potion that lies only in a bag is refused at the c2s 0x19 gate and stays there: the official
/// consume scans the main inventory alone (G-P3-42, `docs/phase-4/re-bags.md` QB-1). The same potion
/// in the inventory is used.
#[test]
fn a_potion_that_lies_only_in_a_bag_is_refused() {
    let mut c = potions();
    let in_bag = SlotRef::new(Container::Bag, 3).unwrap();
    let mut inventory = Inventory::new();
    let potion = ItemInstance::plain(ItemSerial(9_000_001), ItemId(HEALTH_POTION_ITEM), 10, 0);
    inventory.place(in_bag, potion, true).unwrap();
    c.player_mut().inventory = inventory;
    c.player_mut().unit.health = 1000;
    let effects = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(!landed(&effects));
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.unit().health, 1000, "nothing healed");
    let held = c.player_mut().inventory.get(in_bag).unwrap().amount;
    assert_eq!(held, 10, "nothing taken from the bag");
    // Vacuum guard.
    c.give(0, HEALTH_POTION_ITEM, 10, 9_000_003);
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.unit().health, 1800);
    let held = c.player_mut().inventory.get(in_bag).unwrap().amount;
    assert_eq!(held, 10, "the inventory pays, not the bag");
}

/// A mana potion 1.5 s after a health potion is refused with s2c 0x20 `failed_type` 0 and no
/// violation (the official client sends it: it gates only the same magic id); 1.95 s after it is
/// still refused (the lock stamps `ReCastTime` 2.0 s exactly, not less `CooldownGracePercent`);
/// at 2.2 s it is accepted.
#[test]
fn a_mana_potion_inside_the_normal_potion_lock_is_refused() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.mana = 500;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.unit().health,
        1800,
        "vacuum guard: the health potion landed"
    );
    c.wait(Duration::from_millis(1500));
    let effects = c.judge(&on_self(CASTING, GREAT_MANA_POTION));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed)),
        "1.5 s: refused with s2c 0x20, failed_type 0"
    );
    assert!(!landed(&effects), "no landing, nothing paid");
    assert!(
        !has_violation(&effects),
        "the client sends it: no violation"
    );
    c.send(on_self(CASTING, GREAT_MANA_POTION));
    assert_eq!(c.unit().mana, 500, "nothing restored");
    assert_eq!(c.count(MANA_POTION_ITEM), 10, "nothing consumed");
    // 1.95 s after the health potion.
    c.wait(Duration::from_millis(400));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_MANA_POTION))),
        Some(Some(SkillFailedType::UnknowFailed)),
        "1.95 s: still inside the 2.0 s normal potion lock"
    );
    // 2.2 s after the health potion.
    c.wait(Duration::from_millis(250));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_MANA_POTION))),
        Some(None),
        "2.2 s: accepted"
    );
    c.send(on_self(CASTING, GREAT_MANA_POTION));
    assert_eq!(c.unit().mana, 2500);
    assert_eq!(c.count(MANA_POTION_ITEM), 9);
}

/// The same potion again is refused until its `ReCastTime` (2.0 s) has passed and accepted from
/// then on: the potion's own stamp is exact too.
#[test]
fn the_same_potion_is_refused_until_its_recast_time_exactly() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    c.wait(Duration::from_millis(1950));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(Some(SkillFailedType::UnknowFailed)),
        "1.95 s"
    );
    c.wait(Duration::from_millis(50));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(None),
        "2.0 s"
    );
}

/// K164: a rejuvenation potion (114) does not lock the normal potions: a health potion 1 s later
/// is accepted. The lock is no general cast lock either (a `Sprint` 0.1 s after a potion is
/// accepted, finding 4 of the re-mine).
#[test]
fn a_rejuvenation_potion_does_not_block_a_health_potion() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, REJUVENATION_POTION));
    assert_eq!(
        c.unit().health,
        1400,
        "vacuum guard: the rejuvenation potion landed"
    );
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(None),
        "a health potion 1 s after a rejuvenation potion"
    );
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9, "it landed");
    c.wait(Duration::from_millis(100));
    let sprint = c.judge(&on_self(CASTING, SPRINT_112));
    assert_eq!(result_of(&sprint), Some(None), "not a general cast lock");
}

/// K164: the normal potions never lock the rejuvenation potions: one 0.5 s after a health potion
/// is accepted.
#[test]
fn a_health_potion_does_not_block_a_rejuvenation_potion() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.unit().health,
        1800,
        "vacuum guard: the health potion landed"
    );
    c.wait(Duration::from_millis(500));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, REJUVENATION_POTION))),
        Some(None),
        "a rejuvenation potion 0.5 s after a health potion"
    );
}

/// K164: the rejuvenation potions share their own lock, stamped with the used potion's
/// `ReCastTime` (60 s): a second rejuvenation potion, of another row, inside it is refused; after
/// it, accepted.
#[test]
fn a_second_rejuvenation_potion_inside_its_own_lock_is_refused() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, REJUVENATION_POTION));
    assert_eq!(c.unit().health, 1400, "vacuum guard: the first landed");
    c.wait(Duration::from_secs(30));
    for id in [BIG_REJUVENATION_POTION, REJUVENATION_POTION] {
        let effects = c.judge(&on_self(CASTING, id));
        assert_eq!(
            result_of(&effects),
            Some(Some(SkillFailedType::UnknowFailed)),
            "{id} 30 s after a rejuvenation potion"
        );
        assert!(!has_violation(&effects));
    }
    c.wait(Duration::from_secs(31));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, BIG_REJUVENATION_POTION))),
        Some(None),
        "61 s after it"
    );
}

/// Two potions of the normal lock judged in one tick: the first lands, the apply-time judge refuses
/// the second (its lock was stamped by the first in the same apply pass).
#[test]
fn two_normal_potions_in_one_tick_land_once() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.mana = 500;
    let mut tick = c.judge(&on_self(CASTING, GREAT_HEALTH_POTION));
    let mana = c.judge(&on_self(CASTING, GREAT_MANA_POTION));
    assert!(
        landed(&tick) && landed(&mana),
        "vacuum guard: both land in compute"
    );
    tick.extend(mana);
    c.w.apply(tick);
    assert_eq!(c.unit().health, 1800, "the first landed");
    assert_eq!(c.unit().mana, 500, "the second was refused at apply");
    assert_eq!(c.count(MANA_POTION_ITEM), 10);
}

/// n-7: a rejuvenation potion and a health potion judged in one tick both land: the apply-time
/// judge holds each to its own lock (K164).
#[test]
fn a_rejuvenation_and_a_health_potion_in_one_tick_both_land() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    let mut tick = c.judge(&on_self(CASTING, REJUVENATION_POTION));
    tick.extend(c.judge(&on_self(CASTING, GREAT_HEALTH_POTION)));
    c.w.apply(tick);
    assert_eq!(c.unit().health, 1000 + 400 + 800, "both landed");
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9);
}

/// K168: the fish foods share the normal lock (the row's type: direct 111), and the lock runs for
/// the used row's own `ReCastTime`: a fish 1 s after a health potion is refused, a health potion
/// 2.1 s after a fish refused and 2.6 s after it accepted (riserehberi: a Flounder and a Great mana
/// potion cannot be used together).
#[test]
fn the_fish_foods_share_the_normal_lock_for_their_own_recast_time() {
    let mut c = potions();
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.next_regen_at = None;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.unit().health,
        1800,
        "vacuum guard: the health potion landed"
    );
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, PIGFISH))),
        Some(Some(SkillFailedType::UnknowFailed)),
        "a fish 1 s after a health potion"
    );
    c.wait(Duration::from_millis(1500));
    c.send(on_self(CASTING, PIGFISH));
    assert_eq!(c.unit().health, 1800 + 320, "vacuum guard: the fish landed");
    c.wait(Duration::from_millis(2100));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(Some(SkillFailedType::UnknowFailed)),
        "a health potion 2.1 s after a fish"
    );
    c.wait(Duration::from_millis(500));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(None),
        "a health potion 2.6 s after a fish"
    );
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, SEABASS))),
        Some(None),
        "another fish 2.6 s after a fish"
    );
}

/// K168: the lock is the row's type in our tables: the same `Pigfish` row with its direct type
/// changed to 114 moves into the rejuvenation lock, so it is accepted 1 s after a health potion.
#[test]
fn the_lock_follows_the_rows_direct_type() {
    let mut c = potions_with(vec![potion_row(PIGFISH, 114, 320, 0, 0, 0, 2.5)]);
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.next_regen_at = None;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.unit().health,
        1800,
        "vacuum guard: the health potion landed"
    );
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, PIGFISH))),
        Some(None),
        "the changed row is outside the normal lock"
    );
}

/// K164 within K166: the direct type's family is part of the lock: the `Small Rejuvenation Potion`
/// row (114) with its `ReCastTime` changed to the potions' 2.0 s keeps a lock of its own, so a
/// health potion 1 s after it is accepted.
#[test]
fn a_rejuvenation_row_with_the_potions_recast_time_keeps_its_own_lock() {
    let small = 30_029_862;
    let mut c = potions_with(vec![potion_row(small, 114, 200, 0, 0, 0, 2.0)]);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, small));
    assert_eq!(
        c.unit().health,
        1200,
        "vacuum guard: the rejuvenation potion landed"
    );
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(None),
        "a health potion 1 s after a rejuvenation potion of the same ReCastTime"
    );
}

/// o-1: `Superior Rejuvenation Potion` (`FirstDamage` 0, `TimeDamage` 1500 over 20 s) restores
/// nothing at once and 1500 HP and 1500 MP over 20 s in `DotStepMs` (2 s) steps of 150; its piece
/// is consumed at the landing, which starts the 60 s rejuvenation lock (n-10).
// covers-skill: restore-over-time
#[test]
fn the_superior_rejuvenation_potion_restores_over_time() {
    let mut c = potions();
    c.give(2, REJUVENATION_ITEM, 10, 9_000_003);
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.mana = 500;
    // The caster's own regeneration (Task 29) is stopped: only the steps change its HP and MP.
    c.player_mut().unit.next_regen_at = None;
    c.send(on_self(CASTING, SUPERIOR_REJUVENATION_POTION));
    assert_eq!(c.count(REJUVENATION_ITEM), 9, "the piece is consumed");
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (1000, 500),
        "nothing at once"
    );
    let slots = c.unit().combat.over_time.clone();
    assert_eq!(slots.len(), 1);
    assert_eq!((slots[0].ticks_left, slots[0].per_tick), (10, 150));
    c.wait(Duration::from_millis(1900));
    assert_eq!((c.unit().health, c.unit().mana), (1000, 500), "1.95 s");
    c.wait(Duration::from_millis(100));
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (1150, 650),
        "2 s: one step"
    );
    c.wait(Duration::from_secs(18));
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (2500, 2000),
        "20 s: 1500 HP and 1500 MP"
    );
    assert!(
        c.unit().combat.over_time.is_empty(),
        "the last step ends it"
    );
    // n-10: its landing stamped the rejuvenation lock (`ReCastTime` 60 s): another rejuvenation
    // potion 21 s after it is refused.
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, BIG_REJUVENATION_POTION))),
        Some(Some(SkillFailedType::UnknowFailed)),
        "a rejuvenation potion 21 s after the superior one"
    );
}

/// K170: the lock's bucket is a consumable's (`Skill` 0): a class skill whose first row has a
/// potion direct type (111, on the Paladin's page 1125) is outside the normal lock, so it is
/// accepted 1 s after a health potion.
#[test]
fn a_class_skill_of_a_potion_direct_type_is_outside_the_locks() {
    let class_heal = 30_900_020;
    let row = (
        base(
            class_heal,
            1125,
            1,
            0,
            0,
            5.0,
            2.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(class_heal, 111, 300, 0, 0, 0, 0)],
    );
    let mut c = potions_with(vec![row]);
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.next_regen_at = None;
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(
        c.unit().health,
        1800,
        "vacuum guard: the health potion landed"
    );
    c.wait(Duration::from_secs(1));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, class_heal))),
        Some(None),
        "a class skill of direct type 111 1 s after a health potion"
    );
}
