//! A stay that leaves the stored character as it is (Phase 7 Task 17): in a room of prepared characters
//! nothing the player does or suffers may reach the database, and nothing of its own may be spent there.
//!
//! The rule hangs on the stay, not on the character played: it holds from the entry on, before the player
//! chose a character, and ends only with the stay. The next entry, wherever it is, loads what the final
//! save before the room wrote: level, experience, points, items, uses, skills and the buffs with the time they
//! had left (`logged_out_at` stays the moment of that save).
//!
//! **The points are the exception** (official: battle-point gain is on in the death match and the battle points stay
//! after the event, the guide F 20151 and the GM list F 31238 of 24 Dec 2026; PN 11.0.4 of 13 Nov 2025 made the death
//! match save the action points): what the stay earned or lost of battle points and action points from
//! its entry on, whichever characters it played, is added to the stored ones by the stay's final write
//! ([`crate::persist::PersistJob::DetachedPoints`]). So is the place a zone transfer sends it to: the login there
//! loads the stored row, and World admits it only in the zone the row names (review r2-lifecycle-1).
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
        // Only the points the stay earns from here on go back to the stored character.
        self.points.begin_stay(self.loyalty, self.loyalty_monthly);
    }

    /// The points `own` earned in this stay go on with this player: its next character in the room.
    pub fn carry_stay_points(&mut self, own: &Self) {
        self.points = own.points.clone();
    }

    /// The battle points and action points the stay earned, for its final write in the month `period`. `None` =
    /// nothing to write.
    pub(crate) fn take_stay_points(
        &mut self,
        period: ro_db::PointPeriod,
    ) -> Option<ro_db::PointDelta> {
        let delta = self.take_points(period);
        (!delta.is_empty()).then_some(delta)
    }
}
