//! The requests of a cast (plan Phase 3 Task 25; D-11): c2s 0x19 of a player, the skill-lock
//! release c2s 0x16, and the casts the instance queues for the next tick (an item's use, a monster's
//! cast). Compute phase only: the results are effects (R-ARCH-2).
//!
//! **The client drives the phases** (D-11; `MagicOpcodeBluePrint`: 1 casting, 3 effecting). An
//! instant skill sends one request with phase 1, which lands it; a cast-bar skill sends phase 1,
//! which opens the cast ([`Effect::OpenCast`], nothing charged, the phase announced to the caster and
//! its observers), and phase 3 when its own cast bar ends, which lands it. The server never lands a
//! cast by itself. A phase-3 request without an open cast or of another skill is refused and recorded
//! (a guess: on one ordered TCP stream the phase-1 request always precedes it).
//!
//! **An arrow skill** (`Type1` 2, Task 25b) opens on its phase 1 whatever its cast time and lands on
//! its release, c2s 0x21 ([`super::release`]); a c2s 0x19 landing of it (phase 3 at the end of its
//! cast bar) lands nothing and is answered by nothing, the cast staying open for the release
//! (registered guess: whether the owning client sends it is R3-06's open P7).
//!
//! **Decoding (G-P3-32, R-PROTO-7):** a phase other than 1 and 3, the cast modes 3 (`BosYolla`) and 4
//! (`PartyId`; the client never sends either: it folds them into mode 2 with the zero point and
//! mode 1 with the party member as the target, P9-145, `docs/phase-9/re-p9-145-0x19-modes-3-4.md`),
//! and a location that is not finite (mode 2's point, or mode 1's Location vector, E2E-A m-2) are
//! malformed: a violation, no reply. **Targets** (pre-flight M2):
//! mode 1 names an actor (the caster's own id means self); its Location vector, when not the zero
//! point, is where a place-chosen area skill falls ([`aimed_ground`]); mode 2 a point (the zero
//! point of every decoded self cast means self; an area skill always becomes a ground cast). Every refused request is answered with s2c 0x20 (`magst` H-8: a guess); a request
//! the client never sends (an unknown skill, a skill that is not active or no player's
//! ([`super::active`], K221), a landing without an open cast) is also a typed violation (R-SEC-3).

use std::time::Instant;

use glam::Vec3;
use ro_content::{MagicDef, MagicId};
use ro_protocol::TcpMessage;
use ro_protocol::enums::{MagicOpcodeBluePrint, MagicSendType, ReplicationType, SkillMoral};
use ro_protocol::tcp::{SendRemoveSkillLock, SkillCast};

use super::active::castable;
use super::cast::{
    CastRefusal, CastStage, CastTarget, CastTiming, Caster, Resolved, TYPE_ARROW, has_cast_bar,
    is_area, open_expiry, validate,
};
use super::landing::{LandingInputs, land};
use super::report::RefusalReport;
use super::settings::MagicSettings;
use super::state::OpenCast;
use crate::combat::CombatSettings;
use crate::combat::attack::{fields_of, resolve_target};
use crate::combat::stats::player_fields;
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::item::SlotRef;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// The skill number of a c2s 0x16 whose client held no skill lock (`LockSkillID` 0).
const NO_SKILL: u32 = 0;

/// A cast the instance queued for the next tick's compute.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PendingCast {
    /// Who casts.
    pub caster: UnitRef,
    /// The skill.
    pub magic: MagicId,
    /// At whom or where.
    pub target: CastTarget,
    /// The stack a bag use names ([`Effect::CastItemMagic`]): the landing judges and consumes it
    /// (review I-5: nothing is paid before the cast is judged).
    pub item_slot: Option<SlotRef>,
}

/// A violation of `player`'s client on c2s 0x19.
fn violation(
    player: &InstancePlayer,
    kind: ViolationKind,
    severity: Severity,
    detail: &'static str,
) -> Effect {
    Effect::Violation(Violation {
        kind,
        severity,
        context: ViolationContext {
            character: Some(player.player.character),
            opcode: Some(SkillCast::OPCODE),
            detail,
        },
    })
}

/// The refusal reply of `magic` to `caster`.
fn refused(caster: UnitRef, magic: MagicId, refusal: CastRefusal) -> Effect {
    Effect::CastResult {
        caster,
        magic,
        refusal: Some(refusal.failed_type()),
    }
}

/// c2s 0x19 of the player `id` (module documentation).
pub fn on_cast(
    view: &InstanceView<'_>,
    id: PlayerId,
    placed: &InstancePlayer,
    cast: &SkillCast,
    now: Instant,
) -> Vec<Effect> {
    let mut out = Vec::with_capacity(4);
    let who = UnitRef::Player(id);
    let player = &placed.player;
    let stage_phase = cast.phase;
    if !matches!(
        stage_phase,
        MagicOpcodeBluePrint::MagicCasting | MagicOpcodeBluePrint::MagicEffecting
    ) {
        out.push(violation(
            placed,
            ViolationKind::MalformedPacket,
            Severity::Medium,
            "skill cast with a phase other than casting or effecting",
        ));
        return out;
    }
    let Some(target) = target_of(view, who, cast) else {
        out.push(violation(
            placed,
            ViolationKind::MalformedPacket,
            Severity::Medium,
            "skill cast of an uncaptured cast mode or a location that is not finite",
        ));
        return out;
    };
    let magic_id = i32::try_from(cast.skill_id).ok().map(MagicId);
    let content = view.content();
    let def = magic_id.and_then(|m| content.magic.get(m));
    let Some(def) = def else {
        tracing::debug!(
            character_id = player.character.0,
            magic_id = cast.skill_id,
            "skill cast of an unknown magic id"
        );
        out.push(violation(
            placed,
            ViolationKind::UnexpectedMessage,
            Severity::Low,
            "skill cast of an unknown magic id",
        ));
        out.push(Effect::CastResult {
            caster: who,
            magic: magic_id.unwrap_or(MagicId(0)),
            refusal: Some(ro_protocol::enums::SkillFailedType::UnknowFailed),
        });
        return out;
    };
    let target = aimed_ground(target, cast, def.base.target);
    // The skill bar plays no part (K221): what counts is whether the skill is the player's to cast.
    if let Err(refusal) = castable(player, content, def, view.unix_s()) {
        tracing::debug!(
            character_id = player.character.0,
            magic_id = def.base.magic_id.0,
            refusal = refusal.as_str(),
            "cast refused"
        );
        if refusal.is_impossible() {
            out.push(violation(
                placed,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "cast of a skill that is no player's",
            ));
        }
        out.push(refused(who, def.base.magic_id, refusal));
        return out;
    }
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    let arrow = def.base.first_effect_type == TYPE_ARROW;
    let cast_bar = has_cast_bar(def, &settings) || arrow;
    let stage = match (stage_phase, cast_bar) {
        (MagicOpcodeBluePrint::MagicCasting, true) => CastStage::Open,
        (MagicOpcodeBluePrint::MagicCasting, false) => CastStage::Land,
        (_, true) => CastStage::Land,
        (_, false) => {
            out.push(violation(
                placed,
                ViolationKind::UnexpectedMessage,
                Severity::Low,
                "phase-3 landing of an instant skill",
            ));
            out.push(refused(who, def.base.magic_id, CastRefusal::NoOpenCast));
            return out;
        }
    };
    if arrow && stage == CastStage::Land {
        tracing::debug!(
            character_id = player.character.0,
            magic_id = def.base.magic_id.0,
            "c2s 0x19 landing of an arrow skill: it lands on its release (c2s 0x21); ignored"
        );
        return out;
    }
    let target = if stage == CastStage::Land {
        aimed_at_open(target, player.unit.combat.open_cast.as_ref(), def)
    } else {
        target
    };
    let mut fields = player_fields(player, &content.items);
    fields.rune_critical_ready_at = player.unit.combat.rune_critical_ready_at;
    let caster = Caster {
        who,
        unit: &player.unit,
        owner: Some(player),
        fields: &fields,
    };
    let request = Request {
        stage,
        now,
        item_slot: None,
    };
    let (effects, early) = judge(view, &caster, def, target, request);
    out.extend(effects);
    if let Some(timing) = early {
        tracing::debug!(
            character_id = player.character.0,
            elapsed_ms = u64::try_from(timing.elapsed.as_millis()).unwrap_or(u64::MAX),
            nominal_ms = u64::try_from(timing.nominal.as_millis()).unwrap_or(u64::MAX),
            "cast landed sooner than the lenient bound of its nominal time"
        );
        out.push(violation(
            placed,
            ViolationKind::UnexpectedMessage,
            Severity::Low,
            "cast landed sooner than the lenient bound of its cast time (logged; lands)",
        ));
    }
    out
}

/// One request as [`judge`] reads it.
#[derive(Debug, Clone, Copy)]
struct Request {
    /// Which phase it is.
    stage: CastStage,
    /// The clock, read once per request.
    now: Instant,
    /// The stack a bag use names.
    item_slot: Option<SlotRef>,
}

/// Judges one request of `caster` and returns its effects (the open, the landing, or the refusal)
/// and the cast time of a landing sooner than the lenient bound.
fn judge(
    view: &InstanceView<'_>,
    caster: &Caster<'_>,
    def: &MagicDef,
    target: CastTarget,
    request: Request,
) -> (Vec<Effect>, Option<CastTiming>) {
    let Request {
        stage,
        now,
        item_slot,
    } = request;
    let content = view.content();
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    let magic = def.base.magic_id;
    let mut out = Vec::with_capacity(3);
    let mut early = None;
    let cast_bar = has_cast_bar(def, &settings);
    let result = validate(caster, def, target, stage, view, now);
    // A landing request closes the open cast, landed or refused: a refusal here, a landing at its
    // apply, which judges and takes the cast it was planned with (Task 25b review I-1).
    if result.is_err()
        && cast_bar
        && stage == CastStage::Land
        && caster.unit.combat.open_cast.is_some()
    {
        out.push(Effect::CloseCast {
            unit: caster.who,
            timed_out: false,
        });
    }
    match result {
        Err(refusal) => {
            let report = RefusalReport::of(view, caster, target, now);
            tracing::debug!(
                caster = ?caster.who,
                magic_id = magic.0,
                refusal = refusal.as_str(),
                ?stage,
                distance_m = report.distance_m,
                way_cm = report.way_cm,
                since_open_ms = report.since_open_ms,
                moving = caster.unit.motion.is_moving(),
                "cast refused"
            );
            if refusal.is_impossible()
                && let Some(owner) = caster.owner
            {
                out.push(Effect::Violation(Violation {
                    kind: ViolationKind::UnexpectedMessage,
                    severity: Severity::Low,
                    context: ViolationContext {
                        character: Some(owner.character),
                        opcode: Some(SkillCast::OPCODE),
                        detail: "skill cast the client never sends (class, points, no open cast)",
                    },
                }));
            }
            if refusal.has_line()
                && let Some(owner) = caster.owner
            {
                out.push(Effect::SendTcp {
                    unit: caster.who,
                    msg: TcpMessage::WriteLogFromServer(owner.buff_active_line()),
                });
            }
            // An item outside its levels: the client's level line names the level and the bounds.
            if refusal == CastRefusal::ItemLevel
                && let Some(owner) = caster.owner
                && let Some((minimum, maximum)) = crate::buff::gains::item_levels(def, content)
            {
                out.push(Effect::SendTcp {
                    unit: caster.who,
                    msg: TcpMessage::WriteLogFromServer(owner.item_level_line(minimum, maximum)),
                });
            }
            if let (Some(action), UnitRef::Player(player)) = (refusal.punished(), caster.who) {
                out.push(Effect::PunishedNotice { player, action });
            }
            out.push(refused(caster.who, magic, refusal));
        }
        Ok(plan) if stage == CastStage::Open => {
            // `validate` refused an open whose timeout the clock cannot hold.
            let Some(expires_at) = open_expiry(def, &settings, now) else {
                out.push(refused(caster.who, magic, CastRefusal::CastTimeOutOfRange));
                return (out, early);
            };
            out.push(Effect::OpenCast {
                unit: caster.who,
                magic,
                opened_at: now,
                expires_at,
                // A place-chosen area skill keeps the point it aimed at for its landing.
                aimed: plan.point.filter(|_| is_place_chosen(def.base.target)),
            });
            let single = match plan.target {
                Resolved::Single(unit) if unit != caster.who => Some(unit),
                _ => None,
            };
            out.push(Effect::AnnounceCast {
                caster: caster.who,
                magic,
                phase: MagicOpcodeBluePrint::MagicCasting,
                target: single,
                location: Vec3::ZERO,
            });
        }
        Ok(plan) => {
            early = plan.timing.filter(|t| t.early);
            let inputs = LandingInputs {
                view,
                caster,
                settings,
                combat: CombatSettings::from_mechanics(&content.mechanics),
                now,
                item_slot,
            };
            out.push(land(&inputs, def, &plan));
        }
    }
    (out, early)
}

/// The target of a request, normalised; `None` for a malformed request (cast mode 3 or 4, which the
/// client never sends (P9-145), or a location that is not finite).
fn target_of(view: &InstanceView<'_>, who: UnitRef, cast: &SkillCast) -> Option<CastTarget> {
    match cast.cast_mode {
        MagicSendType::Target => {
            // The Location vector after the target (E2E-A m-2): the aimed point of a skill the
            // client sends with a location, the zero vector of one it sends empty. Which skill
            // sends which is not imported (G-P3-146), so any finite vector is taken; the target
            // actor decides the cast, but a place-chosen area skill falls at the vector
            // ([`aimed_ground`]; the arrow release is c2s 0x21).
            let (x, y, z) = (
                cast.target_location_x?,
                cast.target_location_y?,
                cast.target_location_z?,
            );
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                return None;
            }
            let actor = cast.target_actor_id?;
            let registry = cast.target_registry.unwrap_or(ReplicationType::AiRep);
            Some(match resolve_target(view, registry, actor) {
                Some(unit) if unit == who => CastTarget::Caster,
                Some(unit) => CastTarget::Unit(unit),
                None => CastTarget::Unknown,
            })
        }
        MagicSendType::TargetLocation => {
            let (x, y, z) = (cast.target_pos_x?, cast.target_pos_y?, cast.target_pos_z?);
            if !(x.is_finite() && y.is_finite() && z.is_finite()) {
                return None;
            }
            if x == 0.0 && y == 0.0 && z == 0.0 {
                return Some(CastTarget::Caster);
            }
            #[expect(
                clippy::cast_possible_truncation,
                reason = "a world position in uu, f32 inside the server (spec 6.4)"
            )]
            let point = Vec3::new(x as f32, y as f32, z as f32);
            if !point.is_finite() {
                return None;
            }
            Some(CastTarget::Ground(point))
        }
        MagicSendType::BosYolla | MagicSendType::PartyId => None,
    }
}

/// Whether an area skill of `moral` falls where the player aims: every area moral but the ones
/// centred on the caster (`MORAL_SELF_AREA`) or on the target unit (the two `…TargetBased`).
fn is_place_chosen(moral: SkillMoral) -> bool {
    is_area(moral)
        && !matches!(
            moral,
            SkillMoral::MoralSelfArea
                | SkillMoral::MoralAreaFriendTargetBased
                | SkillMoral::MoralAreaEnemyTargetBased
        )
}

/// The landing target of a place-chosen area skill whose landing request names no point (play test
/// 2026-12-25: `Stunning Bolt` aimed at a marked point fell where the caster stood). The phase-1 request
/// carries the aimed point; the client's phase-3 request, sent when its own cast bar ends, may carry the
/// target block without its Location vector or mode 2's zero point. Then the area falls at the point of
/// the open cast of the same skill; a landing that names a point keeps it (the gates bound either).
fn aimed_at_open(target: CastTarget, open: Option<&OpenCast>, def: &MagicDef) -> CastTarget {
    if matches!(target, CastTarget::Ground(_)) || !is_place_chosen(def.base.target) {
        return target;
    }
    match open {
        Some(open) if open.magic == def.base.magic_id => {
            open.aimed.map_or(target, CastTarget::Ground)
        }
        _ => target,
    }
}

/// The ground cast of a place-chosen area skill (`moral`) that the client sends in mode 1: the
/// target block (the selected actor, 0 when none is selected, or the caster's own) and then the
/// Location vector, the point the player aimed at (E2E-A m-2). That vector centres the area; the
/// target block is not where it falls (play test 2026-12-23: `Stunning Bolt` fell on the caster).
/// The zero vector (a skill the client sends empty) and every other skill keep `target`. The point
/// is not trusted: the ground gate bounds it by `Range` as a mode 2 point
/// ([`super::cast::validate`] step 14).
fn aimed_ground(target: CastTarget, cast: &SkillCast, moral: SkillMoral) -> CastTarget {
    if cast.cast_mode != MagicSendType::Target || !is_place_chosen(moral) {
        return target;
    }
    let (Some(x), Some(y), Some(z)) = (
        cast.target_location_x,
        cast.target_location_y,
        cast.target_location_z,
    ) else {
        return target;
    };
    if x == 0.0 && y == 0.0 && z == 0.0 {
        return target;
    }
    #[expect(
        clippy::cast_possible_truncation,
        reason = "a world position in uu, f32 inside the server (spec 6.4)"
    )]
    let point = Vec3::new(x as f32, y as f32, z as f32);
    if point.is_finite() {
        CastTarget::Ground(point)
    } else {
        target
    }
}

/// c2s 0x16 `send_remove_skill_lock`: the player walks, and the client cuts the animation that held it.
/// It is told to the player and its observers as s2c 0x16 (observed, 11 of 11) and closes nothing:
///
/// - **With a skill**, the cast was given up. The client then sends no landing, but for one that was
///   on its way: the official server landed it 18 ms after the release, 2 of 2. So the cast stays until its
///   timeout, and [`super::rest`] refuses the landing of a caster that walked.
/// - **With 0** the client's lock holds no skill: the rest of a shot's animation after its arrow left
///   (`Typ2Lock`). It says nothing about an open cast: an archer's 0 came right after its next s2c 0x19,
///   and that shot left all the same. That the official server copies the player's own 0 is guessed (96
///   captured copies of other players' carry it).
///
/// A release of a skill that is not open, or was released before, changes and tells nothing (observed
/// once). A landing later than one state interval after the release is refused (guessed, review M-1).
pub fn on_remove_skill_lock(
    id: PlayerId,
    placed: &InstancePlayer,
    request: &SendRemoveSkillLock,
) -> Vec<Effect> {
    let open = placed.player.unit.combat.open_cast;
    let named = i32::try_from(request.skill_id).ok().map(MagicId);
    let told = Effect::EchoSkillLockRemoval {
        player: id,
        skill_id: request.skill_id,
    };
    match (open, named) {
        (Some(cast), Some(magic)) if cast.magic == magic && cast.released_at.is_none() => {
            vec![told]
        }
        _ if request.skill_id == NO_SKILL => vec![told],
        _ => {
            tracing::debug!(
                character_id = placed.player.character.0,
                skill_id = request.skill_id,
                "skill lock release of a skill that is not open"
            );
            Vec::new()
        }
    }
}

/// Whether a queued cast of `def` can land: an arrow skill lands on its release only, which a monster
/// and an item's use never send ([`on_pending`]; the skill matrix reads it, K224).
pub fn lands_queued(def: &MagicDef) -> bool {
    def.base.first_effect_type != TYPE_ARROW
}

/// A queued cast (an item's use, a monster's cast): judged and landed as the only request of an
/// instant skill, whatever its cast time (the item's use and the monster's cadence carry no phase).
pub fn on_pending(view: &InstanceView<'_>, pending: &PendingCast, now: Instant) -> Vec<Effect> {
    let content = view.content();
    let Some(def) = content.magic.get(pending.magic) else {
        tracing::debug!(
            magic_id = pending.magic.0,
            "queued cast of an unknown magic"
        );
        return Vec::new();
    };
    // An arrow skill lands only on its release, c2s 0x21 (Task 25b): a queued cast of one (a
    // monster's, an item's magic) has none and is refused before any landing (registered).
    if !lands_queued(def) {
        tracing::debug!(
            magic_id = pending.magic.0,
            "queued cast of an arrow skill: it lands on its release only"
        );
        return vec![Effect::CastResult {
            caster: pending.caster,
            magic: pending.magic,
            refusal: Some(ro_protocol::enums::SkillFailedType::UnknowFailed),
        }];
    }
    let Some(fields) = fields_of(view, pending.caster) else {
        return Vec::new();
    };
    let Some(unit) = view.unit(pending.caster) else {
        return Vec::new();
    };
    let owner = match pending.caster {
        UnitRef::Player(id) => view.player(id).map(|p| &p.player),
        _ => None,
    };
    let caster = Caster {
        who: pending.caster,
        unit,
        owner,
        fields: &fields,
    };
    let target = match pending.target {
        CastTarget::Unit(u) if u == pending.caster => CastTarget::Caster,
        CastTarget::Ground(_) if !is_area(def.base.target) => CastTarget::Caster,
        other => other,
    };
    // A queued cast has no phase: it lands at once, as an instant skill. Only a skill with a cast
    // bar needs a copy without it (review m-5: the instant skills, the potions among them, take none;
    // the chain reads the cast time from the row, `validate`'s signature).
    let settings = MagicSettings::from_mechanics(&content.mechanics);
    let copy;
    let def = if has_cast_bar(def, &settings) {
        let mut instant = def.clone();
        instant.base.cast_time = ro_content::RawCastTime(0.0);
        copy = instant;
        &copy
    } else {
        def
    };
    let request = Request {
        stage: CastStage::Land,
        now,
        item_slot: pending.item_slot,
    };
    let (effects, _) = judge(view, &caster, def, target, request);
    effects
}
