//! The landing of slows, stuns and the other debuffs (Phase 4 Task 38c, `ro_game::magic::debuff`): their
//! chance, whom they cannot touch, the immunity and the reflection, silence and blind, and the steps of a
//! damage over time.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect, MagicId, MagicType4};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::magic::{CastTarget, PendingCast};
use ro_game::random_stream::UnitStreams;
use ro_game::unit::UnitRef;
use ro_protocol::enums::{EMonsterRankTypes, SkillFailedType, SkillMoral};

use crate::harness::{
    CASTING, Cast, EFFECTING, every_skill, flatten, has_violation, on_self, result_of, targeted,
};
use crate::rows::{self, HEALING_SPRING, SPRINT_112, SUPERIOR_IMPACT};

/// The skill of a test.
const SKILL: i32 = 30_900_061;
/// Blind, silence, debuff immunity, debuff reflection, no teleport.
const BLIND: BuffType = BuffType(20);
const SILENCE: BuffType = BuffType(32);
const IMMUNITY: BuffType = BuffType(29);
const REFLECTION: BuffType = BuffType(30);
const NO_TELEPORT: BuffType = BuffType(218);
const FAILED: Option<Option<SkillFailedType>> = Some(Some(SkillFailedType::UnknowFailed));

/// An instant, free skill at an enemy whose rows are `effects`.
fn skill(
    types: (u8, u8),
    success: i32,
    effects: Vec<MagicEffect>,
) -> (MagicBase, Vec<MagicEffect>) {
    let moral = SkillMoral::MoralEnemy;
    let page = rows::PALADIN_PAGE;
    let base = rows::base(
        SKILL, page, 0, 0, 0, 0.0, 0.0, 25.0, moral, types, success, 9,
    );
    (base, effects)
}

/// A type-4 row of [`SKILL`] with `edit`.
fn row(kind: BuffType, seconds: u32, edit: impl FnOnce(&mut MagicType4)) -> MagicEffect {
    let MagicEffect::Buff(mut row) = rows::buff(SKILL, kind.0, 100, seconds) else {
        unreachable!()
    };
    edit(&mut row);
    MagicEffect::Buff(row)
}

fn slow(percent: i32) -> MagicEffect {
    row(BuffType::SLOW, 5, |r| r.movement_speed_percent = percent)
}

fn hit() -> MagicEffect {
    rows::vital(SKILL, 1, -10, 0, 0, 0, 0)
}

/// The kinds of the buffs a cast of [`SKILL`] at the monster lands now, and its result.
fn at_monster(c: &Cast) -> (Vec<BuffType>, Option<Option<SkillFailedType>>) {
    let effects = c.judge(&targeted(CASTING, SKILL, c.w.monster_actor()));
    (landed(&effects, UnitRef::Npc(c.w.npc)), result_of(&effects))
}

/// The kinds `effects` put on `unit`.
fn landed(effects: &[Effect], unit: UnitRef) -> Vec<BuffType> {
    flatten(effects)
        .into_iter()
        .filter_map(|e| match e {
            Effect::ApplyBuff { to, buff } if to == unit => Some(buff.kind),
            _ => None,
        })
        .collect()
}

/// Of `CASTS` casts of `skill`, each from its own seed, how many put `kind` on the monster; every one deals
/// its damage.
fn share(skill: (MagicBase, Vec<MagicEffect>), kind: BuffType) -> usize {
    let mut c = Cast::new(vec![skill], 1_000_000);
    (0..CASTS)
        .filter(|seed| {
            c.player_mut().unit.streams = UnitStreams::seeded(*seed);
            let effects = c.judge(&targeted(CASTING, SKILL, c.w.monster_actor()));
            let damaged = flatten(&effects)
                .iter()
                .any(|e| matches!(e, Effect::Damage { .. }));
            assert!(
                damaged,
                "seed {seed}: the damage does not depend on the chance"
            );
            landed(&effects, UnitRef::Npc(c.w.npc)).contains(&kind)
        })
        .count()
}
/// The casts of [`share`]: seeds 0 to 1999, so a count is always the same.
const CASTS: u32 = 2000;

/// `Ice Ball` slows in 5 of 100 casts, `Freezing Shock` in 30, `Lightning Shock` stuns in 30 (a stun row no
/// effect type names); a rate of 100 always lands, and 0 is no chance (the official `Snowball Explosion`).
/// The bounds are four standard deviations of the binomial distribution.
#[test]
fn a_slow_and_a_stun_land_as_often_as_the_rate_of_their_skill_says() {
    let stun = || row(BuffType::STUN, 3, |_| {});
    for (rate, low, high) in [
        (5, 61, 139),
        (30, 518, 682),
        (100, 2000, 2000),
        (0, 2000, 2000),
    ] {
        let slowed = share(skill((3, 4), rate, vec![hit(), slow(50)]), BuffType::SLOW);
        assert!((low..=high).contains(&slowed), "slow {rate}: {slowed}");
        let stunned = share(skill((3, 0), rate, vec![hit(), stun()]), BuffType::STUN);
        assert!((low..=high).contains(&stunned), "stun {rate}: {stunned}");
    }
}

/// A buff of the caster never rolls, whatever its rate says (`Hunter's Insight` holds 0, others 100).
#[test]
fn a_buff_has_no_chance() {
    let (mut base, effects) = skill(
        (4, 0),
        5,
        vec![row(BuffType::DEFENCE, 60, |r| r.defense = 50)],
    );
    base.target = SkillMoral::MoralSelf;
    let mut c = Cast::new(vec![(base, effects)], 20_000);
    for seed in 0..100 {
        c.player_mut().unit.streams = UnitStreams::seeded(seed);
        let effects = c.judge(&on_self(CASTING, SKILL));
        assert_eq!(
            landed(&effects, UnitRef::Player(c.p)),
            [BuffType::DEFENCE],
            "seed {seed}"
        );
    }
}

/// `Curse` and `Great Cause`: "Doesn't work on bosses"; the other debuffs do.
#[test]
fn a_lower_maximum_hp_spares_a_boss() {
    let curse = || row(BuffType::MAX_HEALTH, 90, |r| r.maximum_health_percent = 75);
    let boss = EMonsterRankTypes::BossMonster as i32;
    let one =
        |rank, effect| at_monster(&Cast::ranked(vec![skill((4, 0), 100, vec![effect])], rank));
    assert_eq!(one(0, curse()), (vec![BuffType::MAX_HEALTH], Some(None)));
    assert_eq!(one(boss, curse()), (vec![], FAILED));
    let torture = row(BuffType::DEFENCE, 90, |r| r.defense_percent = 70);
    assert_eq!(one(boss, torture).0, [BuffType::DEFENCE]);
}

/// Blind, the pin of `Skewer` and the teleport block are for players; the damage of their skill stays.
#[test]
fn blind_pin_and_teleport_block_spare_monsters() {
    let one = |effect| {
        at_monster(&Cast::new(
            vec![skill((3, 4), 100, vec![hit(), effect])],
            20_000,
        ))
    };
    for effect in [row(BLIND, 2, |_| {}), slow(1), row(NO_TELEPORT, 5, |_| {})] {
        assert_eq!(one(effect), (vec![], Some(None)));
    }
    assert_eq!(one(slow(50)).0, [BuffType::SLOW], "vacuum guard");
}

/// A buff of `kind` on `unit` for `lasts` from now.
fn holding(c: &Cast, kind: BuffType, lasts: Duration) -> Buff {
    Buff {
        magic: MagicId(1),
        kind,
        ends_at: c.w.clock_now() + lasts,
        caster: UnitRef::Npc(c.w.npc),
        applied: AppliedAmounts::default(),
        debuff: true,
        speed_percent: 100,
    }
}

/// The effects of the monster's cast of [`SKILL`] at the caster of the tests.
fn monster_casts(c: &Cast) -> Vec<Effect> {
    let pending = PendingCast {
        caster: UnitRef::Npc(c.w.npc),
        magic: MagicId(SKILL),
        target: CastTarget::Unit(UnitRef::Player(c.p)),
        item_slot: None,
    };
    ro_game::magic::on_pending(&c.w.instance.view(), &pending, c.w.clock_now())
}

/// `Zealot`: "Protects the selected party member from having debuffs"; `Reflective Shield`: "reflects debuff
/// to the attacker". The damage of the skill lands either way.
// covers-skill: buff-29 buff-30
#[test]
fn a_debuff_is_kept_off_or_sent_back() {
    let me = |c: &Cast| UnitRef::Player(c.p);
    let of = |held: Option<BuffType>| {
        let mut c = Cast::new(vec![skill((3, 4), 100, vec![hit(), slow(50)])], 20_000);
        if let Some(kind) = held {
            let buff = holding(&c, kind, Duration::from_secs(10));
            c.player_mut().unit.buffs.apply(buff);
        }
        let effects = monster_casts(&c);
        assert!(
            flatten(&effects)
                .iter()
                .any(|e| matches!(e, Effect::Damage { to, .. } if *to == me(&c))),
            "{held:?}: the damage lands"
        );
        (
            landed(&effects, me(&c)),
            landed(&effects, UnitRef::Npc(c.w.npc)),
        )
    };
    assert_eq!(of(None), (vec![BuffType::SLOW], vec![]), "vacuum guard");
    assert_eq!(of(Some(IMMUNITY)), (vec![], vec![]));
    assert_eq!(of(Some(REFLECTION)), (vec![], vec![BuffType::SLOW]));
}

/// `Kaleb's Silence`: "not let him to use any melee skill for 5 seconds. Doesn't affect spells."
// covers-skill: buff-32
#[test]
fn a_silenced_player_uses_no_weapon_skill_but_its_spells() {
    let mut c = Cast::new(every_skill(), 20_000);
    let melee = targeted(CASTING, SUPERIOR_IMPACT, c.w.monster_actor());
    let ready = c.judge(&melee);
    assert_eq!(result_of(&ready), Some(None), "vacuum guard");
    let silence = holding(&c, SILENCE, Duration::from_secs(5));
    c.player_mut().unit.buffs.apply(silence);
    let refused = c.judge(&melee);
    assert_eq!(result_of(&refused), FAILED);
    assert!(!has_violation(&refused));
    assert_eq!(
        result_of(&c.judge(&on_self(CASTING, SPRINT_112))),
        Some(None)
    );

    // The silence of the same pass, before a landing that compute judged without it.
    let mut c = Cast::new(every_skill(), 20_000);
    let silence = holding(&c, SILENCE, Duration::from_secs(5));
    let mut pass = vec![Effect::ApplyBuff {
        to: UnitRef::Player(c.p),
        buff: silence,
    }];
    pass.extend(ready);
    c.w.apply(pass);
    assert_eq!((c.monster_hp(), c.unit().mana), (20_000, 3336));
}

/// `Blinding`: "makes the enemies blind for 2 sec and interrupt their skills"; patch 14.0.0: not again for
/// 15 s.
// covers-skill: buff-20
#[test]
fn a_blind_interrupts_the_cast_and_does_not_come_again_for_15_s() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    let blind = |c: &mut Cast| {
        let effect = Effect::ApplyBuff {
            to: UnitRef::Player(c.p),
            buff: holding(c, BLIND, Duration::from_secs(2)),
        };
        c.w.apply(vec![effect]);
        c.unit().buffs.get(BLIND).is_some()
    };
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_some(), "vacuum guard: opened");
    assert!(blind(&mut c));
    c.wait(Duration::from_millis(1450));
    let landing = c.judge(&on_self(EFFECTING, HEALING_SPRING));
    assert_eq!(result_of(&landing), FAILED);
    assert!(!has_violation(&landing));
    c.send(on_self(EFFECTING, HEALING_SPRING));
    assert_eq!((c.unit().health, c.unit().mana), (2000, 3336));
    c.wait(Duration::from_secs(10));
    assert!(c.unit().buffs.get(BLIND).is_none(), "vacuum guard: over");
    assert!(!blind(&mut c), "11.5 s after the first");
    c.wait(Duration::from_secs(4));
    assert!(blind(&mut c), "15.5 s after the first");
}

/// K281: a blinded player casts nothing until the blind ends, refused as a stunned caster is (no violation,
/// nothing taken); once it is over the same cast opens. K282: a potion is still drunk while blinded.
// covers-skill: buff-20
#[test]
fn a_blinded_player_casts_nothing_until_the_blind_ends() {
    let mut c = Cast::new(every_skill(), 20_000);
    c.player_mut().unit.health = 2000;
    let effect = Effect::ApplyBuff {
        to: UnitRef::Player(c.p),
        buff: holding(&c, BLIND, Duration::from_secs(2)),
    };
    c.w.apply(vec![effect]);
    assert!(c.unit().buffs.get(BLIND).is_some(), "vacuum guard: blinded");
    let open = c.judge(&on_self(CASTING, HEALING_SPRING));
    assert_eq!(result_of(&open), FAILED);
    assert!(!has_violation(&open));
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(c.unit().combat.open_cast.is_none(), "not opened");
    assert_eq!(c.unit().mana, 3336, "nothing taken");
    c.give(0, rows::HEALTH_POTION_ITEM, 10, 9_000_001);
    c.send(on_self(CASTING, rows::GREAT_HEALTH_POTION));
    assert_eq!(c.unit().health, 2800, "the potion works while blinded");
    assert_eq!(c.count(rows::HEALTH_POTION_ITEM), 9);
    c.wait(Duration::from_millis(2100));
    assert!(c.unit().buffs.get(BLIND).is_none(), "vacuum guard: over");
    c.send(on_self(CASTING, HEALING_SPRING));
    assert!(
        c.unit().combat.open_cast.is_some(),
        "the cast opens after the blind"
    );
}

/// The monster's HP lost after each wait of `at` (ms after the hit), for a damage over time.
fn lost(over_time: i32, seconds: u32, element: i32, at: &[u64]) -> Vec<i32> {
    const HP: i32 = 1_000_000;
    let effect = rows::vital(SKILL, 1, 0, over_time, 0, seconds, element);
    let mut c = Cast::new(vec![skill((3, 0), 100, vec![effect])], HP);
    let key = c.w.npc;
    c.w.instance.npc_mut(key).unwrap().unit.next_regen_at = None;
    c.send(targeted(CASTING, SKILL, c.w.monster_actor()));
    let mut waited = 0;
    at.iter()
        .map(|ms| {
            c.wait(Duration::from_millis(ms - waited));
            waited = *ms;
            HP - c.monster_hp()
        })
        .collect()
}

/// The first step comes 0.3 to 0.7 s after the hit (official recording of 2026-12-22), the next every 2 s:
/// 3 s hold two steps, 20 s ten. A bleeding (element 4) takes what its text says: `Havoc` "500 damages over
/// 20 seconds".
#[test]
fn a_damage_over_time_steps_first_after_half_a_second() {
    let bleeding = lost(-500, 20, 4, &[400, 500, 2400, 2500, 18_400, 18_500, 30_000]);
    assert_eq!(bleeding, [0, 50, 50, 100, 450, 500, 500]);
    let short = lost(-1000, 3, 4, &[400, 500, 2400, 2500, 10_000]);
    assert_eq!(short, [0, 500, 500, 1000, 1000], "never the whole at once");
}

/// `Havoc` of the second job holds direct type 2 with the text and the amount of its twin of type 1: HP.
/// `Squid` restores "200 MP every 2s for 10s".
// covers-skill: mana-over-time
#[test]
fn the_over_time_part_of_a_direct_type_2_row() {
    const HP: i32 = 1_000_000;
    let havoc = rows::vital(SKILL, 2, 0, -500, 0, 20, 4);
    let mut c = Cast::new(vec![skill((3, 0), 100, vec![havoc])], HP);
    let key = c.w.npc;
    c.w.instance.npc_mut(key).unwrap().unit.next_regen_at = None;
    c.send(targeted(CASTING, SKILL, c.w.monster_actor()));
    c.wait(Duration::from_secs(20));
    assert_eq!(HP - c.monster_hp(), 500);

    let (mut base, effects) = skill((3, 0), 100, vec![rows::vital(SKILL, 2, 0, 1000, 0, 10, 0)]);
    base.target = SkillMoral::MoralSelf;
    let mut c = Cast::new(vec![(base, effects)], HP);
    let unit = &mut c.player_mut().unit;
    unit.mana = 100;
    unit.next_regen_at = None;
    c.send(on_self(CASTING, SKILL));
    let mut mana = Vec::new();
    for _ in 0..6 {
        mana.push(c.unit().mana);
        c.wait(Duration::from_secs(2));
    }
    assert_eq!(mana, [100, 300, 500, 700, 900, 1100]);
    assert!(c.unit().combat.over_time.is_empty());
}
