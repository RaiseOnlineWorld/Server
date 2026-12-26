//! The landing of a cast (plan Phase 3 Task 25; study S19, `magst` §2.2 steps a–i), computed against
//! the tick's state and applied as one [`Effect::CastLanding`]. **Its apply is the judge of the
//! costs** (review I-1, I-5): the cooldown, the MP and the item are checked against the state as it
//! is then (a landing of the same tick, a sale, a destroy or a move of the stack may have taken them);
//! if one fails, the landing is answered with s2c 0x20 and nothing changes; else the item is taken
//! first (in memory only, K173 (1): no job per use), the MP is charged and the effects apply, so
//! that neither an item nor an effect is lost or given twice:
//!
//! the announcement (s2c 0x19) → charge the MP (s2c 0x08/0x01) → the first effect type; if it
//! refuses, stop: no cooldown, no item, no second effect, and the MP stays spent → stamp the cooldown
//! (`Effect::StartCooldown`: `ReCastTime` less `CooldownGracePercent`, a potion's exactly
//! ([`super::potion`]), at the landing only, which also closes G-P3-20) → the second effect type, whose refusal is ignored → the rows the skill does not
//! name (the hidden stun row, found by `magic_id`) → the item's records (the Consume, D-1, consumed
//! also when the effect was resisted; [`LandingItem`]) → the result s2c 0x20, last. A resist or a
//! miss still costs MP, item and cooldown (`guessed (HDKO)`).
//!
//! A type-4 row (Task 28) lands as one [`Effect::ApplyBuff`] per victim ([`crate::buff::plan`]). A
//! buff of a kind already active on a single target is refused before any charge: by gate 8 of the
//! validation, and again by the apply-time judge ([`BuffGate`]), since a landing of the same tick
//! may have made it active.
//!
//! The compute's draws on the caster's streams are replayed once, by the landing's own
//! [`Effect::ReplayStreams`]; a [`Effect::SkillHit`] carries none (review I-4, K141 porting rule 5).
//! A caster without an owning player pays no MP (review I-3; gate 12 judges only a player's).
//!
//! Every effect's apply arm writes its own record. A weapon skill's own MP record follows the result
//! (K12: the instant weapon skill that kills sends s2c 0x19, 0x14, 0x34, 0x15/0x02, 0x20, 0x08/0x01 in
//! one frame); every other skill's precedes the effect records (`Sprint`: 0x19, 0x08/0x01, 0x13/0x02,
//! 0x23, 0x20).

use std::time::Instant;

use ro_content::{MagicDef, MagicEffect, MagicId};
use ro_protocol::enums::{MagicOpcodeBluePrint, SkillFailedType};

use ro_util::ItemId;

use super::cast::{CastPlan, Caster, Resolved, TYPE_ARROW, TYPE_MELEE, deals_magic_damage};
use super::costs::{ReleaseInputs, release_costs};
use super::riders;
use super::row_effects::row_effects;
use super::settings::MagicSettings;
use super::type3::VitalRefusal;
use crate::buff::{BuffEnd, BuffType, is_debuff};
use crate::combat::CombatSettings;
use crate::effect::Effect;
use crate::instance::InstanceView;
use crate::item::SlotRef;
use crate::unit::{PlayerId, UnitRef};

/// One cast's landing, judged again at apply (module documentation).
#[derive(Debug, Clone, PartialEq)]
pub struct Landing {
    /// Who casts.
    pub caster: UnitRef,
    /// The skill.
    pub magic: MagicId,
    /// When the request was judged.
    pub at: Instant,
    /// The MP the landing charges (0 for an arrow skill, which pays at its release, and for a caster
    /// without an owning player).
    pub mana_cost: i32,
    /// The item the landing consumes, judged with the cooldown and the MP.
    pub item: Option<LandingItem>,
    /// The buff of a single target the judge checks again (Task 28): refused before any charge when
    /// its kind became active.
    pub buff_gate: Option<BuffGate>,
    /// The landing revives its dead caster (Task 31, type-5 kind 4): the judge wants the caster
    /// dead instead of alive.
    pub revives_caster: bool,
    /// The effects of the landing in order, applied when the judge passes.
    pub effects: Vec<Effect>,
    /// The open cast the landing takes (its `opened_at`; Task 25b review I-1): the judge refuses
    /// the landing unless the caster still holds that open cast, and takes it, so that one open cast
    /// lands once even when its landing request comes twice in one tick.
    pub open_cast: Option<Instant>,
    /// An arrow release (Task 25b): the judge refuses it within the archery release floor and
    /// stamps the floor when it passes.
    pub release: bool,
}

/// A single target's buff of a landing (Task 28): the apply-time judge refuses the landing when the
/// target holds the kind by then (or a slow meets a speed-up), so that nothing is charged.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BuffGate {
    /// The target.
    pub target: UnitRef,
    /// The buff's kind.
    pub kind: BuffType,
    /// A debuff refreshes and is never refused.
    pub debuff: bool,
}

/// The item a landing consumes (`UseItem` × `FlySkillConsume`'s count): planned at apply against the
/// inventory as it is then, as one Consume transaction with [`crate::item::TxnNotice::Rob`] (the
/// record of the official potions, `UpdateInventoryNativeRobItemClinet` per stack), carried out in
/// memory only (K173 (1): no job per use, [`crate::item::consumed`]); a plan or a take that fails
/// refuses the whole landing (review I-1, I-2, I-5).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LandingItem {
    /// The owner of the inventory.
    pub player: PlayerId,
    /// The item.
    pub item: ItemId,
    /// The pieces.
    pub count: u32,
    /// The stack a bag use names ([`Effect::CastItemMagic`]); `None`: the lowest free stacks
    /// (c2s 0x19 names the magic only).
    pub slot: Option<SlotRef>,
    /// The index of [`Landing::effects`] before which the Consume's records go.
    pub records_at: usize,
}

/// Why a row's effect refuses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum EffectRefusal {
    /// A type-3 row refused (content outside its arithmetic, a direct type that is not built).
    Vital(VitalRefusal),
    /// The single target is gone.
    TargetGone,
    /// The damage body is outside its domain.
    Overflow,
    /// A buff of the kind is active on the single target (gate 8; Task 28).
    BuffActive,
    /// A row of types 5 to 9 or 18 this server does not execute (Task 31).
    NotBuilt(super::unbuilt::Unbuilt),
    /// A revive's target lives (Task 31: a resurrection skips the living).
    TargetAlive,
    /// The target is dead (Task 31: a cure skips a corpse; a dead target is not warped).
    TargetDead,
    /// The target is not affected (Task 31: a player by a taunt or a sleep, a sleepless monster).
    Immune,
    /// A warp to the resurrection point inside the town return's reason 2 window (Task 31; damage taken, P9-150).
    TownWindow,
    /// A warp or a placed actor without a destination (Task 31).
    NoDestination,
    /// The level allows no teleport skill (Phase 5 Task 5c).
    TeleportOff,
    /// The caster holds its most placed actors (Task 31).
    LiveCap,
    /// A mount or pet skill of a caster that holds no living registered entry of it (Phase 4 Task 13,
    /// [`crate::animal`]).
    NoAnimal,
    /// The target wears nothing that misses durability (Phase 4 Task 37).
    NothingToRepair,
}

/// What a landing reads besides the cast.
pub struct LandingInputs<'v, 'c> {
    /// The instance.
    pub view: &'v InstanceView<'v>,
    /// The caster.
    pub caster: &'c Caster<'c>,
    /// The magic settings.
    pub settings: MagicSettings,
    /// The combat settings.
    pub combat: CombatSettings,
    /// The tick's time.
    pub now: Instant,
    /// The stack a bag use names ([`Effect::CastItemMagic`]): the landing consumes from it.
    pub item_slot: Option<SlotRef>,
}

/// The effects of the landing of `def` planned as `plan` (module documentation): the
/// [`Effect::CastLanding`].
pub fn land(inputs: &LandingInputs<'_, '_>, def: &MagicDef, plan: &CastPlan) -> Effect {
    let caster = inputs.caster;
    let view = inputs.view;
    let base = &def.base;
    let magic = base.magic_id;
    let mut streams = caster.unit.streams;
    let before = streams;
    let mut effects = Vec::with_capacity(8);
    let player = match caster.who {
        UnitRef::Player(id) => Some(id),
        _ => None,
    };
    let arrow_row = view.content().magic.type2_row_of(magic);
    // A `Type1` 2 skill pays at its release on the 0x21 path ([`super::type2::release`], Task 25b),
    // never through this landing. The six arrow-area skills (`Type1` 3) land on c2s 0x19 and pay here
    // (review I-2).
    let arrow = base.first_effect_type == TYPE_ARROW;
    let weapon_skill = base.first_effect_type == TYPE_MELEE;
    // The announcement: an instant skill's phase 1 at its only request; a cast-bar damage spell's
    // phase 3 at its landing (the open announced phase 1), also that of `Stunning Bolt`, whose type-3 row
    // holds no damage while its arrows deal some (as `Arrow Shower`'s; guessed).
    let single = match plan.target {
        Resolved::Single(unit) if unit != caster.who => Some(unit),
        _ => None,
    };
    let announce = if !plan.cast_bar {
        Some(Effect::AnnounceCast {
            caster: caster.who,
            magic,
            phase: MagicOpcodeBluePrint::MagicCasting,
            target: single,
            location: glam::Vec3::ZERO,
        })
    } else if deals_magic_damage(def) || crate::combat::skill_damage::is_arrow_area_skill(magic.0) {
        let location = match plan.target {
            Resolved::Area(point) => point,
            Resolved::Single(_) | Resolved::Party | Resolved::Aimless => glam::Vec3::ZERO,
        };
        Some(Effect::AnnounceCast {
            caster: caster.who,
            magic,
            phase: MagicOpcodeBluePrint::MagicEffecting,
            target: single,
            location,
        })
    } else {
        None
    };
    // `Fresh Mind` (kind 23, `m_bInstantCast`): the next class skill with a cooldown stamps none and
    // ends the entry (guessed: which skill spends it).
    let instant = caster
        .unit
        .buffs
        .get(BuffType::INSTANT_CAST)
        .filter(|_| base.class.is_some() && !base.cooldown.is_zero())
        .map(|entry| entry.magic);
    let costs = release_costs(
        base,
        arrow_row,
        ReleaseInputs {
            cooldown_stamp_on: inputs.settings.cooldown_stamp_on,
            instant_cast: instant.is_some(),
        },
    );
    // An arrow skill pays its MP, its arrows and its cooldown at the release; a caster without an
    // owning player pays no MP (gate 12 judges only a player's: a monster's MP stays 0 while
    // `npc_stat.maximum_mana` is unobserved; review I-3, registered).
    let mana_cost = if arrow || caster.owner.is_none() {
        0
    } else {
        costs.mana
    };
    let first = def
        .first
        .as_ref()
        .map(|row| row_effects(inputs, def, row, plan, &mut streams));
    // A first effect that refuses is announced by no s2c 0x19: the three refused potions of D4-D
    // (offline §7.3) are 3 of its 7 casts, and it holds 4 s2c 0x19 (registered guess).
    if !matches!(first, Some(Err(_))) {
        effects.extend(announce);
    }
    if let Some(id) = player
        && mana_cost != 0
        && !weapon_skill
    {
        effects.push(Effect::SendOwnMana { player: id });
    }
    match first {
        Some(Err(refusal)) => {
            tracing::debug!(
                magic_id = magic.0,
                ?refusal,
                "cast landed; its first effect refused"
            );
            effects.push(Effect::ReplayStreams {
                unit: caster.who,
                before,
                after: streams,
            });
            effects.push(Effect::CastResult {
                caster: caster.who,
                magic,
                refusal: Some(SkillFailedType::UnknowFailed),
            });
            if let Some(id) = player
                && mana_cost != 0
                && weapon_skill
            {
                effects.push(Effect::SendOwnMana { player: id });
            }
            return Effect::CastLanding(Box::new(Landing {
                caster: caster.who,
                magic,
                at: inputs.now,
                mana_cost,
                item: None,
                buff_gate: None,
                revives_caster: super::types::revives_caster(def),
                effects,
                open_cast: plan.opened_at,
                release: false,
            }));
        }
        Some(Ok(rows)) => effects.extend(rows),
        None => {}
    }
    if let Some(entry) = instant.filter(|_| !arrow) {
        effects.push(Effect::RemoveBuff {
            unit: caster.who,
            kind: BuffType::INSTANT_CAST,
            magic: entry,
            reason: BuffEnd::Spent,
        });
    }
    if let Some(cooldown) = costs.cooldown.filter(|_| !arrow) {
        let stamped = super::potion::stamped(def, cooldown, inputs.settings.cooldown_grace_percent);
        effects.push(Effect::StartCooldown {
            unit: caster.who,
            magic,
            until: crate::deadline::lock_until(inputs.now, stamped),
        });
    }
    if let Some(row) = &def.second {
        match row_effects(inputs, def, row, plan, &mut streams) {
            Ok(rows) => effects.extend(rows),
            Err(refusal) => {
                tracing::debug!(
                    magic_id = magic.0,
                    ?refusal,
                    "second effect refused: ignored"
                );
            }
        }
    }
    riders::hidden_rows(inputs, def, plan.target, &mut streams, &mut effects);
    // The item: judged and consumed at apply with the cooldown and the MP (module documentation).
    let item = match (player, costs.item) {
        (Some(id), Some((item, count))) if !arrow && caster.owner.is_some() => Some(LandingItem {
            player: id,
            item,
            count,
            slot: inputs.item_slot,
            records_at: effects.len(),
        }),
        _ => None,
    };
    effects.push(Effect::ReplayStreams {
        unit: caster.who,
        before,
        after: streams,
    });
    effects.push(Effect::CastResult {
        caster: caster.who,
        magic,
        refusal: None,
    });
    if let Some(id) = player
        && mana_cost != 0
        && weapon_skill
    {
        effects.push(Effect::SendOwnMana { player: id });
    }
    Effect::CastLanding(Box::new(Landing {
        caster: caster.who,
        magic,
        at: inputs.now,
        mana_cost,
        item,
        buff_gate: buff_gate(def, plan),
        revives_caster: super::types::revives_caster(def),
        effects,
        open_cast: plan.opened_at,
        release: false,
    }))
}

/// The buff gate of a landing (Task 28): the first type-4 row of a single-target cast.
fn buff_gate(def: &MagicDef, plan: &CastPlan) -> Option<BuffGate> {
    let Resolved::Single(target) = plan.target else {
        return None;
    };
    [&def.first, &def.second]
        .into_iter()
        .find_map(|row| match row {
            Some(MagicEffect::Buff(row)) => Some(BuffGate {
                target,
                kind: BuffType(row.buff_type),
                debuff: is_debuff(row),
            }),
            _ => None,
        })
}
