//! The members' worn durations on the other members' frames (`crate::party::durations`): part of the party
//! pass at the end of apply (`instance::party`).

use ro_util::CharacterId;

use super::super::Instance;
use crate::party::durations::{self, WornDurations};

impl Instance {
    /// Tells the members here what changed in the worn durations of each member here, at most once per
    /// [`durations::INTERVAL`] per member (`guessed`); a change within it waits for the next pass after it.
    pub(super) fn report_durations(&mut self) {
        let now = self.tick_at;
        let members: Vec<CharacterId> = self.parties.members.keys().copied().collect();
        for character in members {
            let Some(worn) = self
                .player_id(character)
                .and_then(|id| self.players.get(id))
                .map(|placed| WornDurations::of(&placed.player.inventory))
            else {
                continue;
            };
            let Some(membership) = self.parties.members.get_mut(&character) else {
                continue;
            };
            let due = membership
                .worn_sent_at
                .is_none_or(|at| now.saturating_duration_since(at) >= durations::INTERVAL);
            if membership.worn == worn || !due {
                continue;
            }
            let records = membership.worn.changes(&worn, membership.told.player_id);
            membership.worn = worn;
            membership.worn_sent_at = Some(now);
            let party = membership.party;
            self.tell_party(character, party, &records);
        }
    }
}
