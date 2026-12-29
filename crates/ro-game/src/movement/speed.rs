//! The server-side speed check of client moves (K18, K91 (6), K94 P7, K96).
//!
//! A move proposed by the client (c2s 0x02 SmoothSync) is measured against the unit's
//! [`EffectiveSpeed`] over the server clock; the client's timestamps are never used (R-ARCH-6).
//!
//! **Window and anchor.** The distance is measured from an anchor, [`AcceptedMove`]: the position
//! and server time a window started at. It is seeded where the server places the unit (the start
//! point at the entry, later every teleport), so a server-side position set never counts as travel
//! (K94 P7). A move is allowed `effective × (1 + tolerance) × interval`, where the interval is the
//! server time since the anchor but at least the window (K91 (6): +25 % over 1 s). States that
//! arrive bunched by network jitter inside a window are therefore judged together, not per tick.
//! The first accepted move once the window has run out becomes the next anchor
//! ([`AcceptedMove::advanced`]); inside a window the anchor stays, so the allowance of a window is
//! spent once. Both the minimum interval and the restart rule are our design (guessed, register).
//!
//! **History (G-P2-11 b, Task 22).** A restart alone would let the end of one window and the start
//! of the next each use a full allowance. The move is therefore also measured from every point of
//! the unit's [`MoveHistory`] (its accepted moves since its placement) with the same rule: at most
//! `cap × (1 + tolerance) × max(server time since the point + slack, window)`, where the cap is the
//! highest speed since the point and the slack covers a state that arrived late (both in
//! [`crate::movement::history`]). The anchor is measured with the highest cap of the history and no
//! slack. The oldest point that refuses names the measurement.
//!
//! **Idle (K108).** SmoothSync sends no state while the pawn stands still. When the client sent no
//! 0x02 state for more than one window, the interval starts at `max(anchor time, now − window)`
//! ([`AcceptedMove::resumed`]), and the anchor keeps that later time (the caller stores it, whatever
//! the state held): idling earns no extra distance, also not through a state that is refused or
//! only turns the pawn. A client whose states keep coming (a refused client that keeps moving)
//! keeps the interval from the anchor, so it catches up when no correction re-seeds it (a `log`
//! policy, a player without a connection; [`crate::movement::correction`]). An anchor never moves
//! back in time.
//!
//! **Distance.** Horizontal (X/Y, Unreal Z is up): the movement component's speeds cap ground speed,
//! falling is driven by gravity (guessed, register). **Height (P9-521, K397 (2)):** a move that passes may rise
//! at most one step, one jump and the horizontal allowance of the same measurement ([`super::rise`], RE8-9);
//! falling stays free. A rise beyond it is refused as `InvalidPosition`, from the anchor and from every point of
//! the history, as the distance is.
//!
//! **The navmesh (Phase 8 Task 18).** The check never refuses a move for where it ends: a position
//! beside the level's navmesh is only counted (`zone::tcp_session::movement`,
//! `ro_moves_off_navmesh_total`), until an hour of play shows no honest player there (T32) and the
//! user decides about enforcing it.

use crate::movement::effective::{EffectiveSpeed, SpeedSource};
use crate::movement::history::MoveHistory;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use glam::Vec3;
use serde::Deserialize;
use std::time::{Duration, Instant};

/// Percent base of [`SpeedCheckConfig::tolerance_pct`].
const PERCENT: f64 = 100.0;

/// The speed check's tolerance (K91 (6)). There is no fixed maximum speed: the limit always comes
/// from the unit's effective speed (K96). The `[speed_check]` section of the server configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct SpeedCheckConfig {
    /// How much faster than the effective speed a move may be, in percent.
    pub tolerance_pct: u32,
    /// The shortest interval a move is measured over, and the silence after which the interval
    /// restarts (K108), in milliseconds.
    pub window_ms: u64,
}

impl SpeedCheckConfig {
    /// K91 (6): +25 % over a 1 s window (guessed, docs/phase-1/guessed-values.md).
    pub const K91: Self = Self {
        tolerance_pct: 25,
        window_ms: 1000,
    };

    fn window(&self) -> Duration {
        Duration::from_millis(self.window_ms)
    }
}

impl Default for SpeedCheckConfig {
    fn default() -> Self {
        Self::K91
    }
}

/// The anchor of the speed check: where and when (server clock) the current window started.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AcceptedMove {
    /// The position.
    pub position: Vec3,
    /// The server time.
    pub at: Instant,
}

impl AcceptedMove {
    /// The anchor a state taken at `now` is measured from (K108): after more than a window without
    /// a state (`last_state_at`), at most the last window counts, so the anchor's time moves up to
    /// `now − window`; otherwise the anchor itself.
    pub fn resumed(&self, last_state_at: Instant, now: Instant, cfg: &SpeedCheckConfig) -> Self {
        let window = cfg.window();
        if now.saturating_duration_since(last_state_at) <= window {
            return *self;
        }
        match now.checked_sub(window) {
            Some(window_start) if window_start > self.at => Self {
                position: self.position,
                at: window_start,
            },
            _ => *self,
        }
    }

    /// The anchor after the move to `position` at `now` was accepted: the move itself once the
    /// window has run out, else `None` (the anchor stays).
    pub fn advanced(&self, position: Vec3, now: Instant, cfg: &SpeedCheckConfig) -> Option<Self> {
        (now.saturating_duration_since(self.at) >= cfg.window())
            .then_some(Self { position, at: now })
    }
}

/// What the check measured.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SpeedMeasure {
    /// Horizontal distance from the anchor, cm.
    pub distance_cm: f64,
    /// Server time the move is measured over: since the anchor, or the last window after silence
    /// (K108).
    pub interval: Duration,
    /// The allowed distance, cm.
    pub limit_cm: f64,
    /// The effective speed the limit comes from, cm/s.
    pub speed_cm_per_s: f32,
}

impl SpeedMeasure {
    /// The interval in whole milliseconds, for logs.
    pub fn interval_ms(&self) -> u64 {
        u64::try_from(self.interval.as_millis()).unwrap_or(u64::MAX)
    }
}

/// A move beyond the limit the check could not judge because an unwired speed source is active
/// (K96): logged at `warn`, not counted, the move accepted.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ViolationCandidate {
    /// The measurement against the wired sources.
    pub measure: SpeedMeasure,
    /// The active source the speed does not include.
    pub unwired: SpeedSource,
}

/// What a move is measured from: the window's anchor, the move history and the server time of the
/// client's previous 0x02 state (the entry time before the first one).
#[derive(Debug, Clone, Copy)]
pub struct MoveBasis<'a> {
    /// The anchor of the current window (K94 P7), before the silence rule (K108).
    pub anchor: &'a AcceptedMove,
    /// The accepted moves since the unit's placement.
    pub history: &'a MoveHistory,
    /// The server time of the client's previous 0x02 state.
    pub last_state_at: Instant,
}

/// What a new speed anchor does to the speed check's state ([`crate::effect::Effect::SpeedAnchor`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AnchorKind {
    /// The window advances (the first accepted move once it ran out) or resumes after a silence
    /// (K108); the history keeps its points.
    Window,
    /// The history restarts at the anchor too: a move the check accepted without judging it (an
    /// unwired speed source, K96) or a full GM's move (K131); a lowered speed cap may do the same.
    Restart,
    /// A server-side position set (K94 P7): the history restarts, the player's placement epoch moves
    /// on (client-move effects computed before it are dropped) and the motion baseline resets
    /// (Task 21, `Unit::reset_motion`).
    Placement,
}

/// The verdict on a client move.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum MoveVerdict {
    /// Within the limit.
    Accept,
    /// Beyond the wired limit while an unwired source is active: accepted, logged as a candidate.
    AcceptUnjudged(ViolationCandidate),
    /// Refused: the position stays. The violation names no character; the caller sets it.
    Reject(Violation, SpeedMeasure),
}

/// The measurement of the move to `next` at `now` from the point `from` with the speed cap
/// `cap_cm_per_s`, over the interval plus `slack` (at least the window).
fn measure_from(
    from: &AcceptedMove,
    next: Vec3,
    now: Instant,
    cap_cm_per_s: f32,
    slack: Duration,
    cfg: &SpeedCheckConfig,
) -> SpeedMeasure {
    let interval = now.saturating_duration_since(from.at);
    let measured_over = interval.saturating_add(slack).max(cfg.window());
    let dx = f64::from(next.x) - f64::from(from.position.x);
    let dy = f64::from(next.y) - f64::from(from.position.y);
    let tolerance = (PERCENT + f64::from(cfg.tolerance_pct)) / PERCENT;
    SpeedMeasure {
        distance_cm: dx.hypot(dy),
        interval,
        limit_cm: f64::from(cap_cm_per_s) * tolerance * measured_over.as_secs_f64(),
        speed_cm_per_s: cap_cm_per_s,
    }
}

impl SpeedMeasure {
    /// Written as "not within" so that a distance that is not a number is refused too.
    fn exceeded(&self) -> bool {
        let within = self.distance_cm <= self.limit_cm;
        !within
    }
}

/// Judges the move from `basis` to `next` at server time `now` (see the module documentation):
/// from the anchor (resumed after a silence, K108), then from every point of the history. `next`
/// must be finite (the caller refuses other positions as malformed).
pub fn check_move(
    basis: MoveBasis<'_>,
    next: Vec3,
    now: Instant,
    speed: &EffectiveSpeed,
    cfg: &SpeedCheckConfig,
) -> MoveVerdict {
    let anchor = basis.anchor.resumed(basis.last_state_at, now, cfg);
    let current = speed.cm_per_s;
    let anchor_cap = current.max(basis.history.highest_cap());
    let from_anchor = measure_from(&anchor, next, now, anchor_cap, Duration::ZERO, cfg);
    // Newest point first, each with the highest cap since it; the oldest refusing point stays.
    let slack = basis.history.slack();
    let mut cap_since = current;
    let mut refusing = None;
    for point in basis.history.points().rev() {
        cap_since = cap_since.max(point.cap_cm_per_s);
        let measure = measure_from(&point.at, next, now, cap_since, slack, cfg);
        if measure.exceeded() {
            refusing = Some(measure);
        }
    }
    // The anchor's measurement, unless only a point of the history refuses the move.
    let measure = match refusing {
        Some(measure) if !from_anchor.exceeded() => measure,
        _ => from_anchor,
    };
    if !measure.exceeded()
        && let Some(measure) =
            rise_refusal(&anchor, from_anchor, basis.history, next, now, current, cfg)
    {
        return match speed.unwired {
            Some(unwired) => MoveVerdict::AcceptUnjudged(ViolationCandidate { measure, unwired }),
            None => MoveVerdict::Reject(
                violation(
                    ViolationKind::InvalidPosition,
                    "move higher than a step, a jump and a slope allow",
                ),
                measure,
            ),
        };
    }
    if measure.exceeded() {
        return match speed.unwired {
            Some(unwired) => MoveVerdict::AcceptUnjudged(ViolationCandidate { measure, unwired }),
            None => MoveVerdict::Reject(
                violation(
                    ViolationKind::SpeedExceeded,
                    "move farther than the effective speed allows",
                ),
                measure,
            ),
        };
    }
    MoveVerdict::Accept
}

/// The horizontal measurement of the first point, the anchor or a point of the history, from which the move to
/// `next` rises more than [`super::rise`] allows; `None` when it rises within every one.
fn rise_refusal(
    anchor: &AcceptedMove,
    from_anchor: SpeedMeasure,
    history: &MoveHistory,
    next: Vec3,
    now: Instant,
    current: f32,
    cfg: &SpeedCheckConfig,
) -> Option<SpeedMeasure> {
    if super::rise::rises_too_far(anchor, next, &from_anchor) {
        return Some(from_anchor);
    }
    let slack = history.slack();
    let mut cap_since = current;
    for point in history.points().rev() {
        cap_since = cap_since.max(point.cap_cm_per_s);
        let measure = measure_from(&point.at, next, now, cap_since, slack, cfg);
        if super::rise::rises_too_far(&point.at, next, &measure) {
            return Some(measure);
        }
    }
    None
}

fn violation(kind: ViolationKind, detail: &'static str) -> Violation {
    Violation {
        kind,
        // Lag or a client glitch can produce one; repeated ones need a modified client.
        severity: Severity::Medium,
        context: ViolationContext {
            character: None,
            opcode: None,
            detail,
        },
    }
}
