//! The collection races (Phase 7 Task 31). Two kinds share the event:
//!
//! - [`hunt`]: the weekly hunting race (K233 (1)). Whoever kills the most monsters that fit the own level
//!   is among the first three that get a prize (K247 (3)). It is the first race of the server.
//! - [`progress`]: the client's own form, `CollectionRacePlus`: a list of things to kill, gather, fish and
//!   use up; whoever finishes it gets the reward. The scenarios are the server's own (K391 (1), content 0910; the
//!   client's only one is an empty example).
//! - [`plus`]: the requests of the client's race window, answered while no race runs.
//! - [`race`]: a running race in the event service (K391 (1)).

pub mod hunt;
pub mod plus;
pub mod progress;
pub mod race;
pub mod wire;
