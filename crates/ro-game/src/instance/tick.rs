//! The two-phase tick (spec 9.3): `input → compute → apply → persist → replicate`.
//!
//! Nothing here is `async` and nothing waits (R-ARCH-1): inputs are drained with `try_recv`,
//! outputs leave with `try_send`. Compute borrows the instance immutably and only collects
//! [`Effect`]s; apply is the only phase that changes state (R-ARCH-2).
//!
//! The instance turns its inputs into effects in queue order, before any system runs; effects that
//! name a player by character and admission are resolved at apply time, so a join and a leave of
//! the same tick are applied in queue order.
//!
//! A client request taken in the input phase is answered in the replicate phase of the same
//! tick, never parked for a later one (prototype rule, `C:/riseonlinepoc/docs/timing-audit.md`).
//! Periodic work (property updates, per-player timers that start at join) is driven by the `now`
//! every system receives, compared with deadlines the entities keep; the tick has no timers of its
//! own.
//!
//! The persist phase (spec 11.4, Task 29) writes the persistence queue with `try_enqueue` only:
//! - a final save for every player the apply phase removed (logout, disconnect, replaced, instance
//!   shutdown); how it ends is reported to World with the player's `LeaveReporter` (handover
//!   barrier). A final save refused because the queue is full is kept and offered again on the next
//!   ticks, before any newer one; it is never dropped and never reported as saved. Its refusal is
//!   counted per attempt and logged at most once per second per character;
//! - a periodic snapshot of every player whose save is due (`save_interval` after its join, then
//!   every `save_interval`, K91 (9), K94 P13). A refused snapshot is skipped: the next one carries
//!   a newer state.
//!
//! What the persist phase changes (save deadlines, refused final saves) is persistence bookkeeping,
//! not game state; game state changes only in apply (R-ARCH-2).

use super::Instance;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_util::CharacterId;
use std::time::{Duration, Instant};

mod apply;
pub(super) use apply::LeavesInTick;
mod compute;
mod concerns;
mod movement;
mod persist;
mod players;
mod replicate;
mod transfer;

pub(super) use persist::{queue_due_save, queue_snapshot};

/// The refusal of a final save that waits in the instance is logged at most this often per
/// character; every refusal is still counted (`ro_persist_rejected_total{reason="full"}`).
const UNSENT_FINAL_SAVE_LOG_INTERVAL: Duration = Duration::from_secs(1);

/// Runs `$body` inside a span named `$name` when the feature `tick-spans` is on: the phases of the tick
/// as a profiler shows them (Phase 8 Task 8, spec §16; `ro-bench --features tracy`). Without the
/// feature, which no release build turns on, it is `$body` alone.
macro_rules! phase {
    ($name:literal, $body:expr) => {{
        #[cfg(feature = "tick-spans")]
        let _phase = tracing::trace_span!($name).entered();
        $body
    }};
}

impl Instance {
    /// Runs one tick that started at `now` (read from the injected clock) and records its
    /// duration against the tick budget.
    pub fn tick(&mut self, now: Instant) {
        #[cfg(feature = "tick-spans")]
        let _tick = tracing::trace_span!("tick").entered();
        self.tick_at = now;
        self.send_waiting_gm_audit();
        phase!("input", {
            self.take_content();
            self.input_phase();
        });

        let mut effects = std::mem::take(&mut self.effects);
        let ai_stats = phase!("compute", self.compute_counted(now, &mut effects));
        // The queued casts and the released volleys were judged by this compute; apply may queue
        // new ones (Tasks 25, 25b).
        self.pending_casts.clear();
        self.pending_monster_casts.clear();
        self.pending_volleys.clear();
        self.pending_executions.clear();
        self.begin_zone_tick(now);
        // A fresh search budget, and the ways searched off the tick (Phase 8 Task 18).
        self.steering.begin_tick();
        // The area rates and the Sevenfold slots are the first steps of apply (R-ARCH-2), before this tick's effects.
        phase!("apply", self.apply(&mut effects));
        phase!("after_apply", {
            self.tell_helpers();
            self.finish_expiry_sweep(now);
            self.serve_rewards(now);
            self.serve_dungeons(now);
            self.end_sessions_after_nation_change(now);
            self.serve_spins();
            self.show_walk_styles(now);
            self.show_sign_ins(now);
            self.show_appearances(now);
            self.show_trades();
            self.violations.flush(now);
        });
        // Keep the allocation for the next tick (R-RUST-7).
        self.effects = effects;
        // Recorded after apply, once per tick (a compute run outside a tick counts nothing).
        self.metrics.record_ai(ai_stats);
        phase!("project", {
            self.project_players();
            self.project_dynamic(now);
            self.record_visible_counts();
        });

        phase!("persist", self.persist(now));
        phase!("replicate", self.replicate(now));
        self.inputs.clear();
        self.ticks = self.ticks.wrapping_add(1);

        let elapsed = self.clock.now().saturating_duration_since(now);
        self.metrics.record_tick(elapsed, self.budget);
    }
}

/// A violation of a client's UDP connection.
pub(super) fn client_violation(character: CharacterId, detail: &'static str) -> Violation {
    Violation {
        kind: ViolationKind::MalformedPacket,
        severity: Severity::Medium,
        context: ViolationContext {
            character: Some(character),
            opcode: None,
            detail,
        },
    }
}
