//! The zone TCP session of a player inside its instance (plan Task 32): the entry built from a zone
//! login and the c2s messages of the connection.
//!
//! - **Entry** ([`enter`], called from the apply phase): the player entity is built from the
//!   admitted character ([`Player::from_row`]) with the values of this entry: the actor id
//!   (K94 P5), the session slot, the start time from the injected clock, the session key of the
//!   login and the account's bank money loaded with the character. Its first messages are the login
//!   burst ([`login_burst`], Task 23), queued before anything else the connection gets.
//! - **Messages** ([`on_message`], called from the compute phase): every reply is written by its
//!   entity (R-PROTO-6) and leaves in the replicate phase of the same tick (prototype
//!   `docs/timing-audit.md`: reply immediately). What the client sends is never trusted
//!   (R-PROTO-7): a request naming another actor than the player's own is a violation and gets no
//!   answer.
//!
//! | c2s | answer |
//! |---|---|
//! | 0x03/0x03 self compact request | 0x03/0x01 compact: the self identity ([`Player::self_identity`]) |
//! | 0x03/0x01 self full request | 0x03/0x01 full, compressed into the 0x04 envelope by its frame kind: the self state ([`Player::self_state`]); the client sets `ClinetReplication` only after it (prototype `docs/live-kick-investigation.md` item 5) |
//! | 0x03/0x0a self setup complete | none: what the server must answer is open in the catalog (gap list G-P1-31); logged |
//! | 0x03/0x05 actor list request | 0x03/0x05 actor spawn full list, compressed into the 0x04 envelope by its frame kind: one entry per requested level NPC or other player of the instance the requester can see, in request order, written by the NPC ([`actor_list`], Task 38a) or the player ([`Player::remote_full_entry`], Phase 2 Task 20); then 0x03/0x06 with the entries of the same players in the same order ([`Player::remote_spawn_entry`]). An id is answered while the requester's UDP connection holds the actor's channel: a player while it is in the requester's view (its pawn channel is open exactly then), a level NPC interest management opens from its first open on (its channel is never closed for relevancy, Phase 2 Task 19), a level NPC without interest management always (Task 38a). Any other player or interest-managed NPC gets no entry and one `UnexpectedMessage` violation (Low) per id; the own id and unknown ids get no entry and are counted in a `debug` line; nothing is sent when no entry is left |
//! | 0x02 SmoothSync state | none to the mover for an accepted move: a state whose timestamps or position are not finite is refused as malformed, one whose owner timestamp is not newer than the mover's last accepted one as a whole (no move, no turn, no broadcast; one Low `UnexpectedMessage`, Task 21); a finite one passes the speed check over the move history ([`crate::movement::speed`], K96, K108, G-P2-11 b) and becomes an [`Effect::MoveTo`] with an [`Effect::RecordMove`], or an [`Effect::RejectMove`]; a refusal under the `correct` policy brings the s2c 0x05 correction to the last accepted position ([`Effect::CorrectPosition`], [`crate::movement::correction`]); a full GM's move (authority 0, GM mode on or off, K131) the check refuses is applied and logged instead ([`Effect::UnjudgedMove`]), and a speed buff or slow changes the limit through the unit's speed slot, a stun or freeze holds it at 0 (Phase 3 Task 28, [`crate::buff::speed`], K96); a rotation without a position is an [`Effect::Turn`]; a sitting player that moves stands up first and its move is judged at the standing speed (Phase 3 Task 29, [`crate::posture`]). Every accepted state, and every state without a position, is then broadcast to the players that see the mover ([`Effect::MovementBroadcast`], s2c 0x02/0x02, Phase 2 Task 21) |
//! | 0x80/0x01..0x04 ping | 0x80 pong echoing the sub-opcode, the client's QPC ticks and its widget flag (catalog `pong`) |
//! | 0x82 client clean status report | none: logged at `info` with its verdict, never verified, no kick (K91 item 12, G-P1-12) |
//! | 0x05/0x01 town return request | the town return ([`crate::teleport::town`], Phase 2 Task 25): after the throttle, the HP check and a town point of the player's nation, a random spot within the point's RandomRadius, then [`crate::teleport::teleport_within_zone`]: s2c 0x05 with selector 3 to the player and to the players that see it; a refusal is s2c 0x38 with its reason |
//! | 0x05/0x03 gate teleport request | the gate use ([`crate::teleport::gate`], Phase 2 Task 27): the gate by (level, GUID), the destination by its index in the gate's menu; nation (s2c 0x38 Err-10), served zone (s2c 0x38 Err-11), click distance and level range (a violation, no answer), gold (always passes in Phase 2, the cost logged); a destination in the zone: [`crate::teleport::teleport_within_zone`] with selector 1; in another zone: the zone transfer through World ([`crate::world::TransferPort`]), then `TeleportUserSucces` and the departure |
//! | 0x05/0x04 channel change request | none to the client (no refusal message is known): the instance's checks ([`Instance::client_channel_change`], Phase 2 Task 28); an unknown channel or the player's own one is one Low `UnexpectedMessage`, an accepted change goes on to World's seat and cooldown checks and the zone transfer |
//! | 0x06 basic attack request | one swing ([`crate::combat::attack::on_request`], Phase 3 Task 24): the gates (state, interval on the server's clock, target, reach) and `GetDamage`; a landed hit writes the wear, s2c 0x15/0x02 and s2c 0x06; a request that lands nothing is answered with nothing (logged; a far faster stream is a `FloodRate` violation) |
//! | 0x18/0x00, 0x18/0x01 actor state flag | s2c 0x18 `actor_state_flag_broadcast` with the same flag and the sender's actor id, to the sender and its observers (Phase 3 Task 24, study S34): a target selected (0) or cleared (1); logged; no combat logic reads it, it names no skill and opens no speed window |
//! | 0x18/0x02 sit down request | the sit ([`crate::posture::request`], Phase 3 Task 29, R3-10): a living player that is not gathering sits (`PlayerResHpType` 1, the movement mode the speed check judges at 0, the regeneration clock restarted) and its flag 2 is echoed as s2c 0x18 to it and its observers, as captured; a dead or gathering player's request is one Low `UnexpectedMessage` |
//! | 0x18/0x03 stand-up request | a sitting player stands up ([`crate::posture::stand_up_request`], Phase 4 Task 23); echoed as s2c 0x18 with flag 3 like every captured c2s 0x18, also for a player that stands |
//! | 0x30 inventory move | the move, swap or merge ([`crate::item::inbound::move_request`], Phase 3 Task 19): s2c 0x30/0x01 with both slots once carried out, s2c 0x30/0x00 when refused; a slot outside the inventory is also a `MalformedPacket` violation |
//! | 0x12 weight report | none: compared with the server's weights, a mismatch logged at `debug` (K99, never trusted) |
//! | 0x19 skill cast | the magic engine (Phase 3 Task 25, [`crate::magic::flow`]): a cast-bar skill opens on phase 1 and lands on phase 3, an instant skill lands on its only request; s2c 0x19, 0x08/0x01, the effect records and s2c 0x20 last; a type-4 row lands as a buff entry ([`Effect::ApplyBuff`], Phase 3 Task 28), a speed buff through the unit's speed slot (K96); an unknown or off-bar magic id is one Low `UnexpectedMessage` and an s2c 0x20 refusal |
//! | 0x16 skill lock release | s2c 0x16 to the player and its observers ([`crate::magic::on_remove_skill_lock`], Phase 4 Task 23); it closes no cast, and a landing later than one state interval after it is refused |
//! | 0x37 `event_register`, `event_unregister` and 0x41 squad request | none at once: they go to the event service ([`crate::event::registration`], Phase 7 Task 14) |
//! | 0x27 party request (0x01, 0x03 to 0x05, 0x07 to 0x09) | none at once: it goes to World ([`crate::party`], Phase 5 Task 7), whose answer brings the party records of [`crate::party::wire`], or s2c 0x27/0x15 with the refusal's text; more than ten in a second are a `FloodRate` violation |
//! | 0x40/0x01 rune socket request | s2c 0x40: the changed socket after the commit, or the refusal's code ([`crate::item::rune`], Phase 5 Task 3) |
//! | any other decoded c2s message | none in Phase 1; logged at `debug` |
//!
//! The first answered self request (0x03/0x03 or 0x03/0x01) is the player's self spawn: it starts
//! the clock of the spawn protection of a blinking player ([`Effect::StartSpawnProtection`],
//! Task 38b; `player::abnormal`).
//!
//! A c2s opcode without a layout never reaches the instance: the endpoint's reader records the
//! `UnknownOpcode` violation at `warn`, drops the frame and keeps the connection (K91 item 3).

use crate::effect::Effect;
use crate::event::registration::{RegistrationRpc, Squad};
use crate::instance::{InboundTcp, Instance, InstanceDef, dispatch_tcp};
use crate::movement::{MovementConfig, SpeedCheckConfig};
use crate::party::PartyRequest;
use crate::player::points::PointCalendar;
use crate::player::tcp_out::{
    BurstContext, ServerEvents, SocialPorts, framing as player_framing, login_burst,
};
use crate::player::{Player, PlayerEntry, PlayerError, PlayerSession};
use crate::server_zone::ServerZone;
use crate::unit::ActorId;
use crate::world::{AdmissionId, TcpAdmission, TransferPort};
use ro_content::Content;
use ro_content::event::definition::EventModuleKind;
use ro_net_tcp::Framing;
use ro_protocol::tcp::{
    ActorStateFlag00, ActorStateFlag01, ClientCleanStatusReport, PingForegroundProcessWatchdog,
    PingKeepalive, PingSessionInitSkillTokenSeed, PingWidget,
};
use ro_protocol::wire_dump::WireDump;
use ro_protocol::{TcpMessage, constants};
use ro_util::CharacterId;
use ro_util::credential::SessionKey;
use std::sync::Arc;
use std::time::Instant;

mod movement;
mod replies;

use movement::{SpeedCheck, movement};
pub(crate) use replies::{
    actor_list, pong, self_compact, self_full, setup_complete, smoothsync_state,
};

/// Frame kind of s2c 0x80 (K94 P3).
const FRAMING_PONG: Framing = Framing::from_fact(constants::TCP_FRAME_TYPE_PONG);

/// Frame kind of s2c 0x03/0x05 (K94 P3).
const FRAMING_FULL_LIST: Framing =
    Framing::from_fact(constants::TCP_FRAME_TYPE_ACTOR_SPAWN_FULL_LIST);

/// The most 0x03/0x05 entries one player is answered per tick (guessed, our bound,
/// `docs/phase-1/guessed-values.md`). The client asks for up to 10 actors per request (every captured
/// request) and repeats unanswered requests about ten times a second (Task 38 session), and one frame
/// of at most `net.max_payload_len` bytes can name 255 ids: the bound keeps the answers of any flood
/// of requests small. It holds the 47 placed Dorion NPCs at once; an id over the bound gets no entry
/// in this tick, and the client asks for it again.
pub(crate) const ACTOR_LIST_ENTRIES_PER_TICK: usize = 64;

/// What the zone TCP session of the players of one instance needs (R-ARCH-8).
#[derive(Debug, Clone)]
pub struct TcpSessionDeps {
    /// The static content: class factors and the zone definition.
    pub content: Arc<Content>,
    /// The side-service URLs announced in s2c 0x35 (configuration, R-ARCH-9).
    pub social: SocialPorts,
    /// The server events that change s2c 0x35.
    pub events: ServerEvents,
    /// The tolerance of the speed check of client moves (K91 (6)).
    pub speed_check: SpeedCheckConfig,
    /// The movement rules: the move history, the policies of refused moves and the correction rate
    /// (Task 22, `[movement]`).
    pub movement: MovementConfig,
    /// The development wire log (plan Task 41): the players' UDP sessions and the TCP messages
    /// the instance sends write every message whose matrix record is not `implemented`.
    /// [`WireDump::off`] in production.
    pub wire: WireDump,
    /// Where a gate into another zone asks World for the transfer (Phase 2 Task 27):
    /// [`crate::world::WorldTransfers`] in the server, [`crate::world::NoTransfers`] without World.
    pub transfers: Arc<dyn TransferPort>,
    /// The server's local time, in which records name the end of a timed thing
    /// (`server_utc_offset_hours`, `docs/phase-4/wire-times.md`).
    pub server_zone: ServerZone,
}

/// The values of one entry the instance allocates.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct EntryIds {
    /// The runtime actor id (K94 P5).
    pub actor_id: ActorId,
    /// The session slot.
    pub session_idx: u32,
    /// `APlayerState::StartTime` in seconds.
    pub start_time_s: u32,
    /// The wall clock at the entry, Unix seconds: which worn items and which of the account's premiums
    /// have ended.
    pub now_unix_s: i64,
}

/// Why a zone login could not enter its instance. Every case is a server-side fault (content or
/// stored data the player entity cannot carry), logged at `error`.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum EnterError {
    /// The content has no definition of the instance's zone.
    #[error("the content has no definition of zone {0}")]
    NoZoneDefinition(i32),
    /// The player entity or its login burst could not be built.
    #[error(transparent)]
    Player(#[from] PlayerError),
}

/// Builds the player of an admitted zone login and its login burst.
///
/// # Errors
/// [`EnterError`] when the content lacks the zone or the stored character does not fit the player
/// entity.
pub(crate) fn enter(
    admission: &TcpAdmission,
    session_key: SessionKey,
    ids: EntryIds,
    deps: &TcpSessionDeps,
    def: &InstanceDef,
) -> Result<(Player, Vec<TcpMessage>), EnterError> {
    let zone = deps
        .content
        .zones
        .definition(def.zone)
        .ok_or(EnterError::NoZoneDefinition(def.zone.0))?;
    let entry = PlayerEntry {
        authority: admission.authority,
        actor_id: ids.actor_id,
        bank_money: admission.bank_money,
        seal_password: admission.seal_password.clone(),
        premiums: crate::premium::Premiums::from_stored(&admission.premiums, ids.now_unix_s),
        session: PlayerSession {
            session_key,
            session_idx: ids.session_idx,
            start_time_s: ids.start_time_s,
            // The first zone login (LoginType 1) is no level transfer.
            from_previous_level: false,
        },
        items: admission.items.clone(),
        shortcuts: admission.shortcuts.clone(),
        saved_skills: admission.saved_skills.clone(),
        professions: admission.professions.clone(),
        animals: admission.animals.clone(),
        helper: admission.helper,
        auto_loot: admission.auto_loot.clone(),
        quests: admission.quests.clone(),
        sign_ins: admission.sign_ins.clone(),
        bingo: admission.bingo.clone(),
    };
    let mut player = Player::from_row(&admission.row, entry, &deps.content)?;
    // Before the recalc, which projects the registered animals.
    player.server_zone = deps.server_zone;
    // The gate of the quest skills and the client's list read what is open now (K228 (2), K232).
    player.skill_unlocks =
        crate::quest::unlocks::SkillUnlocks::from_stored(&admission.unlocked_skills);
    player.refresh_unlocked_skills(&deps.content);
    player.quests.set_next_spin(admission.next_wheel_spin);
    player.punishments = Arc::clone(&admission.punishments);
    // Before the burst, which carries the action points (Phase 6 Task 18).
    let entered_at = jiff::Timestamp::from_second(ids.now_unix_s).ok();
    if let Some(period) = entered_at.and_then(|at| PointCalendar::default().period(at)) {
        player.load_point_month(period, admission.row.action_points_reset_day);
    }
    // Before the recalc and the burst: a level may come of it (Phase 5 Task 8).
    player.add_owed_quest_points(&deps.content)?;
    // The recalc with the clock: gear that expired while the character was away gives nothing.
    player.recalc_at_entry(&deps.content, ids.now_unix_s)?;
    // the player is on this instance's channel; it is saved with the character (K127)
    player.channel = def.channel;
    // a member of a room knows where it came from and its team (Phase 7 Task 4a)
    player.room = admission.room;
    // Among prepared characters nothing of the stay may reach the stored one, from its first moment on: also of
    // a player that never chooses a character (Phase 7 Task 17).
    let plays_prepared = admission.room.is_some_and(|seat| {
        deps.content
            .events
            .definition(seat.event)
            .is_some_and(|event| event.module == EventModuleKind::Deathmatch)
    });
    if plays_prepared {
        player.detach();
    }
    if let Some(team) = admission.room.and_then(|seat| seat.team) {
        player.activity.team = team.get();
    }
    let burst = login_burst(
        &player,
        &BurstContext {
            zone,
            channel: def.channel,
            social: deps.social.clone(),
            events: deps.events,
            guid_hash: admission.guid_hash.clone(),
        },
    )?;
    Ok((player, burst))
}

/// The catalog frame kind (K94 P3) of a message the session sends; `None` for a message it never
/// sends.
pub(crate) fn framing(msg: &TcpMessage) -> Option<Framing> {
    match msg {
        TcpMessage::Pong(_) => Some(FRAMING_PONG),
        TcpMessage::ActorSpawnFullList(_) => Some(FRAMING_FULL_LIST),
        other => crate::combat::records::framing(other)
            .or_else(|| crate::magic::records::framing(other))
            .or_else(|| crate::buff::records::framing(other))
            .or_else(|| crate::npc::tcp_out::framing(other))
            .or_else(|| crate::party::wire::framing(other))
            .or_else(|| crate::event::notice::framing(other))
            .or_else(|| crate::social::clan::wire::framing(other))
            .or_else(|| player_framing(other)),
    }
}

/// Turns one c2s message of `character`, read by the connection of `admission` and taken in the
/// tick that started at `now`, into effects (compute phase, read-only). A message of another
/// admission than the player's current one is dropped (G-P2-23).
pub(crate) fn on_message(
    instance: &Instance,
    character: CharacterId,
    admission: AdmissionId,
    msg: &TcpMessage,
    now: Instant,
    out: &mut Vec<Effect>,
) {
    let Some(id) = instance.player_id(character) else {
        // The player left (or never entered) earlier; its connection is closing.
        tracing::debug!(
            character_id = character.0,
            "tcp message of a character that is not in the instance dropped"
        );
        return;
    };
    let Some(placed) = instance.player(id) else {
        return;
    };
    if placed.admission != admission {
        // A replaced connection's last frame, read before its close and delivered after the newer
        // join of the character (G-P2-23): it is not this player's, so it is neither answered nor
        // checked (no violation for its stale actor id).
        instance.record_stale_tcp_frame();
        tracing::debug!(
            character_id = character.0,
            admission = admission.get(),
            current = placed.admission.get(),
            "tcp message of a replaced connection dropped"
        );
        return;
    }
    // The inbound seam (Phase 3 Task 15): the message is classified once, then dispatched to
    // the handler of the system that owns it.
    match inbound(msg) {
        Some(request) => dispatch_tcp(instance, id, placed, request, now, out),
        None => not_served(character, msg),
    }
}

/// The request a c2s message is, if the instance serves it ([`InboundTcp`]): the one place where
/// a zone TCP message is classified (the inbound seam, Phase 3 Task 15).
pub fn inbound(msg: &TcpMessage) -> Option<InboundTcp<'_>> {
    Some(match msg {
        TcpMessage::ActorSelfCompactRequest(request) => InboundTcp::SelfCompact(request),
        TcpMessage::ActorSelfFullRequest(request) => InboundTcp::SelfFull(request),
        TcpMessage::ActorSelfSetupComplete(event) => InboundTcp::SetupComplete(event),
        TcpMessage::ActorListRequest(request) => InboundTcp::ActorList(request),
        TcpMessage::PositionSmoothsyncState(state) => InboundTcp::Movement(state),
        TcpMessage::PingWidget(ping) => InboundTcp::Ping {
            sub_op: PingWidget::SUB_OPCODE,
            qpc_ticks: ping.qpc_ticks,
            widget_ping: ping.widget_ping,
        },
        // The keepalive, session-init and watchdog pings carry the widget flag as the catalog
        // constant 0 (the decoder refuses any other value), so its echo is `false`.
        TcpMessage::PingKeepalive(ping) => InboundTcp::Ping {
            sub_op: PingKeepalive::SUB_OPCODE,
            qpc_ticks: ping.qpc_ticks,
            widget_ping: false,
        },
        TcpMessage::PingSessionInitSkillTokenSeed(ping) => InboundTcp::Ping {
            sub_op: PingSessionInitSkillTokenSeed::SUB_OPCODE,
            qpc_ticks: ping.qpc_ticks,
            widget_ping: false,
        },
        TcpMessage::PingForegroundProcessWatchdog(ping) => InboundTcp::Ping {
            sub_op: PingForegroundProcessWatchdog::SUB_OPCODE,
            qpc_ticks: ping.watchdog_qpc_ticks,
            widget_ping: false,
        },
        TcpMessage::ClientCleanStatusReport(report) => InboundTcp::CleanStatusReport(report),
        TcpMessage::TownReturnRequest(_) => InboundTcp::TownReturn,
        TcpMessage::GateTeleportRequest(request) => InboundTcp::GateTeleport(request),
        TcpMessage::ChannelChangeRequest(request) => InboundTcp::ChannelChange(request),
        TcpMessage::BasicAttackRequest(request) => InboundTcp::BasicAttack(request),
        TcpMessage::ActorStateFlag00(_) => InboundTcp::StateFlag(ActorStateFlag00::SUB_OPCODE),
        TcpMessage::ActorStateFlag01(_) => InboundTcp::StateFlag(ActorStateFlag01::SUB_OPCODE),
        TcpMessage::SitDownRequest(_) => InboundTcp::SitDown,
        TcpMessage::StandUpRequest(_) => InboundTcp::StandUp,
        TcpMessage::SkillCast(cast) => InboundTcp::SkillCast(cast),
        TcpMessage::SendRemoveSkillLock(request) => InboundTcp::RemoveSkillLock(request),
        TcpMessage::ServerPlayerMagicAttackArrowTargeted(request) => {
            InboundTcp::ArrowRelease(crate::magic::ArrowRelease {
                skill_id: request.skill_id,
                target: Some((request.target_actor_id, request.target_realm)),
            })
        }
        TcpMessage::ServerPlayerMagicAttackArrowNoTarget(request) => {
            InboundTcp::ArrowRelease(crate::magic::ArrowRelease {
                skill_id: request.skill_id,
                target: None,
            })
        }
        TcpMessage::BuffCancelRequest(request) => InboundTcp::BuffCancel(request),
        TcpMessage::ServerMoveInventoryStack(request) => InboundTcp::MoveStack(request),
        TcpMessage::StatPairWeightReport(report) => InboundTcp::WeightReport(report),
        TcpMessage::SendEquipItem(request) => InboundTcp::Equip(request),
        TcpMessage::SendUnequipItem(request) => InboundTcp::Unequip(request),
        TcpMessage::PlayerChangeMountRequest(request) => InboundTcp::ChangeMount(request),
        TcpMessage::RuneSocketRequest(request) => InboundTcp::RuneSocket(request),
        // The number decides; the name beside it is the client's own text and is not read.
        TcpMessage::EventRegister(r) => InboundTcp::Registration(RegistrationRpc::Register {
            event: r.event_id,
            accept_unbalanced: r.accept_unbalanced_party,
        }),
        TcpMessage::EventUnregister(_) | TcpMessage::SquadGameCancelFindMatch(_) => {
            InboundTcp::Registration(RegistrationRpc::Unregister)
        }
        TcpMessage::SquadGameFindMatch(r) => {
            let players = r.players.iter().map(|p| (p.player_id, p.player_role));
            InboundTcp::Registration(RegistrationRpc::Squad(Squad::of(players)))
        }
        TcpMessage::PartyInvite(r) => InboundTcp::Party(PartyRequest::Invite(r.user_id)),
        TcpMessage::PartyInviteAccept(r) => {
            InboundTcp::Party(PartyRequest::Accept(r.invite_part_id))
        }
        TcpMessage::PartyInviteDecline(r) => {
            InboundTcp::Party(PartyRequest::Decline(r.invite_part_id))
        }
        TcpMessage::PartyLeave(_) => InboundTcp::Party(PartyRequest::Leave),
        TcpMessage::PartyDisband(_) => InboundTcp::Party(PartyRequest::Disband),
        TcpMessage::PartyKickMember(r) => InboundTcp::Party(PartyRequest::Kick(r.member_id)),
        TcpMessage::PartyChangeLeader(r) => {
            InboundTcp::Party(PartyRequest::Promote(r.new_leader_id))
        }
        TcpMessage::PartySetTarget(r) => InboundTcp::PartyTarget(r.target_id),
        other if crate::social::clan::wire::ClanRequest::is_one(other) => InboundTcp::Clan(other),
        _ => return None,
    })
}

/// c2s 0x82: kept in the log, never verified and never a kick in Phase 1 (K91 item 12, G-P1-12;
/// verification is a Phase 8 gap-list item). The verdict text is the client's: logged escaped.
pub(crate) fn clean_status_report(character: CharacterId, report: &ClientCleanStatusReport) {
    tracing::info!(
        character_id = character.0,
        verdict = ?String::from_utf8_lossy(report.clean_status_text.as_bytes()),
        "client clean status report (not verified)"
    );
}

/// A decoded c2s message no Phase 1 system serves: logged at `debug` with its opcode and dropped.
fn not_served(character: CharacterId, msg: &TcpMessage) {
    if !tracing::enabled!(tracing::Level::DEBUG) {
        return;
    }
    // Only for the debug line: the opcode and sub-opcode are the first two bytes of the payload.
    let mut payload = Vec::new();
    let (opcode, sub_opcode) = match msg.encode(&mut payload) {
        Ok(()) => (payload.first().copied(), payload.get(1).copied()),
        Err(_) => (None, None),
    };
    tracing::debug!(
        character_id = character.0,
        opcode,
        sub_opcode,
        "tcp message not served in phase 1 dropped"
    );
}
