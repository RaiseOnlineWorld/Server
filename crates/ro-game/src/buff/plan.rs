//! What a type-4 row does to one victim (plan Phase 3 Task 28; `magst` §3.4, HDKO `ME:6036-6394`),
//! computed read-only against the tick's state; the apply of [`crate::effect::Effect::ApplyBuff`]
//! judges it again against the state then. In HDKO's order:
//!
//! 1. the resist roll of a slow or a stun on a player (F12, [`lands`]): Rise has no rate column, so
//!    the roll runs only with the operator's `magic_server_setting.ice_lightning_status_rate`;
//!    without it the effect lands (registered); monsters never resist;
//! 2. a debuff of a kind already active is a refresh: the old entry goes **before** the stats a
//!    percent column scales are read, so the percent reads the unbuffed value ([`Unbuffed`]);
//! 3. the amounts of the columns the buff type names ([`super::columns`]);
//! 4. the end time;
//! 5. a buff of a kind already active is refused (and a speed-up while a slow runs).
//!
//! Apply then writes the entry, pushes the stats and announces it (s2c 0x23).

use std::time::{Duration, Instant};

use ro_content::{MagicId, MagicType4};

use super::columns::Unbuffed;
use super::{Buff, BuffType, amounts, columns, is_debuff};
use crate::combat::CombatFields;
use crate::random_stream::FRandomStream;
use crate::unit::{Unit, UnitRef};

/// The resistance cap of the slow and stun roll (`guessed (HDKO)`, `K/Magic.h:1383`: 2369
/// `maxres = 250`; K155, register row).
pub const RESIST_CAP: i32 = 250;
/// The upper bound of the roll (`guessed (HDKO)`, `K/Magic.h:1384`: 2369 `myrand(0, 10000)`; K155).
pub const RESIST_ROLL_MAX: i32 = 10_000;
/// The percent base of the capped resistance (`guessed (HDKO)`, `K/Magic.h:1385`; K155).
pub const RESIST_PERCENT_BASE: i32 = 100;
/// The weight of the resistance percent against the roll (`guessed (HDKO)`, `K/Magic.h:1386`: 2369
/// `CheckIceLightSpeed`'s `rand + rate × 3`; K155).
pub const RESIST_WEIGHT: i32 = 3;
/// The index of the cold resistance among the six (`m_sColdR`, `fad` §0.3).
const COLD: usize = 1;
/// The index of the lightning resistance among the six (`m_sLightningR`).
const LIGHTNING: usize = 2;

/// Why a victim gets nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VictimRefusal {
    /// The victim resisted the slow or stun.
    Resisted,
    /// A buff of the kind is active on the victim (or a speed-up meets a slow): refused, the old
    /// entry keeps running.
    Active,
    /// The victim is dead or gone.
    Gone,
    /// The effect does not work on this victim (a boss, a monster, a debuff immunity;
    /// [`crate::magic::debuff`]).
    Immune,
    /// The buff's end is beyond the clock's range (a corrupt stored time left, a content duration
    /// no tick reaches; final review A I-3, B m-4): nothing lands.
    DurationOutOfRange,
}

/// One victim of a type-4 row as the planner reads it.
#[derive(Debug, Clone, Copy)]
pub struct Victim<'a> {
    /// The victim.
    pub who: UnitRef,
    /// Its unit core.
    pub unit: &'a Unit,
    /// Its damage-body fields (the resistances of the roll); `None` for a unit without them.
    pub fields: Option<&'a CombatFields>,
}

/// The cast a row comes from.
#[derive(Debug, Clone, Copy)]
pub struct Source {
    /// The caster.
    pub caster: UnitRef,
    /// The skill.
    pub magic: MagicId,
    /// The skill is offensive (an enemy moral): only then does a slow or a stun roll.
    pub offensive: bool,
    /// The operator's status rate (`magic_server_setting.ice_lightning_status_rate`); `None`: Rise
    /// behaviour, the effect lands.
    pub status_rate: Option<i32>,
}

/// The buff `row` puts on `victim` for `duration` from `now` (module documentation). The roll draws
/// from `stream` (the caster's stream A; replayed by the landing).
///
/// # Errors
/// [`VictimRefusal`] when the victim gets nothing.
pub fn victim(
    source: &Source,
    row: &MagicType4,
    victim: &Victim<'_>,
    duration: Duration,
    now: Instant,
    stream: &mut FRandomStream,
) -> Result<Buff, VictimRefusal> {
    let unit = victim.unit;
    if matches!(unit.life, crate::unit::Life::Dead { .. }) || unit.health <= 0 {
        return Err(VictimRefusal::Gone);
    }
    let ends_at =
        crate::deadline::deadline(now, duration).ok_or(VictimRefusal::DurationOutOfRange)?;
    let kind = BuffType(row.buff_type);
    if !lands(source, kind, victim, stream) {
        return Err(VictimRefusal::Resisted);
    }
    let debuff = is_debuff(row);
    if unit.buffs.refuses(kind, debuff) {
        return Err(VictimRefusal::Active);
    }
    // The stats a percent scales are read without any buff's amount: a replaced debuff of the same
    // kind is gone before they are read.
    let base = Unbuffed {
        max_health: unit
            .max_health
            .saturating_sub(unit.buffs.terms().max_health),
    };
    let applied = columns(kind).map_or_else(Default::default, |set| amounts(set, row, base));
    if columns(kind).is_none() {
        tracing::debug!(
            magic_id = source.magic.0,
            buff_type = row.buff_type,
            "buff type without a column set: an entry without amounts (registered)"
        );
    }
    Ok(Buff {
        magic: source.magic,
        kind,
        ends_at,
        caster: source.caster,
        applied,
        debuff,
        speed_percent: row.movement_speed_percent,
    })
}

/// The resist roll of F12 (`guessed (HDKO)`, `ME:5968-6034`): a slow or a stun of an offensive skill
/// on a player lands when `rate > roll + percent × 3`, the percent being the victim's cold (slow) or
/// lightning (otherwise) resistance plus its resistance bonus, capped at 250, as a percent of 250.
/// A monster never resists; without an operator rate nothing is rolled and the effect lands; a rate
/// of 0 never lands (2369's `CheckIceLightSpeed`).
pub fn lands(
    source: &Source,
    kind: BuffType,
    victim: &Victim<'_>,
    stream: &mut FRandomStream,
) -> bool {
    let rolls = matches!(victim.who, UnitRef::Player(_))
        && source.offensive
        && (kind == BuffType::SPEED || kind == BuffType::SLOW || kind == BuffType::STUN);
    let (true, Some(rate)) = (rolls, source.status_rate) else {
        return true;
    };
    if rate == 0 {
        return false;
    }
    let resistance = victim.fields.map_or(0, |f| {
        let index = if kind == BuffType::SLOW {
            COLD
        } else {
            LIGHTNING
        };
        f.resistances
            .get(index)
            .copied()
            .unwrap_or(0)
            .saturating_add(i32::from(f.resistance_bonus))
    });
    let percent = resistance.clamp(0, RESIST_CAP) * RESIST_PERCENT_BASE / RESIST_CAP;
    let roll = stream.rand_range(0, RESIST_ROLL_MAX);
    rate > roll.saturating_add(percent.saturating_mul(RESIST_WEIGHT))
}

/// The duration of a type-4 row.
pub fn duration_of(row: &MagicType4) -> Duration {
    Duration::from_secs(u64::from(row.duration_seconds))
}
