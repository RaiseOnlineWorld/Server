//! The gates of a basic attack: the swing interval (`fad` §6), the judge of every request, the
//! reach (`fsd` §9), the target rules (Q1, K111) and their order.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::Nation;
use ro_game::combat::target::{Combatant, TargetRefusal, ZoneRules, validate};
use ro_game::combat::validate::{
    AttackKind, AttackRefusal, basic_reach_m, check_attack, distance_m, interval_duration,
    swing_due, swing_interval,
};
use ro_game::unit::{CombatState, Faction, Life, PlayerId, Unit, UnitRef};

use super::*;

/// A distinct unit of the instance (slotmap key `n`, version 1).
fn who(n: u64) -> UnitRef {
    UnitRef::Player(PlayerId::from(slotmap::KeyData::from_ffi((n << 32) | 1)))
}

fn unit_at(position: Vec3, faction: Faction) -> Unit {
    Unit {
        position,
        yaw_deg: 0.0,
        health: 100,
        max_health: 100,
        mana: 0,
        max_mana: 0,
        speed: Default::default(),
        motion: Default::default(),
        faction,
        life: Life::Alive,
        combat: CombatState::default(),
        buffs: Default::default(),
        posture: Default::default(),
        streams: Default::default(),
        next_regen_at: None,
    }
}

fn armed(delay: i32, mult: f32) -> CombatFields {
    let mut f = player(57, 511, 136);
    f.equipment.right = worn(1, 42, delay, 0, [0; 9]);
    f.attack_speed_mult = mult;
    f
}

#[test]
fn swing_interval_matches_the_table() {
    // fad §6: (Delay, m_fRAttackSpeedMult) → seconds, bit for bit.
    for (delay, mult, bits) in [
        (149, 1.0, 0x3FBE_B852_u32),
        (109, 1.0, 0x3F8B_851F),
        (200, 1.0, 0x4000_0000),
        (90, 1.0, 0x3F80_0000),
        (149, 1.25, 0x3F98_9375),
        (114, 2.0, 0x3F11_EB85),
    ] {
        assert_eq!(
            swing_interval(&armed(delay, mult)).to_bits(),
            bits,
            "{delay} {mult}"
        );
    }
    // Unarmed, and a shield in slot 6: 2.0 s.
    assert_eq!(swing_interval(&player(57, 511, 136)), 2.0);
    let mut shield = player(57, 511, 136);
    shield.equipment.right = worn(1, 61, 120, 0, [0; 9]);
    assert_eq!(swing_interval(&shield), 2.0);
    // The left hand counts only when slot 6 has no row; a speed multiplier of 0 or less is ignored;
    // the floor is 0.2 s.
    let mut left = player(57, 511, 136);
    left.equipment.left = worn(1, 11, 109, 0, [0; 9]);
    assert_eq!(swing_interval(&left), 1.09);
    assert_eq!(swing_interval(&armed(149, 0.0)), 1.49);
    assert_eq!(swing_interval(&armed(100, 50.0)), 0.2);
}

#[test]
fn reach_is_the_client_gate_in_metres() {
    // 3D centre to centre, centimetres to metres.
    let a = Vec3::new(0.0, 0.0, 0.0);
    assert_eq!(distance_m(a, Vec3::new(300.0, 400.0, 0.0)), 5.0);
    assert_eq!(distance_m(a, Vec3::new(0.0, 0.0, 1200.0)), 12.0);
    // Unarmed 10 m; a weapon `Range + 10`.
    assert_eq!(basic_reach_m(&player(57, 511, 136)), 10.0);
    let mut spear = player(57, 511, 136);
    spear.equipment.right = worn(1, 51, 149, 5, [0; 9]);
    assert_eq!(basic_reach_m(&spear), 15.0);
    // A broken weapon (no durability) does not count.
    spear.equipment.right.duration = 0;
    assert_eq!(basic_reach_m(&spear), 10.0);
}

#[test]
fn intervals_are_judged_on_the_server_clock() {
    let t0 = Instant::now();
    let interval = interval_duration(1.49);
    let tolerance = Duration::from_millis(100);
    assert!(swing_due(None, interval, tolerance, t0));
    // 1.49f is 1.490000010 s: the interval is the body's float, not a rounded 1490 ms.
    assert_eq!(interval, Duration::from_nanos(1_490_000_010));
    assert!(!swing_due(
        Some(t0),
        interval,
        tolerance,
        t0 + Duration::from_millis(1390)
    ));
    assert!(swing_due(
        Some(t0),
        interval,
        tolerance,
        t0 + Duration::from_millis(1391)
    ));
    assert!(!swing_due(
        Some(t0),
        interval,
        Duration::ZERO,
        t0 + Duration::from_millis(1490)
    ));
    assert!(swing_due(
        Some(t0),
        interval,
        Duration::ZERO,
        t0 + Duration::from_millis(1491)
    ));
}

/// The attacker at the origin and a monster `distance_cm` east of it.
struct Pair {
    attacker: Unit,
    attacker_fields: CombatFields,
    target: Unit,
    target_fields: CombatFields,
}

impl Pair {
    fn new(distance_cm: f32) -> Self {
        Self {
            attacker: unit_at(Vec3::ZERO, Faction(Nation::Karus)),
            attacker_fields: player(57, 511, 136),
            target: unit_at(Vec3::new(distance_cm, 0.0, 0.0), Faction::MONSTER),
            target_fields: monster(20),
        }
    }

    fn check(&self, now: Instant, can_attack: bool, sitting: bool) -> Result<(), AttackRefusal> {
        let attacker = Combatant {
            who: who(1),
            unit: &self.attacker,
            fields: &self.attacker_fields,
            can_attack,
            can_be_attacked: true,
            sitting,
        };
        let target = Combatant {
            who: who(2),
            unit: &self.target,
            fields: &self.target_fields,
            can_attack: true,
            can_be_attacked: true,
            sitting: false,
        };
        check_attack(
            &attacker,
            &target,
            &ZoneRules::default(),
            AttackKind::Basic,
            now,
            &settings(),
        )
    }
}

#[test]
fn sitting_attacker_cannot_swing() {
    let pair = Pair::new(300.0);
    let now = Instant::now();
    assert_eq!(pair.check(now, true, true), Err(AttackRefusal::Sitting));
    assert!(!AttackRefusal::Sitting.uses_slot());
    assert_eq!(pair.check(now, true, false), Ok(()));
}

#[test]
fn request_sooner_than_the_interval_lands_no_hit() {
    let mut pair = Pair::new(300.0);
    let t0 = Instant::now();
    pair.attacker.combat.last_basic_hit_at = Some(t0);
    // Unarmed: 2.0 s; tolerance 100 ms (SwingIntervalToleranceMs, guessed).
    let early = pair.check(t0 + Duration::from_millis(1500), true, false);
    assert!(
        matches!(
            early,
            Err(AttackRefusal::TooSoon {
                far_faster: false,
                ..
            })
        ),
        "{early:?}"
    );
    assert!(
        !early.unwrap_err().uses_slot(),
        "a refused interval uses no slot"
    );
    let far = pair.check(t0 + Duration::from_millis(500), true, false);
    assert!(matches!(
        far,
        Err(AttackRefusal::TooSoon {
            far_faster: true,
            ..
        })
    ));
    assert_eq!(
        pair.check(t0 + Duration::from_millis(1900), true, false),
        Ok(())
    );
}

#[test]
fn failed_swing_uses_its_interval_slot() {
    // The target and the reach are judged after the interval: their refusals use the slot.
    let pair = Pair::new(1500.0);
    let refusal = pair.check(Instant::now(), true, false).unwrap_err();
    assert_eq!(refusal, AttackRefusal::OutOfReach);
    assert!(refusal.uses_slot());
    assert!(AttackRefusal::Target(TargetRefusal::Dead).uses_slot());
}

#[test]
fn attack_out_of_reach_lands_nothing() {
    // 10 m unarmed: 999 cm is in reach, 1001 cm is not.
    assert_eq!(Pair::new(999.0).check(Instant::now(), true, false), Ok(()));
    assert_eq!(
        Pair::new(1001.0).check(Instant::now(), true, false),
        Err(AttackRefusal::OutOfReach)
    );
}

#[test]
fn blinking_player_cannot_attack_or_be_attacked() {
    let pair = Pair::new(300.0);
    assert_eq!(
        pair.check(Instant::now(), false, false),
        Err(AttackRefusal::CannotAct)
    );
    let a = unit_at(Vec3::ZERO, Faction(Nation::Karus));
    let t = unit_at(Vec3::X * 100.0, Faction(Nation::Elmorad));
    let (af, tf) = (player(57, 511, 136), player(57, 511, 136));
    let attacker = Combatant {
        who: who(1),
        unit: &a,
        fields: &af,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let blinking = Combatant {
        who: who(2),
        unit: &t,
        fields: &tf,
        can_attack: false,
        can_be_attacked: false,
        sitting: false,
    };
    let rules = ZoneRules {
        attack_same_nation: true,
        attack_other_nation: true,
    };
    assert_eq!(
        validate(&attacker, &blinking, &rules),
        Err(TargetRefusal::Protected)
    );
}

/// Phase 11 BATCH21-M: a guard tower (an NPC of a nation's faction) protects its nation: a player of that nation and
/// the tower are no enemies in either direction, whatever the zone allows, and a player of the other nation is the
/// tower's enemy and the tower its, even where the zone keeps the two nations apart.
#[test]
fn a_guard_tower_and_its_own_nation_are_no_enemies() {
    let tower = unit_at(Vec3::ZERO, Faction(Nation::Karus));
    let karus = unit_at(Vec3::X * 100.0, Faction(Nation::Karus));
    let elmorad = unit_at(Vec3::X * 100.0, Faction(Nation::Elmorad));
    let (tower_fields, player_fields) = (monster(20), player(57, 511, 136));
    let as_tower = Combatant {
        who: who(9),
        unit: &tower,
        fields: &tower_fields,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let as_player = |n, unit| Combatant {
        who: who(n),
        unit,
        fields: &player_fields,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let war = ZoneRules {
        attack_same_nation: true,
        attack_other_nation: true,
    };
    for rules in [ZoneRules::default(), war] {
        assert_eq!(
            validate(&as_tower, &as_player(1, &karus), &rules),
            Err(TargetRefusal::Friendly),
            "{rules:?}"
        );
        assert_eq!(
            validate(&as_player(1, &karus), &as_tower, &rules),
            Err(TargetRefusal::Friendly),
            "{rules:?}"
        );
        assert_eq!(
            validate(&as_tower, &as_player(2, &elmorad), &rules),
            Ok(()),
            "{rules:?}"
        );
        assert_eq!(
            validate(&as_player(2, &elmorad), &as_tower, &rules),
            Ok(()),
            "{rules:?}"
        );
    }
}

#[test]
fn same_faction_target_is_refused_outside_pvp_rules() {
    let a = unit_at(Vec3::ZERO, Faction(Nation::Karus));
    let same = unit_at(Vec3::X * 100.0, Faction(Nation::Karus));
    let other = unit_at(Vec3::X * 100.0, Faction(Nation::Elmorad));
    let (af, tf) = (player(57, 511, 136), player(57, 511, 136));
    let c = |unit| Combatant {
        who: who(2),
        unit,
        fields: &tf,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let attacker = Combatant {
        who: who(1),
        unit: &a,
        fields: &af,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    let peaceful = ZoneRules::default();
    assert_eq!(
        validate(&attacker, &c(&same), &peaceful),
        Err(TargetRefusal::Friendly)
    );
    assert_eq!(
        validate(&attacker, &c(&other), &peaceful),
        Err(TargetRefusal::Friendly)
    );
    let war = ZoneRules {
        attack_same_nation: false,
        attack_other_nation: true,
    };
    assert_eq!(
        validate(&attacker, &c(&same), &war),
        Err(TargetRefusal::Friendly)
    );
    assert_eq!(validate(&attacker, &c(&other), &war), Ok(()));
    // A monster is always an enemy; the attacker never targets itself; a corpse is refused.
    let m = unit_at(Vec3::X * 100.0, Faction::MONSTER);
    let mf = monster(20);
    let monster_target = Combatant {
        who: who(3),
        unit: &m,
        fields: &mf,
        can_attack: true,
        can_be_attacked: true,
        sitting: false,
    };
    assert_eq!(validate(&attacker, &monster_target, &peaceful), Ok(()));
    assert_eq!(
        validate(&attacker, &attacker, &war),
        Err(TargetRefusal::Itself)
    );
    let mut dead = m.clone();
    dead.life = Life::Dead {
        since: Instant::now(),
    };
    let corpse = Combatant {
        who: who(3),
        unit: &dead,
        ..monster_target
    };
    assert_eq!(
        validate(&attacker, &corpse, &peaceful),
        Err(TargetRefusal::Dead)
    );
}

#[test]
fn pvp_damage_applies_the_class_terms_and_the_halving() {
    use ro_game::combat::damage::{Terms, terms};
    // Q1: the class terms of the body against a priest target (category 4): the attacker's
    // m_bAttackPassivePriestAmount 20 and the rune bonus by class 10 raise ap; the halving follows
    // GetACDamage (damage_is_halved_against_a_player_after_mitigation).
    let mut a = player(57, 511, 136);
    a.attack_passive[3] = 20;
    a.attack_bonus_by_type.0[4] = 10;
    let t = player(57, 511, 136);
    // ap = idiv(110 × idiv(100 × 51100, 100), 100) = 56210; × 1.2 → 67452.
    assert_eq!(
        terms(&a, &t).unwrap(),
        Terms::Computed {
            ac: 136,
            ap: 67_452
        }
    );
    // A warrior target (category 1) takes neither the priest passive nor the priest rune.
    let mut warrior = player(57, 511, 136);
    warrior.class_id = 106;
    assert_eq!(
        terms(&a, &warrior).unwrap(),
        Terms::Computed {
            ac: 136,
            ap: 51_100
        }
    );
}
