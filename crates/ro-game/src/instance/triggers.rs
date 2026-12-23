//! The charge triggers of the skills at apply (Phase 3 Task 25, Phase 4 Task 38c;
//! [`crate::magic::trigger`]): a landed hit is counted, a full trigger fires, and the players hear their
//! charges with s2c 0x81 `magic_trigger_update_charge`.

use std::sync::Arc;

use rand::RngExt;
use ro_content::{MagicId, MagicTriggerId};

use super::Instance;
use crate::magic::records;
use crate::magic::trigger::{ChargeOutcome, Execution, Fired, RATE_CERTAIN, counts_on};
use crate::unit::UnitRef;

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
        let (charges, fired) = match u.combat.charges.charge(trigger, now) {
            ChargeOutcome::Ignored => return,
            ChargeOutcome::Charged(count) => (count, false),
            ChargeOutcome::Fired => (0, true),
        };
        if let UnitRef::Player(id) = unit {
            self.queue_tcp(id, records::trigger_charge(magic.0, charges));
        }
        let works = |instance: &mut Self| {
            trigger.trigger_success_rate >= RATE_CERTAIN
                || instance.rng.random_range(1..=RATE_CERTAIN) <= trigger.trigger_success_rate
        };
        if !fired || !works(self) {
            return;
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

    /// Every charge of `unit` goes; a player hears each at 0.
    fn clear_charges(&mut self, unit: UnitRef) {
        let held = self
            .unit_mut(unit)
            .map(|u| u.combat.charges.take())
            .unwrap_or_default();
        if let UnitRef::Player(id) = unit {
            for base in held {
                self.queue_tcp(id, records::trigger_charge(base.0, 0));
            }
        }
    }
}
