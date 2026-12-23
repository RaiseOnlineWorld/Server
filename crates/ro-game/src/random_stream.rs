//! The client's random generator, Unreal's `FRandomStream` (plan Phase 3 Task 24; K141 porting rule
//! 5): `formulas-attack-defence.md` (`fad`) §5, `formulas-skill-damage.md` (`fsd`) §3 and
//! `formulas-progression-loot.md` (`fpl`) §7, read from `RandRange` `0x145686F30` and the inline
//! draws of the combat bodies.
//!
//! The production generator is the exact one: `Seed = Seed × 0x0BB38435 + 0x3619636B` (mod 2³²), the
//! fraction the top 23 bits as an `f32` in `[0, 1)`. The specifications' seeded vectors are its
//! tests. The seeds are ours (R-ARCH-8): the client seeds stream A from a new GUID, which cannot be
//! reproduced, so the instance draws each unit's seed from its injected RNG at the spawn and at the
//! entry ([`UnitStreams::seeded`]); what is binding is the stream each draw uses, the ranges and
//! the order of the draws.
//!
//! Every unit owns two streams (`fpl` §7): A at `+0xC0C` (`Seed` at `+0xC10`) and B at `+0x32E8`
//! (`Seed` at `+0x32EC`). `GetHitRate` draws from A for a player and from B for any other unit;
//! every `RandRange` and inline draw of the combat bodies uses A.

/// The multiplier of the step, `0x0BB38435` (196314165).
const MULTIPLIER: u32 = 0x0BB3_8435;
/// The increment of the step, `0x3619636B` (907633515).
const INCREMENT: u32 = 0x3619_636B;
/// `1.0f` (`0x3F800000`): the exponent bits the fraction is built on.
const ONE_BITS: u32 = 0x3F80_0000;
/// The shift that keeps the top 23 bits of the seed as the mantissa.
const MANTISSA_SHIFT: u32 = 9;
/// `999001.0f` of stream B's seeding (`fpl` §7, constructor `0x14576DC01`).
const STREAM_B_SPAN: f32 = 999_001.0;
/// `+ 1000` of stream B's seeding.
const STREAM_B_OFFSET: i32 = 1000;

/// The fraction of a seed: the f32 whose bits are `0x3F800000 | (seed >> 9)`, minus `1.0f`; a value
/// `j / 2²³` in `[0, 1)`.
pub fn fraction_of(seed: u32) -> f32 {
    f32::from_bits(ONE_BITS | (seed >> MANTISSA_SHIFT)) - 1.0
}

/// `cvttss2si`: an `f32` truncated toward zero to `i32`; NaN and values outside the `i32` range give
/// the x86 "integer indefinite" `i32::MIN`, as the instruction does.
pub fn truncate(value: f32) -> i32 {
    // i32::MIN and 2^31 are exact in f32; the range test keeps the cast lossless.
    const LOW: f32 = -2_147_483_648.0;
    const HIGH: f32 = 2_147_483_648.0;
    if value.is_nan() || value < LOW || value >= HIGH {
        return i32::MIN;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "range checked above; the cast truncates toward zero as cvttss2si does"
    )]
    let whole = value as i32;
    whole
}

/// One `FRandomStream`: `InitialSeed` (i32) and `Seed` (the state the step advances).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FRandomStream {
    /// `InitialSeed`.
    pub initial_seed: i32,
    /// `Seed`: the state.
    pub seed: u32,
}

impl FRandomStream {
    /// A stream whose `InitialSeed` and `Seed` are both `seed` (the state the specifications'
    /// vectors start from).
    pub const fn with_seed(seed: u32) -> Self {
        Self {
            initial_seed: i32::from_ne_bytes(seed.to_ne_bytes()),
            seed,
        }
    }

    /// The step: `Seed = Seed × 0x0BB38435 + 0x3619636B` (mod 2³²); returns the new state.
    pub fn step(&mut self) -> u32 {
        self.seed = self.seed.wrapping_mul(MULTIPLIER).wrapping_add(INCREMENT);
        self.seed
    }

    /// `GetFraction`: a step, then the fraction of the new state.
    pub fn fraction(&mut self) -> f32 {
        fraction_of(self.step())
    }

    /// `RandRange(min, max)` (`0x145686F30`): both ends inclusive. `range = max − min + 1` (i32,
    /// wrapping as the body's `add`); a range of 0 or less returns `min` **without a draw**; else
    /// `min + trunc(GetFraction() × (f32)range)`.
    pub fn rand_range(&mut self, min: i32, max: i32) -> i32 {
        let range = max.wrapping_sub(min).wrapping_add(1);
        if range <= 0 {
            return min;
        }
        // CVTSI2SS of the body: the i32 range to the nearest f32.
        let span = range as f32;
        min.wrapping_add(truncate(self.fraction() * span))
    }
}

/// The two streams of one unit (`fpl` §7).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct UnitStreams {
    /// Stream A (`+0xC0C`): a player's hit roll and every `RandRange` of the combat bodies.
    pub a: FRandomStream,
    /// Stream B (`+0x32E8`): the hit roll of any unit that is not a player; loot.
    pub b: FRandomStream,
}

impl UnitStreams {
    /// The streams of a unit whose seed is `s`, as the client's constructor derives them (`fpl` §7,
    /// `0x14576DC01`): A with `InitialSeed = s` and `Seed = step(s)`; B with
    /// `InitialSeed = Seed = (trunc(frac(A.Seed) × 999001.0f) + 1000) ^ s`.
    pub fn seeded(s: u32) -> Self {
        let mut a = FRandomStream::with_seed(s);
        a.step();
        let span = truncate(fraction_of(a.seed) * STREAM_B_SPAN).wrapping_add(STREAM_B_OFFSET);
        let t = u32::from_ne_bytes(span.to_ne_bytes()) ^ s;
        Self {
            a,
            b: FRandomStream::with_seed(t),
        }
    }

    /// Replays on these streams the draws a compute took from `before` to `after` (review m-6):
    /// streams that are still `before` become `after`; a stream an earlier effect of the same apply
    /// pass advanced is advanced by the compute's number of steps instead, so neither draw is lost.
    /// A compute that took more than [`MAX_REPLAYED_STEPS`] steps (none does) is taken as `after`.
    pub fn replay(&mut self, before: Self, after: Self) {
        replay_one(&mut self.a, before.a, after.a);
        replay_one(&mut self.b, before.b, after.b);
    }
}

/// The most steps one compute of the combat bodies takes from one stream: the hit roll, the spread,
/// the drain rolls of three slots, the chance bonus and the rune critical are far fewer.
pub const MAX_REPLAYED_STEPS: u32 = 64;

fn replay_one(now: &mut FRandomStream, before: FRandomStream, after: FRandomStream) {
    if *now == before {
        *now = after;
        return;
    }
    let mut probe = before;
    for steps in 0..=MAX_REPLAYED_STEPS {
        if probe == after {
            for _ in 0..steps {
                now.step();
            }
            return;
        }
        probe.step();
    }
    *now = after;
}
