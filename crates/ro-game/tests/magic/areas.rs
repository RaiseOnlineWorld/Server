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
