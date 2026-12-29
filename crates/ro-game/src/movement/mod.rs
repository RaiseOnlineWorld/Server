//! Movement of units: the effective movement speed (K96, [`effective`]), the server-side speed
//! check of client moves (K18, K91 (6), K94 P7, [`speed`]) over the history of accepted moves
//! ([`history`]), what a refused move brings ([`policy`], [`correction`]), server-side position
//! sets ([`server_set`], G-P2-11) and the movement broadcast to observers (Phase 2 Task 21,
//! [`broadcast`]). The skill speed sources are the buff layer's (Phase 3 Task 28, [`crate::buff`]).

pub mod broadcast;
pub mod correction;
pub mod effective;
pub mod history;
pub mod policy;
pub mod rise;
pub mod server_set;
pub mod speed;
pub mod speed_push;

pub use effective::{
    Applied, EffectiveSpeed, MountSpeed, ON_FOOT, PawnSpeeds, SpeedModifierSource, SpeedModifiers,
    SpeedSlot, SpeedSource, SpeedTerms, UnwiredSources,
};
pub use history::{HistoryPoint, MoveHistory};
pub use policy::{
    MAX_HISTORY_LEN, MAX_HISTORY_SLACK_MS, MovementConfig, MovementSettings, MovementSettingsError,
    PolicySetting, ViolationPolicy,
};
pub use server_set::{Placement, PlacementKind, server_set_position};
pub use speed::{
    AcceptedMove, AnchorKind, MoveBasis, MoveVerdict, SpeedCheckConfig, SpeedMeasure,
    ViolationCandidate, check_move,
};
pub use speed_push::{PercentModifier, Reapplied};
