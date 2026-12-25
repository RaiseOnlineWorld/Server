//! The charge triggers of skills (plan Phase 3 Task 25; `content.magic_trigger`, `magic_trigger.md`;
//! s2c 0x81). HDKO has no model for them (`magst` §8 "Task 25"): the charge state is per unit and
//! changes only in apply, from three fields: the count, the time of the first counted hit (the
//! charges must be made within `charge_lifetime_seconds` of it) and the time of the last counted hit
//! (a hit counts only `charge_cooldown_seconds` after the previous one). A unit's charges are lost on
//! death (`reset_charge_after_death` is 1 in every row).
//!
//! **Whom a hit must meet to count** is `charge_type` ([`counts_on`]): 4 players only ("the opponent's
//! skill charges"), 3 monsters only, 1 and 2 anyone.
//!
//! **What firing does** ([`Fired`], Phase 4 Task 38c, G-P3-85): `trigger_success_rate` of 10,000 decides
//! whether it does anything (guessed: 3000 stands on the Batons, "has a chance"); the charges are gone
//! either way. `execution_type` 100 to 105 clears every charge of the target, and an `executed_magic_id`
//! is cast at the target without costs, cooldown or a cast time ([`execute`]). The types 200 to 205
//! (clear oneself) stand in no row and do nothing. The charge record is s2c 0x81 `magic_trigger_update_charge`
//! (`OnUpdateMagicTrigger(TriggerBaseNum, TriggerChargeStatus)`, R3-06; never captured).

use std::collections::BTreeMap;
use std::time::Instant;

use glam::Vec3;
use ro_content::{MagicEffect, MagicId, MagicTrigger, MagicTriggerId};
use ro_protocol::enums::{
    EMagicTriggerChargeType, EMagicTriggerExecutionTypes, MagicOpcodeBluePrint,
};

use super::cast::{CastPlan, Caster, Resolved};
use super::landing::LandingInputs;
use super::row_effects::{row_effects, weapon_hit};
use super::settings::MagicSettings;
use super::{gates, riders};
use crate::combat::CombatSettings;
use crate::combat::attack::fields_of;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::unit::UnitRef;

/// `trigger_success_rate` of a trigger that always does its work.
pub const RATE_CERTAIN: i32 = 10_000;

/// Whether a hit on `target` counts for `trigger`.
pub fn counts_on(trigger: &MagicTrigger, target: UnitRef) -> bool {
    match trigger.charge_type {
        EMagicTriggerChargeType::TriggerTargetPlayerOnly => matches!(target, UnitRef::Player(_)),
        EMagicTriggerChargeType::TriggerTargetMonsterOnly => matches!(target, UnitRef::Npc(_)),
        EMagicTriggerChargeType::TriggerCaster | EMagicTriggerChargeType::TriggerTarget => true,
        _ => false,
    }
}

/// What a fired trigger does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Fired {
    /// Every charge of the target goes.
    pub clears_target: bool,
    /// The skill cast at the target.
    pub executes: Option<MagicId>,
}

impl Fired {
    /// What firing `trigger` does (module documentation).
    pub fn of(trigger: &MagicTrigger) -> Self {
        use EMagicTriggerExecutionTypes as Type;
        let clears_target = matches!(
            trigger.execution_type,
            Type::ExecutionClearTarget
                | Type::ExecutionTargetClearAndBasicAttack
                | Type::ExecutionTargetClearAndArcherAttack
                | Type::ExecutionTargetClearAndMagicAttack
                | Type::ExecutionTargetClearAndBuffDebuff
                | Type::ExecutionTargetClearAndRecover
        );
        let casts = matches!(
            trigger.execution_type,
            Type::ExecutionBasicAttack
                | Type::ExecutionArcherAttack
                | Type::ExecutionMagicAttack
                | Type::ExecutionBuffDebuff
                | Type::ExecutionRecover
        ) || (clears_target && trigger.execution_type != Type::ExecutionClearTarget);
        Self {
            clears_target,
            executes: trigger.executed_magic.filter(|_| casts),
        }
    }
}

/// A skill a fired trigger casts in the next tick's compute (no magic is computed in apply, R-ARCH-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Execution {
    /// Whose trigger fired.
    pub caster: UnitRef,
    /// The executed skill.
    pub magic: MagicId,
    /// Whom the last counted hit met.
    pub target: UnitRef,
}

/// The effects of `execution` (compute): the skill's announcement and its rows on the target, without
/// costs, cooldown or a result, which nobody asked for. Nothing when either side is gone or dead or the
/// target is no enemy any more.
pub fn execute(view: &InstanceView<'_>, execution: &Execution, now: Instant) -> Vec<Effect> {
    let Execution {
        caster: who,
        magic,
        target,
    } = *execution;
    let content = view.content();
    let (Some(def), Some(unit), Some(mut fields)) = (
        content.magic.get(magic),
        view.unit(who),
        fields_of(view, who),
    ) else {
        return Vec::new();
    };
    fields.rune_critical_ready_at = unit.combat.rune_critical_ready_at;
    let owner = match who {
        UnitRef::Player(id) => view.player(id).map(|p| &p.player),
        _ => None,
    };
    let caster = Caster {
        who,
        unit,
        owner,
        fields: &fields,
    };
    if fields.is_dead() || gates::enemy(&caster, target, view).is_err() {
        tracing::debug!(
            magic_id = magic.0,
            ?target,
            "a trigger's skill meets nobody"
        );
        return Vec::new();
    }
    let inputs = LandingInputs {
        view,
        caster: &caster,
        settings: MagicSettings::from_mechanics(&content.mechanics),
        combat: CombatSettings::from_mechanics(&content.mechanics),
        now,
        item_slot: None,
    };
    let plan = CastPlan {
        target: Resolved::Single(target),
        cast_bar: false,
        timing: None,
        opened_at: None,
        point: None,
    };
    let mut streams = unit.streams;
    let before = streams;
    let arrow = matches!(def.first, Some(MagicEffect::Arrow(_)));
    let mut effects = vec![if arrow {
        Effect::AnnounceArrow {
            caster: who,
            magic,
            target: Some(target),
        }
    } else {
        Effect::AnnounceCast {
            caster: who,
            magic,
            phase: MagicOpcodeBluePrint::MagicCasting,
            target: Some(target),
            location: Vec3::ZERO,
        }
    }];
    for row in [&def.first, &def.second].into_iter().flatten() {
        // An arrow of a trigger was not paid: it lands without the ledger of the paid ones.
        let landed = if matches!(row, MagicEffect::Arrow(_)) {
            weapon_hit(&inputs, def, target, false, &mut streams).map(|hit| vec![hit])
        } else {
            row_effects(&inputs, def, row, &plan, &mut streams)
        };
        match landed {
            Ok(rows) => effects.extend(rows),
            Err(refusal) => {
                tracing::debug!(
                    magic_id = magic.0,
                    ?refusal,
                    "row of a trigger's skill refused"
                );
            }
        }
    }
    riders::hidden_rows(&inputs, def, plan.target, &mut streams, &mut effects);
    effects.push(Effect::ReplayStreams {
        unit: who,
        before,
        after: streams,
    });
    effects
}

/// Whether firing `trigger` does something ([`Fired::of`]): it clears the target's charges or casts a skill
/// at it. The skill matrix reads it ([`crate::audit`], K224).
pub fn executes(trigger: &MagicTrigger) -> bool {
    let fired = Fired::of(trigger);
    fired.clears_target || fired.executes.is_some()
}

/// The charges of one trigger of a unit.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ChargeState {
    /// The counted hits.
    pub count: i32,
    /// When the first counted hit came.
    pub first_at: Instant,
    /// When the last counted hit came.
    pub last_at: Instant,
}

/// What one hit did to a trigger's charges.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ChargeOutcome {
    /// The hit came inside the charge cooldown of the last counted hit: not counted.
    Ignored,
    /// The hit was counted; the trigger now holds this many charges.
    Charged(i32),
    /// The hit reached `required_charge_count`: the trigger fires and its charges are cleared.
    Fired,
}

/// The charges of a unit, by trigger.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Charges {
    by_base: BTreeMap<MagicTriggerId, ChargeState>,
}

impl Charges {
    /// The charges of `base`, if any.
    pub fn get(&self, base: MagicTriggerId) -> Option<ChargeState> {
        self.by_base.get(&base).copied()
    }

    /// Counts a hit of `trigger` at `at` (apply).
    pub fn charge(&mut self, trigger: &MagicTrigger, at: Instant) -> ChargeOutcome {
        let base = trigger.base_id;
        let mut state = match self.by_base.get(&base).copied() {
            Some(s) if at.saturating_duration_since(s.first_at) > trigger.charge_lifetime => {
                ChargeState {
                    count: 0,
                    first_at: at,
                    last_at: at,
                }
            }
            Some(s) if at.saturating_duration_since(s.last_at) < trigger.charge_cooldown => {
                return ChargeOutcome::Ignored;
            }
            Some(s) => s,
            None => ChargeState {
                count: 0,
                first_at: at,
                last_at: at,
            },
        };
        state.count = state.count.saturating_add(1);
        state.last_at = at;
        if state.count >= trigger.required_charge_count {
            self.by_base.remove(&base);
            return ChargeOutcome::Fired;
        }
        self.by_base.insert(base, state);
        ChargeOutcome::Charged(state.count)
    }

    /// Drops every charge and names the triggers that held one.
    pub fn take(&mut self) -> Vec<MagicTriggerId> {
        std::mem::take(&mut self.by_base).into_keys().collect()
    }

    /// Drops every charge (a death: `reset_charge_after_death`).
    pub fn clear(&mut self) {
        self.by_base.clear();
    }

    /// `true` if no trigger holds a charge.
    pub fn is_empty(&self) -> bool {
        self.by_base.is_empty()
    }
}
