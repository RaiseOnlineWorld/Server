//! The seam of Task 22 (G-P3-62, G-P3-74): a player's combat fields are the stat recalc's
//! (`Player::derived`), and the HP change wears the attacker's weapons and the victim's armour through
//! Task 22's durability (`equipment::wear_effect`).

use ro_content::{ItemDef, PlayerClass};
use ro_game::combat::DamageKind;
use ro_game::combat::stats::{WeaponColumn, player_fields};
use ro_game::effect::Effect;
use ro_game::equipment::wear_amount;
use ro_game::item::{Container, SlotRef};
use ro_game::unit::UnitRef;
use ro_util::{ItemId, ItemSerial};

use super::world::*;

/// `Paladin Club` (kind 42, `Delay` 149, `Damage` 88, `PoisonDamage` 42, `Duration` 12000).
pub const CLUB: i32 = 974_190_236;
/// A torso armour (slot 4 when worn).
pub const VEST: i32 = 210_010_004;

pub fn club() -> ItemDef {
    let mut d = ItemDef::from_item(crate::item_rows::plain_item(CLUB));
    d.item.kind = 42;
    d.item.slot = 1;
    d.item.duration = 12_000;
    d.damage = 88;
    d.attack_delay = 149;
    d.elemental.poison_damage = 42;
    d
}

pub fn vest() -> ItemDef {
    let mut d = ItemDef::from_item(crate::item_rows::plain_item(VEST));
    d.item.slot = 4;
    d.item.defense = 20;
    d.item.duration = 10_000;
    d
}

fn equip(index: u16) -> SlotRef {
    SlotRef::new(Container::Equipment, index).unwrap()
}

#[test]
fn player_fields_come_from_the_recalc() {
    let mut player = crate::common::player(&crate::common::warrior_row(), 1);
    // The recalc's values differ from the Phase 1 combat values the fields used before the seam.
    player.combat.attack_power = 1;
    player.combat.defense = 1;
    player.derived.total_hit = 511;
    player.derived.total_ac = 136;
    player.derived.hit_rate = 52.3;
    player.derived.evasion_rate = 48.5;
    player.derived.hand_attack = 88;
    player.derived.resistance_bonus = 7;
    player.derived.resistances.poison = 50;
    player.derived.weapon_defense.sword = 30;
    let items = crate::common::content().items;
    let f = player_fields(&player, &items);
    assert_eq!((f.total_hit, f.total_ac, f.hand_attack), (511, 136, 88));
    assert_eq!((f.hit_rate, f.evasion_rate), (52.3, 48.5));
    assert_eq!((f.resistance_bonus, f.resistances[5]), (7, 50));
    assert_eq!(f.weapon_defence.get(0, WeaponColumn::Sword), 30);
}

/// The world of one 1500-HP monster with the club and the vest in the content, player 1 three metres
/// away wearing the club (slot 6, 12000 left) and the vest (slot 4, 10000 left).
fn armed() -> (World, ro_game::unit::PlayerId) {
    let mut w = World::new(content(MAX_HEALTH).item_def(club()).item_def(vest()), 7);
    let p = w.add_player(1, 300.0);
    let player = w.instance.player_mut(p).unwrap();
    player
        .inventory
        .place(
            equip(6),
            ro_game::item::ItemInstance::plain(ItemSerial(1), ItemId(CLUB), 1, 12_000),
            false,
        )
        .unwrap();
    player
        .inventory
        .place(
            equip(4),
            ro_game::item::ItemInstance::plain(ItemSerial(2), ItemId(VEST), 1, 10_000),
            false,
        )
        .unwrap();
    (w, p)
}

fn duration(w: &World, p: ro_game::unit::PlayerId, index: u16) -> i32 {
    w.instance
        .player(p)
        .unwrap()
        .player
        .inventory
        .get(equip(index))
        .unwrap()
        .duration
}

#[test]
fn landed_hit_wears_the_weapon_by_the_applied_amount() {
    let (mut w, p) = armed();
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: 240,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    // trunc(sqrt(240 × 0.05)) = 3; the armour is not touched by a dealt hit.
    assert_eq!(duration(&w, p, 6), 12_000 - wear_amount(240));
    assert_eq!(wear_amount(240), 3);
    assert_eq!(duration(&w, p, 4), 10_000);
    // K171 (1), final review B I-2: the wear lives in memory, written by the character's saves;
    // no hit queues a persistence job.
    assert!(w.jobs.try_recv().is_err(), "no job for a wear");
    // An over-time tick wears nothing.
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: 240,
        kind: DamageKind::OverTime,
        magic: None,
    }]);
    assert_eq!(duration(&w, p, 6), 12_000 - 3);
    // A lethal hit wears by the HP that was left (the clamp before the wear): 20 → 1.
    w.instance.npc_mut(w.npc).unwrap().unit.health = 20;
    w.apply(vec![Effect::Damage {
        from: UnitRef::Player(p),
        to: UnitRef::Npc(w.npc),
        amount: 600,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    assert_eq!(duration(&w, p, 6), 12_000 - 3 - 1);
    assert!(w.jobs.try_recv().is_err(), "no job for any of the hits");
}

/// K171 (1), final review B I-2: many hits, dealt and taken, wear the items in memory and queue no
/// persistence job; the player's save carries the worn durations of the weapon and the vest.
#[test]
fn many_hits_queue_no_job_and_the_save_carries_the_wear() {
    let (mut w, p) = armed();
    let npc = w.npc;
    w.instance.npc_mut(npc).unwrap().unit.health = 1_000_000;
    w.instance.npc_mut(npc).unwrap().unit.max_health = 1_000_000;
    for _ in 0..50 {
        w.apply(vec![
            Effect::Damage {
                from: UnitRef::Player(p),
                to: UnitRef::Npc(npc),
                amount: 240,
                kind: DamageKind::Basic,
                magic: None,
            },
            Effect::Damage {
                from: UnitRef::Npc(npc),
                to: UnitRef::Player(p),
                amount: 20,
                kind: DamageKind::Basic,
                magic: None,
            },
        ]);
        let unit = &mut w.instance.player_mut(p).unwrap().unit;
        unit.health = unit.max_health;
    }
    assert_eq!(duration(&w, p, 6), 12_000 - 50 * 3, "vacuum guard: worn");
    assert_eq!(duration(&w, p, 4), 10_000 - 50 * wear_amount(20));
    assert!(w.jobs.try_recv().is_err(), "no job for a wear");
    let player = &w.instance.player(p).unwrap().player;
    let mut saved: Vec<(i32, i64)> = player
        .snapshot()
        .item_durations
        .iter()
        .map(|d| (d.duration, d.serial))
        .collect();
    saved.sort_unstable();
    let worn = |slot: u16| {
        let at = ro_game::item::SlotRef::new(ro_game::item::Container::Equipment, slot).unwrap();
        let item = player.inventory.get(at).unwrap();
        (item.duration, item.serial.0)
    };
    let mut expected = vec![worn(4), worn(6)];
    expected.sort_unstable();
    assert_eq!(saved, expected);
}

/// The HP a monster's 790 takes from player 1 of `class` and `level` with the skill points
/// `points` (`(index, value)`: the character's `skill_point{index}`).
fn hp_lost(class: PlayerClass, level: i32, points: &[(usize, i32)]) -> i32 {
    let mut w = World::new(content(MAX_HEALTH), 7);
    let p = w.add_player(1, 300.0);
    {
        let player = w.instance.player_mut(p).unwrap();
        player.class = class;
        player.level = level;
        player.unit.max_health = 5_000;
        player.unit.health = 5_000;
        for (index, value) in points {
            player.skill_points[*index] = *value;
        }
    }
    w.apply(vec![Effect::Damage {
        from: UnitRef::Npc(w.npc),
        to: UnitRef::Player(p),
        amount: 790,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    5_000 - w.unit(UnitRef::Player(p)).health
}

/// G-P3-73 (review I-2): `HpChange`'s master counter `+0x30E4` is `GetSkillPoint(8)`
/// (`0x1455386D0`: `pawn[0x30DC + index]`), the character's `skill_point8` (the master tree,
/// `SkillPointCategory::SkillPointMaster`). The official level-82 Paladin of 2026-12-12 took 85 % of
/// 227 of 229 hits (`official-session-mining.md` §6): 790 → 671.
#[test]
fn master_points_reduce_a_hit_taken_to_85_percent() {
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(8, 10)]), 671);
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(8, 85)]), 671);
    // No master points, points beyond `LevelCap` (85), points in the next column, level 69: 100 %.
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[]), 790);
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(8, 86)]), 790);
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(9, 10)]), 790);
    assert_eq!(hp_lost(PlayerClass::Paladin, 69, &[(8, 10)]), 790);
    // A class that does not end in 6, 8, 10 or 12 has no such passive.
    assert_eq!(hp_lost(PlayerClass::Priest, 82, &[(8, 10)]), 790);
}

/// `fsd` §7.4 step 8c: 5 to 9 master points from level 65 give 90 %: 790 → 711.
#[test]
fn five_to_nine_master_points_reduce_a_hit_taken_to_90_percent() {
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(8, 5)]), 711);
    assert_eq!(hp_lost(PlayerClass::Paladin, 65, &[(8, 9)]), 711);
    assert_eq!(hp_lost(PlayerClass::Paladin, 64, &[(8, 9)]), 790);
    assert_eq!(hp_lost(PlayerClass::Paladin, 82, &[(8, 4)]), 790);
}

/// `fsd` §7.4 step 8c, the rogue passive on `+0x30E3` = `GetSkillPoint(7)` = `skill_point7`: above
/// level 51 with 52 … `LevelCap` points, 95 %: 790 → 750.
#[test]
fn the_rogue_tree_reduces_a_rogues_hit_taken_to_95_percent() {
    assert_eq!(hp_lost(PlayerClass::Rogue, 60, &[(7, 52)]), 750);
    assert_eq!(hp_lost(PlayerClass::Rogue, 60, &[(7, 51)]), 790);
    assert_eq!(hp_lost(PlayerClass::Rogue, 60, &[(7, 86)]), 790);
    assert_eq!(hp_lost(PlayerClass::Rogue, 51, &[(7, 52)]), 790);
    assert_eq!(hp_lost(PlayerClass::Warrior, 60, &[(7, 52)]), 790);
}

#[test]
fn hit_taken_wears_the_armour_not_the_weapon() {
    let (mut w, p) = armed();
    w.apply(vec![Effect::Damage {
        from: UnitRef::Npc(w.npc),
        to: UnitRef::Player(p),
        amount: 80,
        kind: DamageKind::Basic,
        magic: None,
    }]);
    // trunc(sqrt(80 × 0.05)) = 2 on the vest; a monster's weapons are not items.
    assert_eq!(duration(&w, p, 4), 10_000 - 2);
    assert_eq!(duration(&w, p, 6), 12_000);
}
