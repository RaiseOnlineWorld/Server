//! The speed of the buffs (K96; study S23; `magst` §4.6; `blk3` R3-07; `docs/phase-4/re-combat.md`
//! RE-15): two layers.
//!
//! - **The buff layer** has one entry per buff type, so a speed buff (6) and a slow (40) are two
//!   entries, each with its own duration, s2c 0x23 and end notice.
//! - **The movement layer** has one value, `Unit::speed.slot`, as the client's movement component
//!   holds one speed factor float (`SpeedPercend`, `+0x101c`; verified).
//!
//! [`fold`] is the one pure function between them, the client's own rule (verified, RE-15): there
//! is no fold. The speed type applied last assigns the factor (`MMOCharacter_C.MultiCastType4Event`:
//! `Speed / 100`, 0 for a stun or a freeze), and the end of any speed type sets it to 1.0
//! (`MagicType4DamageRemoveEvent`), even while another one still runs: the client does not bring
//! the remaining one back, so a server that kept it would judge with a wrong limit. The speed types
//! are the client's `IsSpeedType` ([`BuffType::sets_speed_factor`]). HDKO's additive deltas are not
//! taken (`magst` finding 4).
//!
//! **The freeze** is a separate, single slot ([`Frozen`]): `SetFrezePlayer` keeps one flag, the
//! causing skill and an end of clamp(duration, 1 s, 5 s) after the world time (native
//! `0x1456B5F90`, verified); a new freeze overwrites the old one; a speed factor of 1.0 clears it on
//! the client. Stun (`BuffType` 47) fills it; a freeze row (22) would be routed to it, but the data
//! holds none.

use std::time::{Duration, Instant};

use ro_content::MagicId;

use super::{BuffSet, BuffType};
use crate::movement::{SpeedModifiers, SpeedSlot};

/// The last change of a speed kind of a [`BuffSet`]: what the movement slot follows.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpeedChange {
    /// No speed kind changed yet, or the last one ended: the slot is neutral.
    #[default]
    Reset,
    /// The entry of this speed kind was applied last: the slot holds its `Speed`.
    Assigned(BuffType),
}

/// The movement slot of `set` after `last_change` (module documentation): an assignment puts the
/// assigned entry's `Speed` in the slot (0 for a stun or a freeze), a reset makes it neutral. A
/// `Speed` that is no `u16` (no real row) assigns nothing: the slot stays neutral, never a raised
/// limit (Phase 2 review M-9).
pub fn fold(set: &BuffSet, last_change: SpeedChange) -> SpeedSlot {
    match last_change {
        SpeedChange::Reset => SpeedSlot::Neutral,
        SpeedChange::Assigned(kind) if kind.fills_freeze_slot() => set
            .get(kind)
            .map_or(SpeedSlot::Neutral, |_| SpeedSlot::Percent(0)),
        SpeedChange::Assigned(kind) => set
            .get(kind)
            .map_or(SpeedSlot::Neutral, |buff| slot_of(buff.speed_percent)),
    }
}

/// The slot of a `Speed`: no `u16` leaves it neutral ([`fold`]).
pub fn slot_of(speed_percent: i32) -> SpeedSlot {
    u16::try_from(speed_percent).map_or(SpeedSlot::Neutral, SpeedSlot::Percent)
}

/// The movement layer of `set` written into `modifiers`: the slot's [`fold`].
pub fn follow(set: &BuffSet, modifiers: &mut SpeedModifiers) {
    modifiers.slot = set.speed();
}

/// The freeze slot of a unit (study S23): the unit cannot move or act until `until`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Frozen {
    /// When the lock ends: the row's duration clamped like the client's.
    pub until: Instant,
    /// The skill that caused it.
    pub magic: MagicId,
}

/// The client's clamp of a freeze's duration (`SetFrezePlayer`, native `0x1456B5F90`, verified):
/// the bounds are the keys `FreezeMinMs` and `FreezeMaxMs`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FreezeClamp {
    /// `FreezeMinMs`.
    pub min: Duration,
    /// `FreezeMaxMs`.
    pub max: Duration,
}

impl FreezeClamp {
    /// The clamp of `mechanics`.
    pub fn of(mechanics: &ro_content::MechanicSettings) -> Self {
        let ms = |key| Duration::from_millis(u64::from(mechanics.ms(key)));
        Self {
            min: ms(ro_content::MsKey::FreezeMinMs),
            max: ms(ro_content::MsKey::FreezeMaxMs),
        }
    }

    /// The freeze of `magic` for a row of `duration` starting at `now`: `now + clamp(duration)`.
    /// A minimum above the maximum (a misconfigured table) takes the minimum.
    pub fn freeze(&self, magic: MagicId, duration: Duration, now: Instant) -> Frozen {
        let held = duration.min(self.max).max(self.min);
        Frozen {
            until: crate::deadline::lock_until(now, held),
            magic,
        }
    }
}
