//! Type 5: cure and resurrection (`magst` §3.5): the cure removes only what is negative (Task 28's
//! classification by the skill's moral or a monster caster, a Rise-own `BuffType` included), the
//! dead/alive filter, the in-place revive with its refund gate, and the kinds Rise has not.

use std::time::Duration;

use ro_content::{MagicBase, MagicEffect, MagicId, MagicType4};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::magic::landing::EffectRefusal;
use ro_game::magic::{OverTimeKind, OverTimeSlot};
use ro_game::unit::{Life, UnitRef};
use ro_protocol::enums::SkillMoral;
use ro_util::Exp;

use crate::harness::{CASTING, Types, capture_logs, on_self, result_of, targeted};
use crate::rows::{self, Skill};

/// `Gathering Speed Scroll (%100)` 30029206: a Rise-own `BuffType` 206 (no column set, so 2369's
/// `is_debuff` calls it a buff), self, an item skill.
const GATHERING_SCROLL: i32 = 30_029_206;
/// `Actor Shocking Footsteps` 29926342: `BuffType` 40 (a slow), cast at an enemy.
const FOOTSTEPS_SLOW: i32 = 29_926_342;
/// `Sprint` of class 112: `BuffType` 6, self.
const SPRINT: i32 = 30_156_120;

pub(crate) fn type4(id: i32, buff_type: i32, speed: i32) -> MagicEffect {
    MagicEffect::Buff(MagicType4 {
        magic_id: MagicId(id),
        buff_type,
        radius_cm: 0,
        duration_seconds: 60,
        attack_speed_percent: 100,
        movement_speed_percent: speed,
        defense: 0,
        defense_percent: 100,
        maximum_health: 0,
        maximum_health_percent: 100,
        maximum_mana: 0,
        maximum_mana_percent: 100,
        strength: 0,
        stamina: 0,
        dexterity: 0,
        intelligence: 0,
        charisma: 0,
        resistances: ro_content::BuffResistances {
            fire: 0,
            cold: 0,
            lightning: 0,
            magic: 0,
            disease: 0,
            poison: 0,
        },
        attack: 100,
        magic_attack: 100,
        special_amount: 0,
        hit_rate: 100,
        avoid_rate: 0,
        experience_percent: 0,
        is_passive_ability: None,
    })
}

fn buff_skill(id: i32, page: i32, moral: SkillMoral, buff_type: i32, speed: i32) -> Skill {
    let base: MagicBase = rows::base(id, page, 0, 0, 0, 0.0, 0.0, 0.0, moral, (4, 0), 100);
    (base, vec![type4(id, buff_type, speed)])
}

/// The entry `kind` of skill `magic` from `caster` on the caster, `debuff` as Task 28 classed it.
fn entry(t: &Types, magic: i32, kind: BuffType, caster: UnitRef, debuff: bool, speed: i32) -> Buff {
    Buff {
        magic: MagicId(magic),
        kind,
        ends_at: t.now() + Duration::from_secs(60),
        caster,
        applied: AppliedAmounts::default(),
        debuff,
        speed_percent: speed,
    }
}

fn dot(t: &Types, kind: OverTimeKind, owner: UnitRef) -> OverTimeSlot {
    OverTimeSlot {
        magic: MagicId(FOOTSTEPS_SLOW),
        owner,
        kind,
        per_tick: 5,
        ticks_left: 50,
        next_at: t.now() + Duration::from_secs(5),
        every: Duration::from_secs(5),
    }
}

// covers-skill: cure
#[test]
fn cure_removes_only_debuffs_and_over_time_damage() {
    let mut t = Types::new(
        vec![
            rows::dispel_item(),
            buff_skill(GATHERING_SCROLL, 0, SkillMoral::MoralSelf, 206, 100),
            buff_skill(FOOTSTEPS_SLOW, 1107, SkillMoral::MoralEnemy, 40, 1),
            buff_skill(SPRINT, 1120, SkillMoral::MoralSelf, 6, 150),
        ],
        None,
    );
    let me = UnitRef::Player(t.p);
    let enemy = UnitRef::Player(t.enemy(9, 900.0));
    let monster = t.monster();
    let entries = vec![
        // A Rise-own type (206) of a self-cast item skill: not negative.
        entry(&t, GATHERING_SCROLL, BuffType(206), me, false, 100),
        // A normal buff.
        entry(&t, SPRINT, BuffType::SPEED, me, false, 150),
        // A slow of a skill cast at an enemy: negative by its moral.
        entry(&t, FOOTSTEPS_SLOW, BuffType::SLOW, enemy, true, 1),
        // A defence debuff of a monster (an unknown skill): negative by its caster.
        entry(&t, 1, BuffType::DEFENCE, monster, true, 100),
    ];
    let mut effects: Vec<Effect> = entries
        .into_iter()
        .map(|buff| Effect::ApplyBuff { to: me, buff })
        .collect();
    effects.push(Effect::ApplyDot {
        to: me,
        slot: dot(&t, OverTimeKind::Damage, monster),
    });
    effects.push(Effect::ApplyDot {
        to: me,
        slot: dot(&t, OverTimeKind::Heal, me),
    });
    t.w.apply(effects);
    assert_eq!(t.me().buffs.len(), 4, "the set-up holds four entries");
    assert_eq!(t.me().combat.over_time.len(), 2);

    t.give(0, rows::DISPEL_ITEM_USE, 1);
    t.cast_self(rows::DISPEL_ITEM);

    let kinds: Vec<BuffType> = t.me().buffs.iter().map(|b| b.kind).collect();
    assert_eq!(
        kinds,
        vec![BuffType::SPEED, BuffType(206)],
        "the buffs stay, the slow and the monster's debuff go"
    );
    let left: Vec<OverTimeKind> = t.me().combat.over_time.iter().map(|s| s.kind).collect();
    assert_eq!(left, vec![OverTimeKind::Heal], "the over-time damage goes");
    assert_eq!(t.count(rows::DISPEL_ITEM_USE), 0, "the item is used");
}

#[test]
fn cure_skips_a_corpse_and_resurrection_skips_the_living() {
    let mut t = Types::new(vec![rows::resurrect(), rows::dispel_item()], None);
    let friend = t.friend(8, 350.0);
    let monster = t.monster();
    let view = t.w.instance.view();
    let row = |kind| ro_content::MagicType5 {
        magic_id: MagicId(rows::RESURRECT),
        recover_type: kind,
        experience_recovery_percent: 75,
        required_stone_count: 30,
    };
    let me = UnitRef::Player(t.p);
    let living = UnitRef::Player(friend);
    // A resurrection of a living player refuses; a cure of a living one lands.
    assert_eq!(
        ro_game::magic::type5::effects(
            &view,
            me,
            MagicId(rows::RESURRECT),
            &row(3),
            None,
            &[living],
            true
        ),
        Err(EffectRefusal::TargetAlive)
    );
    assert!(matches!(
        ro_game::magic::type5::effects(
            &view,
            me,
            MagicId(rows::DISPEL_ITEM),
            &row(7),
            None,
            &[living],
            true
        )
        .unwrap()
        .as_slice(),
        [Effect::Cure { .. }]
    ));
    // Through the cast: `Resurrect` at the living friend is refused before anything is charged.
    t.give(0, rows::RESURRECTION_CUBE, 1);
    let actor = t.player(friend).actor_id.get();
    let open = targeted(
        CASTING,
        rows::RESURRECT,
        actor,
        ro_protocol::enums::ReplicationType::PlayerRep,
    );
    assert!(
        matches!(result_of(&t.judge(&open)), Some(Some(_))),
        "refused"
    );

    // The friend dies to the monster: a cure of the corpse refuses, an area cure skips it.
    t.w.apply(vec![Effect::Kill {
        unit: living,
        killer: Some(monster),
    }]);
    let view = t.w.instance.view();
    assert_eq!(
        ro_game::magic::type5::effects(
            &view,
            me,
            MagicId(rows::DISPEL_ITEM),
            &row(7),
            None,
            &[living],
            true
        ),
        Err(EffectRefusal::TargetDead)
    );
    assert_eq!(
        ro_game::magic::type5::effects(
            &view,
            me,
            MagicId(rows::DISPEL_ITEM),
            &row(7),
            None,
            &[living],
            false
        ),
        Ok(Vec::new())
    );
    assert!(matches!(
        ro_game::magic::type5::effects(
            &view,
            me,
            MagicId(rows::RESURRECT),
            &row(3),
            None,
            &[living],
            true
        )
        .unwrap()
        .as_slice(),
        [Effect::OfferRevive { .. }]
    ));
}

/// Kills `friend` by `killer` and applies the revive in place an accepted `Resurrect` offer lands
/// (recovery 75): the apply the death binary's `skill_revive` reaches through the offer and the
/// accept on the wire, and the scroll's revive behind gate 0 (G-P3-134).
fn resurrect(t: &mut Types, friend: ro_game::unit::PlayerId, killer: UnitRef) {
    t.w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(friend),
        killer: Some(killer),
    }]);
    assert!(t.player(friend).is_dead());
    t.w.apply(vec![revive(t, friend, 75)]);
}

/// The landing's revive of `player` by the caster with `recovery` percent.
fn revive(t: &Types, player: ro_game::unit::PlayerId, recovery: i32) -> Effect {
    Effect::SkillRevive {
        by: UnitRef::Player(t.p),
        player,
        magic: MagicId(rows::RESURRECT),
        experience_recovery_percent: recovery,
    }
}

#[test]
fn resurrection_revives_a_dead_player_in_place() {
    let mut t = Types::new(vec![rows::resurrect(), rows::resurrection_scroll()], None);
    let friend = t.friend(8, 350.0);
    let monster = t.monster();
    let lies_at = t.player(friend).unit.position;
    resurrect(&mut t, friend, monster);

    let revived = t.player(friend);
    assert!(!revived.is_dead(), "revived");
    assert_eq!(revived.unit.life, Life::Alive);
    assert_eq!(
        revived.unit.health,
        revived.unit.max_health * 75 / 100,
        "HP at the recovery percent (controller ruling, fix round 2)"
    );
    assert_eq!(revived.unit.mana, revived.unit.max_mana * 75 / 100);
    assert_eq!(revived.unit.position, lies_at, "in place, no town teleport");
    assert!(
        t.w.instance.player(friend).unwrap().death().is_none(),
        "the record is cleared"
    );

    // The scroll's self revive (kind 4) lands the same revive on its own dead user.
    let me = UnitRef::Player(t.p);
    let here = t.me().position;
    t.w.apply(vec![Effect::Kill {
        unit: me,
        killer: Some(monster),
    }]);
    assert!(t.player(t.p).is_dead());
    let scroll = revive(&t, t.p, 99);
    t.w.apply(vec![scroll]);
    assert!(!t.player(t.p).is_dead(), "the scroll's revive");
    assert_eq!(t.me().health, t.me().max_health * 99 / 100);
    assert_eq!(t.me().position, here);
}

#[test]
fn revive_refund_applies_only_after_a_monster_kill_and_only_once() {
    let mut t = Types::new(vec![rows::resurrect()], None);
    let friend = t.friend(8, 350.0);
    let monster = t.monster();
    let before = t.player(friend).exp;
    t.w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(friend),
        killer: Some(monster),
    }]);
    // Two revives of the same death in one apply pass (two landings of one tick): one refund.
    let twice = vec![revive(&t, friend, 75), revive(&t, friend, 75)];
    t.w.apply(twice);
    // The loss of level 82 is 4 % of 5,532,899,200 (K142): 221,315,968; `Resurrect` gives back 75 %,
    // truncated: 165,986,976.
    let lost = 221_315_968;
    assert_eq!(
        t.player(friend).exp,
        Exp(before.0 - lost + 165_986_976),
        "75 % of the loss comes back, once"
    );
    let after = t.player(friend).exp;

    // A death by a player refunds nothing (and takes nothing, K142).
    let enemy = t.enemy(9, 900.0);
    resurrect(&mut t, friend, UnitRef::Player(enemy));
    assert!(!t.player(friend).is_dead());
    assert_eq!(
        t.player(friend).exp,
        after,
        "no refund after a player's kill"
    );
}

// covers-skill: resurrect
#[test]
fn resurrection_cast_offers_the_revive_and_the_scroll_stays_refused() {
    // Fix round 2: a `Resurrect` landed on a corpse charges its caster and leaves an offer on the
    // dead player (its accept is the death binary's `skill_revive`); the scroll (kind 4) has no
    // request that reaches the server and stays refused before any charge (G-P3-134).
    let mut t = Types::new(vec![rows::resurrect(), rows::resurrection_scroll()], None);
    let friend = t.friend(8, 350.0);
    let monster = t.monster();
    t.w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(friend),
        killer: Some(monster),
    }]);
    t.give(0, rows::RESURRECTION_CUBE, 1);
    let mana = t.me().mana;
    let actor = t.player(friend).actor_id.get();
    let open = targeted(
        CASTING,
        rows::RESURRECT,
        actor,
        ro_protocol::enums::ReplicationType::PlayerRep,
    );
    t.cast_bar(open, Duration::from_millis(1500));
    assert!(t.player(friend).is_dead(), "only an offer");
    let offer = *t.w.instance.player(friend).unwrap().revive_offer().unwrap();
    assert_eq!(offer.caster, t.p);
    assert_eq!(offer.magic, MagicId(rows::RESURRECT));
    assert_eq!(offer.recovery_percent, 75);
    assert_eq!(
        offer.stones,
        Some((ro_util::ItemId(rows::RESURRECTION_CUBE), 30)),
        "the dead player's 30 stones at its accept"
    );
    assert_eq!(t.me().mana, mana - 750, "the caster pays its MP");
    assert_eq!(t.count(rows::RESURRECTION_CUBE), 0, "and its one stone");
    assert!(
        t.me()
            .combat
            .cooldowns
            .until(MagicId(rows::RESURRECT), t.now())
            .is_some(),
        "and its cooldown starts (re-review m-3)"
    );

    // The scroll of a dead user (kind 4, through the item's queued cast) is refused.
    let me = UnitRef::Player(t.p);
    t.w.apply(vec![Effect::Kill {
        unit: me,
        killer: Some(monster),
    }]);
    t.give(1, rows::RESURRECTION_SCROLL_USE, 1);
    let at = ro_game::item::SlotRef::new(ro_game::item::Container::Inventory, 1).unwrap();
    let (logs, guard) = capture_logs();
    t.w.apply(vec![Effect::CastItemMagic {
        caster: me,
        magic: MagicId(rows::RESURRECTION_SCROLL),
        at,
    }]);
    t.w.step();
    drop(guard);
    assert!(t.player(t.p).is_dead(), "not revived");
    assert_eq!(
        t.count(rows::RESURRECTION_SCROLL_USE),
        1,
        "the scroll is kept"
    );
    assert!(logs.text().contains("self_revive_without_a_carrier"));
}

#[test]
fn type5_kinds_outside_3_4_7_are_refused() {
    let mut t = Types::new(vec![rows::cure_kind_5()], None);
    let (logs, _guard) = capture_logs();
    let cast = on_self(CASTING, rows::CURE_KIND_5_ROW);
    let effects = t.judge(&cast);
    assert!(matches!(result_of(&effects), Some(Some(_))), "refused");
    assert!(!crate::harness::lands(&effects), "nothing lands");
    t.send(cast);
    assert!(
        logs.text().contains("cure_kind_not_built"),
        "the refusal names its reason"
    );
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
}

#[test]
fn resurrection_beyond_its_reach_is_refused_before_any_charge() {
    // Fix round 4 (re-review I-1, `guessed (HDKO)`): the client's gate does not measure `Moral` 25,
    // so the server bounds a corpse target itself: `Range` 2 + 10 m. A corpse 47 m away is refused
    // with `RangeFailed` before any charge; the one at 0.5 m of the other tests is offered.
    let mut t = Types::new(vec![rows::resurrect()], None);
    let far = t.friend(8, 5000.0);
    let monster = t.monster();
    t.w.apply(vec![Effect::Kill {
        unit: UnitRef::Player(far),
        killer: Some(monster),
    }]);
    t.give(0, rows::RESURRECTION_CUBE, 1);
    let mana = t.me().mana;
    let actor = t.player(far).actor_id.get();
    let open = targeted(
        CASTING,
        rows::RESURRECT,
        actor,
        ro_protocol::enums::ReplicationType::PlayerRep,
    );
    assert_eq!(
        result_of(&t.judge(&open)),
        Some(Some(ro_protocol::enums::SkillFailedType::RangeFailed)),
        "beyond the reach"
    );
    t.cast_bar(open, Duration::from_millis(1500));
    assert!(
        t.w.instance.player(far).unwrap().revive_offer().is_none(),
        "no offer"
    );
    assert_eq!(t.me().mana, mana, "no MP");
    assert_eq!(t.count(rows::RESURRECTION_CUBE), 1, "no stone");
    assert!(t.me().combat.cooldowns.is_empty(), "no cooldown");
}
