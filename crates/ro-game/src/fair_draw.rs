//! Chance that can be checked afterwards: the draws of the spin board and of the lucky draw (Phase 7
//! Tasks 28 and 30a).
//!
//! The server draws one [`DrawSeed`] of 32 bytes from its own CSPRNG (R-ARCH-8) at the moment of the
//! draw, never earlier: a seed that exists before the last ticket is sold could be read by somebody who
//! may still buy. Everything after it is a fixed calculation, so the stored seed and the stored tickets
//! give the same winners again, in any program. A client has no part in it.
//!
//! **Method 1** ([`DRAW_METHOD`], stored beside the seed; a change of the calculation gets a new number):
//! - number `n` of the stream (from 0) is the first 8 bytes, big-endian, of
//!   `SHA-256(seed ‖ n as 8 bytes big-endian)`;
//! - a number below `bound`: numbers at or above the largest multiple of `bound` that fits 2^64 are
//!   skipped, so every result is equally likely, and the rest is taken modulo `bound`;
//! - a weighted choice draws a number below the sum of the weights and takes the first entry whose
//!   running sum is above it. The weights need not add up to anything: a chance is weight / real sum.

use std::fmt;
use std::num::NonZeroU64;

use rand::CryptoRng;
use sha2::{Digest, Sha256};

/// The number of the calculation above.
pub const DRAW_METHOD: i16 = 1;
/// Bytes of a seed.
pub const SEED_BYTES: usize = 32;
const COUNTER_BYTES: usize = 8;

/// The random source of one draw. It is no credential, but whoever sees it before the draw is
/// committed knows the result, so `Debug` does not show it.
#[derive(Clone, Copy, PartialEq, Eq)]
pub struct DrawSeed([u8; SEED_BYTES]);

impl DrawSeed {
    /// A new seed.
    pub fn draw(rng: &mut dyn CryptoRng) -> Self {
        let mut bytes = [0; SEED_BYTES];
        rng.fill_bytes(&mut bytes);
        Self(bytes)
    }

    /// A stored seed, to calculate a draw again.
    pub const fn from_bytes(bytes: [u8; SEED_BYTES]) -> Self {
        Self(bytes)
    }

    /// The bytes to store.
    pub const fn bytes(&self) -> &[u8; SEED_BYTES] {
        &self.0
    }
}

impl fmt::Debug for DrawSeed {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("DrawSeed(..)")
    }
}

/// The numbers of one seed, in order.
#[derive(Debug, Clone)]
pub struct DrawStream {
    seed: DrawSeed,
    next: u64,
}

impl DrawStream {
    /// The stream of `seed`, from its first number.
    pub const fn new(seed: DrawSeed) -> Self {
        Self { seed, next: 0 }
    }

    fn number(&mut self) -> u64 {
        let mut input = [0; SEED_BYTES + COUNTER_BYTES];
        let (seed, counter) = input.split_at_mut(SEED_BYTES);
        seed.copy_from_slice(&self.seed.0);
        counter.copy_from_slice(&self.next.to_be_bytes());
        self.next = self.next.wrapping_add(1);
        let digest: [u8; 32] = Sha256::digest(input).into();
        let [a, b, c, d, e, f, g, h, ..] = digest;
        u64::from_be_bytes([a, b, c, d, e, f, g, h])
    }

    /// A number in `0 .. bound`, each equally likely.
    pub fn below(&mut self, bound: NonZeroU64) -> u64 {
        // 2^64 mod bound: how many numbers at the top would favour the small results.
        let excess = (u64::MAX % bound).wrapping_add(1) % bound;
        let highest = u64::MAX - excess;
        loop {
            let number = self.number();
            if number <= highest {
                return number % bound;
            }
        }
    }

    /// The index of one of `weights`, each with the chance weight / sum; an entry of weight 0 never
    /// comes. `None` when there is nothing to choose from: no weight above 0, or a sum beyond `u64`.
    pub fn weighted(&mut self, weights: &[u64]) -> Option<usize> {
        let sum = weights
            .iter()
            .try_fold(0_u64, |sum, weight| sum.checked_add(*weight))?;
        let mut left = self.below(NonZeroU64::new(sum)?);
        for (index, weight) in weights.iter().enumerate() {
            match left.checked_sub(*weight) {
                Some(rest) => left = rest,
                None => return Some(index),
            }
        }
        None
    }
}

#[cfg(test)]
mod tests;
