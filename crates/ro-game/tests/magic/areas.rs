//! The type-1 area and the sacrifices (plan Phase 3 Task 25b; G-P3-84): the eight `Moral` 35 strikes
//! hit every enemy within their `area_range` of the target, each with its own hit; `Minor Sacrifice`
//! (direct type 113) heals for its MP, `Blood Sacrifice` (115) for the caster's HP.

use ro_content::{MagicId, Nation};
use ro_game::effect::Effect;
use ro_game::unit::{Faction, PlayerId, UnitRef};
use ro_protocol::enums::{SkillFailedType, SkillMoral};

use crate::harness::{CASTING, Cast, at_point, flatten, on_self, result_of, targeted};
use crate::rows::{self, BLOOD_SACRIFICE, EARTHSHAKER_STRIKE, MINOR_SACRIFICE};

/// Adds player `c` of `nation` `east_cm` east of the monster.
fn add(c: &mut Cast, character: i64, nation: Nation, east_cm: f32) -> PlayerId {
    let id = c.w.add_player(character, east_cm);
    let p = c.w.instance.player_mut(id).unwrap();
    p.nation = nation;
    p.unit.faction = Faction(nation);
    id
}

/// The victims of the skill hits among `effects`, sorted.
fn victims(effects: &[Effect]) -> Vec<UnitRef> {
    let mut out: Vec<UnitRef> = flatten(effects)
        .into_iter()
        .filter_map(|e| match e {
            Effect::SkillHit { target, .. } => Some(target),
            _ => None,
        })
        .collect();
    out.sort_unstable();
    out
}

/// `Earthshaker Strike` (`Moral` 35, `area_range` 500) at the monster hits every enemy within 5 m of
/// the monster, each once with its own hit: the monster and an enemy player 2 m from it; not an enemy
/// 9 m from it, not the caster's friend beside it, not the caster 3 m from it. It costs its MP and
/// stamps its cooldown once.
// covers-skill: melee-area
#[test]
fn a_type1_area_strike_hits_every_enemy_around_its_target_once() {
    const HP: i32 = 1_000_000;
    let mut c = Cast::new(vec![rows::earthshaker_strike()], HP);
    let near = add(&mut c, 8, Nation::Elmorad, 200.0);
    let far = add(&mut c, 9, Nation::Elmorad, 900.0);
    let friend = add(&mut c, 10, Nation::Karus, 100.0);
    let near_hp = c.w.unit(UnitRef::Player(near)).health;
    let far_hp = c.w.unit(UnitRef::Player(far)).health;
    let friend_hp = c.w.unit(UnitRef::Player(friend)).health;
    let request = targeted(CASTING, EARTHSHAKER_STRIKE, c.w.monster_actor());
    let mut expected = vec![UnitRef::Npc(c.w.npc), UnitRef::Player(near)];
    expected.sort_unstable();
    assert_eq!(victims(&c.judge(&request)), expected);
    c.send(request);
    assert!(c.monster_hp() < HP, "the target is hit");
    assert!(
        c.w.unit(UnitRef::Player(near)).health < near_hp,
        "the enemy 2 m from the target is hit"
    );
    assert_eq!(c.w.unit(UnitRef::Player(far)).health, far_hp, "9 m: out");
    assert_eq!(
        c.w.unit(UnitRef::Player(friend)).health,
        friend_hp,
        "a friend is no victim"
    );
    assert_eq!(c.unit().mana, 3336 - 350, "Msp, once");
    assert!(
        c.unit()
            .combat
            .cooldowns
            .until(MagicId(EARTHSHAKER_STRIKE), c.w.clock_now())
            .is_some()
    );
}

/// The area radius is the row's `area_range` (read as centimetres): an enemy at 4.9 m of the target
/// is taken, at 5.1 m it is not.
#[test]
fn a_type1_area_reaches_its_area_range_and_no_farther() {
    for (east, taken) in [(490.0, true), (510.0, false)] {
        let mut c = Cast::new(vec![rows::earthshaker_strike()], 1_000_000);
        let enemy = add(&mut c, 8, Nation::Elmorad, east);
        let request = targeted(CASTING, EARTHSHAKER_STRIKE, c.w.monster_actor());
        let hit = victims(&c.judge(&request)).contains(&UnitRef::Player(enemy));
        assert_eq!(hit, taken, "{east} cm");
    }
}

/// An area "around the target" needs an enemy target: at a friend or at the caster itself it is
/// refused with s2c 0x20 and charges nothing.
#[test]
fn a_target_based_area_needs_an_enemy_target() {
    let mut c = Cast::new(vec![rows::earthshaker_strike()], 20_000);
    let friend = add(&mut c, 10, Nation::Karus, 100.0);
    let friend_actor = c.w.instance.player(friend).unwrap().player.actor_id.get();
    let own_actor = c.w.instance.player(c.p).unwrap().player.actor_id.get();
    for actor in [friend_actor, own_actor] {
        let request = targeted(CASTING, EARTHSHAKER_STRIKE, actor);
        let request = ro_protocol::tcp::SkillCast {
            target_registry: Some(ro_protocol::enums::ReplicationType::PlayerRep),
            ..request
        };
        assert_eq!(
            result_of(&c.judge(&request)),
            Some(Some(SkillFailedType::UnknowFailed)),
            "actor {actor}"
        );
        c.send(request);
    }
    assert_eq!(c.unit().mana, 3336, "no MP");
    assert!(c.unit().combat.cooldowns.is_empty(), "no cooldown");
    assert_eq!(c.monster_hp(), 20_000);
}

/// `Minor Sacrifice` (direct type 113) heals its `FirstDamage` 120 and costs its `Msp` 185
/// ("Sacrifices 185 mana points to recover 120 health points").
// covers-skill: heal
#[test]
fn minor_sacrifice_heals_its_first_damage_for_its_mp() {
    let mut c = Cast::new(vec![rows::minor_sacrifice()], 20_000);
    c.player_mut().unit.health = 1000;
    c.send(on_self(CASTING, MINOR_SACRIFICE));
    assert_eq!(c.unit().health, 1120);
    assert_eq!(c.unit().mana, 3336 - 185);
}

/// `Blood Sacrifice` with the friend moral, so that the caster may be its target here (its own party moral
/// heals a member only: `magic_types/party.rs`).
fn blood_sacrifice_for_a_friend() -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let (mut base, rows) = rows::blood_sacrifice();
    base.target = SkillMoral::MoralFriendWithme;
    (base, rows)
}

/// With its party moral it is refused at the caster itself before any charge (Phase 6 Task 7b): it heals the
/// selected party member, and the caster would give 3323 HP for 1661.
#[test]
fn blood_sacrifice_at_the_caster_itself_is_refused() {
    let mut c = Cast::new(vec![rows::blood_sacrifice()], 20_000);
    let request = on_self(CASTING, BLOOD_SACRIFICE);
    assert_eq!(
        result_of(&c.judge(&request)),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.send(request);
    assert_eq!(c.unit().health, 4154);
    assert_eq!(c.unit().mana, 3336);
}

/// `Blood Sacrifice` (direct type 115) gives up `FirstDamage` 80 % of the caster's maximum HP and heals
/// `EndDamage` 50 % of it on its target (here the caster, on the friend moral): 4154 × 80 /
/// 100 = 3323 given, 3323 × 50 / 100 = 1661 healed, HP 4154 → 2492; MP −320.
// covers-skill: heal
#[test]
fn blood_sacrifice_gives_up_its_hp_and_heals_half_of_it() {
    let mut c = Cast::new(vec![blood_sacrifice_for_a_friend()], 20_000);
    c.send(on_self(CASTING, BLOOD_SACRIFICE));
    assert_eq!(c.unit().health, 4154 - 3323 + 1661);
    assert_eq!(c.unit().mana, 3336 - 320);
}

/// A `Blood Sacrifice` whose cost would take all the caster's HP (3000 ≤ 3323) is refused with s2c
/// 0x20 before any charge (registered guess: the sacrifice never kills).
#[test]
fn blood_sacrifice_is_refused_while_its_cost_takes_all_the_hp() {
    let mut c = Cast::new(vec![blood_sacrifice_for_a_friend()], 20_000);
    c.player_mut().unit.health = 3000;
    let request = on_self(CASTING, BLOOD_SACRIFICE);
    assert_eq!(
        result_of(&c.judge(&request)),
        Some(Some(SkillFailedType::UnknowFailed))
    );
    c.send(request);
    assert_eq!(c.unit().health, 3000);
    assert_eq!(c.unit().mana, 3336);
    assert!(c.unit().combat.cooldowns.is_empty());
}

/// A sacrifice's HP cost never takes the last HP point at its landing (a hit of the same tick may have
/// lowered the HP since the validation): a cost of 5000 on 3000 HP leaves 1.
#[test]
fn a_sacrifice_never_takes_the_last_hp_point() {
    let mut c = Cast::new(vec![blood_sacrifice_for_a_friend()], 20_000);
    c.player_mut().unit.health = 3000;
    c.w.apply(vec![Effect::Sacrifice {
        caster: UnitRef::Player(c.p),
        amount: 5000,
        magic: MagicId(BLOOD_SACRIFICE),
    }]);
    assert_eq!(c.unit().health, 1);
    assert!(c.w.instance.player(c.p).unwrap().player.unit.health > 0);
}

/// A `Moral` 35 strike sent at a ground point (mode 2; which form the client sends for these
/// skills is not captured) is centred on the point and needs no enemy target; its reach is the
/// ground slack (`CastGroundSlackCm` 24 m with `Range` 0; review m-1, registered): at the monster's
/// position it hits the monster, 30 m from the caster it is refused with `failed_type` 1.
#[test]
fn a_target_based_area_at_a_ground_point_is_centred_on_it() {
    let c = Cast::new(vec![rows::earthshaker_strike()], 1_000_000);
    let at = c.w.monster().unit.position;
    assert_eq!(
        victims(&c.judge(&at_point(CASTING, EARTHSHAKER_STRIKE, at))),
        vec![UnitRef::Npc(c.w.npc)]
    );
    // The caster stands 3 m east of the monster: 33 m east of the monster is 30 m from it.
    let far = at + glam::Vec3::X * 3300.0;
    assert_eq!(
        result_of(&c.judge(&at_point(CASTING, EARTHSHAKER_STRIKE, far))),
        Some(Some(SkillFailedType::RangeFailed))
    );
}

/// A synthetic set-trigger area of direct type 51 on the caster's page (so that a client may cast it in
/// the test): `FirstDamage` `percent` (negative: damage), `Radius` 500 as the build's two rows, an enemy
/// area, no MP, no cooldown, never failing.
fn percent_area(id: i32, percent: i32) -> (ro_content::MagicBase, Vec<ro_content::MagicEffect>) {
    let base = rows::base(
        id,
        1125,
        1,
        0,
        0,
        0.0,
        0.0,
        25.0,
        SkillMoral::MoralAreaEnemy,
        (3, 0),
        100,
        9,
    );
    (base, vec![rows::vital(id, 51, percent, 0, 500, 0, 1)])
}

/// K323 (guessed): direct type 51 changes each target's HP by `FirstDamage` percent of that target's own
/// maximum HP (`Red Dragon Bonehook` -10, `Last Rage` -5), never the caster's, whatever the caster's
/// attack; the integer division truncates toward zero.
#[test]
fn direct_type_51_takes_its_percent_of_each_targets_own_maximum_hp() {
    use ro_game::combat::CombatFields;
    use ro_game::magic::MagicSettings;
    use ro_game::magic::type3::{VitalChange, builds, plan};
    use ro_game::random_stream::FRandomStream;
    let settings = MagicSettings::from_mechanics(&crate::common::content().mechanics);
    let fields = |max_hp: i32| CombatFields {
        hp: max_hp,
        max_hp,
        total_hit: 5000,
        ..CombatFields::default()
    };
    let caster = fields(1000);
    let cases = [
        (-10, 4154, -415),
        (-10, 20_000, -2000),
        (-5, 4154, -207),
        (-5, 20_000, -1000),
    ];
    for (percent, max_hp, change) in cases {
        let row = match rows::vital(30_900_051, 51, percent, 0, 500, 0, 1) {
            ro_content::MagicEffect::Vital(row) => row,
            _ => unreachable!(),
        };
        assert!(builds(&row), "built since K323");
        let mut stream = FRandomStream::with_seed(1);
        let changes = plan(&caster, &fields(max_hp), &row, &mut stream, &settings).unwrap();
        assert_eq!(
            changes,
            vec![VitalChange::Hp(change)],
            "{percent} % of {max_hp}"
        );
    }
}

/// K323 (guessed) through a cast: the area of direct type 51 at the monster hits the monster (20 000
/// HP) and an enemy player 2 m from it (4154 HP) each by 10 % of its own maximum HP; the caster's friend
/// beside it is no victim.
// covers-skill: direct-type-51
#[test]
fn a_direct_type_51_area_hits_each_victim_by_its_own_maximum_hp() {
    const ID: i32 = 30_900_051;
    const MONSTER_HP: i32 = 20_000;
    let mut c = Cast::new(vec![percent_area(ID, -10)], MONSTER_HP);
    let enemy = add(&mut c, 8, Nation::Elmorad, 200.0);
    let friend = add(&mut c, 10, Nation::Karus, 100.0);
    for id in [enemy, friend] {
        let unit = &mut c.w.instance.player_mut(id).unwrap().unit;
        unit.max_health = 4154;
        unit.health = 4154;
    }
    let at = c.w.monster().unit.position;
    let request = at_point(CASTING, ID, at);
    let mut expected = vec![UnitRef::Npc(c.w.npc), UnitRef::Player(enemy)];
    expected.sort_unstable();
    let damages: Vec<(UnitRef, i32)> = flatten(&c.judge(&request))
        .into_iter()
        .filter_map(|e| match e {
            Effect::Damage { to, amount, .. } => Some((to, amount)),
            _ => None,
        })
        .collect();
    let mut hit: Vec<UnitRef> = damages.iter().map(|(to, _)| *to).collect();
    hit.sort_unstable();
    assert_eq!(hit, expected, "vacuum guard: two victims");
    c.send(request);
    assert_eq!(c.monster_hp(), MONSTER_HP - 2000, "10 % of 20 000");
    assert_eq!(
        c.w.unit(UnitRef::Player(enemy)).health,
        4154 - 415,
        "10 % of 4154"
    );
    assert_eq!(c.w.unit(UnitRef::Player(friend)).health, 4154, "no victim");
}

/// P9-574: a skill whose `Etc` is `TriangleAreaSkills` (102, the six Spray rows; RE fcd31dc66) hits a triangle from
/// the caster toward the aimed point, as long as the row's radius: the monster 3 m in front of the caster is hit, an
/// enemy 7 m behind the caster and one 13 m in front (beyond the 12 m reach) are not, though both stand within 12 m of
/// the aimed point. Vacuum guard: the same row without the `Etc` keeps its circle around the point and hits all three.
#[test]
fn a_triangle_area_reaches_from_the_caster_toward_the_aimed_point() {
    use ro_content::MagicDef;
    use ro_game::magic::area;
    use ro_game::magic::cast::Caster;
    use ro_protocol::enums::EMagicEtcTypes;
    for (etc, behind_hit) in [
        (EMagicEtcTypes::TriangleAreaSkills, false),
        (EMagicEtcTypes::None, true),
    ] {
        let mut c = Cast::new(vec![rows::arrow_shower()], 1_000_000);
        // The caster stands 3 m east of the monster.
        let behind = add(&mut c, 8, Nation::Elmorad, 1_000.0);
        let beyond = add(&mut c, 9, Nation::Elmorad, -1_000.0);
        let (mut base, effects) = rows::arrow_shower();
        base.special_type = etc;
        let def = MagicDef {
            base,
            first: effects.first().cloned(),
            second: None,
        };
        let view = c.w.instance.view();
        let placed = view.player(c.p).unwrap();
        let fields = ro_game::combat::attack::fields_of(&view, UnitRef::Player(c.p)).unwrap();
        let caster = Caster {
            who: UnitRef::Player(c.p),
            unit: &placed.player.unit,
            owner: Some(&placed.player),
            fields: &fields,
        };
        let center = c.w.monster().unit.position;
        let hit = area::targets(&caster, &def, center, 1_200, &view);
        assert!(hit.contains(&UnitRef::Npc(c.w.npc)), "{etc:?}: in front");
        assert_eq!(
            hit.contains(&UnitRef::Player(behind)),
            behind_hit,
            "{etc:?}: behind"
        );
        assert_eq!(
            hit.contains(&UnitRef::Player(beyond)),
            behind_hit,
            "{etc:?}: beyond the reach"
        );
    }
}
