//! The monsters of a dungeon (Phase 7 Task 11a; `dungeonSpawner_C`, verified from its Blueprint,
//! `docs/data/event-spawn-model.md` section 1.2): the entry at the position of the room's difficulty, all of
//! them at the start, none of them twice. The slot of the final boss waits until the run calls it
//! ([`crate::event::dungeon::run`]).
//!
//! Every function runs in the apply phase (R-ARCH-2); the bodies come with the next tick.

use std::time::Instant;

use ro_content::event::dungeon::DungeonMonster;
use ro_content::{SpawnEntryDef, SpawnGroupRef, SpawnPointDef, SpawnPointId, SpawnerClass};

use super::queue::{Body, Wake};
use super::{NpcKey, SpawnManager, placement};

impl SpawnManager {
    /// Schedules the bodies of one slot for `now`; returns how many. 0 = the manager was not populated, or
    /// the slot is there already.
    pub(crate) fn bring_dungeon_slot(
        &mut self,
        monster: &DungeonMonster,
        rng: &mut impl rand::Rng,
        now: Instant,
    ) -> u32 {
        if self.settings.is_none() || self.by_id.contains_key(&monster.point) {
            return 0;
        }
        let def = SpawnPointDef {
            id: monster.point.clone(),
            class: SpawnerClass::Dungeon,
            group: SpawnGroupRef {
                code: String::new(),
                is_enabled: true,
                is_level_group: true,
            },
            placement: monster.placement,
            radius_cm: monster.radius_cm,
            is_enabled: true,
            // Its bodies never come back (`npc::respawn`).
            is_map_npc: false,
            is_dungeon: true,
            entries: vec![SpawnEntryDef {
                npc: monster.npc,
                count: monster.count,
                respawn_min_ms: 0,
                respawn_max_ms: 0,
                corpse_ms: monster.corpse_ms,
            }],
            untimed_entries: Vec::new(),
            locations: Vec::new(),
        };
        let point = self.points.len();
        for _ in 0..monster.count {
            let placement = placement::draw(&def, rng);
            self.queue.push(
                now,
                Wake::Spawn {
                    body: Body {
                        point,
                        entry: 0,
                        boss_respawn_ms: None,
                    },
                    rolls: false,
                    placement,
                },
            );
        }
        self.by_id.insert(def.id.clone(), point);
        self.points.push(def);
        u32::from(monster.count)
    }

    /// The spawn point of a body; `None` for one a GM spawned.
    pub(crate) fn point_of_body(&self, npc: NpcKey) -> Option<&SpawnPointId> {
        let body = self.bodies.get(npc)?;
        self.points.get(body.point).map(|point| &point.id)
    }
}
