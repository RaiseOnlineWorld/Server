//! The summon and the end of a mount and a pet through their skill (`ro_game::animal::ride`), the
//! mounted speed the movement check judges with, and the ends the server decides.

use std::time::Duration;

use jiff::SignedDuration;
use ro_content::MagicId;
use ro_game::animal::{AnimalEntry, RegisterRefusal};
use ro_game::buff::{AppliedAmounts, Buff, BuffType};
use ro_game::effect::Effect;
use ro_game::item::ItemInstance;
use ro_game::movement::{MountSpeed, ON_FOOT};
use ro_game::teleport::TeleportKind;
use ro_game::unit::UnitRef;
use ro_protocol::enums::{EWalkType, ItemFlag};
use ro_util::{ItemId, ItemSerial};

use crate::harness::{CASTING, Types, on_self, result_of};
use crate::rows;
use crate::setup::{
    EMOTE_ITEM, MOUNT_ITEM, MOUNT_SPEED, MOUNT_TWIN, OTHER_PET, OTHER_PET_ITEM, PET_ITEM,
    RUN_SPEED, give, now, one, plan, register, types,
};

/// The serial of the first test item.
const SERIAL: i64 = 80_000;
/// More than the mount and pet skills' `ReCastTime` of 2 s.
const PAST_COOLDOWN: Duration = Duration::from_millis(2100);

/// A caster with the mount and the pet registered.
fn rider() -> Types {
    let mut t = types();
    give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
    give(&mut t, 1, one(SERIAL + 1, PET_ITEM));
    register(&mut t, 0);
    register(&mut t, 1);
    t
}

fn mount_of(t: &Types) -> i32 {
    t.player(t.p).activity.mount_item
}

/// The mount skill rides the registered mount: the 0x03 entries' mount, the mount's speed as the run
/// base and the mode `Mound`; the movement check's speed is the mount's. A second cast gets off.
// covers: tcp:0x33:player_change_mount
// covers-skill: mount
#[test]
fn the_mount_skill_rides_and_a_second_cast_gets_off() {
    let mut t = rider();
    assert_eq!(mount_of(&t), 0, "vacuum guard: on foot");
    assert_eq!(t.me().effective_speed().cm_per_s, RUN_SPEED);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM);
    let speed = t.me().speed;
    assert_eq!(speed.mount, Some(MountSpeed::Known(MOUNT_SPEED)));
    assert_eq!(speed.walk_type, EWalkType::Mound);
    let effective = t.me().effective_speed();
    assert_eq!((effective.cm_per_s, effective.unwired), (MOUNT_SPEED, None));
    assert_eq!(t.player(t.p).change_mount().mount_id, MOUNT_ITEM);
    t.w.run(PAST_COOLDOWN);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), 0, "off");
    let speed = t.me().speed;
    assert_eq!((speed.mount, speed.walk_type), (None, ON_FOOT));
    assert_eq!(t.me().effective_speed().cm_per_s, RUN_SPEED);
    assert_eq!(t.player(t.p).change_mount().mount_id, 0);
}

/// The bar plays no part (K221): the skill of a registered mount off the bar rides it.
#[test]
fn a_registered_mount_is_ridden_without_the_skill_bar() {
    let mut t = rider();
    let p = t.p;
    t.player_mut(p).skill_bar.clear();
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM);
}

/// A mount or pet skill of a caster without its living entry is refused and charges nothing.
#[test]
fn a_skill_without_its_entry_is_refused() {
    let mut t = types();
    for skill in [rows::DINO_MOUNT, rows::RAE_PET] {
        let effects = t.judge(&on_self(CASTING, skill));
        assert!(
            matches!(result_of(&effects), Some(Some(_))),
            "{skill} refused"
        );
        t.cast_self(skill);
    }
    assert_eq!(mount_of(&t), 0);
    assert_eq!(t.player(t.p).animals.pet, None);
    assert!(t.me().combat.cooldowns.is_empty(), "nothing charged");
    // Vacuum guard: registered, the same cast rides.
    give(&mut t, 0, one(SERIAL, MOUNT_ITEM));
    register(&mut t, 0);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM);
}

/// The pet comes out and goes with its skill.
// covers-skill: pet
#[test]
fn the_pet_comes_out_and_goes() {
    let mut t = rider();
    t.cast_self(rows::RAE_PET);
    assert_eq!(t.player(t.p).animals.pet, Some(ItemId(PET_ITEM)));
    assert_eq!(mount_of(&t), 0, "the pet rides nothing");
    t.w.run(PAST_COOLDOWN);
    t.cast_self(rows::RAE_PET);
    assert_eq!(t.player(t.p).animals.pet, None);
}

/// I-1: a rider with a set mount bonus (`m_IncreaseMountSpeed`) is judged against the upper bound
/// `Speed × (100 + bonus) / 100`: the client adds the bonus only behind a switch the server cannot
/// read, so an honest client moves at the bare speed or at the bound. The pushed run cap stays the bare
/// speed; on foot the bonus does nothing; every stat recalc sets the bonus anew (a set that ends with
/// its gear leaves no stale bound).
#[test]
fn a_set_mount_bonus_bounds_the_ride() {
    let mut t = rider();
    let p = t.p;
    t.player_mut(p).derived.gear.set.mount_speed = 10;
    t.player_mut(p).unit.speed.mount_bonus_percent = 10;
    assert_eq!(
        t.me().effective_speed().cm_per_s,
        RUN_SPEED,
        "on foot: no bonus"
    );
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
    let effective = t.me().effective_speed();
    assert_eq!((effective.cm_per_s, effective.unwired), (990.0, None));
    assert_eq!(
        t.me().speed.max_walk_speed(),
        MOUNT_SPEED,
        "the push is the bare speed"
    );
    // The recalc of a character whose sets give no bonus (the test world's) takes it away.
    let content = std::sync::Arc::clone(&t.w.content);
    t.player_mut(p).refresh_stats(&content, 0).unwrap();
    assert_eq!(t.me().speed.mount_bonus_percent, 0);
    assert_eq!(t.me().effective_speed().cm_per_s, MOUNT_SPEED);
}

/// A teleport inside the zone ends neither the ride nor the pet (three official rides went on through
/// town returns and gates, capture 2026-12-22); a death ends the ride (guessed) and not the pet.
#[test]
fn a_teleport_ends_nothing_and_a_death_the_ride_only() {
    for end in ["death", "teleport"] {
        let mut t = rider();
        t.cast_self(rows::DINO_MOUNT);
        t.cast_self(rows::RAE_PET);
        let both = (MOUNT_ITEM, Some(ItemId(PET_ITEM)));
        let out = |t: &Types| (mount_of(t), t.player(t.p).animals.pet);
        assert_eq!(out(&t), both, "vacuum guard: {end}");
        let unit = UnitRef::Player(t.p);
        let (effect, left) = if end == "death" {
            (Effect::Kill { unit, killer: None }, (0, both.1))
        } else {
            let kind = TeleportKind::Gate;
            (Effect::Teleported { unit, kind }, both)
        };
        t.w.apply(vec![effect]);
        assert_eq!(out(&t), left, "{end}");
        assert_eq!(t.me().speed.mount.is_some(), left.0 != 0, "{end}");
    }
}

/// K352 (1) (user, from official play, 2026-12-26; settles P9-180, G-P4-86): a hit does not dismount. The
/// rider stays in the saddle with its mounted speed and only loses health.
#[test]
fn a_hit_does_not_dismount_the_rider() {
    let mut t = rider();
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: riding");
    let before = t.me().health;
    t.w.apply(vec![Effect::Damage {
        from: t.monster(),
        to: UnitRef::Player(t.p),
        amount: 100,
        kind: ro_game::combat::DamageKind::Basic,
        magic: None,
    }]);
    // The fixture dresses a Paladin (`types()`), whose 85 % defence passive the player arm applies in step 8c
    // (`combat/hp_change.rs`, `STRONG_PASSIVE` of `DEFENCE_PASSIVE_CLASSES`): the hit of 100 takes 85 HP.
    assert_eq!(t.me().health, before - 85, "the hit landed");
    assert_eq!(mount_of(&t), MOUNT_ITEM, "still in the saddle");
    assert!(t.me().speed.mount.is_some(), "the mounted speed stays");
}

/// The skill of another pet dismisses the one out and calls none; cast again it calls its own (5 of 5
/// in the capture 2026-12-22).
#[test]
fn the_skill_of_another_pet_only_dismisses_the_one_out() {
    let mut t = rider();
    give(&mut t, 2, one(SERIAL + 2, OTHER_PET_ITEM));
    register(&mut t, 2);
    let pet = |t: &Types| t.player(t.p).animals.pet;
    t.cast_self(rows::RAE_PET);
    assert_eq!(pet(&t), Some(ItemId(PET_ITEM)), "vacuum guard");
    t.cast_self(OTHER_PET);
    assert_eq!(pet(&t), None);
    t.w.run(PAST_COOLDOWN);
    t.cast_self(OTHER_PET);
    assert_eq!(pet(&t), Some(ItemId(OTHER_PET_ITEM)));
}

/// A buff of `kind` by the skill `magic` on the caster itself, with `secs` left.
fn buff(t: &mut Types, kind: BuffType, magic: i32, speed_percent: i32, secs: u64) -> Buff {
    let me = UnitRef::Player(t.p);
    let buff = Buff {
        magic: MagicId(magic),
        kind,
        ends_at: t.now() + Duration::from_secs(secs),
        caster: me,
        applied: AppliedAmounts::default(),
        debuff: false,
        speed_percent,
    };
    t.w.apply(vec![Effect::ApplyBuff { to: me, buff }]);
    buff
}

/// The run speed buff leaves with the mounting and comes back at the dismounting with its time run on;
/// the other buffs stay (capture 2026-12-22: 12 mountings, only `BuffType` 6 of the four on the
/// player). A rider moves at the mount's bare speed.
#[test]
fn a_ride_sets_the_speed_buff_aside_and_its_time_runs_on() {
    let mut t = rider();
    let speed = buff(&mut t, BuffType::SPEED, rows::DISPEL_ITEM, 150, 60);
    let experience = buff(&mut t, BuffType::EXPERIENCE, rows::ANIM_83, 100, 60);
    assert_eq!(t.me().effective_speed().cm_per_s, RUN_SPEED * 1.5);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
    assert_eq!(t.me().buffs.get(BuffType::SPEED), None);
    assert_eq!(t.me().buffs.get(BuffType::EXPERIENCE), Some(&experience));
    assert_eq!(t.me().effective_speed().cm_per_s, MOUNT_SPEED);
    t.w.run(PAST_COOLDOWN);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), 0, "vacuum guard: off");
    assert_eq!(t.me().buffs.get(BuffType::SPEED), Some(&speed));
    assert_eq!(t.me().effective_speed().cm_per_s, RUN_SPEED * 1.5);
}

/// A speed buff whose time ends during the ride does not come back, nor does a skill's whose rider dies
/// (K323: a death ends the skill buffs; `HEAL` stands for a class skill).
#[test]
fn a_speed_buff_that_ended_or_died_in_the_saddle_does_not_come_back() {
    for dies in [false, true] {
        let mut t = rider();
        let (magic, secs) = if dies {
            (crate::setup::HEAL, 60)
        } else {
            (rows::DISPEL_ITEM, 2)
        };
        let _ = buff(&mut t, BuffType::SPEED, magic, 150, secs);
        t.cast_self(rows::DINO_MOUNT);
        assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
        t.w.run(PAST_COOLDOWN);
        if dies {
            let unit = UnitRef::Player(t.p);
            t.w.apply(vec![Effect::Kill { unit, killer: None }]);
        } else {
            t.cast_self(rows::DINO_MOUNT);
        }
        assert_eq!(mount_of(&t), 0, "dies {dies}");
        assert_eq!(t.me().buffs.get(BuffType::SPEED), None, "dies {dies}");
        assert_eq!(t.me().effective_speed().cm_per_s, RUN_SPEED, "dies {dies}");
    }
}

/// K323 (guessed): an item's speed buff the ride set aside survives its rider's death and comes back,
/// with the time it had left, when the death ends the ride.
#[test]
fn an_item_speed_buff_set_aside_survives_the_death_of_its_rider() {
    let mut t = rider();
    let speed = buff(&mut t, BuffType::SPEED, rows::DISPEL_ITEM, 150, 60);
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
    assert_eq!(
        t.me().buffs.get(BuffType::SPEED),
        None,
        "vacuum guard: set aside"
    );
    let unit = UnitRef::Player(t.p);
    t.w.apply(vec![Effect::Kill { unit, killer: None }]);
    assert_eq!(mount_of(&t), 0, "the death ends the ride");
    assert_eq!(t.me().buffs.get(BuffType::SPEED), Some(&speed));
}

/// From mount to mount the speed buff that ends later is kept: one that landed in the saddle does not
/// replace the time the first one has left, nor is a longer one lost.
#[test]
fn a_change_of_mount_keeps_the_speed_buff_that_ends_later() {
    for (first, second) in [(1800, 60), (60, 1800)] {
        let mut t = rider();
        let caster = t.p;
        t.player_mut(caster).animals.entries.push(AnimalEntry {
            serial: ItemSerial(SERIAL + 2),
            item: ItemId(MOUNT_TWIN),
            expires_at: None,
            flag: ItemFlag::ItemFlagNone,
        });
        let ride = |t: &mut Types, item: Option<i32>| {
            let mount = item.map(ItemId);
            t.w.apply(vec![Effect::SetMount { player: t.p, mount }]);
            assert_eq!(mount_of(t), item.unwrap_or(0), "vacuum guard");
        };
        let on_foot = buff(&mut t, BuffType::SPEED, rows::DISPEL_ITEM, 150, first);
        ride(&mut t, Some(MOUNT_ITEM));
        let in_the_saddle = buff(&mut t, BuffType::SPEED, rows::DISPEL_ITEM, 120, second);
        ride(&mut t, Some(MOUNT_TWIN));
        ride(&mut t, None);
        let kept = if first > second {
            on_foot
        } else {
            in_the_saddle
        };
        assert_eq!(t.me().buffs.get(BuffType::SPEED), Some(&kept), "{first} s");
    }
}

/// The final save of a rider keeps the item buff its ride set aside (K158). The world of these tests
/// holds players without a connection, whose leave queues no final save, so the save's buffs are asked
/// of the player ([`ro_game::player::Player::saved_buffs`], what the final save writes).
#[test]
fn the_final_save_of_a_rider_keeps_the_buff_set_aside() {
    let mut t = rider();
    let _ = buff(&mut t, BuffType::SPEED, rows::DISPEL_ITEM, 150, 600);
    let saved = |t: &Types| -> Vec<i32> {
        let player = &t.w.instance.player(t.p).unwrap().player;
        player
            .saved_buffs(&t.w.content, t.now(), now(t))
            .iter()
            .map(|row| row.magic_id)
            .collect()
    };
    assert_eq!(saved(&t), [rows::DISPEL_ITEM], "vacuum guard: on foot");
    t.cast_self(rows::DINO_MOUNT);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
    assert_eq!(
        t.me().buffs.get(BuffType::SPEED),
        None,
        "vacuum guard: set aside"
    );
    assert_eq!(saved(&t), [rows::DISPEL_ITEM]);
}

/// An entry whose time passes leaves the list within the second (K191, memory only); the ridden mount
/// and the pet out of it end.
#[test]
fn an_ended_entry_goes_and_ends_the_ride() {
    let mut t = types();
    let soon = now(&t) + SignedDuration::from_secs(5);
    for (slot, item) in [(0_u16, MOUNT_ITEM), (1, PET_ITEM)] {
        give(
            &mut t,
            slot,
            ItemInstance {
                expires_at: Some(soon),
                ..one(SERIAL + i64::from(slot), item)
            },
        );
        register(&mut t, u8::try_from(slot).unwrap());
    }
    t.cast_self(rows::DINO_MOUNT);
    t.cast_self(rows::RAE_PET);
    assert_eq!(mount_of(&t), MOUNT_ITEM, "vacuum guard: rides");
    assert_eq!(t.player(t.p).animals.list.len(), 2);
    t.w.run(Duration::from_secs(4));
    assert_eq!(mount_of(&t), MOUNT_ITEM, "not before its end");
    t.w.run(Duration::from_secs(2));
    let player = t.player(t.p);
    assert!(player.animals.entries.is_empty() && player.animals.list.is_empty());
    assert_eq!((player.activity.mount_item, player.animals.pet), (0, None));
    assert_eq!(t.me().speed.mount, None);
}

/// G-P4-85: an emote item of the web shop, which sells it with an end, becomes an entry like a mount; only then
/// its skill lands, and nothing is ridden. An emote item without an end is kept: how long it would last is not
/// known.
#[test]
fn an_emote_item_becomes_a_list_entry_once() {
    let mut t = types();
    let end = now(&t)
        .checked_add(SignedDuration::from_hours(720))
        .unwrap();
    assert_ne!(
        result_of(&t.judge(&on_self(CASTING, rows::ANIM_83))),
        Some(None),
        "no entry yet"
    );
    give(&mut t, 0, one(SERIAL, EMOTE_ITEM));
    assert_eq!(plan(&t, 0, EMOTE_ITEM), Err(RegisterRefusal::NoTime));
    let mut sold = one(SERIAL + 1, EMOTE_ITEM);
    sold.expires_at = Some(end);
    give(&mut t, 1, sold);
    let entry = register(&mut t, 1);
    assert_eq!(entry.expires_at, Some(end));
    let effects = t.judge(&on_self(CASTING, rows::ANIM_83));
    assert_eq!(result_of(&effects), Some(None), "the emote lands");
    t.cast_self(rows::ANIM_83);
    assert_eq!(mount_of(&t), 0);
    // A second one of the same emote stays in the inventory.
    let mut again = one(SERIAL + 2, EMOTE_ITEM);
    again.expires_at = Some(end);
    give(&mut t, 2, again);
    assert_eq!(plan(&t, 2, EMOTE_ITEM), Err(RegisterRefusal::Registered));
}
