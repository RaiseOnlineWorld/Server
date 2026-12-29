//! The close reason the client reads when the server ends its connection on purpose (`NMT_CloseReason`, P9-509;
//! catalog `udp/nmt.toml` id 23; `docs/phase-9/re-nmt-closereason.md`).
//!
//! The official server sends it s2c once at the end of every zone session, just before the close: at a zone or
//! channel change and at a logout (the recording of 2026-12-22: 3 sessions, 3 close reasons of 200 bits). This
//! server also sends it at a kick (Phase 8 plan Task 19), and never when the client is already gone.
//!
//! The engine writes the reasons of a closed connection as the names of its `ENetCloseResult`, and a server that
//! ends a connection on purpose closes it as `HostClosedConnection`. The recorded text is masked, so ours is
//! `guessed` (`docs/phase-8/guessed-values.md`); its length fits: an FString of 20 characters and its end mark
//! are 200 bits. The client only logs it.
//!
//! Before the close reason of a GM's or the admin API's kick the client gets `ClientWasKicked(KickReason)` on its
//! controller (K393): the stock `Engine.PlayerController` RPC with the reason as a text. No recording shows the
//! official server sending it, so its text is ours and `guessed` (`docs/phase-8/guessed-values.md`).

use std::time::Instant;

use ro_protocol::FString;
use ro_protocol::nmt::{CloseReason, NmtMessage, SecurityViolation};
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::ue::SourceText;
use ro_protocol::wire_dump::{Flow, Outcome};

use super::{UdpSession, ZoneNet};

/// The text of a close reason: the name of `ENetCloseResult::HostClosedConnection` (17). Guessed.
pub const CLOSE_REASON: &str = "HostClosedConnection";

/// The reason of the `NMT_SecurityViolation` a link closed for a violation gets first (K403 (3)): the client
/// logs it and closes the connection (`nmt-wire-formats.md`). Guessed: our own short text; no recording holds one.
pub const SECURITY_VIOLATION_TEXT: &str = "The connection broke the game's rules.";

/// The close reason of a refused login: the name of `ENetCloseResult::PreLoginFailure`, which the engine sends
/// before `NMT_Failure` when it refuses a login (UE 5.8 `World.cpp`, the PreLogin failure; P9-509). Guessed as
/// [`CLOSE_REASON`] is.
pub const LOGIN_CLOSE_REASON: &str = "PreLoginFailure";

/// What the player reads when its login is refused (`NMT_Failure`'s `ErrorMsg`, which the client shows as a network
/// failure). Ours, `guessed`: the official server's text is not recorded.
pub const LOGIN_REFUSED_TEXT: &str = "The login was refused. Please log in again.";

/// Who removed the player, for the text of `ClientWasKicked` (K393). Guessed: our own texts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum KickNotice {
    /// A GM's `Server_GmDisconnectPlayer` or the admin API's `Disconnect` (World's `GmAction::Disconnect`).
    Administrator,
}

impl KickNotice {
    /// The key of the text, a Blueprint-style literal without a namespace.
    pub const fn key(self) -> &'static str {
        match self {
            Self::Administrator => "KickedByAdministrator",
        }
    }

    /// What the player reads, in English like the server's other texts.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Administrator => "You were removed from the game by an administrator.",
        }
    }

    /// The reason as the client's `FText`: a source text (history Base), the form the official server is
    /// recorded sending.
    pub fn reason(self) -> SourceText {
        SourceText::literal(self.key(), self.text())
    }
}

/// The key of the text that sends the client back to the main menu when its instance shuts down (K403 (1)).
/// Guessed: our own text, a Blueprint-style literal without a namespace.
pub const SHUTDOWN_KEY: &str = "ServerShuttingDown";

/// What the player reads when its instance shuts down. Guessed: our own text, in English like the server's
/// other texts.
pub const SHUTDOWN_TEXT: &str = "The server is shutting down.";

impl UdpSession {
    /// Apply phase, just before the link is closed: queues `NMT_CloseReason` with `reason` and hands what the
    /// connection sends now to the endpoint, ahead of the close. No replicate phase follows for a session
    /// that is ending. A connection that cannot take the message (its control queue is full) closes
    /// without it.
    pub(crate) fn say_close_reason(&mut self, reason: &str, now: Instant) {
        let message = NmtMessage::CloseReason(CloseReason {
            reason: FString::new(reason),
        });
        match self.conn.send_control(&message) {
            Ok(()) => {
                self.wire.nmt(Flow::Out, &message, Outcome::Sent);
                self.flush(now);
            }
            Err(error) => tracing::debug!(
                character_id = self.character.0,
                %error,
                "the close reason was not sent"
            ),
        }
    }

    /// Apply phase, when the instance shuts down, before [`Self::say_close_reason`]: writes
    /// `ClientReturnToMainMenuWithTextReason` with [`SHUTDOWN_TEXT`] on the controller, so it goes out with
    /// the close reason's flush. The stock engine body sends the client back to its main menu and does not
    /// read the text (UE 5.8.2 `APlayerController::ClientReturnToMainMenuWithTextReason_Implementation`). No
    /// recording shows the official server sending it; the moment is `guessed` (K403 (1)). A session whose
    /// controller has no channel yet writes nothing.
    pub(crate) fn say_shutting_down(&mut self, zone: &ZoneNet) {
        let rpc = pc::ClientReturnToMainMenuWithTextReasonParams {
            return_reason: Some(SourceText::literal(SHUTDOWN_KEY, SHUTDOWN_TEXT)),
        };
        if let Err(error) = self.write_controller_call(&rpc, zone) {
            tracing::debug!(
                character_id = self.character.0,
                %error,
                "the shutdown text was not sent"
            );
        }
    }

    /// Apply phase, just before a link is closed for a violation (K403 (3)): queues `NMT_SecurityViolation` with
    /// [`SECURITY_VIOLATION_TEXT`] and hands what the connection sends now to the endpoint, as
    /// [`Self::say_close_reason`] does. A connection that cannot take it closes without it.
    pub(crate) fn say_security_violation(&mut self, now: Instant) {
        let message = NmtMessage::SecurityViolation(SecurityViolation {
            reason: FString::new(SECURITY_VIOLATION_TEXT),
        });
        match self.conn.send_control(&message) {
            Ok(()) => {
                self.wire.nmt(Flow::Out, &message, Outcome::Sent);
                self.flush(now);
            }
            Err(error) => tracing::debug!(
                character_id = self.character.0,
                %error,
                "the security violation was not sent"
            ),
        }
    }

    /// Apply phase, at a GM's or the admin API's kick, before [`Self::say_close_reason`]: writes
    /// `ClientWasKicked` with the text of `notice` on the controller, so it goes out with the close reason's
    /// flush. A session whose controller has no channel yet writes nothing.
    pub(crate) fn say_kicked(&mut self, notice: KickNotice, zone: &ZoneNet) {
        let rpc = pc::ClientWasKickedParams {
            kick_reason: Some(notice.reason()),
        };
        if let Err(error) = self.write_controller_call(&rpc, zone) {
            tracing::debug!(
                character_id = self.character.0,
                %error,
                "the kick text was not sent"
            );
        }
    }
}
