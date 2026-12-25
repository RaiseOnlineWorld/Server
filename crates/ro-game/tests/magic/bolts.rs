//! The archer's bolts and the thrown weapons (Phase 4 Task 38c): the reach of a weapon that takes no arrow,
//! the explosion of `Explosive Bolt`, the stuns only a text names, and `Stunning Bolt`'s record and radius.

use std::time::Duration;

use glam::Vec3;
use ro_content::{
    CastRange, MagicBase, MagicEffect, PlayerClass, RawItemGroup, SkillPointCategory,
};
use ro_game::buff::BuffType;
use ro_game::effect::Effect;
use ro_game::unit::UnitRef;
use ro_protocol::enums::{ReplicationType, SkillFailedType};

use crate::arrows::{CAST_TIME, open_and_release};
use crate::harness::{CASTING, Cast, EFFECTING, at_point, flatten, result_of, targeted};
use crate::release_guards::{enemy, judge_release_at};
use crate::rows::{self, ARROW_ITEM};

const THUNDERBOLT: i32 = 30_161_097;
const EXPLOSIVE_BOLT: i32 = 30_161_146;
const STUNNING_BOLT: i32 = 30_161_095;

/// The arrow skill `id` that never misses, on the caster's page, with `second` as its second effect.
fn bolt(id: i32, second: MagicEffect) -> (MagicBase, Vec<MagicEffect>) {
    let (mut base, mut rows) = rows::paladin_arrow(id, 1, 100, 35, 5.0);
    base.second_effect_type = 3;
    rows.push(second);
    (base, rows)
}

fn archer(skill: (MagicBase, Vec<MagicEffect>)) -> Cast {
    let mut c = Cast::new(vec![skill], 1_000_000);
    c.give(0, ARROW_ITEM, 10, 9_000_002);
    c
}

/// A weapon that takes no arrow (`Shuriken`, `Spectral Spear`: `NeedArrow` 0, `Range` 30) reaches 40 m; a
/// shot of the same `Range` keeps the 55 m of the bow.
#[test]
fn a_thrown_weapon_reaches_its_range_and_ten_metres() {
    for (need, east, lands) in [
        (0, 3999.0_f32, true),
        (0, 4001.0, false),
        (1, 4001.0, true),
        (1, 5501.0, false),
    ] {
        let id = 30_900_071;
        let mut skill = rows::paladin_arrow(id, need, 100, 35, 0.0);
        skill.0.cast_range = CastRange::Metres(30.0);
        let mut c = archer(skill);
        let target = enemy(&mut c, 8, 300.0 + east);
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, id, monster));
        c.wait(CAST_TIME);
        let expected = (!lands).then_some(SkillFailedType::RangeFailed);
        assert_eq!(
            result_of(&judge_release_at(&c, id, target)),
            Some(expected),
            "NeedArrow {need}, {east} cm"
        );
    }
}

/// The real `Shuriken` of Karus (`dump_ram_MAGIC` 30161071, builds 2026-12-04 and 2026-12-17): page 1086,
/// 64 points, 150 MP, `UseItem` 370007000, `CastTime` 13, `ReCastTime` 10, `Range` 30, `Moral` 7,
/// `ItemGroup` 9; `MAGIC_TYPE2` `HitType` 2, `HitRate` 100, `AddDamage` 400 against every class, `AddRange`
/// 100, `NeedArrow` 0.
const SHURIKEN: i32 = 30_161_071;
/// The thrown item of `Shuriken`.
const SHURIKEN_ITEM: i32 = 370_007_000;

fn real_shuriken() -> (MagicBase, Vec<MagicEffect>) {
    let base = rows::base(
        SHURIKEN,
        1086,
        64,
        150,
        SHURIKEN_ITEM,
        13.0,
        10.0,
        30.0,
        ro_protocol::enums::SkillMoral::MoralEnemy,
        (2, 0),
        100,
        9,
    );
    let MagicEffect::Arrow(mut row) = rows::arrow(SHURIKEN, 2, 0, rows::all(400)) else {
        unreachable!()
    };
    row.hit_rate = 100;
    row.additional_range = 100;
    (base, vec![MagicEffect::Arrow(row)])
}

/// Audit of play row 14 (item 8): the real `Shuriken` at exactly 40 m (`Range` 30 + 10 m, `guessed`,
/// Phase 4 Task 38c) lands; 1 cm beyond is refused with `RangeFailed`, though its `AddRange` 100 puts the
/// client's own arrow bound (`AddRange` + weapon + 50 m) far beyond: the server's thrown-weapon reach
/// (`arrow_reach_cm`) refuses alone.
#[test]
fn the_real_shuriken_reaches_exactly_forty_metres() {
    for (east, lands) in [(4000.0_f32, true), (4001.0, false)] {
        let mut c = Cast::with_content(vec![real_shuriken()], 1_000_000, |b| {
            b.item_def(crate::harness::stackable(SHURIKEN_ITEM))
        });
        c.player_mut().class = PlayerClass::BountyHunter;
        c.give(0, SHURIKEN_ITEM, 10, 9_000_003);
        let target = enemy(&mut c, 8, 300.0 + east);
        let monster = c.w.monster_actor();
        c.send(targeted(CASTING, SHURIKEN, monster));
        c.wait(CAST_TIME);
        let released = judge_release_at(&c, SHURIKEN, target);
        let expected = (!lands).then_some(SkillFailedType::RangeFailed);
        assert_eq!(result_of(&released), Some(expected), "{east} cm");
    }
}

/// The arrow of `Explosive Bolt` (direct type 201, radius 5 m) explodes where it hits: the target and an
/// enemy 4 m from it lose HP and are stunned, one 6 m away is not touched; an arrow that misses explodes
/// nowhere.
#[test]
fn an_explosive_bolt_hurts_and_stuns_around_its_target() {
    for hits in [true, false] {
        // The build holds -100; a test row of more, so that a player surely loses HP.
        let second = rows::vital(EXPLOSIVE_BOLT, 201, -10_000, 0, 500, 0, 3);
        let mut skill = bolt(EXPLOSIVE_BOLT, second);
        if !hits {
            for row in &mut skill.1 {
                if let MagicEffect::Arrow(row) = row {
                    row.hit_rate = 0;
                }
            }
        }
        let mut c = archer(skill);
        let near = enemy(&mut c, 8, -400.0);
        let far = enemy(&mut c, 9, -600.0);
        for p in [near, far] {
            let player = c.w.instance.player_mut(p).unwrap();
            player.level = 82;
            (player.unit.max_health, player.unit.health) = (1_000_000, 1_000_000);
        }
        let health = |c: &Cast, unit| c.w.unit(unit).health;
        let units = [
            UnitRef::Npc(c.w.npc),
            UnitRef::Player(near),
            UnitRef::Player(far),
        ];
        let before = units.map(|u| health(&c, u));
        let monster = c.w.monster_actor();
        open_and_release(&mut c, EXPLOSIVE_BOLT, Some(monster));
        c.w.step();
        let now = c.w.clock_now();
        let hurt = [0, 1, 2].map(|i| health(&c, units[i]) < before[i]);
        let stunned = units.map(|u| c.w.unit(u).holds_buff(BuffType::STUN, now));
        assert_eq!(hurt, [hits, hits, false], "hits {hits}");
        assert_eq!(stunned, [hits, hits, false], "hits {hits}");
    }
}

/// `Thunderbolt` stuns for the 2 s of its text, though no row of the build holds the stun; the same arrow
/// under another number does not.
#[test]
fn a_thunderbolt_stuns_for_the_two_seconds_of_its_text() {
    for (id, stuns) in [(THUNDERBOLT, true), (30_900_072, false)] {
        let mut c = archer(bolt(id, rows::vital(id, 1, -100, 0, 0, 0, 3)));
        let monster = c.w.monster_actor();
        open_and_release(&mut c, id, Some(monster));
        c.w.step();
        let npc = UnitRef::Npc(c.w.npc);
        let frozen = |c: &Cast| c.w.unit(npc).is_frozen(c.w.clock_now());
        assert!(c.monster_hp() < 1_000_000, "vacuum guard: the arrow hit");
        assert_eq!(frozen(&c), stuns, "{id}");
        c.wait(Duration::from_millis(1800));
        assert_eq!(frozen(&c), stuns, "{id}: after 1.8 s");
        c.wait(Duration::from_millis(300));
        assert!(!frozen(&c), "{id}: after 2.1 s");
    }
}

/// `Stunning Bolt` (`Type1` 3, no damage in its type-3 row, radius 7.5 m; the stun row's radius 5 m): its
/// landing announces phase 3 at the point as `Arrow Shower` does, hurts an enemy 6 m from the point and
/// stuns only those within 5 m.
#[test]
fn a_stunning_bolt_falls_at_its_point_and_stuns_within_its_own_radius() {
    let mut c = archer(stunning_bolt());
    let edge = enemy(&mut c, 8, -600.0);
    let near = enemy(&mut c, 9, -300.0);
    // Of level 82 with HP to spare: a dead player would not be stunned either.
    for p in [edge, near] {
        let player = c.w.instance.player_mut(p).unwrap();
        player.level = 82;
        (player.unit.max_health, player.unit.health) = (1_000_000, 1_000_000);
    }
    let before = c.w.unit(UnitRef::Player(edge)).health;
    let point = c.w.monster().unit.position;
    c.send(at_point(CASTING, STUNNING_BOLT, point));
    assert!(c.unit().combat.open_cast.is_some(), "the cast opened");
    c.wait(Duration::from_millis(1300));
    let land = at_point(EFFECTING, STUNNING_BOLT, point);
    let announced: Vec<_> = flatten(&c.judge(&land))
        .into_iter()
        .filter_map(|e| match e {
            Effect::AnnounceCast {
                phase, location, ..
            } => Some((phase, location)),
            _ => None,
        })
        .collect();
    assert_eq!(announced, [(EFFECTING, point)]);
    c.send(land);
    let now = c.w.clock_now();
    assert!(c.monster_hp() < 1_000_000);
    assert!(c.w.unit(UnitRef::Player(edge)).health < before, "7.5 m");
    assert!(c.w.monster().unit.is_frozen(now));
    assert!(
        c.w.unit(UnitRef::Player(near)).is_frozen(now),
        "3 m: a player is stunned"
    );
    assert!(
        !c.w.unit(UnitRef::Player(edge)).is_frozen(now),
        "6 m: beyond the stun's 5 m"
    );
}

/// `Stunning Bolt` on the Paladin's page without its bow requirement (as the ground gate's test): the
/// `Arrow Shower` base, the type-3 area of 7.5 m, the type-2 arrow and the hidden stun row of 5 m.
fn stunning_bolt() -> (MagicBase, Vec<MagicEffect>) {
    let (mut base, _) = rows::arrow_shower();
    base.magic_id = ro_content::MagicId(STUNNING_BOLT);
    base.skill_page_id = 1125;
    base.class = Some(PlayerClass::Paladin);
    base.category = Some(SkillPointCategory::SkillPointCat1);
    base.item_group = RawItemGroup(9);
    base.success_rate.0 = 100;
    let mut stun = rows::buff(STUNNING_BOLT, BuffType::STUN.0, 100, 3);
    if let MagicEffect::Buff(row) = &mut stun {
        row.radius_cm = 500;
    }
    let shower = rows::arrow(STUNNING_BOLT, 2, 1, rows::all(288));
    let area = rows::vital(STUNNING_BOLT, 26, 0, 0, 750, 0, 1);
    (base, vec![area, shower, stun])
}

/// c2s 0x19 of `skill` in mode 1 naming the actor `named` (registry `registry`) with the Location
/// vector `at`: the form of a place-chosen area skill (E2E-A m-2).
fn aimed(
    phase: ro_protocol::enums::MagicOpcodeBluePrint,
    skill: i32,
    named: u64,
    registry: ReplicationType,
    at: Vec3,
) -> ro_protocol::tcp::SkillCast {
    let mut cast = targeted(phase, skill, named);
    cast.target_registry = Some(registry);
    cast.target_location_x = Some(f64::from(at.x));
    cast.target_location_y = Some(f64::from(at.y));
    cast.target_location_z = Some(f64::from(at.z));
    cast
}

/// Play test 2026-12-23: a place-chosen area skill sent in mode 1 (the target block, then the Location
/// vector the player aimed at) fell on the caster. It falls at its Location, with no target selected
/// (actor 0) and with the caster's own actor named; a Location beyond `Range` + `CastGroundSlackCm`
/// (30 m + 24 m) is refused with `RangeFailed`, as a mode 2 point is.
#[test]
fn a_place_chosen_area_skill_sent_with_a_target_block_falls_at_its_location() {
    for named_self in [false, true] {
        let mut c = archer(stunning_bolt());
        let point = c.w.monster().unit.position;
        // The caster 20 m from the point: an area at the caster (7.5 m) would miss the monster.
        c.player_mut().unit.position = point + Vec3::X * 2000.0;
        assert!(
            c.unit().position.distance(point) > 1500.0,
            "vacuum guard: the caster stands outside the area"
        );
        let (named, registry) = if named_self {
            let own = c.w.instance.player(c.p).unwrap().player.actor_id.get();
            (own, ReplicationType::PlayerRep)
        } else {
            (0, ReplicationType::AiRep)
        };
        c.send(aimed(CASTING, STUNNING_BOLT, named, registry, point));
        assert!(c.unit().combat.open_cast.is_some(), "the cast opened");
        c.wait(Duration::from_millis(1300));
        let land = aimed(EFFECTING, STUNNING_BOLT, named, registry, point);
        let announced: Vec<_> = flatten(&c.judge(&land))
            .into_iter()
            .filter_map(|e| match e {
                Effect::AnnounceCast {
                    phase, location, ..
                } => Some((phase, location)),
                _ => None,
            })
            .collect();
        assert_eq!(announced, [(EFFECTING, point)], "named self: {named_self}");
        c.send(land);
        assert!(
            c.monster_hp() < 1_000_000,
            "named self: {named_self}: the monster at the point is hit"
        );
        assert!(
            c.w.monster().unit.is_frozen(c.w.clock_now()),
            "named self: {named_self}: and stunned"
        );
    }
    // Beyond the bound: refused, nothing opened.
    let c = archer(stunning_bolt());
    let caster = c.unit().position;
    let far = aimed(
        CASTING,
        STUNNING_BOLT,
        0,
        ReplicationType::AiRep,
        caster + Vec3::X * 5401.0,
    );
    let effects = c.judge(&far);
    assert_eq!(
        result_of(&effects),
        Some(Some(SkillFailedType::RangeFailed))
    );
    assert!(!effects.iter().any(|e| matches!(e, Effect::OpenCast { .. })));
}

/// Play test 2026-12-25 (build 7dd978a3e): `Stunning Bolt` aimed at a marked point still fell where the
/// caster stood. The phase-1 request carries the aimed point; the client's phase-3 landing, sent when its
/// cast bar ends, need not (the target block without its Location vector, or mode 2's zero point). The
/// area falls at the point the open aimed at, 10 m from the caster, in both forms.
#[test]
fn a_stunning_bolt_lands_at_the_point_its_open_aimed_at() {
    for zero_point_landing in [false, true] {
        let mut c = archer(stunning_bolt());
        let point = c.w.monster().unit.position;
        // The caster 10 m from the point: an area at the caster (7.5 m) would miss the monster.
        c.player_mut().unit.position = point + Vec3::X * 1000.0;
        assert!(
            c.unit().position.distance(point) > 750.0,
            "vacuum guard: the caster stands outside the area"
        );
        c.send(aimed(
            CASTING,
            STUNNING_BOLT,
            0,
            ReplicationType::AiRep,
            point,
        ));
        assert!(c.unit().combat.open_cast.is_some(), "the cast opened");
        c.wait(Duration::from_millis(1300));
        let land = if zero_point_landing {
            at_point(EFFECTING, STUNNING_BOLT, Vec3::ZERO)
        } else {
            aimed(
                EFFECTING,
                STUNNING_BOLT,
                0,
                ReplicationType::AiRep,
                Vec3::ZERO,
            )
        };
        let announced: Vec<_> = flatten(&c.judge(&land))
            .into_iter()
            .filter_map(|e| match e {
                Effect::AnnounceCast {
                    phase, location, ..
                } => Some((phase, location)),
                _ => None,
            })
            .collect();
        assert_eq!(
            announced,
            [(EFFECTING, point)],
            "zero-point landing: {zero_point_landing}"
        );
        c.send(land);
        assert!(
            c.monster_hp() < 1_000_000,
            "zero-point landing: {zero_point_landing}: the monster at the point is hit"
        );
    }
}
