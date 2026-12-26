//! The kills for the hunting race in the instance (Phase 7 Task 31, [`crate::event::collection_race::hunt`]): counted
//! where the experience of a kill is given, reported to the event service once a tick.

use jiff::Timestamp;
use ro_content::NpcStat;
use ro_util::CharacterId;

use super::super::Instance;
use crate::event::collection_race::hunt::{HuntRules, Prey, shares};
use crate::event::message::EventReport;
use crate::moderation::punishment::Forbidden;
use crate::npc::NpcKey;
use crate::unit::PlayerId;

/// What the instance knows of the race.
#[derive(Debug, Default)]
pub(super) struct Hunt {
    /// `None` = no race runs.
    pub(super) rules: Option<HuntRules>,
    /// What the kills of this tick are worth.
    points: Vec<(CharacterId, u32)>,
}

impl Instance {
    /// The dead monster `npc`, for whose kill the players `eligible` would get experience.
    pub(in crate::instance) fn hunt_credit(
        &mut self,
        npc: NpcKey,
        stat: &NpcStat,
        eligible: &[PlayerId],
    ) {
        let Some(rules) = self.events.hunt.rules else {
            return;
        };
        let Some(level) = stat.level.map(|level| level.value) else {
            return;
        };
        let prey = Prey {
            level,
            is_wild: self.is_wild(npc),
        };
        let hunters: Vec<PlayerId> = eligible
            .iter()
            .copied()
            .filter(|id| {
                // A monster of a room is no wild one, whoever placed it.
                self.players.get(*id).is_some_and(|placed| {
                    placed.player.room.is_none() && rules.counts(placed.player.level, true, prey)
                })
            })
            .collect();
        let each = shares(hunters.len());
        // Who may get no gift of an event takes its part of the kill all the same: nobody else gets more.
        let points: Vec<(CharacterId, u32)> = hunters
            .into_iter()
            .filter(|id| !self.forbids(*id, Forbidden::EventGift))
            .filter_map(|id| Some((self.players.get(id)?.character(), each)))
            .collect();
        self.events.hunt.points.extend(points);
    }

    /// Whether the monster came from a spawn point of the level itself: not called, not brought by an event or a
    /// room.
    fn is_wild(&self, npc: NpcKey) -> bool {
        self.npcs
            .get(npc)
            .and_then(|body| self.spawns.point_of(&body.spawn.point))
            .is_some_and(|point| self.spawns.group_owner(&point.group.code).is_none())
    }

    /// Apply phase, once a tick: what was counted goes to the event service.
    pub(super) fn report_hunt(&mut self) {
        if self.events.hunt.points.is_empty() {
            return;
        }
        let points = std::mem::take(&mut self.events.hunt.points);
        let at = Timestamp::from_millisecond(self.clock.unix_millis());
        if let (Some(service), Ok(at)) = (&self.events.service, at) {
            service.send(EventReport::Hunted { points, at });
        }
    }
}
