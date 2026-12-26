//! Chat limits per socket (Phase 2 Task 18): a token bucket for the message rate and the text length
//! bounds. The figures are ours (no source gives the official limits; guessed,
//! `docs/phase-2/guessed-values.md`) and come from [`crate::SocialConfig`].

use std::time::{Duration, Instant};

/// The chat limits of every socket.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChatLimits {
    /// Messages a socket may send per second, on average.
    pub messages_per_s: u32,
    /// Messages a socket may send at once before the rate applies.
    pub burst: u32,
    /// The longest text, in characters (Unicode scalar values).
    pub max_text_chars: usize,
}

impl ChatLimits {
    /// The development limits (guessed): 2 messages per second, bursts of 5, 255 characters.
    pub const DEVELOPMENT: Self = Self {
        messages_per_s: 2,
        burst: 5,
        max_text_chars: 255,
    };
}

/// The rate of `ClientRegistration` per socket (ours, guessed: the client sends one per connect and
/// zone or channel change, official session S3.5): 1 per second on average, bursts of 4. Only the
/// rate fields are used.
pub(crate) const REGISTRATION_RATE: ChatLimits = ChatLimits {
    messages_per_s: 1,
    burst: 4,
    max_text_chars: 0,
};

/// The rate of all client events of one chat socket, taken before they enter the chat task's queue
/// (Phase 8 Task 34). The queue is shared by every player, and an event of a socket that never named its
/// character is refused only behind it, so without this rate one stranger's socket fills it and
/// everybody's lines are dropped. 20 per second, bursts of 60 (guessed): ten times
/// [`ChatLimits::DEVELOPMENT`], so a client over its chat limit is still told apart there.
pub(crate) const INTAKE_RATE: ChatLimits = ChatLimits {
    messages_per_s: 20,
    burst: 60,
    max_text_chars: 0,
};

/// Millitokens of one message in the bucket.
const MILLI: u64 = 1000;

/// One socket's message bucket.
#[derive(Debug, Clone)]
pub(crate) struct Limiter {
    millitokens: u64,
    last: Instant,
}

impl Limiter {
    /// A full bucket at `now`.
    pub(crate) fn new(limits: &ChatLimits, now: Instant) -> Self {
        Self {
            millitokens: u64::from(limits.burst).saturating_mul(MILLI),
            last: now,
        }
    }

    /// Takes one message from the bucket at `now`: `false` when the socket is over the rate.
    pub(crate) fn take(&mut self, limits: &ChatLimits, now: Instant) -> bool {
        let elapsed = now.saturating_duration_since(self.last);
        self.last = self.last.max(now);
        let refill = refill_millitokens(elapsed, limits.messages_per_s);
        let cap = u64::from(limits.burst).saturating_mul(MILLI);
        self.millitokens = self.millitokens.saturating_add(refill).min(cap);
        if self.millitokens >= MILLI {
            self.millitokens -= MILLI;
            true
        } else {
            false
        }
    }
}

/// The millitokens `per_s` messages per second refill in `elapsed`.
fn refill_millitokens(elapsed: Duration, per_s: u32) -> u64 {
    let millis = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
    millis.saturating_mul(u64::from(per_s))
}

/// Why a text is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum TextProblem {
    /// No character.
    Empty,
    /// More characters than [`ChatLimits::max_text_chars`].
    TooLong,
}

impl TextProblem {
    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::Empty => "empty text",
            Self::TooLong => "text too long",
        }
    }
}

/// Checks the length of a chat text.
pub(crate) fn check_text(text: &str, limits: &ChatLimits) -> Result<(), TextProblem> {
    if text.is_empty() {
        return Err(TextProblem::Empty);
    }
    if text.chars().count() > limits.max_text_chars {
        return Err(TextProblem::TooLong);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIMITS: ChatLimits = ChatLimits {
        messages_per_s: 2,
        burst: 3,
        max_text_chars: 5,
    };

    #[test]
    fn a_burst_passes_then_the_rate_applies() {
        let t0 = Instant::now();
        let mut limiter = Limiter::new(&LIMITS, t0);
        assert!((0..3).all(|_| limiter.take(&LIMITS, t0)));
        assert!(!limiter.take(&LIMITS, t0), "the burst is used up");
        // 2 per second: one message back after 500 ms, not before.
        assert!(!limiter.take(&LIMITS, t0 + Duration::from_millis(499)));
        assert!(limiter.take(&LIMITS, t0 + Duration::from_millis(500)));
        // A long pause refills to the burst, not beyond.
        let later = t0 + Duration::from_secs(60);
        assert!((0..3).all(|_| limiter.take(&LIMITS, later)));
        assert!(!limiter.take(&LIMITS, later));
    }

    #[test]
    fn text_length_counts_characters() {
        assert_eq!(check_text("", &LIMITS), Err(TextProblem::Empty));
        assert_eq!(check_text("çğıöş", &LIMITS), Ok(()));
        assert_eq!(check_text("çğıöşü", &LIMITS), Err(TextProblem::TooLong));
    }
}
