//! The bunches a connection refuses while it stays open, counted by reason (G-P8-36).
//!
//! `ro-net-ue` writes no metrics itself: it knows no recorder. The owner of a connection hands in a
//! [`BunchRefusals`] ([`UeConnection::set_refusal_counter`](crate::UeConnection::set_refusal_counter));
//! the zone endpoint hands in one that writes `ro_zone_udp_bunches_refused_total{endpoint_id, reason}`.
//! Without one nothing is counted.
//!
//! A bunch that closes the connection is not counted here: it is a [`ConnError`](crate::ConnError), which
//! the owner records as a violation.

use std::sync::Arc;

/// Why a bunch of the client was dropped while its connection stays open.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RefusedBunch {
    /// The client tried to open a channel: only the server opens actor channels. One packet can hold a
    /// hundred of them.
    ClientOpen,
    /// A bunch on the engine's static Voice or DataStream channel (indices 1 and 2), which a Rise client
    /// does not use.
    StaticChannel,
    /// An unreliable bunch on a channel before its open bunch: not processed, so its packet is not
    /// acknowledged (`ReceivedNextBunch`).
    BeforeOpen,
    /// A piece of a partial bunch that does not continue the one being joined, or an initial piece while
    /// a reliable one is unfinished: not processed, so its packet is not acknowledged
    /// (`ReceivedNextBunch`).
    PartialOutOfOrder,
}

impl RefusedBunch {
    /// Every reason, in the order of the enum.
    pub const ALL: [Self; 4] = [
        Self::ClientOpen,
        Self::StaticChannel,
        Self::BeforeOpen,
        Self::PartialOutOfOrder,
    ];

    /// The `reason` label value: a word of the code, never anything the client sent.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::ClientOpen => "client_open",
            Self::StaticChannel => "static_channel",
            Self::BeforeOpen => "before_open",
            Self::PartialOutOfOrder => "partial_out_of_order",
        }
    }
}

/// Counts the bunches a connection refuses. Called once for each refused bunch, on the thread that
/// drives the connection, so it must be cheap: no allocation, no lock in production.
pub trait BunchRefusals: Send + Sync {
    /// One bunch was refused for `reason`.
    fn refused(&self, reason: RefusedBunch);
}

/// The counter a connection holds: none until one is handed in.
#[derive(Clone, Default)]
pub(crate) struct RefusalCounter(Option<Arc<dyn BunchRefusals>>);

impl RefusalCounter {
    pub(crate) fn new(counter: Arc<dyn BunchRefusals>) -> Self {
        Self(Some(counter))
    }

    /// Counts one refused bunch. Logging is the caller's, at `debug` at most: a `warn` for each bunch
    /// would let a client fill the log (Phase 8 Task 34 finding 3).
    pub(crate) fn count(&self, reason: RefusedBunch) {
        if let Some(counter) = &self.0 {
            counter.refused(reason);
        }
    }
}

impl std::fmt::Debug for RefusalCounter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_tuple("RefusalCounter")
            .field(&self.0.is_some())
            .finish()
    }
}
