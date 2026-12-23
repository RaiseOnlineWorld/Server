//! The ticks through Task 24's hand-ticked world (`../combat/world.rs`, 20 Hz, injected clock): the
//! official sitting of 2026-12-12 (`official-session-mining.md` §7; protocol §8.6, exact), the
//! clamps, death, the buffed maximum, the server clock, and a monster's observed regeneration.

use std::time::Duration;

use ro_content::{MagicId, PlayerClass};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::combat::DamageKind;
use ro_game::effect::Effect;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::SitDownRequest;

use crate::world::{MAX_HEALTH, World, content};

/// The character id of the test player.
const ME: i64 = 1;
/// `RegenIntervalMs` as seeded (K146).
const INTERVAL: Duration = Duration::from_millis(5000);
/// `MonsterRegenIntervalMs` as seeded.
const MONSTER_INTERVAL: Duration = Duration::from_millis(9000);
/// One tick of the world.
const TICK: Duration = Duration::from_millis(50);

fn world() -> (World, PlayerId) {
    let mut w = World::new(content(MAX_HEALTH), 7);
    let p = w.add_player(ME, 300.0);
    (w, p)
}

/// The observation Priest of the official session: level 82, HP 2089 of 4154, MP 1063 of 3336 at
/// the sit (`official-session-mining.md` §7).
fn priest82(w: &mut World, p: PlayerId) {
    let player = w.instance.player_mut(p).unwrap();
    player.level = 82;
    player.class = PlayerClass::Paladin;
    player.unit.max_health = 4154;
    player.unit.health = 2089;
    player.unit.max_mana = 3336;
    player.unit.mana = 1063;
}

fn vitals(w: &World, p: PlayerId) -> (i32, i32) {
    let unit = w.unit(UnitRef::Player(p));
    (unit.health, unit.mana)
}

fn sit(w: &mut World) {
    w.send(ME, TcpMessage::SitDownRequest(SitDownRequest {}));
    w.step();
}

/// OP §8.6 (P-REG): every counted sitting tick equals the port exactly (5 HP + 5 MP ticks of the
/// official sitting at level 82: +309 and +153), and after the stand-up the MP ticks are the
/// standing term again (+42) and HP does not regenerate.
#[test]
fn sitting_regenerates_as_in_session_a() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    sit(&mut w);
    // The captured values after each of the five sitting ticks.
    let hp = [2398, 2707, 3016, 3325, 3634];
    let mp = [1216, 1369, 1522, 1675, 1828];
    let mut compared = 0;
    for (hp, mp) in hp.into_iter().zip(mp) {
        // The sit restarted the clock: each tick one interval later, nothing in between.
        w.run(INTERVAL - TICK);
        assert_ne!(vitals(&w, p), (hp, mp), "not before the interval");
        w.step();
        assert_eq!(vitals(&w, p), (hp, mp));
        compared += 2;
    }
    // R1 of the protocol is 10 + 10 ticks; the session gave 5 + 5, all compared.
    assert_eq!(compared, 10, "five HP and five MP ticks compared");
    // The stand-up (here a move's): standing MP +42, no HP.
    w.apply(vec![Effect::SetPosture {
        player: p,
        posture: ro_game::posture::Posture::Standing,
    }]);
    w.run(INTERVAL);
    assert_eq!(vitals(&w, p), (3634, 1828 + 42));
}

#[test]
fn regeneration_never_exceeds_the_maximum() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    {
        let unit = &mut w.instance.player_mut(p).unwrap().unit;
        unit.health = 4154 - 100;
        unit.mana = 3336 - 20;
    }
    sit(&mut w);
    w.run(INTERVAL);
    assert_eq!(vitals(&w, p), (4154, 3336));
    w.run(INTERVAL);
    assert_eq!(vitals(&w, p), (4154, 3336));
}

#[test]
fn dead_units_do_not_regenerate() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(p),
        killer: None,
    }]);
    let mana = vitals(&w, p).1;
    w.run(INTERVAL * 6);
    assert_eq!(vitals(&w, p), (0, mana));
    // The clock still ran: the stamp of every tick (the body stamps before its dead check).
    let next = w.unit(UnitRef::Player(p)).next_regen_at.unwrap();
    assert!(next > w.start + w.elapsed());
    assert!(next <= w.start + w.elapsed() + INTERVAL);
}

#[test]
fn regeneration_is_clamped_against_the_buffed_maximum() {
    let (mut w, p) = world();
    w.instance.player_mut(p).unwrap().level = 82;
    let me = UnitRef::Player(p);
    let now = w.start + w.elapsed();
    w.apply(vec![Effect::ApplyBuff {
        to: me,
        buff: Buff {
            magic: MagicId(492_029),
            kind: BuffType::MAX_HEALTH,
            ends_at: now + Duration::from_secs(600),
            caster: me,
            applied: AppliedAmounts {
                max_health: 2000,
                ..AppliedAmounts::default()
            },
            debuff: false,
            speed_percent: 100,
        },
    }]);
    let max = w.unit(me).max_health;
    assert!(max > 2000, "the recalc took the buff: {max}");
    // 100 below the buffed maximum, above the unbuffed one: the sitting +309 stops at the buffed one.
    w.instance.player_mut(p).unwrap().unit.health = max - 100;
    sit(&mut w);
    w.run(INTERVAL);
    assert_eq!(w.unit(me).health, max);
}

/// Review m-5: the MP is clamped against the buffed maximum too (a stat buff of INT raises it through
/// the recalc).
#[test]
fn mana_regeneration_is_clamped_against_the_buffed_maximum() {
    let (mut w, p) = world();
    w.instance.player_mut(p).unwrap().level = 82;
    let me = UnitRef::Player(p);
    let unbuffed = w.unit(me).max_mana;
    let now = w.start + w.elapsed();
    w.apply(vec![Effect::ApplyBuff {
        to: me,
        buff: Buff {
            magic: MagicId(492_030),
            kind: BuffType::STATS,
            ends_at: now + Duration::from_secs(600),
            caster: me,
            applied: AppliedAmounts {
                stats: ro_game::player::Stats {
                    intelligence: 200,
                    ..ro_game::player::Stats::default()
                },
                ..AppliedAmounts::default()
            },
            debuff: false,
            speed_percent: 100,
        },
    }]);
    let max = w.unit(me).max_mana;
    assert!(
        max > unbuffed + 20,
        "the recalc took the buff: {unbuffed} -> {max}"
    );
    // 20 below the buffed maximum, above the unbuffed one: the sitting MP stops at the buffed one.
    w.instance.player_mut(p).unwrap().unit.mana = max - 20;
    sit(&mut w);
    w.run(INTERVAL);
    assert_eq!(w.unit(me).mana, max);
}

#[test]
fn regeneration_runs_on_the_server_clock() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    let entered = w.elapsed();
    // Standing: the first tick one interval after the entry, then one per interval.
    w.tick_at(entered + INTERVAL - TICK);
    assert_eq!(vitals(&w, p).1, 1063);
    w.tick_at(entered + INTERVAL);
    assert_eq!(vitals(&w, p).1, 1063 + 42);
    w.tick_at(entered + INTERVAL * 2 - TICK);
    assert_eq!(vitals(&w, p).1, 1063 + 42);
    w.tick_at(entered + INTERVAL * 2);
    assert_eq!(vitals(&w, p).1, 1063 + 84);
    // A late tick runs the due tick once, and the next one follows one interval after it.
    w.tick_at(entered + INTERVAL * 3 + Duration::from_millis(400));
    assert_eq!(vitals(&w, p).1, 1063 + 126);
    let next = w.unit(UnitRef::Player(p)).next_regen_at.unwrap();
    assert_eq!(
        next,
        w.start + entered + INTERVAL * 4 + Duration::from_millis(400)
    );
}

#[test]
fn a_sit_restarts_the_clock() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    let entered = w.elapsed();
    // Sit 3 s after the entry: the tick due at 5 s waits until 8 s.
    w.tick_at(entered + Duration::from_secs(3) - TICK);
    sit(&mut w);
    w.tick_at(entered + INTERVAL);
    assert_eq!(vitals(&w, p), (2089, 1063));
    w.tick_at(entered + Duration::from_secs(3) + INTERVAL - TICK);
    assert_eq!(vitals(&w, p), (2089, 1063));
    w.tick_at(entered + Duration::from_secs(3) + INTERVAL);
    assert_eq!(vitals(&w, p), (2398, 1216));
}

#[test]
fn hits_taken_do_not_stop_the_ticks() {
    let (mut w, p) = world();
    priest82(&mut w, p);
    let me = UnitRef::Player(p);
    let entered = w.elapsed();
    // A hit every second; the standing MP ticks go on (combat does not block the tick).
    for second in 1..=5 {
        w.tick_at(entered + Duration::from_secs(second) - TICK);
        w.apply(vec![Effect::Damage {
            from: UnitRef::Npc(w.npc),
            to: me,
            amount: 10,
            kind: DamageKind::Basic,
            magic: None,
        }]);
    }
    w.tick_at(entered + INTERVAL);
    assert_eq!(vitals(&w, p).1, 1063 + 42);
    assert!(w.unit(me).combat.last_damage_taken_at.is_some());
}

#[test]
fn monsters_regenerate_over_time_as_observed() {
    let (mut w, p) = world();
    let monster = UnitRef::Npc(w.npc);
    // The monster spawned when the world started ticking: its clock runs from the spawn.
    let spawned = crate::world::FIRST_DELAY;
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: monster,
        amount: 500,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert_eq!(w.unit(monster).health, MAX_HEALTH - 500);
    // 5 % of 1500 = 75 per tick, every MonsterRegenIntervalMs, also in combat.
    w.tick_at(spawned + MONSTER_INTERVAL - TICK);
    assert_eq!(w.unit(monster).health, MAX_HEALTH - 500);
    w.tick_at(spawned + MONSTER_INTERVAL);
    assert_eq!(w.unit(monster).health, MAX_HEALTH - 425);
    w.tick_at(spawned + MONSTER_INTERVAL * 2);
    assert_eq!(w.unit(monster).health, MAX_HEALTH - 350);
    // Never above the maximum.
    w.run(MONSTER_INTERVAL * 6);
    assert_eq!(w.unit(monster).health, MAX_HEALTH);
}
