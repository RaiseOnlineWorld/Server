//! The monster AI inside the instance (plan Phase 3 Task 21): the compute pass ([`crate::ai::tick`])
//! with its metrics, the apply of the AI effects and the struck hook of the damage apply.
//!
//! Every function here but the compute pass changes state, so it runs in the apply phase only
//! (R-ARCH-2); [`Instance::on_npc_struck`] is the exception the tests use between ticks until Task
//! 24's damage apply calls it. Every change the AI makes to an NPC's position, facing or velocity
//! goes through Task 20's movement hook `Instance::move_npc` (the canonical unit, the interest grid,
//! and the movement broadcast that follows from the unit).

use std::collections::BTreeSet;
use std::time::{Duration, Instant};

use glam::Vec3;
use ro_util::NpcId;

use super::Instance;
use crate::ai::{self, AiMemory, AiSettings, AiState, AiTickStats};
use crate::effect::Effect;
use crate::nav::steer::Steer;
use crate::npc::NpcKey;
use crate::unit::UnitRef;

impl Instance {
    /// Compute: the AI pass at `now`, its effects to `out`. Its counts are returned for the tick to
    /// record after apply, so a compute run outside a tick counts nothing.
    pub(super) fn compute_ai(&self, now: Instant, out: &mut Vec<Effect>) -> AiTickStats {
        ai::tick(&self.view(), now, out)
    }

    /// Boot report (Task 21 review m-4, n-5): a monster the level spawns (its stat row is combat
    /// ready, `NpcStat::is_combat_ready`) whose stat row has no `attack_delay` stands in `Attack` and
    /// never swings (no silent default), so each such template is logged once when the instance
    /// populates its NPCs. A row that is not combat ready never spawns and is not reported.
    pub(super) fn report_monsters_without_attack_delay(&self) {
        let stats = &self.session.content.npc_stats;
        let missing: BTreeSet<NpcId> = self
            .spawns
            .templates()
            .filter(|npc| {
                stats
                    .get(*npc)
                    .is_some_and(|s| s.is_combat_ready() && s.attack_delay.is_none())
            })
            .collect();
        for npc in missing {
            tracing::warn!(
                npc_id = npc.0,
                "spawnable monster without npc_stat.attack_delay: it never swings"
            );
        }
    }

    /// The struck interrupt of the NPC `npc` ([`ai::on_struck`]): `by` hit it for `amount` damage
    /// (0 for a miss) at `now`. Apply phase only: Task 24's damage apply calls it for every hit on an
    /// NPC (damage only, never healing); the tests call it between ticks until then.
    pub fn on_npc_struck(&mut self, npc: NpcKey, by: UnitRef, amount: i32, now: Instant) {
        if let Some(npc) = self.npcs.get_mut(npc) {
            ai::on_struck(npc, by, amount, now);
        }
    }

    /// Apply of [`Effect::NpcMove`]: one step toward `to` at `speed_cm_s` for the time since the
    /// body's last step, at most one think interval (a body that stood still while its instance had
    /// no players does not jump), never past the goal ([`ai::advance`]), on the ground under it
    /// (Phase 4 Task 4b: wander, chase, flee and the walk home all step here). Where the level's
    /// navmesh blocks the straight walk the step goes to the next corner of the body's way instead,
    /// never past it, or the body stands while its search waits for the next tick's budget (Phase 8
    /// Task 18, [`crate::nav::steer`]).
    pub(super) fn apply_npc_move(&mut self, key: NpcKey, to: Vec3, speed_cm_s: u32) {
        let now = self.tick_at;
        let max_step = AiSettings::from_mechanics(&self.session.content.mechanics).scan_interval;
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if !npc.is_alive() {
            return;
        }
        // A stunned or frozen body does not move (Task 28: the freeze slot); it does not jump later.
        if npc.unit.is_frozen(now) {
            npc.memory.stepped_at = Some(now);
            return;
        }
        let speed_cm_s = ai::step_speed(speed_cm_s, &npc.unit.speed);
        let dt = npc
            .memory
            .stepped_at
            .map_or(Duration::ZERO, |at| now.saturating_duration_since(at))
            .min(max_step);
        npc.memory.stepped_at = Some(now);
        let from = npc.unit.position;
        let facing = npc.unit.yaw_deg;
        let template = npc.template;
        let chasing = matches!(npc.ai, AiState::Chase { .. });
        let Some(goal) = self.way_point(key, template, (from, to), chasing) else {
            // The search waits for the next tick, or a chase stands at the end of a partial way.
            self.move_npc(key, from, facing, None);
            return;
        };
        // Phase 4 Task 4b: the step lands on the ground nearest to the body's feet (`ground.rs`);
        // without ground data it keeps the blended height.
        let next = self.npc_stepped(template, from.z, ai::advance(from, goal, speed_cm_s, dt));
        let yaw_deg = ai::heading_deg(from, next).unwrap_or(facing);
        let seconds = dt.as_secs_f32();
        let velocity = (next != from && seconds > 0.0).then(|| (next - from) / seconds);
        self.move_npc(key, next, yaw_deg, velocity);
    }

    /// Where a body of `template` at `from` walks this tick on its way to `to` (locations): `to`
    /// itself, the next corner of its way at the same height above the mesh, or `None` when it
    /// stands ([`crate::nav::steer::Steering::steer`]; `chasing`: it stands at the end of a partial
    /// way). The navmesh is asked at the height of the feet.
    fn way_point(
        &mut self,
        key: NpcKey,
        template: NpcId,
        (from, to): (Vec3, Vec3),
        chasing: bool,
    ) -> Option<Vec3> {
        let up = Vec3::new(0.0, 0.0, self.npc_half_height(template));
        match self
            .steering
            .steer(self.nav.as_ref(), key, from - up, to - up, chasing)
        {
            Steer::Goal => Some(to),
            Steer::Corner(corner) => Some(corner + up),
            Steer::Hold => None,
        }
    }

    /// Apply of [`Effect::NpcSetState`]: the state and the memory of a think. A strike or an assist
    /// that landed after the think was computed is kept (the strike waits for the next think, which
    /// is due at once; the assisted chase stands); a body that comes to rest after a give-up heals
    /// to full (our guess, registered; a return after a lost target or a flee leg does not), and its
    /// damage ledger and pending strike are cleared with the heal (K171 (2)); a state
    /// that does not move stops the body.
    pub(super) fn apply_npc_state(
        &mut self,
        key: NpcKey,
        mut state: AiState,
        mut memory: AiMemory,
    ) {
        let now = self.tick_at;
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if !npc.is_alive() {
            return;
        }
        if npc.memory.strikes != memory.strikes {
            memory.strike = npc.memory.strike;
            memory.strikes = npc.memory.strikes;
            memory.next_think_at = npc.memory.next_think_at;
        }
        // A taunt that landed after the think was computed (Task 31) stands, and thinks at once.
        if npc.memory.taunts != memory.taunts {
            memory.forced = npc.memory.forced;
            memory.taunts = npc.memory.taunts;
            memory.next_think_at = npc.memory.next_think_at;
        }
        if npc.memory.assists != memory.assists {
            state = npc.ai;
            memory.assists = npc.memory.assists;
            memory.next_think_at = npc.memory.next_think_at;
        }
        memory.stepped_at = if state.same_kind(&npc.ai) {
            npc.memory.stepped_at
        } else {
            Some(now)
        };
        let heals = memory.gave_up && matches!(state, AiState::Idle { .. });
        if heals {
            memory.gave_up = false;
        }
        // A state that does not move stops the body in place, through the movement hook.
        let stops = (!state.moves() && npc.unit.motion.velocity.is_some())
            .then_some((npc.unit.position, npc.unit.yaw_deg));
        let walks = state.moves();
        npc.ai = state;
        npc.memory = memory;
        if !walks {
            // A body that stops (an attack, a rest, its death) walks no way any more.
            self.steering.forget(key);
        }
        if heals {
            npc.unit.health = npc.unit.max_health;
            npc.unit.mana = npc.unit.max_mana;
            // K171 (2): the healed body starts a new damage life. The damage it took before the
            // heal (the strikes on the way home included) counts for neither the loot owner nor
            // the experience, and its pending strike is forgotten (final review A I-2).
            npc.ledger.clear();
            npc.memory.strike = None;
        }
        if let Some((position, yaw_deg)) = stops {
            self.move_npc(key, position, yaw_deg, None);
        }
    }

    /// Apply of [`Effect::NpcAssist`]: an idle, living member takes `target` and thinks at once.
    pub(super) fn apply_npc_assist(&mut self, key: NpcKey, target: UnitRef) {
        let now = self.tick_at;
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if !npc.is_alive() || !npc.ai.is_idle() {
            return;
        }
        npc.ai = AiState::Chase { target, since: now };
        npc.memory.assists = npc.memory.assists.wrapping_add(1);
        npc.memory.next_think_at = Some(now);
        npc.memory.stepped_at = Some(now);
    }
}
