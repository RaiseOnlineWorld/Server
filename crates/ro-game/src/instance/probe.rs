//! Where the time of a tick goes (Phase 8 Task 8): an instance tells a [`TickProbe`], if it has one,
//! which part of the tick starts now and which queued input is handled next.
//!
//! The instance reads no clock for this and keeps no numbers: the probe does (`tools/ro-bench`). The
//! server sets none, so a mark costs one test of an `Option` there, about twenty per tick and one per
//! input.
//!
//! The marks stand in the functions of the phases (`input_phase`, `compute_counted`, `persist`,
//! `replicate`). [`TickPart::Apply`] is therefore everything between the end of compute and the start
//! of persist: the effects, the appear sinks, and the projection of the players and dynamic actors
//! into their replicated state.

use super::{Instance, InstanceInput};
use std::sync::Arc;

/// A part of one tick, in the order the parts run.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum TickPart {
    /// The inputs leave the inbound queue.
    Input,
    /// Compute: premiums that ended.
    Premiums,
    /// Compute: the player helpers.
    Helpers,
    /// Compute: regeneration.
    Regeneration,
    /// Compute: the queued inputs become effects ([`TickProbe::request`] splits it).
    Requests,
    /// Compute: the players' own deadlines.
    PlayerTimers,
    /// Compute: the trades.
    Trades,
    /// Compute: the spawn queue.
    Spawns,
    /// Compute: the loot boxes.
    Loot,
    /// Compute: items whose time has passed.
    ItemExpiry,
    /// Compute: queued casts and arrow volleys.
    Magic,
    /// Compute: the actors and states of the magic types.
    MagicTypes,
    /// Compute: the buffs.
    Buffs,
    /// Compute: the monsters.
    Ai,
    /// Compute: who sees whom.
    Visibility,
    /// Compute: the added systems.
    Systems,
    /// Apply: the effects, the appear sinks and the projections.
    Apply,
    /// Persist: the saves go to the persistence queue.
    Persist,
    /// Replicate: the TCP outboxes go to the connections' queues.
    TcpOut,
    /// Replicate: the changes of the replicated actors are folded once for all connections.
    Fold,
    /// Replicate: every UDP session writes its channels and packets.
    UdpOut,
    /// What is left of the tick: the inputs are dropped, the metrics recorded.
    Rest,
}

impl TickPart {
    /// Every part, in the order they run.
    pub const ALL: [Self; 22] = [
        Self::Input,
        Self::Premiums,
        Self::Helpers,
        Self::Regeneration,
        Self::Requests,
        Self::PlayerTimers,
        Self::Trades,
        Self::Spawns,
        Self::Loot,
        Self::ItemExpiry,
        Self::Magic,
        Self::MagicTypes,
        Self::Buffs,
        Self::Ai,
        Self::Visibility,
        Self::Systems,
        Self::Apply,
        Self::Persist,
        Self::TcpOut,
        Self::Fold,
        Self::UdpOut,
        Self::Rest,
    ];

    /// The part's name in reports.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Input => "input",
            Self::Premiums => "compute.premiums",
            Self::Helpers => "compute.helpers",
            Self::Regeneration => "compute.regeneration",
            Self::Requests => "compute.requests",
            Self::PlayerTimers => "compute.player_timers",
            Self::Trades => "compute.trades",
            Self::Spawns => "compute.spawns",
            Self::Loot => "compute.loot",
            Self::ItemExpiry => "compute.item_expiry",
            Self::Magic => "compute.magic",
            Self::MagicTypes => "compute.magic_types",
            Self::Buffs => "compute.buffs",
            Self::Ai => "compute.ai",
            Self::Visibility => "compute.visibility",
            Self::Systems => "compute.systems",
            Self::Apply => "apply",
            Self::Persist => "persist",
            Self::TcpOut => "replicate.tcp",
            Self::Fold => "replicate.fold",
            Self::UdpOut => "replicate.udp",
            Self::Rest => "rest",
        }
    }
}

/// Is told where a tick stands. Called inside the tick: it must not block or wait (R-ARCH-1), and
/// `&self` because compute borrows the instance immutably.
pub trait TickProbe: Send + Sync {
    /// `part` starts now; the part before it has ended.
    fn enter(&self, part: TickPart);
    /// `input` is handled next, within [`TickPart::Requests`]; the input before it is done. The inputs
    /// that only become an effect there (a UDP datagram, a join) do their work in
    /// [`TickPart::Apply`].
    fn request(&self, input: &InstanceInput);
}

impl Instance {
    /// Sets the probe that is told where each tick stands, between ticks. Measurement only
    /// (`tools/ro-bench`); the server sets none.
    #[doc(hidden)]
    pub fn set_tick_probe(&mut self, probe: Arc<dyn TickProbe>) {
        self.probe = Some(probe);
    }

    /// Tells the probe, if any, that `part` starts now.
    pub(super) fn mark(&self, part: TickPart) {
        if let Some(probe) = self.probe.as_deref() {
            probe.enter(part);
        }
    }

    /// Tells the probe, if any, that `input` is handled next.
    pub(super) fn mark_request(&self, input: &InstanceInput) {
        if let Some(probe) = self.probe.as_deref() {
            probe.request(input);
        }
    }
}
