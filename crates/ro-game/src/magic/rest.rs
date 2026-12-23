//! Where the caster of an open cast stands (Phase 4 Task 23, round 2; gate 2 of [`super::cast`]).
//!
//! **The client stops at once.** A skill whose animation holds the caster (cast bars and arrow skills)
//! runs `MMOWaitSkillMove` before its request leaves: `NativeStopAllMovement`, then no move for 0.2 s. So
//! the caster stands when c2s 0x19 arrives, but the server does not know where: the last movement state
//! is up to one interval old and still says that it runs. The next state carries the place. Official
//! captures: 24 of 61 own opens came while the last state said 440 to 685 cm/s; the next state, 0.02 to
//! 0.16 s later, always said 0 and lay 0 to 90 cm further on; the 20 that came to their landing were
//! accepted.
//!
//! **The rule.** The place of the caster is its first reported rest after the open, if it lies within
//! the way of one state interval ([`STATE_INTERVAL`] at the unit's own speed) and the tolerance
//! (`CastAnchorToleranceCm`) of where it stood. Until then a state may still move, for one
//! interval. Anything else is a caster that walks: its landing is refused. A caster whose last
//! state before the open said 0 has its place already; a rest reported after the open still corrects it
//! (it may have started to run since).
//!
//! **In the air** the client neither stops (`MMOWaitSkillMove` returns while it falls or flies,
//! `MMOPlayerController_C` entry 95080, 0x1742C) nor refuses the cast (no gate of `ClinetSendSkillDoldur`
//! or of the native `MagicPacketSendKontrol` `0x14561DCD0` reads the movement mode); its next tick with
//! the cast held gives it up (`OnNativeTick`, `ModularPlayerCharacter_C` 0x9F04 to 0xA1C9: velocity not 0
//! and falling, then `MoveRightStopAnim`, c2s 0x16). A landing can only come from a caster that touched
//! the ground first. So a state in the air is no rest and no walk: the braking starts when it touches
//! down, and the way counts along the ground. No official cast in the air was captured (0 of 805 own
//! casts, 2 falling states in all captures).
//!
//! **What is guessed:** the official refusal. The client never lands a cast it walked out of (it sends
//! c2s 0x16), so no refused landing was captured; the tolerance is HDKO's.

use std::time::{Duration, Instant};

use glam::Vec3;

use crate::unit::Unit;

/// The longest time between two states of a moving client: 0.183 s in the captures, and the client's
/// own hold after the stop is 0.2 s (`Delay(0.2)` of `MMOWaitSkillMove`).
pub const STATE_INTERVAL: Duration = Duration::from_millis(200);

/// The place of an open cast's caster (module documentation).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CastRest {
    /// Where the server saw the caster at the open.
    from: Vec3,
    /// How far from there it may come to rest, cm.
    reach_cm: f32,
    /// Until when a state may still move.
    braking_until: Instant,
    /// The place the landing is judged from; `None` while the caster is not known to stand.
    anchor: Option<Vec3>,
    /// The place is final: the rest was reported, or the caster walks.
    settled: bool,
    /// The caster was in the air since the open: the way counts along the ground.
    airborne: bool,
}

impl CastRest {
    /// The place of `unit` as the server knows it at the open.
    pub fn at_open(unit: &Unit, opened_at: Instant, tolerance_cm: f32) -> Self {
        let way_cm = unit.effective_speed().cm_per_s * STATE_INTERVAL.as_secs_f32();
        Self {
            from: unit.position,
            reach_cm: way_cm + tolerance_cm,
            braking_until: crate::deadline::lock_until(opened_at, STATE_INTERVAL),
            anchor: (!unit.motion.is_moving() && !unit.motion.is_falling())
                .then_some(unit.position),
            settled: false,
            airborne: unit.motion.is_falling(),
        }
    }

    /// An accepted state of the caster at `now`: it stands at `position`, still moves there, or is in
    /// the air.
    pub fn reported(&mut self, position: Vec3, moving: bool, falling: bool, now: Instant) {
        if self.settled {
            return;
        }
        if falling {
            self.airborne = true;
            self.anchor = None;
            self.braking_until = crate::deadline::lock_until(now, STATE_INTERVAL);
            return;
        }
        if !moving && self.way_cm(position) <= self.reach_cm {
            self.anchor = Some(position);
        }
        self.settled = !moving || now > self.braking_until;
    }

    /// Whether a caster at `position` left its place, or never took one.
    pub fn left(&self, position: Vec3, tolerance_cm: f32) -> bool {
        self.anchor
            .is_none_or(|anchor| anchor.distance(position) > tolerance_cm)
    }

    /// Whether a landing judged at `now` in the compute phase can tell already: a state of the same
    /// tick, applied before the landing, may still bring the rest.
    pub fn is_final(&self, now: Instant) -> bool {
        self.settled || (self.anchor.is_some() && now > self.braking_until)
    }

    /// How far a caster at `position` is from where the server saw it at the open, cm; along the
    /// ground for a caster that was in the air.
    pub fn way_cm(&self, position: Vec3) -> f32 {
        if self.airborne {
            self.from.truncate().distance(position.truncate())
        } else {
            self.from.distance(position)
        }
    }
}
