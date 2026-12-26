//! What a player may do once or a few times a day (Phase 7): the counters that start again
//! with the game day ([`count`], [`crate::game_day`]), the daily sign-in ([`sign_in`], Task 27), the spin board ([`spin_board`],
//! Task 28) and the New Year's bingo card ([`bingo`], Task 29).

pub mod bingo;
pub mod count;
pub mod sign_in;
pub mod spin_board;
