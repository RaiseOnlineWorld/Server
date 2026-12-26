//! The rune lines (`MMO_Native_Player_AddItemBonusByType` `0x1457BD490`), which sockets count, and the
//! gear score of a rune (`0x14574E8F0`).

use ro_content::{BonusLimitTable, RuneScore, RuneScoreTable};
use ro_game::player::RuneSlot;
use ro_game::player::stats::DerivedStats;
use ro_protocol::enums::{ERuinLimitedSlotType, ERuinType};

use crate::item_rows::armour;
use crate::{NOW, Setup, rune, socketed};

/// One field of the recalc.
type Read = fn(&DerivedStats) -> i32;

/// Every case of the body's switch, 2 … 42, with the field it adds to and what a value of 11 adds.
#[rustfmt::skip]
const MAP: [(u8, &str, Read, i32); 41] = [
    (2, "m_sItemAc", |d| d.item_ac, 11),
    (3, "m_sItemMaxHp", |d| d.item_max_health, 11),
    (4, "m_sItemMaxMp", |d| d.item_max_mana, 11),
    (5, "STR", |d| d.item_stats.strength, 11),
    (6, "STA", |d| d.item_stats.stamina, 11),
    (7, "DEX", |d| d.item_stats.dexterity, 11),
    (8, "INT", |d| d.item_stats.intelligence, 11),
    (9, "CHA", |d| d.item_stats.charisma, 11),
    (10, "m_sFireR", |d| d.resistances.fire, 11),
    (11, "m_sColdR", |d| d.resistances.cold, 11),
    (12, "m_sLightningR", |d| d.resistances.lightning, 11),
    (13, "m_sPoisonR", |d| d.resistances.poison, 11),
    (14, "m_sMagicR", |d| d.resistances.magic, 11),
    (15, "m_sDiseaseR", |d| d.resistances.disease, 11),
    (16, "m_byAPBonusAmount", |d| i32::from(d.ap_bonus_amount), 11),
    (17, "m_bItemExpGainAmount", |d| i32::from(d.gear.experience_gain), 11),
    (18, "m_bItemNoahGainAmount", |d| i32::from(d.gear.coin_gain), 11),
    (19, "+0x29B3", |d| i32::from(d.gear.attack_by_type.get(1)), 11),
    (20, "+0x29B4", |d| i32::from(d.gear.attack_by_type.get(2)), 11),
    (21, "+0x29B5", |d| i32::from(d.gear.attack_by_type.get(3)), 11),
    (22, "+0x29B6", |d| i32::from(d.gear.attack_by_type.get(4)), 11),
    (23, "+0x2AB2", |d| i32::from(d.gear.defence_by_type.get(1)), 11),
    (24, "+0x2AB3", |d| i32::from(d.gear.defence_by_type.get(2)), 11),
    (25, "+0x2AB4", |d| i32::from(d.gear.defence_by_type.get(3)), 11),
    (26, "+0x2AB5", |d| i32::from(d.gear.defence_by_type.get(4)), 11),
    (27, "m_sMaxWeightBonus", |d| d.gear.max_weight, 11),
    (28, "m_bItemNPBonus", |d| i32::from(d.gear.battle_points), 11),
    (29, "m_sDaggerR", |d| d.weapon_defense.dagger, 5),
    (30, "m_sSwordR", |d| d.weapon_defense.sword, 5),
    (31, "m_sAxeR", |d| d.weapon_defense.axe, 5),
    (32, "m_sMaceR", |d| d.weapon_defense.mace, 5),
    (33, "m_sSpearR", |d| d.weapon_defense.spear, 5),
    (34, "m_sBowR", |d| d.weapon_defense.bow, 5),
    (35, "+0xB84", |d| d.gear.rune.gathering_experience, 11),
    (36, "+0xB80", |d| d.gear.rune.gathering_speed, 11),
    (37, "+0xB8C", |d| d.gear.rune.crafting_experience, 11),
    (38, "+0xB88", |d| d.gear.rune.crafting_speed, 11),
    (39, "+0xB90", |d| d.gear.rune.critical_damage, 11),
    (40, "+0xB94", |d| d.gear.rune.true_damage, 11),
    (41, "+0xB9C", |d| d.gear.rune.drop_rate, 11),
    (42, "+0xB98", |d| d.gear.rune.every_damage, 11),
];

/// Every type adds to its own field and to no other one of the map.
#[test]
fn every_rune_type_adds_to_its_own_field_only() {
    let setup = Setup::new();
    let cap = armour(1, 7, 0);
    let bare = setup.derive(&[(1, &cap, socketed(&cap, &[]))]);
    let mut compared = 0;
    for (number, name, read, expected) in MAP {
        assert_eq!(read(&bare), 0, "{name} without a rune");
        let kind = ERuinType::try_from(number).unwrap();
        let d = setup.derive(&[(1, &cap, socketed(&cap, &[rune(kind, 11)]))]);
        assert_eq!(read(&d), expected, "type {number} adds to {name}");
        for (other, other_name, other_read, _) in MAP {
            if other != number {
                assert_eq!(other_read(&d), 0, "type {number} leaves {other_name}");
            }
        }
        compared += 1;
    }
    // The vacuum guard: the switch has exactly the cases 2 ..= 42.
    assert_eq!(compared, 41);
    let numbers: Vec<u8> = MAP.iter().map(|(number, ..)| *number).collect();
    assert_eq!(numbers, (2..=42).collect::<Vec<u8>>());
}

/// The byte totals take `clamp(v, 0, 255)` and wrap; the weapon kinds take `v / 2` toward zero; a 32-bit
/// total takes a negative value as it is.
#[test]
fn the_byte_totals_clamp_each_line_and_wrap_and_the_weapon_kinds_halve() {
    let setup = Setup::new();
    let cap = armour(1, 7, 100);
    let with = |runes: &[RuneSlot]| setup.derive(&[(1, &cap, socketed(&cap, runes))]);
    let exp = ERuinType::Expbonus;
    assert_eq!(with(&[rune(exp, -5)]).gear.experience_gain, 0);
    assert_eq!(with(&[rune(exp, 300)]).gear.experience_gain, 255);
    assert_eq!(
        with(&[rune(exp, 300), rune(exp, 2)]).gear.experience_gain,
        1
    );
    // 10 / 2 + (−3 / 2 = −1): a division toward minus infinity would give 3.
    let sword = [rune(ERuinType::Swordac, 10), rune(ERuinType::Swordac, -3)];
    assert_eq!(with(&sword).weapon_defense.sword, 4);
    assert_eq!(with(&[rune(ERuinType::Acbonus, -30)]).item_ac, 70);
}

/// All four sockets count; a closed, an empty, an expired and a wrong-slot one add nothing.
#[test]
fn a_closed_empty_expired_or_wrong_slot_rune_adds_nothing() {
    use ERuinLimitedSlotType as Limited;
    let setup = Setup::new();
    let earring = armour(1, 10, 0);
    let hp = |slot: u16, runes: &[RuneSlot]| {
        setup
            .derive(&[(slot, &earring, socketed(&earring, runes))])
            .item_max_health
    };
    let good = rune(ERuinType::Hpbonus, 10);
    assert_eq!(hp(0, &[good; 4]), 40, "each of the four sockets");
    let closed = RuneSlot {
        is_open: false,
        ..good
    };
    let locked = RuneSlot {
        kind: ERuinType::Lock,
        ..good
    };
    let empty = RuneSlot {
        kind: ERuinType::Unlock,
        ..good
    };
    let until = |at: i64| RuneSlot {
        expiration_time: i32::try_from(at).unwrap(),
        ..good
    };
    let only = |limited| RuneSlot { limited, ..good };
    for (what, slot) in [
        ("closed", closed),
        ("locked", locked),
        ("empty", empty),
        ("expired", until(NOW - 1)),
        ("expiring now", until(NOW)),
    ] {
        assert_eq!(hp(0, &[slot]), 0, "{what}");
    }
    assert_eq!(hp(0, &[until(NOW + 1)]), 10, "a second left");
    // `LimitedSlot`: slot 0 → 2, 2 → 1, 6 → 4, 8 → 3, 9 → 6, 11 → 5 (`0x1457BF640`).
    let mut pairs = 0;
    for (slot, own) in [
        (0, Limited::RightEarring),
        (2, Limited::LeftEarring),
        (6, Limited::RightHand),
        (8, Limited::LeftHand),
        (9, Limited::RightRing),
        (11, Limited::LeftRing),
    ] {
        for number in 1..=6u8 {
            let limited = Limited::try_from(number).unwrap();
            let expected = if limited == own { 10 } else { 0 };
            assert_eq!(
                hp(slot, &[only(limited)]),
                expected,
                "{limited:?} in {slot}"
            );
            pairs += 1;
        }
    }
    assert_eq!(pairs, 36);
    assert_eq!(
        hp(1, &[only(Limited::RightEarring)]),
        0,
        "no code of its own"
    );
}

/// An item that does not count (no durability left) gives neither its runes nor a score.
#[test]
fn the_runes_of_an_item_that_does_not_count_add_nothing() {
    let setup = Setup::new();
    let mut cap = armour(1, 7, 0);
    cap.gear.scores = [50; 4];
    let mut broken = socketed(&cap, &[rune(ERuinType::Hpbonus, 10)]);
    assert_eq!(setup.derive(&[(1, &cap, broken)]).gear.gear_score, 50);
    broken.duration = 0;
    let d = setup.derive(&[(1, &cap, broken)]);
    assert_eq!((d.item_max_health, d.gear.gear_score), (0, 0));
}

/// The limits of `0x145779770`, each on its own total.
#[test]
fn every_limited_total_stops_at_its_limit() {
    let mut setup = Setup::new();
    setup.limits = BonusLimitTable::new((38..=56).map(|id| (id, id)));
    let cap = armour(1, 7, 0);
    let mut limited = 0;
    for (number, limit) in [
        (16, 40),
        (17, 39),
        (18, 38),
        (19, 42),
        (20, 42),
        (21, 42),
        (22, 42),
        (23, 46),
        (24, 46),
        (25, 46),
        (26, 46),
        (27, 54),
        (28, 53),
        (10, 56),
        (34, 55),
    ] {
        let kind = ERuinType::try_from(number).unwrap();
        let d = setup.derive(&[(1, &cap, socketed(&cap, &[rune(kind, 200)]))]);
        let (_, name, read, _) = MAP.into_iter().find(|(n, ..)| *n == number).unwrap();
        assert_eq!(read(&d), limit, "{name}");
        limited += 1;
    }
    assert_eq!(limited, 15);
}

/// `trunc((f32) value × multiplier)` with the row of the item's quality and the wearer's class; a type
/// without a row adds nothing.
#[test]
fn a_runes_gear_score_is_its_value_times_the_class_multiplier() {
    let mut setup = Setup::new();
    setup.scores = RuneScoreTable::new([RuneScore {
        rune: ERuinType::Strstat,
        quality: 5,
        multipliers: [9.0, 9.0, 9.0, 1.7],
    }]);
    let mut cap = armour(1, 7, 0);
    cap.gear.quality = 5;
    let score = |runes: &[RuneSlot]| {
        setup
            .derive(&[(1, &cap, socketed(&cap, runes))])
            .gear
            .gear_score
    };
    // 7 × 1.7 = 11.9 → 11, per rune: two give 22, not trunc(23.8).
    let strength = rune(ERuinType::Strstat, 7);
    assert_eq!(score(&[strength]), 11);
    assert_eq!(score(&[strength, strength]), 22);
    assert_eq!(score(&[rune(ERuinType::Dexstat, 7)]), 0);
    let expired = RuneSlot {
        expiration_time: 1,
        ..strength
    };
    assert_eq!(score(&[expired]), 0);
}

/// Rune type 27 (`MAXWEIGHTBONUS`) raises the maximum weight from every slot whose runes the body adds,
/// and the lines of several items add up. The jump table of the item loop (`0x1457C0E68`) skips the
/// runes of the slots 19, 20, 23 … 30 and 36, the worn bags among them: there it adds nothing.
#[test]
fn the_weight_rune_counts_in_every_slot_but_the_bags_and_the_tools() {
    let setup = Setup::new();
    let mut item = armour(1, 7, 0);
    // A bag slot's own weight bonus is the row's `Duration`: none here.
    item.item.duration = 0;
    let bare = setup.derive(&[]).max_weight;
    let line = socketed(&item, &[rune(ERuinType::Maxweightbonus, 150)]);
    let mut added = 0;
    for slot in 0..40u16 {
        let skipped = matches!(slot, 19 | 20 | 23..=30 | 36);
        let expected = if skipped { 0 } else { 150 };
        let weight = setup.derive(&[(slot, &item, line)]).max_weight - bare;
        assert_eq!(weight, expected, "slot {slot}");
        added += usize::from(!skipped);
    }
    assert_eq!(added, 29);
    let two = setup.derive(&[(1, &item, line), (4, &item, line)]);
    assert_eq!(two.max_weight - bare, 300);
}

/// A total whose limit row is missing is 0: the body reads a limit of 0 then (`0x145779770`).
#[test]
fn a_missing_limit_row_gives_nothing() {
    let mut setup = Setup::new();
    let cap = armour(1, 7, 0);
    let line = socketed(
        &cap,
        &[
            rune(ERuinType::Flameresistance, 10),
            rune(ERuinType::Expbonus, 10),
            rune(ERuinType::Maxweightbonus, 10),
            rune(ERuinType::Hpbonus, 10),
        ],
    );
    let read = |setup: &Setup| {
        let d = setup.derive(&[(1, &cap, line)]);
        (
            d.resistances.fire,
            d.gear.experience_gain,
            d.gear.max_weight,
            d.item_max_health,
        )
    };
    assert_eq!(read(&setup), (10, 10, 10, 10));
    setup.limits = BonusLimitTable::default();
    assert_eq!(read(&setup), (0, 0, 0, 10), "the HP bonus has no limit");
}

/// K329: a one-hand weapon's Arcstone counts only in the left hand. The one-hand table of timed runes
/// (`DT_WeaponOneHandRuneValue_Expirated`) limits every bonus to the left hand, so the rune it writes
/// adds nothing to a sword in the right hand (6) and its value to the same sword in the left (8).
#[test]
fn k329_a_one_hand_arcstone_counts_in_the_left_hand_only() {
    use ro_protocol::enums::ERuinFlagType;
    const ARCSTONE_HP: i32 = 20;
    const THIRTY_DAYS_S: i64 = 30 * 24 * 60 * 60;
    let setup = Setup::new();
    // A one-handed sword (kind 21, slot code 0: either hand).
    let sword = crate::item_rows::def(4, |d| {
        d.item.kind = 21;
        d.item.slot = 0;
    });
    let arcstone = RuneSlot {
        is_empty: true,
        flag: ERuinFlagType::Expirated,
        limited: ERuinLimitedSlotType::LeftHand,
        expiration_time: i32::try_from(NOW + THIRTY_DAYS_S).unwrap(),
        ..rune(ERuinType::Hpbonus, ARCSTONE_HP)
    };
    let hp = |slot: u16| {
        setup
            .derive(&[(slot, &sword, socketed(&sword, &[arcstone]))])
            .item_max_health
    };
    assert_eq!(hp(6), 0, "right hand");
    assert_eq!(hp(8), ARCSTONE_HP, "left hand");
}
