//! The fixed numbers of `observation-protocol.md` §8.1 (K134; R-TEST-5), as amended by K161
//! (P-DMG's two fitted parameters) and K167 (P-DROP's analytic expectations).

#![allow(dead_code, reason = "each parity binary uses its part of the numbers")]

/// N1: landed non-lethal basic-attack hits of the tested group on M1.
pub const N1: usize = 100;
/// N2: landed non-lethal `Superior Impact` hits of the tested group on M1.
pub const N2: usize = 30;
/// N3: landed hits of M1 on the tested character.
pub const N3: usize = 60;
/// K1: M1 kills with experience.
pub const K1: usize = 20;
/// R1: sitting ticks that do not reach the maximum, for HP and for MP each.
pub const R1: usize = 10;
/// K2: complete kills of the drop monster, split 150 / 150.
pub const K2: usize = 300;
/// The fit half and the held-out half of K2 (kills 1 … 150 and 151 … 300).
pub const HELD_OUT: usize = K2 / 2;
/// α of every statistical test.
pub const ALPHA: f64 = 0.01;
/// Seed B: the bootstrap of §8.7.
pub const SEED_B: u64 = 20_261_212;
/// B: the bootstrap replicates of §8.7.
pub const B: usize = 10_000;
/// The 12 lower bounds of the existing captures (§8.9, §8.11).
pub const EXISTING_BOUNDS: usize = 12;
/// §8.3: k = 13 runs per attack kind.
pub const DAMAGE_BINS: usize = 13;
/// §8.3 corrected by K161: θ = (defence, poison resistance), two fitted parameters.
pub const DAMAGE_FITTED: u32 = 2;
/// §8.4: k = 6 runs.
pub const TAKEN_BINS: usize = 6;
/// §8.4: M1's attack term, one fitted parameter.
pub const TAKEN_FITTED: u32 = 1;
/// §8.8: at most 20 equal-probability bins, ⌊n_gold / 10⌋ of them.
pub const GOLD_MAX_BINS: usize = 20;
/// §8.8: ten gold amounts per bin.
pub const GOLD_PER_BIN: usize = 10;
/// §8.8 after K141: the gold rule's one parameter, M2's `money` (p = 1).
pub const GOLD_FITTED: u32 = 1;
