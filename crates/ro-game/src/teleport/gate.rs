//! The gate use (plan Phase 2 Task 27; R-05, R-12; K122 G1–G8, K126, K113 Q7 as amended by
//! K129).
//!
//! **Request.** The client sends c2s 0x05/0x03 `gate_teleport_request`: the 0-based index of the
//! chosen destination in the gate's menu (`destination_index`, the gate's `GateListName`,
//! observed in 5 of 5 accepted captured requests) and the GUID of the clicked gate. The gate is
//! looked up by (the instance's level, GUID), the destination by its index in the gate's menu.
//! An unknown GUID is a Low `UnexpectedMessage`, a `warn` line with the GUID and the level, and s2c 0x38
//! [`RejectReason::GateUnknown`] (P9-401: client 17.0.1 changed 20 gate GUIDs; never silent, guessed
//! code). An index outside the menu is
//! malformed (controller ruling, review I-1): a stock client builds the menu from the same
//! `GateListName`, so it is a Medium `MalformedPacket`, no answer.
//!
//! **Checks (compute), in K122's order:**
//! 0. Stunned, frozen or in combat (K183): the town return's checks and answers
//!    ([`crate::teleport::town::held_back`]; `guessed`, registered). Apply checks it again, for a stun or a
//!    hit that landed earlier in the same pass. A GM's move is not this check's.
//! 0b. A teleport punishment (kind 9, or 24; Phase 8 Task 19): s2c 0x38 [`RejectReason::Blocked`] and the
//!    client's line of the punishment ([`crate::teleport::town::punished`]); apply asks again. A GM's move
//!    passes.
//! 1. Nation (G3): a gate of the other nation is refused with s2c 0x38
//!    [`RejectReason::GateOtherNation`] ("[Err-10]", K126); a gate of `Nation::All` serves every
//!    nation (review M-1; the export's `L_ClanBoss_5v5` gates).
//! 2. Served zone (G4): a destination in a zone this server does not serve is refused with s2c
//!    0x38 [`RejectReason::GateZoneNotServed`] ("[Err-11]", K126). A zone whose entry is closed
//!    (`content.zone_entry_closed`, Phase 5 Task 5b: a dungeon or an event arena until its Phase 7 task) is
//!    refused the same way for everybody but a full GM; the answer is ours (`guessed`: the official server
//!    has no gate into these zones, so none was ever seen). A GM's order moves anyone in (`crate::instance::gm`).
//! 3. Click distance (K75): the player must stand within the gate's `ClickDistance` (2500 cm on
//!    every gate) of the gate actor, measured in 3D from the server's position of the player.
//!    Farther: a violation and no answer.
//! 4. Level (G6): the destination's `MinLevel..=MaxLevel`. Outside: a violation, and the official
//!    answer, s2c 0x27/0x15 `write_log_from_server` with the text the server renders from the
//!    destination's level range ([`Player::gate_level_refusal`]; official session 2, frames
//!    20901 → 20903, 17 ms: "You are not allowed to enter this gate at your current level Min=59 /
//!    Max=85"). A too-far click gets no answer (none was captured).
//! 5. Gold (G5, K113 Q7 → K129, Phase 3 Task 23): [`has_gold`] with the destination's
//!    `TeleportCost` under [`MoneyPolicy::Enforce`](crate::player::money::MoneyPolicy::Enforce):
//!    a balance (beside what pending exchanges hold back) that does not cover it is answered with
//!    `Client_GateTeleportCostError(finalCost)`, the cost less the premium's discount (Phase 4 Task
//!    14; no tax, K122) and held to [`GATE_COST_MAXIMUM`], and nothing moves. The
//!    cost itself is charged once the action is certain (`instance::shop`): on the landing of a
//!    same-zone gate, on World's issued transfer for another zone, so a refused transfer costs
//!    nothing (Task 27 review M-2); the client hears `ChangeGoldClinetSend(Type 1, cost, balance)`
//!    (observed at every gate of the official session 2026-12-12).
//!
//! A request while the player's zone transfer is under way is dropped with a `debug` line.
//!
//! **Landing (apply).** The arrival points (K122 G1/G2): a destination in the gate's own zone lands
//! on the points of the gate's level named after the destination, one in another zone on the town
//! points of the player's nation in that zone's default level ([`ro_content::GateTable::arrival_points`]).
//! The instance's RNG draws one point and a spot within its RandomRadius ([`TownPoint::draw`]), on
//! the ground of the destination's level (K306; an arrival point without ground under it is dropped
//! by [`TownPoint::on_ground`], and a destination left without points is refused as above).
//! - **Same zone:** [`teleport_within_zone`] with [`TeleportKind::Gate`] (s2c 0x05 selector 1 to the
//!   player and its observers, official session 2).
//!   A floor gate's destination is the one start point it names, for both nations ([`super::floor`]).
//! - **Another zone:** the player's zone transfer starts ([`crate::world::TransferRequest`]); see
//!   [`crate::world`]'s transfer flow.

use crate::effect::Effect;
use crate::instance::{Instance, InstancePlayer};
use crate::item::ItemCall;
use crate::movement::Placement;
use crate::player::Player;
use crate::player::money::{self, has_gold};
use crate::teleport::floor;
use crate::teleport::town::{self, TownPoint};
use crate::teleport::{RejectReason, TeleportKind, teleport_within_zone};
use crate::unit::UnitRef;
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_content::{GroundGrids, Nation};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::GateTeleportRequest;
use ro_util::Gold;
use std::time::{Duration, Instant};

/// The most a gate costs: `getGateCostFinal` `0x14557F040` holds its result to 0 … 100,000.
pub const GATE_COST_MAXIMUM: Gold = Gold(100_000);

/// What a gate of `teleport_cost` costs with the premium's discount `percent`: the body of
/// `getGateCostFinal` (K141).
fn final_cost(teleport_cost: Gold, percent: u16) -> Gold {
    Gold(crate::premium::discounted(teleport_cost.0, percent)).min(GATE_COST_MAXIMUM)
}

/// How long a player whose zone transfer World issued stays after `TeleportUserSucces` was queued,
/// so the reliable RPC reaches the client before the connection closes (guessed: the official
/// server closed the old zone's connection 0.61 s and 2.16 s after `TeleportUserSucces` in the two
/// captured changes, official session 2 frames 7990/8010 and 5314/5430;
/// `docs/phase-2/guessed-values.md`).
pub const TRANSFER_LEAVE_DELAY: Duration = Duration::from_millis(1000);

/// How long a player waits for World's answer to its zone transfer before the transfer is given
/// up (review M-5): World answers at once, so only a lost request or answer gets here. The zone
/// credentials' lifetime (60 s, guessed, K91 (5)).
pub const TRANSFER_ANSWER_TIMEOUT: Duration = Duration::from_secs(60);

/// Compute: the gate request of `placed` (c2s 0x05/0x03). See the module checks.
pub(crate) fn request(
    instance: &Instance,
    placed: &InstancePlayer,
    unit: UnitRef,
    request: &GateTeleportRequest,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let player = &placed.player;
    if placed.transfer_pending() {
        tracing::debug!(
            character_id = player.character.0,
            "gate request during the player's zone transfer dropped"
        );
        return;
    }
    let Some(zone) = instance.zone() else {
        tracing::debug!(
            character_id = player.character.0,
            "gate request in an instance without a world; not answered"
        );
        return;
    };
    let content = instance.content();
    if let Some(msg) = town::held_back(player, town::combat_window(content), now) {
        tracing::debug!(
            character_id = player.character.0,
            "gate request refused: the player is stunned or in combat"
        );
        out.push(Effect::SendTcp { unit, msg });
        return;
    }
    if town::punished(instance, player, unit, out) {
        return;
    }
    let Some(gate) = request
        .gate_guid
        .to_ascii()
        .and_then(|guid| content.gates.gate(&zone.level_path, guid))
    else {
        // P9-401: never silent; the GUID and the level name the gate that does not work.
        tracing::warn!(
            character_id = player.character.0,
            level = %zone.level_path,
            gate_guid = %request.gate_guid.to_ascii().unwrap_or("<not ascii>"),
            "gate request names no gate of the level"
        );
        violation(player, "gate request names no gate of the level", out);
        refuse(player, unit, RejectReason::GateUnknown, out);
        return;
    };
    let destination_id = gate
        .destinations
        .get(usize::from(request.destination_index))
        .copied();
    let Some((destination_id, destination)) =
        destination_id.and_then(|id| content.gates.destination(id).map(|d| (id, d)))
    else {
        out.push(Effect::Violation(Violation {
            kind: ViolationKind::MalformedPacket,
            severity: Severity::Medium,
            context: ViolationContext {
                character: Some(player.character),
                opcode: Some(GateTeleportRequest::OPCODE),
                detail: "gate request with a destination index outside the gate's menu",
            },
        }));
        return;
    };
    // 1. Nation.
    if gate.nation != Nation::All && gate.nation != player.nation {
        refuse(player, unit, RejectReason::GateOtherNation, out);
        return;
    }
    // 2. Served zone: the gate's own zone always is.
    let same_zone = destination.zone == zone.zone;
    // A member of an event or dungeon room leaves it by the room's own ways, which count the leave (K226 (3)).
    if !same_zone && (player.room.is_some() || !instance.transfers().serves(destination.zone)) {
        refuse(player, unit, RejectReason::GateZoneNotServed, out);
        return;
    }
    if !same_zone
        && content.zones.is_entry_closed(destination.zone)
        && !crate::gm::is_full_gm(player.authority)
    {
        tracing::debug!(
            character_id = player.character.0,
            zone_id = destination.zone.0,
            "gate request into a closed zone refused"
        );
        refuse(player, unit, RejectReason::GateZoneNotServed, out);
        return;
    }
    // 3. Click distance.
    let distance = player.unit.position.distance(gate.position_cm);
    // A distance that is not a number is not within reach either.
    let within = distance <= gate.click_distance_cm;
    if !within {
        tracing::debug!(
            character_id = player.character.0,
            distance_cm = distance,
            click_distance_cm = gate.click_distance_cm,
            "gate request beyond the gate's click distance"
        );
        violation(player, "gate request beyond the gate's click distance", out);
        return;
    }
    // 4. Level.
    if !(destination.minimum_level..=destination.maximum_level).contains(&player.level) {
        tracing::debug!(
            character_id = player.character.0,
            level = player.level,
            minimum_level = destination.minimum_level,
            maximum_level = destination.maximum_level,
            "gate request outside the destination's level range"
        );
        violation(
            player,
            "gate request outside the destination's level range",
            out,
        );
        out.push(Effect::SendTcp {
            unit,
            msg: TcpMessage::WriteLogFromServer(
                player.gate_level_refusal(destination.minimum_level, destination.maximum_level),
            ),
        });
        return;
    }
    // 5. Gold: refused, never clamped; charged on the landing or World's issued transfer. The
    // player's premium and clan lower the cost (`getGateCostFinal` `0x14557F040`, Phase 4 Task 14).
    let discount = player
        .premiums
        .modifiers(&content.premiums)
        .teleport_discount_percent()
        .saturating_add(player.clan_bonuses.discount_percent);
    let cost = final_cost(destination.cost, discount);
    if let Err(error) = has_gold(player, cost, money::POLICY) {
        tracing::debug!(
            character_id = player.character.0,
            cost = cost.0,
            %error,
            "gate request refused: its cost is not covered"
        );
        let UnitRef::Player(id) = unit else {
            return;
        };
        match player.gate_cost_error(cost) {
            Ok(params) => out.push(Effect::SendItemRpc {
                player: id,
                call: ItemCall::GateCostError(params),
            }),
            Err(error) => tracing::error!(
                character_id = player.character.0,
                %error,
                "gate cost error not written"
            ),
        }
        return;
    }
    // K306: an arrival point without ground under it is no destination; a level with floors keeps a landing
    // on its ground (Narun Tower, Phase 5 Task 5c).
    let points: Vec<TownPoint> = floor::landing_disks(
        content
            .gates
            .arrival_points(&content.zones, destination_id, player.nation),
        content,
    );
    if points.is_empty() {
        tracing::warn!(
            character_id = player.character.0,
            destination = destination.name,
            zone_id = destination.zone.0,
            "gate destination without an arrival point of the player's nation"
        );
        refuse(player, unit, RejectReason::GateZoneNotServed, out);
        return;
    }
    tracing::info!(
        character_id = player.character.0,
        gate = gate.actor_name,
        destination = destination.name,
        zone_id = destination.zone.0,
        same_zone,
        "gate request accepted"
    );
    // The cost is charged on the landing (same zone) or on World's issued answer (another zone),
    // so a refused transfer costs nothing (review M-2).
    if same_zone {
        out.push(Effect::GateTeleport {
            unit,
            points,
            at: now,
            cost,
        });
    } else {
        out.push(Effect::StartTransfer {
            unit,
            zone: destination.zone,
            points,
            at: now,
            cost,
            is_gm_order: false,
        });
    }
}

/// Apply: the landing of a same-zone gate use, drawn with the instance's RNG, as the effects of
/// [`teleport_within_zone`].
pub(crate) fn landing(
    unit: UnitRef,
    points: &[TownPoint],
    (ground, level): (&GroundGrids, Option<&str>),
    nav: &dyn crate::nav::NavValidator,
    at: Instant,
    rng: &mut impl rand::Rng,
) -> Option<Vec<Effect>> {
    let spot = TownPoint::draw(points, ground, level, nav, rng)?;
    Some(teleport_within_zone(
        unit,
        Placement::at(spot),
        TeleportKind::Gate,
        at,
    ))
}

/// Apply: the arrival spot of a gate into another zone, drawn with the instance's RNG on the
/// ground of the destination's level `level`; written into the player's final save when the
/// transfer is issued. The destination's navmesh is not this instance's: the destination's instance
/// moves the spot onto its mesh when the player enters it (P9-466, K372 (4)).
pub(crate) fn arrival(
    points: &[TownPoint],
    (ground, level): (&GroundGrids, Option<&str>),
    rng: &mut impl rand::Rng,
) -> Option<glam::Vec3> {
    TownPoint::draw(points, ground, level, &crate::nav::AlwaysWalkable, rng)
}

/// s2c 0x38 to the player, with a `debug` line.
fn refuse(player: &Player, unit: UnitRef, reason: RejectReason, out: &mut Vec<Effect>) {
    tracing::debug!(
        character_id = player.character.0,
        reason = ?reason,
        "gate request refused"
    );
    // The default text prints the reason as [Err-N]; the value is not shown.
    out.push(Effect::SendTcp {
        unit,
        msg: TcpMessage::TownTeleportReject(player.town_teleport_reject(reason, 0.0)),
    });
}

/// One Low `UnexpectedMessage` violation of the player; the request gets no answer.
fn violation(player: &Player, detail: &'static str, out: &mut Vec<Effect>) {
    out.push(Effect::Violation(Violation {
        kind: ViolationKind::UnexpectedMessage,
        severity: Severity::Low,
        context: ViolationContext {
            character: Some(player.character),
            opcode: Some(GateTeleportRequest::OPCODE),
            detail,
        },
    }));
}
