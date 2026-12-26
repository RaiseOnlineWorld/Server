//! The anger gauge of a player (plan Phase 7 Task 20; `docs/phase-7/re-duel.md`, last section).
//!
//! It rises one step each time a player kills its owner in a player kill zone, up to [`MAXIMUM`], and the
//! owner's client is told (`ClinetUpdateAngerGauge`, one plain byte). It lives with the entry into an
//! instance, in memory only: a zone or channel change, a room and a relog start at 0 by themselves, so
//! nothing of an event walks out with the player, and nothing is saved (K171).
//!
//! `guessed (HDKO)`: the rule and the 5 ("5 deaths in a PVP zone to fill your gauge"). **A revive keeps
//! the gauge:** a gauge that fills by deaths and empties at every revive could never pass 1. **Nothing
//! spends it:** the skill that does so in HDKO is an effect of type 3 with `DirectType` 18, and no row of
//! this client's skill tables has that value.

use ro_content::ZoneDefinition;
use ro_protocol::rpcs::modular_player_character_c as pawn;

/// The full gauge (`guessed (HDKO)`); the client's byte would take 255.
pub const MAXIMUM: u8 = 5;

/// The gauge, 0 to [`MAXIMUM`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AngerGauge(u8);

impl AngerGauge {
    /// The steps it holds.
    pub fn steps(self) -> u8 {
        self.0
    }

    /// One step more; whether it changed (a full gauge does not).
    pub fn rise(&mut self) -> bool {
        let next = self.0.saturating_add(1).min(MAXIMUM);
        let changed = next != self.0;
        self.0 = next;
        changed
    }

    /// `ClinetUpdateAngerGauge(byAngerGauge)`.
    pub fn record(self) -> pawn::ClinetUpdateAngerGaugeParams {
        pawn::ClinetUpdateAngerGaugeParams {
            by_anger_gauge: Some(self.0),
        }
    }
}

/// Whether a death by a player in `zone` feeds the gauge: a player kill zone or a war zone (`guessed`:
/// HDKO's `isInPKZone`; Dorion, where the nations may fight too, is neither).
pub fn feeds(zone: &ZoneDefinition) -> bool {
    zone.is_player_kill_zone || zone.is_player_kill_event_zone || zone.is_war_zone
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn gauge_stops_at_the_maximum() {
        let mut gauge = AngerGauge::default();
        assert_eq!(gauge.steps(), 0);
        for step in 1..=MAXIMUM {
            assert!(gauge.rise());
            assert_eq!(gauge.steps(), step);
        }
        assert!(!gauge.rise(), "a full gauge does not change");
        assert_eq!(gauge.steps(), 5);
        assert_eq!(gauge.record().by_anger_gauge, Some(5));
    }
}
