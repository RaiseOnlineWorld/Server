//! The basic attack request (plan Phase 3 Task 24; `blk3` R3-06, study S34): **per swing**. The
//! client runs the swing timer itself (`RAttackReadyGate` `0x1457C42E0`) and sends one c2s 0x06
//! `[0x06][0x01][registry][u64 target]` per swing; the server never swings by itself. One accepted
//! request lands one basic hit, judged on the server's clock since the last accepted swing
//! ([`super::validate::check_attack`]). c2s 0x18 is not the hit trigger: no combat logic reads its
//! flag.
//!
//! A request that lands no hit is answered with nothing (the one captured request without a kill,
//! S2-L, was followed by no record within 2 s; a registered guess) and is logged; a far faster
//! stream than the interval is a typed violation (R-SEC-3). Compute phase only: the result is one
//! [`Effect::BasicSwing`] (R-ARCH-2).

use std::time::Instant;

use ro_protocol::enums::ReplicationType;
use ro_protocol::tcp::BasicAttackRequest;

use super::damage::{DamageOutcome, get_damage};
use super::settings::CombatSettings;
use super::stats::{CombatFields, player_fields};
use super::target::{Combatant, TargetRefusal};
use super::validate::{AttackKind, AttackRefusal, check_attack, interval_duration, swing_interval};
use crate::effect::Effect;
use crate::instance::{InstancePlayer, InstanceView};
use crate::magic::critical;
use crate::posture::Posture;
use crate::punished_action::PunishedAction;
use crate::random_stream::UnitStreams;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};

/// A computed swing: the damage `GetDamage` returned and the attacker's streams before and after its
/// draws (the apply replays the draws, [`UnitStreams::replay`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SwingHit {
    /// The body's result.
    pub outcome: DamageOutcome,
    /// The attacker's streams after the hit's draws.
    pub streams: UnitStreams,
    /// The attacker's streams the compute started from.
    pub before: UnitStreams,
}

/// The result of one request.
#[derive(Debug, Clone, PartialEq)]
pub struct AttackOutcome {
    /// The effects to apply (the swing, a violation).
    pub effects: Vec<Effect>,
    /// Why no hit landed, if none did.
    pub refusal: Option<AttackRefusal>,
}

/// The unit a request names by registry and actor id, in this instance; `None` for a registry the
/// world actors do not use or an unknown id.
pub fn resolve_target(
    view: &InstanceView<'_>,
    registry: ReplicationType,
    actor_id: u64,
) -> Option<UnitRef> {
    match registry {
        ReplicationType::PlayerRep => view
            .players()
            .find(|(_, placed)| placed.player.actor_id.get() == actor_id)
            .map(|(id, _)| UnitRef::Player(id)),
        ReplicationType::AiRep => view
            .npcs()
            .by_actor_id(actor_id)
            .map(|(key, _)| UnitRef::Npc(key)),
        ReplicationType::OtherRep | ReplicationType::DisableRep => None,
    }
}

/// The fields of `unit` as the bodies read them.
pub fn fields_of(view: &InstanceView<'_>, unit: UnitRef) -> Option<CombatFields> {
    match unit {
        UnitRef::Player(id) => view
            .player(id)
            .map(|placed| player_fields(&placed.player, &view.content().items)),
        UnitRef::Npc(key) => {
            let npc = view.npc(key)?;
            let stat = view.content().npc_stats.get(npc.template)?;
            let u = &npc.unit;
            let mut fields =
                CombatFields::monster(stat, u.health, u.max_health, u.mana, u.max_mana);
            // A GM's values lie over the stat row (Phase 8 Task 22c), before the buffs.
            npc.gm_values.apply(&mut fields);
            fields.rune_critical_ready_at = u.combat.rune_critical_ready_at;
            // The monster's buffs and debuffs (Task 28): it has no recalc, so they reach its fields
            // here.
            if !u.buffs.is_empty() {
                let inputs = crate::buff::fields::field_inputs(&u.buffs.terms());
                crate::buff::fields::write_monster_fields(&inputs, &mut fields);
            }
            Some(fields)
        }
        UnitRef::Level(_) | UnitRef::LootBox(_) | UnitRef::Merchant(_) | UnitRef::Pet(_) => None,
    }
}

/// c2s 0x06 of the player `id` (compute phase).
pub fn on_request(
    view: &InstanceView<'_>,
    id: PlayerId,
    placed: &InstancePlayer,
    request: &BasicAttackRequest,
    now: Instant,
) -> AttackOutcome {
    let player = &placed.player;
    if request.request_flag != CAPTURED_REQUEST_FLAG {
        // Review M-10: every captured request carries 1; another value is logged, never branched on.
        tracing::debug!(
            character_id = player.character.0,
            request_flag = request.request_flag,
            "basic attack request with an uncaptured request flag"
        );
    }
    let refused = |refusal: AttackRefusal, effects: Vec<Effect>| AttackOutcome {
        effects,
        refusal: Some(refusal),
    };
    // K323: a rider makes no basic attack (the user 2026-12-25; the client does not gate it, RE
    // 4518cbf8e). Answered with nothing, as every request that lands nothing; it uses no slot.
    if crate::animal::ride::ridden(player).is_some() {
        let refusal = AttackRefusal::Mounted;
        return refused(refusal, too_soon_violation(player.character, refusal));
    }
    // Phase 8 Task 19: a punishment of kind 5 forbids the attack. Answered with the client's line of the
    // punishment, as every punished request (Phase 6 Task 19); it uses no slot.
    if view.forbids_action(id, PunishedAction::AttackOrSkill) {
        let refusal = AttackRefusal::Punished;
        let mut effects = too_soon_violation(player.character, refusal);
        effects.push(Effect::PunishedNotice {
            player: id,
            action: PunishedAction::AttackOrSkill,
        });
        return refused(refusal, effects);
    }
    let content = view.content();
    let settings = CombatSettings::from_mechanics(&content.mechanics);
    let rules = view.zone_rules();
    let mut attacker_fields = player_fields(player, &content.items);
    attacker_fields.rune_critical_ready_at = player.unit.combat.rune_critical_ready_at;
    let attacker = Combatant {
        who: UnitRef::Player(id),
        unit: &player.unit,
        fields: &attacker_fields,
        // A stun or a freeze stops the attacks too (Task 28: the freeze slot), and so does a blind (K282).
        can_attack: player.can_attack()
            && !player.unit.is_frozen(now)
            && !player.unit.is_blinded(now),
        can_be_attacked: player.can_be_attacked(),
        sitting: player.unit.posture == Posture::Sitting,
    };
    let interval = interval_duration(swing_interval(&attacker_fields));
    let target_ref = resolve_target(view, request.target_registry, request.target_actor_id);
    let target_fields = target_ref.and_then(|t| fields_of(view, t));
    let target_unit = target_ref.and_then(|t| view.unit(t));
    let (Some(target_ref), Some(target_fields), Some(target_unit)) =
        (target_ref, target_fields, target_unit)
    else {
        // An unknown target: the state and interval gates still decide whether the slot is used.
        let ghost = Combatant {
            who: UnitRef::Player(id),
            unit: &player.unit,
            fields: &attacker_fields,
            can_attack: true,
            can_be_attacked: true,
            sitting: false,
        };
        return match check_attack(&attacker, &ghost, &rules, AttackKind::Basic, now, &settings) {
            Err(refusal) if !refusal.uses_slot() => {
                refused(refusal, too_soon_violation(player.character, refusal))
            }
            _ => refused(
                AttackRefusal::Target(TargetRefusal::Gone),
                vec![Effect::BasicSwing {
                    attacker: id,
                    target: None,
                    at: now,
                    interval,
                    hit: None,
                }],
            ),
        };
    };
    let (can_be_attacked, sitting) = match target_ref {
        UnitRef::Player(tid) => view.player(tid).map_or((false, false), |p| {
            (
                p.player.can_be_attacked(),
                p.player.unit.posture == Posture::Sitting,
            )
        }),
        _ => (true, false),
    };
    let target = Combatant {
        who: target_ref,
        unit: target_unit,
        fields: &target_fields,
        can_attack: true,
        can_be_attacked,
        sitting,
    };
    let in_view = view.interest_grid().is_none() || placed.visible().contains(target_ref);
    let mut gate = check_attack(
        &attacker,
        &target,
        &rules,
        AttackKind::Basic,
        now,
        &settings,
    );
    if gate.is_ok() && !in_view {
        gate = Err(AttackRefusal::Target(TargetRefusal::Gone));
    }
    match gate {
        Err(refusal) if !refusal.uses_slot() => {
            refused(refusal, too_soon_violation(player.character, refusal))
        }
        Err(refusal) => refused(
            refusal,
            vec![Effect::BasicSwing {
                attacker: id,
                target: Some(target_ref),
                at: now,
                interval,
                hit: None,
            }],
        ),
        Ok(()) => {
            let before = player.unit.streams;
            let mut streams = before;
            match get_damage(
                &attacker_fields,
                &target_fields,
                None,
                &mut streams,
                &settings,
                now,
            )
            .and_then(|mut outcome| {
                let content = view.content();
                critical::apply(player, target_ref, content, &mut outcome, &mut streams)?;
                Ok(outcome)
            }) {
                Ok(outcome) => AttackOutcome {
                    effects: vec![Effect::BasicSwing {
                        attacker: id,
                        target: Some(target_ref),
                        at: now,
                        interval,
                        hit: Some(SwingHit {
                            outcome,
                            streams,
                            before,
                        }),
                    }],
                    refusal: None,
                },
                Err(error) => {
                    tracing::warn!(
                        character_id = player.character.0,
                        %error,
                        "basic attack damage outside the body's domain: no hit"
                    );
                    AttackOutcome {
                        effects: vec![Effect::BasicSwing {
                            attacker: id,
                            target: Some(target_ref),
                            at: now,
                            interval,
                            hit: None,
                        }],
                        refusal: None,
                    }
                }
            }
        }
    }
}

/// The `request_flag` of every captured c2s 0x06 (`tcp.basic_attack.request_flag_captured`).
const CAPTURED_REQUEST_FLAG: u8 = {
    let value = ro_protocol::facts::TCP_BASIC_ATTACK_REQUEST_FLAG_CAPTURED;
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
};

/// The violation of a request far faster than the interval (R-SEC-3); nothing for any other early
/// request (network jitter), which is only logged.
fn too_soon_violation(character: ro_util::CharacterId, refusal: AttackRefusal) -> Vec<Effect> {
    tracing::debug!(
        character_id = character.0,
        refusal = refusal.as_str(),
        "basic attack request lands no hit"
    );
    match refusal {
        AttackRefusal::TooSoon {
            far_faster: true, ..
        } => vec![Effect::Violation(Violation {
            kind: ViolationKind::FloodRate,
            severity: Severity::Medium,
            context: ViolationContext {
                character: Some(character),
                opcode: Some(BasicAttackRequest::OPCODE),
                detail: "basic attack requests far faster than the swing interval",
            },
        })],
        _ => Vec::new(),
    }
}
