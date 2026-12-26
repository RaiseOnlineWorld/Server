//! The per-unit state of the magic engine (plan Phase 3 Task 25), held in the unit's combat state
//! ([`crate::unit::CombatState`]) and changed only in apply (R-ARCH-2): the open cast of a cast-bar
//! skill (D-11), the skill cooldowns and the over-time slots.

use std::collections::BTreeMap;
use std::time::Instant;

use ro_content::MagicId;

use super::rest::CastRest;
use crate::unit::{Unit, UnitRef};

/// A cast-bar skill the client opened with phase 1 (D-11; `magst` §2.3): its phase-3 request is
/// judged against it. Cleared by the landing request (landed or refused), by death, by a teleport
/// and by the tick's timeout. The client's skill-lock release (c2s 0x16) leaves it: the official
/// server still landed a cast whose release came 18 ms before its phase 3, 2 of 2
/// (`docs/phase-4/re-combat.md`, RE-23 addendum).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OpenCast {
    /// The skill.
    pub magic: MagicId,
    /// When the server accepted the phase-1 request (its own clock, R-ARCH-6).
    pub opened_at: Instant,
    /// Where the caster stands.
    pub rest: CastRest,
    /// When the client released the skill lock (c2s 0x16 with this skill): it walked out of the cast.
    /// Only a landing already on its way may follow ([`super::rest::STATE_INTERVAL`]); the timeout is
    /// no news.
    pub released_at: Option<Instant>,
    /// The caster was locked (a stun or a freeze) since the open: the cast has failed, also when the
    /// lock ends before the landing request (official patch 17.0.0, row 15). The cast stays open, so
    /// that the client's landing request finds it and is answered as a failure, not recorded as one
    /// without an open cast.
    pub locked: bool,
    /// When the tick closes the cast if no landing came: the nominal cast time plus
    /// `CastOpenTimeoutExtraMs`.
    pub expires_at: Instant,
    /// The ground point the phase-1 request aimed at, for a place-chosen area skill: the landing falls
    /// there when its own request names no point (play test 2026-12-25, `Stunning Bolt`).
    pub aimed: Option<glam::Vec3>,
}

impl OpenCast {
    /// The cast of `magic` that `unit` opens at `opened_at` as it stands then.
    pub fn of(
        unit: &Unit,
        magic: MagicId,
        opened_at: Instant,
        expires_at: Instant,
        tolerance_cm: f32,
    ) -> Self {
        Self {
            magic,
            opened_at,
            rest: CastRest::at_open(unit, opened_at, tolerance_cm),
            released_at: None,
            // A lock of the same apply pass may have come before the open.
            locked: unit.is_frozen(opened_at),
            expires_at,
            aimed: None,
        }
    }
}

/// The skill cooldowns of a unit: the time each skill is ready again (`OPEN(+0x19D8)`, the client's
/// map of cooldown ends; `fsd` §2, §10).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Cooldowns {
    ready_at: BTreeMap<MagicId, Instant>,
    /// How many skills were stamped so far.
    stamps: u32,
}

impl Cooldowns {
    /// When `magic` is ready again, if it is on cooldown at `now`.
    pub fn until(&self, magic: MagicId, now: Instant) -> Option<Instant> {
        self.ready_at.get(&magic).copied().filter(|end| *end > now)
    }

    /// Stamps `magic` ready again at `at`.
    pub fn stamp(&mut self, magic: MagicId, at: Instant) {
        self.ready_at.insert(magic, at);
        self.stamps = self.stamps.wrapping_add(1);
    }

    /// How many skills were stamped so far; it changes with every one the unit uses.
    pub fn stamps(&self) -> u32 {
        self.stamps
    }

    /// Whether a cooldown of a skill `of` accepts runs at `now` (the potion locks,
    /// [`super::potion`]).
    pub fn any_running(&self, now: Instant, of: impl Fn(MagicId) -> bool) -> bool {
        self.ready_at
            .iter()
            .any(|(magic, end)| *end > now && of(*magic))
    }

    /// Drops the cooldowns that ended by `now`.
    pub fn prune(&mut self, now: Instant) {
        self.ready_at.retain(|_, end| *end > now);
    }

    /// Number of stamped cooldowns.
    pub fn len(&self) -> usize {
        self.ready_at.len()
    }

    /// `true` if no cooldown is stamped.
    pub fn is_empty(&self) -> bool {
        self.ready_at.is_empty()
    }
}

/// What an over-time slot changes on its unit each step.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum OverTimeKind {
    /// HP damage (an over-time damage of `MAGIC_TYPE3`).
    Damage,
    /// HP healing.
    Heal,
    /// MP restoring (`direct_type` 2: `Squid`, the MP Recovery potions).
    Mana,
    /// HP and MP healing by the same amount (the over-time part of a rejuvenation potion,
    /// `direct_type` 114).
    Restore,
}

/// An over-time effect of `MAGIC_TYPE3` on a unit (F11, `guessed (HDKO)`): `ticks_left` steps of
/// `per_tick` every `every`, credited to `owner` so that a later tick still credits the kill
/// (`magst` §6).
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct OverTimeSlot {
    /// The skill.
    pub magic: MagicId,
    /// Who cast it.
    pub owner: UnitRef,
    /// What each step changes.
    pub kind: OverTimeKind,
    /// The amount of one step, 0 or more.
    pub per_tick: i32,
    /// The steps left.
    pub ticks_left: u32,
    /// The time of the next step.
    pub next_at: Instant,
    /// The step.
    pub every: std::time::Duration,
}
