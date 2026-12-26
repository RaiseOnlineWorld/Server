//! A stay that leaves the stored character as it is (Phase 7 Task 17): in a room of prepared characters
//! nothing the player does or suffers may reach the database, and nothing of its own may be spent there.
//!
//! The rule hangs on the stay, not on the character played: it holds from the entry on, before the player
//! chose a character, and ends only with the stay. The next entry, wherever it is, loads what the final
//! save before the room wrote: level, experience, points, items, uses, skills, battle points and the buffs
//! with the time they had left (`logged_out_at` stays the moment of that save).
//!
//! What it switches off, each in one place:
//! - every save, the final one included (`instance/tick/persist.rs`);
//! - every item transaction but a change of places in the player's own bag and equipment, which is carried
//!   out in memory (`instance/detached.rs`), and every trade (`instance/trade/commit.rs`). With them go gold,
//!   bank, services, animals, premiums, the web shop and rewards: all of them travel in an item transaction.

use super::Player;

impl Player {
    /// Whether nothing of this stay is written.
    pub fn is_detached(&self) -> bool {
        self.detached
    }

    /// Cuts the player off from its stored character for the rest of the stay. Called at the entry, before
    /// anything of the stay could wait for a save. The saved buffs are not replayed: they wait in the
    /// database.
    pub fn detach(&mut self) {
        self.detached = true;
        self.restore.clear();
        self.restore_health = 0;
    }
}
