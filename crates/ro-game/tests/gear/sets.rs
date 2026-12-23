//! The set rows (`0x14577A550`) and which of them apply (`0x1457BF640`).

use ro_content::{
    BonusLimitTable, ItemDef, SetBonus, SetBonusTable, extra_set_index, piece_weight, set_index,
};
use ro_game::player::stats::DerivedStats;

use crate::item_rows::armour;
use crate::{Setup, socketed};

const SET: u8 = 112;

/// A piece of set [`SET`] with the item slot code `slot_code`.
fn piece(id: i32, slot_code: i32) -> ItemDef {
    let mut def = armour(id, slot_code, 0);
    def.gear.set_number = SET;
    def
}

fn health(value: i32) -> SetBonus {
    SetBonus {
        health_bonus: value,
        ..SetBonus::default()
    }
}

/// Two earrings, then three pieces, then all four: each combination has its own row, and only the row
/// of the pieces worn applies, once; one piece and a combination without a row give nothing.
#[test]
fn a_set_gives_the_one_row_of_the_worn_pieces() {
    let (earring, ring, necklace) = (piece(1, 10), piece(2, 12), piece(3, 11));
    let base = set_index(SET);
    let (e, r, n) = (piece_weight(10), piece_weight(12), piece_weight(11));
    let mut setup = Setup::new();
    setup.sets = SetBonusTable::new(
        [
            (base + 2 * e, health(10)),
            (base + 2 * e + r, health(200)),
            (base + 2 * e + r + n, health(3000)),
        ],
        [],
    );
    let hp = |worn: &[(u16, &ItemDef)]| {
        let worn: Vec<_> = worn
            .iter()
            .map(|(slot, def)| (*slot, *def, socketed(def, &[])))
            .collect();
        setup.derive(&worn).item_max_health
    };
    let full = [(0, &earring), (2, &earring), (9, &ring), (3, &necklace)];
    assert_eq!(hp(&full[..1]), 0, "one piece");
    assert_eq!(hp(&full[..2]), 10, "two pieces");
    assert_eq!(hp(&full[..3]), 200, "three pieces: not 210");
    assert_eq!(hp(&full), 3000, "four pieces: not 3210");
    assert_eq!(hp(&[(0, &earring), (9, &ring)]), 0, "no row for this pair");
}

/// A piece that does not count (no durability left) does not count in its set either.
#[test]
fn a_broken_piece_leaves_its_set() {
    let (cap, vest) = (piece(1, 7), piece(2, 5));
    let mut setup = Setup::new();
    let index = set_index(SET) + piece_weight(7) + piece_weight(5);
    setup.sets = SetBonusTable::new([(index, health(70))], []);
    let mut broken = socketed(&vest, &[]);
    let whole = [(1, &cap, socketed(&cap, &[])), (4, &vest, broken)];
    assert_eq!(setup.derive(&whole).item_max_health, 70);
    broken.duration = 0;
    let worn = [(1, &cap, socketed(&cap, &[])), (4, &vest, broken)];
    assert_eq!(setup.derive(&worn).item_max_health, 0);
}

/// The extra set's number carries the upgrade level of its first piece in slot order.
#[test]
fn the_extra_set_takes_the_level_of_its_first_piece() {
    let extra = |id, slot_code, name: &str| {
        let mut def = armour(id, slot_code, 0);
        name.clone_into(&mut def.item.name);
        def.gear.set_extra_number = 187;
        def.gear.quality = 35;
        def
    };
    let cap = extra(1, 7, "Enhanced Priest Radiant Helmet (+9.3)");
    let vest = extra(2, 5, "Enhanced Priest Radiant Chest (+9.7)");
    let pieces = piece_weight(7) + piece_weight(5);
    let mut setup = Setup::new();
    setup.sets = SetBonusTable::new(
        [],
        [
            (extra_set_index((9, 3), 187) + pieces, health(93)),
            (extra_set_index((9, 7), 187) + pieces, health(97)),
        ],
    );
    let worn = |cap_slot, vest_slot| {
        setup
            .derive(&[
                (vest_slot, &vest, socketed(&vest, &[])),
                (cap_slot, &cap, socketed(&cap, &[])),
            ])
            .item_max_health
    };
    assert_eq!(worn(1, 4), 93);
    assert_eq!(worn(4, 1), 97);
}

/// The row of a single item applies with the item, beside its set's.
#[test]
fn a_single_items_row_applies_with_the_item() {
    let ring = piece(330_121_258, 12);
    let mut setup = Setup::new();
    setup.sets = SetBonusTable::new(
        [
            (330_121_258, health(5)),
            (set_index(SET) + piece_weight(12), health(60)),
        ],
        [(330_121_258, health(700))],
    );
    let d = setup.derive(&[(9, &ring, socketed(&ring, &[]))]);
    assert_eq!(d.item_max_health, 765);
}

/// One field of the recalc.
type Read = fn(&DerivedStats) -> i32;
/// One column of the row.
type Write = fn(&mut SetBonus, i32);

/// Every column the body reads that stands alone, with the field it goes to.
#[rustfmt::skip]
const COLUMNS: [(&str, Write, Read); 62] = [
    ("HPBonus", |r, v| r.health_bonus = v, |d| d.item_max_health),
    ("MPBonus", |r, v| r.mana_bonus = v, |d| d.item_max_mana),
    ("StrengthBonus", |r, v| r.strength_bonus = v, |d| d.item_stats.strength),
    ("StaminaBonus", |r, v| r.stamina_bonus = v, |d| d.item_stats.stamina),
    ("DexterityBonus", |r, v| r.dexterity_bonus = v, |d| d.item_stats.dexterity),
    ("IntelBonus", |r, v| r.intelligence_bonus = v, |d| d.item_stats.intelligence),
    ("CharismaBonus", |r, v| r.charisma_bonus = v, |d| d.item_stats.charisma),
    ("FlameResistance", |r, v| r.flame_resistance = v, |d| d.resistances.fire),
    ("GlacierResistance", |r, v| r.glacier_resistance = v, |d| d.resistances.cold),
    ("LightningResistance", |r, v| r.lightning_resistance = v, |d| d.resistances.lightning),
    ("PoisonResistance", |r, v| r.poison_resistance = v, |d| d.resistances.poison),
    ("MagicResistance", |r, v| r.magic_resistance = v, |d| d.resistances.magic),
    ("CurseResistance", |r, v| r.curse_resistance = v, |d| d.resistances.disease),
    ("XPBonusPercent", |r, v| r.experience_bonus_percent = v, |d| i32::from(d.gear.experience_gain)),
    ("CoinBonusPercent", |r, v| r.coin_bonus_percent = v, |d| i32::from(d.gear.coin_gain)),
    ("APBonusPercent", |r, v| r.attack_bonus_percent = v, |d| i32::from(d.ap_bonus_amount)),
    ("ACBonus", |r, v| r.defense_bonus = v, |d| d.item_ac),
    ("MaxWeightBonus", |r, v| r.maximum_weight_bonus = v, |d| d.gear.max_weight),
    ("NPBonus", |r, v| r.national_point_bonus = v, |d| i32::from(d.gear.battle_points)),
    ("FamilyAllApBonus", |r, v| r.all_family_attack_bonus = v, |d| i32::from(d.gear.attack_against().monster)),
    ("FamilyAllACBonus", |r, v| r.all_family_defense_bonus = v, |d| i32::from(d.gear.defence_against().monster)),
    ("FamilyBossApBonus", |r, v| r.boss_attack_bonus = v, |d| i32::from(d.gear.attack_against().boss)),
    ("FamilyBossACBonus", |r, v| r.boss_defense_bonus = v, |d| i32::from(d.gear.defence_against().boss)),
    ("WarriorApBonus", |r, v| r.warrior_attack_bonus = v, |d| i32::from(d.gear.attack_against().warrior)),
    ("WarriorACBonus", |r, v| r.warrior_defense_bonus = v, |d| i32::from(d.gear.defence_against().warrior)),
    ("RougueApBonus", |r, v| r.rogue_attack_bonus = v, |d| i32::from(d.gear.attack_against().rogue)),
    ("RougueACBonus", |r, v| r.rogue_defense_bonus = v, |d| i32::from(d.gear.defence_against().rogue)),
    ("MageApBonus", |r, v| r.mage_attack_bonus = v, |d| i32::from(d.gear.attack_against().mage)),
    ("MageACBonus", |r, v| r.mage_defense_bonus = v, |d| i32::from(d.gear.defence_against().mage)),
    ("PrestApBonus", |r, v| r.priest_attack_bonus = v, |d| i32::from(d.gear.attack_against().priest)),
    ("PrestACBonus", |r, v| r.priest_defense_bonus = v, |d| i32::from(d.gear.defence_against().priest)),
    ("HPDrainBonus", |r, v| r.health_drain_bonus = v, |d| i32::from(d.gear.totals[5])),
    ("MPDamageBonus", |r, v| r.mana_damage_bonus = v, |d| i32::from(d.gear.totals[6])),
    ("MPDrainBonus", |r, v| r.mana_drain_bonus = v, |d| i32::from(d.gear.totals[7])),
    ("IncDropRate", |r, v| r.increase_drop_rate = v, |d| d.gear.set.drop_rate),
    ("IncSpeedDebuffRate", |r, v| r.increase_speed_debuff_rate = v, |d| d.gear.set.increase_speed_debuff_rate),
    ("DecSpeedDebuffRate", |r, v| r.decrease_speed_debuff_rate = v, |d| d.gear.set.decrease_speed_debuff_rate),
    ("IncHPRegenValue", |r, v| r.increase_health_regeneration_value = v, |d| d.gear.set.health_regeneration_value),
    ("IncHPPotionRecoverySuccessRate", |r, v| r.increase_health_potion_recovery_success_rate = v, |d| d.gear.set.health_potion_success_rate),
    ("IncHPPotionRecovery", |r, v| r.increase_health_potion_recovery = v, |d| d.gear.set.health_potion_recovery),
    ("IncMPRegenValue", |r, v| r.increase_mana_regeneration_value = v, |d| d.gear.set.mana_regeneration_value),
    ("IncMPPotionRecoverySuccessRate", |r, v| r.increase_mana_potion_recovery_success_rate = v, |d| d.gear.set.mana_potion_success_rate),
    ("IncMPPotionRecovery", |r, v| r.increase_mana_potion_recovery = v, |d| d.gear.set.mana_potion_recovery),
    ("IncDamageSuccessRate", |r, v| r.increase_damage_success_rate = v, |d| d.gear.set.damage_success_rate),
    ("IncDamageRate", |r, v| r.increase_damage_rate = v, |d| d.gear.set.damage_rate),
    ("IncMountSpeed", |r, v| r.increase_mount_speed = v, |d| d.gear.set.mount_speed),
    ("IncHPRegenSuccessRate", |r, v| r.increase_health_regeneration_success_rate = v, |d| d.gear.set.health_regeneration_success_rate),
    ("IncHPRegenRate", |r, v| r.increase_health_regeneration_rate = v, |d| d.gear.set.health_regeneration),
    ("IncMPRegenSuccessRate", |r, v| r.increase_mana_regeneration_success_rate = v, |d| d.gear.set.mana_regeneration_success_rate),
    ("IncMPRegenRate", |r, v| r.increase_mana_regeneration_rate = v, |d| d.gear.set.mana_regeneration),
    ("IncUpgradeRate", |r, v| r.increase_upgrade_rate = v, |d| d.gear.set.upgrade_rate),
    ("IncRewindableUpgradeRate", |r, v| r.increase_rewindable_upgrade_rate = v, |d| d.gear.set.rewindable_upgrade_rate),
    ("IncDungeonMonsterDamageRate", |r, v| r.increase_dungeon_monster_damage_rate = v, |d| d.gear.set.dungeon_monster_damage_rate),
    ("IncreaseXPPartyMemberRate", |r, v| r.increase_party_member_experience_rate = v, |d| d.gear.set.party_member_experience_rate),
    ("TriggerExtrasID", |r, v| r.trigger_extras_id = v, |d| d.gear.set.trigger_extras[0]),
    ("UseSkillHP10", |r, v| r.use_skill_at_health_10 = v, |d| d.gear.set.skill_under_10),
    ("UseSkillHP20", |r, v| r.use_skill_at_health_20 = v, |d| d.gear.set.skill_under_20),
    ("UseAutomaticAntiDefSkill", |r, v| r.use_automatic_anti_defense_skill = v, |d| d.gear.set.automatic_anti_defence_skill),
    ("ReduceDebuffDurationPct", |r, v| r.reduce_debuff_duration_percent = v, |d| d.gear.set.reduce_debuff_duration[0]),
    ("GatheringDoubleDropRate", |r, v| r.gathering_double_drop_rate = v, |d| d.gear.set.gathering_double_drop_rate),
    ("GatheringDoubleXPRate", |r, v| r.gathering_double_experience_rate = v, |d| d.gear.set.gathering_double_experience_rate),
    ("CraftingDoubleXPRate", |r, v| r.crafting_double_experience_rate = v, |d| d.gear.set.crafting_double_experience_rate),
];

/// Every column goes to its own field and to no other one of the table.
#[test]
fn every_set_column_goes_to_its_own_field_only() {
    let cap = piece(1, 7);
    let mut compared = 0;
    for (name, write, read) in COLUMNS {
        let mut row = SetBonus::default();
        write(&mut row, 7);
        let mut setup = Setup::new();
        setup.sets = SetBonusTable::new([(set_index(SET) + piece_weight(7), row)], []);
        let d = setup.derive(&[(1, &cap, socketed(&cap, &[]))]);
        assert_eq!(read(&d), 7, "{name}");
        for (other, _, other_read) in COLUMNS.iter().filter(|(other, ..)| *other != name) {
            assert_eq!(other_read(&d), 0, "{name} leaves {other}");
        }
        compared += 1;
    }
    assert_eq!(compared, 62);
}

/// The class pair takes the types 1 … 5, the four families 10 … 249, the gathering group 1 … 18 and
/// 100; any other type gives nothing.
#[test]
fn the_typed_bonuses_take_only_their_range_of_types() {
    let cap = piece(1, 7);
    let derive = |row: SetBonus| {
        let mut setup = Setup::new();
        setup.sets = SetBonusTable::new([(set_index(SET) + piece_weight(7), row)], []);
        setup.derive(&[(1, &cap, socketed(&cap, &[]))]).gear
    };
    for t in 0..=255u8 {
        let gear = derive(SetBonus {
            attack_bonus_class_type: i32::from(t),
            attack_bonus_class_percent: 3,
            defense_bonus_class_type: i32::from(t),
            defense_bonus_class_percent: 4,
            ..SetBonus::default()
        });
        let given = if (1..=5).contains(&t) { (3, 4) } else { (0, 0) };
        assert_eq!(
            (gear.attack_by_type.get(t), gear.defence_by_type.get(t)),
            given,
            "class {t}"
        );
        let family = i32::from(t);
        let gear = derive(SetBonus {
            attack_bonus_family_1: family,
            attack_bonus_against_family_1: 1,
            attack_bonus_family_2: family,
            attack_bonus_against_family_2: 2,
            attack_bonus_family_3: family,
            attack_bonus_against_family_3: 4,
            attack_bonus_family_4: family,
            attack_bonus_against_family_4: 8,
            defense_bonus_family_1: family,
            defense_bonus_against_family_1: 16,
            defense_bonus_family_2: family,
            defense_bonus_against_family_2: 32,
            defense_bonus_family_3: family,
            defense_bonus_against_family_3: 64,
            defense_bonus_family_4: family,
            defense_bonus_against_family_4: 128,
            ..SetBonus::default()
        });
        let given = if (10..=249).contains(&t) {
            (15, 240)
        } else {
            (0, 0)
        };
        assert_eq!(
            (gear.attack_by_type.get(t), gear.defence_by_type.get(t)),
            given,
            "family {t}"
        );
    }
    for group in [-1, 0, 1, 18, 19, 100] {
        let set = derive(SetBonus {
            gathering_bonus_group: group,
            gathering_bonus_rate: 9,
            ..SetBonus::default()
        })
        .set;
        assert_eq!(set.all_gathering_bonus, if group == 100 { 9 } else { 0 });
        let total: i32 = set.gathering_bonus.iter().sum();
        let in_range = (1..=18).contains(&group);
        assert_eq!(total, if in_range { 9 } else { 0 }, "{group}");
        if in_range {
            assert_eq!(set.gathering_bonus[usize::try_from(group).unwrap()], 9);
        }
    }
}

/// A single item's drains and drain chances go to its own slot, a set's to the set drains; the slots
/// without a row keep the certain chance. The totals are limited (49, 52, 51).
#[test]
fn drains_go_to_the_slot_or_the_set_and_the_totals_are_limited() {
    let mut weapon = piece(146_110_047, 3);
    weapon.item.kind = 42;
    weapon.elemental.poison_damage = 70;
    weapon.elemental.health_drain = 6;
    weapon.elemental.mirror_damage = 2;
    let drains = |hp, burn, mp| SetBonus {
        health_drain_bonus: hp,
        mana_damage_bonus: burn,
        mana_drain_bonus: mp,
        health_leech_success_rate: 500,
        mana_leech_success_rate: 600,
        mana_burn_success_rate: 700,
        ..SetBonus::default()
    };
    let mut setup = Setup::new();
    setup.limits = BonusLimitTable::new([(49, 10), (51, 11), (52, 12)]);
    setup.sets = SetBonusTable::new(
        [
            (146_110_047, drains(1, 2, 3)),
            (set_index(SET) + piece_weight(3), drains(40, 50, 60)),
        ],
        [],
    );
    let gear = setup.derive(&[(6, &weapon, socketed(&weapon, &[]))]).gear;
    let [right, left, ..] = gear.slots;
    assert_eq!(right.amounts, [0, 0, 0, 0, 70, 7, 2, 3, 2]);
    assert_eq!(
        (
            right.drains.hp_leech,
            right.drains.mp_leech,
            right.drains.mp_burn
        ),
        (500, 600, 700)
    );
    assert_eq!(left.drains.hp_leech, 10_000);
    assert_eq!(gear.set_drains, [40, 50, 60], "leech, burn, mana leech");
    assert_eq!(gear.totals, [0, 0, 0, 0, 70, 10, 12, 11, 2]);
}

/// The five free places of the trigger and debuff lists are filled in order; the single skills keep
/// the first row's value.
#[test]
fn the_lists_hold_five_rows_and_the_skills_the_first() {
    let rows: Vec<_> = (1..=6)
        .map(|n| {
            let row = SetBonus {
                trigger_extras_id: 1000 + n,
                reduce_debuff_duration_percent: n,
                use_skill_at_health_10: 10 * n,
                increase_health_regeneration_value: 100 * n,
                ..SetBonus::default()
            };
            (n, row)
        })
        .collect();
    let mut setup = Setup::new();
    setup.sets = SetBonusTable::new(rows, []);
    let items: Vec<ItemDef> = (1..=6).map(|n| armour(n, 7, 0)).collect();
    let worn: Vec<_> = items
        .iter()
        .zip(0u16..)
        .map(|(def, slot)| (slot, def, socketed(def, &[])))
        .collect();
    let set = setup.derive(&worn).gear.set;
    assert_eq!(set.trigger_extras, [1001, 1002, 1003, 1004, 1005]);
    assert_eq!(set.reduce_debuff_duration, [1, 2, 3, 4, 5]);
    assert_eq!(
        (set.skill_under_10, set.health_regeneration_value),
        (10, 100)
    );
}
