//! What the server does about a refused client move (K113 Q8): per violation kind, log it or log
//! it and correct the client ([`crate::movement::correction`]). A kick is refused by the
//! configuration in Phase 2 (K113 Q8: Phase 8). A malformed move (a position that is not finite) is
//! always only logged: there is nothing to measure it against.
//!
//! **Full GMs (K131, widening K121 U-7 and the controller's ruling on the Task 22 review I-1).** A
//! move of a full GM, authority 0 (`AUTHORITY_GAME_MASTER`, [`crate::gm::is_full_gm`]), that the
//! check refuses is applied and logged (once per second) instead, whatever the policy says and
//! whether the in-session `EGmModeType` toggle ([`crate::player::Player::gm_mode`]) is on or off:
//! the server, the observers and the save follow the GM, and the anchor and the history restart at
//! the new position ([`crate::movement::AnchorKind::Restart`]). It is never refused and never
//! corrected. The Task 22 I-1 ruling had tied this to the toggle (GM mode = authority 0 with the
//! toggle on); the user widened it after E2E round 3, where a GM's fast run with the toggle off was
//! corrected 19 times. A limited GM (authority 250) and players are judged as everyone. A slow or a
//! stun on a full GM changes nothing of this (Phase 3 Task 28): its moves are still applied.
//!
//! The `[movement]` section of the server configuration ([`MovementSettings`]) gives the policies,
//! the history length and the correction rate; [`MovementSettings::config`] checks it into the
//! instance's [`MovementConfig`].

use crate::violation::ViolationKind;
use serde::Deserialize;
use std::num::NonZeroUsize;
use std::time::Duration;

/// A policy as the configuration names it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PolicySetting {
    /// Log the refusal (R-SEC-3).
    Log,
    /// Log the refusal and send the client back to its last accepted position.
    Correct,
    /// Disconnect the client: Phase 8 (K113 Q8), refused by [`MovementSettings::config`].
    Kick,
}

/// What the instance does about a refused move of one kind.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ViolationPolicy {
    /// Log the refusal (R-SEC-3).
    Log,
    /// Log the refusal and correct the client ([`crate::effect::Effect::CorrectPosition`]).
    Correct,
}

/// Why a `[movement]` section is refused.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum MovementSettingsError {
    /// A policy is `kick` (Phase 8, K113 Q8).
    #[error(
        "movement.{key} = \"kick\": a kick is a Phase 8 policy (K113 Q8); use \"log\" or \"correct\""
    )]
    Kick {
        /// The policy key.
        key: &'static str,
    },
    /// `history_len` is above [`MAX_HISTORY_LEN`] (every state is measured from every point).
    #[error("movement.history_len {len} is above the maximum {MAX_HISTORY_LEN}")]
    HistoryLen {
        /// The configured length.
        len: usize,
    },
    /// `history_slack_ms` is above [`MAX_HISTORY_SLACK_MS`] (review N-1).
    #[error(
        "movement.history_slack_ms {ms} is above the maximum {MAX_HISTORY_SLACK_MS} (half the 1 s window): a larger slack gives back the window boundary allowance the history closes"
    )]
    HistorySlack {
        /// The configured slack, in milliseconds.
        ms: u64,
    },
}

/// The longest move history a player may keep (every state is measured from each point; our bound).
pub const MAX_HISTORY_LEN: usize = 256;

/// The largest arrival slack of a history point, in milliseconds: half the speed check's 1 s window
/// (our bound, Task 22 review N-1). With a slack of a window or more the full boundary allowance of
/// a window restart comes back.
pub const MAX_HISTORY_SLACK_MS: u64 = 500;

/// The `[movement]` section of the server configuration.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MovementSettings {
    /// Accepted moves the speed check keeps per player ([`crate::movement::MoveHistory`];
    /// guessed: 32, over 6 s at the client's 5 Hz state rate).
    pub history_len: NonZeroUsize,
    /// How much later than it was taken a state may arrive without a later move measured from it
    /// looking too fast, in milliseconds ([`crate::movement::history`]; guessed: 300, the Windows
    /// minimum TCP retransmission time).
    pub history_slack_ms: u64,
    /// The shortest time between two corrections of one player, in milliseconds (guessed: 1000);
    /// a refusal inside it is logged, not corrected.
    pub correction_min_interval_ms: u64,
    /// The policy for a move farther than the effective speed allows (default `correct`).
    pub speed_exceeded: PolicySetting,
    /// The policy for a move to a position the navigation refuses (default `correct`).
    pub invalid_position: PolicySetting,
}

impl MovementSettings {
    /// The defaults of the module documentation (guessed, `docs/phase-2/guessed-values.md`).
    pub const DEFAULT: Self = Self {
        history_len: match NonZeroUsize::new(32) {
            Some(n) => n,
            None => NonZeroUsize::MIN,
        },
        history_slack_ms: 300,
        correction_min_interval_ms: 1000,
        speed_exceeded: PolicySetting::Correct,
        invalid_position: PolicySetting::Correct,
    };

    /// The instance's configuration.
    ///
    /// # Errors
    /// [`MovementSettingsError::Kick`] for a `kick` policy, [`MovementSettingsError::HistoryLen`]
    /// for a history longer than [`MAX_HISTORY_LEN`], [`MovementSettingsError::HistorySlack`] for a
    /// slack above [`MAX_HISTORY_SLACK_MS`].
    pub fn config(&self) -> Result<MovementConfig, MovementSettingsError> {
        if self.history_len.get() > MAX_HISTORY_LEN {
            return Err(MovementSettingsError::HistoryLen {
                len: self.history_len.get(),
            });
        }
        if self.history_slack_ms > MAX_HISTORY_SLACK_MS {
            return Err(MovementSettingsError::HistorySlack {
                ms: self.history_slack_ms,
            });
        }
        let policy = |key: &'static str, setting: PolicySetting| match setting {
            PolicySetting::Log => Ok(ViolationPolicy::Log),
            PolicySetting::Correct => Ok(ViolationPolicy::Correct),
            PolicySetting::Kick => Err(MovementSettingsError::Kick { key }),
        };
        Ok(MovementConfig {
            history_len: self.history_len,
            history_slack: Duration::from_millis(self.history_slack_ms),
            correction_min_interval: Duration::from_millis(self.correction_min_interval_ms),
            speed_exceeded: policy("speed_exceeded", self.speed_exceeded)?,
            invalid_position: policy("invalid_position", self.invalid_position)?,
        })
    }
}

impl Default for MovementSettings {
    fn default() -> Self {
        Self::DEFAULT
    }
}

/// The movement rules of an instance (checked [`MovementSettings`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct MovementConfig {
    /// Accepted moves kept per player.
    pub history_len: NonZeroUsize,
    /// The arrival slack of a history point.
    pub history_slack: Duration,
    /// The shortest time between two corrections of one player.
    pub correction_min_interval: Duration,
    /// The policy for `SpeedExceeded`.
    pub speed_exceeded: ViolationPolicy,
    /// The policy for `InvalidPosition`.
    pub invalid_position: ViolationPolicy,
}

impl MovementConfig {
    /// The policy for a refused move of `kind`; every other kind is only logged.
    pub fn policy(&self, kind: ViolationKind) -> ViolationPolicy {
        match kind {
            ViolationKind::SpeedExceeded => self.speed_exceeded,
            ViolationKind::InvalidPosition => self.invalid_position,
            _ => ViolationPolicy::Log,
        }
    }
}

impl Default for MovementConfig {
    fn default() -> Self {
        Self {
            history_len: MovementSettings::DEFAULT.history_len,
            history_slack: Duration::from_millis(MovementSettings::DEFAULT.history_slack_ms),
            correction_min_interval: Duration::from_millis(
                MovementSettings::DEFAULT.correction_min_interval_ms,
            ),
            speed_exceeded: ViolationPolicy::Correct,
            invalid_position: ViolationPolicy::Correct,
        }
    }
}
