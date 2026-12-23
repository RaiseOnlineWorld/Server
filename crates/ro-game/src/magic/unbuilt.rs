//! The rows of effect types 5 to 9 and 18 that this server does not execute (plan Phase 3 Task 31;
//! `magst` §3.5–3.10, §7 item 8): a skill whose **first** effect is such a row is refused at both
//! phases before anything is charged ([`super::cast::validate`] gate 0, `failed_type` 0, registered
//! guess as for Task 25's legs), so that no cast reports success, or charges, for nothing; a
//! **second** effect of such a row refuses at the landing ([`super::types::effects`] asks
//! [`of_row`] first) and is skipped there (logged), as every refused second effect. Each reason has
//! a register line (`docs/phase-3/guessed-values.md`, gap list).

use ro_content::{MagicDef, MagicEffect, MagicTable};

use super::type8::is_party;
use super::{type3, type5, type7, type8, type9, type18};
use crate::buff::{BuffType, columns};

/// Why a row is not executed.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Unbuilt {
    /// A type-5 kind outside 3, 4 and 7 (KO's kinds 1, 2 and 6 do not exist in Rise; kind 5 stands
    /// only on a row without a skill).
    CureKind,
    /// The self revive of a scroll (type-5 kind 4, `Resurrection Scroll`; fix round 2): the dead
    /// dialog's scroll path calls the stripped native `Regene(regene_type, MagicId)`, no net function
    /// (absent from the class net cache), so no request of it reaches the server (G-P3-134). Its
    /// revive ([`crate::effect::Effect::SkillRevive`]) is built and kept behind this gate.
    SelfRevive,
    /// Type 6, a transformation: no Rise skill names it (one row, every stat 0); KO's class mask and
    /// item rules are not taken, and G-P3-18 (`SpeedSource::Transform`) stays unwired (K96).
    Transform,
    /// A type-7 `target_change` outside 1 (taunt) and 2 (sleep).
    ControlKind,
    /// A type-8 warp that needs a party (12, 15, 35, and 1, 25 and 26 with a party moral): parties
    /// are Phase 6.
    PartyWarp,
    /// `Blood Sacrifice` (type-3 direct type 115 with a party moral): "heals the selected party member".
    /// Without parties its target would be the caster, who would give 80 % of its HP for half of it.
    PartySacrifice,
    /// A class skill whose buff does nothing here (`Warrior's Surge` 220, `Confuse` 215): it would take MP
    /// and the cooldown for an icon (Phase 4 Task 38c).
    BuffKind,
    /// The event jump (`warp_type` 59): with its event.
    EventWarp,
    /// A type-8 `warp_type` without a Rise row.
    WarpKind,
    /// A type-9 state without a Rise row (KO's 3 and 7 to 13).
    StealthState,
    /// A placed actor (type-18 action 1) that no row holds the numbers of (SK-1: neither an effect
    /// skill nor a gate, [`super::type18::placement`]; `Healing Circle`, `Whirlwind`, `Shield`, …;
    /// G-P3-135): refused before any charge rather than charged for nothing (fix round 2, review m-3,
    /// controller ruling).
    PlacedActor,
    /// The monster summon (type-18 action 10, `Sigil of Monster Summon`, "summons random boss
    /// monsters"): which monsters is in no Rise table (its `action_id` is 1; G-P3-136).
    Summon,
    /// Type-18 action 255 (`Mark the Weakling`, open) or an action without a Rise row.
    OpenAction,
}

impl Unbuilt {
    /// The log value.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::CureKind => "cure_kind_not_built",
            Self::SelfRevive => "self_revive_without_a_carrier",
            Self::PlacedActor => "placed_actor_without_its_numbers",
            Self::Transform => "transform_not_built",
            Self::ControlKind => "control_kind_not_built",
            Self::PartyWarp => "party_warp_until_phase_6",
            Self::PartySacrifice => "party_sacrifice_until_phase_6",
            Self::BuffKind => "buff_kind_not_built",
            Self::EventWarp => "event_warp_not_built",
            Self::WarpKind => "warp_kind_not_built",
            Self::StealthState => "stealth_state_not_built",
            Self::Summon => "monster_summon_not_built",
            Self::OpenAction => "open_action_not_built",
        }
    }
}

/// Why `row` of the skill `def` is not executed; `None` for a row this server executes (and for
/// the types 1 to 4, which Task 25 judges, but for the sacrifice for a party member). `magic` holds
/// what a placed actor does.
pub fn of_row(row: &MagicEffect, def: &MagicDef, magic: &MagicTable) -> Option<Unbuilt> {
    let moral = def.base.target;
    match row {
        MagicEffect::Cure(row) => match type5::Kind::of(row) {
            None => Some(Unbuilt::CureKind),
            Some(type5::Kind::SelfRevive) => Some(Unbuilt::SelfRevive),
            Some(type5::Kind::Resurrect | type5::Kind::Cure) => None,
        },
        MagicEffect::Transform(_) => Some(super::type6::refusal()),
        MagicEffect::Control(row) => (!type7::is_built(row)).then_some(Unbuilt::ControlKind),
        MagicEffect::Warp(row) => type8::Warp::of(row, moral).err(),
        MagicEffect::Stealth(row) => (!type9::is_built(row)).then_some(Unbuilt::StealthState),
        MagicEffect::Actor(row) => match type18::Action::of(row) {
            Ok(type18::Action::PlacedActor) => type18::placement(def, row, magic).err(),
            Ok(_) => None,
            Err(unbuilt) => Some(unbuilt),
        },
        MagicEffect::Vital(row) => {
            (type3::is_health_sacrifice(row) && is_party(moral)).then_some(Unbuilt::PartySacrifice)
        }
        MagicEffect::Melee(_) | MagicEffect::Arrow(_) | MagicEffect::Buff(_) => None,
    }
}

/// Why the first effect of `def` is not executed (gate 0).
pub fn first(def: &MagicDef, magic: &MagicTable) -> Option<Unbuilt> {
    if let Some(MagicEffect::Buff(row)) = &def.first
        && def.base.class.is_some()
        && columns(BuffType(row.buff_type)).is_none()
    {
        return Some(Unbuilt::BuffKind);
    }
    def.first.as_ref().and_then(|row| of_row(row, def, magic))
}
