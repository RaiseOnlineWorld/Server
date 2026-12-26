//! The zone TCP session's movement path: the client's moves through the speed check (K96) into
//! move effects or corrections.

use crate::effect::{Effect, Unjudged};
use crate::gm::is_full_gm;
use crate::instance::InstancePlayer;
use crate::movement::broadcast::{AcceptedState, yaw_from_byte};
use crate::movement::{
    AcceptedMove, AnchorKind, MoveBasis, MoveVerdict, MovementConfig, SpeedCheckConfig,
    ViolationPolicy, check_move,
};
use crate::player::Player;
use crate::posture::Posture;
use crate::unit::UnitRef;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use glam::Vec3;
use ro_protocol::tcp::PositionSmoothsyncState;
use std::time::Instant;

/// What the speed check of one tick needs.
pub(super) struct SpeedCheck<'a> {
    /// The tick's time (server clock; the client's timestamps are never used, R-ARCH-6).
    pub(super) now: Instant,
    pub(super) cfg: &'a SpeedCheckConfig,
    pub(super) movement: &'a MovementConfig,
    /// The navigation of the level: a move off its mesh is counted, never refused (Phase 8 Task 18).
    pub(super) nav: &'a dyn crate::nav::NavValidator,
}

/// c2s 0x02: the client's SmoothSync state of its own pawn. Every state is noted for the speed
/// check's silence rule (K108). A position that is not finite is refused as malformed; a new
/// position passes the speed check on the unit's effective speed (K96) against the speed anchor
/// (K94 P7) and becomes a [`Effect::MoveTo`] (with the yaw when the state has one); a state with a
/// rotation and no position only turns the unit ([`Effect::Turn`]), so it never moves it back to a
/// position from before this tick's apply phase. The client's timestamps are ignored (R-ARCH-6).
pub(super) fn movement(
    placed: &InstancePlayer,
    unit: UnitRef,
    state: &PositionSmoothsyncState,
    check: &SpeedCheck<'_>,
    out: &mut Vec<Effect>,
) {
    let player = &placed.player;
    let s = &state.smooth_sync_state;
    let refuse = |kind, severity, detail| Effect::RejectMove {
        unit,
        violation: Violation {
            kind,
            severity,
            context: ViolationContext {
                character: Some(player.character),
                opcode: Some(PositionSmoothsyncState::OPCODE),
                detail,
            },
        },
        measure: None,
        at: check.now,
    };
    let position = match (s.position_x, s.position_y, s.position_z) {
        (Some(x), Some(y), Some(z)) => Some(Vec3::new(x, y, z)),
        _ => None,
    };
    if !s.owner_timestamp.is_finite() || !s.world_time_seconds.is_finite() {
        let detail = "smoothsync timestamp is not finite";
        out.push(refuse(
            ViolationKind::MalformedPacket,
            Severity::Medium,
            detail,
        ));
        return;
    }
    if position.is_some_and(|p| !p.is_finite()) {
        let detail = "smoothsync position is not finite";
        out.push(refuse(
            ViolationKind::MalformedPacket,
            Severity::Medium,
            detail,
        ));
        return;
    }
    // Task 21 (controller ruling on concern 1): the owner timestamps of a mover's accepted states
    // strictly increase. A state that is not newer is refused whole, so the server and the
    // observers never disagree; a client that sent one huge timestamp freezes only itself until a
    // server-side position set starts a new baseline (`Unit::reset_motion`).
    if last_owner_timestamp(placed, unit, out).is_some_and(|last| s.owner_timestamp <= last) {
        let detail = "smoothsync owner timestamp is not newer than the last accepted state";
        out.push(refuse(
            ViolationKind::UnexpectedMessage,
            Severity::Low,
            detail,
        ));
        return;
    }
    out.push(Effect::MovementState {
        unit,
        at: check.now,
    });
    // Every client-move effect carries the placement epoch read now (Task 22 review I-5).
    let epoch = placed.placement_epoch();
    // K108: after a silence the anchor's time moves up, whatever this state holds.
    let stored = placed.speed_anchor();
    let anchor = stored.resumed(placed.last_movement_state(), check.now, check.cfg);
    if anchor != *stored {
        out.push(Effect::SpeedAnchor {
            unit,
            anchor,
            kind: AnchorKind::Window,
            epoch: Some(epoch),
        });
    }
    let yaw_deg = s.yaw_byte.map(yaw_from_byte);
    let broadcast = AcceptedState::of(s);
    let Some(position) = position else {
        // Rotation only, or velocity, movement mode or rest flags only: nothing to check.
        if let Some(yaw_deg) = yaw_deg {
            out.push(Effect::Turn {
                unit,
                yaw_deg,
                epoch,
            });
        }
        if let Some(state) = broadcast {
            out.push(Effect::MovementBroadcast { unit, state, epoch });
        }
        return;
    };
    // A sitting player that moves stands up first (Task 29, R3-10): the stand-up applies before
    // the move; a sit earlier in the tick counts (m-2). Every state that changes the position is
    // judged at the standing speed (fix round 2, I-A): a move always comes after a stand-up, so the
    // sitting speed 0 judges none, also the later moves of the stand-up's tick.
    let moved = position != player.unit.position;
    if moved
        && let UnitRef::Player(id) = unit
        && crate::posture::sits_this_tick(player, id, out)
    {
        out.push(Effect::SetPosture {
            player: id,
            posture: Posture::Standing,
        });
    }
    let judged = Judged {
        anchor: &anchor,
        position,
        yaw_deg,
        epoch,
        moved,
    };
    if speed_checked(placed, &judged, unit, check, out) {
        out.push(Effect::ClientMove {
            unit,
            position,
            yaw_deg,
            epoch,
        });
        if let Some(state) = broadcast {
            out.push(Effect::MovementBroadcast { unit, state, epoch });
        }
    }
}

/// A finite client move to judge: the anchor it is measured from (resumed, K108), the position, the
/// state's yaw and the placement epoch compute read.
pub(super) struct Judged<'a> {
    pub(super) anchor: &'a AcceptedMove,
    pub(super) position: Vec3,
    pub(super) yaw_deg: Option<f32>,
    pub(super) epoch: u64,
    /// The state changes the position (Task 29): judged at the standing speed.
    pub(super) moved: bool,
}

/// The owner timestamp of the mover's last accepted SmoothSync state: an earlier state of this
/// tick (its broadcast effect, not applied yet), else the one its unit keeps.
fn last_owner_timestamp(placed: &InstancePlayer, unit: UnitRef, out: &[Effect]) -> Option<f64> {
    out.iter()
        .rev()
        .find_map(|effect| match effect {
            Effect::MovementBroadcast {
                unit: mover, state, ..
            } if *mover == unit => Some(state.owner_timestamp),
            _ => None,
        })
        .or(placed.player.unit.motion.owner_timestamp)
}

/// Judges the move `judged` of `placed`. An accepted move returns `true` after it joins the history
/// ([`Effect::RecordMove`]) and, when the window has run out, starts the next window
/// ([`Effect::SpeedAnchor`]). A move the check cannot judge (an unwired speed source, K96) is
/// logged at `warn` here, a candidate, not a violation, and returns `true` after the anchor and
/// the history restart at it. A refused move pushes [`Effect::RejectMove`] (logged once in apply),
/// turns the unit to the state's yaw, may bring a correction ([`correction`]) and returns `false`;
/// a full GM's (K131) is applied and logged instead ([`Effect::UnjudgedMove`]) and returns `true`
/// after the anchor and the history restart at it.
fn speed_checked(
    placed: &InstancePlayer,
    judged: &Judged<'_>,
    unit: UnitRef,
    check: &SpeedCheck<'_>,
    out: &mut Vec<Effect>,
) -> bool {
    let player = &placed.player;
    // The effective speed (K96): the buffs' speed slot and the freeze slot included (Task 28); for
    // a state that changes the position, the speed once the mover stands (Task 29: the same model,
    // the movement mode of a unit on foot instead of sitting; unchanged for a standing mover).
    let mut speed = if judged.moved {
        crate::posture::standing(player.unit.speed).effective()
    } else {
        player.unit.effective_speed()
    };
    // Development (Phase 2 Task 29): an override changes only the limit the check judges with. It
    // replaces a buff's raised limit too: a forced limit must hold while a buff runs.
    // - An accepted move records this limit as its history point's cap (`Effect::RecordMove`), and
    //   a point is measured with the highest cap since it (Task 22 review I-4): a lowered override
    //   bites once points recorded under it span the window, a raised one applies at once, and
    //   after `off` a raised one lingers until the points recorded under it leave the history
    //   (at most `movement.history_len` accepted moves, or the next placement).
    // - The override keeps `speed.unwired`: while an unwired speed source is active, a move over
    //   the limit is still `AcceptUnjudged`, so the override cannot force a correction then.
    if let Some(cm_per_s) = placed.speed_limit_override() {
        speed.cm_per_s = cm_per_s;
    }
    let basis = MoveBasis {
        anchor: judged.anchor,
        history: placed.move_history(),
        last_state_at: placed.last_movement_state(),
    };
    let (position, epoch) = (judged.position, judged.epoch);
    let accepted = AcceptedMove {
        position,
        at: check.now,
    };
    let restart = Effect::SpeedAnchor {
        unit,
        anchor: accepted,
        kind: AnchorKind::Restart,
        epoch: Some(epoch),
    };
    // Phase 8 Task 18: a move beside the level's navmesh (the agent's radius, 35 cm, of margin) is
    // counted and noted, never refused, whatever the speed check says; a full GM's is not counted
    // (K131: its moves are never judged).
    if !is_full_gm(player.authority) && !check.nav.is_walkable(position) {
        out.push(Effect::OffNavMesh {
            unit,
            position,
            at: check.now,
        });
    }
    let verdict = check_move(basis, position, check.now, &speed, check.cfg);
    match verdict {
        MoveVerdict::Accept => {}
        MoveVerdict::AcceptUnjudged(candidate) => {
            out.push(Effect::UnjudgedMove {
                unit,
                measure: candidate.measure,
                why: Unjudged::Unwired(candidate.unwired),
                at: check.now,
            });
            out.push(restart);
            return true;
        }
        // K131: a full GM's move is never refused or corrected, GM mode on or off.
        MoveVerdict::Reject(_, measure) if is_full_gm(player.authority) => {
            out.push(Effect::UnjudgedMove {
                unit,
                measure,
                why: Unjudged::FullGm,
                at: check.now,
            });
            out.push(restart);
            return true;
        }
        MoveVerdict::Reject(mut violation, measure) => {
            violation.context.character = Some(player.character);
            violation.context.opcode = Some(PositionSmoothsyncState::OPCODE);
            let kind = violation.kind;
            out.push(Effect::RejectMove {
                unit,
                violation,
                measure: Some(measure),
                at: check.now,
            });
            // The state's facing still applies (review M-5): a correction keeps it.
            if let Some(yaw_deg) = judged.yaw_deg {
                out.push(Effect::Turn {
                    unit,
                    yaw_deg,
                    epoch,
                });
            }
            correction(player, unit, kind, epoch, check, out);
            return false;
        }
    }
    out.push(Effect::RecordMove {
        unit,
        accepted,
        cap_cm_per_s: speed.cm_per_s,
        epoch,
    });
    if let Some(next) = judged.anchor.advanced(position, check.now, check.cfg) {
        out.push(Effect::SpeedAnchor {
            unit,
            anchor: next,
            kind: AnchorKind::Window,
            epoch: Some(epoch),
        });
    }
    true
}

/// The correction of a refused move of `kind` (R-04, K113 Q8): under the `correct` policy the
/// player goes back to its last accepted position, its unit's position (the apply phase rate-limits
/// it, skips a player without a connection and drops it after a same-tick placement).
pub(super) fn correction(
    player: &Player,
    unit: UnitRef,
    kind: ViolationKind,
    epoch: u64,
    check: &SpeedCheck<'_>,
    out: &mut Vec<Effect>,
) {
    if check.movement.policy(kind) != ViolationPolicy::Correct {
        return;
    }
    out.push(Effect::CorrectPosition {
        unit,
        to: AcceptedMove {
            position: player.unit.position,
            at: check.now,
        },
        epoch,
    });
}
