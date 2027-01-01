//! The apply arms of one family of effects (P9-513: split from `tick/apply.rs`): interest, the monsters, combat, experience, the players' timed states, mounts and pets, and buffs.

use super::*;

impl Instance {
    /// Applies an effect of this family: interest, the monsters, combat, experience, the players' timed states, mounts and pets, and buffs.
    pub(super) fn apply_world(&mut self, effect: Effect) {
        match effect {
            Effect::Appear { viewer, subject } => self.apply_appear(viewer, subject),
            Effect::Disappear {
                viewer,
                subject,
                reason,
            } => self.apply_disappear(viewer, subject, reason),
            Effect::DeferAppears { viewer, subjects } => {
                self.apply_defer_appears(viewer, subjects);
            }
            Effect::ViewReady { viewer } => self.apply_view_ready(viewer),
            Effect::OutsideSince { viewer, subjects } => {
                self.apply_outside_since(viewer, subjects);
            }
            Effect::SpawnNpc {
                point,
                entry,
                npc,
                placement,
            } => self.spawn_npc(&point, entry, npc, placement),
            Effect::RespawnNpc { npc, placement } => self.respawn_npc(npc, placement),
            Effect::NpcCorpseEnd { npc } => self.npc_corpse_end(npc),
            Effect::DespawnNpc { npc } => self.despawn_npc(npc),
            Effect::Event(effect) => self.apply_event(effect),
            Effect::Kill { unit, killer } => self.kill(unit, killer),
            Effect::KillCredit {
                npc,
                template,
                owner,
            } => self.kill_credit(npc, template, owner),
            Effect::NpcMove {
                npc,
                to,
                speed_cm_s,
            } => self.apply_npc_move(npc, to, speed_cm_s),
            Effect::NpcSetState { npc, state, memory } => self.apply_npc_state(npc, state, memory),
            Effect::NpcAssist { npc, target } => self.apply_npc_assist(npc, target),
            Effect::NpcCast { npc, target, magic } => {
                self.apply_npc_cast(npc, target, magic);
            }
            Effect::NpcTurnCast { npc, cast } => self.queue_npc_turn_cast(npc, cast),
            Effect::NpcSkillShown { npc, shown } => self.show_npc_skill(npc, &shown),
            Effect::NpcThrow { npc, target, magic } => self.show_npc_throw(npc, target, magic),
            Effect::NpcAttack { npc, target } => self.apply_npc_attack(npc, target),
            Effect::Damage {
                from,
                to,
                amount,
                kind,
                magic,
            } => {
                let changed = self.apply_damage(from, to, amount, kind, magic);
                // The procs of the worn sets on a hit (Phase 7 Task 38).
                if changed
                    && amount > 0
                    && matches!(
                        kind,
                        crate::combat::hp_change::DamageKind::Basic
                            | crate::combat::hp_change::DamageKind::Skill
                    )
                {
                    self.set_procs_on_hit(from, to);
                }
            }
            Effect::BasicSwing {
                attacker,
                target,
                at,
                interval,
                hit,
            } => self.apply_basic_swing(attacker, target, at, interval, hit),
            Effect::EchoStateFlag { player, flag } => self.echo_state_flag(player, flag),
            Effect::EchoSkillLockRemoval { player, skill_id } => {
                self.echo_skill_lock_removal(player, skill_id);
            }
            Effect::GainExp {
                player,
                amount,
                reason,
            } => self.gain_exp(player, amount, reason),
            Effect::LoseExp {
                player,
                amount,
                reason,
            } => self.lose_exp(player, amount, reason),
            Effect::Regenerate {
                unit,
                hp,
                mp,
                order,
            } => self.regenerate(unit, hp, mp, order),
            Effect::LowHpTriggers { player, outcome } => self.low_hp_triggered(player, outcome),
            Effect::GearExpired { player } => self.gear_expired(player),
            Effect::RunesEnded { player } => self.end_runes(player),
            Effect::BindingEnded { player } => self.end_bindings(player),
            Effect::SetPosture { player, posture } => self.set_posture(player, posture),
            Effect::NpcAnimation { npc, kind } => self.apply_npc_animation(npc, kind),
            Effect::Revive { player, at } => self.revive_in_town(player, at),
            Effect::PremiumEnded { player } => self.end_premium(player),
            Effect::SetAutoLoot { player, filter } => self.set_auto_loot(player, filter),
            Effect::ChangeWalkStyle { player, style } => self.change_walk_style(player, style),
            Effect::SwitchPremium { player, index } => self.switch_premium(player, index),
            Effect::HelperRan { player } => self.helper_ran(player),
            Effect::Recalled { player } => self.helper_sent_to_town(player),
            Effect::SetMount { player, mount } => self.set_mount(player, mount),
            Effect::SetPet { player, pet } => self.set_pet(player, pet),
            Effect::PetStep { pet, errand, act } => self.step_pet(pet, errand, act),
            Effect::AnimalsEnded { player } => self.animals_ended(player),
            Effect::ApplyBuff { to, buff } => self.apply_buff(to, buff),
            Effect::RemoveBuff {
                unit,
                kind,
                magic,
                reason,
            } => self.remove_buff(unit, kind, magic, reason),
            Effect::EndFreeze { unit } => self.end_freeze(unit),
            Effect::BuffsRestored { player } => self.buffs_restored(player),
            Effect::RestoreBuff { player, buff } => {
                self.land_buff(UnitRef::Player(player), buff, false);
            }
            other => tracing::error!(effect = ?other, "world effect without an apply arm"),
        }
    }
}
