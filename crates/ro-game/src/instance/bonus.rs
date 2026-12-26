//! The bonus events in an instance (Phase 7 Task 24, [`crate::event::bonus`]): World's list, the rates on
//! the players and the lines their clients get.

use std::time::Instant;

use super::Instance;
use crate::event::bonus::BonusUpdate;
use crate::zone::udp_join::UdpSession;

impl Instance {
    /// Apply of [`crate::effect::Effect::Bonuses`]: World's list, unless a newer one is here already.
    pub(super) fn set_bonuses(&mut self, update: BonusUpdate) {
        if update.generation > self.bonuses.generation {
            tracing::info!(
                generation = update.generation,
                running = update.running.len(),
                "bonus events changed"
            );
            self.bonuses = update;
        }
    }

    /// First step of the apply phase: writes the rates of this moment on every player, so everything the
    /// tick gives counts with them, and tells the players in the world what changed for them. A player that
    /// just entered was told nothing yet, so it hears of a bonus that runs already.
    pub(super) fn refresh_area_rates(&mut self, now: Instant) {
        let place = (self.def.zone, self.def.channel);
        let rates = self.bonuses.rates(place, now);
        let mut due = Vec::new();
        for (id, placed) in &mut self.players {
            placed.player.area_rates = rates;
            let in_world = placed
                .conn
                .as_ref()
                .and_then(|conn| conn.udp.as_deref())
                .is_some_and(UdpSession::reaches_social_component);
            if in_world && placed.told_rates != rates {
                due.push((id, placed.told_rates));
                placed.told_rates = rates;
            }
        }
        for (id, told) in due {
            for line in self.bonuses.lines(place, now, told, rates) {
                self.service_line(id, &line, true);
            }
        }
    }
}
