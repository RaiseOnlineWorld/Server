//! The world of the animal tests: the magic tests' caster (`../magic_types/harness.rs`) with the mount
//! skill `Dino (Xmas)` and the pet skill `Rae` on its bar, their items and the emote item `Cheer`.

use jiff::Timestamp;
use ro_content::test_support::ContentBuilder;
use ro_content::{ItemDef, MagicEffect, MagicId, Mount, PlayerClass};
use ro_game::animal::{AnimalEntry, RegisterRefusal, Registration, plan_registration};
use ro_game::effect::Effect;
use ro_game::item::{Container, ItemInstance, SlotRef};
use ro_game::persist::{ItemTxnJob, PersistJob};
use ro_game::player::SkillShortcut;
use ro_util::{Clock, Exp, ItemId, ItemSerial};

use crate::harness::{CASTER, MAX_EXP_82, MONSTER_HP, Types};
use crate::rows;
use crate::world::{self, World};

/// `Dino (Xmas)`: `Kind` 222, `Effect1` 30076815 (the mount skill), `Duration` 720
/// (`dump_ram_ITEMEXT_*`).
pub const MOUNT_ITEM: i32 = 810_450_430;
/// A second item of the same mount skill (the build's 8004… and 8005… pairs share their skill).
pub const MOUNT_TWIN: i32 = 800_450_430;
/// A mount item of the same skill that the mount table does not hold.
pub const MOUNT_WITHOUT_ROW: i32 = 800_450_431;
/// A mount item (`Kind` 222) whose `Effect1` is a pet's skill: no mount.
pub const MOUNT_OF_PET_SKILL: i32 = 800_450_432;
/// `Kitty (Siamese)`: a second pet with a skill of its own, [`OTHER_PET`] (`Rae`'s row under its number).
pub const OTHER_PET_ITEM: i32 = 508_149_190;
/// Its summon skill, `Kitty Type5`.
pub const OTHER_PET: i32 = 30_076_603;
/// `Rae`: `Kind` 221, `Effect1` 30076197 (the pet skill), `Duration` 720.
pub const PET_ITEM: i32 = 508_149_100;
/// An emote item of `Kind` 223 (the build's `Cheer` 800550010 names `Anim` 30040914; here `Anim83`).
pub const EMOTE_ITEM: i32 = 800_550_010;
/// A plain item.
pub const SWORD: i32 = 120_010_041;
/// The mount table's speed of the test mounts, cm/s (the build's `Dino` row holds 900).
pub const MOUNT_SPEED: f32 = 900.0;
/// `Duration` of every mount and pet item of the build: hours.
pub const DURATION_HOURS: i32 = 720;
/// The run speed on foot (`pawn.movement.run_base`).
pub const RUN_SPEED: f32 = 450.0;
/// A self heal of 100 HP on the caster's free page, without MP or cooldown (test row): a class skill.
pub const HEAL: i32 = 30_900_323;

/// [`HEAL`]: type 3 direct type 1, `FirstDamage` 100, self, never fails.
pub fn heal() -> rows::Skill {
    let base = rows::base(
        HEAL,
        rows::PALADIN_PAGE,
        0,
        0,
        0,
        0.0,
        0.0,
        0.0,
        ro_protocol::enums::SkillMoral::MoralSelf,
        (3, 0),
        100,
    );
    let row = MagicEffect::Vital(ro_content::MagicType3 {
        magic_id: MagicId(HEAL),
        direct_type: 1,
        first_damage: 100,
        damage_over_time: 0,
        radius_cm: 0,
        duration_seconds: 0,
        element: 1,
        end_damage: 0,
        setting: ro_content::DamagePercentSetting::default(),
    });
    (base, vec![row])
}

/// An item row of `Kind` `kind` whose `Effect1` is `magic`, `Duration` 720.
pub fn animal_def(id: i32, kind: i32, magic: i32) -> ItemDef {
    crate::item_rows::def(id, |d| {
        d.item.kind = kind;
        d.item.duration = DURATION_HOURS;
        d.effect_magic = magic;
    })
}

/// The content of the tests.
pub fn content() -> ContentBuilder {
    // The caster's class coefficient, so that a stat recalc runs (`a_set_mount_bonus_bounds_the_ride`).
    let mut builder: ContentBuilder = world::content(MONSTER_HP)
        .level(82, Exp(MAX_EXP_82))
        .class_coefficient(crate::common::coefficient(
            PlayerClass::Paladin,
            0.002,
            0.001,
            0.0,
        ));
    // The mount race's Blink (K329: exempt from the mount rule if it is ever opened).
    let skills = [
        rows::dino_mount(),
        rows::rae_pet(),
        rows::anim_83(),
        heal(),
        rows::blink_mount(),
    ];
    for (base, effects) in skills {
        builder = builder.magic_def(base, effects);
    }
    let (mut base, mut effects) = rows::rae_pet();
    base.magic_id = MagicId(OTHER_PET);
    for effect in &mut effects {
        if let MagicEffect::Actor(row) = effect {
            row.magic_id = MagicId(OTHER_PET);
        }
    }
    builder = builder.magic_def(base, effects);
    // An item's skill: a buff of it is kept by the final save (`buff::saved::item_buff`).
    let (base, effects) = rows::dispel_item();
    builder = builder.magic_def(base, effects);
    for def in [
        animal_def(OTHER_PET_ITEM, 221, OTHER_PET),
        animal_def(MOUNT_ITEM, 222, rows::DINO_MOUNT),
        animal_def(MOUNT_TWIN, 222, rows::DINO_MOUNT),
        animal_def(MOUNT_WITHOUT_ROW, 222, rows::DINO_MOUNT),
        animal_def(MOUNT_OF_PET_SKILL, 222, rows::RAE_PET),
        animal_def(PET_ITEM, 221, rows::RAE_PET),
        animal_def(EMOTE_ITEM, 223, rows::ANIM_83),
        crate::item_rows::def(SWORD, |_| {}),
        // The item the dispel uses up (K323: a harmless item goes from the saddle).
        crate::harness::stackable(rows::DISPEL_ITEM_USE),
    ] {
        builder = builder.item_def(def);
    }
    for item in [MOUNT_ITEM, MOUNT_TWIN] {
        builder = builder.mount(Mount {
            item_id: ItemId(item),
            speed_cm_per_s: MOUNT_SPEED,
        });
    }
    builder
}

/// The caster at 300 cm from the monster, level 82, with the three skills on its bar.
pub fn types() -> Types {
    let mut w = World::new(content(), 1);
    let p = w.add_player(CASTER, 300.0);
    let mut t = Types { w, p };
    t.dress(p, PlayerClass::Paladin);
    t.player_mut(p).skill_bar = [rows::DINO_MOUNT, rows::RAE_PET, rows::ANIM_83, OTHER_PET]
        .iter()
        .zip(0_u8..)
        .map(|(&skill, slot)| SkillShortcut {
            column: 0,
            slot,
            fill: [0, 0],
            skill,
        })
        .collect();
    t
}

/// The inventory slot `index`.
pub fn inv(index: u16) -> SlotRef {
    SlotRef::new(Container::Inventory, index).unwrap()
}

/// One item of `item` with serial `serial` and the item's 720 hours left to run.
pub fn one(serial: i64, item: i32) -> ItemInstance {
    ItemInstance::plain(ItemSerial(serial), ItemId(item), 1, DURATION_HOURS)
}

/// Places `item` in the caster's inventory slot `index`.
pub fn give(t: &mut Types, index: u16, item: ItemInstance) {
    let p = t.p;
    t.player_mut(p)
        .inventory
        .place(inv(index), item, false)
        .unwrap();
}

/// The wall clock of the world.
pub fn now(t: &Types) -> Timestamp {
    Timestamp::from_millisecond(t.w.clock.unix_millis()).unwrap()
}

/// The effects `ServerPlayerAnimalExchange(slot, item)` of the caster proposes now (compute).
pub fn exchange(t: &Types, slot: u8, item: i32) -> Vec<Effect> {
    let placed = t.w.instance.player(t.p).unwrap();
    let limits = t.w.instance.txn_limits(t.p).unwrap();
    ro_game::animal::register_request(
        &placed.player,
        t.p,
        slot,
        item,
        &t.w.content,
        &limits,
        now(t),
    )
}

/// The checks of `ServerPlayerAnimalExchange(slot, item)` of the caster now.
pub fn plan(t: &Types, slot: u8, item: i32) -> Result<Registration, RegisterRefusal> {
    let placed = t.w.instance.player(t.p).unwrap();
    plan_registration(&placed.player, slot, item, &t.w.content, now(t))
}

/// The job of the next item transaction the world queued.
pub fn next_job(t: &mut Types) -> ItemTxnJob {
    loop {
        match t.w.jobs.try_recv() {
            Ok(PersistJob::ItemTxn(job)) => return job,
            Ok(_) => {}
            Err(error) => panic!("no item transaction queued: {error:?}"),
        }
    }
}

/// Registers the item of inventory slot `slot` through its transaction, committed (its checks must
/// pass), and returns the entry.
pub fn register(t: &mut Types, slot: u8) -> AnimalEntry {
    let item = t
        .player(t.p)
        .inventory
        .get(inv(u16::from(slot)))
        .unwrap()
        .item
        .0;
    let registration = plan(t, slot, item).expect("vacuum guard: the registration passes");
    let effects = exchange(t, slot, item);
    t.w.apply(effects);
    next_job(t).done.send(Ok(())).unwrap();
    t.w.step();
    registration.entry
}
