//! The cast flow (D-11; study S19, S20): the client's phases, the open cast and its timeout, the
//! measured cast time, the charge order of the landing and the refusals of a landing.

use std::time::Duration;

use ro_content::{MagicEffect, MagicId};
use ro_game::effect::Effect;
use ro_protocol::enums::SkillFailedType;

use crate::harness::{
    CASTING, Cast, EFFECTING, every_skill, flatten, has_violation, on_self, result_of, targeted,
};
use crate::rows::{self, HEALING_SPRING, HOLY_SHOCK_II, SPRINT_112, SUPERIOR_IMPACT};

const MS: fn(u64) -> Duration = Duration::from_millis;

/// An instant skill lands on its only request (phase 1): `Superior Impact` damages the monster,
/// costs its `Msp` and stamps its cooldown.
// covers-skill: melee-hit
#[test]
fn instant_skill_lands_on_its_only_request() {
    let mut c = Cast::new(every_skill(), 50_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert!(c.monster_hp() < 50_000, "landed");
    assert_eq!(c.unit().mana, 3336 - 280);
    assert!(c.unit().combat.open_cast.is_none(), "no cast left open");
    let now = c.w.clock_now();
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(SUPERIOR_IMPACT), now)
            .is_some()
    );
}

/// A cast-bar skill opens on phase 1 (nothing charged, nothing landed) and lands on the client's
/// phase 3 (D-11).
#[test]
fn cast_bar_skill_opens_on_phase_1_and_lands_on_the_clients_phase_3() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some());
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (2000, 3336),
        "nothing at the open"
    );
    c.wait(MS(1450));
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_none());
    assert_eq!(c.unit().health, 3000, "+1000 (FirstDamage)");
    assert_eq!(c.unit().mana, 3336 - 90);
}

/// The server never lands a cast by itself: without the client's phase 3 nothing happens, and the
/// open cast closes after its nominal time plus `CastOpenTimeoutExtraMs`.
#[test]
fn server_never_lands_a_cast_by_itself() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(Duration::from_secs(10));
    assert_eq!((c.unit().health, c.unit().mana), (2000, 3336));
    assert!(c.unit().combat.open_cast.is_none(), "timed out");
}

/// A phase-3 request without an open cast is refused and recorded as a violation.
#[test]
fn landing_without_an_open_cast_is_refused_and_recorded() {
    let c = Cast::new(every_skill(), 20_000);
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects));
    // And a phase 3 of an instant skill.
    let effects = c.judge(&on_self(EFFECTING, SPRINT_112));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects));
}

/// A phase-3 request of another skill than the open one is refused (and closes the open cast).
#[test]
fn landing_of_another_skill_than_the_open_one_is_refused() {
    let mut c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(1450));
    let effects = c.judge(&targeted(EFFECTING, HOLY_SHOCK_II, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    assert!(has_violation(&effects));
    c.send(targeted(EFFECTING, HOLY_SHOCK_II, monster));
    assert!(c.unit().combat.open_cast.is_none());
    assert_eq!(c.monster_hp(), 20_000);
}

/// Final review A I-3: a content `CastTime` far beyond any real one (1e19 tenths of a second, about
/// 3e10 years) cannot be measured on the clock: its open and its landing are both refused, nothing is
/// charged, and the tick does not panic (`Duration * u32` and `Instant + Duration` overflow).
#[test]
fn a_cast_time_beyond_the_clock_is_refused_at_the_open_and_the_landing() {
    let (mut base, rows) = rows::healing_spring();
    base.cast_time = ro_content::RawCastTime(1.0e19);
    let mut c = Cast::new(vec![(base, rows)], 20_000);
    c.player_mut().unit.health = 2000;
    let effects = c.judge(&on_self(CASTING, HEALING_SPRING));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_none(), "not opened");
    // A landing that finds an open cast of the skill (opened before the row changed) is refused too.
    let now = c.w.clock_now();
    let expires_at = now + Duration::from_secs(60);
    let cast =
        ro_game::magic::OpenCast::of(c.unit(), MagicId(HEALING_SPRING), now, expires_at, 30.0);
    c.player_mut().unit.combat.open_cast = Some(cast);
    c.wait(MS(1450));
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (2000, 3336),
        "nothing landed, nothing charged"
    );
}

/// The tick closes an open cast at its nominal time plus `CastOpenTimeoutExtraMs` (1.5 s + 5 s).
#[test]
fn open_cast_times_out() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(6400));
    assert!(c.unit().combat.open_cast.is_some(), "6.45 s: still open");
    c.wait(MS(100));
    assert!(c.unit().combat.open_cast.is_none(), "6.55 s: closed");
    // A landing after the timeout is a landing without an open cast.
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert!(has_violation(&effects));
}

/// The cast time is measured on the server's clock between the two requests: the official 1.446 s of
/// a `CastTime` 15 skill lands without a record.
#[test]
fn cast_time_is_measured_on_the_server_clock() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(1450));
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(result_of(&effects), Some(None));
    assert!(!has_violation(&effects), "96 % of the nominal time");
}

/// A landing sooner than `CastTimeLenientPercent` (50 %) of the nominal time is logged as a violation
/// and still lands: the unit of `CastTime` is unresolved (study S20).
#[test]
fn early_landing_is_logged_and_still_lands() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(500));
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert!(has_violation(&effects), "0.55 s of 1.5 s");
    assert_eq!(result_of(&effects), Some(None), "still lands");
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(c.unit().health, 3000);
}

/// A caster that stands farther than `CastAnchorToleranceCm` (30 cm) from its anchor fails the
/// landing.
#[test]
fn caster_who_moved_fails_the_landing() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(1450));
    c.player_mut().unit.position.x += 31.0;
    let effects = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(
        (c.unit().health, c.unit().mana),
        (2000, 3336),
        "nothing charged"
    );
    // Vacuum guard: 30 cm is within the tolerance.
    c.wait(MS(6000));
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(1450));
    c.player_mut().unit.position.x += 30.0;
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(c.unit().health, 3000);
}

/// A refused cast charges nothing at either phase.
#[test]
fn refused_cast_charges_nothing_at_either_phase() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    c.player_mut().unit.mana = 50;
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(
        c.unit().combat.open_cast.is_none(),
        "too little MP: no open"
    );
    assert_eq!(c.unit().mana, 50);
    c.player_mut().unit.mana = 3336;
    c.send(on_self(CASTING, HEALING_SPRING));
    c.wait(MS(1450));
    c.player_mut().unit.mana = 89;
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!((c.unit().health, c.unit().mana), (2000, 89));
    let now = c.w.clock_now();
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(HEALING_SPRING), now)
            .is_none()
    );
}

/// The cooldown is stamped at the landing, never at the request: `Holy Shock II` (5.4 s) has none
/// after its phase 1 and 4.86 s after its phase 3.
#[test]
fn cooldown_is_stamped_at_the_landing_only() {
    let mut c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, HOLY_SHOCK_II, monster));
    let now = c.w.clock_now();
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(HOLY_SHOCK_II), now)
            .is_none()
    );
    c.wait(MS(1450));
    c.send(targeted(EFFECTING, HOLY_SHOCK_II, monster));
    let landed = c.w.clock_now();
    let until = c
        .unit()
        .combat
        .cooldowns
        .until(MagicId(HOLY_SHOCK_II), landed)
        .unwrap();
    let left = until - landed;
    assert!(left > MS(4850) && left <= MS(4860), "{left:?}");
}

/// A first effect that refuses stops the landing before the cooldown, the item and the second
/// effect; the MP stays spent. The first row here leaves the domain of its arithmetic (a drain of
/// `i32::MAX` percent of the caster's HP, direct type 9): since the E2E-A fix round a potion is no
/// longer refused at full HP, so that is the refusal left to a planned first effect. The second
/// effect is a weapon row (type 1): the damage core keys off `Type1` (3), so it deals nothing, but
/// its hit effect shows that it ran.
#[test]
fn first_effect_refusal_stops_before_cooldown_item_and_second_effect() {
    let world = |first: ro_content::MagicEffect| {
        let (mut base, _) = rows::great_health_potion();
        base.second_effect_type = 1;
        base.mana_cost = 5;
        let second = rows::melee(
            rows::GREAT_HEALTH_POTION,
            1,
            100,
            100,
            ro_content::PerClass {
                warriors: 100,
                rogues: 100,
                mages: 100,
                priests: 100,
                kurians: 100,
            },
        );
        let mut c = Cast::new(vec![(base, vec![first, second])], 20_000);
        c.give(0, rows::HEALTH_POTION_ITEM, 5, 9_000_001);
        c.player_mut().unit.mana = 1000;
        c
    };
    let kinds = |effects: Vec<Effect>| -> Vec<&'static str> {
        crate::harness::labels(&effects, &|e| match e {
            Effect::Heal { .. } => Some("heal"),
            Effect::StartCooldown { .. } => Some("cooldown"),
            Effect::SkillHit { .. } => Some("second"),
            Effect::CastResult { refusal: None, .. } => Some("0x20 ok"),
            Effect::CastResult { .. } => Some("0x20 refused"),
            _ => None,
        })
    };
    let mut c = world(rows::vital(
        rows::GREAT_HEALTH_POTION,
        9,
        i32::MAX,
        0,
        0,
        0,
        0,
    ));
    assert_eq!(
        kinds(c.judge(&on_self(CASTING, rows::GREAT_HEALTH_POTION))),
        ["0x20 refused"]
    );
    c.send(on_self(CASTING, rows::GREAT_HEALTH_POTION));
    let now = c.w.clock_now();
    assert_eq!(c.unit().mana, 995, "the MP stays spent");
    assert_eq!(c.count(rows::HEALTH_POTION_ITEM), 5, "no item");
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(rows::GREAT_HEALTH_POTION), now)
            .is_none()
    );
    // Vacuum guard: the potion's own row lands, then the cooldown, the second effect, the item.
    let mut c = world(rows::vital(rows::GREAT_HEALTH_POTION, 111, 800, 0, 0, 0, 0));
    c.player_mut().unit.health = 4000;
    assert_eq!(
        kinds(c.judge(&on_self(CASTING, rows::GREAT_HEALTH_POTION))),
        ["heal", "cooldown", "second", "item", "0x20 ok"]
    );
    c.send(on_self(CASTING, rows::GREAT_HEALTH_POTION));
    assert_eq!(c.count(rows::HEALTH_POTION_ITEM), 4);
}

/// A skill that names a first effect whose row is missing is refused before any charge.
#[test]
fn skill_without_its_effect_row_is_refused_before_any_charge() {
    let (base, _) = rows::superior_impact();
    let mut c = Cast::new(vec![(base, Vec::new())], 20_000);
    let monster = c.w.monster_actor();
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(c.unit().mana, 3336);
}

/// A missed weapon skill still costs its MP and its cooldown (`guessed (HDKO)`).
#[test]
fn resisted_or_missed_cast_still_costs_mp_item_and_cooldown() {
    let (base, mut effects) = rows::superior_impact();
    if let Some(MagicEffect::Melee(row)) = effects.first_mut() {
        row.hit_rate = -1; // `Hitrate < RandRange(0, 100)` always: every roll misses
    }
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    let monster = c.w.monster_actor();
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    let now = c.w.clock_now();
    assert_eq!(c.monster_hp(), 20_000, "missed");
    assert_eq!(c.unit().mana, 3336 - 280);
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(SUPERIOR_IMPACT), now)
            .is_some()
    );
}

/// The result s2c 0x20 follows the effect records; a weapon skill's own MP record follows the
/// result (K12), a buff's precedes the effects (`Sprint`).
#[test]
fn result_record_follows_the_effect_records() {
    let c = Cast::new(every_skill(), 20_000);
    let monster = c.w.monster_actor();
    let order = |effects: Vec<Effect>| -> Vec<&'static str> {
        flatten(&effects)
            .iter()
            .filter_map(|e| match e {
                Effect::AnnounceCast { .. } => Some("0x19"),
                Effect::SendOwnMana { .. } => Some("0x08/0x01"),
                Effect::SkillHit { .. } => Some("hit"),
                Effect::StartCooldown { .. } => Some("cooldown"),
                Effect::ApplyBuff { .. } => Some("buff"),
                Effect::CastResult { .. } => Some("0x20"),
                _ => None,
            })
            .collect()
    };
    assert_eq!(
        order(c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster))),
        ["0x19", "hit", "cooldown", "0x20", "0x08/0x01"]
    );
    assert_eq!(
        order(c.judge(&on_self(CASTING, SPRINT_112))),
        ["0x19", "0x08/0x01", "buff", "cooldown", "0x20"]
    );
}

/// A second effect that refuses is ignored: a weapon skill whose second row is a type-3 direct type
/// that is not built still lands, stamps its cooldown and answers success.
#[test]
fn second_effect_refusal_is_ignored() {
    let (mut base, mut effects) = rows::superior_impact();
    base.second_effect_type = 3;
    effects.push(rows::vital(SUPERIOR_IMPACT, 35, 10, 0, 0, 0, 0));
    let mut c = Cast::new(vec![(base, effects)], 50_000);
    let monster = c.w.monster_actor();
    let effects = c.judge(&targeted(CASTING, SUPERIOR_IMPACT, monster));
    assert_eq!(result_of(&effects), Some(None));
    c.send(targeted(CASTING, SUPERIOR_IMPACT, monster));
    let now = c.w.clock_now();
    assert!(c.monster_hp() < 50_000);
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(SUPERIOR_IMPACT), now)
            .is_some()
    );
}
