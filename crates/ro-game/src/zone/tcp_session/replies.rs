//! The zone TCP session's own-actor records and replies: the self spawn records, setup
//! completion, smooth-sync state, the actor list and the pong.

use super::{ACTOR_LIST_ENTRIES_PER_TICK, SpeedCheck, movement};
use crate::effect::Effect;
use crate::instance::{Instance, InstancePlayer};
use crate::player::{Player, PlayerError};
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use ro_protocol::TcpMessage;
use ro_protocol::tcp::{
    ActorListRequest, ActorSelfCompactRequest, ActorSelfFullRequest, ActorSelfSetupComplete,
    ActorSpawnCompactRemoteList, ActorSpawnFullList, Pong, PositionSmoothsyncState,
};
use std::time::Instant;

/// c2s 0x03/0x01 compact: the player's own identity, and the start of its spawn protection.
pub(crate) fn self_compact(
    player: &Player,
    id: PlayerId,
    request: &ActorSelfCompactRequest,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let unit = UnitRef::Player(id);
    if own_actor(
        player,
        request.actor_id,
        ActorSelfCompactRequest::OPCODE,
        out,
    ) {
        send(
            out,
            unit,
            player,
            player
                .self_identity()
                .map(TcpMessage::ActorSpawnSelfCompact),
        );
        out.push(Effect::StartSpawnProtection {
            player: id,
            at: now,
        });
    }
}

/// c2s 0x03/0x01 full: the player's own state, and the start of its spawn protection.
pub(crate) fn self_full(
    player: &Player,
    id: PlayerId,
    request: &ActorSelfFullRequest,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let unit = UnitRef::Player(id);
    if own_actor(player, request.actor_id, ActorSelfFullRequest::OPCODE, out) {
        send(
            out,
            unit,
            player,
            player.self_state().map(TcpMessage::ActorSpawnSelfFull),
        );
        out.push(Effect::StartSpawnProtection {
            player: id,
            at: now,
        });
    }
}

/// c2s 0x03/0x0a: the client finished its pawn setup. Answered with the stat snapshot s2c 0x13/0x02
/// (Phase 3 Task 22, G-P1-31): in every login of the official session 2026-12-12 the server's next
/// record is one 0x13/0x02 (six of six, e.g. frame 1083 → 1085); the never-captured 0x13/0x01 is
/// not sent.
pub(crate) fn setup_complete(
    player: &Player,
    id: PlayerId,
    event: &ActorSelfSetupComplete,
    out: &mut Vec<Effect>,
) {
    if own_actor(player, event.actor_id, ActorSelfSetupComplete::OPCODE, out) {
        send(
            out,
            UnitRef::Player(id),
            player,
            player.ability_values().map(TcpMessage::CharStateAttrDelta),
        );
    }
}

/// c2s 0x02: a SmoothSync state of the player, judged by the speed check.
pub(crate) fn smoothsync_state(
    instance: &Instance,
    placed: &InstancePlayer,
    unit: UnitRef,
    state: &PositionSmoothsyncState,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let check = SpeedCheck {
        now,
        cfg: instance.speed_check(),
        movement: instance.movement(),
        nav: instance.nav(),
    };
    let first = out.len();
    movement(placed, unit, state, &check, out);
    crate::teleport::floor::catch_fall(instance, placed, unit, first, now, out);
}

/// Whether `actor_id` is the player's own; records a violation otherwise.
fn own_actor(player: &Player, actor_id: u64, opcode: u8, out: &mut Vec<Effect>) -> bool {
    if actor_id == player.actor_id.get() {
        return true;
    }
    out.push(Effect::Violation(Violation {
        kind: ViolationKind::UnexpectedMessage,
        // A client that has not received its actor id yet could send a stale one.
        severity: Severity::Low,
        context: ViolationContext {
            character: Some(player.character),
            opcode: Some(opcode),
            detail: "self request names another actor than the player's own",
        },
    }));
    false
}

/// What one 0x03/0x05 request named, for its `debug` line.
#[derive(Debug, Default)]
pub(super) struct ActorListCounts {
    /// Level NPCs answered with an entry.
    pub(super) npcs: usize,
    /// Level NPCs over [`ACTOR_LIST_ENTRIES_PER_TICK`]: asked for again by the client.
    pub(super) over_bound: usize,
    /// Level NPCs without an entry: no init seed, or an entry that could not be written.
    pub(super) without_entry: usize,
    /// Other players answered with their entries.
    pub(super) players: usize,
    /// Spawned NPCs and pets answered with their entries (Phase 3 Task 20, Phase 4 Task 13).
    pub(super) spawned: usize,
    /// Players, and level NPCs interest management opens, the requester cannot see.
    pub(super) not_visible: usize,
    /// The player's own actor: its record is 0x03/0x01 (self requests).
    pub(super) own: usize,
    /// Ids the instance does not know (an actor that left, or a stale or forged id): no violation,
    /// the catalog gives the request no rule for them.
    pub(super) unknown: usize,
}

/// c2s 0x03/0x05: the spawn records of the actors the client names, in one s2c 0x03/0x05 list and one
/// s2c 0x03/0x06 list (Phase 2 Task 20). Every requested id that is a level NPC of the instance gets
/// the entry its NPC writes, every id of a spawned NPC the monster entry it writes (Phase 3 Task 20,
/// `npc::tcp_out`; never pushed unrequested), every id of another player the entry that player
/// writes, in request order; the 0x03/0x06 list holds the players' identity entries in the same order (capture
/// `zone-20261204-141121-multi`: each 0x03/0x05 answer is followed by its 0x03/0x06, frames
/// 2180-2248). **Every** answer has its 0x03/0x06, an empty one when it names no player (a monster,
/// an NPC, a pet): 452 of 452 such answers of `phase3-official-20261212-173003` are followed by a
/// 6-byte 0x03/0x06 with no entry, and the pet's answer of the recording of 2026-12-22 too
/// (`docs/phase-4/evidence-official-pet.md` B). Until 2026-12-24 the server left the empty list out;
/// the play test of that day saw a summoned pet without its name until a town return or a while later
/// (`docs/phase-4/re-mount-pet.md` section 24.6). A repeated id is answered again (the official server answers every request in full,
/// repeats included: frames 2177-2243). The answer follows the visible set, the same rule as the
/// UDP opens (plan addition T20-1): a player, a spawned NPC, or an NPC interest management opens, that
/// the requester cannot see gets no entry and is refused ([`Effect::RefuseActorRequest`]). The entries of one
/// player in one tick are bounded by [`ACTOR_LIST_ENTRIES_PER_TICK`] (counted over this tick's
/// queued 0x03/0x05 lists).
pub(crate) fn actor_list(
    instance: &Instance,
    player: &Player,
    unit: UnitRef,
    request: &ActorListRequest,
    out: &mut Vec<Effect>,
) {
    let Some(zone) = instance.zone() else {
        tracing::debug!(
            character_id = player.character.0,
            entries = request.entries.len(),
            "actor list request (0x03/0x05) in an instance without a world; not answered"
        );
        return;
    };
    let queued: usize = out
        .iter()
        .filter_map(|effect| match effect {
            Effect::SendTcp {
                unit: to,
                msg: TcpMessage::ActorSpawnFullList(list),
            } if *to == unit => Some(list.entries.len()),
            _ => None,
        })
        .sum();
    let room = ACTOR_LIST_ENTRIES_PER_TICK.saturating_sub(queued);
    let UnitRef::Player(requester) = unit else {
        return;
    };
    // The rule of the UDP channels (Phase 2 Task 20 review I-1): a remote pawn's channel is open
    // while the pawn is in view, so the visible set answers for players; a placed NPC's stays open
    // once opened, so the connection answers for NPCs.
    let sees = |subject: UnitRef| {
        instance
            .player(requester)
            .is_some_and(|p| p.visible().contains(subject))
    };
    let holds = |subject: UnitRef| {
        instance
            .udp_session(requester)
            .is_some_and(|session| session.holds_channel(subject))
    };
    let mut counts = ActorListCounts::default();
    let mut entries = Vec::new();
    let mut compact = Vec::new();
    for requested in &request.entries {
        let id = requested.actor_id;
        if id == player.actor_id.get() {
            counts.own = counts.own.saturating_add(1);
            continue;
        }
        if let Some((key, monster)) = instance
            .npcs()
            .by_actor_id(id)
            .filter(|(_, monster)| monster.net.is_replicated())
        {
            // A spawned NPC (Phase 3 Task 20): a dynamic actor, open while in view, so the visible
            // set answers, as for players.
            if !sees(UnitRef::Npc(key)) {
                counts.not_visible = counts.not_visible.saturating_add(1);
                out.push(Effect::RefuseActorRequest {
                    player: requester,
                    actor_id: id,
                });
                continue;
            }
            if entries.len() >= room {
                counts.over_bound = counts.over_bound.saturating_add(1);
                continue;
            }
            let content = instance.content();
            let written = match (
                content.npcs.template(monster.template),
                content.npc_stats.get(monster.template),
            ) {
                (Some(template), Some(stat)) => monster
                    .spawn_list_entry(template, stat)
                    .map_err(|error| error.to_string()),
                _ => Err("no template or stat row".to_owned()),
            };
            match written {
                Ok(entry) => {
                    entries.push(entry);
                    counts.spawned = counts.spawned.saturating_add(1);
                }
                Err(error) => {
                    counts.without_entry = counts.without_entry.saturating_add(1);
                    tracing::error!(
                        character_id = player.character.0,
                        npc_id = monster.template.0,
                        actor_id = id,
                        %error,
                        "0x03/0x05 entry of a spawned NPC not written"
                    );
                }
            }
            continue;
        }
        if let Some(pet) = instance
            .pets()
            .by_actor_id(id)
            .filter(|pet| pet.net.is_replicated())
        {
            // A summoned pet (Phase 4 Task 13): a dynamic actor, as a spawned NPC.
            if !sees(UnitRef::Pet(pet.id)) {
                counts.not_visible = counts.not_visible.saturating_add(1);
                out.push(Effect::RefuseActorRequest {
                    player: requester,
                    actor_id: id,
                });
            } else if entries.len() >= room {
                counts.over_bound = counts.over_bound.saturating_add(1);
            } else {
                match pet.spawn_list_entry() {
                    Ok(entry) => {
                        entries.push(entry);
                        counts.spawned = counts.spawned.saturating_add(1);
                    }
                    Err(error) => {
                        counts.without_entry = counts.without_entry.saturating_add(1);
                        tracing::error!(actor_id = id, %error, "0x03/0x05 entry of a pet not written");
                    }
                }
            }
            continue;
        }
        let Some((index, npc)) = zone.level_actors.npc_entry_by_actor_id(id) else {
            let other = instance
                .players()
                .find(|(_, other)| other.player.actor_id.get() == id);
            match other {
                Some((subject, _)) if !sees(UnitRef::Player(subject)) => {
                    counts.not_visible = counts.not_visible.saturating_add(1);
                    out.push(Effect::RefuseActorRequest {
                        player: requester,
                        actor_id: id,
                    });
                }
                Some(_) if entries.len() >= room => {
                    counts.over_bound = counts.over_bound.saturating_add(1);
                }
                Some((_, other)) => {
                    match (
                        other.player.remote_full_entry(),
                        other.player.remote_spawn_entry(),
                    ) {
                        (Ok(full), Ok(identity)) => {
                            entries.push(full);
                            compact.push(identity);
                            counts.players = counts.players.saturating_add(1);
                        }
                        (Err(error), _) | (_, Err(error)) => tracing::error!(
                            character_id = player.character.0,
                            subject_character_id = other.player.character.0,
                            %error,
                            "0x03/0x05 entry of a player not written"
                        ),
                    }
                }
                None => counts.unknown = counts.unknown.saturating_add(1),
            }
            continue;
        };
        if npc.interest_managed
            && !crate::unit::LevelActorIndex::new(index)
                .is_some_and(|level| holds(UnitRef::Level(level)))
        {
            counts.not_visible = counts.not_visible.saturating_add(1);
            out.push(Effect::RefuseActorRequest {
                player: requester,
                actor_id: id,
            });
            continue;
        }
        match npc.spawn_list_entry() {
            Ok(Some(_)) if entries.len() >= room => {
                counts.over_bound = counts.over_bound.saturating_add(1);
            }
            Ok(Some(entry)) => entries.push(entry),
            Ok(None) => counts.without_entry = counts.without_entry.saturating_add(1),
            Err(error) => {
                counts.without_entry = counts.without_entry.saturating_add(1);
                tracing::error!(
                    character_id = player.character.0,
                    actor = %npc.name,
                    %error,
                    "0x03/0x05 entry of a level NPC not written"
                );
            }
        }
    }
    counts.npcs = entries
        .len()
        .saturating_sub(counts.players)
        .saturating_sub(counts.spawned);
    // answered: an entry in the reply; refused: ids the requester cannot see (one violation each,
    // Task 20). The rest (over the bound, without an entry, its own, unknown) get no entry either.
    tracing::debug!(
        character_id = player.character.0,
        requested = request.entries.len(),
        answered = entries.len(),
        refused = counts.not_visible,
        npcs = counts.npcs,
        spawned = counts.spawned,
        players = counts.players,
        not_visible = counts.not_visible,
        over_bound = counts.over_bound,
        without_entry = counts.without_entry,
        own = counts.own,
        unknown = counts.unknown,
        "actor list request (0x03/0x05)"
    );
    // No entry, no answer: neither list goes out (the identity entries come only with full ones).
    if entries.is_empty() {
        return;
    }
    out.push(Effect::SendTcp {
        unit,
        msg: TcpMessage::ActorSpawnFullList(ActorSpawnFullList { entries }),
    });
    // Its 0x03/0x06, empty when the answer names no player (the official server's, see above).
    out.push(Effect::SendTcp {
        unit,
        msg: TcpMessage::ActorSpawnCompactRemoteList(ActorSpawnCompactRemoteList {
            entries: compact,
        }),
    });
}

/// Queues a message the player wrote; a writer error is a server-side fault and is logged.
fn send(
    out: &mut Vec<Effect>,
    unit: UnitRef,
    player: &Player,
    written: Result<TcpMessage, PlayerError>,
) {
    match written {
        Ok(msg) => out.push(Effect::SendTcp { unit, msg }),
        Err(error) => tracing::error!(
            character_id = player.character.0,
            %error,
            "reply not written"
        ),
    }
}

/// s2c 0x80: the echo of a ping (catalog `pong`).
pub(crate) fn pong(
    out: &mut Vec<Effect>,
    unit: UnitRef,
    sub_op: u8,
    qpc_ticks: u64,
    widget_ping: bool,
) {
    out.push(Effect::SendTcp {
        unit,
        msg: TcpMessage::Pong(Pong {
            sub_op,
            qpc_ticks,
            widget_ping,
        }),
    });
}
