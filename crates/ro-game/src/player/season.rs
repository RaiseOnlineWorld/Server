//! The season of the battle points on a player (Phase 7 Task 25, [`crate::world::ranking`]): the points of the
//! month belong to one season, and those of an earlier one are gone.

use super::Player;
use crate::world::ranking::RankingPeriodId;
use crate::world::ranking::board::after_reset;
use crate::world::ranking::message::SeasonReset;

impl Player {
    /// The season `open` runs where the player is. Points of an earlier season are gone; points without a
    /// season are the open one's.
    pub fn open_season(&mut self, open: RankingPeriodId) {
        if self.loyalty_period.is_some_and(|period| period < open) {
            self.loyalty_monthly = 0;
            self.month_is_written_off();
        }
        self.loyalty_period = self.loyalty_period.max(Some(open));
    }

    /// A season ended while the player is in the game: what it won since the board last heard of it belongs to
    /// the new one.
    pub fn reset_season(&mut self, reset: &SeasonReset) {
        if self.loyalty_period == Some(reset.closed) {
            let held = reset.held.get(&self.character).copied().unwrap_or(0);
            self.loyalty_monthly = after_reset(self.loyalty_monthly, held);
            self.month_is_written_off();
            self.loyalty_period = Some(reset.open);
        } else {
            self.open_season(reset.open);
        }
    }
}
