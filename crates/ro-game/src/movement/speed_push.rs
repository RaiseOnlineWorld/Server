//! The s2c 0x24 run-cap push (plan Phase 2 Task 23; K96, K99, K113 Q9; R-10, R-11, G-P2-17).
//!
//! - **What 0x24 does (verified).** `[0x24][u64 actor id][f32 max walk speed]`, 13 bytes. The
//!   handler (zone dispatcher 0x14563E780) writes the pawn's `MaxWalkSpeed` and resets its
//!   `SpeedPercend` to 1.0. The player entity writes it ([`crate::player::Player::max_walk_speed_set`],
//!   R-PROTO-6) with the run cap of its speed modifiers ([`SpeedModifiers::max_walk_speed`]): the
//!   pawn's run field after a mount swap, without the percent slot, which the client keeps apart.
//! - **When.** Only when a change of a unit's speed modifiers moves that run cap. Never at zone entry
//!   or at a zone change: none of the 9 captured sessions holds a 0x24, each captured from its first
//!   frame and 4 of them across zone changes, and the player runs at the pawn's 450 without it
//!   (registered). A mount moves the run cap without a push (`instance::animals`): the official server
//!   sent no 0x24 in 26 mount changes (capture 2026-12-22), and the client writes the mount's speed
//!   itself. No other source moves it yet, so the path is ready for the systems that will (K96).
//! - **Same tick (K99).** [`Effect::SetSpeedModifiers`] changes a unit's modifiers in apply. When
//!   the run cap moved, apply goes on with [`Effect::SpeedChanged`]: the 0x24 goes out in that tick,
//!   and the speed check judges with the new cap from the next state on (it reads the unit). Each
//!   history point keeps the cap it was judged with (Task 22), so a lowered cap never refuses a move
//!   the client sent before it, and a raised one counts at once. The anchor is not re-seeded: a
//!   re-seed would hand out a fresh window.
//! - **Percent modifiers after a 0x24.** The client's `SpeedPercend` is 1.0 after a 0x24. So the
//!   server's slot goes back to neutral: the check judges base × 1.0 from that tick. Then the buff
//!   layer re-applies its speed (Phase 3 Task 28, [`crate::buff::speed`]): the slot follows the
//!   fold of the buff set again and the speed entry's s2c 0x23, with the time it has left, follows
//!   the 0x24, so the client folds it again. Then every [`PercentModifier`] the instance
//!   registered re-applies itself: its messages go to the client after the 0x24, and its slot is
//!   the server's again.
//! - **A buff's speed is no run cap.** A speed buff or a slow changes the percent slot, never
//!   `MaxWalkSpeed`, so it pushes no 0x24: the captured `Sprint` landings carry none (0x19,
//!   0x08/0x01, 0x13/0x02, 0x23, 0x20; reference capture frame 4090), and the client folds the
//!   0x23's `Speed` into `SpeedPercend` itself. The check judges the new speed from the next state.
//! - **Walk and run.** No wire signal toggles them: it is a native field swap, and the client sends
//!   no `ServerMove*` (R-10). A player is judged at the run cap; walking is slower and always
//!   passes.
//!
//! [`Effect::SetSpeedModifiers`]: crate::effect::Effect::SetSpeedModifiers
//! [`Effect::SpeedChanged`]: crate::effect::Effect::SpeedChanged
//! [`SpeedModifiers::max_walk_speed`]: crate::movement::SpeedModifiers::max_walk_speed

use crate::movement::SpeedSlot;
use crate::player::Player;
use ro_protocol::TcpMessage;

/// What a percent modifier re-applies after a 0x24.
#[derive(Debug, Clone, PartialEq)]
pub struct Reapplied {
    /// The speed slot the modifier puts the player in (the latest re-applied one wins, as on the
    /// client).
    pub slot: SpeedSlot,
    /// The messages that tell the player's client, sent after the 0x24.
    pub messages: Vec<TcpMessage>,
}

/// A percent speed modifier the client keeps in `SpeedPercend` (K96): an s2c 0x24 resets it, so the
/// instance asks every registered one to re-apply itself after each 0x24
/// ([`crate::instance::Instance::register_percent_modifier`]).
pub trait PercentModifier: Send {
    /// The modifier's name for logs.
    fn name(&self) -> &'static str;
    /// What re-applies the modifier on `player` now; `None` when it is not active for the player.
    fn reapply(&self, player: &Player) -> Option<Reapplied>;
}
