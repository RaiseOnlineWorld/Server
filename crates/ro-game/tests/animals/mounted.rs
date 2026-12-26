//! K323 (the user 2026-12-25: "Hiç skill yok"): a rider casts no skill and makes no basic attack; the
//! client does not gate either (RE 4518cbf8e), so the server refuses. The mount and pet skills still go
//! from the saddle, and so does the use of an item that is no attack (K329), and the mount race's Blink
//! (K329: exempt if it is ever opened).

use std::time::Duration;

use ro_game::combat::validate::AttackRefusal;
use ro_protocol::enums::{ReplicationType, SkillFailedType};
use ro_util::ItemId;

use crate::harness::{CASTING, Types, on_self, result_of};
use crate::rows;
use crate::setup::{HEAL, MOUNT_ITEM, PET_ITEM, give, one, register, types};

/// The serial of the first test item.
const SERIAL: i64 = 81_000;
/// More than the mount and pet skills' `ReCastTime` of 2 s.
pub(crate) const PAST_COOLDOWN: Duration = Duration::from_millis(2100);
/// The caster's HP before a heal, below its maximum of 4154.
const HURT: i32 = 1000;
/// `FirstDamage` of [`HEAL`].
const HEALED: i32 = 100;
/// The refusal of a skill from the saddle: s2c 0x20 with `failed_type` 0, as every gate but the range.
pub(crate) const REFUSED: Option<Option<SkillFailedType>> =
    Some(Some(SkillFailedType::UnknowFailed));
/// A cast that passes every gate.
pub(crate) const PASSES: Option<Option<SkillFailedType>> = Some(None);

/// A caster with the mount and the pet registered, on foot.
pub(crate) fn rider() -> Types {
    let mut t = types();
    give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
    give(&mut t, 1, one(SERIAL + 1, PET_ITEM));
    register(&mut t, 0);
    register(&mut t, 1);
    t
}

pub(crate) fn mount_of(t: &Types) -> i32 {
    t.player(t.p).activity.mount_item
}

/// Mounts the registered mount through its skill.
fn ride(t: &mut Types) {
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(t), MOUNT_ITEM, "vacuum guard: rides");
}

/// The judge of a self cast of `skill` now.
pub(crate) fn judged(t: &Types, skill: i32) -> Option<Option<SkillFailedType>> {
    result_of(&t.judge(&on_self(CASTING, skill)))
}

/// The c2s 0x06 of the caster at the monster, judged now: its refusal, if any.
pub(crate) fn swing(t: &Types) -> Option<AttackRefusal> {
    let request = ro_protocol::tcp::BasicAttackRequest {
        request_flag: 1,
        target_registry: ReplicationType::AiRep,
        target_actor_id: t.w.monster_actor(),
    };
    let placed = t.w.instance.player(t.p).unwrap();
    ro_game::combat::on_request(&t.w.instance.view(), t.p, placed, &request, t.now()).refusal
}

/// A class skill lands on foot and is refused from the saddle with s2c 0x20, landing nothing.
#[test]
fn a_rider_casts_no_class_skill_and_one_on_foot_does() {
    let mut t = rider();
    let p = t.p;
    t.player_mut(p).unit.health = HURT;
    assert_eq!(judged(&t, HEAL), PASSES, "on foot");
    t.cast_self(HEAL);
    assert_eq!(
        t.me().health,
        HURT + HEALED,
        "vacuum guard: on foot it lands"
    );
    t.player_mut(p).unit.health = HURT;
    ride(&mut t);
    assert_eq!(judged(&t, HEAL), REFUSED, "from the saddle");
    t.cast_self(HEAL);
    assert_eq!(t.me().health, HURT, "nothing lands from the saddle");
}

/// The basic attack (R) passes its gates on foot and is refused from the saddle before the interval.
#[test]
fn a_rider_makes_no_basic_attack_and_one_on_foot_does() {
    let mut t = rider();
    assert_eq!(swing(&t), None, "on foot");
    ride(&mut t);
    assert_eq!(swing(&t), Some(AttackRefusal::Mounted));
    assert!(!AttackRefusal::Mounted.uses_slot(), "no interval slot used");
    assert_eq!(t.me().combat.last_basic_hit_at, None, "no swing stamped");
}

/// From the saddle the pet comes out and the mount skill gets off, while a class skill is refused.
#[test]
fn the_mount_and_pet_skills_go_from_the_saddle() {
    let mut t = rider();
    ride(&mut t);
    assert_eq!(judged(&t, HEAL), REFUSED, "vacuum guard: a class skill");
    assert_eq!(judged(&t, rows::RAE_PET), PASSES);
    t.cast_self(rows::RAE_PET);
    assert_eq!(t.player(t.p).animals.pet, Some(ItemId(PET_ITEM)));
    t.w.run(PAST_COOLDOWN);
    assert_eq!(judged(&t, rows::DINO_MOUNT), PASSES);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), 0, "got off");
    assert_eq!(judged(&t, HEAL), PASSES, "on foot again");
}

/// The use of an item that is no attack (the dispel, a self cure) is judged alike on foot and from the
/// saddle.
#[test]
fn a_harmless_item_goes_from_the_saddle() {
    let mut t = rider();
    let p = t.p;
    let slot = crate::setup::inv(2);
    t.player_mut(p)
        .inventory
        .place(
            slot,
            ro_game::item::ItemInstance::plain(
                ro_util::ItemSerial(SERIAL + 2),
                ItemId(rows::DISPEL_ITEM_USE),
                1,
                0,
            ),
            true,
        )
        .unwrap();
    assert_eq!(
        judged(&t, rows::DISPEL_ITEM),
        PASSES,
        "vacuum guard: on foot"
    );
    ride(&mut t);
    assert_eq!(judged(&t, HEAL), REFUSED, "vacuum guard: a class skill");
    assert_eq!(judged(&t, rows::DISPEL_ITEM), PASSES, "from the saddle");
}

/// K329 (the user 2026-12-25): the mount race's Blink (29960744, the default skill of `L_MountRace`) is
/// exempt from the mount rule, so it goes from the saddle once the race is opened, while a class skill
/// is still refused there.
#[test]
fn the_mount_race_blink_goes_from_the_saddle() {
    let mut t = rider();
    assert_eq!(
        judged(&t, rows::BLINK_MOUNT),
        PASSES,
        "vacuum guard: on foot"
    );
    ride(&mut t);
    assert_eq!(judged(&t, HEAL), REFUSED, "vacuum guard: a class skill");
    assert_eq!(judged(&t, rows::BLINK_MOUNT), PASSES, "from the saddle");
}
