//! The pool of a finished room (G-P7-03, RE 7-04): the count belongs to the room, "0 to 3 players per room"
//! as the official text says (PN 11.0.0, guide F 21668: a room may give none). The room draws a number of rounds up to
//! its count ([`rounds`]); each round takes one participant and one line.
//!
//! `guessed`, all in [`rounds`] and [`draw`]: every number of rounds from 0 to the count is equally likely,
//! `Droprate` is a weight, every participant is equally likely, and a participant hit twice is paid once (the second
//! hit gives nothing to anybody).

use rand::RngExt;
use ro_content::event::reward::PoolLine;
use ro_util::CharacterId;

/// The index of one of `weights`, each with the chance weight / sum; `None` without a weight above 0.
fn weighted(weights: &[u32], rng: &mut dyn rand::Rng) -> Option<usize> {
    let sum: u64 = weights.iter().map(|weight| u64::from(*weight)).sum();
    if sum == 0 {
        return None;
    }
    let mut left = rng.random_range(0..sum);
    for (index, weight) in weights.iter().enumerate() {
        match left.checked_sub(u64::from(*weight)) {
            Some(rest) => left = rest,
            None => return Some(index),
        }
    }
    None
}

/// How many rounds a room with the count `most` draws: 0 to `most`, each equally likely, so that a room may give
/// nothing (PN 11.0.0, F 21668).
pub fn rounds(most: u8, rng: &mut dyn rand::Rng) -> u8 {
    rng.random_range(0..=most)
}

/// Draws `draws` times from `pool` for the people in `inside`: at most that many of them get a line, nobody
/// more than one.
pub fn draw(
    pool: &[PoolLine],
    inside: &[CharacterId],
    draws: u8,
    rng: &mut dyn rand::Rng,
) -> Vec<(CharacterId, PoolLine)> {
    let mut drawn: Vec<(CharacterId, PoolLine)> = Vec::new();
    if inside.is_empty() || pool.is_empty() {
        return drawn;
    }
    let weights: Vec<u32> = pool.iter().map(|line| line.drop_rate).collect();
    for _ in 0..draws {
        // Both numbers are drawn every time, so a double hit does not change the draws after it.
        let who = inside.get(rng.random_range(0..inside.len())).copied();
        let line = weighted(&weights, rng).and_then(|index| pool.get(index).copied());
        if let (Some(who), Some(line)) = (who, line)
            && !drawn.iter().any(|(character, _)| *character == who)
        {
            drawn.push((who, line));
        }
    }
    drawn
}
