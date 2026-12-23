//! How fast one client may ask (Phase 4 Task 20; spec 10 "Backpressure").
//!
//! Three limits, each a token bucket ([`TokenBucket`]) whose numbers are ours: at least three times what
//! the fastest official session showed (`docs/phase-3/guessed-values.md` holds the measured rates), and a
//! burst that takes the input of a lag spike at once.
//!
//! - The **datagrams** of a link, at the endpoint, before they take a place in the instance's queue that
//!   every player shares ([`EndpointLimits::udp_inbound`](crate::zone::EndpointLimits)). One over the limit
//!   is dropped, which the engine treats as a lost packet and sends again.
//! - The **calls** in them ([`CALLS`]), in the UDP session, before their parameters are read. One over the
//!   limit is skipped and recorded. What gives something up or ends it is never skipped, and neither is the
//!   question for an NPC, which a client asks once per NPC of the level at its entry.
//! - The requests that **store** something ([`STORED`]): a rearrangement of the player's items is carried
//!   out at once and written behind, so nothing else holds it back. One over the limit gets the refusal of
//!   its request, and nothing changes on either side.
//!
//! The rules of single requests (an item service a second, a trade question in two) stay beside them: they
//! belong to the game or protect the players around.

use std::num::NonZeroU32;

use ro_util::TokenBucket;

/// How much a client may ask: `burst` at once, then `per_s` a second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// Sustained.
    pub per_s: NonZeroU32,
    /// At once.
    pub burst: NonZeroU32,
}

impl Pace {
    const fn new(per_s: u32, burst: u32) -> Self {
        assert!(per_s > 0 && burst > 0, "a pace of nothing");
        match (NonZeroU32::new(per_s), NonZeroU32::new(burst)) {
            (Some(per_s), Some(burst)) => Self { per_s, burst },
            // Unreachable after the assert above.
            _ => Self {
                per_s: NonZeroU32::MIN,
                burst: NonZeroU32::MIN,
            },
        }
    }

    /// The bucket of one client, full.
    pub fn bucket(self) -> TokenBucket {
        TokenBucket::full(self.burst, self.per_s)
    }
}

/// The RPC calls of one UDP session (ours).
pub const CALLS: Pace = Pace::new(60, 240);
/// The requests of one player that store something without waiting for it (ours).
pub const STORED: Pace = Pace::new(10, 30);
/// The most item transactions of one player whose answer the writer still owes: above it no
/// rearrangement starts (ours).
pub const UNANSWERED: usize = 32;
/// The copies of an unchanged state flag (c2s 0x18) or an empty skill lock release (c2s 0x16) that the
/// players around one player hear (ours).
pub const REPEATED_FLAGS: Pace = Pace::new(30, 45);
/// What the client reads after a request that came too fast (our own text, `guessed`).
pub const TOO_FAST_TEXT: &str = "Too many requests. Please wait a moment.";

/// The most calls an official client made in one second, the question for an NPC aside (measured, `docs/phase-3/guessed-values.md`).
pub const MEASURED_CALLS_PER_S: u32 = 15;
const _: () = assert!(
    CALLS.per_s.get() >= 3 * MEASURED_CALLS_PER_S && CALLS.burst.get() >= 6 * MEASURED_CALLS_PER_S,
    "the budget takes three times the fastest official second, and two such seconds at once"
);
