//! The monsters' skills in the instance (Phase 4 Task 38c): the apply of a swing whose skill lands
//! ([`crate::effect::Effect::NpcCast`]) and of a scripted cast ([`crate::effect::Effect::NpcTurnCast`]),
//! their queue into the next compute ([`crate::magic::monster`]), the calls that show a scripted skill
//! ([`crate::npc::skill_calls`]), and the life of a monster's damage over time as the official recordings show
//! it (`docs/phase-4/monster-skills.md` section 2):
//!
//! - every application is a slot of its own, where a player's recast replaces the slot
//!   (`Instance::apply_dot`);
//! - it starts with s2c 0x08/0x03 (inflicted) before s2c 0x25/0x01 (54 of 54);
//! - the step after its monster's death ends it without damage; the last slot of a skill is told with s2c 0x11,
//!   the last of its status with s2c 0x08/0x03 (cured).

use std::time::Instant;

use ro_content::{MagicEffect, MagicId};
use ro_protocol::enums::UserStatus;
use ro_protocol::ue::ObjectRef;

use super::Instance;
use crate::ai::ShownSkill;
use crate::craft::fishing::asset_object;
use crate::effect::Effect;
use crate::magic::OverTimeKind;
use crate::magic::monster::{MonsterAim, MonsterCast, MonsterCastOrigin, on_monster_cast};
use crate::magic::records;
use crate::npc::skill_calls::{self, NpcSkillCall};
use crate::npc::{NpcAnimationKind, NpcKey};
use crate::unit::{PlayerId, UnitRef};

/// The most damage-over-time slots of monsters on one unit (ours: 6 at once were seen, KO keeps 20). A
/// further application beyond it does nothing.
const MONSTER_SLOTS_MAX: usize = 20;

impl Instance {
    /// Compute: the monsters' casts queued by the last apply.
    pub(super) fn compute_monster_casts(&self, now: Instant, out: &mut Vec<Effect>) {
        let view = self.view();
        for (key, cast) in &self.pending_monster_casts {
            out.extend(on_monster_cast(&view, *key, cast, now));
        }
    }

    /// Apply of [`Effect::NpcCast`]: the monster `key` swings at `target`, and its skill lands instead of the
    /// hit. The swing is shown as every swing is, and the same states stop it.
    pub(super) fn apply_npc_cast(&mut self, key: NpcKey, target: UnitRef, magic: MagicId) {
        let now = self.tick_at;
        let UnitRef::Player(id) = target else {
            return;
        };
        let target_ok = self.players.get(id).is_some_and(|p| {
            p.player.can_be_attacked()
                && p.player.unit.health > 0
                && p.player.unit.combat.stealth.is_none()
        });
        let Some(npc) = self.npcs.get_mut(key) else {
            return;
        };
        // A blind of the same pass stops the skill too (K281); the AI draws none while it holds.
        if !npc.is_alive() || !target_ok || npc.unit.is_frozen(now) || npc.unit.is_blinded(now) {
            return;
        }
        let montages = self
            .session
            .content
            .ai
            .get(npc.template)
            .map_or(0, |profile| profile.melee_attack_montage_count);
        npc.unit.combat.last_basic_hit_at = Some(now);
        npc.unit.combat.target = Some(target);
        if let Some(variant) = npc.draw_basic_attack_variant(montages) {
            self.apply_effect(Effect::NpcAnimation {
                npc: key,
                kind: NpcAnimationKind::BasicAttack { variant },
            });
        }
        self.pending_monster_casts.push((
            key,
            MonsterCast {
                magic,
                aim: MonsterAim::Unit(target),
                origin: MonsterCastOrigin::Swing,
            },
        ));
    }

    /// Apply of [`Effect::NpcTurnCast`]: a scripted cast of the monster `key` lands in the next compute.
    pub(super) fn queue_npc_turn_cast(&mut self, key: NpcKey, cast: MonsterCast) {
        self.pending_monster_casts.push((key, cast));
    }

    /// Whether a further damage over time of the monster `owner` finds room on `to`.
    pub(super) fn has_room_for_monster_slot(&self, to: UnitRef) -> bool {
        self.unit(to).is_some_and(|u| {
            u.combat
                .over_time
                .iter()
                .filter(|s| matches!(s.owner, UnitRef::Npc(_)))
                .count()
                < MONSTER_SLOTS_MAX
        })
    }

    /// The status the damage over time of `magic` is shown as.
    fn status_of(&self, magic: MagicId) -> UserStatus {
        let def = self.session.content.magic.get(magic);
        let element = def
            .into_iter()
            .flat_map(|def| [&def.first, &def.second])
            .find_map(|row| match row {
                Some(MagicEffect::Vital(row)) => Some(row.element),
                _ => None,
            });
        records::over_time_status(element.unwrap_or(0))
    }

    /// Tells the player `unit` that a damage over time of `magic` began.
    pub(super) fn tell_over_time_began(&mut self, unit: UnitRef, magic: MagicId) {
        self.tell_status(unit, self.status_of(magic), true);
    }

    /// Tells the living player `unit` that a damage over time of `magic` ended: its status when no other of
    /// that status runs, and the skill when no other slot of it does.
    pub(super) fn tell_over_time_ended(&mut self, unit: UnitRef, magic: MagicId) {
        if !self.alive(unit) {
            return;
        }
        let running: Vec<MagicId> = self.unit(unit).map_or_else(Vec::new, |u| {
            u.combat
                .over_time
                .iter()
                .filter(|s| s.kind == OverTimeKind::Damage)
                .map(|s| s.magic)
                .collect()
        });
        if running.contains(&magic) {
            return;
        }
        let status = self.status_of(magic);
        if !running.iter().any(|other| self.status_of(*other) == status) {
            self.tell_status(unit, status, false);
        }
        if let UnitRef::Player(id) = unit {
            self.queue_tcp(id, records::over_time_ended(magic));
        }
    }

    /// s2c 0x08/0x03 of the player's own `status`.
    fn tell_status(&mut self, unit: UnitRef, status: UserStatus, inflicted: bool) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let character = self
            .players
            .get(id)
            .and_then(|p| u32::try_from(p.player.character.0).ok());
        if let Some(character) = character {
            self.queue_tcp(id, records::over_time_told(character, status, inflicted));
        }
    }

    /// Apply of [`Effect::NpcSkillShown`]: the start of a scripted skill, to every connection that holds the
    /// monster's channel. A throw without a montage shows nothing. An area whose row names a mark on the
    /// ground shows it after the area's call (P9-457 A3, [`skill_calls`]); a mark whose asset gets no NetGUID
    /// is left out.
    pub(super) fn show_npc_skill(&mut self, npc: NpcKey, shown: &ShownSkill) {
        let montage = shown
            .animation
            .as_deref()
            .and_then(|asset| self.asset_ref(asset));
        let call = match (shown.area, montage) {
            (Some(place), montage) => skill_calls::area(npc, montage, place, shown.magic),
            (None, Some(montage)) => skill_calls::montage(npc, montage),
            (None, None) => return,
        };
        self.multicast_npc_skill(&call);
        let Some(place) = shown.area else {
            return;
        };
        if let Some(fx) = shown
            .mark
            .particle
            .as_deref()
            .and_then(|asset| self.asset_ref(asset))
        {
            self.multicast_npc_skill(&skill_calls::emitter(npc, fx, place));
        }
        if let Some(fx) = shown
            .mark
            .niagara
            .as_deref()
            .and_then(|asset| self.asset_ref(asset))
        {
            self.multicast_npc_skill(&skill_calls::niagara(npc, fx, place));
        }
    }

    /// The reference of the client's asset `asset` (`package.object`), its NetGUID given by the zone's
    /// cache; `None` without a zone or for a path the cache refuses.
    pub(super) fn asset_ref(&mut self, asset: &str) -> Option<ObjectRef> {
        let path = asset_object(asset)?;
        let guid = self.zone.as_deref_mut()?.asset_guid(&path)?;
        Some(ObjectRef::new(guid.0))
    }

    /// Apply of [`Effect::NpcThrow`]: the throw hits `target`.
    pub(super) fn show_npc_throw(&mut self, npc: NpcKey, target: UnitRef, magic: MagicId) {
        let UnitRef::Player(id) = target else {
            return;
        };
        let Some(place) = self.unit(target).map(|u| u.position) else {
            return;
        };
        let call = skill_calls::throw(npc, magic, place, self.pawn_ref(id));
        self.multicast_npc_skill(&call);
    }

    /// Queues `call` for every session; one without the monster's channel writes nothing.
    fn multicast_npc_skill(&mut self, call: &NpcSkillCall) {
        let players: Vec<PlayerId> = self.players.keys().collect();
        for player in players {
            if let Some(session) = self.udp_session_mut(player) {
                session.queue_npc_skill_call(call.clone());
            }
        }
    }
}
