//! Interest management of an instance (spec 9.5, K113 Q4, Task 14): who sees whom.
//!
//! - **Grid.** The instance files every subject in one [`InterestGrid`]: its players at their unit
//!   position, the placed level actors whose class has an interest radius at their level
//!   placement, and its dynamic actors (the actors it spawns: spawned NPCs, Phase 3 Task 20) where
//!   they stand. A [`Effect::MoveTo`] of a player relocates it from the position it was filed at,
//!   which the player keeps, and a dynamic actor is refiled whenever it was placed or moved
//!   ([`Instance::refile_dynamic`]), so the grid never holds a stale entry. Visible sets are recomputed from
//!   positions on every update, never only when a subject changes cell (a spawn or teleport inside
//!   one cell is seen; HDKO missed those, `game/world/World.cpp:351-360`, plan review T14-3).
//! - **Viewers.** A player views once its client is ready ([`Effect::ViewReady`], proposed when the
//!   player's UDP join is written, Phase 1 `Stage::Joined`): nothing appears to it before, because
//!   what reaches a client before it finished loading the level is lost (HDKO
//!   `docs/server/WarpSystem.md:42-62`, plan review T14-2). A new or ended UDP session makes it a
//!   fresh, not-ready viewer again (its channels are gone with the old session); the sinks are not
//!   told.
//! - **Visible sets.** Every `update_every_ticks` ticks, compute runs [`update_visible`] for every
//!   ready viewer over the grid's candidates within the largest exit radius, and proposes
//!   [`Effect::Appear`] for the entering subjects, nearest first, and [`Effect::Disappear`] for the
//!   leaving ones. At most [`OpenBudget::per_connection_per_tick`] appear per viewer and tick; the
//!   rest wait in the viewer's pending list ([`Effect::DeferAppears`]) and appear on the next ticks
//!   in the same order. A waiting subject is not measured again before it appears (one that left the
//!   instance is skipped); the next update takes back one that went out of range. A viewer that
//!   became ready gets its first appears at the next update.
//! - **Time hysteresis.** A subject beyond its exit radius disappears only once it has been beyond it
//!   for [`InterestSetup::relevant_timeout_ms`] (Unreal's `RelevantTimeout`, plan review T14-1); one
//!   that comes back in time stays. Meanwhile it stays visible and may hold a place beyond the cap.
//!   The viewer's outside-since list changes in apply ([`Effect::OutsideSince`]). A subject pushed out
//!   by the cap while still inside its exit radius disappears at once. Disappears never wait for the
//!   open budget.
//! - **Leaving.** A player that leaves the instance disappears for every observer in the apply of
//!   its leave, in the same tick ([`DisappearReason::Left`]), and so does a dynamic actor that is
//!   removed ([`DisappearReason::Removed`], [`Instance::unfile_dynamic`]); a visible subject that no
//!   longer exists otherwise disappears at the next update ([`DisappearReason::Removed`]).
//! - **Observers.** The reverse index ([`Observers`]) changes with the visible sets, in apply only
//!   (R-ARCH-2).
//! - **Sinks.** At the end of apply the tick's visibility changes go to every [`AppearSink`]
//!   (Tasks 19–21: UDP actor channels, the TCP spawn entry), disappears first, then appears, each
//!   group in the order it happened. An appear and a disappear of the same pair in one tick cancel
//!   out; a disappear followed by an appear reaches the sinks as both (close, then reopen).
//!
//! Every subject is seen by its class's radius ([`InterestRadii`]: the relevancy facts of Task 16,
//! built by [`InterestTuning::setup`](crate::zone::remote_actors::InterestTuning::setup), Task 19).
//! What a dynamic actor is (its kind, class and position) is asked of the kind interface
//! (`instance::dynamic`, `zone::dynamic_actors`), so a new kind of dynamic actor needs no change
//! here.
//! A level actor whose class has no radius is not interest-managed (it stays with the open-at-join
//! path). Every instance has the UDP actor channels as its first sink
//! ([`UdpChannels`](crate::zone::remote_actors::UdpChannels), Task 19). The configuration values
//! (cell size, hysteresis, cap, update period, open budget, relevant timeout) are guessed
//! (`docs/phase-2/guessed-values.md`).

use super::Instance;
use super::budget::OpenBudget;
use super::observers::Observers;
use crate::interest::{
    InterestConfig, InterestConfigError, InterestGrid, InterestRadius, VisibleSet,
};
use crate::unit::{PlayerId, UnitRef};
use glam::Vec3;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::time::{Duration, Instant};

mod apply;
mod compute;
mod filing;

use apply::push_appears;

/// Why a subject disappears from a viewer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum DisappearReason {
    /// It stayed beyond its exit radius for the relevant timeout, or a nearer subject took its
    /// place in the cap.
    OutOfRange,
    /// The subject (a player) left the instance.
    Left,
    /// The subject no longer exists in the instance's world without having left it.
    Removed,
}

/// A subject as the appear and disappear lines name it: the one place both lines are written
/// (Task 26 diagnostics; `debug`, once per visibility change, never per tick).
struct LogSubject {
    /// `player`, `npc` (a placed level actor) or a dynamic actor's kind (`spawned_npc`).
    kind: &'static str,
    /// A player's character id, a level actor's index; `None` for a player no longer here.
    id: Option<i64>,
    /// Where it is; `None` when it no longer exists.
    position: Option<Vec3>,
}

impl LogSubject {
    /// Its distance from `viewer`, in metres, if it still exists.
    fn distance_m(&self, viewer: Vec3) -> Option<f32> {
        self.position.map(|p| p.distance(viewer) / CM_PER_M)
    }

    /// The appear line for `viewer`.
    fn log_appear(&self, viewer: &crate::player::Player) {
        tracing::debug!(
            viewer = viewer.character.0,
            subject_kind = self.kind,
            subject_id = self.id,
            distance_m = self.distance_m(viewer.unit.position),
            "subject appears"
        );
    }

    /// The disappear line for `viewer`.
    fn log_disappear(&self, viewer: &crate::player::Player, reason: DisappearReason) {
        tracing::debug!(
            viewer = viewer.character.0,
            subject_kind = self.kind,
            subject_id = self.id,
            distance_m = self.distance_m(viewer.unit.position),
            reason = reason.as_str(),
            "subject disappears"
        );
    }
}

/// Unreal units (cm) per metre.
const CM_PER_M: f32 = 100.0;

impl DisappearReason {
    /// The reason's name for logs and metric labels.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OutOfRange => "out_of_range",
            Self::Left => "left",
            Self::Removed => "removed",
        }
    }
}

/// The interest radius of every subject class (the relevancy facts of Task 16; configuration
/// defaults until then).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestRadii {
    /// The players' pawn class (`ModularPlayerCharacter_C`).
    pub player_pawn: InterestRadius,
    /// The placed level actors' classes by class name (`NPC_C`, `MerchantProxyLite_C`, ...); a
    /// class missing here is not interest-managed.
    pub level_classes: BTreeMap<String, InterestRadius>,
    /// The dynamic actors' classes by class name (`BP_NPC_Base_C`, Phase 3 Task 20); a dynamic
    /// actor of a class missing here is not interest-managed.
    #[serde(default)]
    pub dynamic_classes: BTreeMap<String, InterestRadius>,
}

/// What interest management of an instance needs: its configuration and the class radii (the
/// shape of an `[interest]` configuration section).
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestSetup {
    /// Grid cell, hysteresis, cap and update period.
    pub config: InterestConfig,
    /// The appears per connection per tick.
    pub budget: OpenBudget,
    /// How long a subject stays visible beyond its exit radius before it disappears, in
    /// milliseconds (Unreal's `RelevantTimeout`); 0 closes at once.
    pub relevant_timeout_ms: u32,
    /// The class radii.
    pub radii: InterestRadii,
}

/// Why an [`InterestSetup`] is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum InterestSetupError {
    /// The configuration is refused.
    #[error(transparent)]
    Config(#[from] InterestConfigError),
    /// The open budget is zero.
    #[error("open budget per connection per tick is zero")]
    ZeroOpenBudget,
    /// A class's exit radius does not fit `u32`.
    #[error("the exit radius of `{0}` overflows")]
    ExitRadius(String),
}

/// A visibility change of this tick's apply, for the sinks.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Change {
    Appear {
        viewer: PlayerId,
        subject: UnitRef,
    },
    Disappear {
        viewer: PlayerId,
        subject: UnitRef,
        reason: DisappearReason,
    },
    Reset {
        viewer: PlayerId,
    },
}

impl Change {
    fn viewer(&self) -> PlayerId {
        match *self {
            Self::Appear { viewer, .. }
            | Self::Disappear { viewer, .. }
            | Self::Reset { viewer } => viewer,
        }
    }
}

/// Receives the visibility changes of every tick, at the end of apply (Tasks 19–21): resets
/// first, then disappears, then appears. `ctx` is the instance, still in its apply phase.
///
/// A sink must not change visibility itself; should it do so through the instance, those changes
/// reach the sinks with the next tick's.
pub trait AppearSink: Send {
    /// `viewer` became a fresh viewer: its UDP session began anew or ended, so everything it saw
    /// is gone with that session and it sees nothing now (no disappear is sent for those subjects).
    /// Per-viewer state of the sink (for example the TCP side, which survives a UDP re-attach) is
    /// dropped here. Does nothing by default.
    fn reset(&mut self, viewer: PlayerId, ctx: &mut Instance) {
        let _ = (viewer, ctx);
    }
    /// `subject` appeared to `viewer`.
    fn appear(&mut self, viewer: PlayerId, subject: UnitRef, ctx: &mut Instance);
    /// `subject` disappeared from `viewer`.
    fn disappear(
        &mut self,
        viewer: PlayerId,
        subject: UnitRef,
        reason: DisappearReason,
        ctx: &mut Instance,
    );
}

/// The interest side of one player.
#[derive(Debug, Clone, Default)]
pub(crate) struct PlayerInterest {
    /// Whether the player's client is ready to see others.
    pub(crate) ready: bool,
    /// What the player sees.
    pub(crate) visible: VisibleSet,
    /// Subjects waiting to appear, nearest first (beyond the open budget).
    pub(crate) pending: Vec<UnitRef>,
    /// Visible subjects beyond their exit radius and since when, in [`UnitRef`] order.
    pub(crate) outside: Vec<(UnitRef, Instant)>,
    /// Where the player is filed in the grid; `None` while interest management is off.
    pub(crate) filed_at: Option<Vec3>,
}

impl PlayerInterest {
    fn outside_since(&self, subject: UnitRef) -> Option<Instant> {
        self.outside
            .binary_search_by(|(s, _)| s.cmp(&subject))
            .ok()
            .and_then(|at| self.outside.get(at))
            .map(|(_, since)| *since)
    }
}

/// The interest state of an instance.
pub(crate) struct InterestState {
    setup: InterestSetup,
    /// The largest exit radius of every class: the candidate query radius.
    max_exit_cm: u32,
    relevant_timeout: Duration,
    grid: InterestGrid,
    pub(crate) observers: Observers,
    /// This tick's changes, dispatched at the end of apply.
    changes: Vec<Change>,
    /// Where each dynamic actor is filed in the grid.
    dynamic_filed: BTreeMap<UnitRef, Vec3>,
}

impl InterestState {
    /// The interest grid (read-only, for [`super::InstanceView`]).
    pub(crate) fn grid(&self) -> &InterestGrid {
        &self.grid
    }

    /// Checks `setup` and builds an empty state.
    pub(crate) fn new(setup: InterestSetup) -> Result<Self, InterestSetupError> {
        setup.config.validate()?;
        if !setup.budget.is_usable() {
            return Err(InterestSetupError::ZeroOpenBudget);
        }
        let hysteresis = setup.config.hysteresis_pct;
        let mut max_exit_cm = setup
            .radii
            .player_pawn
            .exit_cm(hysteresis)
            .ok_or_else(|| InterestSetupError::ExitRadius("player pawn".to_owned()))?;
        for (class, radius) in setup
            .radii
            .level_classes
            .iter()
            .chain(&setup.radii.dynamic_classes)
        {
            let exit = radius
                .exit_cm(hysteresis)
                .ok_or_else(|| InterestSetupError::ExitRadius(class.clone()))?;
            max_exit_cm = max_exit_cm.max(exit);
        }
        let grid = InterestGrid::new(setup.config.cell_size()?);
        Ok(Self {
            relevant_timeout: Duration::from_millis(u64::from(setup.relevant_timeout_ms)),
            setup,
            max_exit_cm,
            grid,
            observers: Observers::default(),
            changes: Vec::new(),
            dynamic_filed: BTreeMap::new(),
        })
    }

    /// The radius of a level actor class, if it is interest-managed.
    fn level_radius(&self, class: &str) -> Option<InterestRadius> {
        self.setup.radii.level_classes.get(class).copied()
    }

    /// The radius of a dynamic actor class, if it is interest-managed.
    fn dynamic_radius(&self, class: &str) -> Option<InterestRadius> {
        self.setup.radii.dynamic_classes.get(class).copied()
    }

    /// Records a disappear; an appear of the same pair earlier in this tick is cancelled instead.
    fn record_disappear(&mut self, viewer: PlayerId, subject: UnitRef, reason: DisappearReason) {
        let appeared = Change::Appear { viewer, subject };
        if let Some(at) = self.changes.iter().rposition(|c| *c == appeared) {
            self.changes.remove(at);
        } else {
            self.changes.push(Change::Disappear {
                viewer,
                subject,
                reason,
            });
        }
    }
}
