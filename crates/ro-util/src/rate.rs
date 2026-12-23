//! Rate limits: the token bucket every limit of the server is made of ([`TokenBucket`]), and the inbound
//! limit of one TCP connection (spec §10 "Backpressure", [`RateLimiter`]): two buckets, packets
//! and bytes ([`TrafficBucket`]), refilled on the injected clock (R-ARCH-8).
//!
//! A frame over either limit is dropped and reported (a `FloodRate` violation at the caller); the
//! connection stays. When the client keeps exceeding the limit, so that frames are still dropped
//! `flood_grace_ms` after the first drop of the episode, the connection is dropped. An episode ends
//! once a frame is admitted `flood_grace_ms` after the last drop. Flood detection is here, in the
//! I/O task, never at the instance queue (spec §10).

use std::num::NonZeroU32;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde::Deserialize;

use crate::Clock;

/// Token resolution: one token is this many units, so refills keep fractions exactly.
const UNITS_PER_TOKEN: u128 = 1_000_000_000;

/// Inbound limits of one connection (config). The defaults are a zone TCP connection's, guessed
/// (docs/phase-1/guessed-values.md).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(default, deny_unknown_fields)]
pub struct RateLimit {
    /// Frames per second, sustained.
    pub packets_per_s: NonZeroU32,
    /// Wire bytes per second (frames with their overhead), sustained; also the byte bucket size.
    pub bytes_per_s: NonZeroU32,
    /// Frames the client may send at once: the size of the packet bucket.
    pub burst: NonZeroU32,
    /// How long dropping may go on before the connection is dropped, in milliseconds.
    pub flood_grace_ms: NonZeroU32,
}

/// Guessed: the client sends a few frames per second (movement, keep-alive, actor requests; prototype
/// `docs/pcap-c2s-parser-spec.md` H.1), the largest captured c2s payload is 1260 bytes (0x01).
/// The rate is at least three times the most frames an official client sent in one second (21, measured
/// in Phase 4 Task 20).
const DEFAULT_PACKETS_PER_S: NonZeroU32 = non_zero(65);
const DEFAULT_BYTES_PER_S: NonZeroU32 = non_zero(16 * 1024);
const DEFAULT_BURST: NonZeroU32 = non_zero(100);
const DEFAULT_FLOOD_GRACE_MS: NonZeroU32 = non_zero(2000);

/// A non-zero constant; zero fails the build.
const fn non_zero(value: u32) -> NonZeroU32 {
    assert!(value != 0, "zero default");
    match NonZeroU32::new(value) {
        Some(v) => v,
        // Unreachable after the assert above.
        None => NonZeroU32::MIN,
    }
}

impl Default for RateLimit {
    fn default() -> Self {
        Self {
            packets_per_s: DEFAULT_PACKETS_PER_S,
            bytes_per_s: DEFAULT_BYTES_PER_S,
            burst: DEFAULT_BURST,
            flood_grace_ms: DEFAULT_FLOOD_GRACE_MS,
        }
    }
}

/// What to do with one inbound frame.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RateVerdict {
    /// Within the limit.
    Admit,
    /// Over the limit: drop the frame, keep the connection.
    Drop,
    /// Over the limit for longer than the grace period: drop the connection.
    Close,
}

/// A token bucket: `burst` tokens at once, refilled with `per_s` tokens a second.
#[derive(Debug, Clone)]
pub struct TokenBucket {
    /// In [`UNITS_PER_TOKEN`] per token, like `capacity`.
    level: u128,
    capacity: u128,
    tokens_per_s: u128,
    refilled_at: Option<Instant>,
}

impl TokenBucket {
    /// A full bucket.
    #[must_use]
    pub fn full(burst: NonZeroU32, per_s: NonZeroU32) -> Self {
        let capacity = u128::from(burst.get()).saturating_mul(UNITS_PER_TOKEN);
        Self {
            level: capacity,
            capacity,
            tokens_per_s: u128::from(per_s.get()),
            refilled_at: None,
        }
    }

    /// Whether one token is there at `now`; it is taken.
    pub fn admit(&mut self, now: Instant) -> bool {
        self.refill(now);
        let admitted = self.holds(1);
        if admitted {
            self.take(1);
        }
        admitted
    }

    fn refill(&mut self, now: Instant) {
        let since = self.refilled_at.replace(now).unwrap_or(now);
        // nanoseconds * tokens/s = tokens * 1e9 = units.
        let added = now
            .saturating_duration_since(since)
            .as_nanos()
            .saturating_mul(self.tokens_per_s);
        self.level = self.level.saturating_add(added).min(self.capacity);
    }

    fn holds(&self, tokens: u128) -> bool {
        self.level >= tokens.saturating_mul(UNITS_PER_TOKEN)
    }

    fn take(&mut self, tokens: u128) {
        self.level = self
            .level
            .saturating_sub(tokens.saturating_mul(UNITS_PER_TOKEN));
    }
}

/// What one connection may send: a bucket of packets and one of bytes, both asked at once.
#[derive(Debug, Clone)]
pub struct TrafficBucket {
    packets: TokenBucket,
    bytes: TokenBucket,
}

impl TrafficBucket {
    /// Full buckets: `burst` packets and a second's bytes at once.
    #[must_use]
    pub fn full(packets_per_s: NonZeroU32, burst: NonZeroU32, bytes_per_s: NonZeroU32) -> Self {
        Self {
            packets: TokenBucket::full(burst, packets_per_s),
            bytes: TokenBucket::full(bytes_per_s, bytes_per_s),
        }
    }

    /// Whether a packet of `wire_len` bytes passes at `now`; only then it takes its tokens.
    pub fn admit(&mut self, now: Instant, wire_len: usize) -> bool {
        self.packets.refill(now);
        self.bytes.refill(now);
        let cost = u128::try_from(wire_len).unwrap_or(u128::MAX);
        let admitted = self.packets.holds(1) && self.bytes.holds(cost);
        if admitted {
            self.packets.take(1);
            self.bytes.take(cost);
        }
        admitted
    }
}

/// A run of dropped frames.
#[derive(Debug, Clone, Copy)]
struct FloodEpisode {
    first_drop: Instant,
    last_drop: Instant,
}

/// The rate limiter of one connection.
pub struct RateLimiter {
    traffic: TrafficBucket,
    grace: Duration,
    episode: Option<FloodEpisode>,
    clock: Arc<dyn Clock>,
}

impl std::fmt::Debug for RateLimiter {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("RateLimiter")
            .field("traffic", &self.traffic)
            .field("grace", &self.grace)
            .field("flooding", &self.episode.is_some())
            .finish_non_exhaustive()
    }
}

impl RateLimiter {
    /// A limiter with full buckets.
    #[must_use]
    pub fn new(limit: &RateLimit, clock: Arc<dyn Clock>) -> Self {
        Self {
            traffic: TrafficBucket::full(limit.packets_per_s, limit.burst, limit.bytes_per_s),
            grace: Duration::from_millis(u64::from(limit.flood_grace_ms.get())),
            episode: None,
            clock,
        }
    }

    /// The verdict for one frame of `wire_len` bytes (payload and frame overhead), taken now.
    pub fn check(&mut self, wire_len: usize) -> RateVerdict {
        let now = self.clock.now();
        if self.traffic.admit(now, wire_len) {
            if self
                .episode
                .is_some_and(|ep| self.passed(ep.last_drop, now))
            {
                self.episode = None;
            }
            return RateVerdict::Admit;
        }
        match self.episode {
            Some(ep) if !self.passed(ep.last_drop, now) => {
                if self.passed(ep.first_drop, now) {
                    return RateVerdict::Close;
                }
                self.episode = Some(FloodEpisode {
                    last_drop: now,
                    ..ep
                });
            }
            // No episode, or the last one ended a grace period ago: a new one starts.
            _ => {
                self.episode = Some(FloodEpisode {
                    first_drop: now,
                    last_drop: now,
                });
            }
        }
        RateVerdict::Drop
    }

    /// Whether a grace period has passed from `since` to `now`.
    fn passed(&self, since: Instant, now: Instant) -> bool {
        now.saturating_duration_since(since) >= self.grace
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ManualClock;

    /// The most c2s frames of an official zone TCP connection in one second (measured over the official
    /// captures, docs/phase-1/guessed-values.md).
    const MEASURED_FRAMES_PER_S: u32 = 21;

    /// A client three times as fast as the fastest official second, for twenty seconds without a pause:
    /// the burst alone would not carry it.
    #[test]
    fn the_default_limit_admits_three_times_the_measured_rate_for_long() {
        const SECONDS: u32 = 20;
        const FRAME_BYTES: usize = 100;
        let rate = 3 * MEASURED_FRAMES_PER_S;
        let limit = RateLimit::default();
        assert!(rate * SECONDS > limit.burst.get(), "vacuum guard");
        let clock = Arc::new(ManualClock::new(0));
        let mut limiter = RateLimiter::new(&limit, clock.clone());
        for frame in 0..rate * SECONDS {
            assert_eq!(
                limiter.check(FRAME_BYTES),
                RateVerdict::Admit,
                "frame {frame}"
            );
            clock.advance(Duration::from_secs(1) / rate);
        }
    }

    /// The burst passes at one instant, then one call per refilled token; a pause never fills the bucket
    /// beyond its burst.
    #[test]
    fn a_bucket_admits_its_burst_and_then_its_rate() {
        let mut bucket = TokenBucket::full(non_zero(3), non_zero(10));
        let start = Instant::now();
        let at = |ms| start + Duration::from_millis(ms);
        let admitted =
            |bucket: &mut TokenBucket, now| (0..20).filter(|_| bucket.admit(now)).count();
        assert_eq!(admitted(&mut bucket, at(0)), 3);
        assert_eq!(admitted(&mut bucket, at(99)), 0);
        assert_eq!(admitted(&mut bucket, at(100)), 1);
        assert_eq!(admitted(&mut bucket, at(60_000)), 3);
    }
}
