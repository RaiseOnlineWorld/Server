//! Step 1 of the recalc: the item sums (`fad` §1.2, `0x1457BF640`), the armour add or percent,
//! the row-0 reduction and the bonus limits (`fad` §1.3, `0x145779770`), with the runes
//! ([`super::runes`]), the set rows ([`super::sets`]) and the gear score of each counted item (Phase 4
//! Task 12).

use ro_content::BonusLimitTable;
use ro_protocol::enums::ItemFlag;
use ro_protocol::facts;

use super::arith::{Bounds, PERCENT, low_u8};
use super::gear::GearBonuses;
use super::sets::{self, WornSets};
use super::terms::{RecalcInput, WornItem};
use super::usable::{is_shield, usable};
use super::{CATEGORY_PRIEST, CATEGORY_ROGUE, class_category, runes};
use crate::combat::stats::WornRow;
use crate::item::protection::unprotected;
use crate::player::{Resistances, Stats, WeaponMasteries};
use crate::zone::channel_info::fact_i32;

/// `m_sItemHitrate` and `m_sItemEvasionrate` before the item sums (`fad` §1.2).
const ITEM_RATE_START: i32 = 100;
/// `BONUS_MAXLIMIT` id of `m_byAPBonusAmount` (`fad` §1.3).
const LIMIT_AP_BONUS: i32 = 40;
/// `BONUS_MAXLIMIT` id of the six weapon-kind fields, the jamadar excluded (`fad` §1.3).
const LIMIT_WEAPON_KIND: i32 = 55;
/// `BONUS_MAXLIMIT` id of the six resistances (`fad` §1.3).
const LIMIT_RESISTANCE: i32 = 56;
/// `Kind` values of an item that counts without duration (`fad` §1.2 condition 1).
const COUNTS_WITHOUT_DURATION: [i32; 2] = [
    fact_i32(facts::UDP_BANK_TIMED_ITEM_KIND),
    fact_i32(facts::UDP_ITEM_USES_KIND),
];
/// `bFlag` of an item that counts without duration (14, `fad` §1.2 condition 1), protected or not.
const FLAG_COUNTS_WITHOUT_DURATION: ItemFlag = ItemFlag::ItemFlagNft;
/// Equipment slots that add no stats: bags and craft tools, "19, 20, 23–30, 36" (`fad` §1.2
/// condition 5).
const SLOTS_WITHOUT_STATS: [u16; 11] = [19, 20, 23, 24, 25, 26, 27, 28, 29, 30, 36];
/// Equipment slots of the worn bags (`0x1457BE220`, mask `0x1000980000`): their row's `Duration` is a
/// weight bonus.
const BAG_SLOTS: [u16; 4] = [19, 20, 23, 36];
/// `effect2` above this is no gear score (`0x1457BF640`: 9999 < `Effect2`).
const SCORE_BONUS_MAXIMUM: i32 = 9999;
/// The bound of `m_TotalGearScore`.
const GEAR_SCORE_MAXIMUM: i32 = 2_100_000_000;
/// `Kind / 10` of a bow and a long bow: a rogue's keeps its whole score in the left hand.
const BOW_KINDS: [i32; 2] = [7, 8];
/// The right-hand weapon slot (`WeaponRight`).
pub const RIGHT_HAND: u16 = 6;
/// The left-hand weapon slot (`WeaponLeft`).
pub const LEFT_HAND: u16 = 8;

/// What the item sums write (`m_sItem…`, the `…StatsItemBonus`, the resistances and row 0 of the
/// weapon-kind block).
#[derive(Debug, Default)]
pub(super) struct Sums {
    pub(super) max_health: i32,
    pub(super) max_mana: i32,
    pub(super) ac: i32,
    pub(super) ap: i32,
    pub(super) stats: Stats,
    pub(super) hit_rate: i32,
    pub(super) evasion_rate: i32,
    pub(super) resistances: Resistances,
    pub(super) weapon_defense: WeaponMasteries,
    pub(super) ap_bonus_amount: u8,
    pub(super) gear: GearBonuses,
}

/// The worn item in `slot`, if any.
pub(super) fn worn_in<'a>(input: &'a RecalcInput<'a>, slot: u16) -> Option<&'a WornItem<'a>> {
    input.worn.iter().find(|w| w.slot == slot)
}

/// Whether a worn item counts in the item sums (`fad` §1.2, the five conditions).
fn counts(input: &RecalcInput<'_>, worn: &WornItem<'_>) -> bool {
    let kind = worn.def.item.kind;
    let has_duration = worn.instance.duration != 0
        || unprotected(worn.instance.flag) == FLAG_COUNTS_WITHOUT_DURATION
        || COUNTS_WITHOUT_DURATION.contains(&kind);
    let weapons_allowed = !input.terms.weapons_disabled
        || (worn.slot != RIGHT_HAND && worn.slot != LEFT_HAND)
        || is_shield(worn.def);
    // Condition 2 (`row.Num != 0`): the row exists, the caller found it.
    has_duration
        && usable(input, worn.def)
        && weapons_allowed
        && !SLOTS_WITHOUT_STATS.contains(&worn.slot)
}

/// `R − idiv(p × R, 100)`.
fn reduce(bounds: &Bounds, value: i32, percent: i32) -> i32 {
    let cut = i64::from(percent) * i64::from(value) / PERCENT;
    bounds.narrow(i64::from(value) - cut, "weapon_defense")
}

/// `[0, limit]` of `BONUS_MAXLIMIT[id]` (`0x145779770`); a missing row is a limit of 0, as there.
pub(super) fn bound(value: i32, limits: &BonusLimitTable, id: i32) -> i32 {
    value.max(0).min(limits.limit(id).unwrap_or(0))
}

/// `baseClassIndex` of a playable class category (1 … 4 → 0 … 3), the index of the class columns.
pub(super) fn base_class(category: u8) -> Option<usize> {
    (1..=CATEGORY_PRIEST)
        .contains(&category)
        .then(|| usize::from(category).saturating_sub(1))
}

/// The gear score of the item `worn` itself for class category `own`: the class's column, halved for a
/// left-hand weapon (a shield and a rogue's bow keep it whole; below 1 it gives 0), plus the item's
/// score bonus.
fn item_score(bounds: &Bounds, worn: &WornItem<'_>, own: u8) -> i32 {
    let gear = &worn.def.gear;
    let score = base_class(own)
        .and_then(|class| gear.scores.get(class).copied())
        .unwrap_or(0);
    let rogue_bow = own == CATEGORY_ROGUE && BOW_KINDS.contains(&(worn.def.item.kind / 10));
    let score = if worn.slot == LEFT_HAND && !is_shield(worn.def) && !rogue_bow {
        score.max(0) / 2
    } else {
        score
    };
    let bonus = if gear.score_bonus > SCORE_BONUS_MAXIMUM {
        0
    } else {
        gear.score_bonus
    };
    bounds.add(score, bonus, "gear_score")
}

/// The runes, the elemental columns and the single-item set rows of the counted item `w`, and its
/// gear score.
fn gear_of(bounds: &Bounds, input: &RecalcInput<'_>, w: &WornItem<'_>, own: u8, sums: &mut Sums) {
    let mut score = bounds.add(
        sums.gear.gear_score,
        item_score(bounds, w, own),
        "gear_score",
    );
    for rune in &w.instance.runes {
        if !runes::counts(rune, w.slot, input.now_unix_s) {
            continue;
        }
        runes::rune_line(bounds, sums, rune.kind, rune.value);
        let of_rune =
            runes::gear_score(input.rune_scores, rune, w.def.gear.quality, base_class(own));
        score = bounds.add(score, of_rune, "gear_score");
    }
    sums.gear.gear_score = score;
    let amounts = WornRow::of(w.def).bonus;
    for (total, amount) in sums.gear.totals.iter_mut().zip(amounts) {
        *total = total.wrapping_add(amount);
    }
    if let Some(slot) = sums.gear.slot_mut(w.slot) {
        slot.amounts = amounts;
    }
    sets::item_rows(bounds, input.set_bonuses, w, sums);
}

/// The item sums of `input`'s worn items, bounded.
pub(super) fn item_sums(bounds: &Bounds, input: &RecalcInput<'_>) -> Sums {
    let mut sums = Sums {
        hit_rate: ITEM_RATE_START,
        evasion_rate: ITEM_RATE_START,
        ..Sums::default()
    };
    let own = class_category(u8::from(input.class));
    let mut worn: Vec<&WornItem<'_>> = input.worn.iter().collect();
    // The body loops over the slots in order.
    worn.sort_by_key(|w| w.slot);
    sums.ap_bonus_amount = input.terms.ap_bonus_amount;
    let mut worn_sets = WornSets::default();
    for w in worn.iter().filter(|w| BAG_SLOTS.contains(&w.slot)) {
        sums.gear.max_weight = bounds.add(sums.gear.max_weight, w.def.item.duration, "max_weight");
    }
    for w in worn {
        if !counts(input, w) {
            continue;
        }
        let def = w.def;
        let item = &def.item;
        sums.max_health = bounds.add(sums.max_health, item.maximum_health_bonus, "item_max_hp");
        sums.max_mana = bounds.add(sums.max_mana, item.maximum_mana_bonus, "item_max_mp");
        let ac = if is_shield(def) && class_category(low_u8(item.class_code)) != own {
            bounds.percent_of(
                i64::from(input.shield_defense_rate),
                i64::from(item.defense),
                "item_ac",
            )
        } else {
            item.defense
        };
        sums.ac = bounds.add(sums.ac, ac, "item_ac");
        sums.ap = bounds.add(sums.ap, def.damage, "item_ap");
        let st = &mut sums.stats;
        st.strength = bounds.add(st.strength, item.strength_bonus, "str_item");
        st.stamina = bounds.add(st.stamina, item.stamina_bonus, "sta_item");
        st.dexterity = bounds.add(st.dexterity, item.dexterity_bonus, "dex_item");
        st.intelligence = bounds.add(st.intelligence, item.intelligence_bonus, "int_item");
        st.charisma = bounds.add(st.charisma, item.charisma_bonus, "cha_item");
        sums.hit_rate = bounds.add(sums.hit_rate, def.hit_rate, "item_hit_rate");
        sums.evasion_rate = bounds.add(sums.evasion_rate, def.evasion_rate, "item_evasion_rate");
        let r = &mut sums.resistances;
        r.fire = bounds.add(r.fire, def.fire_resistance, "fire_r");
        r.cold = bounds.add(r.cold, def.cold_resistance, "cold_r");
        r.lightning = bounds.add(r.lightning, def.lightning_resistance, "lightning_r");
        r.magic = bounds.add(r.magic, def.magic_resistance, "magic_r");
        r.disease = bounds.add(r.disease, def.curse_resistance, "disease_r");
        r.poison = bounds.add(r.poison, def.poison_resistance, "poison_r");
        let k = &mut sums.weapon_defense;
        let d = &def.weapon_defense;
        k.dagger = bounds.add(k.dagger, d.dagger, "dagger_r");
        k.sword = bounds.add(k.sword, d.sword, "sword_r");
        k.axe = bounds.add(k.axe, d.axe, "axe_r");
        k.mace = bounds.add(k.mace, d.mace, "mace_r");
        k.spear = bounds.add(k.spear, d.spear, "spear_r");
        k.bow = bounds.add(k.bow, d.bow, "bow_r");
        k.jamadar = bounds.add(k.jamadar, d.jamadar, "jamadar_r");
        gear_of(bounds, input, w, own, &mut sums);
        worn_sets.count(bounds, w);
    }
    worn_sets.apply(bounds, input.set_bonuses, &mut sums);
    sums.gear.gear_score = sums.gear.gear_score.clamp(0, GEAR_SCORE_MAXIMUM);
    let terms = input.terms;
    sums.ac = if terms.add_armour_ac > 0 {
        bounds.add(sums.ac, terms.add_armour_ac, "item_ac")
    } else {
        bounds.percent_of(
            i64::from(terms.pct_armour_ac),
            i64::from(sums.ac),
            "item_ac",
        )
    };
    let p = terms.weapon_kind_reduction_percent;
    if p > 0 {
        let k = &mut sums.weapon_defense;
        for field in [
            &mut k.dagger,
            &mut k.sword,
            &mut k.axe,
            &mut k.mace,
            &mut k.spear,
            &mut k.bow,
            &mut k.jamadar,
        ] {
            *field = reduce(bounds, *field, p);
        }
    }
    // Step 8, the awake-level bonuses (`0x145777DA0`, Phase 4 Task 27), before the limits.
    super::awake::lines(bounds, input, &mut sums);
    // The limits (`0x145779770`).
    let limits = input.bonus_limits;
    sums.gear.limit(limits);
    sums.ap_bonus_amount = low_u8(bound(
        i32::from(sums.ap_bonus_amount),
        limits,
        LIMIT_AP_BONUS,
    ));
    let k = &mut sums.weapon_defense;
    for field in [
        &mut k.dagger,
        &mut k.sword,
        &mut k.axe,
        &mut k.mace,
        &mut k.spear,
        &mut k.bow,
    ] {
        *field = bound(*field, limits, LIMIT_WEAPON_KIND);
    }
    let r = &mut sums.resistances;
    for field in [
        &mut r.fire,
        &mut r.cold,
        &mut r.lightning,
        &mut r.magic,
        &mut r.disease,
        &mut r.poison,
    ] {
        *field = bound(*field, limits, LIMIT_RESISTANCE);
    }
    sums
}
