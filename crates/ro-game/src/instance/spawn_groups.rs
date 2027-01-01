//! An event's spawn groups in the instance (Phase 7 Task 8, [`crate::npc::AttachMode`]). An event calls these
//! in the apply of its effect (Task 6); nothing here decides when.

use std::sync::Arc;

use super::Instance;
use crate::npc::{AttachMode, AttachRefused, Leave, NpcKey, SpawnOwner};

impl Instance {
    /// Brings spawn group `code` for `owner`; its bodies come from the next tick on. Returns how many were
    /// scheduled.
    ///
    /// # Errors
    /// [`AttachRefused`], and nothing changed. [`AttachRefused::OtherChannel`] is no fault: the group's row
    /// says that this channel does without it.
    pub fn attach_spawn_group(
        &mut self,
        code: &str,
        owner: SpawnOwner,
        mode: AttachMode,
    ) -> Result<u64, AttachRefused> {
        let content = Arc::clone(&self.session.content);
        let now = self.tick_at;
        let result = self
            .spawns
            .attach_group(code, owner, mode, &content, &mut self.rng, now);
        let channel = self.def.channel;
        match &result {
            Ok(bodies) => {
                tracing::info!(group = code, ?owner, channel, bodies, "spawn group brought");
            }
            Err(AttachRefused::OtherChannel) => {
                tracing::info!(
                    group = code,
                    ?owner,
                    channel,
                    "spawn group left to its own channel"
                );
            }
            Err(refused) => {
                tracing::warn!(group = code, ?owner, channel, %refused, "spawn group not brought");
            }
        }
        result
    }

    /// Takes away every spawn group `owner` brought; what happens to the living bodies is `leave`. Bodies of
    /// other groups and of a GM stay.
    pub fn detach_spawn_owner(&mut self, owner: SpawnOwner, leave: Leave) {
        let bodies = self.spawns.detach_owner(owner, leave);
        self.remove_detached(owner, bodies);
    }

    /// Takes away the one group `code` of `owner` (the end of a stage).
    pub fn detach_spawn_group(&mut self, code: &str, owner: SpawnOwner, leave: Leave) {
        let bodies = self.spawns.detach_group(code, owner, leave);
        self.remove_detached(owner, bodies);
    }

    /// Holds the level's own groups off for `owner` while its event runs: their bodies vanish without a kill
    /// and nothing of them respawns until [`Self::release_level_groups`]. The groups of events stay.
    pub fn hold_off_level_groups(&mut self, owner: SpawnOwner) {
        let bodies = self.spawns.hold_off_level_groups(owner);
        self.remove_detached(owner, bodies);
    }

    /// Brings back the level's own groups `owner` held off, as at the instance's start; returns the bodies
    /// scheduled.
    pub fn release_level_groups(&mut self, owner: SpawnOwner) -> u64 {
        let now = self.tick_at;
        let scheduled = self.spawns.release_level_groups(owner, &mut self.rng, now);
        tracing::info!(?owner, scheduled, "level spawn groups back");
        scheduled
    }

    /// Removes the bodies without a kill: no death funnel, so no loot and no experience.
    fn remove_detached(&mut self, owner: SpawnOwner, bodies: Vec<NpcKey>) {
        let removed = bodies.len();
        for npc in bodies {
            self.despawn_npc(npc);
        }
        tracing::info!(?owner, removed, "spawn groups taken away");
    }
}
