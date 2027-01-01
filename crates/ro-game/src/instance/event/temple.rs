//! Inferno Temple in the instance (Phase 11 events WP-B, [`crate::event::temple`]): the monsters of its rooms and its
//! boss, which are `dungeonSpawner_C` points of the level and so stand only when a room calls them, come when the fight
//! begins; and a dead member comes back to life past its team's clear rooms.

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use ro_content::event::temple::TempleConfig;

use crate::instance::Instance;
use crate::teleport::town::TownPoint;

/// The entry of a temple point that stands: the level places one difficulty (`Difficulty` 0 of every
/// `dungeonSpawner_C` of `L_InfernoTemple`), and nobody chooses another (K253 (2)).
const TEMPLE_DIFFICULTY: u8 = 0;

impl Instance {
    /// Apply: the fight of a temple began (or goes on after a restart): the monsters of its rooms and its boss come.
    /// A point that stands already is left as it is, so a second call brings nothing twice.
    pub(in crate::instance) fn bring_temple(&mut self, rooms: &TempleConfig, now: Instant) {
        let Some(level) = self.zone().map(|zone| zone.level_path.clone()) else {
            return;
        };
        let content = Arc::clone(&self.session.content);
        let mut bodies: u32 = 0;
        for monster in content.dungeons.monsters(&level, TEMPLE_DIFFICULTY) {
            let point = monster.point.slot_object_name.as_str();
            if rooms.room_of(point).is_none() && point != rooms.boss_point {
                continue;
            }
            if !content.npc_stats.is_combat_ready(monster.npc) {
                tracing::warn!(
                    point = %monster.point,
                    npc_id = monster.npc.0,
                    "temple monster without combat values: left out"
                );
                continue;
            }
            bodies =
                bodies.saturating_add(self.spawns.bring_dungeon_slot(monster, &mut self.rng, now));
        }
        tracing::info!(bodies, level = %level, "the temple's monsters come");
    }

    /// Where a dead member of a temple comes back to life by the town revive: past its team's last clear room; `None` =
    /// it is in no temple here, or its team cleared no room with a point (then the town points of its side, its start).
    pub(in crate::instance) fn temple_revive_points(
        &self,
        player: &crate::player::Player,
    ) -> Option<Vec<TownPoint>> {
        self.events.runs.iter().find_map(|running| {
            let module = running.module.as_ref()?;
            let member = running.run.member(player.character)?;
            let [x, y, z] = module.revive_point(&running.run, &member.player)?;
            #[allow(
                clippy::cast_precision_loss,
                reason = "level coordinates are far below 2^24 cm"
            )]
            let center = Vec3::new(x as f32, y as f32, z as f32);
            Some(vec![TownPoint {
                center,
                radius_cm: 0.0,
            }])
        })
    }
}
