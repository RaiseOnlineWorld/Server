//! HP and MP regeneration (plan Phase 3 Task 29; K33, K141).
//!
//! **A player's tick** ([`tick`]) is the port of the client's `HPTimeChange` (thunk `0x14553F480` →
//! body `0x145794D80`; `formulas-progression-loot.md` (`fpl`) §4.1) with its low-HP set-item
//! triggers ([`low_hp_triggers`], `0x145794790`, `fpl` §4.3), under the porting rules of the Global
//! Constraints: the `f64` constants with their bit patterns, the truncations where the body has
//! them, every `/ 100` and `(MaxMana × 5) / (L + 29)` an `i32` division after the truncation, the
//! draws on the unit's stream A in the body's order. Per tick: the dead, the switch `0x14BEEB934`
//! (`SpecialDamageMode`, the key shared with Task 24) and snow-war mode stop it; the item HP proc;
//! the low-HP triggers; the item MP proc; the low-mana rule of classes 110, 210 and 255; then by
//! stance: standing MP (and HP only with `OturmadanDoldur` or an HP proc), sitting HP and MP (a game
//! master refilled), any other stance nothing. The tick is pure: it returns the body's two calls
//! ([`RegenTick`]); the instance applies the HP through Task 24's HP change (the 200,000 cap, the
//! undead inversion, the clamp to the effective maximum) and the MP as `MSpChange`
//! (`0x14577C690`: clamped to `0 ..= MaxMana`).
//!
//! The inputs without a writer are named inputs with their neutral values (porting rule 7,
//! [`RegenInputs`]): `OPEN(+0xEFC)` 0, the flat sitting bonuses `OPEN(+0x12A6)` and `OPEN(+0x12A8)`
//! 0, the sitting percents `OPEN(+0xAD8)` and `OPEN(+0xADC)` 100 (the constructor writes 100,
//! `fpl` §4.2). The item procs and the set-item triggers read the recalc's set totals
//! ([`crate::player::stats::SetBonuses`], Phase 4 Task 12).
//!
//! **What has no body** (`fpl` §4.4): the interval. `HPTimeChange` has no native caller and its
//! stamp `+0x15C0` is never read: the driver is server code. The instance runs one tick per
//! `RegenIntervalMs` (observed about 5 s, K146) per player on its own clock, from the entry on; a
//! sit restarts the clock (the official first sitting tick came 5.41 s after the sit, later than any
//! interval of a running clock; registered). Combat does not block the tick; damage ends sitting
//! (Task 24's HP change).
//!
//! **A monster's regeneration** ([`monster_tick`]) has no client body. The official session of
//! 2026-12-12 shows it (`official-session-mining.md` §2): every gain between two hits is
//! `trunc(5 % × maximum HP)` (`MonsterRegenPercent`, observed 33 of 33), also in combat, with a
//! period that two monsters bound to 8.35 … 9.55 s (`MonsterRegenIntervalMs`, guessed; both K160).
//! Every living monster regenerates: the client's `IsHPRegeneration` (families 180, 181, 251, 252,
//! `fpl` §4.4) is not applied, the regenerating monsters observed are of other families.

use std::time::Duration;

use ro_content::{CountKey, MechanicSettings, MsKey, PercentKey, PlayerClass};
use ro_protocol::enums::{AuthorityTypes, PlayerResHpType};

use crate::combat::arith::{CombatError, add, mul, truncate_f64};
use crate::player::{AbnormalType, Player};
use crate::random_stream::FRandomStream;
use crate::unit::{Life, Unit};

mod triggers;

pub use triggers::{LowHpInputs, LowHpOutcome, LowHpStamps, casts_skill, low_hp_triggers};

/// `1/300` of the standing MP term: f64 `0x3F6B4E81B4E81B4F` (`fpl` §4.1).
const MP_LEVEL_FACTOR: f64 = f64::from_bits(0x3F6B_4E81_B4E8_1B4F);
/// `0.2` of the standing MP term: f64 `0x3FC999999999999A`.
const MP_LEVEL_TERM: f64 = f64::from_bits(0x3FC9_9999_9999_999A);
/// `3.2` of the standing MP term: f64 `0x400999999999999A`.
const MP_BASE: f64 = f64::from_bits(0x4009_9999_9999_999A);
/// `1/30` of the HP terms: f64 `0x3FA1111111111111`.
const HP_LEVEL_FACTOR: f64 = f64::from_bits(0x3FA1_1111_1111_1111);
/// `1.0` of the HP terms.
const HP_LEVEL_TERM: f64 = 1.0;
/// `3.0` of the sitting HP term, added before the truncation.
const SITTING_HP_BASE: f64 = 3.0;
/// `0.01` of the sitting HP term: f64 `0x3F847AE147AE147B`.
const SITTING_PERCENT_FACTOR: f64 = f64::from_bits(0x3F84_7AE1_47AE_147B);
/// `3` of the standing HP term, added after the truncation.
const STANDING_HP_BASE: i32 = 3;
/// `3` of the sitting MP term.
const SITTING_MP_BASE: i32 = 3;
/// `× 5` of the sitting MP term's `(MaxMana × 5) / (L + 29)`.
const SITTING_MP_MANA_FACTOR: i32 = 5;
/// `+ 29` of the sitting MP term's divisor.
const SITTING_MP_LEVEL_OFFSET: i32 = 29;
/// The percent every term starts from and every `/ 100` divides by.
const PERCENT: i32 = 100;
/// `RandRange(1, 10000)` of the item procs.
const PROC_ROLL: (i32, i32) = (1, 10_000);
/// The low-mana rule: below `(MaxMana × 30) / 100`.
const LOW_MANA_SHARE: i32 = 30;
/// The low-mana rule's MP percent, which overwrites the item MP proc's.
const LOW_MANA_PERCENT: i32 = 120;
/// The classes of the low-mana rule (`PlayerClass` 110, 210, 255).
const LOW_MANA_CLASSES: [PlayerClass; 3] = [
    PlayerClass::Archmage,
    PlayerClass::ProteanArchmage,
    PlayerClass::PlayerClassMax,
];
/// `m_bAuthority` of a game master, whom sitting refills.
const GAME_MASTER: u8 = AuthorityTypes::AuthorityGameMaster as u8;
/// The settings of the regeneration (`content.mechanic_setting`, Task 29) and the server state the
/// tick reads.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegenSettings {
    /// `RegenIntervalMs`: a player's tick interval.
    pub interval: Duration,
    /// `0x14BEEB934 != 0` (`SpecialDamageMode`): no regeneration.
    pub stopped: bool,
    /// `g_bSnowWarModeActive`: a snow war runs (the s2c 0x35 byte this server sends).
    pub snow_war: bool,
    /// `0x14BEEB69D` (`HpRegenProcOn`).
    pub hp_proc_on: bool,
    /// `0x14BEEB69E` (`MpRegenProcOn`).
    pub mp_proc_on: bool,
    /// `0x14BEEB6A5` (`LowHp20TriggerOn`).
    pub low_hp_20_on: bool,
    /// `0x14BEEB6A3` (`LowHp10TriggerOn`).
    pub low_hp_10_on: bool,
    /// `0x14BEEB6A8` (`LowHp20TriggerChance`), of 10000.
    pub low_hp_20_chance: i32,
    /// `0x14BEEB6AC` (`LowHp10TriggerChance`), of 10000.
    pub low_hp_10_chance: i32,
    /// `MonsterRegenIntervalMs`: a monster's tick interval.
    pub monster_interval: Duration,
    /// `MonsterRegenPercent`: the share of its maximum HP a monster regains per tick.
    pub monster_percent: i32,
}

impl RegenSettings {
    /// The settings of `mechanics`, with snow-war mode `snow_war`.
    pub fn new(mechanics: &MechanicSettings, snow_war: bool) -> Self {
        let chance = |key| i32::try_from(mechanics.count(key)).unwrap_or(i32::MAX);
        Self {
            interval: Duration::from_millis(u64::from(mechanics.ms(MsKey::RegenIntervalMs))),
            stopped: mechanics.count(CountKey::SpecialDamageMode) != 0,
            snow_war,
            hp_proc_on: mechanics.count(CountKey::HpRegenProcOn) != 0,
            mp_proc_on: mechanics.count(CountKey::MpRegenProcOn) != 0,
            low_hp_20_on: mechanics.count(CountKey::LowHp20TriggerOn) != 0,
            low_hp_10_on: mechanics.count(CountKey::LowHp10TriggerOn) != 0,
            low_hp_20_chance: chance(CountKey::LowHp20TriggerChance),
            low_hp_10_chance: chance(CountKey::LowHp10TriggerChance),
            monster_interval: Duration::from_millis(u64::from(
                mechanics.ms(MsKey::MonsterRegenIntervalMs),
            )),
            monster_percent: i32::try_from(mechanics.percent(PercentKey::MonsterRegenPercent))
                .unwrap_or(0),
        }
    }
}

/// The item terms of the tick (`+0x13D0` … `+0x13E0`), from the worn set rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ItemRegen {
    /// `m_IncreaseHPRegenSuccessRate` (`+0x13D0`), of 10000.
    pub hp_success_rate: i32,
    /// `m_IncreaseHPRegen` (`+0x13D4`): the HP percent a proc adds.
    pub hp_regen: i32,
    /// `m_IncreaseMPRegenSuccessRate` (`+0x13DC`), of 10000.
    pub mp_success_rate: i32,
    /// `m_IncreaseMPRegen` (`+0x13E0`): the MP percent a proc adds.
    pub mp_regen: i32,
}

/// The fields of the tick that have no reflected name and no writer (`fpl` §4.2, O5): named
/// inputs with their neutral values (porting rule 7).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct OpenRegenInputs {
    /// `OPEN(+0xEFC)`: non-zero stops the standing MP. Neutral 0.
    pub standing_mp_stop: i32,
    /// `OPEN(+0x12A6)`: the flat bonus of the sitting HP. Neutral 0.
    pub sitting_hp_bonus: u16,
    /// `OPEN(+0x12A8)`: the flat bonus of the sitting MP. Neutral 0.
    pub sitting_mp_bonus: u16,
    /// `OPEN(+0xAD8)` (name open; meaning fixed by use): the percent of the sitting HP; the
    /// constructor writes 100.
    pub sitting_hp_percent: i32,
    /// `OPEN(+0xADC)`: the percent of the sitting MP; the constructor writes 100.
    pub sitting_mp_percent: i32,
}

impl Default for OpenRegenInputs {
    fn default() -> Self {
        Self {
            standing_mp_stop: 0,
            sitting_hp_bonus: 0,
            sitting_mp_bonus: 0,
            sitting_hp_percent: PERCENT,
            sitting_mp_percent: PERCENT,
        }
    }
}

/// Everything the tick reads of a player besides its unit (HP, MP, their maxima, its life).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegenInputs {
    /// `m_bLevel` (`+0x1051`).
    pub level: u8,
    /// `PlayerClass` (`+0x1296`).
    pub class: PlayerClass,
    /// `m_bResHpType` (`+0xEF0`): the stance.
    pub res_hp_type: PlayerResHpType,
    /// `m_bAuthority` (`+0x106C`): 0 is a game master.
    pub authority: u8,
    /// `OturmadanDoldur` (`+0xEF9`, "fill without sitting"): standing HP regenerates. No writer is
    /// known: false.
    pub fill_without_sitting: bool,
    /// `m_bManaRecPercent` (`+0x1570`): added to the MP percent. No writer is known: 0.
    pub mana_rec_percent: i32,
    /// The item terms.
    pub item: ItemRegen,
    /// The open fields.
    pub open: OpenRegenInputs,
    /// The low-HP triggers' inputs.
    pub low_hp: LowHpInputs,
}

impl RegenInputs {
    /// The inputs of `player` now: its level, class, stance and authority; the set totals of its last
    /// recalc; the spawn protection and the stamps for the triggers; every input without a writer
    /// neutral (module documentation).
    pub fn of_player(player: &Player) -> Self {
        let level = u8::try_from(player.level.clamp(0, i32::from(u8::MAX))).unwrap_or(u8::MAX);
        let set = &player.derived.gear.set;
        let stamps = &player.unit.combat.low_hp;
        Self {
            res_hp_type: player.activity.posture,
            authority: player.authority as u8,
            item: ItemRegen {
                hp_success_rate: set.health_regeneration_success_rate,
                hp_regen: set.health_regeneration,
                mp_success_rate: set.mana_regeneration_success_rate,
                mp_regen: set.mana_regeneration,
            },
            low_hp: LowHpInputs {
                hp_regen_value: set.health_regeneration_value,
                skill_20: set.skill_under_20,
                under_20_since: stamps.under_20_since,
                skill_10: set.skill_under_10,
                under_10_since: stamps.under_10_since,
                last_20_attempt: stamps.last_20_attempt,
                last_10_attempt: stamps.last_10_attempt,
                blinking: player.abnormal_type == AbnormalType::Blinking,
            },
            ..Self::standing(level, player.class)
        }
    }

    /// A standing player of `level` and `class` with every other input neutral.
    pub fn standing(level: u8, class: PlayerClass) -> Self {
        Self {
            level,
            class,
            res_hp_type: PlayerResHpType::PlayerUserStanding,
            authority: AuthorityTypes::AuthorityPlayer as u8,
            fill_without_sitting: false,
            mana_rec_percent: 0,
            item: ItemRegen::default(),
            open: OpenRegenInputs::default(),
            low_hp: LowHpInputs::default(),
        }
    }
}

/// Which of the body's two calls comes first.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RegenOrder {
    /// `MSpChange` then `HpChange`: standing.
    ManaFirst,
    /// `HpChange` then `MSpChange`: sitting (the captured order: the HP record, then the MP
    /// record one frame later).
    HealthFirst,
}

/// What one tick of a living player does: the body's two calls in their order and the triggers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RegenTick {
    /// The amount of the `HpChange` call; 0 when the body makes none.
    pub hp: i32,
    /// The amount of the `MSpChange` call; 0 when the body makes none.
    pub mp: i32,
    /// The order of the two calls.
    pub order: RegenOrder,
    /// What the low-HP triggers did.
    pub triggers: LowHpOutcome,
}

/// `isDead(u)`: `GetHealth() <= 0` (`fpl` §0.3), or a unit the instance holds dead.
fn is_dead(unit: &Unit) -> bool {
    matches!(unit.life, Life::Dead { .. }) || unit.health <= 0
}

/// `(v × p) / 100`: the 32-bit product, checked, then the `i32` division.
fn percent(v: i32, p: i32) -> Result<i32, CombatError> {
    Ok(mul(v, p)? / PERCENT)
}

/// One tick of `HPTimeChange` for `unit` (module documentation): `None` where the body returns
/// before any call (a dead unit, the switch, snow-war mode). `stream` is the unit's stream A; `now_s`
/// the server's seconds the triggers compare their stamps with.
///
/// # Errors
/// [`CombatError::Overflow`] for inputs whose 32-bit products leave `i32` (content far outside the
/// client's ranges).
pub fn tick(
    unit: &Unit,
    inputs: &RegenInputs,
    stream: &mut FRandomStream,
    now_s: i32,
    settings: &RegenSettings,
) -> Result<Option<RegenTick>, CombatError> {
    if is_dead(unit) || settings.stopped || settings.snow_war {
        return Ok(None);
    }
    let mut mp_pct = PERCENT;
    let mut hp_pct = PERCENT;
    let mut hp_proc = false;
    // (1) The item HP-regeneration proc.
    let item = &inputs.item;
    if item.hp_success_rate > 0
        && item.hp_regen > 0
        && settings.hp_proc_on
        && stream.rand_range(PROC_ROLL.0, PROC_ROLL.1) <= item.hp_success_rate
    {
        hp_proc = true;
        hp_pct = add(item.hp_regen, PERCENT)?;
    }
    let triggers = low_hp_triggers(&inputs.low_hp, now_s, stream, settings);
    // (2) The item MP-regeneration proc.
    if item.mp_success_rate > 0
        && item.mp_regen > 0
        && settings.mp_proc_on
        && stream.rand_range(PROC_ROLL.0, PROC_ROLL.1) <= item.mp_success_rate
    {
        mp_pct = add(item.mp_regen, PERCENT)?;
    }
    // (3) The low-mana rule; it overwrites (2).
    if LOW_MANA_CLASSES.contains(&inputs.class)
        && unit.mana < percent(unit.max_mana, LOW_MANA_SHARE)?
    {
        mp_pct = LOW_MANA_PERCENT;
    }
    mp_pct = add(mp_pct, inputs.mana_rec_percent)?;
    let stance = Stance {
        unit,
        inputs,
        hp_pct,
        mp_pct,
    };
    let (hp, mp, order) = match inputs.res_hp_type {
        PlayerResHpType::PlayerUserStanding => {
            let (hp, mp) = stance.standing(hp_proc)?;
            (hp, mp, RegenOrder::ManaFirst)
        }
        PlayerResHpType::PlayerUserSitdown => {
            let (hp, mp) = stance.sitting()?;
            (hp, mp, RegenOrder::HealthFirst)
        }
        // Dead 2, mining 3, wood 4, fish 5, farm 6 … 10: nothing.
        _ => (0, 0, RegenOrder::ManaFirst),
    };
    Ok(Some(RegenTick {
        hp,
        mp,
        order,
        triggers,
    }))
}

/// The stance terms of one tick.
struct Stance<'a> {
    unit: &'a Unit,
    inputs: &'a RegenInputs,
    hp_pct: i32,
    mp_pct: i32,
}

impl Stance<'_> {
    /// Standing: MP `(trunc((L × (1/300) + 0.2) × L + 3.2) × mp_pct) / 100` when `OPEN(+0xEFC)` is 0
    /// and MP is not full; HP `((trunc((L × (1/30) + 1.0) × L) + 3) × hp_pct) / 100` only with
    /// `OturmadanDoldur` or an HP proc. `(hp, mp)`.
    fn standing(&self, hp_proc: bool) -> Result<(i32, i32), CombatError> {
        let (unit, inputs) = (self.unit, self.inputs);
        let l = f64::from(inputs.level);
        let mp = if inputs.open.standing_mp_stop == 0 && unit.max_mana != unit.mana {
            let term = truncate_f64((l * MP_LEVEL_FACTOR + MP_LEVEL_TERM) * l + MP_BASE);
            percent(term, self.mp_pct)?
        } else {
            0
        };
        let hp = if inputs.fill_without_sitting || hp_proc {
            let term = truncate_f64((l * HP_LEVEL_FACTOR + HP_LEVEL_TERM) * l);
            percent(add(term, STANDING_HP_BASE)?, self.hp_pct)?
        } else {
            0
        };
        Ok((hp, mp))
    }

    /// Sitting: a game master is refilled to the maxima; else HP
    /// `trunc(((L × (1/30) + 1.0) × L + 3.0 + OPEN(+0x12A6)) × hp_pct × 0.01 × OPEN(+0xAD8)) / 100`
    /// when HP is not full, and MP
    /// `((((OPEN(+0x12A8) + 3 + (MaxMana × 5) / (L + 29)) × mp_pct) / 100) × OPEN(+0xADC)) / 100`
    /// when MP is not full. `(hp, mp)`.
    fn sitting(&self) -> Result<(i32, i32), CombatError> {
        let (unit, inputs) = (self.unit, self.inputs);
        if inputs.authority == GAME_MASTER {
            return Ok((unit.max_health, unit.max_mana));
        }
        let open = &inputs.open;
        let l = f64::from(inputs.level);
        let hp = if unit.max_health == unit.health {
            0
        } else {
            let term = ((l * HP_LEVEL_FACTOR + HP_LEVEL_TERM) * l
                + SITTING_HP_BASE
                + f64::from(open.sitting_hp_bonus))
                * f64::from(self.hp_pct)
                * SITTING_PERCENT_FACTOR
                * f64::from(open.sitting_hp_percent);
            truncate_f64(term) / PERCENT
        };
        if unit.max_mana == unit.mana {
            return Ok((hp, 0));
        }
        let level = i32::from(inputs.level);
        let share = mul(unit.max_mana, SITTING_MP_MANA_FACTOR)? / (level + SITTING_MP_LEVEL_OFFSET);
        let base = add(
            add(i32::from(open.sitting_mp_bonus), SITTING_MP_BASE)?,
            share,
        )?;
        let mp = percent(percent(base, self.mp_pct)?, open.sitting_mp_percent)?;
        Ok((hp, mp))
    }
}

/// A living monster's tick (module documentation): `(MaxHp × MonsterRegenPercent) / 100`, applied
/// as a positive HP change; 0 for a dead or a full unit. The client's switches of `HPTimeChange`
/// are not read: the monster's regeneration is not that body.
///
/// # Errors
/// [`CombatError::Overflow`] for a maximum whose product leaves `i32`.
pub fn monster_tick(unit: &Unit, settings: &RegenSettings) -> Result<i32, CombatError> {
    if is_dead(unit) || unit.health >= unit.max_health {
        return Ok(0);
    }
    percent(unit.max_health, settings.monster_percent)
}
