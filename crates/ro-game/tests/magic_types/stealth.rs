//! Type 9: stealth and detection (`magst` §3.9): the state number decides what breaks it, and
//! monsters and hostile targeting skip a stealthed unit until it is detected.

use std::time::Duration;

use ro_content::MagicId;
use ro_game::combat::hp_change::DamageKind;
use ro_game::combat::target::TargetRefusal;
use ro_game::combat::validate::AttackRefusal;
use ro_game::effect::Effect;
use ro_game::magic::type9::{Detection, Stealth, StealthState};
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::enums::ReplicationType;

use crate::harness::{Types, aggressive};
use crate::rows;

/// Puts the caster of `t` in `state` for `secs` (the apply of a landed type-9 row).
fn hide_for(t: &mut Types, state: StealthState, secs: u64) {
    let stealth = Stealth {
        magic: MagicId(rows::VANISH),
        state,
        until: t.now() + Duration::from_secs(secs),
    };
    t.w.apply(vec![Effect::Stealth {
        unit: UnitRef::Player(t.p),
        stealth,
    }]);
    assert_eq!(t.me().combat.stealth, Some(stealth));
}

/// [`hide_for`] 60 s.
fn hide(t: &mut Types, state: StealthState) {
    hide_for(t, state, 60);
}

/// The caster's accepted client move to `east_cm` more east (the apply of the speed check's
/// accepted move).
fn walk(t: &mut Types, east_cm: f32) {
    let unit = UnitRef::Player(t.p);
    let position = t.me().position + glam::Vec3::X * east_cm;
    let epoch = t.w.instance.player(t.p).unwrap().placement_epoch();
    t.w.apply(vec![Effect::ClientMove {
        unit,
        position,
        yaw_deg: None,
        epoch,
    }]);
}

// covers-skill: stealth-2
#[test]
fn move_breaks_only_the_until_moving_stealth() {
    let mut t = Types::new(vec![rows::stealth_potion()], None);
    // A landed `Stealth Potion` (state 2) hides its user for 30 s.
    t.give(0, rows::STEALTH_POTION_USE, 1);
    t.cast_self(rows::STEALTH_POTION);
    let landed = t.me().combat.stealth.expect("the potion hides its user");
    assert_eq!(landed.state, StealthState::UntilAttacking);
    assert_eq!(landed.until, t.now() + Duration::from_secs(30));

    // State 2 survives a move.
    walk(&mut t, 100.0);
    assert!(t.me().combat.stealth.is_some(), "a move keeps state 2");
    // State 1 ends with a move; a turn on the spot is no move.
    hide(&mut t, StealthState::UntilMoving);
    walk(&mut t, 0.0);
    assert!(t.me().combat.stealth.is_some(), "no move, no break");
    walk(&mut t, 100.0);
    assert_eq!(t.me().combat.stealth, None, "a move ends state 1");
    // It also ends at its deadline.
    hide(&mut t, StealthState::UntilAttacking);
    t.w.run(Duration::from_secs(61));
    assert_eq!(t.me().combat.stealth, None, "expired");
}

#[test]
fn attack_or_damaging_cast_breaks_both_stealth_states() {
    let mut t = Types::new(vec![rows::sleeping_potion(), rows::dispel_item()], None);
    t.give(0, rows::SLEEPING_POTION_USE, 5);
    t.give(1, rows::DISPEL_ITEM_USE, 5);
    for state in [StealthState::UntilMoving, StealthState::UntilAttacking] {
        // A cure (type 5) keeps it.
        hide(&mut t, state);
        t.cast_self(rows::DISPEL_ITEM);
        assert!(
            t.me().combat.stealth.is_some(),
            "{state:?}: a cure keeps it"
        );
        // A cast of type 7 ends it.
        t.cast_monster(rows::SLEEPING_POTION);
        assert_eq!(
            t.me().combat.stealth,
            None,
            "{state:?}: a type-7 cast ends it"
        );
        // A basic attack ends it.
        hide(&mut t, state);
        t.w.run(Duration::from_secs(3));
        t.w.attack(crate::harness::CASTER);
        t.w.step();
        assert_eq!(t.me().combat.stealth, None, "{state:?}: an attack ends it");
        // Damage taken ends it.
        hide(&mut t, state);
        let monster = t.monster();
        t.w.apply(vec![Effect::Damage {
            from: monster,
            to: UnitRef::Player(t.p),
            amount: 5,
            kind: DamageKind::Basic,
            magic: None,
        }]);
        assert_eq!(t.me().combat.stealth, None, "{state:?}: damage ends it");
        t.w.run(Duration::from_secs(1));
    }
}

/// The c2s 0x06 of player `by` at the caster, judged now.
fn swing_at_caster(t: &Types, by: PlayerId) -> Option<AttackRefusal> {
    let target = t.player(t.p).actor_id.get();
    let request = ro_protocol::tcp::BasicAttackRequest {
        request_flag: 1,
        target_registry: ReplicationType::PlayerRep,
        target_actor_id: target,
    };
    let placed = t.w.instance.player(by).unwrap();
    ro_game::combat::on_request(&t.w.instance.view(), by, placed, &request, t.now()).refusal
}

#[test]
fn stealthed_unit_is_not_targeted_until_detected() {
    let mut t = Types::new(Vec::new(), Some(aggressive()));
    // Hidden for 5 s before the monster's first look: it does not acquire the caster 3 m away.
    hide_for(&mut t, StealthState::UntilAttacking, 5);
    t.w.run(Duration::from_secs(3));
    assert_eq!(
        t.w.monster().ai.target(),
        None,
        "the monster skips a stealthed unit"
    );
    // Seen again once the stealth ends: the monster takes the caster.
    t.w.run(Duration::from_secs(3));
    assert_eq!(t.me().combat.stealth, None);
    assert_eq!(t.w.monster().ai.target(), Some(UnitRef::Player(t.p)));

    // An enemy player cannot target a stealthed caster; a detection lets it.
    let enemy = t.enemy(9, 400.0);
    hide(&mut t, StealthState::UntilAttacking);
    assert_eq!(
        swing_at_caster(&t, enemy),
        Some(AttackRefusal::Target(TargetRefusal::Hidden))
    );
    let detection = Detection {
        magic: MagicId(rows::SHARP_EYE),
        radius_cm: 2500,
        until: t.now() + Duration::from_secs(50),
    };
    t.w.apply(vec![Effect::Detect {
        unit: UnitRef::Player(enemy),
        detection,
    }]);
    assert_eq!(swing_at_caster(&t, enemy), None, "detected");
}

/// `Sharp Eye` shows the hidden within 25 m (`Radius` 25, patch note 3.1.2), not the whole map.
// covers-skill: detection
#[test]
fn a_detection_ends_at_its_radius() {
    let mut t = Types::new(Vec::new(), None);
    let row = ro_content::MagicType9 {
        magic_id: MagicId(rows::SHARP_EYE),
        state_change: ro_game::magic::type9::STATE_DETECTION,
        radius: ro_content::RawDetectionRadius(25),
        vision: 100,
        duration_seconds: 50,
    };
    let enemy = t.enemy(9, 400.0);
    let landed =
        ro_game::magic::type9::effects(UnitRef::Player(enemy), row.magic_id, &row, t.now());
    t.w.apply(landed);
    hide(&mut t, StealthState::UntilAttacking);
    let hidden = t.me().position;
    for (east_cm, seen) in [(0.0, true), (2499.0, true), (2501.0, false)] {
        t.player_mut(enemy).unit.position = hidden + glam::Vec3::X * east_cm;
        let viewer = &t.player(enemy).unit;
        assert_eq!(t.me().hidden_from(viewer), !seen, "{east_cm}");
    }
}

#[test]
fn area_skill_hits_a_stealthed_unit_and_breaks_it_while_a_single_target_cannot_pick_it() {
    // Review I-3 (controller ruling, guessed (HDKO): `ResolveVictims` has no stealth filter, and the
    // client drops its stealth on damage): an enemy area takes a stealthed unit, whose stealth the
    // damage ends; a single-target pick refuses it.
    let mut t = Types::new(vec![rows::lightning_meteor(), rows::swap_item()], None);
    t.as_class_of(1107);
    t.give(0, rows::SWAP_ITEM_USE, 1);
    let enemy = t.enemy(9, 600.0);
    let unit = UnitRef::Player(enemy);
    let stealth = Stealth {
        magic: MagicId(rows::VANISH),
        state: StealthState::UntilAttacking,
        until: t.now() + Duration::from_secs(60),
    };
    t.w.apply(vec![Effect::Stealth { unit, stealth }]);
    let actor = t.player(enemy).actor_id.get();
    let pick = crate::harness::targeted(
        crate::harness::CASTING,
        rows::SWAP_ITEM,
        actor,
        ReplicationType::PlayerRep,
    );
    let (logs, guard) = crate::harness::capture_logs();
    let refused = t.judge(&pick);
    drop(guard);
    assert!(
        matches!(crate::harness::result_of(&refused), Some(Some(_))),
        "a single target cannot pick a stealthed enemy"
    );
    assert!(
        logs.text().contains("target_hidden"),
        "refused as hidden (review r-1)"
    );
    let full = t.player(enemy).unit.health;
    let at = t.player(enemy).unit.position;
    t.cast_bar(
        crate::harness::at_point(crate::harness::CASTING, rows::LIGHTNING_METEOR, at),
        Duration::from_millis(1300),
    );
    assert!(
        t.player(enemy).unit.health < full,
        "the area hits the stealthed enemy"
    );
    assert_eq!(
        t.player(enemy).unit.combat.stealth,
        None,
        "and its damage ends the stealth"
    );
    // The positive control (review r-1): the same pick passes once the enemy is seen.
    assert_eq!(
        crate::harness::result_of(&t.judge(&pick)),
        Some(None),
        "a visible enemy is picked"
    );
}
