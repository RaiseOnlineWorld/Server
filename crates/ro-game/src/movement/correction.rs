//! Position correction (R-04, G-P2-11 a, K113 Q8): a client move the speed check refuses under the
//! `correct` policy ([`crate::movement::policy`]) sends the client back to its last accepted position.
//!
//! - **Carrier.** s2c 0x05 `actor_init_transform`, the self transform that places the pawn at login,
//!   zone entry and teleport (handler: `SetActorTransform`, then a SmoothSync teleport of the owner),
//!   written by the player entity ([`crate::player::Player::correction`]). The live test of Task 37
//!   (`docs/phase-2/correction-test.md`) has no verdict yet, and the engine RPC candidates
//!   (`ClientSetLocation`, `ClientAdjustPosition`, `MulticastResetLocation`) are not chosen, so the
//!   0x05 self transform carries it (controller decision, Task 22).
//! - **Selector.** [`CORRECTION_SELECTOR`]: the official server sends 1 or 3, and 2 and 3 play the
//!   teleport effect (`OnTpPlayerFx`); a correction is no teleport, so it sends 1 (guessed until the
//!   Task 37 verdict).
//! - **Server side.** The correction is a server-side position set at the last accepted position
//!   ([`crate::movement::server_set_position`]): the measured interval restarts at the correction time
//!   (K108 extended), and the move history restarts there.
//! - **Rate.** At most one correction per player per `movement.correction_min_interval_ms`
//!   (guessed); a refusal inside it is only logged, and the position stays.
//! - **Who.** A player without a zone connection (test support) gets nothing; the moves of a full
//!   GM (authority 0, GM mode on or off) are never corrected (K131).

/// The s2c 0x05 selector byte of a correction: 1, no teleport effect (guessed:
/// `docs/phase-2/guessed-values.md`; the Task 37 live test decides).
pub const CORRECTION_SELECTOR: u8 = 1;
