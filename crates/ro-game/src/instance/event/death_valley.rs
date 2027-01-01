//! Death Valley's Deathmatch mode in the instance (official guide F 20151, K410 (16)): the death match as a mode of
//! the open zone its event is attached to, started by an operator (no fixed hour).
//!
//! - **The start.** The zone's own monsters go (`npc::attach`, held off until the end), and every player that is
//!   here already is sent out to its nation's town (`guessed`: its own character is saved as at any departure; it may
//!   come back through the gate).
//! - **Who enters** while the mode runs plays a prepared character: its stay is detached from the stored character at
//!   the entry ([`crate::player::Player::detach`]), and once its client stands in the zone it lies dead, so the
//!   respawn window offers the Deathmatch menu (`sendDeathMatchReset`, any class: the room's character set of
//!   `character_level`). Without a character it casts nothing and is nobody's target; with one it fights by the
//!   zone's rules, and its kills pay battle points that go back to the stored character with the stay's final write.
//!   Premium effects are off for the prepared character (F 20151).
//! - **What is closed** comes with the detached stay: every item transaction but a move in the own bag (bank, trade,
//!   the AH inbox, deleting, buying, dismantling, a quest's reward, gathering), and the point resets are refused.
//!   Quests cannot be taken or advanced for good either: nothing of the stay is written (a difference from F 20151,
//!   registered).
//! - **The end.** Every player of the stay is sent out (its points and its destination are written with its departure,
//!   so the login at the destination is admitted), and the zone's monsters come back as at the instance's start.

use super::super::Instance;
use super::super::item_expiry::can_be_told;
use super::{Events, Running, owner_of};
use crate::event::run::{RunKey, is_open_zone};
use crate::unit::PlayerId;

impl Instance {
    /// The mode begins in this instance: the monsters go and whoever is here is sent out.
    pub(super) fn open_zone_begins(&mut self, key: RunKey) {
        self.hold_off_level_groups(owner_of(key));
        let here: Vec<PlayerId> = self.players.keys().collect();
        tracing::info!(
            ?key,
            players = here.len(),
            "death valley mode begins: the zone is cleared"
        );
        for id in here {
            self.put_out(id);
        }
    }

    /// The entries of this pass into a mode: each stay is detached at once; the players whose client stands in the
    /// zone now are returned, to lie dead at the end of the pass ([`Self::lie_down`]) and choose their character.
    pub(super) fn open_zone_entries(&mut self, events: &mut Events) -> Vec<PlayerId> {
        let mut lying_down = Vec::new();
        for running in &mut events.runs {
            if !is_open_zone(&running.run.setup().config) {
                continue;
            }
            let waiting: Vec<_> = running.unshown.iter().copied().collect();
            for character in waiting {
                let Some(id) = self.by_character.get(&character).copied() else {
                    running.unshown.remove(&character);
                    continue;
                };
                let Some(placed) = self.players.get_mut(id) else {
                    continue;
                };
                if !placed.player.is_detached() {
                    placed.player.detach();
                    tracing::info!(
                        character_id = character.0,
                        "enters death valley mode: the stay is detached"
                    );
                }
                if !can_be_told(placed) {
                    continue;
                }
                running.unshown.remove(&character);
                if !placed.player.is_dead() {
                    lying_down.push(id);
                }
            }
        }
        lying_down
    }

    /// The first spawn of a mode lies dead (F 20151), so the respawn window offers the Deathmatch menu. Once the runs
    /// are back in the instance: such a death costs what the mode's deaths cost (nothing but the battle points).
    pub(super) fn lie_down(&mut self, players: Vec<PlayerId>) {
        for id in players {
            self.kill_player(id, None);
        }
    }

    /// The mode ends in this instance: every player of the stay goes, and the monsters come back.
    pub(super) fn open_zone_ends(&mut self, running: &Running) {
        let key = running.run.setup().key;
        let staying: Vec<PlayerId> = self
            .players
            .iter()
            .filter(|(_, placed)| placed.player.is_detached())
            .map(|(id, _)| id)
            .collect();
        tracing::info!(?key, players = staying.len(), "death valley mode ends");
        for id in staying {
            self.put_out(id);
        }
        self.release_level_groups(owner_of(key));
    }
}
