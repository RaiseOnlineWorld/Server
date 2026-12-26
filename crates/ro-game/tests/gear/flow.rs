//! The recalc's triggers and consumers through a hand-ticked instance (`../combat/world.rs`): an expiry,
//! the wire values, the damage fields and the low-HP triggers (G-P3-130).

use std::time::Duration;

use ro_content::test_support::ContentBuilder;
use ro_content::{ItemDef, RuneBonusRow, RuneBonusTable, SetBonus};
use ro_db::ItemRuneFlags;
use ro_game::combat::stats::player_fields;
use ro_game::item::ItemInstance;
use ro_game::player::{Player, RuneSlot};
use ro_game::regen::LowHpStamps;
use ro_game::unit::PlayerId;
use ro_protocol::enums::{
    ERuinFlagType, ERuinLimitedSlotType, ERuinType, ESetUserAbilityPacketBonusType as Pair,
};
use ro_util::Clock;

use crate::item_rows::{armour, def, equip_at, instance};
use crate::low_hp::{guardian, hit};
use crate::world::{MAX_HEALTH, World, content};
use crate::{rune, socketed};

const ME: i64 = 1;
const CAP: i32 = 1;
const WEAPON: i32 = 2;
const BAG: i32 = 3;

fn cap() -> ItemDef {
    armour(CAP, 7, 5)
}

/// A worn bag: its `Duration` column (720 in every real bag row) is its weight bonus.
fn bag() -> ItemDef {
    def(BAG, |d| d.item.duration = 720)
}

/// A club whose own set row carries the bonuses the damage bodies, the drop and the regeneration read.
pub fn weapon() -> ItemDef {
    def(WEAPON, |d| {
        d.item.slot = 1;
        d.item.kind = 42;
        d.damage = 30;
        d.elemental.poison_damage = 9;
        d.gear.scores = [123; 4];
    })
}

fn builder() -> ContentBuilder {
    builder_with(row())
}

/// The set row of [`weapon`] itself.
fn row() -> SetBonus {
    SetBonus {
        attack_bonus_family_1: 33,
        attack_bonus_against_family_1: 6,
        priest_defense_bonus: 2,
        experience_bonus_percent: 12,
        maximum_weight_bonus: 250,
        health_drain_bonus: 3,
        health_leech_success_rate: 4321,
        increase_damage_success_rate: 1000,
        increase_damage_rate: 8,
        increase_dungeon_monster_damage_rate: 5,
        increase_health_regeneration_value: 500,
        use_skill_at_health_10: 30_028_744,
        ..SetBonus::default()
    }
}

/// The content whose weapon carries `row`.
fn builder_with(row: SetBonus) -> ContentBuilder {
    content(MAX_HEALTH)
        .item_def(cap())
        .item_def(weapon())
        .item_def(bag())
        .set_bonus(WEAPON, row)
}

pub fn world() -> (World, PlayerId) {
    world_with(row())
}

/// [`world`] whose weapon carries `row`.
pub fn world_with(row: SetBonus) -> (World, PlayerId) {
    world_with_rows(row, |builder| builder)
}

/// [`world_with`] with the rows `rows` adds to the content.
pub fn world_with_rows(
    row: SetBonus,
    rows: impl FnOnce(ContentBuilder) -> ContentBuilder,
) -> (World, PlayerId) {
    let mut w = World::new(rows(builder_with(row)), 7);
    let p = w.add_player(ME, 300.0);
    (w, p)
}

pub fn player(w: &World, p: PlayerId) -> &Player {
    &w.instance.player(p).unwrap().player
}

pub fn unix_s(w: &World) -> i64 {
    w.clock.unix_millis() / 1000
}

/// Puts `items` on player `p` and runs the recalc.
pub fn wear(w: &mut World, p: PlayerId, items: &[(u16, ItemInstance)]) {
    let now = unix_s(w);
    let content = w.content.clone();
    let player = w.instance.player_mut(p).unwrap();
    for (slot, item) in items {
        player
            .inventory
            .place(equip_at(*slot), *item, false)
            .unwrap();
    }
    player.refresh_stats(&content, now).unwrap();
}

/// Ticks until the wall clock shows `at`.
fn run_until(w: &mut World, at: i64) {
    while unix_s(w) < at {
        w.step();
    }
}

/// A rune that ends while it is worn leaves the stats in the tick its time passes, without a request;
/// the item and its own defence stay. The same for a whole item.
#[test]
fn an_expiry_runs_the_recalc_in_its_tick() {
    let (mut w, p) = world();
    let at = unix_s(&w) + 3;
    let timed = RuneSlot {
        expiration_time: i32::try_from(at).unwrap(),
        ..rune(ERuinType::Hpbonus, 400)
    };
    let mut item = instance(2, &weapon(), 100);
    item.expires_at = Some(jiff::Timestamp::from_second(at + 2).unwrap());
    let bare = player(&w, p).unit.max_health;
    wear(&mut w, p, &[(1, socketed(&cap(), &[timed])), (6, item)]);
    assert_eq!(player(&w, p).unit.max_health, bare + 400);
    assert_eq!(player(&w, p).combat.gear_score, 123);

    run_until(&mut w, at - 1);
    assert_eq!(player(&w, p).unit.max_health, bare + 400, "a second left");
    run_until(&mut w, at);
    let me = player(&w, p);
    assert_eq!(me.unit.max_health, bare, "the rune's time passed");
    assert_eq!((me.derived.item_ac, me.combat.gear_score), (5, 123));
    run_until(&mut w, at + 2);
    let me = player(&w, p);
    assert_eq!(me.combat.gear_score, 0, "the item's time passed");
    assert!(!me.gear_expired(i64::MAX), "nothing is left to expire");
}

/// The bonus of the timed runes of [`timed_world`]: the one-hand table holds it, as the build's
/// `DT_WeaponOneHandRuneValue_Expirated` holds its HP bonuses.
const TIMED_HP: i32 = 400;

/// [`world`] whose one-hand table of timed runes holds the record of a [`TIMED_HP`] bonus (P9-139). The
/// key is the row of an Epic Arcstone of HP; the armour tables stay empty, as in the build.
fn timed_world() -> (World, PlayerId) {
    const EPIC_HP_ARCSTONE_ROW: i32 = 3_003_001;
    let record = RuneBonusRow {
        kind: ERuinType::Hpbonus,
        minimum: TIMED_HP,
        maximum: TIMED_HP,
        weight: 5_000,
        flag: ERuinFlagType::Expirated,
        limited: ERuinLimitedSlotType::LeftHand,
        lifetime_minutes: 43_200,
    };
    let builder = builder().rune_bonus(RuneBonusTable::OneHandTimed, EPIC_HP_ARCSTONE_ROW, record);
    let mut w = World::new(builder, 7);
    let p = w.add_player(ME, 300.0);
    (w, p)
}

/// A timed rune of [`TIMED_HP`] that ends `seconds` from now.
fn timed_rune(w: &World, seconds: i64) -> RuneSlot {
    RuneSlot {
        expiration_time: i32::try_from(unix_s(w) + seconds).unwrap(),
        flag: ERuinFlagType::Expirated,
        ..rune(ERuinType::Hpbonus, TIMED_HP)
    }
}

/// Phase 4 Task 27 (G-P4-25), P9-139, K329: a timed rune whose place's `_Expirated` table holds its
/// record (the club takes the one-hand table) becomes `Reforgable` in memory within the sweep's second
/// after its time passed, and keeps everything else; the next save carries the item's four flags.
/// Nothing else changes before.
#[test]
fn a_timed_rune_that_ends_becomes_reforgable_for_the_next_save() {
    let (mut w, p) = timed_world();
    let timed = timed_rune(&w, 3);
    let at = i64::from(timed.expiration_time);
    wear(&mut w, p, &[(6, socketed(&weapon(), &[timed]))]);
    let worn = |w: &World| player(w, p).inventory.get(equip_at(6)).copied().unwrap();
    run_until(&mut w, at - 1);
    assert_eq!(worn(&w).runes[0], timed, "a second left");
    assert!(player(&w, p).snapshot().item_rune_flags.is_empty());
    run_until(&mut w, at + 1);
    let after = worn(&w);
    assert_eq!(
        after.runes[0],
        RuneSlot {
            flag: ERuinFlagType::Reforgable,
            ..timed
        }
    );
    assert_eq!(
        player(&w, p).snapshot().item_rune_flags,
        [ItemRuneFlags {
            serial: after.serial.0,
            flags: [2, 0, 0, 0],
        }]
    );
}

/// P9-139, K329: on a piece of armour, whose `_Expirated` table holds no record (every armour table of
/// the build is empty), an ended timed rune leaves an empty temporary socket; the next save carries its
/// flag, 1.
#[test]
fn a_timed_rune_on_armour_that_ends_leaves_an_empty_socket() {
    let (mut w, p) = timed_world();
    let timed = timed_rune(&w, 3);
    let at = i64::from(timed.expiration_time);
    wear(&mut w, p, &[(1, socketed(&cap(), &[timed]))]);
    let worn = |w: &World| player(w, p).inventory.get(equip_at(1)).copied().unwrap();
    run_until(&mut w, at - 1);
    assert_eq!(worn(&w).runes[0], timed, "a second left");
    run_until(&mut w, at + 1);
    let after = worn(&w);
    assert_eq!(
        after.runes[0],
        RuneSlot {
            is_empty: true,
            is_open: true,
            kind: ERuinType::Unlock,
            value: 0,
            limited: ERuinLimitedSlotType::None,
            flag: ERuinFlagType::Expirated,
            expiration_time: 0,
        }
    );
    assert_eq!(
        player(&w, p).snapshot().item_rune_flags,
        [ItemRuneFlags {
            serial: after.serial.0,
            flags: [1, 0, 0, 0],
        }]
    );
}

/// s2c 0x13/0x02 carries the totals; the ability pairs are the ones above 0 in the enum's order.
#[test]
fn the_ability_record_carries_the_gear_totals() {
    let (mut w, p) = world();
    wear(
        &mut w,
        p,
        &[
            (1, socketed(&cap(), &[rune(ERuinType::Hpbonus, 40)])),
            (6, instance(2, &weapon(), 100)),
        ],
    );
    let record = player(&w, p).ability_values().unwrap();
    assert_eq!(record.total_gear_score, 123);
    assert_eq!(record.max_weight_bonus, 250);
    assert_eq!(record.item_exp_gain_amount, 12);
    assert_eq!(record.total_physical_defense_for_priest, 2);
    let pairs: Vec<_> = record
        .attributes
        .iter()
        .map(|a| (a.ability_bonus_type, a.ability_bonus_value))
        .collect();
    assert_eq!(
        pairs,
        [
            (Pair::ItemExpGainAmount, 12),
            (Pair::MaxWeightBonus, 250),
            (Pair::ItemMaxHp, 40),
            (Pair::ItemPhyAc, 5)
        ]
    );
}

/// The weight bonus of a rune (type 27), of a worn bag and of a set row together raise the maximum
/// weight the weight checks read ([`Player::weight`]), and s2c 0x12 and 0x13/0x02 carry it.
#[test]
fn every_weight_bonus_reaches_the_maximum_weight_and_its_records() {
    let (mut w, p) = world();
    wear(&mut w, p, &[]);
    let bare = player(&w, p).weight.maximum;
    wear(
        &mut w,
        p,
        &[
            (1, socketed(&cap(), &[rune(ERuinType::Maxweightbonus, 150)])),
            (6, instance(2, &weapon(), 100)),
            (19, instance(3, &bag(), 100)),
        ],
    );
    let me = player(&w, p);
    assert_eq!(me.weight.maximum, bare + 150 + 250 + 720);
    let expected = u32::try_from(me.weight.maximum).unwrap();
    assert_eq!(me.weight_update().unwrap().max_weight, expected);
    let record = me.ability_values().unwrap();
    assert_eq!(
        (record.max_weight, record.max_weight_bonus),
        (expected, 1120)
    );
}

/// The damage bodies read the recalc's totals; an item that does not count gives its slot nothing.
#[test]
fn the_damage_fields_carry_the_rune_and_set_totals() {
    let (mut w, p) = world();
    let runes = [
        rune(ERuinType::Boostcriticaldamage, 3),
        rune(ERuinType::Boosteverydamage, 17),
    ];
    wear(&mut w, p, &[(6, socketed(&weapon(), &runes))]);
    let content = builder().build().unwrap();
    let f = player_fields(player(&w, p), &content.items);
    assert_eq!((f.rune_critical_chance, f.flat_add), (3, 17));
    assert_eq!((f.damage_bonus_chance, f.damage_bonus_rate), (1000, 8));
    assert_eq!(f.dungeon_monster_damage_rate, 5);
    assert_eq!(f.attack_bonus_by_type.get(33), 6);
    assert_eq!(f.defence_bonus_by_type.get(4), 2);
    let right = f.equipment.right;
    assert_eq!((right.row.bonus[4], right.row.bonus[5]), (9, 3));
    assert_eq!((right.drains.hp_leech, right.drains.mp_leech), (4321, 0));
    assert_eq!(f.bonus_totals[5], 3);

    // Above the weapon's highest level it gives nothing, its elemental damage included.
    let now = unix_s(&w);
    let me = w.instance.player_mut(p).unwrap();
    me.level = 1000;
    me.refresh_stats(&content, now).unwrap();
    let f = player_fields(player(&w, p), &content.items);
    assert_eq!((f.flat_add, f.equipment.right.row.bonus), (0, [0; 9]));
}

/// `HpChange` stamps the second HP falls under 20 % and under 10 %, keeps a standing stamp, and keeps
/// none below level 60 (`0x1457A69B2` …).
#[test]
fn a_hit_under_a_fifth_is_stamped_once() {
    let (mut w, p) = guardian();
    let stamps = |w: &World| player(w, p).unit.combat.low_hp;
    let first = i32::try_from(unix_s(&w)).unwrap();
    hit(&mut w, p, 8000);
    assert_eq!(player(&w, p).unit.health, 2000);
    assert_eq!(stamps(&w).under_20_since, 0, "20 % exactly is not under it");
    hit(&mut w, p, 1);
    assert_eq!(stamps(&w).under_20_since, first);
    assert_eq!(stamps(&w).under_10_since, 0);
    w.run(Duration::from_secs(1));
    hit(&mut w, p, 1500);
    assert_eq!(stamps(&w).under_20_since, first, "the stamp stands");
    assert_eq!(stamps(&w).under_10_since, first + 1);

    let me = w.instance.player_mut(p).unwrap();
    me.level = 59;
    me.unit.health = 10_000;
    me.unit.combat.low_hp = LowHpStamps::default();
    hit(&mut w, p, 9500);
    assert_eq!(stamps(&w), LowHpStamps::default(), "below level 60");
}

/// The two thresholds one by one: crossing down stamps, above clears, exactly on it changes nothing.
#[test]
fn the_stamps_follow_the_two_thresholds() {
    let change = |stamps: &mut LowHpStamps, before, after| {
        stamps.on_hp_change((112, 60), 1000, (before, after), 77);
        (stamps.under_20_since, stamps.under_10_since)
    };
    let mut s = LowHpStamps::default();
    assert_eq!(change(&mut s, 1000, 200), (0, 0));
    assert_eq!(change(&mut s, 200, 199), (77, 0));
    assert_eq!(change(&mut s, 199, 99), (77, 77));
    assert_eq!(change(&mut s, 99, 100), (77, 77), "on the threshold");
    assert_eq!(change(&mut s, 100, 101), (77, 0));
    assert_eq!(change(&mut s, 101, 200), (77, 0), "on the threshold");
    assert_eq!(change(&mut s, 200, 201), (0, 0));
    // Other classes and a dead character keep none.
    for (class, after) in [(101, 50), (111, 50), (112, 0)] {
        let mut s = LowHpStamps::default();
        s.on_hp_change((class, 85), 1000, (1000, after), 77);
        assert_eq!(s, LowHpStamps::default(), "{class} {after}");
    }
}

/// Under 20 % for more than 3 s, the set's 500 HP come with a regeneration tick; the stamp is cleared
/// and the attempt is stamped.
#[test]
fn the_set_heals_a_player_under_a_fifth_for_three_seconds() {
    let (mut w, p) = guardian();
    hit(&mut w, p, 8500);
    let hurt = unix_s(&w);
    assert_eq!(player(&w, p).unit.health, 1500);
    // The chance is 5000 of 10000 and an attempt waits 60 s for the next: ten minutes hold ten.
    let end = hurt + 600;
    while player(&w, p).unit.health == 1500 && unix_s(&w) < end {
        w.step();
    }
    let me = player(&w, p);
    assert_eq!(me.unit.health, 2000, "the trigger's 500 and nothing else");
    assert!(unix_s(&w) - hurt > 3);
    let stamps = me.unit.combat.low_hp;
    assert_eq!(stamps.under_20_since, 0);
    assert_eq!(i64::from(stamps.last_20_attempt), unix_s(&w));
}
