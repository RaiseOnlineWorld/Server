//! What a type-4 row changes on a player and on a monster, probed on the inputs the engine writes.

use ro_content::MagicType4;

use crate::ai::step_speed;
use crate::buff::fields::{field_inputs, write_monster_fields, write_player_fields};
use crate::buff::speed::slot_of;
use crate::buff::{
    AppliedAmounts, BuffType, ColumnSet, CombatInputs, Unbuffed, amounts, columns, is_debuff, write,
};
use crate::combat::CombatFields;
use crate::movement::SpeedModifiers;
use crate::player::{RecalcTerms, Stats};

use super::Support;

/// Who holds a buff.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BuffHolder {
    /// A player.
    Player,
    /// A monster.
    Monster,
}

/// One value a buff moves: its name and by how much.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Changes {
    /// The name of the value.
    pub name: &'static str,
    /// The change (percent points for a percent).
    pub by: i32,
}

/// What a type-4 row does to its holder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BuffAudit {
    /// [`Support::Built`] when a value or an action lock really changes, else [`Support::Inert`].
    pub support: Support,
    /// The values that move.
    pub changes: Vec<Changes>,
    /// The holder can neither act nor move.
    pub locks: bool,
    /// What it does without an amount, in words.
    pub acts: Option<&'static str>,
    /// The entry counts as a debuff: a second one refreshes it; a second buff is refused.
    pub is_debuff: bool,
    /// The columns of the row that hold a value and that nothing reads.
    pub unread: Vec<(&'static str, i32)>,
}

/// The maximum HP the probe's holder has: the percent columns read it.
const PROBE_HEALTH: i32 = 10_000;
/// The name of the maximum HP among the changes.
const MAXIMUM_HP: &str = "maximum HP";
/// The attack of the probe's monster.
const PROBE_ATTACK: i32 = 1_000;
/// The speed of the probe's monster, cm/s.
const PROBE_SPEED: u32 = 1_000;
/// Each resistance and weapon-kind defence of the probe's holder: a percent of them (`BuffType` 181,
/// `Fragility` on a monster) moves only what the holder has, so a probe of none would call them inert.
const PROBE_DEFENCE: i32 = 100;

/// The fields of the probe's holder before a buff: `attack` and the defences a percent scales.
fn probe_fields(attack: i32) -> CombatFields {
    let mut fields = CombatFields {
        total_hit: attack,
        resistances: [PROBE_DEFENCE; 6],
        ..CombatFields::default()
    };
    fields.weapon_defence.rows.fill([PROBE_DEFENCE; 7]);
    fields
}
/// A neutral percent column.
const PERCENT_NEUTRAL: i32 = 100;

/// What `row` changes on `holder` (module documentation).
pub fn buff(row: &MagicType4, holder: BuffHolder) -> BuffAudit {
    let kind = BuffType(row.buff_type);
    let set = columns(kind);
    let applied = applied(row, set);
    let mut changes: Vec<Changes> = single_amounts(&applied)
        .into_iter()
        .filter(|(_, by, alone)| *by != 0 && reaches(alone, holder))
        .map(|(name, by, _)| Changes { name, by })
        .collect();
    // A percent of the maximum HP is stored as the amount it gives this probe.
    if row.maximum_health == 0
        && let Some(change) = changes.iter_mut().find(|c| c.name == MAXIMUM_HP)
    {
        change.name = "maximum HP %";
        change.by = row.maximum_health_percent.saturating_sub(PERCENT_NEUTRAL);
    }
    if let Some(by) = speed_change(row, kind, holder) {
        changes.push(Changes {
            name: "movement speed %",
            by,
        });
    }
    let locks = kind.is_lock();
    let acts = acts_elsewhere(kind, holder);
    BuffAudit {
        support: if locks || acts.is_some() || !changes.is_empty() {
            Support::Built
        } else {
            Support::Inert
        },
        changes,
        locks,
        acts,
        is_debuff: is_debuff(row),
        unread: unread(row, set),
    }
}

/// What a buff of `kind` does to `holder` without writing an amount: a gate, a share or a chance that reads
/// the running entry itself. The test `a_kind_the_engine_reads_is_not_called_inert` fails while code reads
/// a kind that is not named here.
fn acts_elsewhere(kind: BuffType, holder: BuffHolder) -> Option<&'static str> {
    if crate::buff::profession::is_profession_kind(kind) {
        // A profession's turn reads it (`crate::buff::profession`); a monster has no profession.
        return (holder == BuffHolder::Player).then_some("adds to a profession's turns");
    }
    let what = match kind {
        // The gains of a kill (`crate::buff::gains`); a monster gains nothing.
        BuffType::EXPERIENCE | BuffType::FOOD_EXPERIENCE | BuffType::GOLD => {
            return (holder == BuffHolder::Player).then_some("adds to the gains of a kill");
        }
        // The client shuffles its own skill bar on the s2c 0x23 of the kind (RE SK-4); a monster has no bar.
        BuffType::CONFUSE => {
            return (holder == BuffHolder::Player)
                .then_some("the client shuffles the holder's skill bar on its record");
        }
        BuffType::STATS => "a stat row: the recalc of its holder",
        BuffType::BLIND => "blinds: interrupts a cast, holds a monster's turn",
        BuffType::INSTANT_CAST => "the next cast lands without its cast time",
        BuffType::REFLECT_HIT => "returns a share of a hit",
        BuffType::SILENCE => "no skill can be cast",
        BuffType::MANA_REGENERATION => "restores MP over time",
        BuffType::MANA_FIRST => "damage takes MP first",
        BuffType::CRITICAL | BuffType::CRITICAL_PASSIVE => "a chance of a critical skill hit",
        BuffType::IMMORTAL => "keeps the holder alive",
        // Read where a debuff lands (`crate::magic::debuff`).
        BuffType::DEBUFF_IMMUNITY => "no debuff lands on the holder",
        BuffType::DEBUFF_REFLECTION => "a debuff for the holder lands on its caster",
        BuffType::SHORTER_DEBUFFS => "a debuff that lands on the holder lasts a share of its time",
        BuffType::LESS_RECOVERY => "lowers what heals the holder",
        BuffType::NO_TELEPORT => "no teleport moves the holder",
        BuffType::HEALING_HITS => "the holder's hits heal it",
        BuffType::MANA_BURN_HIT => "the holder's hits burn MP",
        _ => return None,
    };
    Some(what)
}

/// The amounts `row` writes through `set`.
fn applied(row: &MagicType4, set: Option<ColumnSet>) -> AppliedAmounts {
    let base = Unbuffed {
        max_health: PROBE_HEALTH,
    };
    set.map_or_else(AppliedAmounts::default, |set| amounts(set, row, base))
}

/// Every amount of `a` with its name, and the same amount alone. The pattern names every field, so that
/// an amount an effect adds does not compile until it is listed here and [`reaches`] knows its reader.
fn single_amounts(a: &AppliedAmounts) -> Vec<(&'static str, i32, AppliedAmounts)> {
    let AppliedAmounts {
        stats:
            Stats {
                strength,
                stamina,
                dexterity,
                intelligence,
                charisma,
            },
        max_health,
        defence,
        defence_percent,
        defence_percent_secondary,
        attack_percent,
        weapon_damage,
        armour_defence,
        armour_defence_percent,
        resistances,
        weapon_kind_percent,
        experience_percent,
        battle_points,
        gold_percent,
        max_mana,
        capped_attack_percent,
        attack_gain_cap,
        magic_power,
        resistance_percent,
        weapon_defence,
        weapon_defence_reduction,
        staff_defence,
        attack_against_monsters,
        defence_against_monsters,
        block_magic,
        profession_percent,
    } = *a;
    type Field = fn(&mut AppliedAmounts) -> &mut i32;
    let fields: [(&'static str, i32, Field); 27] = [
        (MAXIMUM_HP, max_health, |a| &mut a.max_health),
        ("defence", defence, |a| &mut a.defence),
        ("defence %", defence_percent, |a| &mut a.defence_percent),
        ("defence % (second)", defence_percent_secondary, |a| {
            &mut a.defence_percent_secondary
        }),
        ("attack %", attack_percent, |a| &mut a.attack_percent),
        ("weapon damage", weapon_damage, |a| &mut a.weapon_damage),
        ("armour defence", armour_defence, |a| &mut a.armour_defence),
        ("armour defence %", armour_defence_percent, |a| {
            &mut a.armour_defence_percent
        }),
        ("dagger defence %", weapon_kind_percent, |a| {
            &mut a.weapon_kind_percent
        }),
        ("strength", strength, |a| &mut a.stats.strength),
        ("stamina", stamina, |a| &mut a.stats.stamina),
        ("dexterity", dexterity, |a| &mut a.stats.dexterity),
        ("intelligence", intelligence, |a| &mut a.stats.intelligence),
        ("charisma", charisma, |a| &mut a.stats.charisma),
        ("experience %", experience_percent, |a| {
            &mut a.experience_percent
        }),
        ("battle points", battle_points, |a| &mut a.battle_points),
        ("gold %", gold_percent, |a| &mut a.gold_percent),
        ("maximum MP", max_mana, |a| &mut a.max_mana),
        ("capped attack %", capped_attack_percent, |a| {
            &mut a.capped_attack_percent
        }),
        ("attack gain cap", attack_gain_cap, |a| {
            &mut a.attack_gain_cap
        }),
        ("magic power %", magic_power, |a| &mut a.magic_power),
        (
            "weapon defence reduction %",
            weapon_defence_reduction,
            |a| &mut a.weapon_defence_reduction,
        ),
        ("staff defence", staff_defence, |a| &mut a.staff_defence),
        ("attack % against monsters", attack_against_monsters, |a| {
            &mut a.attack_against_monsters
        }),
        (
            "defence % against monsters",
            defence_against_monsters,
            |a| &mut a.defence_against_monsters,
        ),
        ("magic block", block_magic, |a| &mut a.block_magic),
        ("profession %", profession_percent, |a| {
            &mut a.profession_percent
        }),
    ];
    let mut out: Vec<(&'static str, i32, AppliedAmounts)> = fields
        .into_iter()
        .map(|(name, by, field)| {
            let mut alone = AppliedAmounts::default();
            *field(&mut alone) = by;
            (name, by, alone)
        })
        .collect();
    let names = [
        "fire resistance",
        "cold resistance",
        "lightning resistance",
        "magic resistance",
        "disease resistance",
        "poison resistance",
    ];
    for (index, (name, by)) in names.into_iter().zip(resistances).enumerate() {
        let mut alone = AppliedAmounts::default();
        if let Some(slot) = alone.resistances.get_mut(index) {
            *slot = by;
        }
        out.push((name, by, alone));
    }
    let percents = [
        "fire resistance %",
        "cold resistance %",
        "lightning resistance %",
        "magic resistance %",
        "disease resistance %",
        "poison resistance %",
    ];
    for (index, (name, by)) in percents.into_iter().zip(resistance_percent).enumerate() {
        let mut alone = AppliedAmounts::default();
        if let Some(slot) = alone.resistance_percent.get_mut(index) {
            *slot = by;
        }
        out.push((name, by, alone));
    }
    let weapons = [
        "weapon defence (dagger)",
        "weapon defence (sword)",
        "weapon defence (axe)",
        "weapon defence (mace)",
        "weapon defence (spear)",
        "weapon defence (bow)",
        "weapon defence (jamadar)",
    ];
    for (index, (name, by)) in weapons.into_iter().zip(weapon_defence).enumerate() {
        let mut alone = AppliedAmounts::default();
        if let Some(slot) = alone.weapon_defence.get_mut(index) {
            *slot = by;
        }
        out.push((name, by, alone));
    }
    out
}

/// Whether the amount `alone` moves an input of `holder`.
fn reaches(alone: &AppliedAmounts, holder: BuffHolder) -> bool {
    match holder {
        BuffHolder::Player => {
            let neutral = CombatInputs::new(RecalcTerms::neutral(false, u8::MAX));
            let mut inputs = neutral;
            write(alone, &mut inputs);
            let probe = probe_fields(0);
            let mut fields = probe.clone();
            write_player_fields(&field_inputs(alone), &mut fields);
            // The gains of a kill and of a profession's turn are read beside the recalc ([`crate::buff::gains`],
            // [`crate::buff::profession`]).
            let gains = alone.experience_percent != 0
                || alone.battle_points != 0
                || alone.gold_percent != 0
                || alone.profession_percent != 0;
            inputs.recalc != neutral.recalc || fields != probe || gains
        }
        BuffHolder::Monster => {
            let probe = probe_fields(PROBE_ATTACK);
            let mut fields = probe.clone();
            write_monster_fields(&field_inputs(alone), &mut fields);
            // A monster's maximum HP is moved by the apply itself (`Instance::buff_stats`).
            fields != probe || alone.max_health != 0
        }
    }
}

/// How the row moves the speed of `holder`, percent points; `None` when it does not.
fn speed_change(row: &MagicType4, kind: BuffType, holder: BuffHolder) -> Option<i32> {
    if !kind.is_speed() {
        return None;
    }
    let modifiers = SpeedModifiers {
        slot: slot_of(row.movement_speed_percent),
        ..SpeedModifiers::default()
    };
    let moved = match holder {
        BuffHolder::Player => modifiers != SpeedModifiers::default(),
        BuffHolder::Monster => step_speed(PROBE_SPEED, &modifiers) != PROBE_SPEED,
    };
    let by = row.movement_speed_percent.saturating_sub(PERCENT_NEUTRAL);
    (moved && by != 0).then_some(by)
}

/// The columns of `row` that hold a value and that neither the amounts of `set` nor the speed read:
/// the amounts stay the same when the column is put to its neutral value.
fn unread(row: &MagicType4, set: Option<ColumnSet>) -> Vec<(&'static str, i32)> {
    type Column = (&'static str, bool, fn(&mut MagicType4) -> &mut i32);
    /// Name, whether 100 is neutral beside 0, and the column.
    const COLUMNS: [Column; 13] = [
        ("attack_speed_percent", true, |r| {
            &mut r.attack_speed_percent
        }),
        ("defense", false, |r| &mut r.defense),
        ("defense_percent", true, |r| &mut r.defense_percent),
        ("attack", true, |r| &mut r.attack),
        ("magic_attack", true, |r| &mut r.magic_attack),
        ("maximum_health", false, |r| &mut r.maximum_health),
        ("maximum_health_percent", true, |r| {
            &mut r.maximum_health_percent
        }),
        ("maximum_mana", false, |r| &mut r.maximum_mana),
        ("strength", false, |r| &mut r.strength),
        ("stamina", false, |r| &mut r.stamina),
        ("dexterity", false, |r| &mut r.dexterity),
        ("intelligence", false, |r| &mut r.intelligence),
        ("special_amount", false, |r| &mut r.special_amount),
    ];
    let whole = applied(row, set);
    let mut out = Vec::new();
    for (name, percent, column) in COLUMNS {
        let mut without = *row;
        let slot = column(&mut without);
        let value = *slot;
        let neutral = if percent { PERCENT_NEUTRAL } else { 0 };
        if value == 0 || value == neutral {
            continue;
        }
        *slot = neutral;
        if applied(&without, set) == whole {
            out.push((name, value));
        }
    }
    let speed = row.movement_speed_percent;
    if speed != 0 && speed != PERCENT_NEUTRAL && !BuffType(row.buff_type).is_speed() {
        out.push(("movement_speed_percent", speed));
    }
    out
}
