//! Critical hits, the passives of the Warrior and Rogue that a kill or low HP starts, `Camouflage` and
//! `Slide` (Phase 4 Task 38c, K224; [`ro_game::magic::critical`], [`ro_game::magic::passive`]). The rows
//! are those of build 2026-12-04, on the caster's page.

use std::time::Duration;

use ro_content::{ItemDef, MagicEffect, MagicId, MagicType9, MagicType18, RawActorLifetime};
use ro_game::effect::Effect;
use ro_game::magic::critical::{Critical, chance_of};
use ro_game::magic::type9::{Stealth, StealthState};
use ro_game::unit::UnitRef;
use ro_protocol::enums::{ReplicationType, SkillFailedType, SkillMoral};

use crate::class_buffs::{PAGE, STRIKE, arm, strike};
use crate::harness::{CASTING, Types, at_point, flatten, on_self, result_of, targeted};
use crate::mage_priest::{buff_row, holds, hurt, put};
use crate::rows::{self, Skill};

const HUNTERS_INSIGHT: i32 = 30_160_982;
const DEADLY_TOUCH: i32 = 30_160_899;
const WHO_IS_NEXT: i32 = 30_161_360;
const ASSASINATION: i32 = 30_161_375;
const WARLORDS_INSTINCT: i32 = 30_159_332;
const CAMOUFLAGE: i32 = 30_160_034;
const SLIDE: i32 = 30_160_988;
const BOW: i32 = 150_000_000;

/// A passive of the caster's page: no effect type, its row found by its number.
fn passive(id: i32, moral: SkillMoral, cooldown_s: f32, row: MagicEffect) -> Skill {
    let base = rows::base(id, PAGE, 1, 0, 0, 0.0, cooldown_s, 0.0, moral, (0, 0), 100);
    (base, vec![row])
}

/// A row of a critical kind: the chance and the percent of the damage.
fn critical_row(id: i32, kind: i32, chance: i32, percent: i32) -> MagicEffect {
    buff_row(id, kind, |r| {
        r.avoid_rate = chance;
        r.hit_rate = percent;
        r.duration_seconds = 10;
    })
}

fn bow() -> ItemDef {
    crate::item_rows::def(BOW, |d| {
        d.item.kind = 70;
        d.item.slot = 2;
    })
}

/// Puts the bow into the caster's left hand.
fn wear_bow(t: &mut Types) {
    let p = t.p;
    let item = crate::item_rows::instance(7_000_001, &bow(), 12_000);
    t.player_mut(p)
        .inventory
        .place(crate::item_rows::equip_at(8), item, false)
        .unwrap();
}

/// The damage the caster's [`STRIKE`] at the monster would deal now (compute, read-only).
fn strike_damage(t: &Types) -> i32 {
    let request = targeted(CASTING, STRIKE, t.w.monster_actor(), ReplicationType::AiRep);
    let hits: Vec<i32> = flatten(&t.judge(&request))
        .into_iter()
        .filter_map(|e| match e {
            Effect::SkillHit { outcome, .. } => Some(outcome.damage),
            _ => None,
        })
        .collect();
    assert_eq!(hits.len(), 1, "one hit");
    assert!(hits[0] > 100, "vacuum guard: {}", hits[0]);
    hits[0]
}

/// `Deadly Touch` 5 % for 150 %, not with a bow; `Hunter's Insight` 40 % for 200 %, on players only, and
/// the higher chance counts alone.
#[test]
fn the_highest_critical_chance_counts_alone() {
    let touch = passive(
        DEADLY_TOUCH,
        SkillMoral::MoralSelf,
        10.2,
        critical_row(DEADLY_TOUCH, 178, 5, 150),
    );
    let insight = passive(
        HUNTERS_INSIGHT,
        SkillMoral::MoralSelf,
        0.0,
        buff_row(HUNTERS_INSIGHT, 177, |r| {
            r.avoid_rate = 40;
            r.hit_rate = 200;
            r.special_amount = 1;
        }),
    );
    let mut t = Types::with_content(vec![touch, insight], None, |b| b.item_def(bow()));
    let me = UnitRef::Player(t.p);
    let content = std::sync::Arc::clone(&t.w.content);
    let of = |t: &Types, on_player| chance_of(t.player(t.p), on_player, &content);
    let touch = Some(Critical {
        chance: 5,
        percent: 150,
    });
    assert_eq!((of(&t, true), of(&t, false)), (touch, touch));
    put(&mut t, me, HUNTERS_INSIGHT, 177);
    let insight = Some(Critical {
        chance: 40,
        percent: 200,
    });
    assert_eq!((of(&t, true), of(&t, false)), (insight, touch));
    wear_bow(&mut t);
    assert_eq!((of(&t, true), of(&t, false)), (insight, None));
}

/// A gear score that gives the whole extra damage of a critical hit (client 17.0.0: 4900 and above).
fn full_gear(t: &mut Types) {
    let p = t.p;
    t.player_mut(p).combat.gear_score = 4900;
}

/// A critical hit deals the row's percent; a chance of 0 changes nothing.
// covers-skill: buff-177
#[test]
fn a_critical_hit_deals_the_percent_of_its_row() {
    let row = |chance| critical_row(WHO_IS_NEXT, 177, chance, 150);
    let with = |chance| {
        let skill = passive(WHO_IS_NEXT, SkillMoral::MoralEnemy, 120.0, row(chance));
        let mut t = Types::new(vec![skill, strike(STRIKE, 200, 0)], None);
        let me = UnitRef::Player(t.p);
        arm(&mut t);
        let plain = strike_damage(&t);
        put(&mut t, me, WHO_IS_NEXT, 177);
        arm(&mut t);
        full_gear(&mut t);
        (plain, strike_damage(&t))
    };
    let (plain, never) = with(0);
    assert_eq!(never, plain);
    let (plain, always) = with(100);
    assert_eq!(always, plain * 150 / 100);
}

/// The extra damage of a critical hit grows with the gear score: half of it below 3500, all of it from 4900
/// (`RO_CritMultByGearScore_BracketTable` of client 17.0.0, read live 2026-12-23).
#[test]
fn the_extra_of_a_critical_hit_follows_the_gear_score() {
    let skill = passive(
        WHO_IS_NEXT,
        SkillMoral::MoralEnemy,
        120.0,
        critical_row(WHO_IS_NEXT, 177, 100, 200),
    );
    let mut t = Types::new(vec![skill, strike(STRIKE, 200, 0)], None);
    let (me, p) = (UnitRef::Player(t.p), t.p);
    arm(&mut t);
    let plain = strike_damage(&t);
    put(&mut t, me, WHO_IS_NEXT, 177);
    arm(&mut t);
    for (gear_score, tenths) in [
        (0, 5),
        (3499, 5),
        (3500, 6),
        (4000, 7),
        (4300, 8),
        (4600, 9),
        (4899, 9),
        (4900, 10),
        (100_511, 10),
    ] {
        t.player_mut(p).combat.gear_score = gear_score;
        // 200 % is an extra of 100 %, of which the bracket gives its tenths.
        assert_eq!(
            strike_damage(&t),
            plain * (10 + tenths) / 10,
            "gear score {gear_score}"
        );
    }
}

/// `Who is next` and `Warlord's Instinct` start with a kill, `Assasination` does not; the wait of a row
/// holds the next start back.
// covers-skill: buff-175
#[test]
fn a_kill_starts_its_passives_once_per_wait() {
    let skills = vec![
        passive(
            WARLORDS_INSTINCT,
            SkillMoral::MoralSelf,
            10.1,
            buff_row(WARLORDS_INSTINCT, 175, |r| {
                r.attack = 110;
                r.duration_seconds = 10;
            }),
        ),
        passive(
            WHO_IS_NEXT,
            SkillMoral::MoralEnemy,
            120.0,
            critical_row(WHO_IS_NEXT, 177, 20, 150),
        ),
        passive(
            ASSASINATION,
            SkillMoral::MoralSelf,
            0.0,
            critical_row(ASSASINATION, 177, 20, 150),
        ),
    ];
    let mut t = Types::new(skills, None);
    let me = UnitRef::Player(t.p);
    let kill = |t: &mut Types, victim: UnitRef| {
        t.w.apply(vec![Effect::Kill {
            unit: victim,
            killer: Some(me),
        }]);
    };
    let monster = t.monster();
    kill(&mut t, monster);
    assert!(holds(&t, me, 175) && holds(&t, me, 177), "started");
    let critical = |t: &Types| {
        t.me()
            .buffs
            .get(ro_game::buff::BuffType(177))
            .map(|b| b.magic)
    };
    assert_eq!(critical(&t), Some(MagicId(WHO_IS_NEXT)));
    assert_eq!(t.me().buffs.terms().attack_percent, 10);
    t.w.run(Duration::from_millis(10_200));
    assert!(!holds(&t, me, 175) && !holds(&t, me, 177), "10 s");
    let enemy = UnitRef::Player(t.enemy(9, 400.0));
    kill(&mut t, enemy);
    assert!(holds(&t, me, 175), "again after 10.1 s");
    assert!(!holds(&t, me, 177), "Who is next waits 120 s");
}

/// "(Passive) … crit chance when HP is 20% or below. Doesn't work on archers".
#[test]
fn assasination_starts_at_twenty_percent_without_a_bow() {
    for (bow_worn, health, started) in [(false, 840, false), (false, 820, true), (true, 820, false)]
    {
        let skill = passive(
            ASSASINATION,
            SkillMoral::MoralSelf,
            0.0,
            critical_row(ASSASINATION, 177, 20, 150),
        );
        let mut t = Types::with_content(vec![skill], None, |b| b.item_def(bow()));
        let (me, monster, p) = (UnitRef::Player(t.p), t.monster(), t.p);
        if bow_worn {
            wear_bow(&mut t);
        }
        // 20 % of 4154 is 830.8. No reduction of the hit: a hit of 1 stays 1 or becomes 0.
        t.player_mut(p).unit.health = health + 10;
        hurt(&mut t, monster, me, 10);
        let left = t.me().health;
        assert_eq!(left * 100 <= 4154 * 20, health == 820, "set-up: {left}");
        assert_eq!(holds(&t, me, 177), started, "{bow_worn} {health}");
    }
}

/// `Camouflage`: the hit that ends it deals 125 %; `Stealth Potion` (100) changes nothing. An archer
/// cannot use it.
// covers-skill: stealth-2
#[test]
fn camouflage_strengthens_the_next_hit_and_is_no_archers() {
    let skill = |vision: i32| -> Skill {
        let base = rows::base(
            CAMOUFLAGE,
            PAGE,
            1,
            150,
            0,
            0.0,
            9.0,
            0.0,
            SkillMoral::MoralSelf,
            (9, 0),
            100,
        );
        let row = MagicType9 {
            magic_id: MagicId(CAMOUFLAGE),
            state_change: 2,
            radius: ro_content::RawDetectionRadius(0),
            vision,
            duration_seconds: 80,
        };
        (base, vec![MagicEffect::Stealth(row)])
    };
    for (vision, percent) in [(125, 125), (100, 100)] {
        let mut t = Types::with_content(vec![skill(vision), strike(STRIKE, 200, 0)], None, |b| {
            b.item_def(bow())
        });
        arm(&mut t);
        let plain = strike_damage(&t);
        t.cast_self(CAMOUFLAGE);
        assert!(t.me().combat.stealth.is_some(), "set-up");
        assert_eq!(strike_damage(&t), plain * percent / 100);
        t.cast_monster(STRIKE);
        assert_eq!(t.me().combat.stealth, None, "the hit ends it");
        assert!(
            strike_damage(&t) < plain * 120 / 100,
            "the next hit is plain"
        );

        t.w.run(Duration::from_secs(10));
        let hide = on_self(CASTING, CAMOUFLAGE);
        assert_eq!(result_of(&t.judge(&hide)), Some(None), "the control");
        wear_bow(&mut t);
        assert_eq!(
            result_of(&t.judge(&hide)),
            Some(Some(SkillFailedType::UnknowFailed))
        );
    }
    // `Vanish` ends by moving and gives nothing.
    let mut t = Types::new(vec![skill(125), strike(STRIKE, 200, 0)], None);
    arm(&mut t);
    let plain = strike_damage(&t);
    let until = t.now() + Duration::from_secs(40);
    let unit = UnitRef::Player(t.p);
    t.w.apply(vec![Effect::Stealth {
        unit,
        stealth: Stealth {
            magic: MagicId(CAMOUFLAGE),
            state: StealthState::UntilMoving,
            until,
        },
    }]);
    assert_eq!(strike_damage(&t), plain);
}

/// `Slide` "rushes forward": 10 m along the facing or toward the named point without an enemy, toward an
/// enemy at most 10 m and never onto it.
// covers-skill: dash
#[test]
fn slide_rushes_forward_with_or_without_a_target() {
    let slide = || -> Skill {
        let base = rows::base(
            SLIDE,
            PAGE,
            1,
            100,
            0,
            0.0,
            60.0,
            10.0,
            SkillMoral::MoralEnemy,
            (18, 0),
            100,
        );
        let row = MagicType18 {
            magic_id: MagicId(SLIDE),
            action_id: 108_675,
            action_type: 5,
            lifetime: RawActorLifetime(0.0),
            radius: ro_content::RawActorRadius(0.0),
        };
        (base, vec![MagicEffect::Actor(row)])
    };
    // The caster stands 3 m east of the monster and looks east.
    let world = |east_cm: f32| {
        let mut t = Types::new(vec![slide()], None);
        let p = t.p;
        let monster = t.w.monster().unit.position;
        let unit = &mut t.player_mut(p).unit;
        unit.position = monster + glam::Vec3::X * east_cm + glam::Vec3::Z * 5.0;
        unit.yaw_deg = 0.0;
        t
    };
    let near = |a: glam::Vec3, b: glam::Vec3| (a - b).length() < 0.1;

    let mut t = world(300.0);
    let from = t.me().position;
    t.cast_self(SLIDE);
    assert!(
        near(t.me().position, from + glam::Vec3::X * 1000.0),
        "facing"
    );
    assert_eq!(t.me().mana, 3336 - 100);

    let mut t = world(300.0);
    let from = t.me().position;
    t.send(at_point(CASTING, SLIDE, from + glam::Vec3::Y * 5000.0));
    assert!(
        near(t.me().position, from + glam::Vec3::Y * 1000.0),
        "a point"
    );

    let mut t = world(300.0);
    let from = t.me().position;
    t.cast_monster(SLIDE);
    assert!(
        near(t.me().position, from - glam::Vec3::X * 200.0),
        "1 m before the enemy: {:?}",
        t.me().position - from
    );

    let mut t = world(1500.0);
    let from = t.me().position;
    t.cast_monster(SLIDE);
    assert!(near(t.me().position, from - glam::Vec3::X * 1000.0), "10 m");
}

/// The real `Slide` of Karus (`dump_ram_MAGIC` 30160988, builds 2026-12-04 and 2026-12-17): page 1086,
/// 75 points, 100 MP, `ReCastTime` 60, `Range` 10, `Moral` 7, `SuccessRate` 0, `ItemGroup` 1,
/// `TargetAction` 1 (a quest skill, open once unlocked: K295); `MAGIC_TYPE18` `skillID` 108675,
/// `skillType` 5.
fn real_slide() -> Skill {
    let mut base = rows::base(
        SLIDE,
        1086,
        75,
        100,
        0,
        0.0,
        60.0,
        10.0,
        SkillMoral::MoralEnemy,
        (18, 0),
        0,
    );
    base.needs_unlock = true;
    base.item_group = ro_content::RawItemGroup(1);
    let row = MagicType18 {
        magic_id: MagicId(SLIDE),
        action_id: 108_675,
        action_type: 5,
        lifetime: RawActorLifetime(0.0),
        radius: ro_content::RawActorRadius(0.0),
    };
    (base, vec![MagicEffect::Actor(row)])
}

/// A dagger (`Kind` 11: `Kind / 10` is `Slide`'s `ItemGroup` 1, gate 7 of the cast chain).
const DAGGER: i32 = 110_010_041;

fn dagger() -> ItemDef {
    crate::item_rows::def(DAGGER, |d| {
        d.item.kind = 11;
        d.item.slot = 1;
    })
}

/// A Bounty Hunter with a dagger in its right hand who unlocked the real `Slide`, `east_cm` east of the
/// monster (5 cm above), facing east.
fn hunter_at(east_cm: f32) -> Types {
    let mut t = Types::with_content(vec![real_slide()], None, |b| b.item_def(dagger()));
    t.as_class_of(1086);
    let p = t.p;
    let worn = crate::item_rows::instance(7_000_006, &dagger(), 12_000);
    t.player_mut(p)
        .inventory
        .place(crate::item_rows::equip_at(6), worn, false)
        .unwrap();
    let monster = t.w.monster().unit.position;
    let player = t.player_mut(p);
    player.unlocked_skills = vec![MagicId(SLIDE)];
    player.unit.position = monster + glam::Vec3::X * east_cm + glam::Vec3::Z * 5.0;
    player.unit.yaw_deg = 0.0;
    t
}

/// Audit of play row 17 (item 9), with the real row and its unlock: a target id that resolves to no unit
/// is no target, so `Slide` rushes its 10 m along the facing (`guessed`, ours: the client sends such a
/// record when its target left the instance; what the official server does with it is not observed). An
/// enemy 25 m away is beyond the client's own gate (`isInAttackRange`, `fsd` §9.2: `Range` 10 + 10 m for
/// a skill of `Type1` 18; [`ro_game::magic::reach::in_attack_range`]), so the cast is refused with
/// `RangeFailed` and the caster does not move; the official client does not send it.
// covers-skill: dash
#[test]
fn the_real_slide_rushes_at_no_unit_and_is_refused_at_an_enemy_25_m_away() {
    // The control: the same caster without the unlock is refused (K295) and does not move.
    let mut t = hunter_at(300.0);
    let p = t.p;
    t.player_mut(p).unlocked_skills.clear();
    let from = t.me().position;
    let nobody = targeted(CASTING, SLIDE, 987_654_321, ReplicationType::AiRep);
    assert_eq!(
        result_of(&t.judge(&nobody)),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    t.send(nobody.clone());
    assert_eq!(t.me().position, from, "locked: no rush");

    let mut t = hunter_at(300.0);
    let from = t.me().position;
    let effects = t.judge(&nobody);
    assert_eq!(result_of(&effects), Some(None), "no unit: lands");
    assert!(
        !flatten(&effects)
            .iter()
            .any(|e| matches!(e, Effect::Violation(_))),
        "no violation"
    );
    t.send(nobody);
    assert!(
        (t.me().position - (from + glam::Vec3::X * 1000.0)).length() < 0.1,
        "10 m along the facing: {:?}",
        t.me().position - from
    );
    assert_eq!(t.me().mana, 3336 - 100);

    let mut t = hunter_at(2500.0);
    let from = t.me().position;
    let monster = t.w.monster_actor();
    let at_enemy = targeted(CASTING, SLIDE, monster, ReplicationType::AiRep);
    assert_eq!(
        result_of(&t.judge(&at_enemy)),
        Some(Some(SkillFailedType::RangeFailed))
    );
    t.send(at_enemy);
    assert_eq!(t.me().position, from, "refused: no rush");
    assert_eq!(t.me().mana, 3336, "nothing paid");
}
