//! The request flow through the instance: one c2s 0x06 per swing, judged on the server's clock;
//! the damage path's guards; the damage list and the struck hook; a monster's swing.

use std::time::Duration;

use glam::Vec3;
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::npc::NpcLife;
use ro_game::player::AbnormalType;
use ro_game::posture::Posture;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{PlayerResHpType, ReplicationType};
use ro_protocol::tcp::ActorStateFlag01;
use ro_util::Clock;

use super::world::*;

/// The world with one monster of `max_health` HP and player 1 three metres east of it.
fn one(max_health: i32) -> (World, PlayerId) {
    let mut w = World::new(content(max_health), 7);
    let p = w.add_player(1, 300.0);
    (w, p)
}

fn monster_hp(w: &World) -> i32 {
    w.monster().unit.health
}

/// Swings once per unarmed interval until one lands (at most 10 swings): the number of swings.
fn swing_until_hit(w: &mut World, c: i64) -> usize {
    let start = monster_hp(w);
    for swing in 1..=10 {
        w.attack(c);
        w.step();
        if monster_hp(w) < start {
            return swing;
        }
        w.run(UNARMED);
    }
    panic!("no swing landed in 10");
}

// covers: tcp:0x06:basic_attack_request
#[test]
fn attack_request_on_a_valid_target_lands_one_hit() {
    let (mut w, p) = one(MAX_HEALTH);
    // c2s 0x06 alone, no 0x18 before it.
    swing_until_hit(&mut w, 1);
    let at = w.clock.now();
    let player = w.instance.player(p).unwrap();
    assert_eq!(player.player.unit.combat.last_basic_hit_at, Some(at));
    assert_eq!(player.player.unit.combat.target, Some(UnitRef::Npc(w.npc)));
    assert!(monster_hp(&w) < MAX_HEALTH);
}

#[test]
fn one_request_lands_one_swing() {
    let (mut w, _) = one(MAX_HEALTH);
    swing_until_hit(&mut w, 1);
    let after_hit = monster_hp(&w);
    // The server never swings by itself (the monster's own regeneration, Task 29, is stopped here).
    w.instance.npc_mut(w.npc).unwrap().unit.next_regen_at = None;
    w.run(Duration::from_secs(10));
    assert_eq!(monster_hp(&w), after_hit);
}

#[test]
fn repeated_requests_never_raise_the_hit_rate() {
    let (mut w, p) = one(MAX_HEALTH);
    swing_until_hit(&mut w, 1);
    let stamped = w
        .instance
        .player(p)
        .unwrap()
        .player
        .unit
        .combat
        .last_basic_hit_at;
    let hp = monster_hp(&w);
    // Five requests in one tick and one per tick for 1.5 s: inside the 2.0 s interval, nothing.
    for _ in 0..5 {
        w.attack(1);
    }
    w.step();
    for _ in 0..30 {
        w.attack(1);
        w.step();
    }
    assert_eq!(monster_hp(&w), hp);
    assert_eq!(
        w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .combat
            .last_basic_hit_at,
        stamped
    );
}

#[test]
fn requests_of_one_tick_land_one_swing() {
    // Five requests in the tick of a due swing: compute judges each against the same state, apply
    // judges them again, so only the first lands.
    let (mut w, _) = one(MAX_HEALTH);
    for _ in 0..5 {
        w.attack(1);
    }
    w.step();
    assert!(
        w.monster().memory.strikes <= 1,
        "{}",
        w.monster().memory.strikes
    );
    let landed: Vec<i64> = w.monster().ledger.entries().map(|e| e.sum).collect();
    if let Some(sum) = landed.first() {
        let last = w.monster().ledger.entries().next().unwrap().last_hit.amount;
        assert_eq!(i64::from(last), *sum, "one hit only");
    }
}

#[test]
fn request_sooner_than_the_interval_lands_no_hit() {
    let (mut w, p) = one(MAX_HEALTH);
    swing_until_hit(&mut w, 1);
    let hp = monster_hp(&w);
    w.run(Duration::from_millis(1500));
    w.attack(1);
    w.step();
    assert_eq!(monster_hp(&w), hp);
    // The early request used no slot: one after the interval is judged from the first swing.
    let first = w
        .instance
        .player(p)
        .unwrap()
        .player
        .unit
        .combat
        .last_basic_hit_at;
    w.run(Duration::from_millis(500));
    w.attack(1);
    w.step();
    assert_ne!(
        w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .combat
            .last_basic_hit_at,
        first
    );
}

#[test]
fn failed_swing_uses_its_interval_slot() {
    let (mut w, p) = one(MAX_HEALTH);
    // 15 m away: out of the unarmed reach of 10 m.
    w.apply(vec![Effect::MoveTo {
        unit: UnitRef::Player(p),
        position: HOME + Vec3::X * 1500.0,
        yaw_deg: None,
    }]);
    w.attack(1);
    w.step();
    let stamped = w.clock.now();
    assert_eq!(
        w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .combat
            .last_basic_hit_at,
        Some(stamped)
    );
    assert_eq!(monster_hp(&w), MAX_HEALTH);
    assert_eq!(
        w.instance.player(p).unwrap().player.unit.combat.target,
        None
    );
    // Back in reach, inside the interval of the failed swing: nothing lands.
    w.apply(vec![Effect::MoveTo {
        unit: UnitRef::Player(p),
        position: HOME + Vec3::X * 300.0,
        yaw_deg: None,
    }]);
    w.attack(1);
    w.step();
    assert_eq!(monster_hp(&w), MAX_HEALTH);
}

#[test]
fn attack_out_of_reach_lands_nothing_and_is_logged() {
    let mut w = World::new(content(MAX_HEALTH), 7);
    w.add_player(1, 1001.0);
    for _ in 0..5 {
        w.attack(1);
        w.step();
        w.run(UNARMED);
    }
    assert_eq!(monster_hp(&w), MAX_HEALTH);
    assert!(w.monster().ledger.is_empty());
}

#[test]
fn attack_on_a_corpse_does_nothing() {
    let (mut w, _) = one(1);
    swing_until_hit(&mut w, 1);
    assert!(!w.monster().is_alive());
    let ledger = w.monster().ledger.clone();
    w.run(UNARMED);
    w.attack(1);
    w.step();
    assert!(matches!(w.monster().life, NpcLife::Corpse { .. }));
    assert_eq!(w.monster().ledger, ledger);
    assert_eq!(monster_hp(&w), 0);
}

#[test]
fn skill_or_tick_damage_on_a_corpse_or_a_protected_unit_does_nothing() {
    let (mut w, p) = one(MAX_HEALTH);
    let q = w.add_player(2, 200.0);
    let npc = UnitRef::Npc(w.npc);
    // A protected (blinking) player takes no skill damage and no tick.
    w.instance.player_mut(q).unwrap().abnormal_type = AbnormalType::Blinking;
    let before = w.unit(UnitRef::Player(q)).health;
    w.apply(vec![
        Effect::Damage {
            from: npc,
            to: UnitRef::Player(q),
            amount: 50,
            kind: DamageKind::Skill,
            magic: None,
        },
        Effect::Damage {
            from: npc,
            to: UnitRef::Player(q),
            amount: 50,
            kind: DamageKind::OverTime,
            magic: None,
        },
    ]);
    assert_eq!(w.unit(UnitRef::Player(q)).health, before);
    // A corpse takes nothing either.
    w.apply(vec![Effect::Kill {
        unit: npc,
        killer: None,
    }]);
    let ledger = w.monster().ledger.clone();
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: npc,
        amount: 50,
        kind: DamageKind::OverTime,
        magic: None,
    }]);
    assert_eq!(w.monster().ledger, ledger);
    // The body returns at `IsDead` before the combat-state touch (`fsd` §7.2): the attacker is not
    // stamped either (review m-3: this kills the mutant without the corpse guard).
    let attacker = &w.instance.player(p).unwrap().player;
    assert!(attacker.unit.combat.last_damage_dealt_at.is_none());
}

/// Review m-6: a swing whose target an earlier effect of the same pass killed yields nothing: no
/// leech, no damage (the body refuses at `isDead` before any side effect).
#[test]
fn a_swing_on_a_target_killed_earlier_in_the_pass_yields_nothing() {
    let (mut w, p) = one(MAX_HEALTH);
    let npc = UnitRef::Npc(w.npc);
    w.instance.player_mut(p).unwrap().unit.health = 100;
    let mut outcome = ro_game::combat::DamageOutcome {
        damage: 50,
        band: Some(ro_game::combat::HitBand::Success),
        refusal: None,
        drains: ro_game::combat::elemental::Drains::default(),
        side: ro_game::combat::damage::SideEffects::default(),
        mage_magic: false,
    };
    outcome.side.leech.attacker_heal = 40;
    let streams = w.unit(UnitRef::Player(p)).streams;
    w.apply(vec![
        Effect::Kill {
            unit: npc,
            killer: None,
        },
        Effect::BasicSwing {
            attacker: p,
            target: Some(npc),
            at: w.clock.now(),
            interval: UNARMED,
            hit: Some(ro_game::combat::SwingHit {
                outcome,
                streams,
                before: streams,
            }),
        },
    ]);
    assert_eq!(w.unit(UnitRef::Player(p)).health, 100);
    assert!(w.monster().ledger.is_empty());
}

/// Review m-2 (`fsd` §7.4 step 6): a hit taken stands a sitting player up on the live path. The
/// body reads `m_bResHpType` (the player's posture, `PlayerResHpType` 1); the posture of the unit
/// follows it.
#[test]
fn a_hit_taken_ends_sitting() {
    let (mut w, p) = one(MAX_HEALTH);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.activity.posture = PlayerResHpType::PlayerUserSitdown;
        player.unit.posture = Posture::Sitting;
    }
    w.apply(vec![Effect::Damage {
        from: UnitRef::Npc(w.npc),
        to: UnitRef::Player(p),
        amount: 30,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.activity.posture, PlayerResHpType::PlayerUserStanding);
    assert_eq!(player.unit.posture, Posture::Standing);
}

/// Review m-7: a request naming the attacker's own actor is refused as itself and lands nothing.
#[test]
fn a_request_naming_the_attacker_itself_lands_nothing() {
    let (mut w, p) = one(MAX_HEALTH);
    let own = w.instance.player(p).unwrap().player.actor_id.get();
    let hp = w.unit(UnitRef::Player(p)).health;
    for _ in 0..3 {
        w.send(1, attack_request(ReplicationType::PlayerRep, own));
        w.step();
        w.run(UNARMED);
    }
    let player = &w.instance.player(p).unwrap().player;
    assert_eq!(player.unit.health, hp);
    assert_eq!(player.unit.combat.target, None);
    assert_eq!(player.unit.combat.last_damage_dealt_at, None);
}

#[test]
fn two_lethal_hits_in_one_tick_kill_once() {
    let (mut w, p) = one(10);
    let q = w.add_player(2, 200.0);
    let npc = UnitRef::Npc(w.npc);
    w.apply(vec![
        Effect::Damage {
            from: UnitRef::Player(p),
            to: npc,
            amount: 100,
            kind: DamageKind::Basic,
            magic: None,
        },
        Effect::Damage {
            from: UnitRef::Player(q),
            to: npc,
            amount: 100,
            kind: DamageKind::Basic,
            magic: None,
        },
    ]);
    assert!(matches!(w.monster().life, NpcLife::Corpse { .. }));
    // The first hit killed (clamped to the 10 HP); the second found a corpse.
    let entries: Vec<_> = w
        .monster()
        .ledger
        .entries()
        .map(|e| (e.by, e.sum))
        .collect();
    assert_eq!(entries, [(UnitRef::Player(p), 10)]);
}

#[test]
fn damage_fills_the_list_and_calls_the_struck_hook() {
    let (mut w, p) = one(MAX_HEALTH);
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: 50,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    let m = w.monster();
    assert_eq!(m.unit.health, MAX_HEALTH - 50);
    assert_eq!(m.ledger.entry(UnitRef::Player(p)).unwrap().sum, 50);
    let strike = m.memory.strike.unwrap();
    assert_eq!((strike.by, strike.amount), (UnitRef::Player(p), 50));
    // The player's damage stamps.
    let player = &w.instance.player(p).unwrap().player;
    assert!(player.unit.combat.last_damage_dealt_at.is_some());
}

#[test]
fn monster_attack_resolves_through_the_same_path() {
    let (mut w, p) = one(MAX_HEALTH);
    // A player of level 1 has 41 HP: one hit of the monster would end the test.
    let unit = &mut w.instance.player_mut(p).unwrap().unit;
    (unit.max_health, unit.health) = (100_000, 100_000);
    let before = w.unit(UnitRef::Player(p)).health;
    // Every swing hits (Phase 4 Task 38c, `combat::monster_hit`).
    for swing in 0..5 {
        let hp = w.unit(UnitRef::Player(p)).health;
        w.apply(vec![Effect::NpcAttack {
            npc: w.npc,
            target: UnitRef::Player(p),
        }]);
        assert!(w.unit(UnitRef::Player(p)).health < hp, "swing {swing}");
    }
    let player = &w.instance.player(p).unwrap().player;
    assert!(player.unit.health < before);
    assert!(player.unit.combat.last_damage_taken_at.is_some());
    assert_eq!(w.monster().unit.combat.target, Some(UnitRef::Player(p)));
    // A blinking player is not hit.
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Blinking;
    let hp = w.unit(UnitRef::Player(p)).health;
    for _ in 0..5 {
        w.apply(vec![Effect::NpcAttack {
            npc: w.npc,
            target: UnitRef::Player(p),
        }]);
    }
    assert_eq!(w.unit(UnitRef::Player(p)).health, hp);
}

#[test]
fn blinking_player_cannot_attack() {
    let (mut w, p) = one(MAX_HEALTH);
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Blinking;
    for _ in 0..3 {
        w.attack(1);
        w.step();
        w.run(UNARMED);
    }
    assert_eq!(monster_hp(&w), MAX_HEALTH);
    assert_eq!(
        w.instance
            .player(p)
            .unwrap()
            .player
            .unit
            .combat
            .last_basic_hit_at,
        None
    );
}

#[test]
fn no_combat_logic_reads_the_0x18_flag() {
    // The same request with and without a c2s 0x18/0x01 before it: the same outcome.
    let outcome = |with_flag: bool| {
        let (mut w, p) = one(MAX_HEALTH);
        if with_flag {
            w.send(1, TcpMessage::ActorStateFlag01(ActorStateFlag01 {}));
        }
        w.attack(1);
        w.step();
        let player = &w.instance.player(p).unwrap().player;
        let swing = player.unit.combat.last_basic_hit_at.map(|at| at - w.start);
        (monster_hp(&w), player.unit.streams, swing)
    };
    assert_eq!(outcome(true), outcome(false));
}

#[test]
fn every_unit_gets_its_streams_at_the_spawn_and_the_entry() {
    let (mut w, p) = one(MAX_HEALTH);
    let q = w.add_player(2, 200.0);
    let a = w.unit(UnitRef::Player(p)).streams;
    let b = w.unit(UnitRef::Player(q)).streams;
    let m = w.monster().unit.streams;
    assert_ne!(a, b);
    assert_ne!(a, Default::default());
    assert_ne!(m, Default::default());
    // A respawn keeps the body's streams (the same actor).
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Npc(w.npc),
        killer: None,
    }]);
    w.run(Duration::from_secs(26));
    assert!(w.monster().is_alive());
    assert_eq!(w.monster().unit.streams.b, m.b);
}

#[test]
fn a_request_naming_another_registry_or_an_unknown_actor_lands_nothing() {
    let (mut w, _) = one(MAX_HEALTH);
    let target = w.monster_actor();
    w.send(1, attack_request(ReplicationType::PlayerRep, target));
    w.step();
    w.run(UNARMED);
    w.send(1, attack_request(ReplicationType::AiRep, 123_456));
    w.step();
    assert_eq!(monster_hp(&w), MAX_HEALTH);
}
