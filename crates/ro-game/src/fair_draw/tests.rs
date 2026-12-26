//! The expected numbers were calculated by a separate program (Python, `hashlib`) from the description
//! in the module documentation, not by this code.

use super::*;

/// The bytes 0 to 31.
fn seed() -> DrawSeed {
    let mut bytes = [0; SEED_BYTES];
    for (byte, value) in bytes.iter_mut().zip(0_u8..) {
        *byte = value;
    }
    DrawSeed::from_bytes(bytes)
}

fn bound(value: u64) -> NonZeroU64 {
    NonZeroU64::new(value).unwrap()
}

#[test]
fn numbers_equal_the_described_calculation() {
    let mut stream = DrawStream::new(seed());
    assert_eq!(
        [stream.number(), stream.number(), stream.number()],
        [
            12_238_220_826_280_364_221,
            6_945_047_847_015_946_120,
            8_315_228_738_316_000_402
        ]
    );
}

#[test]
fn numbers_below_ten_equal_the_described_calculation() {
    let mut stream = DrawStream::new(seed());
    let drawn: Vec<u64> = (0..12).map(|_| stream.below(bound(10))).collect();
    assert_eq!(drawn, [1, 0, 2, 0, 3, 1, 9, 1, 0, 9, 0, 5]);
}

/// The first number of the seed lies above the only whole multiple of 2^63 + 1: it is skipped, not
/// folded onto a small result.
#[test]
fn a_number_that_would_favour_small_results_is_skipped() {
    let mut stream = DrawStream::new(seed());
    let half = bound((1 << 63) + 1);
    assert_eq!(stream.below(half), 6_945_047_847_015_946_120);
    assert_eq!(stream.next, 2);
}

#[test]
fn a_bound_of_one_gives_zero() {
    assert_eq!(DrawStream::new(seed()).below(bound(1)), 0);
}

/// 10,000 choices of the weights 1, 0, 2, 7 with one seed: exact counts, not a tolerance.
#[test]
fn choices_follow_the_weights_and_a_weight_of_zero_never_comes() {
    let mut stream = DrawStream::new(seed());
    let mut counts = [0_u32; 4];
    for _ in 0..10_000 {
        counts[stream.weighted(&[1, 0, 2, 7]).unwrap()] += 1;
    }
    assert_eq!(counts, [1_042, 0, 2_005, 6_953]);
}

#[test]
fn weights_need_not_add_up_to_a_round_number() {
    let choose = |weights: &[u64]| -> Vec<usize> {
        let mut stream = DrawStream::new(seed());
        (0..10).map(|_| stream.weighted(weights).unwrap()).collect()
    };
    assert_eq!(choose(&[1, 3, 6]), [1, 0, 1, 0, 1, 1, 2, 1, 0, 2]);
}

#[test]
fn nothing_to_choose_from_gives_nothing() {
    let mut stream = DrawStream::new(seed());
    assert_eq!(stream.weighted(&[]), None);
    assert_eq!(stream.weighted(&[0, 0]), None);
    assert_eq!(stream.weighted(&[u64::MAX, 1]), None);
    assert_eq!(stream.next, 0, "a refused choice takes no number");
}

#[test]
fn a_new_seed_comes_from_the_injected_source() {
    use rand::SeedableRng;
    use rand::rngs::StdRng;
    let of = |state: u64| DrawSeed::draw(&mut StdRng::seed_from_u64(state));
    assert!(of(1) == of(1));
    assert!(of(1) != of(2));
    assert!(of(1).bytes() != &[0; SEED_BYTES]);
}

#[test]
fn a_seed_is_not_shown_in_a_log() {
    assert_eq!(format!("{:?}", seed()), "DrawSeed(..)");
}
