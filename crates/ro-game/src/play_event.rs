//! What happened to a player in the game and belongs into the history of its account (Phase 8 Task 20):
//! another player's report and a captcha. `ro-server` writes the rows (`play_log.rs`).

use ro_util::{AccountId, CharacterId};

/// One event.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PlayEvent {
    /// The account it happened to.
    pub account: AccountId,
    /// Its character.
    pub character: CharacterId,
    /// What.
    pub what: PlayEventKind,
}

/// What happened.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlayEventKind {
    /// Another player reported it. The reported player never learns who.
    Reported {
        /// Who did.
        by: AccountId,
    },
    /// A captcha of this kind (`ECaptchaType`) was solved.
    CaptchaPassed(u8),
    /// It was not solved: the time was over, or the player left first.
    CaptchaFailed(u8),
}
