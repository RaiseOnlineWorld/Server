//! Tick and queue metrics of an instance (spec 16, R-RUST-8).
//!
//! The handles are registered once, when the instance is built, so recording inside the tick
//! neither allocates nor formats (R-RUST-7). They bind to the recorder that is active at that
//! moment: production installs the global recorder at boot, before any instance exists.
//!
//! - `ro_instance_open{instance_id}`: 1 while the instance runs, 0 once it ended, also by a panic; the
//!   exposition then leaves out every series with that `instance_id` (`ro-admin` `exposition.rs`)
//! - `ro_instances_ended_total{reason}`: instances that ended, `panic` or `stopped`
//!   ([`super::supervisor`])
//! - `ro_tick_duration_seconds{instance_id}`: histogram of the time one tick took
//! - `ro_tick_budget_overruns_total{instance_id}`: ticks that took longer than the tick period
//! - `ro_instance_players{instance_id}`: players in the instance
//! - `ro_inbound_dropped_total{instance_id}`: inputs dropped because the inbound queue was full
//!   ([`super::InstanceHandle::try_submit`])
//! - `ro_outbound_dropped_total{instance_id, queue}`: messages dropped because an outbound queue
//!   was full ([`super::Outbound`])
//! - `ro_tcp_stale_frames_total{instance_id}`: zone TCP messages of a replaced connection dropped
//!   because their admission is not the player's current one (G-P2-23)
//! - `ro_visible_actors{instance_id}`: histogram of the subjects one connection sees, recorded for
//!   every player on each interest update tick (Task 14)
//! - `ro_appear_total{instance_id}`: subjects that appeared to a viewer
//! - `ro_disappear_total{instance_id, reason}`: subjects that disappeared from a viewer, by
//!   [`DisappearReason`]
//! - `ro_appear_deferred_total{instance_id}`: subjects that had to wait for a later tick beyond the
//!   open budget, counted once when they start waiting
//! - `ro_ue_receive_bytes{instance_id}`: received bunches the fullest UDP connection of the instance
//!   holds back, in bytes, taken each tick (limit L5 of Phase 8)
//! - `ro_ai_active_npcs{instance_id}`: spawned NPCs whose last think found a player inside their
//!   activity radius or found them engaged (D-6, Task 21); 0 while the instance has no players
//! - `ro_ai_thinks_total{instance_id}`: monster think passes run (Task 21)
//! - `ro_ai_scans_total{instance_id}`: acquire scans run, i.e. thinks whose activity gate was open
//!   (Task 21)
//! - `ro_permissive_equips_total{instance_id}`: equip requests accepted by the permissive switch
//!   `items.permissive_equip` without the equip rules (K102, D-3; Phase 3 Task 22)
//! - `ro_udp_overflows_total{instance_id}`: UDP sessions closed because their client was too far behind
//!   with acknowledging reliable bunches (what others do can fill that buffer, so it is no violation)

use super::InstanceId;
use super::visibility::DisappearReason;
use crate::ai::AiTickStats;
use ::metrics::{Counter, Gauge, Histogram};
use std::time::Duration;

/// Metric names (R-RUST-8: `ro_` prefix).
pub(crate) const INSTANCE_OPEN: &str = "ro_instance_open";
pub(crate) const INSTANCES_ENDED: &str = "ro_instances_ended_total";
pub(crate) const TICK_DURATION: &str = "ro_tick_duration_seconds";
pub(crate) const TICK_OVERRUNS: &str = "ro_tick_budget_overruns_total";
pub(crate) const INSTANCE_PLAYERS: &str = "ro_instance_players";
pub(crate) const INBOUND_DROPPED: &str = "ro_inbound_dropped_total";
pub(crate) const OUTBOUND_DROPPED: &str = "ro_outbound_dropped_total";
pub(crate) const VISIBLE_ACTORS: &str = "ro_visible_actors";
pub(crate) const TCP_STALE_FRAMES: &str = "ro_tcp_stale_frames_total";
pub(crate) const APPEAR: &str = "ro_appear_total";
pub(crate) const DISAPPEAR: &str = "ro_disappear_total";
pub(crate) const APPEAR_DEFERRED: &str = "ro_appear_deferred_total";
pub(crate) const UE_RECEIVE_BYTES: &str = "ro_ue_receive_bytes";
pub(crate) const AI_ACTIVE_NPCS: &str = "ro_ai_active_npcs";
pub(crate) const AI_THINKS: &str = "ro_ai_thinks_total";
pub(crate) const AI_SCANS: &str = "ro_ai_scans_total";
pub(crate) const PERMISSIVE_EQUIPS: &str = "ro_permissive_equips_total";
pub(crate) const UDP_OVERFLOWS: &str = "ro_udp_overflows_total";

/// The per-instance metric handles the tick records into.
#[derive(Debug)]
pub(crate) struct InstanceMetrics {
    /// 1 until the instance is dropped.
    open: Gauge,
    tick_duration: Histogram,
    overruns: Counter,
    players: Gauge,
    stale_tcp_frames: Counter,
    visible: Histogram,
    appear: Counter,
    /// By reason: out of range, left, removed.
    disappear: [Counter; 3],
    appear_deferred: Counter,
    receive_bytes: Gauge,
    ai_active: Gauge,
    ai_thinks: Counter,
    ai_scans: Counter,
    permissive_equips: Counter,
    udp_overflows: Counter,
}

impl InstanceMetrics {
    pub(crate) fn register(id: InstanceId) -> Self {
        let label = id.0.to_string();
        let overruns = ::metrics::counter!(TICK_OVERRUNS, "instance_id" => label.clone());
        // Registered at zero, so a dashboard shows the series before the first overrun.
        overruns.absolute(0);
        let stale_tcp_frames =
            ::metrics::counter!(TCP_STALE_FRAMES, "instance_id" => label.clone());
        // Registered at zero, so a dashboard shows the series before the first stale frame.
        stale_tcp_frames.absolute(0);
        let disappear = [
            DisappearReason::OutOfRange,
            DisappearReason::Left,
            DisappearReason::Removed,
        ]
        .map(|reason| {
            ::metrics::counter!(DISAPPEAR, "instance_id" => label.clone(), "reason" => reason.as_str())
        });
        let ai_thinks = ::metrics::counter!(AI_THINKS, "instance_id" => label.clone());
        let ai_scans = ::metrics::counter!(AI_SCANS, "instance_id" => label.clone());
        // Registered at zero, so a dashboard shows the series before the first think.
        ai_thinks.absolute(0);
        ai_scans.absolute(0);
        let permissive_equips =
            ::metrics::counter!(PERMISSIVE_EQUIPS, "instance_id" => label.clone());
        // Registered at zero, so a dashboard shows the series before the first permissive accept.
        permissive_equips.absolute(0);
        let open = ::metrics::gauge!(INSTANCE_OPEN, "instance_id" => label.clone());
        open.set(1.0);
        let udp_overflows = ::metrics::counter!(UDP_OVERFLOWS, "instance_id" => label.clone());
        // Registered at zero, so a dashboard shows the series before the first overflow.
        udp_overflows.absolute(0);
        Self {
            open,
            tick_duration: ::metrics::histogram!(TICK_DURATION, "instance_id" => label.clone()),
            overruns,
            players: ::metrics::gauge!(INSTANCE_PLAYERS, "instance_id" => label.clone()),
            stale_tcp_frames,
            visible: ::metrics::histogram!(VISIBLE_ACTORS, "instance_id" => label.clone()),
            appear: ::metrics::counter!(APPEAR, "instance_id" => label.clone()),
            disappear,
            appear_deferred: ::metrics::counter!(APPEAR_DEFERRED, "instance_id" => label.clone()),
            receive_bytes: ::metrics::gauge!(UE_RECEIVE_BYTES, "instance_id" => label.clone()),
            ai_active: ::metrics::gauge!(AI_ACTIVE_NPCS, "instance_id" => label),
            ai_thinks,
            ai_scans,
            permissive_equips,
            udp_overflows,
        }
    }

    /// Counts one UDP session closed because its client was too far behind.
    pub(crate) fn record_udp_overflow(&self) {
        self.udp_overflows.increment(1);
    }

    /// Counts one equip the permissive switch accepted (K102).
    pub(crate) fn record_permissive_equip(&self) {
        self.permissive_equips.increment(1);
    }

    /// Counts one zone TCP message of a replaced connection dropped (G-P2-23).
    pub(crate) fn record_stale_tcp_frame(&self) {
        self.stale_tcp_frames.increment(1);
    }

    /// Records the visible count of one connection.
    pub(crate) fn record_visible(&self, count: usize) {
        #[allow(
            clippy::cast_precision_loss,
            reason = "a visible count is far below 2^52; the histogram is f64 by the metrics API"
        )]
        self.visible.record(count as f64);
    }

    /// Counts one appear.
    pub(crate) fn record_appear(&self) {
        self.appear.increment(1);
    }

    /// Counts one disappear.
    pub(crate) fn record_disappear(&self, reason: DisappearReason) {
        let index = match reason {
            DisappearReason::OutOfRange => 0,
            DisappearReason::Left => 1,
            DisappearReason::Removed => 2,
        };
        if let Some(counter) = self.disappear.get(index) {
            counter.increment(1);
        }
    }

    /// Counts `count` appears that wait for a later tick.
    pub(crate) fn record_deferred(&self, count: usize) {
        self.appear_deferred
            .increment(u64::try_from(count).unwrap_or(u64::MAX));
    }

    /// Records one tick that took `elapsed` against the tick period `budget`.
    pub(crate) fn record_tick(&self, elapsed: Duration, budget: Duration) {
        self.tick_duration.record(elapsed.as_secs_f64());
        if elapsed > budget {
            self.overruns.increment(1);
        }
    }

    /// Records one AI compute pass (Task 21).
    pub(crate) fn record_ai(&self, stats: AiTickStats) {
        self.ai_active.set(f64::from(stats.active));
        self.ai_thinks.increment(u64::from(stats.thinks));
        self.ai_scans.increment(u64::from(stats.scans));
    }

    /// Publishes what the fullest UDP connection holds back.
    pub(crate) fn set_receive_bytes(&self, bytes: usize) {
        #[allow(
            clippy::cast_precision_loss,
            reason = "a connection closes at some MiB, far below 2^52; the gauge is f64 by the metrics API"
        )]
        self.receive_bytes.set(bytes as f64);
    }

    /// Publishes the current player count.
    pub(crate) fn set_players(&self, count: usize) {
        #[allow(
            clippy::cast_precision_loss,
            reason = "a player count is far below 2^52; the gauge is f64 by the metrics API"
        )]
        self.players.set(count as f64);
    }
}

impl Drop for InstanceMetrics {
    /// The instance ended: it stopped, or a panic unwound its task.
    fn drop(&mut self) {
        self.open.set(0.0);
    }
}
