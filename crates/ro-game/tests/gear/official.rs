//! The official Priest of 2026-12-12 (level 82): the equipment records of its self spawn (s2c
//! 0x03/0x01, read from the capture's uncompressed content) against the totals of its s2c 0x13/0x02 of
//! the same login. The rows are those of build 2026-12-04.

use ro_content::{BonusLimitTable, ItemDef, PlayerClass, SetBonus, SetBonusTable};
use ro_game::player::stats::DerivedStats;

use crate::Setup;
use crate::item_rows::{def, instance};

/// One worn item: slot, id, slot code, kind, set, gear score of a priest, defence, STR, STA, INT, HP,
/// MP, durability left.
type Worn = (
    u16,
    i32,
    i32,
    i32,
    u8,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
    i32,
);

const WORN: [Worn; 12] = [
    (0, 310_693_125, 10, 91, 112, 80, 0, 0, 10, 0, 26, 52, 1),
    (1, 281_003_017, 7, 240, 0, 62, 29, 9, 0, 0, 0, 0, 7531),
    (2, 310_693_125, 10, 91, 112, 80, 0, 0, 10, 0, 26, 52, 1),
    (3, 320_850_129, 11, 92, 112, 85, 0, 0, 9, 0, 70, 70, 1),
    (4, 281_001_017, 5, 240, 0, 82, 45, 9, 0, 0, 0, 0, 7531),
    (6, 146_110_047, 3, 42, 0, 1145, 0, 0, 0, 0, 0, 0, 10_539),
    (7, 340_512_114, 14, 94, 0, 120, 0, 0, 8, 8, 80, 40, 1),
    (9, 330_240_257, 12, 93, 112, 80, 0, 0, 9, 0, 48, 48, 1),
    (10, 281_002_017, 6, 240, 0, 74, 39, 9, 0, 0, 0, 0, 7531),
    (11, 330_121_258, 12, 93, 117, 85, 0, 0, 10, 0, 40, 40, 1),
    (12, 281_004_017, 8, 240, 0, 48, 17, 9, 0, 0, 0, 0, 7531),
    (13, 281_005_017, 9, 240, 0, 48, 17, 9, 0, 0, 0, 0, 7531),
];

/// The content row and the durability left of one worn item.
fn row(worn: &Worn) -> (u16, ItemDef, i32) {
    let &(slot, id, code, kind, set, score, ac, strength, stamina, intelligence, hp, mp, left) =
        worn;
    let row = def(id, |d| {
        d.item.slot = code;
        d.item.kind = kind;
        d.item.defense = ac;
        d.item.strength_bonus = strength;
        d.item.stamina_bonus = stamina;
        d.item.intelligence_bonus = intelligence;
        d.item.maximum_health_bonus = hp;
        d.item.maximum_mana_bonus = mp;
        d.damage = if slot == 6 { 156 } else { 0 };
        d.gear.set_number = set;
        d.gear.scores = [0, 0, 0, score];
    });
    (slot, row, left)
}

/// The recalc of the Priest wearing the items of [`WORN`] but the one in slot `without`.
fn priest(without: Option<u16>) -> DerivedStats {
    let rows: Vec<_> = WORN
        .iter()
        .filter(|worn| Some(worn.0) != without)
        .map(row)
        .collect();
    let worn: Vec<_> = rows
        .iter()
        .map(|(slot, row, left)| (*slot, row, instance(1, row, *left)))
        .collect();
    let mut setup = Setup::new();
    setup.limits = BonusLimitTable::new([(40, 60), (42, 25), (54, 5000), (55, 50), (56, 300)]);
    setup.sets = SetBonusTable::new(
        [
            // `Earthshaker (+7)` itself.
            (
                146_110_047,
                SetBonus {
                    warrior_attack_bonus: 4,
                    ..SetBonus::default()
                },
            ),
            // `Acc_vitality_|Earring|Earring|Ring|Neck|`.
            (
                1_300_224,
                SetBonus {
                    defense_bonus: 60,
                    maximum_weight_bonus: 250,
                    ..SetBonus::default()
                },
            ),
        ],
        [],
    );
    setup.derive(&worn)
}

// covers: tcp:0x13:char_state_attr_delta
#[test]
fn the_official_priests_totals_come_out_of_its_worn_items() {
    let d = priest(None);
    assert_eq!(d.gear.gear_score, 1989);
    assert_eq!((d.total_hit, d.total_ac), (1332, 341));
    assert_eq!((d.max_health, d.max_mana), (4154, 3336));
    assert_eq!(
        (d.item_max_health, d.item_max_mana, d.item_ac),
        (290, 302, 207)
    );
    let stats = d.item_stats;
    assert_eq!(
        (stats.strength, stats.stamina, stats.intelligence),
        (45, 56, 8)
    );
    assert_eq!((d.gear.max_weight, d.max_weight), (250, 19_350));
    let against = d.gear.attack_against();
    assert_eq!((against.warrior, against.rogue), (4, 0));
}

/// One armour piece less: the official maximum weight falls from 19350 to 18900 (STR −9 at 50 each).
#[test]
fn an_armour_piece_less_gives_the_official_lower_weight() {
    assert_eq!(priest(Some(13)).max_weight, 18_900);
}

/// One piece of the Vitality set less: its 60 defence and 250 weight go with it.
#[test]
fn a_set_piece_less_takes_the_whole_set_bonus() {
    let d = priest(Some(3));
    assert_eq!((d.item_ac, d.gear.max_weight), (147, 0));
}

/// The captured gear score of the level-57 Priest, 180: earring 80, necklace 20, belt 80 and no score
/// on the rest (s2c 0x03/0x01 and 0x13/0x02 of `tcp-frames.jsonl`).
#[test]
fn the_level_57_priests_score_is_the_sum_of_its_jewelry() {
    let rows: Vec<(u16, ItemDef)> = [(0, 80), (1, 0), (3, 20), (6, 0), (7, 80), (9, 0)]
        .into_iter()
        .map(|(slot, score)| {
            let row = def(i32::from(slot) + 1, |d| d.gear.scores[3] = score);
            (slot, row)
        })
        .collect();
    let worn: Vec<_> = rows
        .iter()
        .map(|(slot, row)| (*slot, row, instance(1, row, 1)))
        .collect();
    assert_eq!(Setup::new().derive(&worn).gear.gear_score, 180);
}

/// The class column, the halved left-hand weapon and the item's score bonus (`0x1457BF640`).
#[test]
fn the_item_score_follows_the_class_the_hand_and_the_score_bonus() {
    let score = |class, slot, kind, scores: [i32; 4], bonus| {
        let row = def(1, |d| {
            d.item.kind = kind;
            d.gear.scores = scores;
            d.gear.score_bonus = bonus;
        });
        let mut setup = Setup::new();
        setup.class = class;
        let d = setup.derive(&[(slot, &row, instance(1, &row, 1))]);
        d.gear.gear_score
    };
    let all = [101, 203, 305, 407];
    for (class, right, left) in [
        (PlayerClass::Warlord, 101, 50),
        (PlayerClass::BountyHunter, 203, 101),
        (PlayerClass::Archmage, 305, 152),
        (PlayerClass::Paladin, 407, 203),
    ] {
        assert_eq!(score(class, 6, 21, all, 0), right, "{class:?}");
        assert_eq!(score(class, 8, 21, all, 0), left, "{class:?} left hand");
        assert_eq!(score(class, 8, 60, all, 0), right, "{class:?} shield");
    }
    // A bow in the left hand keeps a rogue's score only.
    assert_eq!(score(PlayerClass::BountyHunter, 8, 70, all, 0), 203);
    assert_eq!(score(PlayerClass::Warlord, 8, 70, all, 0), 50);
    // A left-hand score below 1 is 0, a right-hand one stays.
    assert_eq!(score(PlayerClass::Paladin, 8, 21, [-9; 4], 30), 30);
    assert_eq!(score(PlayerClass::Paladin, 6, 21, [-9; 4], 30), 21);
    // `effect2` up to 9999 counts, above it is an item id; the total is never negative.
    assert_eq!(score(PlayerClass::Paladin, 6, 21, all, 9999), 407 + 9999);
    assert_eq!(score(PlayerClass::Paladin, 6, 21, all, 10_000), 407);
    assert_eq!(score(PlayerClass::Paladin, 6, 21, [0; 4], -20), 0);
}

/// The worn bags' `Duration` column is a weight bonus (`0x1457BE4AA`: `mov eax, [row+0x48]; add
/// [player+0x130C], eax` for the slots of the mask `0x1000980000`); they add no stats.
#[test]
fn a_worn_bag_raises_the_maximum_weight() {
    let bag = def(1, |d| {
        d.item.duration = 400;
        d.item.maximum_health_bonus = 99;
    });
    let setup = Setup::new();
    let bare = setup.derive(&[]).max_weight;
    for slot in [19, 20, 23, 36] {
        let d = setup.derive(&[(slot, &bag, instance(1, &bag, 1))]);
        assert_eq!((d.max_weight - bare, d.item_max_health), (400, 0), "{slot}");
    }
    let elsewhere = setup.derive(&[(18, &bag, instance(1, &bag, 1))]);
    assert_eq!(elsewhere.max_weight, bare);
}
