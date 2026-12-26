//! A room whose result is decided (Phase 7 Task 10): who is in it is written down once, and from then on
//! nobody comes in or back. The players inside stay until the room closes; its keeper pays meanwhile
//! ([`crate::world::event::finish`]).

use std::time::{Duration, Instant};

use ro_db::{CharacterRepo, EventRoomRunId};

use super::Whereabouts;
use crate::world::World;
use crate::world::room::RoomRoll;

impl<C: CharacterRepo + 'static> World<C> {
    /// Settles the room `run`: tells who is inside and who lost the connection less than `grace` ago. Those
    /// may come back within `grace`, to their old zone and to their reward. Whoever is still on the way in
    /// does not arrive any more. `None` = no such room is open, or it was settled or closes already.
    pub(in crate::world) fn settle_room(
        &mut self,
        run: EventRoomRunId,
        grace: Duration,
        now: Instant,
    ) -> Option<RoomRoll> {
        let instance = self
            .rooms
            .by_run(run)
            .filter(|(_, room)| room.takes_players())
            .map(|(instance, _)| instance)?;
        if let Some(room) = self.rooms.open.get_mut(&instance) {
            room.settled = true;
            room.away_limit = Some(room.away_limit.map_or(grace, |limit| limit.min(grace)));
        }
        let mut roll = RoomRoll::default();
        for character in self.rooms.members_of(instance) {
            let Some(member) = self.rooms.members.get(&character) else {
                continue;
            };
            let account = member.account;
            if self.whereabouts(character, member, now) == Whereabouts::Inside {
                roll.inside.push(character);
                continue;
            }
            let is_late = member.arrived && !self.away_too_long(member, now);
            self.withdraw(account, instance);
            if !is_late {
                self.drop_member(character);
            } else if let Some(member) = self.rooms.members.get_mut(&character) {
                // A login back into the room that was under way starts its time now.
                member.away_since.get_or_insert(now);
                roll.late.push(character);
            }
        }
        tracing::info!(
            room_run = run.0,
            inside = roll.inside.len(),
            late = roll.late.len(),
            "room settled; nobody enters it any more"
        );
        Some(roll)
    }
}
