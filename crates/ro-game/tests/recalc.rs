//! The port of the client's stat recalc (plan Phase 3 Task 22, K141): the captured anchors, the
//! computed hit-rate vectors, and one hand-computed vector per branch of the body.
//!
//! Sources: `docs/phase-3/formulas-attack-defence.md` (`fad`) §1 and its anchors §1.9;
//! `docs/phase-3/blockers.md` "Step 1 — group 2 CONFIRMED" (maximum HP and MP). The expected
//! values of the branch vectors are computed by hand from `fad` §1.4–§1.6 in the comments; each
//! is chosen away from an integer boundary of the single-precision sums.

#![allow(
    clippy::unwrap_used,
    clippy::expect_used,
    clippy::panic,
    clippy::indexing_slicing,
    reason = "test code"
)]

#[path = "common/item_rows.rs"]
mod item_rows;

use item_rows::{armour, club, def, instance};
use ro_content::{
    BonusLimitTable, ClassCoefficient, ItemDef, PlayerClass, Race, RuneScoreTable, SetBonusTable,
};
use ro_game::combat::stats::ExternalBonuses;
use ro_game::item::ItemInstance;
use ro_game::player::stats::{DerivedStats, RecalcInput, RecalcTerms, WornItem, recalc};
use ro_game::player::{PlayerError, Stats};
use ro_protocol::enums::{ItemFlag, PlayerResHpType};

/// `LevelCap` (`0x14BEEB660`, content `0023`): the bound of the warrior passive.
const LEVEL_CAP: u8 = 85;

/// Class 112 (`Paladin`) of `content.class_coefficient`, the whole row as the client's `COEFFICIENT` table
/// holds it (`dump_ram_COEFFICIENT.jsonl`, builds 2026-12-04 and 2026-12-17; P4-C39) (`fad` §1.9: `club` 0.00025, `Ac` 1.0,
/// `Hitrate` = `Evasionrate` = 0.015; `hp` = `mp` 0.0015, `SP` 0; class_coefficient.md sample row).
fn paladin() -> ClassCoefficient {
    ClassCoefficient {
        class_code: 112,
        short_sword: 0.0,
        sword: 0.00025,
        axe: 0.0,
        club: 0.00025,
        spear: 0.0,
        pole: 0.0001,
        staff: 0.00015,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: 0.0015,
        intelligence_mana_factor: 0.0015,
        stamina_mana_factor: 0.0,
        defense_factor: 1.0,
        hit_rate: 0.015,
        evasion_rate: 0.015,
    }
}

/// A class factor row of `class` with no weapon factor.
fn bare_class(class: PlayerClass, hp: f32, mp: f32, sp: f32) -> ClassCoefficient {
    ClassCoefficient {
        class_code: i32::from(u8::from(class)),
        short_sword: 0.0,
        sword: 0.0,
        axe: 0.0,
        club: 0.0,
        spear: 0.0,
        pole: 0.0,
        staff: 0.0,
        bow: 0.0,
        jamadar: 0.0,
        health_factor: hp,
        intelligence_mana_factor: mp,
        stamina_mana_factor: sp,
        defense_factor: 1.0,
        hit_rate: 0.0,
        evasion_rate: 0.0,
    }
}

/// What the recalc reads of one character.
struct Character {
    class: PlayerClass,
    coefficient: ClassCoefficient,
    level: i32,
    stats: Stats,
    shield_defense_rate: i32,
    limits: BonusLimitTable,
    terms: RecalcTerms,
}

impl Character {
    fn new(class: PlayerClass, coefficient: ClassCoefficient, level: i32, stats: [i32; 5]) -> Self {
        Self {
            class,
            coefficient,
            level,
            stats: Stats {
                strength: stats[0],
                stamina: stats[1],
                dexterity: stats[2],
                intelligence: stats[3],
                charisma: stats[4],
            },
            shield_defense_rate: 100,
            limits: BonusLimitTable::new([(40, 60), (55, 50), (56, 300)]),
            terms: RecalcTerms::neutral(true, LEVEL_CAP),
        }
    }

    /// The recalc with `worn` = (slot, item, the instance worn there).
    fn try_derive_with(
        &self,
        worn: &[(u16, &ItemDef, ItemInstance)],
    ) -> Result<DerivedStats, PlayerError> {
        let worn_items: Vec<WornItem<'_>> = worn
            .iter()
            .map(|(slot, d, inst)| WornItem {
                slot: *slot,
                instance: inst,
                def: d,
            })
            .collect();
        recalc(&RecalcInput {
            class: self.class,
            coefficient: &self.coefficient,
            shield_defense_rate: self.shield_defense_rate,
            bonus_limits: &self.limits,
            set_bonuses: &SetBonusTable::default(),
            rune_scores: &RuneScoreTable::default(),
            external: &ExternalBonuses::default(),
            now_unix_s: 0,
            level: self.level,
            race: Race::OrcPriestMale,
            stats: self.stats,
            posture: PlayerResHpType::PlayerUserStanding,
            worn: &worn_items,
            terms: &self.terms,
            awake: None,
        })
    }

    /// The recalc with `worn` = (slot, item, its instance's duration).
    fn try_derive(&self, worn: &[(u16, &ItemDef, i32)]) -> Result<DerivedStats, PlayerError> {
        let with: Vec<(u16, &ItemDef, ItemInstance)> = worn
            .iter()
            .enumerate()
            .map(|(i, (slot, d, duration))| {
                (
                    *slot,
                    *d,
                    instance(100 + i64::try_from(i).unwrap(), d, *duration),
                )
            })
            .collect();
        self.try_derive_with(&with)
    }

    fn derive(&self, worn: &[(u16, &ItemDef, i32)]) -> DerivedStats {
        self.try_derive(worn).unwrap()
    }
}

/// P57 of `observation-offline.md` §1.1 / §7.1: a level-57 Paladin, base 228/60/55/75/50.
fn p57() -> Character {
    Character::new(PlayerClass::Paladin, paladin(), 57, [228, 60, 55, 75, 50])
}

/// P82 (offline §1.1, official session 2026-12-12 §1): a level-82 Paladin, base 255/152/55/75/50.
fn p82() -> Character {
    Character::new(PlayerClass::Paladin, paladin(), 82, [255, 152, 55, 75, 50])
}

/// P57's ring: the item bonuses STR 16, DEX 5, INT 4 of every captured P57 0x13/0x02.
fn p57_ring() -> ItemDef {
    def(330_150_025, |d| {
        d.item.slot = 12;
        d.item.strength_bonus = 16;
        d.item.dexterity_bonus = 5;
        d.item.intelligence_bonus = 4;
    })
}

// ================================================================================ the anchors

/// The seven captured anchors (`fad` §1.9, K141 porting rule 8): attack 511 (club 88), 649 (club
/// 116), 85 (unarmed) of P57 and 1332 of P82; defence 136 (cap, vest, gloves), 184 (+ pants and
/// boots) of P57 and 341 of P82; with the intermediate weapon damage `D`.
// covers: tcp:0x13:char_state_attr_delta
#[test]
fn recalc_matches_the_seven_captured_anchors() {
    let c = p57();
    let ring = p57_ring();
    let (cap, vest, gloves) = (armour(1, 7, 25), armour(2, 5, 30), armour(3, 8, 24));
    let (pants, boots) = (armour(4, 6, 24), armour(5, 9, 24));
    let club_88 = club(974_190_236, 88, 100, 100);
    let club_116 = club(974_190_238, 116, 150, 150);
    let upper = [
        (9u16, &ring, 1),
        (1, &cap, 5855),
        (4, &vest, 5855),
        (12, &gloves, 5855),
    ];

    let armed = |weapon: &ItemDef| {
        let mut worn = upper.to_vec();
        worn.push((6, weapon, 12_000));
        c.derive(&worn)
    };
    let d = armed(&club_88);
    assert_eq!((d.weapon_damage, d.hand_attack), (88, 88), "D of fad 1.9");
    assert_eq!(d.total_hit, 511);
    assert_eq!(d.total_ac, 136);
    assert_eq!(armed(&club_116).total_hit, 649);
    let unarmed = c.derive(&upper);
    assert_eq!(unarmed.weapon_damage, 3, "the floor D = 3");
    assert_eq!(unarmed.total_hit, 85);
    let mut full = upper.to_vec();
    full.extend([(10u16, &pants, 5855), (13, &boots, 5855)]);
    assert_eq!(c.derive(&full).total_ac, 184);

    // P82: Earthshaker (+7.1), `Damage` 156, kind 42; the items' AC 207 and STR 45, STA 56, INT 8.
    let earthshaker = club(146_110_047, 156, 0, 0);
    let rest = def(7, |d| {
        d.item.slot = 5;
        d.item.defense = 207;
        d.item.strength_bonus = 45;
        d.item.stamina_bonus = 56;
        d.item.intelligence_bonus = 8;
        d.item.maximum_health_bonus = 290;
        d.item.maximum_mana_bonus = 302;
    });
    let p = p82();
    let d = p.derive(&[(6, &earthshaker, 10_534), (4, &rest, 9000)]);
    assert_eq!(d.weapon_damage, 156);
    assert_eq!(d.total_hit, 1332);
    assert_eq!(d.total_ac, 341, "(82 + 207) + (152 - 100): no 1.18");
    // Session B, frame 207270: the unequip of the weapon shows 113 (D 3, c 0; "Damage 1" gives 109).
    assert_eq!(p.derive(&[(4, &rest, 9000)]).total_hit, 113);
}

/// Hit rate and evasion (`fad` §1.7): 52.3 (`0x42513333`) for P57 with DEX 55 + 5, 68.65
/// (`0x42894CCD`) for P82 with DEX 55: computed vectors, bit for bit.
#[test]
fn hit_rate_and_evasion_match_the_computed_vectors() {
    let ring = p57_ring();
    let d = p57().derive(&[(9, &ring, 1)]);
    assert_eq!(d.hit_rate.to_bits(), 0x4251_3333, "{}", d.hit_rate);
    assert_eq!(d.evasion_rate.to_bits(), 0x4251_3333);
    let d = p82().derive(&[]);
    assert_eq!(d.hit_rate.to_bits(), 0x4289_4CCD, "{}", d.hit_rate);
    assert_eq!(d.evasion_rate.to_bits(), 0x4289_4CCD);
    // The amount byte is divided as an integer: 199 is still 1, 99 is 0.
    let mut c = p82();
    c.terms.hit_rate_amount = 199;
    assert_eq!(c.derive(&[]).hit_rate.to_bits(), 0x4289_4CCD);
    c.terms.hit_rate_amount = 99;
    assert_eq!(c.derive(&[]).hit_rate, 0.0);
}

/// Maximum HP and MP (`ComputeMaxHP` `0x1457BE520`, `ComputeMaxMP` `0x1457BE870`): 666 and 3864,
/// 1814 and 3034; with the item terms 766, 4154, 1914, 3336 (blockers.md group 2 CONFIRMED).
#[test]
fn max_hp_and_mp_match_the_captured_anchors() {
    let ring = p57_ring();
    let c = p57();
    let bare = c.derive(&[(9, &ring, 1)]);
    assert_eq!((bare.max_health, bare.max_mana), (666, 1814));
    let weapon = club(974_190_236, 88, 100, 100);
    let armed = c.derive(&[(9, &ring, 1), (6, &weapon, 12_000)]);
    assert_eq!((armed.max_health, armed.max_mana), (766, 1914));
    let rest = def(7, |d| {
        d.item.slot = 5;
        d.item.stamina_bonus = 56;
        d.item.intelligence_bonus = 8;
        d.item.maximum_health_bonus = 290;
        d.item.maximum_mana_bonus = 302;
    });
    let p = p82().derive(&[(4, &rest, 9000)]);
    // 208 / 5 as a float would give 3865 and 4155: the integer division is proven.
    assert_eq!((p.max_health, p.max_mana), (4154, 3336));
    assert_eq!(
        (
            p.item_max_health,
            p.item_max_mana,
            p.max_health - 290,
            p.max_mana - 302
        ),
        (290, 302, 3864, 3034)
    );
    // Session B: P82's first 0x08/0x01 is 2822, the MP without any item (M = 75 + 30).
    assert_eq!(p82().derive(&[]).max_mana, 2822);
}

/// The Phase 1 level-1 characters stay green (character-values.md §3b; captured): maximum HP, MP
/// and weight and the defence of the four families; the attack is now the port's (`D = 3`, `c =
/// 0`; the Phase 1 value 3 was a guess, K98 O-6).
#[test]
fn phase_one_level_one_values_stay() {
    for (class, coefficient, stats, (hp, mp, weight, attack)) in [
        (
            PlayerClass::Warlord,
            bare_class(PlayerClass::Warlord, 0.0026, 0.0, 0.003),
            [70, 70, 60, 50, 40],
            (41, 21, 3550, 4),
        ),
        (
            PlayerClass::BountyHunter,
            bare_class(PlayerClass::BountyHunter, 0.0015, 0.0, 0.003),
            [60, 55, 70, 55, 50],
            (36, 16, 3050, 3),
        ),
        (
            PlayerClass::Archmage,
            bare_class(PlayerClass::Archmage, 0.0010, 0.0018, 0.0),
            [50, 40, 50, 75, 50],
            (32, 62, 2550, 4),
        ),
        (
            PlayerClass::Paladin,
            bare_class(PlayerClass::Paladin, 0.0015, 0.0015, 0.0),
            [50, 60, 55, 75, 50],
            (38, 62, 2550, 4),
        ),
    ] {
        let d = Character::new(class, coefficient, 1, stats).derive(&[]);
        assert_eq!(
            (d.max_health, d.max_mana, d.max_weight, d.total_hit),
            (hp, mp, weight, attack),
            "{class:?}"
        );
        assert_eq!(d.total_ac, 1);
    }
    // P57's weight (frame 1490): (228 + 16 + 57) x 50.
    assert_eq!(p57().derive(&[(9, &p57_ring(), 1)]).max_weight, 15_050);
}

// ================================================================================ step 1: item sums

/// `m_sItemHitrate` and `m_sItemEvasionrate` start at 100 before the item columns (`fad` §1.2).
#[test]
fn item_hit_rate_starts_at_one_hundred() {
    let c = p82();
    let bare = c.derive(&[]);
    assert_eq!((bare.item_hit_rate, bare.item_evasion_rate), (100, 100));
    let sharp = def(8, |d| {
        d.item.slot = 3;
        d.hit_rate = 20;
        d.evasion_rate = 1;
    });
    let d = c.derive(&[(3, &sharp, 100)]);
    assert_eq!((d.item_hit_rate, d.item_evasion_rate), (120, 101));
    // ((0.015 x 82 x 55) + 1) x 120 x 0.01 = 82.38.
    assert_eq!(
        d.hit_rate,
        (((0.015f32 * 82.0) * 55.0) + 1.0) * 120.0 * (1.0 * 0.01)
    );
}

/// A shield whose class category differs from the wearer's counts `idiv(ShieldDefenseRate × Ac,
/// 100)` (`fad` §1.2; `CLASS_REDUCE`: rogue 50, the others 100).
#[test]
fn shield_of_another_class_counts_its_reduced_defence() {
    let shield = def(9, |d| {
        d.item.kind = 60;
        d.item.slot = 2;
        d.item.defense = 41;
    });
    let mut rogue = Character::new(
        PlayerClass::BountyHunter,
        bare_class(PlayerClass::BountyHunter, 0.0015, 0.0, 0.003),
        10,
        [60, 60, 60, 50, 50],
    );
    rogue.shield_defense_rate = 50;
    // Class 0 is category 0, not the rogue's 2: idiv(50 x 41, 100) = 20.
    assert_eq!(rogue.derive(&[(8, &shield, 100)]).item_ac, 20);
    let own = def(10, |d| {
        d.item.kind = 60;
        d.item.slot = 2;
        d.item.defense = 41;
        d.item.class_code = 2;
    });
    assert_eq!(rogue.derive(&[(8, &own, 100)]).item_ac, 41, "own category");
    // A priest (rate 100) keeps the whole Ac.
    assert_eq!(p82().derive(&[(8, &shield, 100)]).item_ac, 41);
}

/// The bonus limits bound the item sums (`fad` §1.3): id 55 the six weapon-kind fields (the
/// jamadar excluded), id 56 the six resistances.
#[test]
fn item_sums_are_bounded_by_the_bonus_limits() {
    let piece = |id, slot| {
        def(id, |d| {
            d.item.slot = slot;
            d.weapon_defense.sword = 35;
            d.weapon_defense.jamadar = 40;
            d.fire_resistance = 200;
            d.curse_resistance = 7;
        })
    };
    let (a, b) = (piece(11, 5), piece(12, 6));
    let d = p82().derive(&[(4, &a, 100), (10, &b, 100)]);
    assert_eq!(d.weapon_defense.sword, 50, "70 bounded by id 55");
    assert_eq!(d.weapon_defense.jamadar, 80, "the jamadar is not bounded");
    assert_eq!(d.resistances.fire, 300, "400 bounded by id 56");
    assert_eq!(
        d.resistances.disease, 14,
        "CurseR feeds the disease resistance"
    );
}

/// An item counts only under the five conditions of `fad` §1.2: duration left (or flag 14, kind
/// 252/255), a row, the usable test, the weapons not disabled, not a bag or tool slot (19, 20,
/// 23–30, 36).
#[test]
fn unusable_or_broken_item_adds_nothing() {
    let c = p82();
    let base = c.derive(&[]).item_ac;
    let piece = |edit: fn(&mut ItemDef)| {
        def(13, |d| {
            d.item.slot = 5;
            d.item.defense = 30;
            edit(d);
        })
    };
    let counted = piece(|_| {});
    assert_eq!(
        c.derive(&[(4, &counted, 100)]).item_ac,
        base + 30,
        "vacuum guard"
    );
    assert_eq!(c.derive(&[(4, &counted, 0)]).item_ac, base, "broken");
    let level = piece(|d| d.item.required_level = 83);
    assert_eq!(c.derive(&[(4, &level, 100)]).item_ac, base, "level");
    let ceiling = piece(|d| d.required_maximum_level = 81);
    assert_eq!(c.derive(&[(4, &ceiling, 100)]).item_ac, base, "level max");
    let race = piece(|d| d.item.race_code = 10);
    assert_eq!(c.derive(&[(4, &race, 100)]).item_ac, base, "race");
    let class = piece(|d| d.item.class_code = 1);
    assert_eq!(c.derive(&[(4, &class, 100)]).item_ac, base, "class");
    let strength = piece(|d| d.required_strength = 256);
    assert_eq!(c.derive(&[(4, &strength, 100)]).item_ac, base, "STR");
    let kind = piece(|d| d.item.kind = 255);
    assert_eq!(
        c.derive(&[(4, &kind, 0)]).item_ac,
        base + 30,
        "kind 255 counts without duration"
    );
    for slot in [19, 20, 23, 24, 29, 30, 36] {
        assert_eq!(
            c.derive(&[(slot, &counted, 100)]).item_ac,
            base,
            "bag or tool slot {slot}"
        );
    }
    // The slots around them count.
    for slot in [18, 21, 22, 31, 35] {
        assert_eq!(
            c.derive(&[(slot, &counted, 100)]).item_ac,
            base + 30,
            "slot {slot}"
        );
    }
}

/// Condition 1: an item without duration counts when its flag is 14 (`fad` §1.2).
#[test]
fn flag_14_counts_without_duration() {
    let c = p82();
    let base = c.derive(&[]).item_ac;
    let piece = armour(14, 5, 30);
    let mut flagged = instance(1, &piece, 0);
    assert_eq!(
        c.try_derive_with(&[(4, &piece, flagged)]).unwrap().item_ac,
        base,
        "vacuum guard: without the flag it is broken"
    );
    // Protecting the item changes nothing about it (K193 (1)).
    for (flag, code) in [
        (ItemFlag::ItemFlagNft, 14),
        (ItemFlag::ItemFlagSealedNft, 114),
    ] {
        flagged.flag = flag;
        assert_eq!(u8::from(flagged.flag), code);
        assert_eq!(
            c.try_derive_with(&[(4, &piece, flagged)]).unwrap().item_ac,
            base + 30,
            "{flag:?}"
        );
    }
}

/// Condition 4 and `fad` §1.4: with the weapons disabled (`m_bWeaponsDisabled`) a weapon in slot 6
/// or 8 adds nothing and gives no `D` (the floor 3), a shield and the armour still count.
#[test]
fn weapons_disabled_drop_the_weapons_but_not_a_shield() {
    let sword = def(15, |d| {
        d.item.kind = 21;
        d.item.slot = 1;
        d.damage = 51;
        d.item.strength_bonus = 5;
        d.item.maximum_health_bonus = 50;
    });
    let shield = def(16, |d| {
        d.item.kind = 60;
        d.item.slot = 2;
        d.item.defense = 20;
    });
    let vest = armour(17, 5, 30);
    let worn = [(6u16, &sword, 100), (8, &shield, 100), (4, &vest, 100)];
    let mut c = warlord(10, [60, 60, 60, 50, 50]);
    let armed = c.derive(&worn);
    assert_eq!(
        (
            armed.weapon_damage,
            armed.item_stats.strength,
            armed.item_max_health,
            armed.item_ac
        ),
        (51, 5, 50, 50),
        "vacuum guard: the sword counts"
    );
    c.terms.weapons_disabled = true;
    let disabled = c.derive(&worn);
    assert_eq!(
        (
            disabled.weapon_damage,
            disabled.item_stats.strength,
            disabled.item_max_health,
            disabled.item_ac
        ),
        (3, 0, 0, 50)
    );
}

// ================================================================================ step 2: D and c

/// A Warlord (warrior) whose weapon factors are `short_sword` 0.003, `sword` 0.002 and `bow`
/// 0.001.
fn warlord(level: i32, stats: [i32; 5]) -> Character {
    Character::new(
        PlayerClass::Warlord,
        armed_class(PlayerClass::Warlord),
        level,
        stats,
    )
}

fn armed_class(class: PlayerClass) -> ClassCoefficient {
    let mut c = bare_class(class, 0.0026, 0.0018, 0.003);
    c.short_sword = 0.003;
    c.sword = 0.002;
    c.bow = 0.001;
    c
}

/// A sword (`Kind` 21) of `Damage` 51.
fn sword() -> ItemDef {
    def(90, |d| {
        d.item.kind = 21;
        d.item.slot = 1;
        d.damage = 51;
    })
}

/// A dagger (`Kind` 11) of `Damage` 31.
fn dagger() -> ItemDef {
    def(91, |d| {
        d.item.kind = 11;
        d.item.slot = 2;
        d.damage = 31;
    })
}

/// The bow of `fad` §1.4 in the left hand replaces `D` and `c`: a level-10 Warlord, STR 60 (`S +
/// 40` = 100), sword right and bow (`Kind` 70, `Damage` 31) left: `D` = 31, `c` = `bow` 0.001;
/// x = 31 × 0.001 × 10 × 60 = 18.6, y = 100 × 31 × 0.005 = 15.5, t = 34, + 3 = 37.
#[test]
fn a_bow_in_the_left_hand_replaces_the_weapon_damage_and_factor() {
    let bow = def(92, |d| {
        d.item.kind = 70;
        d.item.slot = 2;
        d.damage = 31;
    });
    let sword = sword();
    let d = warlord(10, [60, 60, 60, 50, 50]).derive(&[(6, &sword, 100), (8, &bow, 100)]);
    assert_eq!(
        (d.weapon_damage, d.hand_attack),
        (31, 51),
        "the right hand's D stays in m_HandAttack"
    );
    assert_eq!(d.total_hit, 37);
}

/// Another weapon in the left hand adds `(i16) idiv(add + L.Damage, 2)` and keeps the right hand's
/// factor: sword 51 right, dagger 31 left: `D` = 51 + 15 = 66, `c` = `sword` 0.002; x = 66 ×
/// 0.002 × 600 = 79.2, y = 6600 × 0.005 = 33, t = 112, + 3 = 115.
#[test]
fn a_left_weapon_adds_half_its_damage() {
    let (sword, dagger) = (sword(), dagger());
    let d = warlord(10, [60, 60, 60, 50, 50]).derive(&[(6, &sword, 100), (8, &dagger, 100)]);
    assert_eq!((d.weapon_damage, d.hand_attack), (66, 51));
    assert_eq!(d.total_hit, 115);
}

/// A priest ignores the left hand (`fad` §1.4): P82 with sword 51 right, dagger 31 left: `D` 51.
#[test]
fn a_priest_ignores_the_left_hand() {
    let (sword, dagger) = (sword(), dagger());
    let p = p82();
    assert_eq!(p.derive(&[(6, &sword, 100)]).weapon_damage, 51);
    assert_eq!(
        p.derive(&[(6, &sword, 100), (8, &dagger, 100)])
            .weapon_damage,
        51
    );
}

/// Without any right-hand row the left weapon gives the factor, but not to a warrior (`fad` §1.4):
/// dagger 31 left only, `D` = 15; an Archmage (category 3) takes `c` = `short_sword` 0.003: x =
/// 15 × 0.003 × 600 = 27, y = 1500 × 0.005 = 7.5, t = 34, + 3 = 37; a Warlord keeps `c` = 0:
/// t = 7, + 3 = 10.
#[test]
fn without_a_right_hand_row_the_left_weapon_gives_the_factor_but_not_to_a_warrior() {
    let dagger = dagger();
    let mage = Character::new(
        PlayerClass::Archmage,
        armed_class(PlayerClass::Archmage),
        10,
        [60, 60, 60, 50, 50],
    );
    let d = mage.derive(&[(8, &dagger, 100)]);
    assert_eq!((d.weapon_damage, d.hand_attack, d.total_hit), (15, 0, 37));
    let d = warlord(10, [60, 60, 60, 50, 50]).derive(&[(8, &dagger, 100)]);
    assert_eq!((d.weapon_damage, d.total_hit), (15, 10));
}

/// A weapon whose content row has `Duration` 0 counts half its damage (`fad` §1.4, the row's
/// column, not the instance's): sword 51 → `D` 25; x = 25 × 0.002 × 600 = 30, y = 12.5, t = 42,
/// + 3 = 45.
#[test]
fn a_weapon_row_without_duration_halves_the_damage() {
    let sword = def(93, |d| {
        d.item.kind = 21;
        d.item.slot = 1;
        d.damage = 51;
        d.item.duration = 0;
    });
    let d = warlord(10, [60, 60, 60, 50, 50]).derive(&[(6, &sword, 100)]);
    assert_eq!((d.weapon_damage, d.hand_attack, d.total_hit), (25, 25, 45));
}

/// Unarmed: `D = 3` for every class but the rogue, which has `D = 0`; `c = 0.0` (`fad` §1.4).
#[test]
fn unarmed_weapon_damage_is_three_and_zero_for_a_rogue() {
    assert_eq!(p57().derive(&[]).weapon_damage, 3);
    let rogue = Character::new(
        PlayerClass::BountyHunter,
        bare_class(PlayerClass::BountyHunter, 0.0015, 0.0, 0.003),
        57,
        [60, 60, 228, 50, 50],
    );
    let d = rogue.derive(&[]);
    assert_eq!(d.weapon_damage, 0);
    // A rogue's attack uses DEX and no base-STR term: t = 0, + 3.
    assert_eq!(d.total_hit, 3);
}

/// A weapon at duration 0 stops counting: the weapon damage falls to the floor (`fad` §1.4 needs
/// `Duration > 0`) and its item sums go (`fad` §1.2 condition 1).
#[test]
fn broken_item_stops_counting_in_the_stats() {
    let c = p57();
    let weapon = club(974_190_236, 88, 100, 100);
    let whole = c.derive(&[(6, &weapon, 1)]);
    let broken = c.derive(&[(6, &weapon, 0)]);
    assert_eq!((whole.weapon_damage, broken.weapon_damage), (88, 3));
    assert_eq!(whole.max_health - broken.max_health, 100);
    assert_eq!(broken.total_hit, c.derive(&[]).total_hit);
}

// ================================================================================ step 3: attack, defence

/// `Frenzy` (Phase 4 Task 38c): 25 % more attack, at most its cap, beside another attack buff.
// covers-skill: buff-18
#[test]
fn a_capped_attack_buff_stops_at_its_cap() {
    let armed = club(974_190_236, 88, 100, 100);
    let attack = |edit: fn(&mut RecalcTerms)| {
        let mut c = p57();
        edit(&mut c.terms);
        c.derive(&[(6, &armed, 9000)]).total_hit
    };
    let plain = attack(|_| {});
    assert!(plain > 400, "vacuum guard: {plain}");
    let quarter = plain * 25 / 100;
    assert_eq!(
        attack(|t| {
            t.capped_attack_percent = 25;
            t.attack_gain_cap = 400;
        }),
        plain + quarter
    );
    assert_eq!(
        attack(|t| {
            t.capped_attack_percent = 25;
            t.attack_gain_cap = 50;
            t.final_attack_percent = 120;
        }),
        plain * 120 / 100 + 50
    );
}

/// `baseAP` (`fad` §1.5): STR above 150 adds one attack point each, but STR 160 one less. An
/// unarmed level-1 Warlord with a ring of STR 5 (`D` 3, `c` 0): y = (S + 40) × 3 × 0.005, t = 2
/// for S 155 and 156, 3 for S 164..=166: 150 → 2 + 0 + 3 = 5; 151 → 2 + 1 + 3 = 6; 159 → 3 + 9 +
/// 3 = 15; 160 → 3 + (10 − 1) + 3 = 15; 161 → 3 + 11 + 3 = 17.
#[test]
fn strength_above_150_adds_attack_points() {
    let ring = def(94, |d| {
        d.item.slot = 12;
        d.item.strength_bonus = 5;
    });
    for (strength, attack) in [(150, 5), (151, 6), (159, 15), (160, 15), (161, 17)] {
        let c = warlord(1, [strength, 60, 60, 50, 50]);
        assert_eq!(
            c.derive(&[(9, &ring, 1)]).total_hit,
            attack,
            "STR {strength}"
        );
    }
}

/// A rogue above STA 182 gains a flat 82 defence instead of `STA − 100` (`fad` §1.6): level 10, no
/// item: t = 10; a rogue at STA 183 or 255: 10 + 82 = 92; a Warlord at 183: 93, at 255: 165.
#[test]
fn a_rogue_above_182_stamina_gets_82_defence() {
    let rogue = |stamina| {
        Character::new(
            PlayerClass::BountyHunter,
            bare_class(PlayerClass::BountyHunter, 0.0015, 0.0, 0.003),
            10,
            [60, stamina, 60, 50, 50],
        )
        .derive(&[])
        .total_ac
    };
    assert_eq!((rogue(182), rogue(183), rogue(255)), (92, 92, 92));
    let warrior = |stamina| warlord(10, [60, stamina, 60, 50, 50]).derive(&[]).total_ac;
    assert_eq!((warrior(183), warrior(255)), (93, 165));
}

/// The 16-bit cuts of the attack and the defence wrap (`fad` §1.5 `t = (u16) trunc(x + y)`,
/// §1.6 `t = (i16) trunc(…)`; porting rule 3).
///
/// Attack: a level-85 Warlord, STR 255, sword `Damage` 999 with `sword` 0.01: x = 999 × 0.01 × 85 ×
/// 255 = 216 533.25, y = 295 × 999 × 0.005 = 1473.525, trunc = 218 006, its low 16 bits 21 398, +
/// `baseAP` 105 + 3 = 21 506 (uncut: 218 114). Defence: armour `Ac` 70 000 at level 10: (70 010)
/// cut to `i16` = 4474 (uncut: 70 010).
#[test]
fn the_attack_and_defence_cuts_wrap() {
    let mut c = warlord(85, [255, 60, 60, 50, 50]);
    c.coefficient.sword = 0.01;
    let heavy = def(95, |d| {
        d.item.kind = 21;
        d.item.slot = 1;
        d.damage = 999;
    });
    assert_eq!(c.derive(&[(6, &heavy, 100)]).total_hit, 21_506);
    let plate = armour(96, 5, 70_000);
    let d = warlord(10, [60, 60, 60, 50, 50]).derive(&[(4, &plate, 100)]);
    assert_eq!((d.item_ac, d.total_ac), (70_000, 4474));
}

// ================================================================================ step 5: HP, MP

/// The base of maximum HP is cut to `i16` before the item terms are added as `i32` (R-1 answer 3;
/// porting rule 3): it wraps above 32767, it does not saturate.
#[test]
fn max_hp_and_mp_base_is_cut_to_i16_before_the_item_terms() {
    // hp 0.01, level 85, S = 500: 72250 x 0.5 = 36125 + 4250 + 100 + 20 = 40495 -> -25041.
    let c = Character::new(
        PlayerClass::Paladin,
        bare_class(PlayerClass::Paladin, 0.01, 0.0015, 0.0),
        85,
        [50, 255, 50, 50, 50],
    );
    let bulk = def(20, |d| {
        d.item.slot = 5;
        d.item.stamina_bonus = 245;
        d.item.maximum_health_bonus = 30_000;
    });
    let d = c.derive(&[(4, &bulk, 100)]);
    assert_eq!(
        d.max_health,
        -25_041 + 30_000,
        "wrapped base plus the item term"
    );
    // Without the item term the wrapped base is below 1: the floor 1.
    let thin = def(21, |d| {
        d.item.slot = 5;
        d.item.stamina_bonus = 245;
    });
    assert_eq!(c.derive(&[(4, &thin, 100)]).max_health, 1);
}

/// A class whose intelligence factor is 0 takes the stamina path of MP: `(L × SP + 0.1) × L ×
/// STA + STA / 5`, no `+ 20` (R-1 answer 5).
#[test]
fn stamina_mana_classes_use_the_stamina_path() {
    let warlord = |level, stamina| {
        Character::new(
            PlayerClass::Warlord,
            bare_class(PlayerClass::Warlord, 0.0026, 0.0, 0.003),
            level,
            [70, stamina, 60, 50, 40],
        )
    };
    // Phase 1 level 1 (character-values.md 3b): 0.003 x 70 + 7 + 14 = 21.21 -> 21.
    assert_eq!(warlord(1, 70).derive(&[]).max_mana, 21);
    // 0.003 x 3600 x 101 = 1090.8 + 606 + 20 = 1716.8 -> 1716; an INT term would differ.
    assert_eq!(warlord(60, 101).derive(&[]).max_mana, 1716);
}

/// The stamina path raises its stat to at least 20 (`0x1457BEA69`), where maximum HP raises it to 5.
#[test]
fn the_stamina_path_of_mp_counts_at_least_twenty() {
    let warlord = Character::new(
        PlayerClass::Warlord,
        bare_class(PlayerClass::Warlord, 0.0026, 0.0, 0.003),
        60,
        [70, 10, 60, 50, 40],
    );
    let d = warlord.derive(&[]);
    // (60 x 0.003 + 0.1) x 60 x 20 + 4 = 340; with 10 it would be 170.
    assert_eq!(d.max_mana, 340);
    // 0.0026 x 3600 x 10 + 60 + 20 + 2 = 175.6: the HP keeps 10.
    assert_eq!(d.max_health, 175);
}

/// The bodies work in single precision (`0x1457BE6C0`..`0x1457BE6FA` and the whole MP sum): a value
/// whose exact form is an integer comes out one lower. Computed outside this code with the
/// instructions' order.
#[test]
fn the_vitals_keep_the_single_precision_of_the_bodies() {
    let of = |class, hp, mp, sp, level, stamina, intelligence| {
        Character::new(
            class,
            bare_class(class, hp, mp, sp),
            level,
            [50, stamina, 50, intelligence, 50],
        )
        .derive(&[])
    };
    // Exact: 0.0015 x 576 x 125 + 300 + 25 + 20 = 453.
    let paladin = PlayerClass::Paladin;
    assert_eq!(
        of(paladin, 0.0015, 0.0015, 0.0, 24, 125, 50).max_health,
        452
    );
    // Exact: M = 55 + 30; 0.0015 x 1600 x 85 + 680 + 17 + 20 = 921.
    assert_eq!(of(paladin, 0.0015, 0.0015, 0.0, 40, 50, 55).max_mana, 920);
    // Exact: 0.003 x 400 x 30 + 60 + 6 = 102.
    let warlord = PlayerClass::Warlord;
    assert_eq!(of(warlord, 0.0026, 0.0, 0.003, 20, 30, 50).max_mana, 101);
}

/// Maximum HP stops at 16000 for everyone but a full GM (`m_bAuthority` 0, `0x1457BE778`).
#[test]
fn maximum_hp_stops_at_sixteen_thousand_but_for_a_full_gm() {
    let bulk = |bonus| {
        def(22, |d| {
            d.item.slot = 5;
            d.item.maximum_health_bonus = bonus;
        })
    };
    let mut c = p82();
    let bare = c.derive(&[]).max_health;
    assert!(bare < 16_000, "vacuum guard");
    let at = |c: &Character, bonus| c.derive(&[(4, &bulk(bonus), 100)]).max_health;
    assert_eq!(at(&c, 16_000 - bare), 16_000);
    assert_eq!(at(&c, 16_001 - bare), 16_000);
    assert_eq!(at(&c, 25_000), 16_000);
    // The slot `+0x15FC` is added after the cap (`0x1457BE7C0`).
    c.terms.max_health_after_cap = 70;
    assert_eq!(at(&c, 25_000), 16_070);
    c.terms.max_health_after_cap = 0;
    c.terms.full_gm = true;
    assert_eq!(at(&c, 25_000), bare + 25_000);
}

/// A class with neither mana factor is refused, never given a maximum MP (`ComputeMaxMP` has no
/// third path).
#[test]
fn a_class_without_mana_factor_is_refused() {
    let c = Character::new(
        PlayerClass::Warlord,
        bare_class(PlayerClass::Warlord, 0.001, 0.0, 0.0),
        1,
        [50, 50, 50, 50, 50],
    );
    assert_eq!(
        c.try_derive(&[]),
        Err(PlayerError::NoManaFactor(i32::from(u8::from(
            PlayerClass::Warlord
        ))))
    );
}

/// `S` of maximum HP is capped at 182 for class category 2 (R-1 answer 4): a rogue at base STA
/// 200 has the HP of STA 182; a warrior does not.
#[test]
fn rogue_stamina_is_capped_at_182_for_max_hp() {
    let rogue = |stamina| {
        Character::new(
            PlayerClass::BountyHunter,
            bare_class(PlayerClass::BountyHunter, 0.0015, 0.0, 0.003),
            1,
            [60, stamina, 70, 55, 50],
        )
    };
    // 0.0015 x 182 + 18.2 + 36 + 20 = 74.47 -> 74 (uncapped 200: 80.3 -> 80).
    assert_eq!(rogue(200).derive(&[]).max_health, 74);
    assert_eq!(rogue(182).derive(&[]).max_health, 74);
    let warrior = Character::new(
        PlayerClass::Warlord,
        bare_class(PlayerClass::Warlord, 0.0015, 0.0, 0.003),
        1,
        [60, 200, 70, 55, 50],
    );
    assert_eq!(warrior.derive(&[]).max_health, 80);
}
