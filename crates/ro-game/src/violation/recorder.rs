//! The one place an instance records the violations of its players (R-SEC-3; Phase 4 Task 20, I-5;
//! Phase 8 G-P8-34).
//!
//! A changed client can put hundreds of refused requests into one datagram, and send one every tick.
//! Every violation is counted in `ro_violations_total{kind}`, and the instance hands every one to the
//! rules ([`crate::violation_policy`]) before it records it; only the lines are limited. Of one player
//! and kind only the first of a period ([`REPEAT_INTERVAL`], 60 s, that of `violation_log`'s lines of
//! a connection) is logged as it is; the rest of that period becomes one line, `violations repeated`,
//! with their `count`, their highest severity and what the last one was, written when the period is
//! over (at the next [`ViolationRecorder::flush`], or before the line of the next one). So a flood
//! writes two lines a minute for each player and kind, never one for each violation.
//!
//! **Off the navmesh (Phase 8 Task 18).** A player's move to a position beside the level's navmesh is
//! no violation: players are only observed until an hour of play shows no honest player there (T32),
//! and nothing of it reaches the rules. It is counted in `ro_moves_off_navmesh_total`, and noted
//! within the same limits: the first of a period as an `info` line with the position, the rest of the
//! period as one `debug` line with their count.

use std::collections::HashMap;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_util::CharacterId;

use super::{Severity, Violation, ViolationCounters, ViolationKind};
use crate::movement::SpeedMeasure;
use crate::violation_log::VIOLATION_LOG_INTERVAL;

/// The shortest time between two lines about a move applied without a verdict, of one player
/// (`instance::tick::movement`): a full GM's move, or one while an unwired speed source is active.
/// These moves are no violations and are not recorded here.
pub const LOG_INTERVAL: Duration = Duration::from_secs(1);

/// How long the repeats of a logged violation of one player and kind are counted instead of logged:
/// the period of every limited violation line (`violation_log`).
pub const REPEAT_INTERVAL: Duration = VIOLATION_LOG_INTERVAL;

/// The violations that followed a logged one inside its period.
#[derive(Debug, Clone, Copy)]
struct Repeats {
    logged_at: Instant,
    count: u64,
    severity: Severity,
    last: &'static str,
}

/// Counts every violation of an instance and logs what [the module](self) says.
#[derive(Debug)]
pub struct ViolationRecorder {
    counters: ViolationCounters,
    /// By player and kind; an entry lasts one [`REPEAT_INTERVAL`]. `None`: a violation that names no
    /// player.
    recent: HashMap<(Option<CharacterId>, ViolationKind), Repeats>,
    /// The moves beside the navmesh, by player; an entry lasts one [`REPEAT_INTERVAL`].
    off_mesh: HashMap<CharacterId, OffMesh>,
}

/// The moves beside the navmesh of one player since its last line.
#[derive(Debug, Clone, Copy)]
struct OffMesh {
    logged_at: Instant,
    count: u64,
    last: Vec3,
}

impl OffMesh {
    fn log(&self, character: CharacterId) {
        if self.count == 0 {
            return;
        }
        tracing::debug!(
            character_id = character.0,
            count = self.count,
            x = self.last.x,
            y = self.last.y,
            z = self.last.z,
            "moves off the navmesh repeated"
        );
    }
}

impl ViolationRecorder {
    /// A recorder over `counters`.
    pub fn new(counters: ViolationCounters) -> Self {
        Self {
            counters,
            recent: HashMap::new(),
            off_mesh: HashMap::new(),
        }
    }

    /// The counters, for what is counted without a line of its own.
    pub fn counters(&self) -> &ViolationCounters {
        &self.counters
    }

    /// Records `violation`, which happened at `now`.
    pub fn record(&mut self, violation: &Violation, now: Instant) {
        if self.is_first(violation, now) {
            violation.record(&self.counters);
        } else {
            violation.count(&self.counters);
        }
    }

    /// Records a refused move at `now`; its line carries the speed check's `measure`.
    pub fn record_move(
        &mut self,
        violation: &Violation,
        measure: Option<&SpeedMeasure>,
        now: Instant,
    ) {
        if self.is_first(violation, now) {
            violation.record_move(&self.counters, measure);
        } else {
            violation.count(&self.counters);
        }
    }

    /// Notes a move of `character` to `position`, beside the level's navmesh, at `now` (see [the
    /// module](self)): counted, the first of a period logged at `info`. No violation, so no rule sees
    /// it.
    pub fn observe_off_mesh(&mut self, character: CharacterId, position: Vec3, now: Instant) {
        self.counters.off_navmesh();
        if let Some(seen) = self.off_mesh.get_mut(&character) {
            if now.saturating_duration_since(seen.logged_at) < REPEAT_INTERVAL {
                seen.count = seen.count.saturating_add(1);
                seen.last = position;
                return;
            }
            seen.log(character);
        }
        self.off_mesh.insert(
            character,
            OffMesh {
                logged_at: now,
                count: 0,
                last: position,
            },
        );
        tracing::info!(
            character_id = character.0,
            x = position.x,
            y = position.y,
            z = position.z,
            "move off the navmesh (observed, not refused)"
        );
    }

    /// Logs the number of the repeats whose interval is over at `now`. Once per tick.
    pub fn flush(&mut self, now: Instant) {
        self.off_mesh.retain(|character, seen| {
            let lasts = now.saturating_duration_since(seen.logged_at) < REPEAT_INTERVAL;
            if !lasts {
                seen.log(*character);
            }
            lasts
        });
        self.recent.retain(|(character, kind), repeats| {
            let lasts = now.saturating_duration_since(repeats.logged_at) < REPEAT_INTERVAL;
            if !lasts {
                repeats.log(*character, *kind);
            }
            lasts
        });
    }

    /// Whether `violation` is logged; a repeat is noted.
    fn is_first(&mut self, violation: &Violation, now: Instant) -> bool {
        let key = (violation.context.character, violation.kind);
        if let Some(repeats) = self.recent.get_mut(&key) {
            if now.saturating_duration_since(repeats.logged_at) < REPEAT_INTERVAL {
                repeats.count = repeats.count.saturating_add(1);
                repeats.severity = repeats.severity.max(violation.severity);
                repeats.last = violation.context.detail;
                return false;
            }
            repeats.log(key.0, key.1);
        }
        self.recent.insert(
            key,
            Repeats {
                logged_at: now,
                count: 0,
                severity: violation.severity,
                last: violation.context.detail,
            },
        );
        true
    }
}

impl Repeats {
    fn log(&self, character: Option<CharacterId>, kind: ViolationKind) {
        if self.count == 0 {
            return;
        }
        tracing::warn!(
            kind = kind.as_str(),
            severity = self.severity.as_str(),
            character_id = character.map(|c| c.0),
            count = self.count,
            last = self.last,
            "violations repeated"
        );
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, reason = "tests")]

    use super::*;
    use crate::log_lines::LogLines;
    use crate::violation::ViolationContext;
    use metrics_exporter_prometheus::{PrometheusBuilder, PrometheusRecorder};

    const ALICE: CharacterId = CharacterId(7);
    const BOB: CharacterId = CharacterId(8);

    fn violation(character: CharacterId, kind: ViolationKind) -> Violation {
        Violation {
            kind,
            severity: Severity::Medium,
            context: ViolationContext {
                character: Some(character),
                opcode: None,
                detail: "test",
            },
        }
    }

    /// A recorder whose counters count into `metrics` alone.
    fn recorder(metrics: &PrometheusRecorder) -> ViolationRecorder {
        ViolationRecorder::new(metrics::with_local_recorder(
            metrics,
            ViolationCounters::register,
        ))
    }

    /// Whether `metrics` counted `count` violations of `kind`.
    fn counted(metrics: &PrometheusRecorder, kind: ViolationKind, count: u64) -> bool {
        let sample = format!(
            "ro_violations_total{{kind=\"{}\"}} {count}\n",
            kind.as_str()
        );
        metrics.handle().render().contains(&sample)
    }

    /// G-P8-34: a hundred violations of one player and kind, spread over one period, write one line;
    /// their number comes in one more line when the period is over. Every one is counted.
    #[test]
    fn a_hundred_violations_of_one_kind_in_a_period_write_one_line() {
        let lines = LogLines::default();
        let _guard = lines.install();
        let metrics = PrometheusBuilder::new().build_recorder();
        let mut log = recorder(&metrics);
        let start = Instant::now();
        let kind = ViolationKind::MalformedPacket;
        assert_eq!(lines.count(&["WARN"]), 0, "vacuum guard: nothing before");
        assert!(!counted(&metrics, kind, 1), "vacuum guard: nothing counted");
        let step = REPEAT_INTERVAL / 100;
        for n in 0..100_u32 {
            let now = start + step * n;
            log.record(&violation(ALICE, kind), now);
            log.flush(now);
        }
        assert_eq!(
            lines.count(&["violation kind=\"malformed_packet\"", "character_id=7 "]),
            1
        );
        assert_eq!(
            lines.count(&["violations repeated"]),
            0,
            "the period is not over"
        );
        assert!(
            counted(&metrics, kind, 100),
            "{}",
            metrics.handle().render()
        );
        log.flush(start + REPEAT_INTERVAL);
        assert_eq!(
            lines.count(&[
                "violations repeated",
                "kind=\"malformed_packet\"",
                "character_id=7 ",
                "count=99 "
            ]),
            1
        );
        assert_eq!(lines.count(&["WARN"]), 2, "two lines for a hundred");
        assert!(counted(&metrics, kind, 100), "the lines count nothing");
    }

    /// Another kind or another player writes a line of its own in the same period; so does a refused
    /// move.
    #[test]
    fn another_kind_or_player_writes_its_own_line() {
        let lines = LogLines::default();
        let _guard = lines.install();
        let metrics = PrometheusBuilder::new().build_recorder();
        let mut log = recorder(&metrics);
        let start = Instant::now();
        let third = REPEAT_INTERVAL / 3;
        for n in 0..3_u32 {
            log.record(
                &violation(ALICE, ViolationKind::MalformedPacket),
                start + third * n,
            );
        }
        log.record(&violation(BOB, ViolationKind::MalformedPacket), start);
        log.record(&violation(ALICE, ViolationKind::UnexpectedMessage), start);
        for n in 0..2_u32 {
            log.record_move(
                &violation(BOB, ViolationKind::SpeedExceeded),
                None,
                start + third * n,
            );
        }
        log.flush(start + third * 2);
        assert_eq!(
            lines.count(&["violation kind=\"malformed_packet\"", "character_id=7 "]),
            1
        );
        assert_eq!(
            lines.count(&["violation kind=\"malformed_packet\"", "character_id=8 "]),
            1
        );
        assert_eq!(
            lines.count(&["violation kind=\"unexpected_message\"", "character_id=7 "]),
            1
        );
        assert_eq!(
            lines.count(&["move refused", "kind=\"speed_exceeded\"", "character_id=8 "]),
            1
        );
        assert_eq!(lines.count(&["WARN"]), 4, "one line each, nothing more");
        assert!(counted(&metrics, ViolationKind::MalformedPacket, 4));
        assert!(counted(&metrics, ViolationKind::UnexpectedMessage, 1));
        assert!(counted(&metrics, ViolationKind::SpeedExceeded, 2));
    }

    /// A new period writes again: the first violation after the period has a line of its own, after the
    /// number of those the last period left out.
    #[test]
    fn a_new_period_writes_again() {
        let lines = LogLines::default();
        let _guard = lines.install();
        let metrics = PrometheusBuilder::new().build_recorder();
        let mut log = recorder(&metrics);
        let start = Instant::now();
        let kind = ViolationKind::InvalidPosition;
        log.record(&violation(ALICE, kind), start);
        log.record(
            &violation(ALICE, kind),
            start + REPEAT_INTERVAL - Duration::from_millis(1),
        );
        assert_eq!(lines.count(&["WARN"]), 1, "the second is in the period");
        log.record(&violation(ALICE, kind), start + REPEAT_INTERVAL);
        assert_eq!(
            lines.count(&["violation kind=\"invalid_position\"", "character_id=7 "]),
            2
        );
        assert_eq!(
            lines.count(&["violations repeated", "character_id=7 ", "count=1 "]),
            1
        );
        assert_eq!(lines.count(&["WARN"]), 3);
        assert!(counted(&metrics, kind, 3));
    }
}
