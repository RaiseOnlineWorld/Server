//! The charge triggers of the skills at apply (Phase 3 Task 25, Phase 4 Task 38c;
//! [`crate::magic::trigger`]): a landed hit is counted, a full trigger fires, and the players hear their
//! charges with s2c 0x81 `magic_trigger_update_charge`. A trigger whose charges go back to none (it fired,
//! another's trigger cleared it, its owner died) is told with s2c 0x81 `magic_trigger_update_base`, which
//! the client reads as `OnUpdateMagicTrigger(base, 0)` (Phase 9, G-P3-85; RE8-12). That the official server
//! uses that record and not `update_charge` with 0 is guessed: no trigger was captured.
//!
//! A trigger that fires and does its work (its chance met) is told to its owner with s2c 0x81
//! `magic_trigger_execute` after that reset (Phase 11, P11-061): the row's `EMagicTriggerExecutionTypes`, its
//! base and the name of the unit the last counted hit met, the client's `OnExecuteMagicTrigger` (its charge
//! widget and chat log; RE 115262544, dc1bf1758). The moment, the receiver and the order are guessed: no trigger
//! was captured.

use std::sync::Arc;

use rand::RngExt;
use ro_content::{MagicId, MagicTriggerId, TriggerPoolId};

use super::Instance;
use crate::magic::records;
use crate::magic::trigger::{ChargeOutcome, Execution, Fired, RATE_CERTAIN, counts_on};
use crate::player::stats::ProcOn;
use crate::unit::UnitRef;

/// The lowest number of a `content.magic` skill: a set's proc skill below it names a pool of
/// `DT_TriggerSkillPoolWithItem` (1 to 13, `content.trigger_skill_pool_skill`), of which one skill is drawn by
/// the shares when the proc fires (`docs/phase-9/re-p7-t38-followup2-trigger-pools.md`).
const FIRST_MAGIC_NUMBER: i32 = 1_000_000;

impl Instance {
    /// Counts a landed hit of `magic` by `unit` on `target` for the skill's trigger, if it has one.
    pub(super) fn charge_trigger(&mut self, unit: UnitRef, target: UnitRef, magic: MagicId) {
        let now = self.tick_at;
        let content = Arc::clone(&self.session.content);
        let Some(trigger) = content.magic_triggers.get(MagicTriggerId(magic.0)) else {
            return;
        };
        if !counts_on(trigger, target) {
            return;
        }
        let Some(u) = self.unit_mut(unit) else {
            return;
        };
        let (record, fired) = match u.combat.charges.charge(trigger, now) {
            ChargeOutcome::Ignored => return,
            ChargeOutcome::Charged(count) => (records::trigger_charge(magic.0, count), false),
            ChargeOutcome::Fired => (records::trigger_reset(magic.0), true),
        };
        if let UnitRef::Player(id) = unit {
            self.queue_tcp(id, record);
        }
        let works = |instance: &mut Self| {
            trigger.trigger_success_rate >= RATE_CERTAIN
                || instance.rng.random_range(1..=RATE_CERTAIN) <= trigger.trigger_success_rate
        };
        if !fired || !works(self) {
            return;
        }
        if let UnitRef::Player(id) = unit {
            let target_name = self.name_of(target).unwrap_or_default();
            self.queue_tcp(
                id,
                records::trigger_execute(trigger.execution_type, magic.0, &target_name),
            );
        }
        let Fired {
            clears_target,
            executes,
        } = Fired::of(trigger);
        tracing::debug!(
            ?unit,
            ?target,
            base = magic.0,
            clears_target,
            executes = executes.map(|m| m.0),
            "a trigger fired"
        );
        if clears_target {
            self.clear_charges(target);
        }
        if let Some(magic) = executes {
            self.pending_executions.push(Execution {
                caster: unit,
                magic,
                target,
            });
        }
    }

    /// Every charge of `unit` goes (a clearing trigger, a death); a player hears each trigger's reset.
    pub(super) fn clear_charges(&mut self, unit: UnitRef) {
        let held = self
            .unit_mut(unit)
            .map(|u| u.combat.charges.take())
            .unwrap_or_default();
        if let UnitRef::Player(id) = unit {
            for base in held {
                self.queue_tcp(id, records::trigger_reset(base.0));
            }
        }
    }

    /// The procs of the worn sets on a hit (Phase 7 Task 38; RE `re-p7-t38-set-proc-resolved.md`): `from` dealt
    /// `to` damage that changed its HP. The wearer that took it rolls each `ReceiveDamageSkill*` of its sets
    /// (from a player or a monster), the wearer that dealt it each `CauseDamageSkill*`; a proc that fires casts
    /// its skill at the other side as a charge trigger's executed skill does, without costs (the server rolls,
    /// the client sees the skill's records). A proc skill waits its own cooldown before it fires again
    /// (guessed: the plan's 45 s has no source). An over-time tick is no hit (guessed). A proc that names a pool
    /// casts the skill of the pool a draw by the shares falls on; the draw comes before the cooldown and the rate
    /// (guessed: the RE settles the draw, not its order).
    pub(super) fn set_procs_on_hit(&mut self, from: UnitRef, to: UnitRef) {
        if from == to {
            return;
        }
        let now = self.tick_at;
        let content = Arc::clone(&self.session.content);
        let mut rolls = Vec::new();
        for (wearer, other, on) in [
            (
                to,
                from,
                if matches!(from, UnitRef::Player(_)) {
                    ProcOn::HitByPlayer
                } else {
                    ProcOn::HitByMonster
                },
            ),
            (
                from,
                to,
                if matches!(to, UnitRef::Player(_)) {
                    ProcOn::HittingPlayer
                } else {
                    ProcOn::HittingMonster
                },
            ),
        ] {
            let UnitRef::Player(id) = wearer else {
                continue;
            };
            let Some(placed) = self.players.get(id) else {
                continue;
            };
            for proc in placed.player.derived.gear.set.damage_procs {
                if proc.on != on {
                    continue;
                }
                rolls.push((wearer, other, proc.skill, proc.rate));
            }
        }
        for (wearer, other, skill, rate) in rolls {
            let magic = if skill < FIRST_MAGIC_NUMBER {
                let pool = TriggerPoolId(skill);
                let Some(total) = content.trigger_pools.total(pool) else {
                    tracing::debug!(pool = skill, "a set's proc names an unknown skill pool");
                    continue;
                };
                let Some(magic) = content
                    .trigger_pools
                    .pick(pool, self.rng.random_range(1..=total))
                else {
                    continue;
                };
                magic
            } else {
                MagicId(skill)
            };
            let Some(def) = content.magic.get(magic) else {
                continue;
            };
            let waiting = self
                .unit(wearer)
                .and_then(|u| u.combat.cooldowns.until(magic, now))
                .is_some();
            if waiting {
                continue;
            }
            let fires = rate >= RATE_CERTAIN || self.rng.random_range(1..=RATE_CERTAIN) <= rate;
            if !fires {
                continue;
            }
            if let Some(u) = self.unit_mut(wearer) {
                u.combat
                    .cooldowns
                    .stamp(magic, now.checked_add(def.base.cooldown).unwrap_or(now));
            }
            tracing::debug!(?wearer, ?other, magic_id = magic.0, "a set's proc fired");
            self.pending_executions.push(Execution {
                caster: wearer,
                magic,
                target: other,
            });
        }
    }
}
