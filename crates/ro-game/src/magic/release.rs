//! c2s 0x21, the release of an arrow skill (plan Phase 3 Task 25b; G-P3-81; `blk3` R3-06
//! "projectile leg", `FMMOClinetSocket_Send0x21_MagicAttackArrow` `0x14566AFC0`): the client sends it
//! when it fires a `Type1` 2 skill, after the c2s 0x19 phase 1 that opened the cast:
//! `0x21/0x01 [i32 skill_id][u64 target_actor_id][u8 target_realm]` at an aimed target, or
//! `0x21/0x02 [i32 skill_id]` without one. It carries no damage and no arrow count: it reports the
//! shot, never the hit. Compute phase only (R-ARCH-2).
//!
//! The release is the cast's landing: [`super::validate`] at [`CastStage::Land`] (the open cast of
//! the skill, the class, the cooldown, the arrows, the MP, the reach), then [`type2::release`]. A
//! refused release is answered with s2c 0x20 and charges nothing; a request the client never sends
//! (an unknown skill, a skill that is no player's, a skill that is not an arrow skill, another class's skill,
//! a release without an open cast) is also a typed violation (R-SEC-3). A release without a target
//! pays as one with a target and lands nothing (registered guess: the server has no collision to find
//! what an unaimed arrow meets, D-5).

use std::time::Instant;

use ro_content::MagicId;
use ro_protocol::enums::{ReplicationType, SkillFailedType};
use ro_protocol::tcp::ServerPlayerMagicAttackArrowTargeted;

use super::active::castable;
use super::cast::{CastStage, CastTarget, Caster, TYPE_ARROW, validate};
use super::landing::LandingInputs;
use super::report::RefusalReport;
use super::settings::MagicSettings;
use super::type2;
use crate::combat::CombatSettings;
use crate::combat::attack::resolve_target;
use crate::combat::stats::player_fields;
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// One c2s 0x21 request, decoded: 0x21/0x01 names its target, 0x21/0x02 has none.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ArrowRelease {
    /// `skill_id`: the released skill.
    pub skill_id: i32,
    /// `target_actor_id` and `target_realm` of 0x21/0x01; `None` for 0x21/0x02.
    pub target: Option<(u64, ReplicationType)>,
}

/// A violation of `player`'s client on c2s 0x21.
fn violation(player: &InstancePlayer, detail: &'static str) -> Effect {
    Effect::Violation(Violation {
        kind: ViolationKind::UnexpectedMessage,
        severity: Severity::Low,
        context: ViolationContext {
            character: Some(player.player.character),
            opcode: Some(ServerPlayerMagicAttackArrowTargeted::OPCODE),
            detail,
        },
    })
}

/// The refusal reply of `magic` to the player `id`.
fn refused(id: PlayerId, magic: MagicId, failed: SkillFailedType) -> Effect {
    Effect::CastResult {
        caster: UnitRef::Player(id),
        magic,
        refusal: Some(failed),
    }
}

/// c2s 0x21 of the player `id` (module documentation).
pub fn on_release(
    view: &InstanceView<'_>,
    id: PlayerId,
    placed: &InstancePlayer,
    release: ArrowRelease,
    now: Instant,
) -> Vec<Effect> {
    let mut out = Vec::with_capacity(4);
    let who = UnitRef::Player(id);
    let player = &placed.player;
    let magic = MagicId(release.skill_id);
    let content = view.content();
    // The skill bar plays no part (K221); `validate` asks whether the skill is active.
    let def = content.magic.get(magic).filter(|def| {
        def.base.first_effect_type == TYPE_ARROW
            && castable(player, content, def, view.unix_s()).is_ok()
    });
    let Some(def) = def else {
        tracing::debug!(
            character_id = player.character.0,
            magic_id = magic.0,
            "arrow release refused: no arrow skill of a player"
        );
        out.push(violation(
            placed,
            "arrow release of a skill that is unknown, no player's or not an arrow skill",
        ));
        out.push(refused(id, magic, SkillFailedType::UnknowFailed));
        return out;
    };
    let target = match release.target {
        Some((actor, realm)) => match resolve_target(view, realm, actor) {
            Some(unit) if unit == who => CastTarget::Caster,
            Some(unit) => CastTarget::Unit(unit),
            None => CastTarget::Unknown,
        },
        None => CastTarget::Aimless,
    };
    let mut fields = player_fields(player, &content.items);
    fields.rune_critical_ready_at = player.unit.combat.rune_critical_ready_at;
    let caster = Caster {
        who,
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    let result = validate(&caster, def, target, CastStage::Land, view, now);
    // The release closes the open cast, released or refused: a refusal here, a release at its apply,
    // which judges and takes the cast it was planned with (Task 25b review I-1).
    if result.is_err() && player.unit.combat.open_cast.is_some() {
        out.push(Effect::CloseCast {
            unit: who,
            timed_out: false,
        });
    }
    match result {
        Err(refusal) => {
            let report = RefusalReport::of(view, &caster, target, now);
            tracing::debug!(
                character_id = player.character.0,
                magic_id = magic.0,
                refusal = refusal.as_str(),
                distance_m = report.distance_m,
                way_cm = report.way_cm,
                since_open_ms = report.since_open_ms,
                moving = player.unit.motion.is_moving(),
                "arrow release refused"
            );
            if refusal.is_impossible() {
                out.push(violation(
                    placed,
                    "arrow release the client never sends (class, points, no open cast)",
                ));
            }
            if let Some(action) = refusal.punished() {
                out.push(Effect::PunishedNotice { player: id, action });
            }
            out.push(refused(id, magic, refusal.failed_type()));
        }
        Ok(plan) => {
            let inputs = LandingInputs {
                view,
                caster: &caster,
                settings,
                combat: CombatSettings::from_mechanics(&content.mechanics),
                now,
                item_slot: None,
            };
            out.push(type2::release(&inputs, def, &plan));
            if let Some(timing) = plan.timing.filter(|t| t.early) {
                tracing::debug!(
                    character_id = player.character.0,
                    magic_id = magic.0,
                    elapsed_ms = u64::try_from(timing.elapsed.as_millis()).unwrap_or(u64::MAX),
                    nominal_ms = u64::try_from(timing.nominal.as_millis()).unwrap_or(u64::MAX),
                    "arrow released sooner than the bow can be drawn"
                );
                out.push(violation(
                    placed,
                    "arrow released sooner than the lenient bound of its cast time (logged; lands)",
                ));
            }
        }
    }
    out
}
