//! The apply side of the spawn manager (plan Phase 3 Task 18): the apply of an NPC effect claims
//! its due wake, schedules what follows a death once, and retries a boss whose upper-channel roll
//! failed. Every function here runs in the apply phase (R-ARCH-2) and draws from the instance's
//! seeded RNG (R-ARCH-8).

use std::time::Instant;

use ro_content::{Placement, SpawnEntryDef, SpawnPointId};

use super::boss;
use super::placement;
use super::queue::{Body, SpawnClaim, Wake};
use super::respawn::{self, after};
use super::{NpcKey, SpawnManager};
use crate::instance::ActorIdsExhausted;
use crate::unit::ActorId;

impl SpawnManager {
    /// Start of an apply phase: the wakes scheduled from now on are not claimable in this apply
    /// ([`WakeQueue::begin_apply`]).
    pub(crate) fn begin_apply(&mut self) {
        self.queue.begin_apply();
    }

    /// Claims the first due spawn of the slot (`point`, `entry`) for [`Effect::SpawnNpc`].
    pub(crate) fn claim_spawn(
        &mut self,
        point: &SpawnPointId,
        entry: u16,
        now: Instant,
    ) -> Option<SpawnClaim> {
        let index = *self.by_id.get(point)?;
        match self.queue.claim(now, |wake| {
            matches!(wake, Wake::Spawn { body, .. } if body.point == index && body.entry == entry)
        })? {
            Wake::Spawn { body, rolls, .. } => Some(SpawnClaim { body, rolls }),
            _ => None,
        }
    }

    /// Claims the due corpse end of `npc` and returns when its respawn is due.
    pub(crate) fn claim_corpse_end(&mut self, npc: NpcKey, now: Instant) -> Option<Instant> {
        match self.queue.claim(
            now,
            |wake| matches!(wake, Wake::CorpseEnd { npc: n, .. } if *n == npc),
        )? {
            Wake::CorpseEnd { respawn_at, .. } => Some(respawn_at),
            _ => None,
        }
    }

    /// Claims the due respawn of `npc`.
    pub(crate) fn claim_respawn(&mut self, npc: NpcKey, now: Instant) -> bool {
        self.queue
            .claim(
                now,
                |wake| matches!(wake, Wake::Respawn { npc: n, .. } if *n == npc),
            )
            .is_some()
    }

    /// Takes back the corpse end and the respawn of the body `npc` and draws a placement at its spawn point, for a body
    /// that comes back now (the castle war's gates when the crystal falls, K390 (3)); `None` for a body without a spawn
    /// point.
    pub(crate) fn bring_back(
        &mut self,
        npc: NpcKey,
        rng: &mut impl rand::Rng,
    ) -> Option<Placement> {
        let body = *self.bodies.get(npc)?;
        let point = self.points.get(body.point)?;
        let placement = placement::draw(point, rng);
        self.queue.forget(npc);
        Some(placement)
    }

    /// Forgets `npc`: its bookkeeping and every wake that names it.
    pub(crate) fn forget(&mut self, npc: NpcKey) {
        self.bodies.remove(npc);
        self.gm_bodies.remove(npc);
        self.queue.forget(npc);
    }

    /// Records a body a GM spawned as `npc` (Phase 3 Task 32): it has no spawn point, never
    /// respawns and is removed `corpse_ms` after its death ([`Self::schedule_after_death`]).
    pub(crate) fn register_gm(&mut self, npc: NpcKey, corpse_ms: u32) {
        self.gm_bodies.insert(npc, corpse_ms);
    }

    /// The next actor id of a spawned NPC.
    pub(crate) fn allocate_actor_id(&mut self) -> Result<ActorId, ActorIdsExhausted> {
        self.actor_ids.allocate()
    }

    /// Records the bookkeeping of a body just spawned as `npc`.
    pub(crate) fn register(&mut self, npc: NpcKey, body: Body) {
        self.bodies.insert(npc, body);
    }

    /// Whether `npc` is a boss that waits between its spawns (it rolls on the upper channels).
    pub(crate) fn is_waiting_boss(&self, npc: NpcKey) -> bool {
        self.boss_respawn_ms(npc).is_some()
    }

    /// Whether a boss due now spawns on this channel (`npc::boss::passes_channel_roll`).
    pub(crate) fn passes_channel_roll(&self, rng: &mut impl rand::Rng) -> bool {
        self.settings.as_ref().is_none_or(|settings| {
            boss::passes_channel_roll(self.channel, self.global_main_zone, settings, rng)
        })
    }

    /// A boss's first spawn failed its roll: it waits another full delay from `now`.
    pub(crate) fn retry_spawn(&mut self, body: Body, now: Instant, rng: &mut impl rand::Rng) {
        let Some(wait) = self.boss_wait_ms(body, rng) else {
            return;
        };
        let Some(point) = self.points.get(body.point) else {
            return;
        };
        let placement = placement::draw(point, rng);
        self.queue.push(
            after(now, wait),
            Wake::Spawn {
                body,
                rolls: true,
                placement,
            },
        );
    }

    /// A boss's respawn failed its roll: it waits another full delay from `now`; returns when.
    pub(crate) fn retry_respawn(
        &mut self,
        npc: NpcKey,
        now: Instant,
        rng: &mut impl rand::Rng,
    ) -> Option<Instant> {
        let body = *self.bodies.get(npc)?;
        let wait = self.boss_wait_ms(body, rng)?;
        let placement = placement::draw(self.points.get(body.point)?, rng);
        let at = after(now, wait);
        self.queue.push(at, Wake::Respawn { npc, placement });
        Some(at)
    }

    /// One boss wait of `body` ([`boss::wait_ms`]); `None` for a body that is no waiting boss.
    fn boss_wait_ms(&self, body: Body, rng: &mut impl rand::Rng) -> Option<u32> {
        let respawn_time = body.boss_respawn_ms?;
        let entry = self.entry(body)?;
        Some(boss::wait_ms(respawn_time, entry, rng))
    }

    fn entry(&self, body: Body) -> Option<&SpawnEntryDef> {
        self.points
            .get(body.point)?
            .entries
            .get(usize::from(body.entry))
    }

    /// The death of `npc` at `now` (apply): stamps its corpse end and, for a body that respawns, its
    /// respawn with a new placement, once ([`respawn`]); a body that never respawns is removed after
    /// its corpse time, like a body whose group an event took away (`npc::attach`). Returns when the
    /// corpse time ends; `None` for an NPC the manager does not know.
    pub(crate) fn schedule_after_death(
        &mut self,
        npc: NpcKey,
        now: Instant,
        rng: &mut impl rand::Rng,
    ) -> Option<Instant> {
        if let Some(corpse_ms) = self.gm_bodies.get(npc).copied() {
            // A GM's body never respawns: it is removed after its corpse time.
            let corpse_until = after(now, corpse_ms);
            self.queue.push(corpse_until, Wake::Despawn { npc });
            return Some(corpse_until);
        }
        let body = *self.bodies.get(npc)?;
        let point = self.points.get(body.point)?;
        let entry = *self.entry(body)?;
        let corpse_until = after(now, entry.corpse_ms);
        let group = point.group.code.clone();
        if let Some(respawn_at) = self.next_in_window(&group, body.point, corpse_until, rng) {
            let placement = placement::draw(self.points.get(body.point)?, rng);
            self.queue
                .push(corpse_until, Wake::CorpseEnd { npc, respawn_at });
            self.queue
                .push(respawn_at, Wake::Respawn { npc, placement });
            return Some(corpse_until);
        }
        let point = self.points.get(body.point)?;
        if !respawn::respawns(point) || !self.group_respawns(&point.group.code) {
            self.queue.push(corpse_until, Wake::Despawn { npc });
            return Some(corpse_until);
        }
        let delay = match body.boss_respawn_ms {
            Some(respawn_time) => boss::wait_ms(respawn_time, &entry, rng),
            None => respawn::field_delay_ms(&entry, rng),
        };
        let respawn_at = after(corpse_until, delay);
        let placement = placement::draw(point, rng);
        self.queue
            .push(corpse_until, Wake::CorpseEnd { npc, respawn_at });
        self.queue
            .push(respawn_at, Wake::Respawn { npc, placement });
        Some(corpse_until)
    }
}
