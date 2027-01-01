//! The monster slots of a Sevenfold instance held by both nations (WP-5.7, F 22130; the slot's area after RE A7,
//! [`crate::event::sevenfold::slot`]). Once a tick, as the first step of apply, the instance counts the living players of each
//! nation inside the area of every field slot whose monster stands; a monster whose slot both nations held for longer
//! than `EventSevenfoldContestMs` takes no damage ([`Instance::protected_by_its_slot`], asked by the damage guard)
//! until one nation has nobody left there. Only the instances of the level the Sevenfold event names count; the
//! others keep an empty watch.

use std::time::{Duration, Instant};

use glam::Vec3;
use ro_content::event::definition::EventModuleKind;
use ro_content::{EventSettingKey, Nation, SpawnPointId, SpawnerClass};

use crate::event::sevenfold::slot::SlotArea;
use crate::instance::Instance;
use crate::npc::{NpcKey, NpcLife};
use crate::unit::Life;

/// What the Sevenfold slots of an instance look like at the start of a tick's apply (R-ARCH-2: planned from the state,
/// written in apply).
#[derive(Debug, Clone)]
pub(in crate::instance) struct SlotPlan {
    /// The field slots whose monster stands, with their areas.
    standing: Vec<(SpawnPointId, SlotArea)>,
    /// Every living player's place and nation.
    living: Vec<(Vec3, Nation)>,
    /// `EventSevenfoldContestMs`.
    contest: Duration,
}

impl Instance {
    /// Whether this instance runs the level of a Sevenfold event (`event_definition.level_path` of module
    /// `sevenfold`).
    fn runs_sevenfold(&self) -> bool {
        let Some(level) = self.player_level() else {
            return false;
        };
        self.session.content.events.definitions().any(|definition| {
            definition.module == EventModuleKind::Sevenfold
                && definition.level_path.as_deref() == Some(level)
        })
    }

    /// The plan of the Sevenfold slots, read from the state before this tick's effects (module
    /// documentation); `None` = nothing to watch: this instance runs no Sevenfold level, or not both nations have a
    /// living player here, so no slot is held by both and every slot would start anew (the empty watch is the same;
    /// review r2-tick-3: the channels of the level run every tick, mostly empty).
    pub(in crate::instance) fn plan_sevenfold_slots(&self) -> Option<SlotPlan> {
        if !self.runs_sevenfold() {
            return None;
        }
        let living: Vec<(Vec3, Nation)> = self
            .players
            .values()
            .map(|placed| &placed.player)
            .filter(|player| matches!(player.unit.life, Life::Alive))
            .map(|player| (player.unit.position, player.nation))
            .collect();
        let has = |nation: Nation| living.iter().any(|(_, of)| *of == nation);
        if !(has(Nation::Karus) && has(Nation::Elmorad)) {
            return None;
        }
        let contest = self
            .session
            .content
            .event_settings
            .duration(EventSettingKey::EventSevenfoldContestMs);
        let standing: Vec<_> = self
            .npcs
            .iter()
            .filter(|(_, npc)| npc.life == NpcLife::Alive)
            .filter_map(|(_, npc)| self.spawns.point_of(&npc.spawn.point))
            .filter(|point| point.class == SpawnerClass::FieldSlot)
            .map(|point| {
                let area = SlotArea {
                    center_cm: point.placement.location_cm,
                    radius_cm: point.radius_cm,
                };
                (point.id.clone(), area)
            })
            .collect();
        Some(SlotPlan {
            standing,
            living,
            contest,
        })
    }

    /// Apply phase, its first step: writes `plan` ([`Self::plan_sevenfold_slots`]) at `now` on the watch; without a plan
    /// the watch is empty.
    pub(in crate::instance) fn apply_sevenfold_slots(
        &mut self,
        plan: Option<SlotPlan>,
        now: Instant,
    ) {
        let Some(SlotPlan {
            standing,
            living,
            contest,
        }) = plan
        else {
            self.sevenfold_slots.clear();
            return;
        };
        self.sevenfold_slots
            .observe(standing, &living, now, contest);
    }

    /// Whether the NPC `npc` takes no damage because both nations hold its Sevenfold slot.
    pub(in crate::instance) fn protected_by_its_slot(&self, npc: NpcKey) -> bool {
        self.npcs
            .get(npc)
            .is_some_and(|body| self.sevenfold_slots.protects(&body.spawn.point))
    }
}
