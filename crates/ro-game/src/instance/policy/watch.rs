//! What the policy looks at in every player at the start of each tick's apply phase (Phase 8 Task 19).
//!
//! **A lower speed.** When a buff ends, the player dismounts, is slowed or held, the client learns of it a
//! moment after the server, and moves in between are refused although nobody cheats. So refused moves do
//! not count for a while after the allowed speed fell (G-P8-55). Looking at the speed itself covers every
//! cause, also those that later phases add. Sitting down is the exception: the player does it at will, and
//! could be excused for ever. Whatever *places* a player (a teleport, a warp skill, a GM; later a push)
//! goes through `Effect::Placing`, which excuses by itself ([`Instance::excuse_placed`]); a mount and a pet
//! end with it.
//!
//! **No UDP link.** [`crate::missing_link`]: a player who never opened one leaves (G-P8-33).

use super::super::{Instance, LeaveReason};
use crate::missing_link::first_link_overdue;
use crate::movement::EffectiveSpeed;
use crate::unit::PlayerId;
use ro_protocol::enums::EWalkType;
use std::time::Instant;

/// What was seen of a player at the last look.
#[derive(Debug, Clone, Copy)]
pub(super) struct Watched {
    /// The highest speed the check lets pass, cm/s.
    limit: f32,
    /// A UDP link was there at some time.
    had_link: bool,
}

/// The limit of `speed`; without one while a source the server does not know is active.
fn limit(speed: EffectiveSpeed) -> f32 {
    if speed.unwired.is_some() {
        f32::INFINITY
    } else {
        speed.cm_per_s
    }
}

impl Instance {
    pub(super) fn watch_players(&mut self, now: Instant) {
        // Both stay empty, and without memory, in nearly every tick.
        let mut slowed: Vec<PlayerId> = Vec::new();
        let mut without_link: Vec<PlayerId> = Vec::new();
        for (id, placed) in &self.players {
            let Some(conn) = &placed.conn else {
                continue;
            };
            let has_link = conn.udp.is_some();
            let unit = &placed.player.unit;
            let limit = limit(unit.effective_speed());
            let Some(seen) = self.policy.watched.get_mut(id) else {
                let first = Watched {
                    limit,
                    had_link: has_link,
                };
                self.policy.watched.insert(id, first);
                continue;
            };
            if unit.speed.walk_type != EWalkType::SitDown {
                if limit < seen.limit {
                    slowed.push(id);
                }
                seen.limit = limit;
            }
            seen.had_link |= has_link;
            if first_link_overdue(conn.joined_at, seen.had_link, now) {
                without_link.push(id);
            }
        }
        for id in slowed {
            self.excuse_moves(id);
        }
        for id in without_link {
            if let Some(placed) = self.players.get(id).filter(|p| p.leaving.is_none()) {
                tracing::info!(
                    character_id = placed.player.character.0,
                    "no UDP link since the entry: the player leaves"
                );
            }
            self.leave_or_wait(id, LeaveReason::Disconnected);
        }
    }
}
