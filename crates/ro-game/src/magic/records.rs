//! The zone TCP records of a cast (plan Phase 3 Task 25; R-PROTO-6: each is written by the entity it
//! is about), as the official captures show them (`magst` §2.4; `blk3` R3-06):
//!
//! - **s2c 0x19 `skill_cast_phase_broadcast`**: the caster's registry, the magic phase (1 casting at
//!   the start of every cast, 3 effecting at the landing of a cast-bar damage spell), the caster, the
//!   skill, the location (the zero point in every captured frame of a targeted or self cast; the
//!   ground point of an area spell's landing), and the secondary target: 1 and the target for a
//!   targeted cast, 2 for a self cast.
//! - **s2c 0x16 `skill_lock_removed_broadcast`**: the skill whose cast a player gave up (c2s 0x16),
//!   to it and its observers (Phase 4 Task 23).
//! - **s2c 0x20 `magic_attack_result`**: the result of the cast to the caster, the last record of the
//!   cast; a refusal carries `is_success` 0 and `failed_type` 1 (`RangeFailed`) for the range gates, 0
//!   otherwise (the client's detailed `SkillHata` reason has no wire carrier).
//! - **s2c 0x25/0x01 `magic_type3_time_damage_self`**: an over-time effect on the receiver's own
//!   character (captured: the monsters' curses on the Priest, `official-session-mining.md` §3).
//! - **s2c 0x08/0x03 `party_member_status_update`** and **s2c 0x11 `bp_u8_u32_u8_update`** (Phase 4 Task
//!   38c): the receiver's status (poison or damage over time) when a damage over time begins and when the last
//!   of its kind ends, and the skill that ended when its last slot ends.
//! - **s2c 0x25/0x03 `magic_type3_stun_time_damage_actor`** (Phase 9, G-P3-87): one landing that gives a
//!   player both a damage over time and a stun of the same skill; the client raises the event of 0x01 and of
//!   0x02 at once (`docs/phase-4/re-combat.md`, the client's stun; never captured, guessed).
//! - **s2c 0x81 `magic_trigger_update_charge`**: a trigger's charge count (never captured).
//! - **s2c 0x81 `magic_trigger_update_base`** (Phase 9, G-P3-85): a trigger's charges are back to none;
//!   the client calls `OnUpdateMagicTrigger(TriggerBaseNum, 0)` (`docs/phase-8/re-combat-records.md` RE8-12;
//!   never captured, guessed).
//! - **s2c 0x81 `magic_trigger_execute`** (Phase 11, P11-061): a trigger fired and did its work; the client's
//!   `OnExecuteMagicTrigger(TriggerExecType, BaseTriggerNum, TargetName)` with the row's
//!   `EMagicTriggerExecutionTypes` (`docs/phase-11/re-p11-061-magictrigger-enum-values.md` on phase-4-item;
//!   never captured, the moment guessed).
//! - **s2c 0x21 `magic_attack_arrow_apply`** (Task 25b): the release of an arrow skill to the caster
//!   and its observers, one per cast (`official-session-mining.md` §13: 42 of 42), with the aimed
//!   target; the client spawns the projectile from it (`blk3` R3-06, handler `0x145640510`).
//! - **s2c 0x14 `actor_skill_effect`** (Task 25b, G-P3-80): a skill's effect landing on an actor (a
//!   weapon skill's or an arrow's hit, a heal, a potion), before the effect's HP records; its
//!   `effect_flag` is drawn per record from 0 to 100 (observed uniform, meaning open).

use glam::Vec3;
use ro_content::MagicId;
use ro_protocol::enums::{
    EMagicTriggerExecutionTypes, MagicOpcodeBluePrint, ReplicationType, SkillFailedType,
    UserStatus, UserStatusBehaviour,
};
use ro_protocol::tcp::{
    ActorSkillEffect, BpU8U32U8Update, MagicAttackArrowApply, MagicAttackResult,
    MagicTriggerExecute, MagicTriggerUpdateBase, MagicTriggerUpdateCharge, MagicType3StunActor,
    MagicType3StunTimeDamageActor, MagicType3TimeDamageSelf, PartyMemberStatusUpdate,
    SkillCastPhaseBroadcast, SkillLockRemovedBroadcast,
};
use ro_protocol::{TcpMessage, facts};

use crate::unit::ActorId;

/// A non-negative `i64` fact as `u8`; out of range fails the build.
const fn fact_u8(value: i64) -> u8 {
    assert!(
        value >= 0 && value <= u8::MAX as i64,
        "fact out of u8 range"
    );
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "range checked by the assert above"
    )]
    let v = value as u8;
    v
}

/// The secondary-target byte of a targeted cast (`tcp.skill_cast_phase.secondary_target_present`).
pub const SECONDARY_TARGET_PRESENT: u8 =
    fact_u8(facts::TCP_SKILL_CAST_PHASE_SECONDARY_TARGET_PRESENT);
/// The secondary-target byte of a self cast (`tcp.skill_cast_phase.secondary_target_self`).
pub const SECONDARY_TARGET_SELF: u8 = fact_u8(facts::TCP_SKILL_CAST_PHASE_SECONDARY_TARGET_SELF);

/// The `slot_flag` of the end of an over-time damage (`tcp.bp_update.slot_flag_over_time_end`).
pub const SLOT_FLAG_OVER_TIME_END: u8 = fact_u8(facts::TCP_BP_UPDATE_SLOT_FLAG_OVER_TIME_END);
/// The `kind` of that record: 0, no `BuffType`.
const OVER_TIME_END_KIND: u8 = 0;

/// The skill number on the wire: the table's `magic_id`, which is never negative in the build.
fn skill_number(magic: MagicId) -> u32 {
    u32::try_from(magic.0).unwrap_or_default()
}

/// s2c 0x19 of `caster` (of `registry`) announcing `phase` of `magic` at `location`, with the
/// secondary target `target` (its registry and actor) of a targeted cast.
pub fn cast_phase(
    caster: (ActorId, ReplicationType),
    phase: MagicOpcodeBluePrint,
    magic: MagicId,
    location: Vec3,
    target: Option<(ActorId, ReplicationType)>,
) -> TcpMessage {
    let (secondary, registry, actor) = match target {
        Some((actor, registry)) => (
            SECONDARY_TARGET_PRESENT,
            Some(u8::from(registry)),
            Some(actor.get()),
        ),
        None => (SECONDARY_TARGET_SELF, None, None),
    };
    TcpMessage::SkillCastPhaseBroadcast(SkillCastPhaseBroadcast {
        actor_type: caster.1,
        phase,
        caster_actor_id: caster.0.get(),
        skill_id: skill_number(magic),
        location_x: f64::from(location.x),
        location_y: f64::from(location.y),
        location_z: f64::from(location.z),
        has_secondary_target: secondary,
        secondary_target_registry: registry,
        secondary_target_actor_id: actor,
    })
}

/// s2c 0x20: the result of `magic` (`None` = success, else the refusal's `failed_type`).
pub fn cast_result(magic: MagicId, refusal: Option<SkillFailedType>) -> TcpMessage {
    TcpMessage::MagicAttackResult(MagicAttackResult {
        is_success: refusal.is_none(),
        failed_type: refusal.unwrap_or(SkillFailedType::UnknowFailed),
        skill_no: magic.0,
    })
}

/// s2c 0x16: the player `actor` released the skill lock of `skill_id`, as its c2s 0x16 named it.
pub fn skill_lock_removed(actor: ActorId, skill_id: u32) -> TcpMessage {
    TcpMessage::SkillLockRemovedBroadcast(SkillLockRemovedBroadcast {
        actor_id: actor.get(),
        actor_type: ReplicationType::PlayerRep,
        skill_id,
    })
}

/// s2c 0x25/0x01: the over-time effect `magic` on the receiver's own character.
pub fn over_time_self(magic: MagicId) -> TcpMessage {
    TcpMessage::MagicType3TimeDamageSelf(MagicType3TimeDamageSelf { skill_id: magic.0 })
}

/// s2c 0x08/0x03 at the death of the player `character_id` with a damage over time on it: its poison
/// and every other one are cured (observed once, official session 2026-12-12, frames 185016 to 185017).
pub fn over_time_cured_all(character_id: u32) -> TcpMessage {
    TcpMessage::PartyMemberStatusUpdate(PartyMemberStatusUpdate {
        character_id,
        user_status_type: UserStatus::UserStatusPoison,
        user_status_behaviour: UserStatusBehaviour::UserStatusCureAll,
    })
}

/// s2c 0x25/0x02 `magic_type3_stun_actor`: a stun of `magic` holds the player `actor`. The client stops it,
/// shows the stun for the time it has of its own (2.0 s for a lightning skill, 3.5 s for any other) and ends
/// it by itself (`docs/phase-4/re-combat.md`, the client's stun).
pub fn stunned(actor: (ActorId, ReplicationType), magic: MagicId) -> TcpMessage {
    TcpMessage::MagicType3StunActor(MagicType3StunActor {
        actor_id: actor.0.get(),
        actor_realm: actor.1,
        skill_id: magic.0,
    })
}

/// s2c 0x25/0x03 `magic_type3_stun_time_damage_actor`: one landing of `magic` gave the player `actor` a damage
/// over time and a stun. The client raises `MagicType3DamageEvent(SkillID, Stun = true, TimeDamage = true)`:
/// what 0x25/0x01 and 0x25/0x02 do one after the other (`docs/phase-4/re-combat.md`, the client's stun).
pub fn stunned_over_time(actor: (ActorId, ReplicationType), magic: MagicId) -> TcpMessage {
    TcpMessage::MagicType3StunTimeDamageActor(MagicType3StunTimeDamageActor {
        actor_id: actor.0.get(),
        actor_realm: actor.1,
        skill_id: magic.0,
    })
}

/// s2c 0x11 `bp_u8_u32_u8_update` of the end of the over-time damage `magic` (Phase 4 Task 38c; observed 7
/// of 7 with `kind` 0).
pub fn over_time_ended(magic: MagicId) -> TcpMessage {
    TcpMessage::BpU8U32U8Update(BpU8U32U8Update {
        slot_flag: SLOT_FLAG_OVER_TIME_END,
        item_instance_id: skill_number(magic),
        kind: OVER_TIME_END_KIND,
    })
}

/// s2c 0x08/0x03 of the player `character_id`: a damage over time shown as `status` began or, with the last
/// of its kind, ended (Phase 4 Task 38c; [`over_time_status`]).
pub fn over_time_told(character_id: u32, status: UserStatus, inflicted: bool) -> TcpMessage {
    TcpMessage::PartyMemberStatusUpdate(PartyMemberStatusUpdate {
        character_id,
        user_status_type: status,
        user_status_behaviour: if inflicted {
            UserStatusBehaviour::UserStatusInflict
        } else {
            UserStatusBehaviour::UserStatusCure
        },
    })
}

/// The status a damage over time of the element `element` is shown as: poison for element 6 (observed: the
/// harpies' curses, 50 of 50), damage over time for any other (observed: the Snowman's two skills of element
/// 1, 4 of 4; the split by element is guessed).
pub fn over_time_status(element: i32) -> UserStatus {
    /// `element` 6: poison.
    const POISON: i32 = 6;
    if element == POISON {
        UserStatus::UserStatusPoison
    } else {
        UserStatus::UserStatusDot
    }
}

/// s2c 0x81 `magic_trigger_update_charge`: the trigger `base` holds `charges`.
pub fn trigger_charge(base: i32, charges: i32) -> TcpMessage {
    TcpMessage::MagicTriggerUpdateCharge(MagicTriggerUpdateCharge {
        trigger_base_num: base,
        trigger_charge_status: charges,
    })
}

/// s2c 0x81 `magic_trigger_update_base`: the trigger `base` holds no charge any more. The client's handler
/// calls `OnUpdateMagicTrigger(base, 0)` (RE8-12): the record of a trigger's reset.
pub fn trigger_reset(base: i32) -> TcpMessage {
    TcpMessage::MagicTriggerUpdateBase(MagicTriggerUpdateBase {
        trigger_base_num: base,
    })
}

/// s2c 0x81 `magic_trigger_execute`: the trigger `base` fired with its `execution` type on the unit named
/// `target_name` (an ASCII name as it is, another one as its bytes: the client widens each byte, `0x141418080`).
pub fn trigger_execute(
    execution: EMagicTriggerExecutionTypes,
    base: i32,
    target_name: &str,
) -> TcpMessage {
    TcpMessage::MagicTriggerExecute(MagicTriggerExecute {
        trigger_exec_type: execution,
        base_trigger_num: base,
        target_name: crate::combat::records::ansi(target_name),
    })
}

/// s2c 0x21 `magic_attack_arrow_apply`: `caster` released `magic` at `target` (none for c2s
/// 0x21/0x02, a release without an aimed target).
pub fn arrow_apply(
    caster: (ActorId, ReplicationType),
    magic: MagicId,
    target: Option<(ActorId, ReplicationType)>,
) -> TcpMessage {
    TcpMessage::MagicAttackArrowApply(MagicAttackArrowApply {
        caster_realm: caster.1,
        caster_actor_id: caster.0.get(),
        skill_id: magic.0,
        has_target: target.is_some(),
        target_realm: target.map(|t| t.1),
        target_actor_id: target.map(|t| t.0.get()),
    })
}

/// The highest `effect_flag` of s2c 0x14: the 488 records of the official session 2026-12-12 spread
/// uniformly over 0 to 100, both ends seen, for each of its 19 skills (registered; meaning open).
pub const EFFECT_FLAG_MAX: u8 = 100;

/// s2c 0x14 `actor_skill_effect`: `magic`'s effect lands on `target`, with the drawn `effect_flag`.
pub fn skill_effect(
    target: (ActorId, ReplicationType),
    magic: MagicId,
    effect_flag: u8,
) -> TcpMessage {
    TcpMessage::ActorSkillEffect(ActorSkillEffect {
        actor_id: target.0.get(),
        actor_type: target.1,
        skill_or_item_instance_id: skill_number(magic),
        effect_flag,
    })
}
