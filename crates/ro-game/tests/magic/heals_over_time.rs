//! One heal over time (K168, K170; the E2E-A fix round): a consumable's heal over time is a row of
//! the skill table's bucket `Skill` 0 (a consumable), `Type1` 3, `MAGIC_TYPE3.TimeDamage` above 0
//! over a `Duration` above 0 (Catfish, Pinfish, the HP Recovery potions, the Superior Rejuvenation
//! Potion; the MP ones are not built); while one runs on its target a second is refused with s2c
//! 0x20 and nothing is consumed; an instant potion and a class skill's heal over time are outside
//! the rule (riserehberi:19461; K170).

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect, MagicId};
use ro_protocol::enums::{SkillFailedType, SkillMoral};

use crate::harness::{CASTING, Cast, has_violation, on_self, result_of};
use crate::potions::{landed, potion_row, potions_with};
use crate::rows::{
    CATFISH_ITEM, GREAT_HEALTH_POTION, HEALTH_POTION_ITEM, HP_RECOVERY_ITEM, base, vital,
};

/// `Catfish` 30029262: type 3 direct 1, 800 HP over 10 s, `ReCastTime` 2.5, item 650004190.
const CATFISH: i32 = 30_029_262;
/// `Great HP Recovery Potion` 30029867: type 3 direct 1, 1200 HP over 10 s, `ReCastTime` 30,
/// item 650012180.
const HP_RECOVERY_POTION: i32 = 30_029_867;
/// A class skill's heal over time (a `Restoration`-like self row on the Paladin's page 1125, no
/// item): 600 HP over 10 s, `ReCastTime` 5.
const CLASS_HEAL_OVER_TIME: i32 = 30_900_021;
/// A consumable row whose over-time part is shorter than `DotStepMs` (600 HP over 1 s: no step).
const SHORT_HEAL_OVER_TIME: i32 = 30_900_022;
/// `Accessory Passive Bonus` 30028717: `Skill` 2115 (no consumable), `UseItem` 379068000 (a Golden
/// Bar), type 3 direct 1, 2000 HP over 5 s.
const ACCESSORY_PASSIVE_BONUS: i32 = 30_028_717;

fn class_heal_over_time() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            CLASS_HEAL_OVER_TIME,
            1125,
            1,
            0,
            0,
            5.0,
            5.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(CLASS_HEAL_OVER_TIME, 1, 0, 600, 0, 10, 0)],
    )
}

fn accessory_passive_bonus() -> (MagicBase, Vec<MagicEffect>) {
    (
        base(
            ACCESSORY_PASSIVE_BONUS,
            2115,
            0,
            250,
            379_068_000,
            15.0,
            0.0,
            25.0,
            SkillMoral::MoralSelf,
            (3, 0),
            100,
            9,
        ),
        vec![vital(ACCESSORY_PASSIVE_BONUS, 1, 0, 2000, 0, 5, 0)],
    )
}

/// The caster with a `Catfish` and a `Great HP Recovery Potion` (five pieces each), its own
/// regeneration stopped.
fn heals_over_time() -> Cast {
    let mut c = potions_with(vec![
        potion_row(CATFISH, 1, 0, 800, 10, CATFISH_ITEM, 2.5),
        potion_row(HP_RECOVERY_POTION, 1, 0, 1200, 10, HP_RECOVERY_ITEM, 30.0),
        class_heal_over_time(),
        potion_row(SHORT_HEAL_OVER_TIME, 1, 0, 600, 1, 0, 2.5),
        accessory_passive_bonus(),
    ]);
    c.give(3, CATFISH_ITEM, 5, 9_000_004);
    c.give(4, HP_RECOVERY_ITEM, 5, 9_000_005);
    c.player_mut().unit.health = 1000;
    c.player_mut().unit.next_regen_at = None;
    c
}

/// K168: only one consumable heal over time runs at a time. While a `Catfish` heals, a `Great HP
/// Recovery Potion` and a second `Catfish` are refused with s2c 0x20 (no violation, nothing
/// consumed); once the `Catfish` has ended, the potion is accepted.
#[test]
fn only_one_heal_over_time_runs_at_a_time() {
    let mut c = heals_over_time();
    c.send(on_self(CASTING, CATFISH));
    assert_eq!(c.count(CATFISH_ITEM), 4, "vacuum guard: the Catfish landed");
    assert_eq!(c.unit().combat.over_time.len(), 1);
    c.wait(Duration::from_secs(3));
    for id in [HP_RECOVERY_POTION, CATFISH] {
        let effects = c.judge(&on_self(CASTING, id));
        assert_eq!(
            result_of(&effects),
            Some(Some(SkillFailedType::UnknowFailed)),
            "{id} while a Catfish heals"
        );
        assert!(!has_violation(&effects));
        assert!(!landed(&effects), "nothing paid");
    }
    c.send(on_self(CASTING, HP_RECOVERY_POTION));
    assert_eq!(c.count(HP_RECOVERY_ITEM), 5, "nothing consumed");
    assert_eq!(c.unit().combat.over_time.len(), 1, "the Catfish alone");
    c.wait(Duration::from_secs(8));
    assert!(
        c.unit().combat.over_time.is_empty(),
        "vacuum guard: the Catfish ended at 10 s"
    );
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, HP_RECOVERY_POTION))),
        Some(None),
        "after it, accepted"
    );
}

/// K168: two consumable heals over time judged in one tick: the first lands, the apply-time judge
/// refuses the second (the first's slot is armed by then); its piece is kept.
#[test]
fn two_heals_over_time_in_one_tick_land_once() {
    let mut c = heals_over_time();
    let mut tick = c.judge(&on_self(CASTING, CATFISH));
    let second = c.judge(&on_self(CASTING, HP_RECOVERY_POTION));
    assert!(
        landed(&tick) && landed(&second),
        "vacuum guard: both land in compute"
    );
    tick.extend(second);
    c.w.apply(tick);
    assert_eq!(c.unit().combat.over_time.len(), 1, "one heal over time");
    assert_eq!(c.count(CATFISH_ITEM), 4);
    assert_eq!(c.count(HP_RECOVERY_ITEM), 5, "the second kept its piece");
}

/// m-9 (the fan-site note agrees, riserehberi:19461): an
/// instant potion (111, no `TimeDamage`) while a `Catfish` heals is accepted and lands.
#[test]
fn an_instant_potion_during_a_heal_over_time_is_accepted() {
    let mut c = heals_over_time();
    c.send(on_self(CASTING, CATFISH));
    assert_eq!(c.count(CATFISH_ITEM), 4, "vacuum guard: the Catfish landed");
    c.wait(Duration::from_secs(3));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, GREAT_HEALTH_POTION))),
        Some(None)
    );
    c.send(on_self(CASTING, GREAT_HEALTH_POTION));
    assert_eq!(c.count(HEALTH_POTION_ITEM), 9, "it landed");
}

/// m-9, K170: a class skill's heal over time (no consumable, `Skill` 1125) neither blocks a
/// `Catfish` nor is blocked by one.
#[test]
fn a_class_skills_heal_over_time_neither_blocks_nor_is_blocked() {
    let mut c = heals_over_time();
    c.send(on_self(CASTING, CATFISH));
    c.wait(Duration::from_millis(500));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, CLASS_HEAL_OVER_TIME))),
        Some(None),
        "the class heal over a Catfish"
    );
    c.send(on_self(CASTING, CLASS_HEAL_OVER_TIME));
    assert_eq!(c.unit().combat.over_time.len(), 2, "both run");
    let mut c = heals_over_time();
    c.send(on_self(CASTING, CLASS_HEAL_OVER_TIME));
    c.wait(Duration::from_millis(500));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, CATFISH))),
        Some(None),
        "a Catfish over the class heal"
    );
    c.send(on_self(CASTING, CATFISH));
    assert_eq!(c.unit().combat.over_time.len(), 2, "both run");
}

/// o-4, K170: `Accessory Passive Bonus` (`Skill` 2115, its `UseItem` a Golden Bar) is no
/// consumable heal over time; the same row with `Skill` 0 would be one.
#[test]
fn accessory_passive_bonus_is_not_a_consumable_heal_over_time() {
    let c = heals_over_time();
    let view = c.w.instance.view();
    let magic = &view.content().magic;
    let accessory = magic.get(MagicId(ACCESSORY_PASSIVE_BONUS)).unwrap();
    assert!(!ro_game::magic::potion::is_consumable_heal_over_time(
        accessory
    ));
    let catfish = magic.get(MagicId(CATFISH)).unwrap();
    assert!(
        ro_game::magic::potion::is_consumable_heal_over_time(catfish),
        "vacuum guard"
    );
    let mut row = accessory.clone();
    row.base.skill_page_id = 0;
    assert!(
        ro_game::magic::potion::is_consumable_heal_over_time(&row),
        "the same row as a consumable"
    );
}

/// n-14: gate 8b and the apply-time judge read the same predicate: a consumable row whose
/// over-time part is shorter than one step (it opens no slot) is a heal over time by its data, so
/// both refuse it while a `Catfish` heals.
#[test]
fn a_short_heal_over_time_is_judged_alike_by_the_gate_and_at_apply() {
    let mut c = heals_over_time();
    c.send(on_self(CASTING, CATFISH));
    c.wait(Duration::from_secs(3));
    let effects = c.judge(&on_self(CASTING, SHORT_HEAL_OVER_TIME));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed)),
        "the gate"
    );
    assert!(!has_violation(&effects));
    // In one tick: the Catfish lands first, the short row is judged at apply.
    let mut c = heals_over_time();
    let mut tick = c.judge(&on_self(CASTING, CATFISH));
    let short = c.judge(&on_self(CASTING, SHORT_HEAL_OVER_TIME));
    assert!(landed(&short), "vacuum guard: it lands in compute");
    tick.extend(short);
    c.w.apply(tick);
    let now = c.w.clock_now();
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(SHORT_HEAL_OVER_TIME), now)
            .is_none(),
        "refused at apply: no stamp"
    );
}
