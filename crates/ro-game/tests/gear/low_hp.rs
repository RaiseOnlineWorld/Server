//! The low-HP stamps and the regeneration inputs through the instance (G-P3-130; Phase 4 Task 12, review
//! I-1, I-3, M-1): every HP change with an attacker keeps the stamps, the character itself included.

use std::time::Duration;

use ro_content::{MagicId, SetBonus};
use ro_game::combat::damage::{Leech, SideEffects};
use ro_game::combat::elemental::Drains;
use ro_game::combat::{DamageKind, DamageOutcome, HitBand};
use ro_game::effect::Effect;
use ro_game::item::Inventory;
use ro_game::regen::LowHpStamps;
use ro_game::unit::{PlayerId, UnitRef};
use ro_util::Clock;

use crate::flow::{player, unix_s, wear};
use crate::item_rows::instance;
use crate::world::World;

/// A level-60 Warlord (class 106) with 10000 maximum HP, wearing the weapon of [`crate::flow`].
pub fn guardian() -> (World, PlayerId) {
    let (mut w, p) = crate::flow::world();
    wear(&mut w, p, &[(6, instance(2, &crate::flow::weapon(), 100))]);
    let me = w.instance.player_mut(p).unwrap();
    me.level = 60;
    me.unit.max_health = 10_000;
    me.unit.health = 10_000;
    (w, p)
}

pub fn hit(w: &mut World, p: PlayerId, amount: i32) {
    let from = UnitRef::Npc(w.npc);
    w.apply(vec![Effect::Damage {
        from,
        to: UnitRef::Player(p),
        amount,
        kind: DamageKind::Basic,
        magic: None,
    }]);
}

fn stamps(w: &World, p: PlayerId) -> LowHpStamps {
    player(w, p).unit.combat.low_hp
}

/// The guardian at 500 of 10000 HP, stamped under 20 % and under 10 %.
fn stamped() -> (World, PlayerId) {
    let (mut w, p) = guardian();
    hit(&mut w, p, 9500);
    let s = stamps(&w, p);
    assert!(
        s.under_20_since > 0 && s.under_10_since > 0,
        "vacuum guard: {s:?}"
    );
    (w, p)
}

/// The leech calls `HpChange(attacker, +v, attacker)` (`0x145778CB0`): the leecher is its own attacker.
#[test]
fn a_leech_above_the_thresholds_clears_the_stamps() {
    let (mut w, p) = stamped();
    let outcome = DamageOutcome {
        damage: 1,
        band: Some(HitBand::Normal),
        refusal: None,
        drains: Drains::default(),
        side: SideEffects {
            leech: Leech {
                attacker_heal: 6000,
                ..Leech::default()
            },
            ..SideEffects::default()
        },
        mage_magic: false,
    };
    let target = UnitRef::Npc(w.npc);
    w.apply(vec![Effect::SkillHit {
        attacker: UnitRef::Player(p),
        target,
        magic: MagicId(1),
        outcome,
        arrow: false,
    }]);
    assert_eq!(player(&w, p).unit.health, 6500);
    assert_eq!(stamps(&w, p), LowHpStamps::default());
}

#[test]
fn a_heal_above_the_thresholds_clears_the_stamps() {
    let (mut w, p) = stamped();
    let me = UnitRef::Player(p);
    let heal = |hp| Effect::Heal {
        from: me,
        to: me,
        hp,
        mp: 0,
        magic: MagicId(1),
    };
    w.apply(vec![heal(1000)]);
    let between = stamps(&w, p);
    assert!(between.under_20_since > 0, "1500 of 10000 is under 20 %");
    assert_eq!(between.under_10_since, 0, "and above 10 %");
    w.apply(vec![heal(6000)]);
    assert_eq!(stamps(&w, p), LowHpStamps::default());
}

#[test]
fn a_sacrifice_under_a_threshold_is_stamped() {
    let (mut w, p) = guardian();
    w.instance.player_mut(p).unwrap().unit.health = 2500;
    w.apply(vec![Effect::Sacrifice {
        caster: UnitRef::Player(p),
        amount: 1000,
        magic: MagicId(1),
    }]);
    let now = i32::try_from(unix_s(&w)).unwrap();
    assert_eq!(player(&w, p).unit.health, 1500);
    assert_eq!(stamps(&w, p).under_20_since, now);
    assert_eq!(stamps(&w, p).under_10_since, 0);
}

/// M-1: a stamp ends with the life it was made in; the waits of the last attempts stay.
#[test]
fn a_stamp_does_not_survive_the_death() {
    let (mut w, p) = stamped();
    w.instance
        .player_mut(p)
        .unwrap()
        .unit
        .combat
        .low_hp
        .last_20_attempt = 5;
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: None,
    }]);
    let at = w.clock.now();
    w.apply(vec![Effect::Revive { player: p, at }]);
    let me = player(&w, p);
    assert_eq!(me.unit.health, me.unit.max_health, "vacuum guard: revived");
    assert_eq!(
        stamps(&w, p),
        LowHpStamps {
            last_20_attempt: 5,
            ..LowHpStamps::default()
        }
    );
}

/// The regeneration procs read the worn set rows: with a certain chance, a standing level-1 player
/// gains `((trunc((1/30 + 1) × 1) + 3) × 150) / 100` = 6 HP, which it never does without the proc, and
/// `(trunc((1/300 + 0.2) × 1 + 3.2) × 200) / 100` = 6 MP instead of 3.
#[test]
fn the_regeneration_procs_come_from_the_worn_sets() {
    let gain = |row: SetBonus| {
        let (mut w, p) = crate::flow::world_with(row);
        wear(&mut w, p, &[(6, instance(2, &crate::flow::weapon(), 100))]);
        let me = w.instance.player_mut(p).unwrap();
        me.unit.max_health = 1000;
        me.unit.health = 500;
        me.unit.max_mana = 1000;
        me.unit.mana = 500;
        // One interval of 5 s (K146) from the entry on.
        w.run(Duration::from_millis(5100));
        let unit = &player(&w, p).unit;
        (unit.health - 500, unit.mana - 500)
    };
    assert_eq!(gain(SetBonus::default()), (0, 3));
    let procs = SetBonus {
        increase_health_regeneration_success_rate: 10_000,
        increase_health_regeneration_rate: 50,
        increase_mana_regeneration_success_rate: 10_000,
        increase_mana_regeneration_rate: 100,
        ..SetBonus::default()
    };
    assert_eq!(gain(procs), (6, 6));
}

/// K191: the regeneration values of a set end when its item comes off (the client's reset leaves them).
#[test]
fn the_regeneration_values_end_with_the_item() {
    let row = SetBonus {
        increase_health_regeneration_value: 500,
        increase_mana_regeneration_value: 700,
        ..SetBonus::default()
    };
    let (mut w, p) = crate::flow::world_with(row);
    let values = |w: &World| {
        let set = &player(w, p).derived.gear.set;
        (set.health_regeneration_value, set.mana_regeneration_value)
    };
    wear(&mut w, p, &[(6, instance(2, &crate::flow::weapon(), 100))]);
    assert_eq!(values(&w), (500, 700));
    w.instance.player_mut(p).unwrap().inventory = Inventory::new();
    wear(&mut w, p, &[]);
    assert_eq!(values(&w), (0, 0));
}
