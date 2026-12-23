//! A monster's cast through the one engine (Phase 4 Task 38c): the curse as the official session shows it
//! (records, stacking, the end with its monster), the damage of a monster's spell, an area at a place, the
//! throw at several players, and the guards of the target.

use std::time::Duration;

use glam::Vec3;
use ro_content::{MagicBase, MagicEffect, MagicId};
use ro_game::buff::BuffType;
use ro_game::effect::Effect;
use ro_game::magic::OverTimeKind;
use ro_game::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin};
use ro_game::player::AbnormalType;
use ro_game::unit::{PlayerId, UnitRef};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{SkillMoral, UserStatus, UserStatusBehaviour};

use crate::harness::Cast;
use crate::rows;
use crate::wire::{caster_and_monster, kinds};
use crate::world::HOME;

/// `Curse I`: 5000 over 200 s, poison, 25 m.
const CURSE_I: i32 = 29_979_225;
/// `Curse II`: 10000 over 200 s.
const CURSE_II: i32 = 29_979_224;
/// Undead King's area on the target: 5000 fire at once, radius 1000 (`Undead2`).
const UNDEAD: i32 = 29_979_296;
/// Spider Queen's throw: 4235 lightning, 1000 over 3 s, a stun of 3 s the row does not name.
const SPIKES: i32 = 29_951_154;
/// Centaur Chieftain's slam: an area skill whose row has no radius.
const SLAM: i32 = 29_951_151;

/// Snowman's `Snowball Explosion`: 100 fire at once, 100 over 20 s, radius 1000.
pub(crate) const SNOWBALL: i32 = 29_951_060;
/// Snowman's `Charcoal Throw`: 85 fire at once, 100 over 20 s.
pub(crate) const CHARCOAL: i32 = 29_951_061;

fn skill(id: i32, moral: SkillMoral, cooldown_s: f32, range: f32) -> MagicBase {
    rows::base(
        id,
        0,
        0,
        10,
        0,
        20.0,
        cooldown_s,
        range,
        moral,
        (3, 0),
        100,
        9,
    )
}

/// The skills of these tests, with the rows of build 2026-12-04.
pub(crate) fn skills() -> Vec<(MagicBase, Vec<MagicEffect>)> {
    let enemy = SkillMoral::MoralEnemy;
    let area = SkillMoral::MoralAreaEnemy;
    let stun = BuffType::STUN.0;
    vec![
        (
            skill(CURSE_I, enemy, 1.0, 25.0),
            vec![rows::vital(CURSE_I, 0, 0, -5000, 0, 200, 6)],
        ),
        (
            skill(CURSE_II, enemy, 1.0, 25.0),
            vec![rows::vital(CURSE_II, 0, 0, -10_000, 20, 200, 6)],
        ),
        (
            skill(SNOWBALL, area, 18.3, 100.0),
            vec![rows::vital(SNOWBALL, 1, -100, -100, 1000, 20, 1)],
        ),
        (
            skill(CHARCOAL, enemy, 2.5, 100.0),
            vec![rows::vital(CHARCOAL, 1, -85, -100, 0, 20, 1)],
        ),
        (
            skill(UNDEAD, area, 2.5, 25.0),
            vec![rows::vital(UNDEAD, 1, -5000, 0, 1000, 0, 1)],
        ),
        (
            skill(SPIKES, enemy, 2.5, 100.0),
            vec![
                rows::vital(SPIKES, 1, -4235, -1000, 0, 3, 3),
                rows::buff(SPIKES, stun, 100, 3),
            ],
        ),
        (
            skill(SLAM, area, 2.5, 100.0),
            vec![
                rows::vital(SLAM, 1, -4235, -1000, 0, 3, 3),
                rows::buff(SLAM, stun, 100, 3),
            ],
        ),
    ]
}

/// The world with the player 3 m east of the monster.
pub(crate) fn world() -> Cast {
    Cast::new(skills(), 20_000)
}

/// The monster's swing whose skill lands, applied and landed.
fn swing(c: &mut Cast, target: PlayerId, magic: i32) {
    c.w.apply(vec![Effect::NpcCast {
        npc: c.w.npc,
        target: UnitRef::Player(target),
        magic: MagicId(magic),
    }]);
    c.w.step();
}

/// A scripted cast that lands.
pub(crate) fn turn(c: &mut Cast, magic: i32, aim: MonsterAim) {
    c.w.apply(vec![Effect::NpcTurnCast {
        npc: c.w.npc,
        cast: MonsterCast {
            magic: MagicId(magic),
            aim,
            origin: MonsterCastOrigin::Turn,
        },
    }]);
    c.w.step();
}

fn health(c: &Cast, p: PlayerId) -> i32 {
    c.w.unit(UnitRef::Player(p)).health
}

/// A second player `east_cm` east of the monster with 20,000 HP.
fn another(c: &mut Cast, character: i64, east_cm: f32) -> PlayerId {
    let p = c.w.add_player(character, east_cm);
    let unit = &mut c.w.instance.player_mut(p).unwrap().unit;
    unit.max_health = 20_000;
    unit.health = 20_000;
    p
}

pub(crate) fn steps(c: &Cast) -> Vec<i32> {
    c.unit()
        .combat
        .over_time
        .iter()
        .filter(|s| s.kind == OverTimeKind::Damage)
        .map(|s| s.per_tick)
        .collect()
}

/// Observed: Curse I steps by 11 to 13 and Curse II by 23 to 25 every 2 s, whatever the priest's defence
/// was (the same harpies' hits fell from 639 to 400 with it). The priest's poison resistance is not known;
/// 80 gives both ranges.
#[test]
fn a_monsters_curse_steps_as_observed_and_ignores_the_defence() {
    for defence in [341, 641, 5000] {
        for (magic, observed) in [(CURSE_I, 11..=13), (CURSE_II, 23..=25)] {
            let mut c = world();
            let player = c.player_mut();
            player.derived.total_ac = defence;
            player.derived.resistances.poison = 80;
            let p = c.p;
            swing(&mut c, p, magic);
            let steps = steps(&c);
            assert_eq!(steps.len(), 1);
            assert!(
                observed.contains(&steps[0]),
                "defence {defence}, {magic}: {steps:?}"
            );
            assert_eq!(c.unit().combat.over_time[0].ticks_left, 100, "200 s");
        }
    }
}

/// Observed: one harpy's curses run side by side (steps of 11, 1, 11 and 12 in one moment); they end at the
/// step after its death, without that step's damage.
#[test]
fn curses_stack_and_end_with_their_monster() {
    let mut c = world();
    let p = c.p;
    for _ in 0..3 {
        swing(&mut c, p, CURSE_I);
        c.wait(Duration::from_millis(1250));
    }
    assert_eq!(steps(&c).len(), 3, "one slot for each");
    let npc = c.w.npc;
    c.w.apply(vec![Effect::Kill {
        unit: UnitRef::Npc(npc),
        killer: Some(UnitRef::Player(p)),
    }]);
    let before = c.unit().health;
    assert_eq!(steps(&c).len(), 3, "until the next step");
    c.wait(Duration::from_millis(2100));
    assert!(steps(&c).is_empty(), "the monster is dead");
    assert_eq!(c.unit().health, before, "no step after its death");
}

/// The slots of monsters on one player are bounded.
#[test]
fn a_player_carries_at_most_twenty_curses() {
    let mut c = world();
    let p = c.p;
    c.player_mut().unit.max_health = 1_000_000;
    c.player_mut().unit.health = 1_000_000;
    for _ in 0..25 {
        swing(&mut c, p, CURSE_I);
        c.wait(Duration::from_millis(1000));
    }
    assert_eq!(steps(&c).len(), 20);
}

/// The records of the curse (50 of 50 in the official session): s2c 0x14, the poison of 0x08/0x03, then
/// 0x25/0x01, no cast record; and at its end (7 of 7) the cure with the skill in s2c 0x11 `slot_flag` 3.
#[tokio::test]
async fn the_records_of_a_curse_follow_the_captured_order() {
    let (mut h, npc, _jobs) = caster_and_monster(20_000, skills()).await;
    let viewer = UnitRef::Player(h.viewer);
    let mut effects = vec![Effect::NpcCast {
        npc,
        target: viewer,
        magic: MagicId(CURSE_I),
    }];
    h.instance.apply(&mut effects);
    h.update();
    let msgs = h.tcp.drain().await;
    let label = |m: &TcpMessage| match m {
        TcpMessage::SkillCastPhaseBroadcast(_) => Some("cast"),
        TcpMessage::ActorSkillEffect(r) => {
            assert_eq!(r.skill_or_item_instance_id, u32::try_from(CURSE_I).unwrap());
            Some("0x14")
        }
        TcpMessage::PartyMemberStatusUpdate(r) => {
            assert_eq!(r.user_status_type, UserStatus::UserStatusPoison);
            Some(match r.user_status_behaviour {
                UserStatusBehaviour::UserStatusInflict => "poisoned",
                UserStatusBehaviour::UserStatusCure => "cured",
                _ => "other",
            })
        }
        TcpMessage::MagicType3TimeDamageSelf(r) => {
            assert_eq!(r.skill_id, CURSE_I);
            Some("0x25")
        }
        TcpMessage::BpU8U32U8Update(r) => {
            assert_eq!((r.slot_flag, r.kind), (3, 0));
            assert_eq!(r.item_instance_id, u32::try_from(CURSE_I).unwrap());
            Some("0x11")
        }
        _ => None,
    };
    let order: Vec<&str> = msgs.iter().filter_map(label).collect();
    assert_eq!(order, ["0x14", "poisoned", "0x25"], "{msgs:?}");
    assert!(!kinds(&msgs).contains(&"0x15/0x02"), "no hit: {msgs:?}");
    let mut effects = vec![Effect::Kill {
        unit: UnitRef::Npc(npc),
        killer: None,
    }];
    h.instance.apply(&mut effects);
    h.clock.advance(Duration::from_secs(2));
    h.update();
    let msgs = h.tcp.drain().await;
    let order: Vec<&str> = msgs.iter().filter_map(label).collect();
    assert_eq!(order, ["cured", "0x11"], "{msgs:?}");
}

/// An area lands where it was shown: who left it is spared, who stands in it is hit once, and no monster is.
#[test]
fn an_area_takes_the_players_inside_and_nobody_else() {
    let mut c = world();
    let near = another(&mut c, 8, 900.0);
    let far = another(&mut c, 9, 1100.0);
    let p = c.p;
    let (own, monster) = (health(&c, p), c.monster_hp());
    turn(
        &mut c,
        UNDEAD,
        MonsterAim::Place {
            center: HOME,
            radius_cm: 0,
        },
    );
    assert!(health(&c, p) < own);
    assert!(health(&c, near) < 20_000);
    assert_eq!(health(&c, far), 20_000, "11 m away");
    assert_eq!(c.monster_hp(), monster);
}

/// A skill whose rows hold no radius takes the turn row's.
#[test]
fn an_area_skill_without_a_radius_takes_the_rows() {
    for (radius_cm, hit) in [(1000, true), (200, false)] {
        let mut c = world();
        let p = another(&mut c, 8, 900.0);
        turn(
            &mut c,
            SLAM,
            MonsterAim::Place {
                center: HOME,
                radius_cm,
            },
        );
        let unit = c.w.unit(UnitRef::Player(p));
        assert_eq!(unit.health < 20_000, hit, "radius {radius_cm}");
        assert_eq!(unit.is_frozen(c.w.clock_now()), hit, "its stun");
    }
}

/// The throw takes at most its count of different players, only those within its distance.
#[test]
fn a_throw_takes_its_count_of_the_players_around() {
    let mut c = world();
    let others: Vec<PlayerId> = (8..13).map(|n| another(&mut c, n, 400.0)).collect();
    let far = another(&mut c, 20, 6000.0);
    let own = c.unit().health;
    let throw = |count| MonsterAim::Players {
        count,
        within_cm: 5000,
        seed: 4,
    };
    let hit = |c: &Cast| {
        others.iter().filter(|p| health(c, **p) < 20_000).count()
            + usize::from(c.unit().health < own)
    };
    turn(&mut c, SPIKES, throw(3));
    assert_eq!(hit(&c), 3);
    assert_eq!(health(&c, far), 20_000);
}

/// A throw at more players than there are takes each once.
#[test]
fn a_throw_at_more_players_than_there_are_takes_each_once() {
    let mut c = world();
    let p = another(&mut c, 8, 400.0);
    turn(
        &mut c,
        SPIKES,
        MonsterAim::Players {
            count: 10,
            within_cm: 5000,
            seed: 4,
        },
    );
    let slots = |p: PlayerId| c.w.unit(UnitRef::Player(p)).combat.over_time.len();
    assert_eq!((slots(p), slots(c.p)), (1, 1));
}

/// Two curses of one skill: the end of the first tells nothing (another slot of the skill runs), the end of
/// the second tells the cure and s2c 0x11 once.
#[tokio::test]
async fn the_end_of_one_of_two_curses_tells_nothing() {
    let (mut h, npc, _jobs) = caster_and_monster(20_000, skills()).await;
    let viewer = UnitRef::Player(h.viewer);
    for _ in 0..2 {
        let mut effects = vec![Effect::NpcCast {
            npc,
            target: viewer,
            magic: MagicId(CURSE_I),
        }];
        h.instance.apply(&mut effects);
        h.update();
        h.clock.advance(Duration::from_millis(1250));
    }
    let _ = h.tcp.drain().await;
    let slots = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .unit
        .combat
        .over_time
        .len();
    assert_eq!(slots, 2, "vacuum guard: two slots");
    let mut effects = vec![Effect::Kill {
        unit: UnitRef::Npc(npc),
        killer: None,
    }];
    h.instance.apply(&mut effects);
    let mut ends = Vec::new();
    for _ in 0..8 {
        h.clock.advance(Duration::from_millis(500));
        h.update();
        for m in h.tcp.drain().await {
            match m {
                TcpMessage::BpU8U32U8Update(_) => ends.push("0x11"),
                TcpMessage::PartyMemberStatusUpdate(_) => ends.push("cured"),
                _ => {}
            }
        }
    }
    let left = h
        .instance
        .player(h.viewer)
        .unwrap()
        .player
        .unit
        .combat
        .over_time
        .len();
    assert_eq!(left, 0, "vacuum guard: both ended");
    assert_eq!(ends, ["cured", "0x11"]);
}

/// A monster never casts at a player it may not attack: a blinking, an invisible, a dead, a hidden one, a GM, or one out
/// of the skill's range; and it casts nothing when it is dead, stunned or asleep.
#[test]
fn no_cast_at_a_protected_player_or_by_a_disabled_monster() {
    type Setup = fn(&mut Cast);
    let cases: [(&str, Setup, bool); 8] = [
        ("free", |_| {}, true),
        (
            "blinking",
            |c| c.player_mut().abnormal_type = AbnormalType::Blinking,
            false,
        ),
        (
            "game master",
            |c| {
                let p = c.player_mut();
                p.authority = ro_game::player::Authority::AuthorityGameMaster;
                p.gm_mode = ro_protocol::enums::EGmModeType::GmMode;
            },
            false,
        ),
        // Invisible without a stealth of its own (the state the client shows, a GM's or an event's): the engine's
        // own target rule does not see it, the monster's does.
        (
            "invisible",
            |c| c.player_mut().display.invisibility_type = 1,
            false,
        ),
        (
            "out of range",
            |c| c.player_mut().unit.position = HOME + Vec3::X * 2600.0,
            false,
        ),
        ("stunned monster", |c| lock(c, BuffType::STUN), false),
        ("sleeping monster", |c| lock(c, BuffType::SLEEP), false),
        (
            "dead monster",
            |c| {
                let npc = c.w.npc;
                c.w.apply(vec![Effect::Kill {
                    unit: UnitRef::Npc(npc),
                    killer: None,
                }]);
            },
            false,
        ),
    ];
    for (name, setup, lands) in cases {
        for scripted in [false, true] {
            let mut c = world();
            setup(&mut c);
            let p = c.p;
            if scripted {
                turn(&mut c, CURSE_I, MonsterAim::Unit(UnitRef::Player(p)));
            } else {
                swing(&mut c, p, CURSE_I);
            }
            assert_eq!(
                steps(&c).len(),
                usize::from(lands),
                "{name}, scripted {scripted}"
            );
        }
    }
}

/// Puts a lock of 10 s on the monster.
fn lock(c: &mut Cast, kind: BuffType) {
    let now = c.w.clock_now();
    let npc = c.w.npc;
    let buff = ro_game::buff::Buff {
        magic: MagicId(1),
        kind,
        ends_at: now + Duration::from_secs(10),
        caster: UnitRef::Player(c.p),
        applied: ro_game::buff::AppliedAmounts::default(),
        debuff: true,
        speed_percent: 1,
    };
    c.w.apply(vec![Effect::ApplyBuff {
        to: UnitRef::Npc(npc),
        buff,
    }]);
}

/// An area does not touch a GM in GM mode who stands in it: no effect of it aims at the GM.
#[test]
fn an_area_spares_a_game_master() {
    let mut c = world();
    let p = another(&mut c, 8, 400.0);
    let player = c.w.instance.player_mut(p).unwrap();
    player.authority = ro_game::player::Authority::AuthorityGameMaster;
    player.gm_mode = ro_protocol::enums::EGmModeType::GmMode;
    let own = c.unit().health;
    turn(
        &mut c,
        UNDEAD,
        MonsterAim::Place {
            center: HOME,
            radius_cm: 0,
        },
    );
    assert!(c.unit().health < own, "vacuum guard: the area landed");
    assert_eq!(health(&c, p), 20_000);
    // A GM loses no HP whatever hits it: the area must not even aim at it.
    let cast = MonsterCast {
        magic: MagicId(UNDEAD),
        aim: MonsterAim::Place {
            center: HOME,
            radius_cm: 0,
        },
        origin: MonsterCastOrigin::Turn,
    };
    let view = c.w.instance.view();
    let effects = ro_game::magic::monster::on_monster_cast(&view, c.w.npc, &cast, c.w.clock_now());
    let gm = UnitRef::Player(p);
    let aimed = crate::harness::flatten(&effects)
        .into_iter()
        .filter(|e| match e {
            Effect::Damage { to, .. } | Effect::SkillLanded { to, .. } => *to == gm,
            _ => false,
        });
    assert_eq!(aimed.count(), 0);
}

/// Two casts of one tick that would both kill are one death: one death record, one loss.
#[test]
fn two_deadly_casts_of_one_tick_are_one_death() {
    let mut once = world();
    once.player_mut().unit.health = 10;
    let mut twice = world();
    twice.player_mut().unit.health = 10;
    let cast = |c: &Cast, magic| Effect::NpcTurnCast {
        npc: c.w.npc,
        cast: MonsterCast {
            magic: MagicId(magic),
            aim: MonsterAim::Unit(UnitRef::Player(c.p)),
            origin: MonsterCastOrigin::Turn,
        },
    };
    once.w.apply(vec![cast(&once, SPIKES)]);
    twice
        .w
        .apply(vec![cast(&twice, SPIKES), cast(&twice, UNDEAD)]);
    for c in [&mut once, &mut twice] {
        c.w.step();
        c.w.run(Duration::from_secs(3));
    }
    let state = |c: &Cast| {
        let p = &c.w.instance.player(c.p).unwrap().player;
        assert!(p.is_dead());
        (p.exp, p.unit.combat.over_time.len())
    };
    assert_eq!(state(&once), state(&twice));
    assert_eq!(state(&twice).1, 0);
}

/// A turn neither starts the skill's cooldown nor waits for it (observed on the Snowman); a swing's skill does
/// both.
#[test]
fn only_a_swings_skill_has_a_cooldown() {
    let mut c = world();
    let p = c.p;
    let mut before = c.unit().health;
    for cast in 0..3 {
        let area = MonsterAim::Place {
            center: HOME,
            radius_cm: 0,
        };
        turn(&mut c, UNDEAD, area);
        assert!(c.unit().health < before, "cast {cast}");
        before = c.unit().health;
    }
    swing(&mut c, p, CURSE_I);
    swing(&mut c, p, CURSE_I);
    assert_eq!(steps(&c).len(), 1, "the second within its second");
}
