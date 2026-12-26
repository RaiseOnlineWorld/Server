//! Everybody against everybody with prepared characters (Phase 7 Task 17): Deathmatch and Snowball War, two
//! levels of one zone and one module.
//!
//! - [`character_swap`]: which characters a room offers, and the player that plays one of them.
//! - [`death_match`]: the clock, the score, the places and the board.
//!
//! Of Snowball War only its set of characters is known (a snowball in the bag and on the skill bar); its
//! rules have no source, so nothing else of it is here and the event stays closed.

pub mod character_swap;
pub mod death_match;
