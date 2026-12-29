//! The scripted casts of a monster's turns in the AI (Phase 4 Task 38c): when they start, what holds the
//! monster, where they land and what ends them. A swing's skill is in `swing_skills.rs`. The landing itself is the magic engine's (`tests/magic/monsters.rs`).

use super::*;
use ro_content::{
    AgreeNumbers, AgreeTringerInfo, AgreeTurn, AiAgreeModeAtack, MagicEffect, MagicId,
};
use ro_game::ai::ShownSkill;
use ro_game::ai::is_asleep;
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin};
use ro_protocol::enums::SkillMoral;

use crate::rows;

/// A curse: 25 m, a cooldown of 1 s.
pub(crate) const CURSE: i32 = 29_979_225;
/// An area of 10 m, a cooldown of 18.3 s, longer than every wait here: a turn does not ask it.
pub(crate) const AREA: i32 = 29_979_296;
/// A single spell with a cast time of 2 s.
pub(crate) const SPELL: i32 = 29_951_160;
/// An arrow skill, which only a player's release lands.
pub(crate) const ARROW: i32 = 30_154_407;

pub(crate) fn with_skills(mut builder: ContentBuilder) -> ContentBuilder {
    for (id, moral, cooldown_s, types, row) in [
        (
            CURSE,
            SkillMoral::MoralEnemy,
            1.0,
            3,
            rows::vital(CURSE, 0, 0, -5000, 0, 200, 6),
        ),
        (
            AREA,
            SkillMoral::MoralAreaEnemy,
            18.3,
            3,
            rows::vital(AREA, 1, -5000, 0, 1000, 0, 1),
        ),
        (
            SPELL,
            SkillMoral::MoralEnemy,
            2.5,
            3,
            rows::vital(SPELL, 1, -2000, 0, 0, 0, 0),
        ),
    ] {
        let row: MagicEffect = row;
        let base = rows::base(
            id,
            0,
            0,
            10,
            0,
            20.0,
            cooldown_s,
            25.0,
            moral,
            (types, 0),
            100,
            9,
        );
        builder = builder.magic_def(base, vec![row]);
    }
    let (base, effects) = rows::rapid_arrow();
    builder.magic_def(base, effects)
}

/// The montage of the rows.
const MONTAGE: &str = "/Game/Monster/Test/Attack.Attack";
/// The mark on the ground of the tests' marked areas.
const MARK: &str = "/Game/Monster/Test/Mark.Mark";

/// A row of 2 s that casts `magic` in `mode`.
fn turn(mode: AiAgreeModeAtack, magic: i32) -> AgreeTurn {
    AgreeTurn {
        turn_index: 0,
        mode_index: 0,
        trigger: AgreeTringerInfo::TimeTringer,
        mode,
        magic: Some(MagicId(magic)),
        maximum_trigger_count: 100,
        spawns: Vec::new(),
        animation: Some(MONTAGE.into()),
        mark: ro_content::GroundMark::default(),
        numbers: AgreeNumbers {
            wait_s: 2.0,
            places: 1,
            radius_cm: 1000.0,
            ..AgreeNumbers::default()
        },
    }
}

/// A world with one beast whose turns are `turns`.
fn caster(turns: Vec<AgreeTurn>) -> (World, NpcKey, Vec3) {
    let casts: Vec<_> = turns.iter().map(|t| t.cast().unwrap()).collect();
    let profile = AiProfile {
        turns,
        casts,
        ..beast()
    };
    let w = World::spawned(with_skills(content(
        vec![point(0, MONSTER, 1, 0.0)],
        vec![(MONSTER, profile)],
    )));
    let npc = w.the_npc();
    let home = w.npc(npc).unit.position;
    (w, npc, home)
}

/// What the turns did, with the time since the first tick of the watch.
#[derive(Debug, Clone, Copy, PartialEq)]
enum Did {
    Shown(Option<Vec3>),
    Landed(MonsterCast),
    Swung,
}

/// Ticks for `duration` and lists what the turns did.
fn watch(w: &mut World, duration: Duration) -> Vec<(Duration, Did)> {
    let from = w.elapsed();
    let mut out = Vec::new();
    while w.elapsed() < from + duration {
        for effect in w.peek() {
            let did = match effect {
                Effect::NpcSkillShown {
                    shown:
                        ShownSkill {
                            area, animation, ..
                        },
                    ..
                } => {
                    assert_eq!(animation.as_deref(), Some(MONTAGE));
                    Did::Shown(area)
                }
                Effect::NpcTurnCast { cast, .. } => Did::Landed(cast),
                Effect::NpcAttack { .. } => Did::Swung,
                _ => continue,
            };
            out.push((w.elapsed() + TICK - from, did));
        }
        w.step();
    }
    out
}

fn shown(list: &[(Duration, Did)]) -> Vec<(Duration, Option<Vec3>)> {
    list.iter()
        .filter_map(|(at, did)| match did {
            Did::Shown(place) => Some((*at, *place)),
            _ => None,
        })
        .collect()
}

fn landed(list: &[(Duration, Did)]) -> Vec<(Duration, MonsterCast)> {
    list.iter()
        .filter_map(|(at, did)| match did {
            Did::Landed(cast) => Some((*at, *cast)),
            _ => None,
        })
        .collect()
}

/// `later` is `wait` after `earlier`, late by less than one tick.
fn assert_after(earlier: Duration, later: Duration, wait: Duration) {
    let gap = later - earlier;
    assert!(gap >= wait && gap < wait + TICK, "{gap:?} for {wait:?}");
}

/// An area with a mark on the ground is shown where the target stood, warns 3 s, holds the monster, and lands
/// there though the target walked away.
#[test]
fn an_area_warns_at_the_targets_place_and_lands_there() {
    // One cast, so that no second one holds the monster after the first.
    let (mut w, npc, home) = caster(vec![AgreeTurn {
        mark: ro_content::GroundMark {
            particle: Some(MARK.into()),
            niagara: None,
        },
        maximum_trigger_count: 1,
        ..turn(AiAgreeModeAtack::TargetRegionSkill, AREA)
    }]);
    let stood = east(home, 300.0);
    let p = w.add_player(1, stood);
    let first = watch(&mut w, secs(3));
    let shows = shown(&first);
    assert_eq!(shows.len(), 1, "{first:?}");
    assert_eq!(shows[0].1, Some(stood));
    assert!(
        first.iter().any(|(_, d)| *d == Did::Swung),
        "it fights first"
    );
    let health = |w: &World| w.instance.player(p).unwrap().player.unit.health;
    w.move_player(p, east(home, 1800.0));
    let before = health(&w);
    let then = watch(&mut w, secs(3));
    let lands = landed(&then);
    assert_eq!(lands.len(), 1, "{then:?}");
    assert_after(shows[0].0, secs(3) + lands[0].0, secs(3));
    let MonsterAim::Place { center, .. } = lands[0].1.aim else {
        panic!("{lands:?}");
    };
    assert_eq!(center, stood);
    let held = |list: &[(Duration, Did)], from: Duration, to: Duration| {
        !list
            .iter()
            .any(|(at, d)| *d == Did::Swung && *at > from && *at < to)
    };
    assert!(held(&first, shows[0].0, secs(4)) && held(&then, Duration::ZERO, lands[0].0));
    assert!(health(&w) >= before, "18 m away: spared");
    assert!(
        matches!(w.npc(npc).ai, AiState::Chase { .. }),
        "it follows again: {:?}",
        w.npc(npc).ai
    );
}

/// An area without a mark lands 1 s after its start, and comes again after its row's wait of 2 s, whatever the
/// skill's cooldown (both observed on the Snowman).
#[test]
fn an_area_without_a_mark_lands_after_a_second() {
    let (mut w, _, home) = caster(vec![turn(AiAgreeModeAtack::CenterRegionSkill, AREA)]);
    w.add_player(1, east(home, 300.0));
    let list = watch(&mut w, secs(8));
    let (shows, lands) = (shown(&list), landed(&list));
    assert_eq!(shows[0].1, Some(home), "around itself");
    assert_after(shows[0].0, lands[0].0, secs(1));
    let gap = shows[1].0 - shows[0].0;
    assert!(gap >= secs(2) && gap < secs(4), "{gap:?}");
    assert!(lands.len() >= 2, "{list:?}");
}

/// A throw lands on its target 0.45 s after its montage (observed on the Snowman), and comes again
/// after its row's wait.
#[test]
fn a_throw_lands_after_its_montage() {
    let (mut w, _, home) = caster(vec![turn(AiAgreeModeAtack::AtakSkill, SPELL)]);
    let p = w.add_player(1, east(home, 300.0));
    let list = watch(&mut w, secs(7));
    let (shows, lands) = (shown(&list), landed(&list));
    assert!(shows.len() >= 2 && !lands.is_empty(), "{list:?}");
    assert_eq!(shows[0].1, None, "no area");
    assert_after(shows[0].0, lands[0].0, Duration::from_millis(450));
    assert_eq!(lands[0].1.aim, MonsterAim::Unit(UnitRef::Player(p)));
    assert_eq!(lands[0].1.origin, MonsterCastOrigin::Turn);
    assert!(shows[1].0 - shows[0].0 >= secs(2), "{shows:?}");
}

/// The wait columns are read as `MonsterTurnWaitPercent` of seconds.
#[test]
fn the_waits_follow_their_setting() {
    let row = AgreeTurn {
        numbers: AgreeNumbers {
            wait_s: 20.0,
            ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA).numbers
        },
        ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
    };
    for (percent, casts) in [("100", false), ("25", true)] {
        let profile = AiProfile {
            casts: vec![row.cast().unwrap()],
            turns: vec![row.clone()],
            ..beast()
        };
        let builder = with_skills(content(
            vec![point(0, MONSTER, 1, 0.0)],
            vec![(MONSTER, profile)],
        ))
        .mechanic_value(ro_content::MechanicKey::MonsterTurnWaitPercent, percent);
        let mut w = World::spawned(builder);
        let home = w.npc(w.the_npc()).unit.position;
        w.add_player(1, east(home, 300.0));
        let list = shown(&watch(&mut w, secs(8)));
        assert_eq!(!list.is_empty(), casts, "{percent} %: {list:?}");
        assert!(list.iter().all(|(at, _)| *at >= secs(5)));
    }
}

/// The row fires its count and no more; the monster at rest again starts anew.
#[test]
fn a_row_stops_at_its_count_until_the_monster_rests() {
    let row = AgreeTurn {
        maximum_trigger_count: 2,
        ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
    };
    let (mut w, npc, home) = caster(vec![row]);
    let p = w.add_player(1, east(home, 300.0));
    let list = watch(&mut w, secs(30));
    assert_eq!(
        (shown(&list).len(), landed(&list).len()),
        (2, 2),
        "{list:?}"
    );
    w.move_player(p, east(home, 9000.0));
    assert!(w.run_until(secs(20), |w| matches!(w.npc(npc).ai, AiState::Idle { .. })));
    assert_eq!(w.npc(npc).memory.turns, ro_game::ai::TurnMemory::default());
    w.move_player(p, east(home, 300.0));
    assert_eq!(landed(&watch(&mut w, secs(30))).len(), 2);
}

/// A health row casts as soon as the health enters its share (observed on the Snowman: with the first damage),
/// again after each wait, and never outside the share.
#[test]
fn a_health_row_casts_inside_its_share_only() {
    let row = AgreeTurn {
        trigger: AgreeTringerInfo::HpTringer,
        numbers: AgreeNumbers {
            health_high: 0.5,
            health_low: 0.1,
            health_waits_s: (2.0, 2.0),
            places: 1,
            radius_cm: 1000.0,
            ..AgreeNumbers::default()
        },
        ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
    };
    for (health, casts) in [
        (MAX_HEALTH, false),
        (MAX_HEALTH * 6 / 10, false),
        (MAX_HEALTH * 4 / 10, true),
        (MAX_HEALTH / 20, false),
    ] {
        let (mut w, npc, home) = caster(vec![row.clone()]);
        w.add_player(1, east(home, 300.0));
        w.run(secs(1));
        w.npc_mut(npc).unit.health = health;
        let list = watch(&mut w, secs(6));
        assert_eq!(!shown(&list).is_empty(), casts, "{health}: {list:?}");
        if casts {
            let shows = shown(&list);
            assert!(shows[0].0 <= SCAN + TICK, "at once: {list:?}");
            assert!(
                shows[1].0 - shows[0].0 >= secs(2),
                "then its wait: {list:?}"
            );
        }
    }
}

/// Puts a lock on the monster for `duration`.
fn lock(w: &mut World, npc: NpcKey, kind: BuffType, duration: Duration) {
    let buff = Buff {
        magic: MagicId(1),
        kind,
        ends_at: w.clock.now() + duration,
        caster: UnitRef::Npc(npc),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 1,
    };
    w.instance.apply(&mut vec![Effect::ApplyBuff {
        to: UnitRef::Npc(npc),
        buff,
    }]);
}

/// K281: a blinded monster starts no cast of its turns while the blind holds; the row stays due and fires once
/// the blind is over.
#[test]
fn a_blind_holds_a_turn_until_it_ends() {
    let row = AgreeTurn {
        maximum_trigger_count: 1,
        ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
    };
    let (mut w, npc, home) = caster(vec![row]);
    lock(&mut w, npc, BuffType::BLIND, secs(6));
    assert!(w.npc(npc).unit.is_blinded(w.clock.now()), "vacuum guard");
    w.add_player(1, east(home, 300.0));
    assert!(
        !w.run_until(secs(5), |w| w.npc(npc).memory.turns.casting.is_some()),
        "no cast while blinded"
    );
    assert!(
        w.run_until(secs(6), |w| w.npc(npc).memory.turns.casting.is_some()),
        "the row fires after the blind"
    );
}

/// A stun or a sleep breaks a shown cast, as a lost target and a death do; a blind too (K281).
#[test]
fn a_shown_cast_ends_with_a_lock_a_lost_target_or_a_death() {
    type Break = fn(&mut World, NpcKey, PlayerId);
    let breaks: [(&str, Break); 6] = [
        ("nothing", |_, _, _| {}),
        ("stun", |w, npc, _| {
            lock(w, npc, BuffType::STUN, Duration::from_millis(1500));
        }),
        ("blind", |w, npc, _| {
            lock(w, npc, BuffType::BLIND, Duration::from_millis(1500));
        }),
        ("sleep", |w, npc, _| {
            lock(w, npc, BuffType::SLEEP, secs(4));
            assert!(is_asleep(w.npc(npc), w.clock.now()));
        }),
        ("lost target", |w, _, p| {
            w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Blinking;
        }),
        ("death", |w, npc, _| {
            w.instance.apply(&mut vec![Effect::Kill {
                unit: UnitRef::Npc(npc),
                killer: None,
            }]);
        }),
    ];
    for (name, act) in breaks {
        let row = AgreeTurn {
            maximum_trigger_count: 1,
            ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
        };
        let (mut w, npc, home) = caster(vec![row]);
        let p = w.add_player(1, east(home, 300.0));
        assert!(w.run_until(secs(4), |w| w.npc(npc).memory.turns.casting.is_some()));
        act(&mut w, npc, p);
        let lands = landed(&watch(&mut w, secs(8)));
        assert_eq!(lands.len(), usize::from(name == "nothing"), "{name}");
    }
}

/// A cast whose target is lost ends with it: a monster walking home that is struck takes up the fight, not
/// the old cast.
#[test]
fn a_cast_of_a_lost_target_does_not_come_back() {
    let row = AgreeTurn {
        mark: ro_content::GroundMark {
            particle: Some(MARK.into()),
            niagara: None,
        },
        maximum_trigger_count: 1,
        ..turn(AiAgreeModeAtack::CenterRegionSkill, AREA)
    };
    let (mut w, npc, home) = caster(vec![row]);
    let p = w.add_player(1, east(home, 300.0));
    assert!(
        w.run_until(secs(4), |w| w.npc(npc).memory.turns.casting.is_some()),
        "vacuum guard: shown"
    );
    // Away from home, so that the loss sends it walking back, not to rest (which starts every turn anew).
    let away = east(home, 2000.0);
    w.instance.apply(&mut vec![Effect::MoveTo {
        unit: UnitRef::Npc(npc),
        position: away,
        yaw_deg: None,
    }]);
    w.move_player(p, east(away, 300.0));
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Blinking;
    assert!(
        w.run_until(secs(2), |w| matches!(w.npc(npc).ai, AiState::Return { .. })),
        "vacuum guard: it walks home"
    );
    w.instance.player_mut(p).unwrap().abnormal_type = AbnormalType::Normal;
    w.instance.apply(&mut vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(npc),
        amount: 1,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }]);
    assert!(
        w.run_until(secs(2), |w| matches!(
            w.npc(npc).ai,
            AiState::Chase { .. } | AiState::Attack { .. }
        )),
        "vacuum guard: it fights again"
    );
    let lands = landed(&watch(&mut w, secs(5)));
    assert!(lands.is_empty(), "{lands:?}");
}

/// The areas thrown around the monster land one after the other at places shown before; it stands for the
/// first only.
#[test]
fn areas_around_the_monster_land_one_after_the_other() {
    let row = AgreeTurn {
        maximum_trigger_count: 1,
        numbers: AgreeNumbers {
            wait_s: 2.0,
            places: 4,
            radius_cm: 3000.0,
            ..AgreeNumbers::default()
        },
        ..turn(AiAgreeModeAtack::RandomRegionSkill, AREA)
    };
    let (mut w, _, home) = caster(vec![row]);
    w.add_player(1, east(home, 300.0));
    let list = watch(&mut w, secs(20));
    let (shows, lands) = (shown(&list), landed(&list));
    assert_eq!((shows.len(), lands.len()), (4, 4), "{list:?}");
    assert_after(shows[0].0, lands[0].0, secs(1));
    for (index, (at, cast)) in lands.iter().enumerate() {
        let MonsterAim::Place { center, .. } = cast.aim else {
            panic!("{cast:?}");
        };
        assert_eq!(Some(center), shows[index].1, "it lands where it was shown");
        assert!(horizontal(center, home) <= 3000.0);
        assert_eq!(cast.origin, MonsterCastOrigin::Turn);
        if index > 0 {
            assert_after(lands[index - 1].0, *at, Duration::from_millis(2500));
            assert_ne!(Some(center), shows[index - 1].1);
        }
    }
    let between = |from: Duration, to: Duration| {
        list.iter()
            .filter(|(at, d)| *d == Did::Swung && *at > from && *at < to)
            .count()
    };
    assert_eq!(
        between(shows[0].0, lands[0].0),
        0,
        "it stands for the first"
    );
    assert!(between(lands[0].0, lands[3].0) >= 3, "then it fights on");
}

/// A row whose target is too far waits: beyond the row's distance, beyond the skill's range, or outside an
/// area around the monster.
#[test]
fn a_row_waits_until_its_target_is_in_reach() {
    let near = |mode, magic, reach_cm| AgreeTurn {
        numbers: AgreeNumbers {
            reach_cm,
            ..turn(mode, magic).numbers
        },
        ..turn(mode, magic)
    };
    for (row, far_cm) in [
        (near(AiAgreeModeAtack::FlaySkill, SPELL, 1000.0), 1400.0),
        (near(AiAgreeModeAtack::FlaySkill, SPELL, 0.0), 2900.0),
        (near(AiAgreeModeAtack::TargetRegionSkill, AREA, 0.0), 2900.0),
        (near(AiAgreeModeAtack::CenterRegionSkill, AREA, 0.0), 1400.0),
    ] {
        let (mut w, npc, home) = caster(vec![row.clone()]);
        let p = w.add_player(1, east(home, 300.0));
        w.run(secs(1));
        // It cannot follow: it stands stunned to the feet but thinks on.
        let start = w.npc(npc).unit.position;
        w.move_player(p, east(home, far_cm));
        let end = w.elapsed() + secs(3);
        while w.elapsed() < end {
            w.step();
            w.place_npc(npc, start);
            assert_eq!(w.npc(npc).memory.turns.casting, None, "{:?}", row.mode);
        }
        w.move_player(p, east(home, 300.0));
        assert!(
            w.run_until(SCAN + TICK, |w| w.npc(npc).memory.turns.casting.is_some()),
            "{:?}: due since it was too far",
            row.mode
        );
    }
}
