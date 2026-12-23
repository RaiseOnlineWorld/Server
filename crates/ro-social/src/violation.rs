//! Client violations the side services record (R-SEC-3): ro-social has its own kinds (it does not
//! depend on ro-game, R-ARCH-5). A violation is counted in `ro_social_violations_total{kind}` and
//! logged at `debug` with the socket id and a fixed detail, never a client value (R-SEC-1).

use std::fmt::Display;

/// The counter of the side services' client violations, by kind.
pub const VIOLATIONS_TOTAL: &str = "ro_social_violations_total";

/// A client violation of a side-service socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SocialViolation {
    /// A chat event of a socket that is not bound to a character.
    Unbound,
    /// The client's registration or claim disagrees with the identity the server found.
    BindingMismatch,
    /// Chat lines over the rate.
    Flood,
    /// A payload that breaks its shape or bounds.
    Malformed,
    /// A chat type the service does not take.
    UnexpectedType,
}

impl SocialViolation {
    /// The `kind` label.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Unbound => "unbound",
            Self::BindingMismatch => "binding_mismatch",
            Self::Flood => "flood",
            Self::Malformed => "malformed",
            Self::UnexpectedType => "unexpected_type",
        }
    }

    /// Counts the violation and logs it at `debug`. `detail` is ours or a shape, never a value.
    pub(crate) fn record(self, service: &'static str, sid: &impl Display, detail: &str) {
        metrics::counter!(VIOLATIONS_TOTAL, "kind" => self.as_str()).increment(1);
        tracing::debug!(service, %sid, kind = self.as_str(), detail, "client violation");
    }
}
