//! The gates of a basic attack (plan Phase 3 Task 24): the swing interval (`GetRAttackInterval`
//! `0x14578D300`, `fad` §6), the one judge of every request ([`swing_due`]), the reach (the client's
//! gate `isInAttackRange` `0x1457CBCA0`, `fsd` §9) and their order ([`check_attack`], the structure
//! of `magst` §8 "Task 24": the attacker's state → the interval → the target → the reach).
//!
//! Neither the interval nor the distance is taken from the client: the request carries neither
//! (R-ARCH-6). The interval is judged on the server's clock, since the last **accepted** swing; a
//! swing that fails the target or the reach gate still uses its slot ([`AttackRefusal::uses_slot`]).

use std::time::{Duration, Instant};

use glam::Vec3;

use super::settings::CombatSettings;
use super::stats::CombatFields;
use super::target::{self, Combatant, TargetRefusal, ZoneRules};
use crate::unit::Life;

/// `2.0f`: the base delay without a weapon or with a shield, and the upper clamp.
const MAX_BASE_DELAY_S: f32 = 2.0;
/// `1.0f`: the lower clamp of the base delay.
const MIN_BASE_DELAY_S: f32 = 1.0;
/// `0.01f`: `Delay` is in hundredths of a second.
const DELAY_UNIT_S: f32 = 0.01;
/// `0.2f` (`0x3E4CCCCD`): the least interval.
pub const MIN_INTERVAL_S: f32 = 0.2;
/// `10.0`: the reach of an unarmed basic attack and the add to a weapon's `Range`, metres.
const BASIC_REACH_M: f32 = 10.0;
/// `0.01` (f64): UE centimetres to the gate's metres.
const CM_TO_M: f64 = 0.01;
/// `Kind / 10` of a shield.
const SHIELD_GROUP: u8 = 6;
/// A refused request sooner than the interval divided by this is a far faster stream than any
/// network jitter explains: a typed violation (R-SEC-3; ours, registered).
pub const FAR_FASTER_DIVISOR: u32 = 2;

/// The base delay `0x14578C240`: the right-hand weapon's row, else the left-hand's; none or a
/// shield 2.0 s; else `clamp(Delay × 0.01f, 1.0, 2.0)`. The durability is not tested here.
fn base_delay(fields: &CombatFields) -> f32 {
    let right = &fields.equipment.right.row;
    let left = &fields.equipment.left.row;
    let weapon = if right.num > 0 {
        right
    } else if left.num > 0 {
        left
    } else {
        return MAX_BASE_DELAY_S;
    };
    if weapon.kind / 10 == SHIELD_GROUP {
        return MAX_BASE_DELAY_S;
    }
    // `max(min(x, 2.0), 1.0)` of the body; `x` comes from an integer, never NaN.
    (super::arith::to_f32(weapon.delay) * DELAY_UNIT_S).clamp(MIN_BASE_DELAY_S, MAX_BASE_DELAY_S)
}

/// `GetRAttackInterval` in seconds: the base delay divided by `m_fRAttackSpeedMult` when it is
/// above 0, at least 0.2 s.
pub fn swing_interval(fields: &CombatFields) -> f32 {
    let mut d = base_delay(fields);
    if fields.attack_speed_mult > 0.0 {
        d /= fields.attack_speed_mult;
    }
    d.max(MIN_INTERVAL_S)
}

/// The interval as a duration; an interval too long for a [`Duration`] never ends.
pub fn interval_duration(seconds: f32) -> Duration {
    Duration::try_from_secs_f32(seconds).unwrap_or(Duration::MAX)
}

/// Whether a swing at `now` is due: no swing was accepted yet, or `interval` minus `tolerance` has
/// passed since the last accepted one. The one judge of every request, so repeated requests never
/// raise the hit rate.
pub fn swing_due(
    last: Option<Instant>,
    interval: Duration,
    tolerance: Duration,
    now: Instant,
) -> bool {
    last.is_none_or(|last| {
        now.saturating_duration_since(last)
            .saturating_add(tolerance)
            >= interval
    })
}

/// The 3D centre-to-centre distance in metres of the client's gate (`0x145608F40`): f64 until the
/// final narrowing, `sqrt(dy² + dx² + dz²) × 0.01`.
pub fn distance_m(a: Vec3, b: Vec3) -> f32 {
    let dx = f64::from(a.x) - f64::from(b.x);
    let dy = f64::from(a.y) - f64::from(b.y);
    let dz = f64::from(a.z) - f64::from(b.z);
    #[expect(
        clippy::cast_possible_truncation,
        reason = "the body narrows the f64 distance to f32 (cvtsd2ss)"
    )]
    let metres = ((dy * dy + dx * dx + dz * dz).sqrt() * CM_TO_M) as f32;
    metres
}

/// The weapon's `Range` of `isInAttackRange` (`fsd` §9.2): slot 6's with durability left, else slot
/// 8's (any non-zero durability); 0 without one. Added in metres by the gate.
pub fn weapon_range_m(fields: &CombatFields) -> f32 {
    let right = &fields.equipment.right;
    let left = &fields.equipment.left;
    if right.item_num != 0 && right.duration > 0 {
        super::arith::to_f32(right.row.range)
    } else if left.item_num != 0 && left.duration != 0 {
        super::arith::to_f32(left.row.range)
    } else {
        0.0
    }
}

/// The reach of a player's basic attack in metres (`isInAttackRange` with no skill): `Range + 10` of
/// the weapon in slot 6 with durability left, else of slot 8; 10 unarmed.
pub fn basic_reach_m(fields: &CombatFields) -> f32 {
    let weapon = weapon_range_m(fields);
    if weapon != 0.0 {
        weapon + BASIC_REACH_M
    } else {
        BASIC_REACH_M
    }
}

/// `isInAttackRange(target, 0)`: only a player is measured; the distance against the reach.
pub fn in_reach(attacker: &Combatant<'_>, target: &Combatant<'_>) -> bool {
    if !attacker.fields.is_player() {
        return true;
    }
    distance_m(attacker.unit.position, target.unit.position) <= basic_reach_m(attacker.fields)
}

/// What a request attacks with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackKind {
    /// The basic attack (c2s 0x06).
    Basic,
}

/// Why a basic attack request landed nothing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AttackRefusal {
    /// The attacker is dead.
    Dead,
    /// The attacker sits.
    Sitting,
    /// The attacker cannot act (it blinks, K111; its freeze slot holds a stun or a freeze, Task 28).
    CannotAct,
    /// The attacker rides (K323: no basic attack from a mount; the client does not gate it, RE
    /// 4518cbf8e). Judged before the interval, so it uses no slot.
    Mounted,
    /// A punishment of kind 5 (`AttackAndSkillPunishment`, or 24) holds the attacker (Phase 8 Task 19,
    /// [`crate::punished_action`]). Judged before the interval, so it uses no slot.
    Punished,
    /// Sooner than the swing interval since the last accepted swing by more than the tolerance.
    TooSoon {
        /// How much sooner than the interval the request came.
        early_by: Duration,
        /// Sooner than the interval divided by [`FAR_FASTER_DIVISOR`]: a typed violation.
        far_faster: bool,
    },
    /// The target refused ([`target::validate`]).
    Target(TargetRefusal),
    /// The target is beyond the reach.
    OutOfReach,
}

impl AttackRefusal {
    /// Whether the refused swing still used its interval slot: a request that passed the interval
    /// gate (the target and the reach are judged after the stamp).
    pub fn uses_slot(self) -> bool {
        matches!(self, Self::Target(_) | Self::OutOfReach)
    }

    /// The log value of the refusal.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Dead => "dead",
            Self::Sitting => "sitting",
            Self::CannotAct => "cannot_act",
            Self::Mounted => "mounted",
            Self::Punished => "punished",
            Self::TooSoon { .. } => "too_soon",
            Self::Target(refusal) => refusal.as_str(),
            Self::OutOfReach => "out_of_reach",
        }
    }
}

/// The gates of one basic attack in their order (module documentation).
///
/// # Errors
/// The first gate that refuses.
pub fn check_attack(
    attacker: &Combatant<'_>,
    target: &Combatant<'_>,
    rules: &ZoneRules,
    kind: AttackKind,
    now: Instant,
    settings: &CombatSettings,
) -> Result<(), AttackRefusal> {
    let AttackKind::Basic = kind;
    if matches!(attacker.unit.life, Life::Dead { .. }) || attacker.fields.is_dead() {
        return Err(AttackRefusal::Dead);
    }
    if attacker.sitting {
        return Err(AttackRefusal::Sitting);
    }
    if !attacker.can_attack {
        return Err(AttackRefusal::CannotAct);
    }
    let interval = interval_duration(swing_interval(attacker.fields));
    let last = attacker.unit.combat.last_basic_hit_at;
    if !swing_due(last, interval, settings.swing_tolerance, now) {
        let since = last.map_or(interval, |l| now.saturating_duration_since(l));
        let early_by = interval.saturating_sub(since);
        let far_faster = since < interval / FAR_FASTER_DIVISOR;
        return Err(AttackRefusal::TooSoon {
            early_by,
            far_faster,
        });
    }
    // A basic attack picks one target: a stealthed one only when detected (Task 31).
    target::select(attacker, target, rules).map_err(AttackRefusal::Target)?;
    if !in_reach(attacker, target) {
        return Err(AttackRefusal::OutOfReach);
    }
    Ok(())
}
