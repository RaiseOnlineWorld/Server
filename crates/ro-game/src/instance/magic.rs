//! The apply side of the magic engine (plan Phase 3 Tasks 25, 25b), and its per-tick compute: the
//! queued casts (an item's use, a monster's cast), the volleys released in the last tick (Task 25b),
//! the timeout of an open cast and the steps of the over-time slots. Every state change of a cast
//! happens here, in the apply phase (R-ARCH-2).
//!
//! **s2c 0x14 `actor_skill_effect`** (Task 25b, G-P3-80) goes out where a skill's effect lands on an
//! actor, before the effect's own records (K12: 0x19, 0x14, 0x34, 0x15/0x02; the potions and heals
//! of the official session: 0x19, 0x14, 0x15/0x02, 0x08/0x00): a weapon skill's or an arrow's hit
//! that deals damage, and a heal or an MP restore of a skill or a potion. Its receivers are the
//! target, the caster and the target's observers; every skill of a monster sends it too (Phase 4 Task
//! 38c). Its `effect_flag` is drawn from the instance's
//! randomness, uniform over 0 to 100 (`records::EFFECT_FLAG_MAX`; the 488 official records spread so,
//! for every one of their 19 skills; the meaning is open, registered). Not sent yet: a player's type-3
//! damage, an over-time step and a cure (G-P3-80 residue; the 52 observed records of type-3 `Moral` 7
//! skills, `Curse I`, `Curse II` and `Seer`, are all a monster's); a buff has its own s2c 0x23.

use std::time::Instant;

use rand::RngExt;
use ro_content::MagicId;
use ro_protocol::TcpMessage;

use super::Instance;
use crate::combat::DamageOutcome;
use crate::combat::hp_change::DamageKind;
use crate::effect::Effect;
use crate::item::SlotRef;
use crate::magic::records;
use crate::magic::{CastTarget, OpenCast, OverTimeKind, OverTimeSlot, PendingCast, on_pending};
use crate::unit::{PlayerId, UnitRef};

impl Instance {
    /// Compute phase: the queued casts, the open casts that timed out and the due over-time steps.
    pub(super) fn compute_magic(&self, now: Instant, out: &mut Vec<Effect>) {
        let view = self.view();
        for pending in &self.pending_casts {
            out.extend(on_pending(&view, pending, now));
        }
        self.compute_monster_casts(now, out);
        for volley in &self.pending_volleys {
            out.extend(crate::magic::type2::volley(&view, volley, now));
        }
        for execution in &self.pending_executions {
            out.extend(crate::magic::trigger::execute(&view, execution, now));
        }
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
            if u.combat.open_cast.is_some_and(|c| c.expires_at <= now) {
                out.push(Effect::CloseCast {
                    unit,
                    timed_out: true,
                });
            }
            for slot in &u.combat.over_time {
                if slot.next_at <= now {
                    out.push(Effect::OverTimeTick {
                        unit,
                        magic: slot.magic,
                        owner: slot.owner,
                    });
                }
            }
        }
    }

    /// Apply of [`Effect::CastItemMagic`]: an item's use casts its magic in the next tick's compute
    /// (R-ARCH-2: no magic is computed in apply); the landing judges and consumes a piece of the
    /// stack `at` (review I-5).
    pub(super) fn queue_item_cast(&mut self, caster: UnitRef, magic: MagicId, at: SlotRef) {
        tracing::debug!(
            ?caster,
            magic_id = magic.0,
            "item magic cast queued for the next tick"
        );
        self.pending_casts.push(PendingCast {
            caster,
            magic,
            target: CastTarget::Caster,
            item_slot: Some(at),
        });
    }

    /// Apply of one magic effect (Task 25). `false` for an effect that is not the engine's.
    pub(super) fn apply_magic(&mut self, effect: Effect) -> Option<Effect> {
        match effect {
            Effect::OpenCast {
                unit,
                magic,
                opened_at,
                expires_at,
                aimed,
            } => {
                let tolerance = self.cast_tolerance_cm();
                if let Some(u) = self.unit_mut(unit) {
                    let mut cast = OpenCast::of(u, magic, opened_at, expires_at, tolerance);
                    cast.aimed = aimed;
                    u.combat.open_cast = Some(cast);
                }
            }
            Effect::CloseCast { unit, timed_out } => {
                let closed = self.unit_mut(unit).and_then(|u| u.combat.open_cast.take());
                if timed_out && let Some(cast) = closed {
                    self.log_cast_timeout(unit, &cast);
                }
            }
            Effect::CastLanding(landing) => self.apply_landing(*landing),
            Effect::AnnounceCast {
                caster,
                magic,
                phase,
                target,
                location,
            } => self.announce_cast(caster, magic, phase, target, location),
            Effect::MarkTarget {
                caster,
                magic,
                target,
            } => {
                if let (Some(actor), Some(marked)) = (
                    self.actor_of(UnitRef::Player(caster)),
                    self.actor_of(target),
                ) {
                    let phase = ro_protocol::enums::MagicOpcodeBluePrint::MagicEffecting;
                    let msg =
                        records::cast_phase(actor, phase, magic, glam::Vec3::ZERO, Some(marked));
                    self.queue_tcp(caster, msg);
                }
            }
            Effect::CastResult {
                caster,
                magic,
                refusal,
            } => {
                if let UnitRef::Player(id) = caster {
                    self.queue_tcp(id, records::cast_result(magic, refusal));
                }
            }
            Effect::SendOwnMana { player } => self.send_own_mana(player),
            Effect::StartCooldown { unit, magic, until } => {
                let now = self.tick_at;
                if let Some(u) = self.unit_mut(unit) {
                    // The ended cooldowns go first, so that the map holds only running ones
                    // (review m-6).
                    u.combat.cooldowns.prune(now);
                    u.combat.cooldowns.stamp(magic, until);
                }
            }
            Effect::SkillHit {
                attacker,
                target,
                magic,
                outcome,
                arrow,
            } => self.apply_skill_hit(attacker, target, magic, &outcome, arrow),
            Effect::Heal {
                from,
                to,
                hp,
                mp,
                magic,
            } => {
                if (hp > 0 || mp > 0) && self.alive(to) {
                    self.skill_effect(from, to, magic);
                }
                self.apply_heal(from, to, hp, mp, magic);
            }
            Effect::Sacrifice {
                caster,
                amount,
                magic,
            } => self.apply_sacrifice(caster, amount, magic),
            Effect::ManaChange { to, delta } => {
                self.change_mana(to, delta);
                if let UnitRef::Player(id) = to {
                    self.send_own_mana(id);
                }
            }
            Effect::SkillLanded { from, to, magic } => {
                if self.alive(to) {
                    self.skill_effect(from, to, magic);
                }
            }
            Effect::ApplyDot { to, slot } => self.apply_dot(to, slot),
            Effect::OverTimeTick { unit, magic, owner } => self.over_time_tick(unit, magic, owner),
            Effect::ArrowsReleased {
                unit,
                magic,
                count,
                expires_at,
                target,
            } => {
                if let Some(u) = self.unit_mut(unit) {
                    u.combat.arrows.release(magic, count, expires_at);
                    if let Some(target) = target {
                        self.pending_volleys.push(crate::magic::type2::Volley {
                            caster: unit,
                            magic,
                            target,
                            count,
                        });
                    }
                }
            }
            Effect::AnnounceArrow {
                caster,
                magic,
                target,
            } => self.announce_arrow(caster, magic, target),
            Effect::ReplayStreams {
                unit,
                before,
                after,
            } => {
                if let Some(u) = self.unit_mut(unit) {
                    u.streams.replay(before, after);
                }
            }
            other => return Some(other),
        }
        None
    }

    /// s2c 0x19 of `caster`'s cast phase to itself (a player) and its observers.
    fn announce_cast(
        &mut self,
        caster: UnitRef,
        magic: MagicId,
        phase: ro_protocol::enums::MagicOpcodeBluePrint,
        target: Option<UnitRef>,
        location: glam::Vec3,
    ) {
        let Some(actor) = self.actor_of(caster) else {
            return;
        };
        let target = target.and_then(|t| self.actor_of(t));
        let msg = records::cast_phase(actor, phase, magic, location, target);
        let mut receivers: Vec<PlayerId> = Vec::new();
        if let UnitRef::Player(id) = caster {
            receivers.push(id);
        }
        receivers.extend(
            self.observers_of(caster)
                .into_iter()
                .filter(|viewer| UnitRef::Player(*viewer) != caster),
        );
        for receiver in receivers {
            self.queue_tcp(receiver, msg.clone());
        }
    }

    /// s2c 0x21 of `caster`'s release of `magic` at `target` to itself (a player) and its observers
    /// (Task 25b).
    fn announce_arrow(&mut self, caster: UnitRef, magic: MagicId, target: Option<UnitRef>) {
        let Some(actor) = self.actor_of(caster) else {
            return;
        };
        let target = target.and_then(|t| self.actor_of(t));
        let msg = records::arrow_apply(actor, magic, target);
        let mut receivers: Vec<PlayerId> = Vec::new();
        if let UnitRef::Player(id) = caster {
            receivers.push(id);
        }
        receivers.extend(
            self.observers_of(caster)
                .into_iter()
                .filter(|viewer| UnitRef::Player(*viewer) != caster),
        );
        for receiver in receivers {
            self.queue_tcp(receiver, msg.clone());
        }
    }

    /// s2c 0x14 of `magic`'s effect landing on `to` (module documentation), to `to`, the caster
    /// `from` and the observers of `to`, each once.
    fn skill_effect(&mut self, from: UnitRef, to: UnitRef, magic: MagicId) {
        let Some(actor) = self.actor_of(to) else {
            return;
        };
        let flag = self.rng.random_range(0..=records::EFFECT_FLAG_MAX);
        let msg = records::skill_effect(actor, magic, flag);
        let mut receivers: Vec<PlayerId> = Vec::new();
        for unit in [to, from] {
            if let UnitRef::Player(id) = unit {
                receivers.push(id);
            }
        }
        receivers.extend(self.observers_of(to));
        receivers.sort_unstable();
        receivers.dedup();
        for receiver in receivers {
            self.queue_tcp(receiver, msg.clone());
        }
    }

    /// Apply of [`Effect::Sacrifice`] (Task 25b): the caster gives up `amount` HP as a cost, not as
    /// damage (no reduction of the HP-change body, no wear, no combat stamp: a priest's passive would
    /// otherwise shrink it), never its last point (registered guess; the validation refused a caster
    /// without enough HP, a same-tick hit may have taken some since), and hears its HP records.
    fn apply_sacrifice(&mut self, caster: UnitRef, amount: i32, magic: MagicId) {
        if !self.alive(caster) {
            return;
        }
        let Some(u) = self.unit_mut(caster) else {
            return;
        };
        let loss = amount.min(u.health.saturating_sub(1));
        if loss <= 0 {
            tracing::debug!(
                ?caster,
                magic_id = magic.0,
                "sacrifice of a caster at 1 HP: nothing"
            );
            return;
        }
        let hp_before = u.health;
        u.health = hp_before.saturating_sub(loss);
        let hp_after = u.health;
        self.stamp_low_hp(caster, hp_before, hp_after);
        self.hp_records(Some(caster), caster, loss.saturating_neg(), hp_after);
    }

    /// s2c 0x08/0x01 of the player's own MP now.
    fn send_own_mana(&mut self, player: PlayerId) {
        match self.players.get(player).map(|p| p.player.mana_update()) {
            Some(Ok(update)) => self.queue_tcp(player, TcpMessage::PartyMemberMpUpdate(update)),
            Some(Err(error)) => tracing::error!(%error, "own mp record could not be written"),
            None => {}
        }
    }

    /// Apply of [`Effect::SkillHit`]: an arrow's landing consumes a paid arrow first (none: nothing);
    /// then the hit lands as a basic hit's; a landed hit charges the skill's trigger. The caster's
    /// draws are the landing's [`Effect::ReplayStreams`], not replayed here (review I-4).
    fn apply_skill_hit(
        &mut self,
        attacker: UnitRef,
        target: UnitRef,
        magic: MagicId,
        outcome: &DamageOutcome,
        arrow: bool,
    ) {
        let now = self.tick_at;
        if arrow {
            let paid = self
                .unit_mut(attacker)
                .is_some_and(|u| u.combat.arrows.land(magic, now));
            if !paid {
                tracing::debug!(
                    ?attacker,
                    magic_id = magic.0,
                    "arrow landing without a paid arrow"
                );
                return;
            }
        }
        // BATCH19 (controller decision 2026-12-31): one line per landing skill hit, so a report of low hits comes
        // with numbers (no account or character name: the unit references only).
        tracing::debug!(
            ?attacker,
            ?target,
            magic_id = magic.0,
            target_npc = ?self.npc_id_of(target),
            band = ?outcome.band,
            damage = outcome.damage,
            refusal = ?outcome.refusal,
            "skill hit"
        );
        if let Some(critical) = outcome.side.rune_critical
            && let Some(u) = self.unit_mut(attacker)
        {
            u.combat.rune_critical_ready_at = Some(critical.ready_at);
        }
        // s2c 0x14 of a hit that deals damage on a living target (a miss sends none: R3-06, §13).
        if outcome.refusal.is_none() && outcome.damage > 0 && self.alive(target) {
            self.skill_effect(attacker, target, magic);
        }
        if self.land_hit(attacker, target, outcome, DamageKind::Skill, Some(magic)) {
            self.charge_trigger(attacker, target, magic);
        }
    }

    /// Apply of [`Effect::Heal`] (F10): HP and MP up to the maxima; the HP record carries the
    /// nominal amount (observed: `Therapy` from 2989 shows +4000 and ends at 4154).
    pub(super) fn apply_heal(
        &mut self,
        from: UnitRef,
        to: UnitRef,
        hp: i32,
        mp: i32,
        magic: MagicId,
    ) {
        if !self.alive(to) {
            tracing::debug!(?to, magic_id = magic.0, "heal of a dead unit: nothing");
            return;
        }
        let content = std::sync::Arc::clone(&self.session.content);
        let Some(u) = self.unit_mut(to) else {
            return;
        };
        // `Missing Recovery` (kind 217) takes its share of every heal (Phase 4 Task 38c).
        let (hp, mp) = crate::buff::entry::recovered((hp, mp), &u.buffs, &content.magic);
        let hp_before = u.health;
        if hp > 0 {
            u.health = hp_before.saturating_add(hp).min(u.max_health);
        }
        if mp > 0 {
            u.mana = u.mana.saturating_add(mp).min(u.max_mana);
        }
        let hp_after = u.health;
        if hp > 0 {
            // The healer as the attacker is guessed (register row): the official apply is stripped.
            self.stamp_low_hp(to, hp_before, hp_after);
            self.hp_records(Some(from), to, hp, hp_after);
        }
        if mp > 0
            && let UnitRef::Player(id) = to
        {
            self.send_own_mana(id);
        }
    }

    /// Apply of [`Effect::ApplyDot`]: the slot is armed on a living unit (one per skill and owner:
    /// a recast replaces it; a monster's damage adds a slot, Phase 4 Task 38c), and a player hears s2c
    /// 0x25/0x01, after its status for a damage.
    fn apply_dot(&mut self, to: UnitRef, slot: OverTimeSlot) {
        // A damage over time across a duel is not armed (Phase 7 Task 19): it was judged before the duel
        // began or ended in this pass.
        if !self.alive(to)
            || (slot.kind == crate::magic::OverTimeKind::Damage
                && self.duel_relation(slot.owner, to) == crate::duel::Relation::Apart)
        {
            return;
        }
        let damages = slot.kind == OverTimeKind::Damage;
        let stacks = damages && matches!(slot.owner, UnitRef::Npc(_));
        if stacks && !self.has_room_for_monster_slot(to) {
            tracing::debug!(
                ?to,
                magic_id = slot.magic.0,
                "no room for a monster's damage over time"
            );
            return;
        }
        let Some(u) = self.unit_mut(to) else {
            return;
        };
        if !stacks {
            u.combat
                .over_time
                .retain(|s| !(s.magic == slot.magic && s.owner == slot.owner));
        }
        u.combat.over_time.push(slot);
        if damages {
            self.tell_over_time_began(to, slot.magic);
        }
        if let UnitRef::Player(id) = to {
            self.queue_tcp(id, records::over_time_self(slot.magic));
        }
    }

    /// Apply of [`Effect::OverTimeTick`]: one step of the slot, credited to its owner (an over-time
    /// kill credits it, D-4); the last step removes the slot.
    fn over_time_tick(&mut self, unit: UnitRef, magic: MagicId, owner: UnitRef) {
        let now = self.tick_at;
        // Phase 4 Task 38c: a monster's damage over time ends with the monster, at its next step.
        let orphaned = matches!(owner, UnitRef::Npc(_)) && !self.alive(owner);
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let Some(index) = u
            .combat
            .over_time
            .iter()
            .position(|s| s.magic == magic && s.owner == owner && s.next_at <= now)
        else {
            return;
        };
        let Some(slot) = u.combat.over_time.get_mut(index) else {
            return;
        };
        let step = *slot;
        slot.ticks_left = slot.ticks_left.saturating_sub(1);
        slot.next_at = crate::deadline::lock_until(slot.next_at, slot.every);
        let ends_dead = orphaned && step.kind == OverTimeKind::Damage;
        let ended = slot.ticks_left == 0 || ends_dead;
        if ended {
            u.combat.over_time.remove(index);
        }
        if ends_dead {
            self.tell_over_time_ended(unit, magic);
            return;
        }
        match step.kind {
            OverTimeKind::Damage => {
                self.apply_damage(
                    owner,
                    unit,
                    step.per_tick,
                    DamageKind::OverTime,
                    Some(magic),
                );
                if ended {
                    self.tell_over_time_ended(unit, magic);
                }
            }
            OverTimeKind::Heal => self.apply_heal(owner, unit, step.per_tick, 0, magic),
            OverTimeKind::Mana => self.apply_heal(owner, unit, 0, step.per_tick, magic),
            OverTimeKind::Restore => {
                self.apply_heal(owner, unit, step.per_tick, step.per_tick, magic);
            }
        }
    }

    /// A unit died or was moved by the server: its open cast closes; a death also drops its
    /// over-time slots and its charges (`reset_charge_after_death`), each told to a player as the
    /// trigger's reset (Phase 9, G-P3-85; guessed).
    pub(super) fn magic_on_death(&mut self, unit: UnitRef) {
        self.cure_all_on_death(unit);
        if let Some(u) = self.unit_mut(unit) {
            u.combat.open_cast = None;
            u.combat.over_time.clear();
        }
        self.clear_charges(unit);
        // Task 31: a death ends a stealth and a detection.
        self.stealth_on_death(unit);
    }

    /// Tells a dying player that its damage over time ends (s2c 0x08/0x03, "cure all"; observed once: the
    /// cursed Priest's death, `official-session-mining.md` §9, after the HP record and before the ends
    /// of the buffs). That a death without one sends nothing is guessed.
    fn cure_all_on_death(&mut self, unit: UnitRef) {
        let UnitRef::Player(id) = unit else {
            return;
        };
        let Some(player) = self.players.get(id).map(|placed| &placed.player) else {
            return;
        };
        let mut slots = player.unit.combat.over_time.iter();
        let harmed = slots.any(|slot| slot.kind == OverTimeKind::Damage);
        if let (true, Ok(character)) = (harmed, u32::try_from(player.character.0)) {
            self.queue_tcp(id, records::over_time_cured_all(character));
        }
    }

    /// A server-side position set (a teleport) closes the unit's open cast (D-11).
    pub(super) fn magic_on_teleport(&mut self, unit: UnitRef) {
        if let Some(u) = self.unit_mut(unit) {
            u.combat.open_cast = None;
        }
    }
}
