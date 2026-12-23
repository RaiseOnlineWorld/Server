//! What a hit that does nothing leaves behind (review of batch 4-C, M-1, M-2) and two casts of one tick
//! (I-1, M-3): `Invincible`, `Meditate` and `Last Bastion` take the damage away, and with it the leech, the
//! drain and the MP burn of the same hit, but not its stun.

use ro_content::{MagicEffect, MagicId};
use ro_game::combat::damage::SideEffects;
use ro_game::combat::{DamageOutcome, HitBand};
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_protocol::TcpMessage;
use ro_protocol::enums::{ReplicationType, SkillMoral};

use crate::class_buffs::{STRIKE, cast_at, strike};
use crate::harness::{CASTER, CASTING, Types, on_self, targeted};
use crate::mage_priest::{buff_row, free, holds, put, vital};
use crate::rows::Skill;

/// The kinds of `Invincible`, `Meditate` and `Last Bastion`; 0: none.
const IMMORTAL: i32 = 180;
const MEDITATE: i32 = 210;
const ABSORB_HIT: i32 = 248;
/// The skill of a test, and the self buff cast beside it.
const SKILL: i32 = 30_900_320;
const OWN: i32 = 30_900_321;

/// The world of `skills` with an enemy player of 1,000,000 HP that holds `kind`.
fn facing(skills: Vec<Skill>, kind: i32) -> (Types, ro_game::unit::PlayerId) {
    let mut t = Types::new(skills, None);
    let enemy = t.enemy(9, 400.0);
    let unit = &mut t.player_mut(enemy).unit;
    (unit.max_health, unit.health) = (1_000_000, 1_000_000);
    let p = t.p;
    t.player_mut(p).unit.health = 1000;
    if kind != 0 {
        put(&mut t, UnitRef::Player(enemy), OWN, kind);
    }
    (t, enemy)
}

/// The drain of a weapon and the MP burn come with the damage: a hit that does nothing gives and takes
/// nothing.
#[test]
fn a_hit_that_does_nothing_pays_nobody() {
    for kind in [0, IMMORTAL, MEDITATE, ABSORB_HIT] {
        let (mut t, enemy) = facing(Vec::new(), kind);
        let p = t.p;
        t.player_mut(p).unit.mana = 1000;
        t.player_mut(enemy).unit.mana = 1000;
        let mut side = SideEffects {
            mana_burn: Some(100),
            ..SideEffects::default()
        };
        side.leech.attacker_heal = 50;
        side.leech.attacker_mana = 30;
        side.leech.target_mana = -20;
        t.w.apply(vec![Effect::SkillHit {
            attacker: UnitRef::Player(p),
            target: UnitRef::Player(enemy),
            magic: MagicId(SKILL),
            outcome: DamageOutcome {
                damage: 300,
                band: Some(HitBand::Normal),
                refusal: None,
                drains: Default::default(),
                side,
                mage_magic: false,
            },
            arrow: false,
        }]);
        let state = (
            t.me().health,
            t.me().mana,
            t.player(enemy).unit.mana,
            t.player(enemy).unit.health < 1_000_000,
        );
        let expected = if kind == 0 {
            (1050, 1030, 880, true)
        } else {
            (1000, 1000, 1000, false)
        };
        assert_eq!(state, expected, "kind {kind}");
    }
}

/// A drain spell (direct type 8) heals its caster by the damage: none without damage.
#[test]
fn a_drain_that_does_nothing_heals_nobody() {
    for kind in [0, IMMORTAL, MEDITATE, ABSORB_HIT] {
        let drain = (
            free(SKILL, 0, SkillMoral::MoralEnemy, (3, 0), 100),
            vec![vital(SKILL, 8, -977, 0, 0)],
        );
        let (mut t, enemy) = facing(vec![drain], kind);
        cast_at(&mut t, SKILL, enemy);
        let hurt = t.player(enemy).unit.health < 1_000_000;
        assert_eq!(hurt, kind == 0, "kind {kind}: the damage");
        assert_eq!(t.me().health > 1000, kind == 0, "kind {kind}: the heal");
    }
}

/// The stun of a hit, named by the skill or not, lands also when the damage does nothing (`guessed (HDKO)`:
/// a type-4 row lands on its own).
#[test]
fn a_hit_that_does_nothing_still_stuns() {
    let spell = |types, damage: MagicEffect| -> Skill {
        let stun = buff_row(SKILL, 47, |r| r.duration_seconds = 3);
        (
            free(SKILL, 0, SkillMoral::MoralEnemy, types, 100),
            vec![damage, stun],
        )
    };
    let mut blow = strike(SKILL, 100, 0);
    blow.1.push(buff_row(SKILL, 47, |r| r.duration_seconds = 3));
    let once = || vital(SKILL, 1, -5000, 0, 0);
    let over_time = vital(SKILL, 1, 0, -19_600, 20);
    for (name, skill) in [
        ("weapon", blow),
        ("hidden", spell((3, 0), once())),
        ("named", spell((3, 4), once())),
        ("over time", spell((3, 0), over_time)),
    ] {
        for kind in [0, IMMORTAL, MEDITATE, ABSORB_HIT] {
            let (mut t, enemy) = facing(vec![skill.clone()], kind);
            assert!(!t.player(enemy).unit.is_frozen(t.now()), "set-up");
            cast_at(&mut t, SKILL, enemy);
            let unit = &t.player(enemy).unit;
            assert!(unit.is_frozen(t.now()), "{name}, kind {kind}");
            if name != "over time" {
                assert_eq!(unit.health < 1_000_000, kind == 0, "{name}, kind {kind}");
            }
        }
    }
}

/// A skill sent with `Meditate` in one tick was judged before it landed: it is refused at apply, and costs
/// nothing.
#[test]
fn a_skill_of_the_tick_that_starts_meditate_is_refused() {
    let meditate: Skill = (
        free(OWN, 0, SkillMoral::MoralSelf, (4, 0), 100),
        vec![buff_row(OWN, MEDITATE, |r| {
            r.duration_seconds = 5;
            r.movement_speed_percent = 1;
        })],
    );
    for first in [true, false] {
        let mut t = Types::new(vec![meditate.clone(), strike(STRIKE, 100, 50)], None);
        let (me, monster) = (UnitRef::Player(t.p), t.monster());
        let (mana, health) = (t.me().mana, t.unit(monster).health);
        let actor = t.w.monster_actor();
        let mut casts = [
            on_self(CASTING, OWN),
            targeted(CASTING, STRIKE, actor, ReplicationType::AiRep),
        ];
        if !first {
            casts.reverse();
        }
        for cast in casts {
            t.w.send(CASTER, TcpMessage::SkillCast(cast));
        }
        t.w.step();
        assert!(holds(&t, me, MEDITATE), "set-up");
        assert_eq!(t.unit(monster).health < health, !first, "{first}");
        assert_eq!(t.me().mana, mana - if first { 0 } else { 50 }, "{first}");
    }
}

/// `Fresh Mind` takes the cooldown off one skill: of three casts in one tick the first lands without a
/// cooldown, the others are refused before their MP is taken.
#[test]
fn fresh_mind_frees_one_cast_of_a_tick() {
    const FRESH: i32 = 23;
    let mut heal = free(SKILL, 100, SkillMoral::MoralSelf, (3, 0), 100);
    heal.cooldown = std::time::Duration::from_secs(60);
    let mut t = Types::new(vec![(heal, vec![vital(SKILL, 1, 100, 0, 0)])], None);
    let (me, p) = (UnitRef::Player(t.p), t.p);
    t.player_mut(p).unit.health = 1000;
    let mana = t.me().mana;
    put(&mut t, me, OWN, FRESH);
    for _ in 0..3 {
        t.w.send(CASTER, TcpMessage::SkillCast(on_self(CASTING, SKILL)));
    }
    t.w.step();
    assert_eq!((t.me().health, t.me().mana), (1100, mana - 100), "one cast");
    assert!(!holds(&t, me, FRESH), "spent");
    let until = |t: &Types| t.me().combat.cooldowns.until(MagicId(SKILL), t.now());
    assert_eq!(until(&t), None, "without a cooldown");
    t.cast_self(SKILL);
    assert_eq!(t.me().health, 1200, "the second use of its text");
    assert!(until(&t).is_some());
}
