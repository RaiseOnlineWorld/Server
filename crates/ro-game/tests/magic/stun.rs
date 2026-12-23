//! Official patch 17.0.0, row 15: "You can no longer use skills while your character is locked. If
//! your character becomes locked during a skill animation, the skill will fail." A lock is a stun
//! (`BuffType` 47) or a freeze (22). The failed cast costs neither MP nor cooldown nor an item, and
//! the client's landing request is answered with s2c 0x20, without a violation.

use std::time::Duration;

use ro_content::MagicId;
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_protocol::enums::SkillFailedType;

use crate::arrows::{CAST_TIME, archer, release};
use crate::harness::{
    CASTING, Cast, EFFECTING, every_skill, has_violation, on_self, result_of, targeted,
};
use crate::rows::{ARROW_ITEM, HEALING_SPRING, SPRINT_112};

const MS: fn(u64) -> Duration = Duration::from_millis;
/// A refusal without a reason, as every captured one.
const FAILED: Option<Option<SkillFailedType>> = Some(Some(SkillFailedType::UnknowFailed));
/// The cast time of `Healing Spring` (`CastTime` 15) but for the tick of the landing request.
const SPRING_CAST: Duration = Duration::from_millis(1450);
/// The arrow skill of the tests.
const SHOT: i32 = 30_900_021;

/// A debuff of `kind` on the caster that lasts `lasts` from now.
fn debuff(c: &Cast, kind: BuffType, lasts: Duration) -> Effect {
    Effect::ApplyBuff {
        to: UnitRef::Player(c.p),
        buff: Buff {
            magic: MagicId(1),
            kind,
            ends_at: c.w.clock_now() + lasts,
            caster: UnitRef::Npc(c.w.npc),
            applied: AppliedAmounts::default(),
            debuff: true,
            speed_percent: 50,
        },
    }
}

/// Opens `Healing Spring` on a wounded caster, puts `kind` on it for 500 ms in the middle of the
/// cast, waits the rest and returns the caster when its landing request is due.
fn spring_with(kind: BuffType) -> Cast {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some(), "vacuum guard: opened");
    c.wait(MS(400));
    let effect = debuff(&c, kind, MS(500));
    c.w.apply(vec![effect]);
    assert!(c.unit().buffs.get(kind).is_some(), "vacuum guard: it holds");
    c.wait(SPRING_CAST - MS(400));
    assert!(c.unit().buffs.get(kind).is_none(), "vacuum guard: it ended");
    assert!(!c.unit().is_frozen(c.w.clock_now()));
    c
}

#[test]
fn a_lock_during_the_cast_fails_it_even_when_the_lock_is_over() {
    for kind in [BuffType::STUN, BuffType::FREEZE] {
        let mut c = spring_with(kind);
        let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
        assert_eq!(result_of(&effects), FAILED, "{kind:?}");
        assert!(!has_violation(&effects), "{kind:?}: the client may ask");
        c.send(on_self(EFFECTING, HEALING_SPRING));
        assert_eq!(
            (c.unit().health, c.unit().mana),
            (2000, 3336),
            "{kind:?}: nothing healed, no MP taken"
        );
        assert!(
            c.unit().combat.cooldowns.is_empty(),
            "{kind:?}: no cooldown"
        );
        assert!(c.unit().combat.open_cast.is_none(), "{kind:?}: closed");
        // The next cast is a new one.
        c.send(on_self(CASTING, HEALING_SPRING));
        c.wait(SPRING_CAST);
        c.send(on_self(EFFECTING, HEALING_SPRING));
        assert_eq!(c.unit().health, 3000, "{kind:?}: the next cast lands");
    }
}

/// A slow changes the speed only: the cast lands.
#[test]
fn a_slow_during_the_cast_does_not_fail_it() {
    let mut c = spring_with(BuffType::SLOW);
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!((c.unit().health, c.unit().mana), (3000, 3336 - 90));
}

/// The lock lands in the pass that also applies the open, or the landing, both judged before it.
#[test]
fn a_lock_of_the_same_pass_fails_the_cast_too() {
    // Before the open.
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    let mut pass = vec![debuff(&c, BuffType::STUN, MS(500))];
    pass.extend(c.judge(&on_self(CASTING, HEALING_SPRING)));
    c.w.apply(pass);
    assert!(c.unit().combat.open_cast.is_some(), "vacuum guard: opened");
    c.wait(SPRING_CAST);
    assert!(!c.unit().is_frozen(c.w.clock_now()), "vacuum guard: over");
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!((c.unit().health, c.unit().mana), (2000, 3336));

    // Before the landing.
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(SPRING_CAST);
    let landing = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        result_of(&landing),
        Some(None),
        "vacuum guard: it would land"
    );
    let mut pass = vec![debuff(&c, BuffType::STUN, MS(500))];
    pass.extend(landing);
    c.w.apply(pass);
    assert_eq!((c.unit().health, c.unit().mana), (2000, 3336));
    assert!(c.unit().combat.open_cast.is_none());
}

/// A shot: the arrow does not leave the bow and stays in the bag.
#[test]
fn a_lock_while_the_bow_is_drawn_fails_the_shot() {
    let mut c = archer(SHOT, 1, 100, 20_000);
    let monster = c.w.monster_actor();
    let mana = c.unit().mana;
    c.send(targeted(CASTING, SHOT, monster));
    assert!(c.unit().combat.open_cast.is_some(), "vacuum guard: opened");
    let effect = debuff(&c, BuffType::STUN, MS(500));
    c.w.apply(vec![effect]);
    c.wait(CAST_TIME);
    assert!(!c.unit().is_frozen(c.w.clock_now()), "vacuum guard: over");
    release(&mut c, SHOT, Some(monster));
    c.wait(MS(500));
    assert_eq!(c.monster_hp(), 20_000, "no arrow lands");
    assert_eq!((c.count(ARROW_ITEM), c.unit().mana), (10, mana));
    // Vacuum guard: the next shot is paid and hits.
    c.send(targeted(CASTING, SHOT, monster));
    c.wait(CAST_TIME);
    release(&mut c, SHOT, Some(monster));
    assert_eq!(c.count(ARROW_ITEM), 9);
    assert!(c.unit().mana < mana);
}

/// No skill starts under a lock: an instant one lands nothing, a cast bar does not open.
#[test]
fn no_skill_starts_while_the_caster_is_locked() {
    for kind in [BuffType::STUN, BuffType::FREEZE] {
        let mut c = Cast::new(every_skill(), 20_000);
        let effect = debuff(&c, kind, Duration::from_secs(3));
        c.w.apply(vec![effect]);
        for skill in [SPRINT_112, HEALING_SPRING] {
            let effects = c.judge(&on_self(CASTING, skill));
            assert_eq!(result_of(&effects), FAILED, "{kind:?} {skill}");
            assert!(!has_violation(&effects), "{kind:?} {skill}");
            c.send(on_self(CASTING, skill));
            assert_eq!(c.unit().mana, 3336, "{kind:?} {skill}");
            assert!(c.unit().combat.open_cast.is_none(), "{kind:?} {skill}");
            assert!(c.unit().combat.cooldowns.is_empty(), "{kind:?} {skill}");
        }
    }
}
