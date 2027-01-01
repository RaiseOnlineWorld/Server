//! The apply side of the effect types 5 to 9 and 18 (plan Phase 3 Task 31; [`crate::magic::type5`]
//! … [`crate::magic::type18`]) and their per-tick compute; every state change here happens in the
//! apply phase (R-ARCH-2).
//!
//! - **Cure** ([`Effect::Cure`]): the entries [`type5::is_negative`] classes as negative end
//!   ([`BuffEnd::Cured`], each with its records, Task 28's removal) and the over-time damage slots
//!   go; a corpse is skipped.
//! - **Skill revive** ([`Effect::OfferRevive`], [`Effect::SkillRevive`]): the offer, the answer and
//!   the revive in place are `instance/skill_revive.rs` ([`crate::death::skill_revive`]).
//! - **Taunt** ([`Effect::Taunt`]): the monster's forced target and a think at once.
//! - **Stealth and detection** ([`Effect::Stealth`], [`Effect::EndStealth`], [`Effect::Detect`],
//!   [`Effect::EndDetection`]) are `instance/stealth.rs`.
//! - **Sleep** ends with a hit ([`Instance::sleep_on_hit`], [`BuffEnd::Woken`]).
//! - **Placed actors** ([`Effect::PlaceSkillActor`], [`Effect::SkillActorPulse`],
//!   [`Effect::RemoveSkillActor`]): the live cap is judged again, the actor is keyed internally (no
//!   wire id while no record carries it: the spawned NPCs' allocator never reuses an id, fix round 1
//!   I-1), each pulse keeps its inside set and its trail, the deadline removes it.
//! - **Compute** ([`Instance::compute_magic_types`]): the stealths and detections that end, the
//!   placed actors whose deadline passed and the pulse of the others ([`crate::magic::skill_actor`]).

use std::sync::Arc;
use std::time::Instant;

use glam::Vec3;
use ro_content::MagicId;

use super::Instance;
use crate::ai::Forced;
use crate::buff::{BuffEnd, BuffType};
use crate::effect::Effect;
use crate::magic::OverTimeKind;
use crate::magic::type5;
use crate::magic::type9::StealthEnd;
use crate::magic::type18::{PlannedActor, SkillActorKey};
use crate::npc::NpcKey;
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Compute phase: the stealths and detections that end at `now`, the placed actors whose
    /// deadline passed and the pulse of the others.
    pub(super) fn compute_magic_types(&self, now: Instant, out: &mut Vec<Effect>) {
        let units = self
            .players
            .iter()
            .map(|(id, p)| (UnitRef::Player(id), &p.player.unit))
            .chain(
                self.npcs
                    .iter()
                    .map(|(key, n)| (UnitRef::Npc(key), &n.unit)),
            );
        for (unit, u) in units {
            if u.combat.stealth.is_some_and(|s| s.until <= now) {
                out.push(Effect::EndStealth {
                    unit,
                    reason: StealthEnd::Expired,
                });
            }
            if u.combat.detection.is_some_and(|d| d.until <= now) {
                out.push(Effect::EndDetection { unit });
            }
        }
        let view = self.view();
        for actor in self.skill_actors.iter() {
            if actor.actor.despawn_at <= now {
                out.push(Effect::RemoveSkillActor { id: actor.id });
            } else {
                out.extend(crate::magic::skill_actor::pulse(&view, actor, now));
            }
        }
    }

    /// Apply of one effect of Task 31; returns an effect that is not one of them.
    pub(super) fn apply_magic_types(&mut self, effect: Effect) -> Option<Effect> {
        match effect {
            Effect::Cure { from, to, magic } => self.cure(from, to, magic),
            Effect::SkillRevive {
                by,
                player,
                magic,
                experience_recovery_percent,
            } => self.revive_in_place(by, player, magic, experience_recovery_percent),
            Effect::OfferRevive {
                by,
                player,
                magic,
                experience_recovery_percent,
                stones,
            } => self.offer_revive(by, player, magic, experience_recovery_percent, stones),
            Effect::Taunt { npc, by, until } => self.taunt(npc, by, until),
            Effect::Stealth { unit, stealth } => self.hide(unit, stealth),
            Effect::EndStealth { unit, reason } => self.end_stealth(unit, reason),
            Effect::Detect { unit, detection } => self.detect(unit, detection),
            Effect::EndDetection { unit } => self.detection_expired(unit),
            Effect::PlaceNpc { npc, feet } => self.place_npc(npc, feet),
            Effect::PlacePlayer { player, at } => self.place_player(player, at),
            Effect::PlaceSkillActor { owner, actor } => self.place_skill_actor(owner, actor),
            Effect::SkillActorPulse { id, point, inside } => {
                self.skill_actors.pulse(id, point, inside);
            }
            Effect::RemoveSkillActor { id } => self.remove_skill_actor(id),
            other => return Some(other),
        }
        None
    }

    /// Apply of [`Effect::Cure`] (module documentation).
    fn cure(&mut self, from: UnitRef, to: UnitRef, magic: MagicId) {
        if !self.alive(to) {
            tracing::debug!(
                ?to,
                magic_id = magic.0,
                "cure of a corpse or a gone unit: nothing"
            );
            return;
        }
        let content = Arc::clone(&self.session.content);
        let Some(u) = self.unit(to) else {
            return;
        };
        let negative: Vec<(BuffType, MagicId)> = u
            .buffs
            .iter()
            .filter(|b| type5::is_negative(b, &content.magic))
            .map(|b| (b.kind, b.magic))
            .collect();
        for (kind, entry) in &negative {
            self.remove_buff(to, *kind, *entry, BuffEnd::Cured);
        }
        let mut slots = 0_usize;
        let mut cured: Vec<MagicId> = self.unit(to).map_or_else(Vec::new, |u| {
            let slots = u.combat.over_time.iter();
            slots
                .filter(|s| s.kind == OverTimeKind::Damage)
                .map(|s| s.magic)
                .collect()
        });
        cured.sort_unstable();
        cured.dedup();
        if let Some(u) = self.unit_mut(to) {
            let before = u.combat.over_time.len();
            u.combat
                .over_time
                .retain(|slot| slot.kind != OverTimeKind::Damage);
            slots = before.saturating_sub(u.combat.over_time.len());
        }
        for ended in cured {
            self.tell_over_time_ended(to, ended);
        }
        tracing::debug!(
            ?from,
            ?to,
            magic_id = magic.0,
            entries = negative.len(),
            over_time = slots,
            "cured"
        );
    }

    /// Apply of [`Effect::Taunt`]: the living monster `key` takes `by` as its forced target and
    /// thinks at once.
    fn taunt(&mut self, key: NpcKey, by: UnitRef, until: Instant) {
        let now = self.tick_at;
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        if !npc.is_alive() {
            return;
        }
        npc.memory.forced = Some(Forced { by, until });
        npc.memory.taunts = npc.memory.taunts.wrapping_add(1);
        npc.memory.next_think_at = Some(now);
        tracing::debug!(npc = ?key, ?by, "taunted");
    }

    /// A hit on `unit` (apply): a sleeping monster wakes (Rise's rule, `magst` §3.7).
    pub(super) fn sleep_on_hit(&mut self, unit: UnitRef) {
        let UnitRef::Npc(_) = unit else {
            return;
        };
        let Some(magic) = self
            .unit(unit)
            .and_then(|u| u.buffs.get(BuffType::SLEEP))
            .map(|b| b.magic)
        else {
            return;
        };
        self.remove_buff(unit, BuffType::SLEEP, magic, BuffEnd::Woken);
    }

    /// Apply of [`Effect::PlaceNpc`]: the living NPC `key` stands with its feet at `feet`, on the
    /// ground under it (Phase 4 Task 4b), keeping its facing, through the NPC movement hook.
    fn place_npc(&mut self, key: NpcKey, feet: Vec3) {
        let Some(npc) = self.npcs.get(key) else {
            return;
        };
        if !npc.is_alive() {
            return;
        }
        let yaw_deg = npc.unit.yaw_deg;
        let at = self.npc_placed(npc.template, feet);
        self.move_npc(key, at, yaw_deg, None);
    }

    /// Apply of [`Effect::PlacePlayer`]: the living player `id` is teleported to `at` within the
    /// zone; a player that died earlier in the pass stays where it fell (final review A M-1), and one
    /// that holds `TP Block` stays where it stands (P9-308: a block of this pass, or a portal's pulse).
    fn place_player(&mut self, id: PlayerId, at: Vec3) {
        if self.died_in_this_pass(id, "type-8 warp") {
            return;
        }
        let now = self.tick_at;
        let Some(placed) = self.players.get(id) else {
            return;
        };
        if placed.player.unit.holds_buff(BuffType::NO_TELEPORT, now) {
            tracing::debug!(
                character_id = placed.player.character.0,
                "server teleport of a player under a teleport block: not moved"
            );
            return;
        }
        // A teleport punishment (Phase 8 Task 19); a GM's placement is `GmPlace`, not this. Titan's Arena's own block
        // was judged at the cast and its landing, which know the skill (its Summoning Scroll passes, F20957 rule 9).
        if self.is_forbidden(id, crate::punished_action::PunishedAction::Teleport.kind()) {
            tracing::debug!(
                character_id = placed.player.character.0,
                "server teleport of a player under a teleport punishment: not moved"
            );
            return;
        }
        for effect in crate::magic::type8::teleport_effects(UnitRef::Player(id), at, now) {
            self.apply_effect(effect);
        }
    }

    /// Apply of [`Effect::PlaceSkillActor`]: the live cap judged again, then the actor stands under
    /// its own key until its deadline (no wire id: G-P3-135, fix round 1 I-1).
    fn place_skill_actor(&mut self, owner: UnitRef, actor: PlannedActor) {
        if !self.skill_actors.has_room(owner) {
            tracing::debug!(
                ?owner,
                magic_id = actor.magic.0,
                "placed actor beyond the live cap: not placed"
            );
            return;
        }
        let id = self.skill_actors.place(owner, actor);
        tracing::debug!(
            ?owner,
            skill_actor = id.get(),
            magic_id = actor.magic.0,
            action_id = actor.action_id,
            "skill actor placed (no record of its own: R-PROTO-1, G-P3-135)"
        );
    }

    /// Apply of [`Effect::RemoveSkillActor`]: the actor goes.
    fn remove_skill_actor(&mut self, id: SkillActorKey) {
        if let Some(actor) = self.skill_actors.remove(id) {
            tracing::debug!(
                owner = ?actor.owner,
                skill_actor = id.get(),
                magic_id = actor.actor.magic.0,
                "skill actor removed"
            );
        }
    }
}
