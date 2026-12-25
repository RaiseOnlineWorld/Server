//! Interest setup and the filing of units in the interest grid: level actors, dynamic actors and
//! players are filed, refiled and unfiled as they enter, move and leave.

use super::{
    AppearSink, DisappearReason, InterestSetup, InterestSetupError, InterestState, LogSubject,
    PlayerInterest,
};
use crate::instance::observers::Observers;
use crate::instance::{Instance, InstancePlayer};
use crate::unit::{LevelActorIndex, PlayerId, UnitRef};
use glam::Vec3;

impl Instance {
    /// Turns on interest management (between ticks, like [`Instance::set_zone`], before players
    /// enter): files every player and every interest-managed level actor in a new grid. Replaces an
    /// earlier setup; visible sets start empty and every viewer not ready.
    ///
    /// # Errors
    /// [`InterestSetupError`] for a refused configuration, a zero open budget or an overflowing
    /// exit radius; interest management stays as it was.
    pub fn set_interest(&mut self, setup: InterestSetup) -> Result<(), InterestSetupError> {
        let mut state = InterestState::new(setup)?;
        for (id, placed) in &mut self.players {
            let position = placed.player.unit.position;
            state.grid.insert(UnitRef::Player(id), position);
            placed.interest = PlayerInterest {
                filed_at: Some(position),
                ..PlayerInterest::default()
            };
        }
        self.interest = Some(Box::new(state));
        self.file_level_actors();
        for (unit, _) in self.dynamic_subjects() {
            self.file_dynamic(unit);
        }
        Ok(())
    }

    /// Adds a receiver of the visibility changes (between ticks).
    pub fn add_appear_sink(&mut self, sink: Box<dyn AppearSink>) {
        self.appear_sinks.push(sink);
    }

    /// The observer index; `None` while interest management is off.
    pub fn observers(&self) -> Option<&Observers> {
        self.interest.as_deref().map(|i| &i.observers)
    }

    /// Files the interest-managed level actors (after [`Instance::set_zone`] or
    /// [`Instance::set_interest`], whichever comes last).
    /// The interest-managed ones are no longer opened at the join (Phase 2 Task 19): their channels
    /// open and close by interest.
    pub(crate) fn file_level_actors(&mut self) {
        let (Some(interest), Some(zone)) = (self.interest.as_deref_mut(), self.zone.as_deref_mut())
        else {
            return;
        };
        for (index, class, position) in zone.placed_level_actors() {
            if interest.level_radius(class).is_some() {
                interest.grid.insert(UnitRef::Level(index), position);
            }
        }
        zone.level_actors.set_interest_managed(|_, actor| {
            actor.position.is_some() && interest.level_radius(actor.class.name).is_some()
        });
    }

    /// Removes the level actors of the current zone from the grid (before [`Instance::set_zone`]
    /// replaces the zone), so a second setup does not file them twice.
    pub(crate) fn unfile_level_actors(&mut self) {
        let (Some(interest), Some(zone)) = (self.interest.as_deref_mut(), self.zone.as_deref())
        else {
            return;
        };
        for (index, _, position) in zone.placed_level_actors() {
            interest.grid.remove(UnitRef::Level(index), position);
        }
    }

    /// Apply phase: the player `id` moved to `to`; refiles it in the grid.
    pub(crate) fn refile_player(&mut self, id: PlayerId, to: Vec3) {
        let (Some(interest), Some(placed)) =
            (self.interest.as_deref_mut(), self.players.get_mut(id))
        else {
            return;
        };
        match placed.interest.filed_at {
            Some(from) => interest.grid.relocate(UnitRef::Player(id), from, to),
            None => interest.grid.insert(UnitRef::Player(id), to),
        }
        placed.interest.filed_at = Some(to);
    }

    /// Apply phase: the placed actor `index` moved (a gathering node that came back, Phase 5 Task 15b).
    pub(in crate::instance) fn refile_level_actor(
        &mut self,
        index: LevelActorIndex,
        from: Vec3,
        to: Vec3,
    ) {
        let is_filed = self
            .zone
            .as_deref()
            .and_then(|zone| zone.level_actors.get(index.get()))
            .is_some_and(|actor| actor.interest_managed);
        if is_filed && let Some(interest) = self.interest.as_deref_mut() {
            interest.grid.relocate(UnitRef::Level(index), from, to);
        }
    }

    /// Apply phase: files the dynamic actor `unit` where it stands, or refiles it from where it was
    /// filed (its spawn, a move, its respawn at a new placement; Task 20). Nothing for a unit that is
    /// no dynamic actor or no longer exists.
    pub(crate) fn refile_dynamic(&mut self, unit: UnitRef) {
        let Some((_, to)) = self.dynamic_placement(unit) else {
            return;
        };
        let Some(interest) = self.interest.as_deref_mut() else {
            return;
        };
        match interest.dynamic_filed.insert(unit, to) {
            Some(from) => interest.grid.relocate(unit, from, to),
            None => interest.grid.insert(unit, to),
        }
    }

    /// Apply phase: files the dynamic actor `unit` that just spawned ([`Self::refile_dynamic`]).
    pub(crate) fn file_dynamic(&mut self, unit: UnitRef) {
        self.refile_dynamic(unit);
    }

    /// Apply phase: the dynamic actor `unit`, about to be removed from the instance, leaves the grid
    /// and disappears for every observer in this tick ([`DisappearReason::Removed`]); viewers still
    /// waiting to see it forget it. Call it before the actor is removed, so its line can name it.
    pub(crate) fn unfile_dynamic(&mut self, unit: UnitRef) {
        let target = self.log_subject(unit);
        let Some(interest) = self.interest.as_deref_mut() else {
            return;
        };
        if let Some(filed) = interest.dynamic_filed.remove(&unit) {
            interest.grid.remove(unit, filed);
        }
        for viewer in interest.observers.take(unit) {
            if let Some(placed) = self.players.get_mut(viewer) {
                placed.interest.visible.remove(unit);
                placed.interest.outside.retain(|(s, _)| *s != unit);
                target.log_disappear(&placed.player, DisappearReason::Removed);
            }
            interest.record_disappear(viewer, unit, DisappearReason::Removed);
        }
        for placed in self.players.values_mut() {
            placed.interest.pending.retain(|s| *s != unit);
        }
    }

    /// Apply phase: files a player that just entered.
    pub(crate) fn file_player(&mut self, id: PlayerId) {
        let (Some(interest), Some(placed)) =
            (self.interest.as_deref_mut(), self.players.get_mut(id))
        else {
            return;
        };
        let position = placed.player.unit.position;
        interest.grid.insert(UnitRef::Player(id), position);
        placed.interest.filed_at = Some(position);
    }

    /// Apply phase: the player `id`, just removed with its interest state `left`, leaves the grid,
    /// disappears for every observer ([`DisappearReason::Left`]) and stops observing.
    pub(crate) fn unfile_player(&mut self, id: PlayerId, left: &InstancePlayer) {
        let Some(interest) = self.interest.as_deref_mut() else {
            return;
        };
        let subject = UnitRef::Player(id);
        // It is no longer in `players`: its line names it from what left.
        let target = LogSubject {
            kind: "player",
            id: Some(left.player.character.0),
            position: Some(left.player.unit.position),
        };
        let left = &left.interest;
        if let Some(filed) = left.filed_at {
            interest.grid.remove(subject, filed);
        }
        for viewer in interest.observers.take(subject) {
            if let Some(placed) = self.players.get_mut(viewer) {
                placed.interest.visible.remove(subject);
                placed.interest.outside.retain(|(s, _)| *s != subject);
                target.log_disappear(&placed.player, DisappearReason::Left);
            }
            interest.record_disappear(viewer, subject, DisappearReason::Left);
        }
        // Viewers that were still waiting to see it, observers or not.
        for placed in self.players.values_mut() {
            placed.interest.pending.retain(|s| *s != subject);
        }
        for seen in left.visible.iter() {
            interest.observers.remove(seen, id);
        }
        interest.changes.retain(|c| c.viewer() != id);
    }
}
