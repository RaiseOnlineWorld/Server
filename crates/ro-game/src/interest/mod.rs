//! Interest management (spec 9.5, K113 Q4): which units each viewer sees.
//!
//! Two pieces, both pure and owned by the instance task (R-ARCH-3):
//!
//! - [`InterestGrid`]: a uniform horizontal grid of every unit of the instance, so a viewer's
//!   candidates come from the cells around it instead of a scan of the whole instance.
//! - [`update_visible`]: the next visible set of one viewer from its current [`VisibleSet`] and
//!   the candidate [`Subject`]s, as a [`VisibleDiff`] the apply phase applies (R-ARCH-2).
//!
//! **Radii.** The enter radius belongs to the subject's class: the engine's relevancy rule is the
//! squared distance against the class's `NetCullDistanceSquared` (the CDO values of
//! `docs/phase-2/re/R-01-15-relevancy.md`: 80 m for the pawn, `NPC_C` and `MMOPlayerState_C`,
//! 150 m for `MerchantProxyLite_C`; the relevancy facts of plan Task 16). It arrives per subject
//! as [`InterestRadius`], so classes with different radii share one grid; a viewer's candidate
//! query uses the largest exit radius of the classes it may see. Always-relevant classes
//! (`WorldSettings`, `SocialGameState_C`) and owner-only ones (`MMOPlayerState_C`) are the
//! caller's to include in or leave out of the subjects. The exit radius adds
//! [`InterestConfig::hysteresis_pct`] so a subject walking along the edge does not open and close
//! a channel at every step (plan Review Focus 1); UE itself has no exit radius, so the hysteresis
//! is our design (guessed, `docs/phase-2/guessed-values.md`) and its value comes from the
//! configuration.
//!
//! **Cap and priority.** At most [`InterestConfig::max_visible`] subjects are visible to one
//! viewer; when more qualify, the nearest win (ties by [`UnitRef`](crate::unit::UnitRef) order)
//! and the entering subjects are listed nearest first, so a budgeted open (plan Task 14) opens the
//! nearest first. A visible subject is ranked nearer by the hysteresis factor and wins exact ties,
//! so the cap's last place does not flap between two subjects at similar distances (cap
//! stickiness). The cap and its priority rule are our design (guessed, register). Distances are
//! 3D, as in the engine's relevancy check; the grid is horizontal (X/Y, Unreal Z is up), which
//! only widens the candidate set.
//!
//! Every input value (cell size, hysteresis, cap, update period, radii) comes from the
//! configuration or the facts; nothing here holds a default (R-PROTO-5, R-PROTO-10).

mod grid;
mod visible;

pub use grid::{Candidates, InterestGrid};
pub use visible::{Subject, VisibleDiff, VisibleSet, update_visible};

use serde::Deserialize;
use std::num::NonZeroU32;

/// Percent base of [`InterestConfig::hysteresis_pct`].
pub(crate) const PERCENT: u32 = 100;

/// The interest settings of an instance (spec 9.5). Read from the server configuration; checked
/// with [`InterestConfig::validate`] before use.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestConfig {
    /// Edge of one grid cell, in centimetres (Unreal units).
    pub cell_size_cm: u32,
    /// How much farther than its enter radius a visible subject may go before it leaves, in percent
    /// of the enter radius.
    pub hysteresis_pct: u32,
    /// The most subjects one viewer sees at once (the per-player cap).
    pub max_visible: u16,
    /// The visible sets are recomputed every this many ticks.
    pub update_every_ticks: u16,
}

/// Why an [`InterestConfig`] is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum InterestConfigError {
    /// `cell_size_cm` is zero.
    #[error("interest cell size is zero")]
    ZeroCellSize,
    /// `max_visible` is zero.
    #[error("interest max_visible is zero")]
    ZeroMaxVisible,
    /// `update_every_ticks` is zero.
    #[error("interest update_every_ticks is zero")]
    ZeroUpdateInterval,
    /// `100 + hysteresis_pct` does not fit `u32`.
    #[error("interest hysteresis_pct is too large")]
    HysteresisOverflow,
}

impl InterestConfig {
    /// Refuses a zero cell size, cap or update period, and a hysteresis whose factor overflows.
    pub fn validate(&self) -> Result<(), InterestConfigError> {
        if self.cell_size_cm == 0 {
            return Err(InterestConfigError::ZeroCellSize);
        }
        if self.max_visible == 0 {
            return Err(InterestConfigError::ZeroMaxVisible);
        }
        if self.update_every_ticks == 0 {
            return Err(InterestConfigError::ZeroUpdateInterval);
        }
        if hysteresis_factor(self.hysteresis_pct).is_none() {
            return Err(InterestConfigError::HysteresisOverflow);
        }
        Ok(())
    }

    /// The grid cell size; refused when zero.
    pub fn cell_size(&self) -> Result<NonZeroU32, InterestConfigError> {
        NonZeroU32::new(self.cell_size_cm).ok_or(InterestConfigError::ZeroCellSize)
    }
}

/// `100 + hysteresis_pct`, checked in `u32` as the configuration holds it.
fn hysteresis_factor(hysteresis_pct: u32) -> Option<u64> {
    PERCENT.checked_add(hysteresis_pct).map(u64::from)
}

/// The interest radius of a subject class: a subject enters a viewer's view inside `enter_cm`
/// (the square root of the class's `NetCullDistanceSquared`, relevancy facts of Task 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct InterestRadius {
    /// The enter radius, in centimetres.
    pub enter_cm: u32,
}

impl InterestRadius {
    /// The exit radius: `enter × (100 + hysteresis_pct) / 100`, rounded down; `None` when it does
    /// not fit `u32`.
    pub fn exit_cm(self, hysteresis_pct: u32) -> Option<u32> {
        let scaled = u64::from(self.enter_cm).checked_mul(hysteresis_factor(hysteresis_pct)?)?;
        u32::try_from(scaled / u64::from(PERCENT)).ok()
    }
}
