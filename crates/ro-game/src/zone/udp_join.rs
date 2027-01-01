//! A player's UDP session in its instance (Task 33): the UE connection the endpoint attached, driven
//! every tick, the join of the world (NMT_Welcome, the actor channels of the player and the world)
//! and the PlayerController RPC sequence (prototype `docs/pc-rpc-sequence.md` "Sequence").
//!
//! **Receiving** (apply phase, R-ARCH-2): [`UdpSession::on_datagram`] feeds a datagram to the
//! connection; delivery reports go to the connection's package map (export acknowledgements) and
//! to every channel's shadow state (`RepShadow`); control messages run the join (NMT_Netspeed,
//! NMT_Join); RPC calls of the client are decoded with the generated parameter codecs and answered.
//! A datagram the connection refuses closes it (the engine's `ENetCloseResult`, including an
//! undecodable control message: `ControlChannelMessageUnknown`).
//!
//! **Sending** (replicate phase): [`UdpSession::replicate`] writes the join once NMT_Join came, the
//! replies of this tick, the channel closes and opens of interest management (Phase 2 Task 19,
//! [`remote_actors`]), the property updates of every open channel whose class is due
//! ([`ZoneNet::update_due`](crate::zone::world_actors::ZoneNet::update_due), its
//! `NetUpdateFrequency`), and polls the connection. A
//! bunch is written content first; its object references then get their export sections from the
//! connection's package map (`write_exports`, each section its own export piece, never split).
//! Every send call is recorded with what it carries, so that the connection's reports of the poll
//! commit exports to their packets (`ExportCommit`) and mark property fields as sent to the shadow
//! (`BunchSent`), or let a dropped unreliable update's fields become pending again.
//!
//! **Join order** (capture `zone-20261204-141121-multi` frames 1450–1486, pinned by the golden
//! test): PlayerController open; `ClinetLoginPlayerController`; `ClientSetHUD`;
//! `ClientVoiceHandshakeComplete` + `ClientEnableNetworkVoice` +
//! `ClientUpdateMultipleLevelsStreamingStatus` + `ClientFlushLevelStreaming` + `ClientCapBandwidth` +
//! `ClinetSendNft` (the two streaming calls are not in that capture: the recordings of 2026-12-22 to -26
//! hold them with the voice at every join, K385 section F, in the engine's `GenericPlayerInitialization`
//! order); PlayerState open; `ClientRestart`; `ClientSetViewTarget` +
//! `ClientSetCameraMode` + `ClientSetRotation`; pawn open; `ChangeAbilty` (unreliable);
//! `PlayerPostBegin` + `Client_SetAutoLootingOptionsResult`; the PlayerController's `Pawn` property;
//! SocialGameState_C open; the level's placed actors (Task 35, [`level_actors`]) that interest
//! management does not open: its chat areas, the WorldSettings open, then (without interest
//! management only) its NPCs, each group in actor-name order (the capture opens
//! `ChatAreaMaradon_2` before `WorldSettings_1`; its NPCs came later, by relevancy: Phase 2 Task 19
//! opens them when they enter the player's view). RPCs joined by `+` share one bunch, as the official
//! server's bunch merging grouped them; the client takes any grouping. The PlayerController opens
//! without its `Pawn` (the pawn does not exist yet at that point of the engine's PostLogin), which
//! follows in a property update after the pawn's open.
//!
//! **Replies** to the client's calls (prototype "Sequence", frames 1544 → 1547/1551/1620): each
//! reply is its own bunch except the reliable quest answers, which share one; the replies to one
//! datagram leave together, `Client_UpdateServerTime` in a datagram of its own (prototype iter-61).
//! `ServerGetNpcClinet` is answered with one `InitNpcClinet` bunch per request (capture frames
//! 1911 → 1917-1983), see [`level_actors`].
//! The reply to `AuthorizeEnterGame` also carries `Client_ReceiveSystemMessage`, the zone-entry
//! line ("You have entered Dorion 1", K136, G-P3-24), as a call on the controller's
//! `SocialSystemComponent` sub-object between `ClientSetViewTarget` and `Client_LoadPlayer` (frame
//! 1547).
//! Not sent: `AntiCheatMessageToClient` (G-P1-29). `Client_UpdateSequentialDetails` is no part of the
//! join: it answers the client's own request ([`crate::daily::sign_in`], Phase 7 Task 27). Client calls
//! without a reply in Phase 1 are logged at debug.
//!
//! **Losses.** `RepShadow::on_lost` makes the whole changelist of a lost bunch pending again, as
//! the engine merges a NAK'd changelist into the next send (Phase 2 G-P2-22 (b)). A lost reliable
//! open is resent by the channel layer and its fields also become pending again, so they may go out
//! once more in an unreliable update (only the first `BunchSent` of a send call books the shadow).
//! Exports follow every reference of a bunch, so an object referenced again after its export section
//! closed is exported again in the next one (G-P2-22 (a)).
//!
//! **Dynamic actors** (Phase 3 Task 20, `zone::dynamic_actors`): an actor the instance spawned (a
//! spawned NPC, `BP_NPC_Base_C`) is opened like a remote pawn, as a dynamic actor with its spawn
//! information (its class's archetype, the level, location, facing and, while it moves, its
//! velocity) and its full state, then the empty blocks of its default sub-objects; it closes with
//! its kind's reason (`Relevancy`) when it leaves the view or is removed, and a reopen names the same
//! NetGUID on any free channel index.
//!
//! **Interest management** (Phase 2 Task 19): the session keeps the subjects interest management
//! shows its player ([`UdpSession::show`], [`UdpSession::hide`], called by
//! [`UdpChannels`](crate::zone::remote_actors::UdpChannels) at the end of apply). In replicate it
//! first closes the channels of hidden remote pawns (`Relevancy` or `Destroyed`) and of remote pawns
//! that are gone or were replaced, then opens a channel for every shown subject without one whose
//! actor exists: a level actor stably named, a remote pawn with its spawn information and its full
//! state for a connection that does not own it. A closed channel's shadow goes with it, so a reopen
//! sends the full state again. A placed level actor (a net-startup actor) keeps its channel once
//! opened: out of view its property updates stop, back in view they resume with every field that
//! changed meanwhile, and it is never opened again. The engine keeps startup actors' channels open
//! (UE 5.8.2 `NetDriver.cpp:5876-5888`, `UNetDriver::ServerReplicateActors_ProcessPrioritizedActorsRange`),
//! and official session 2 shows it: no placed `NPC_C` closed while the player was up to 1.1 km
//! away, their channels stayed silent and carried bunches again on return
//! (`docs/phase-2/blockers.md` R-01 #12). A channel the client closes is
//! forgotten with the connection's index; its subject is not opened again before it disappears and
//! appears anew.
//!
//! The UDP NMT_Login's `MyUserId` is not compared with the TCP login (only its single-use GuidHash
//! binds the connection to the player, K91 (5)); comparing it is a later hardening.
//!
//! [`level_actors`]: crate::zone::level_actors
//! [`remote_actors`]: crate::zone::remote_actors

use crate::death::DeathCall;
use crate::helper::HelperCall;
use crate::instance::{DisappearReason, InboundRpc, InstanceId, Outbound};
use crate::item::inbound::ItemRpcName;
use crate::item::{ItemCall, ItemRpc};
use crate::options::OptionCall;
use crate::party::wire::PartyCall;
use crate::player::{PlayerActorIds, rpc_out};
use crate::premium::PremiumCall;
use crate::progression::ProgressionCall;
use crate::refusal_log::RefusalLog;
use crate::social::clan::wire::ClanCall;
use crate::social::companions::CompanionCall;
use crate::unit::{PlayerId, UnitRef};
use crate::violation::{Severity, Violation, ViolationContext, ViolationKind};
use crate::zone::dynamic_actors::DynamicKind;
use crate::zone::remote_actors::close_reason;
use crate::zone::world_actors::{ZoneNet, ZoneSetupError, fact_class};
use crate::zone::{OutboundDatagram, UdpLinkId};
use ro_bitstream::{BitReader, BitWriter};
use ro_content::overrides::window::WindowRow;
use ro_net_ue::export::{ConnectionPackageMap, ExportError, PackageMapContext};
use ro_net_ue::netguid::NetGuidError;
use ro_net_ue::replication::ContentObject;
use ro_net_ue::{Bits, BunchId, BunchPayload, ConnError, MAX_SINGLE_BUNCH, NetGuid, UeConnection};
use ro_protocol::enums::EChannelCloseReason;
use ro_protocol::nmt::{NmtMessage, Welcome};
use ro_protocol::refusal::Refusal;
use ro_protocol::rep::RepContext;
use ro_protocol::rpcs::mmo_player_controller_c as pc;
use ro_protocol::rpcs::mmo_player_state_c as ps;
use ro_protocol::rpcs::modular_player_character_c as pawn;
use ro_protocol::rpcs::social_system_component_c as social;
use ro_protocol::tables::ClassInfo;
use ro_protocol::udp;
use ro_protocol::ue::ObjectRef;
use ro_protocol::wire_dump::{Flow, Outcome, RpcObject, WireTap};
use ro_protocol::{DecodeError, EncodeError, FString, facts};
use ro_util::{CharacterId, TokenBucket};
use std::collections::{HashMap, HashSet, VecDeque};
use std::sync::Arc;

mod actors;
mod appearance;
mod calls;
mod clan;
mod close;
mod companions;
mod death;
mod duel;
mod dungeon;
mod events;
mod field_gate;
mod gm;
mod helper;
mod items;
mod join_write;
mod localized;
mod loot;
mod npc_skill;
mod options;
mod party;
mod portal;
mod premium;
mod progression;
mod quests;
mod receive;
mod replicate;
mod shop;
mod sign_in;
mod stall;
mod streaming;
mod sub_objects;
mod tower;
mod trade;
mod upgrade;

pub use close::{
    CLOSE_REASON, KickNotice, LOGIN_CLOSE_REASON, LOGIN_REFUSED_TEXT, SECURITY_VIOLATION_TEXT,
    SHUTDOWN_KEY, SHUTDOWN_TEXT,
};

use actors::{ActorChannel, ActorKey, Open, PlayerActors, Reply, SentRecord, Stage};
use calls::{Call, decode_call, params, params_into, rpc_block, sub_object_class};

/// Most send calls whose export sections are kept for later export commits (a reliable bunch's
/// pieces are committed again on every resend). An older call's exports that are resent after it
/// was forgotten are not committed, so the package map re-exports them later: harmless. Our own
/// bound, `guessed` (docs/phase-1/guessed-values.md).
const MAX_SENT_RECORDS: usize = 4096;

/// Why a session cannot go on. The session is closed and the link ended.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
    /// The client broke the connection protocol (R-SEC-3 records it).
    #[error("connection: {0}")]
    Conn(#[from] ConnError),
    /// A bunch of the server could not be written (a server bug, never the client's).
    #[error("encode: {0}")]
    Encode(#[from] EncodeError),
    /// An export could not be written.
    #[error("export: {0}")]
    Export(#[from] ExportError),
    /// The NetGUID cache refused an object.
    #[error("netguid: {0}")]
    NetGuid(#[from] NetGuidError),
    /// The world's classes or paths are missing.
    #[error("zone: {0}")]
    Zone(#[from] ZoneSetupError),
    /// The client gave the connection up with this control message (Phase 8 Task 14).
    #[error("the client gave the connection up: NMT_{0}")]
    GivenUp(&'static str),
    /// The client closed its control channel.
    #[error("the client closed the connection")]
    ClosedByClient,
}

impl SessionError {
    /// Whether a queue of the connection ran over because the client acknowledges too slowly.
    pub fn is_overflow(&self) -> bool {
        matches!(
            self,
            Self::Conn(ConnError::ReliableBufferOverflow(_) | ConnError::ControlQueueOverflow)
        )
    }

    /// Whether what the client itself sent broke the connection (R-SEC-3). Bad packets faster than the quota
    /// are not: anybody can send them from the player's address (P9-593), so they put nothing on its ladder.
    pub fn is_client_fault(&self) -> bool {
        matches!(self, Self::Conn(_))
            && !self.is_overflow()
            && !matches!(self, Self::Conn(ConnError::BadPacketRate))
    }
}

/// The class of the player's controller.
const PC_CLASS: &ClassInfo = &udp::MMO_PLAYER_CONTROLLER_C;
/// The class of the player's PlayerState.
const PS_CLASS: &ClassInfo = &udp::MMO_PLAYER_STATE_C;
/// The class of the player's pawn.
const PAWN_CLASS: &ClassInfo = &udp::MODULAR_PLAYER_CHARACTER_C;
/// The class of the game state.
const GS_CLASS: &ClassInfo = &udp::SOCIAL_GAME_STATE_C;
/// The class of the level's WorldSettings.
const WS_CLASS: &ClassInfo = &udp::WORLD_SETTINGS;

/// What a received datagram changed beyond the session.
#[derive(Debug, Default)]
pub struct Received {
    /// The client sent `AuthorizeEnterGame`: the zone TCP side sends its 0x31 (Task 23's writer).
    pub enter_game_authorized: bool,
    /// The calls skipped because the client sent more than [`crate::pace::CALLS`] allows.
    pub skipped_calls: u32,
    /// Violations of the client to record.
    pub violations: Vec<Violation>,
    /// The calls the server refuses on purpose, in order ([`ro_protocol::refusal`]), those with an
    /// answer included; [`UdpSession::record_refusals`] counts and logs them.
    pub refusals: Vec<&'static Refusal>,
    /// What the client says about being a GM (`E106F975E`), if it said it: the instance compares it with
    /// the account (Phase 8 Task 19).
    pub gm_claim: Option<bool>,
    /// The RPCs of the datagram that the instance serves, in order (the inbound seam, Phase 3
    /// Task 15: a new request is a variant of [`InboundRpc`], not a field here). The skill-bar
    /// saves (RPC 304) are checked against the content's magic table and applied (Phase 2 Task
    /// 11); the GM panel's calls (`Server_Gm*` on the `SocialSystemComponent_C` sub-object) pass
    /// the sender's authority check (Phase 2 Task 29, [`crate::gm`]).
    pub rpcs: Vec<InboundRpc>,
}

/// One player's UDP connection in the instance.
#[derive(Debug)]
pub struct UdpSession {
    character: CharacterId,
    link: UdpLinkId,
    conn: Box<UeConnection>,
    out: Outbound<OutboundDatagram>,
    package_map: ConnectionPackageMap,
    stage: Stage,
    /// The connection's CurrentNetSpeed (NMT_Netspeed, clamped).
    net_speed: i32,
    actors: Option<PlayerActors>,
    channels: HashMap<ActorKey, ActorChannel>,
    replies: Vec<Reply>,
    /// `TeleportUserSucces` of the player's zone transfer (Phase 2 Task 27), written in the next
    /// replicate phase on the PlayerState.
    teleport_success: Option<Box<ps::TeleportUserSuccesParams>>,
    sent: HashMap<BunchId, SentRecord>,
    sent_order: VecDeque<BunchId>,
    possession_acknowledged: bool,
    /// `AuthorizeEnterGame` was answered (once per session).
    enter_game_authorized: bool,
    short_timeout: bool,
    /// Level NPCs without an init seed whose request was logged (once per connection).
    unseeded_logged: HashSet<usize>,
    /// The subjects interest management shows the player, in the order they appeared (Phase 2
    /// Task 19); each has a channel once its actor exists.
    shown: Vec<UnitRef>,
    /// Channels of subjects that left the player's view, closed in the next replicate phase.
    to_close: Vec<(ActorKey, EChannelCloseReason)>,
    /// Scratch list of the channel keys a replicate phase updates, in order (kept for its
    /// allocation, R-RUST-7).
    update_keys: Vec<ActorKey>,
    /// Progression RPCs queued in this tick's apply phase (Phase 3 Task 27), written in the
    /// replicate phase once the join is written.
    progression_calls: Vec<ProgressionCall>,
    /// Premium RPCs queued in this tick's apply phase (Phase 4 Task 14), written in the replicate
    /// phase after the progression RPCs.
    premium_calls: Vec<PremiumCall>,
    /// Player helper RPCs queued in this tick's apply phase (Phase 4 Task 33), written in the
    /// replicate phase after the premium RPCs.
    helper_calls: Vec<HelperCall>,
    /// Settings RPCs queued in this tick's apply phase (Phase 4 Task 35), written after them.
    option_calls: Vec<OptionCall>,
    /// Party RPCs queued in this tick's apply phase (Phase 5 Task 7), written after them on the
    /// PlayerState.
    party_calls: Vec<PartyCall>,
    /// Clan RPCs queued in this tick's apply phase (Phase 6 Task 10), written after them.
    clan_calls: Vec<ClanCall>,
    /// What the party board and the away mark queued in this tick's apply phase (Phase 6 Tasks 8 and
    /// 14), written after them on the `SocialSystemComponent`.
    companion_calls: Vec<CompanionCall>,
    /// What the client may still call ([`crate::pace::CALLS`]).
    calls: TokenBucket,
    /// Answers to the client's level visibility messages (Phase 5 Task 5c), written after them.
    level_acks: Vec<pc::ClientAckUpdateLevelVisibilityParams>,
    /// The development wire log of this connection (Task 41; off in production).
    wire: WireTap,
    /// Inventory RPCs on the player's pawn queued in this tick's apply phase (Phase 3 Task 19),
    /// written in the replicate phase once the join is written.
    item_calls: Vec<ItemCall>,
    /// The last trade record written: its channel and bunch (`trade.rs`).
    trade_sent: Option<(ro_net_ue::ChannelIndex, ro_net_ue::BunchId)>,
    /// The last list of a stall written to the client ([`UdpSession::stall_list_seen`]).
    stall_sent: Option<(ro_net_ue::ChannelIndex, ro_net_ue::BunchId)>,
    /// Death and revive RPCs queued in this tick's apply phase (Phase 3 Task 26), written in the
    /// replicate phase after the inventory RPCs.
    death_calls: Vec<DeathCall>,
    /// Calls of the monsters' scripted skills queued in this tick's apply phase (Phase 4 Task 38c),
    /// written before the death RPCs.
    npc_skill_calls: Vec<crate::npc::skill_calls::NpcSkillCall>,
    /// Portal gates that came back in this tick's apply phase (BATCH21-L), whose `SpawnInit` is written after the
    /// monsters' skill calls (`portal.rs`).
    portal_spawn_inits: Vec<crate::npc::NpcKey>,
    /// GM records queued in this tick's apply phase (Phase 3 Task 32), written in the replicate
    /// phase after the progression RPCs.
    gm_calls: Vec<crate::gm::GmClientCall>,
    /// Edited skill and trigger rows the client has not been told of yet (`gm.rs`), the oldest first.
    client_rows: VecDeque<Arc<WindowRow>>,
    /// What was logged about the client's refused calls.
    refusals: RefusalLog,
    /// The classes of the actors the client could not build, each counted once.
    failed_classes: Vec<&'static str>,
    /// The `ClientReceiveLocalizedMessage` calls due after this tick's events (`localized.rs`).
    localized_messages: u8,
}

/// `CurrentNetSpeed` for a client's requested rate (`udp.net_driver.min/max_client_rate`).
fn clamp_net_speed(rate: i32) -> i32 {
    let min = i32::try_from(facts::UDP_NET_DRIVER_MIN_CLIENT_RATE).unwrap_or(i32::MAX);
    let max = i32::try_from(facts::UDP_NET_DRIVER_MAX_CLIENT_RATE).unwrap_or(i32::MAX);
    rate.clamp(min, max.max(min))
}

fn violation(
    character: CharacterId,
    kind: ViolationKind,
    severity: Severity,
    detail: &'static str,
) -> Violation {
    Violation {
        kind,
        severity,
        context: ViolationContext {
            character: Some(character),
            opcode: None,
            detail,
        },
    }
}

/// The `RepContext` of a client bunch: object references are read, never resolved here.
struct ClientRefs;

impl RepContext for ClientRefs {
    fn object_written(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), EncodeError> {
        Ok(())
    }
    fn object_read(&mut self, _: &ObjectRef, _: &'static str) -> Result<(), DecodeError> {
        Ok(())
    }
}

/// Reads `n` bits of `r` into their own buffer.
fn take_bits(r: &mut BitReader<'_>, n: usize) -> Result<Bits, DecodeError> {
    const FIELD: &str = "content block payload";
    let mut w = BitWriter::new();
    let mut left = n;
    while left > 0 {
        let chunk = left.min(32);
        let chunk_u32 = u32::try_from(chunk).unwrap_or(32);
        let value = r.read_bits(chunk_u32).map_err(|_| DecodeError::Truncated {
            field: FIELD,
            needed: left,
            remaining: r.remaining(),
        })?;
        w.write_bits(value, chunk_u32);
        left -= chunk;
    }
    Ok(Bits::from_writer(w))
}

impl UdpSession {
    /// The session of an attached connection; sends NMT_Welcome (LevelName = the zone's level,
    /// GameName = the game mode class, no redirect).
    ///
    /// # Errors
    /// [`SessionError`] when the welcome cannot be queued.
    pub fn attach(
        character: CharacterId,
        link: UdpLinkId,
        mut conn: Box<UeConnection>,
        out: Outbound<OutboundDatagram>,
        zone: &ZoneNet,
        wire: WireTap,
    ) -> Result<Self, SessionError> {
        let game_mode = fact_class(facts::UDP_GAME_STATE_GAME_MODE_CLASS)?;
        let welcome = NmtMessage::Welcome(Welcome {
            level_name: FString::new(&zone.level_path),
            game_name: FString::new(game_mode.path),
            redirect_url: FString::new(""),
        });
        conn.send_control(&welcome)?;
        wire.nmt(Flow::Out, &welcome, Outcome::Sent);
        Ok(Self {
            character,
            link,
            conn,
            out,
            package_map: ConnectionPackageMap::new(),
            stage: Stage::Welcomed,
            // Until NMT_Netspeed (which the client sends before NMT_Join) the lowest rate.
            net_speed: clamp_net_speed(0),
            actors: None,
            channels: HashMap::new(),
            replies: Vec::new(),
            teleport_success: None,
            sent: HashMap::new(),
            sent_order: VecDeque::new(),
            possession_acknowledged: false,
            enter_game_authorized: false,
            short_timeout: false,
            unseeded_logged: HashSet::new(),
            shown: Vec::new(),
            to_close: Vec::new(),
            update_keys: Vec::new(),
            progression_calls: Vec::new(),
            premium_calls: Vec::new(),
            helper_calls: Vec::new(),
            option_calls: Vec::new(),
            party_calls: Vec::new(),
            clan_calls: Vec::new(),
            companion_calls: Vec::new(),
            calls: crate::pace::CALLS.bucket(),
            level_acks: Vec::new(),
            wire,
            item_calls: Vec::new(),
            trade_sent: None,
            stall_sent: None,
            death_calls: Vec::new(),
            npc_skill_calls: Vec::new(),
            portal_spawn_inits: Vec::new(),
            gm_calls: Vec::new(),
            client_rows: VecDeque::new(),
            refusals: RefusalLog::default(),
            failed_classes: Vec::new(),
            localized_messages: 0,
        })
    }

    /// The link of the connection.
    pub fn link(&self) -> UdpLinkId {
        self.link
    }

    /// The client id of the link's last handshake: a client that moved to another address may have a new
    /// one (K107, G-P8-11 (b)).
    pub(crate) fn set_client_id(&mut self, client_id: u8) {
        self.conn.set_client_id(client_id);
    }

    /// Tells the client to close itself (`B9C2B9E`), in this tick's replicate phase.
    pub(crate) fn tell_quit(&mut self) {
        if !self.replies.contains(&Reply::QuitGame) {
            self.replies.push(Reply::QuitGame);
        }
    }

    /// Opens the client's captcha window for `kind`, in this tick's replicate phase.
    pub(crate) fn ask_captcha(&mut self, kind: ro_protocol::enums::ECaptchaType) {
        self.replies.push(Reply::Captcha(kind));
    }

    /// Opens the client's captcha window of the check of the keys (kind 5) through the pawn's
    /// `ClientRandomMacroCaptcha()`, in this tick's replicate phase (K403 (1)).
    pub(crate) fn ask_random_check(&mut self) {
        self.replies.push(Reply::RandomCheck);
    }

    /// Apply phase: `ClientReceiveMacroReporting(ReporterId, IsGMReporter)` on the controller, a report about
    /// this player passed on to its client, which lists its reporters and opens its macro-report captcha by
    /// itself (P9-450).
    pub(crate) fn report_macro(&mut self, reporter: i32, by_gm: bool) {
        self.replies.push(Reply::MacroReport { reporter, by_gm });
    }

    /// Apply phase: `ClientZblock()` on the pawn, the block of the Z key of a detected macro (K363, P9-450).
    pub(crate) fn block_z_key(&mut self) {
        self.replies.push(Reply::ZBlock);
    }

    /// Apply phase: `ReloadMagicClinet()` on the social component, after the server read its skill tables again
    /// (K371).
    pub(crate) fn reload_magic(&mut self) {
        if !self.replies.contains(&Reply::ReloadMagic) {
            self.replies.push(Reply::ReloadMagic);
        }
    }

    /// Apply phase: `ClientSpyMod(GMID)` on the pawn, the toggle of the macro watch (K368, P9-452).
    pub(crate) fn spy(&mut self, gmid: i32) {
        self.replies.push(Reply::Spy(gmid));
    }

    /// Development only (K278): `repeat` sends of `call` on the player's own pawn channel, in this
    /// tick's replicate phase. Each is its own unreliable bunch, so one lost send leaves the others.
    pub(crate) fn queue_debug_call(&mut self, call: crate::gm::DebugCall, repeat: u8) {
        for _ in 0..repeat {
            self.replies.push(Reply::DebugCall(call));
        }
    }

    /// Whether the join is written (NMT_Join answered): the client has loaded the level and may be
    /// shown other actors (interest management, Task 14).
    pub fn is_joined(&self) -> bool {
        self.stage == Stage::Joined
    }

    /// Apply phase (Phase 2 Task 27): queues `TeleportUserSucces` with `params` on the
    /// PlayerState, reliable, written in the next replicate phase.
    pub(crate) fn queue_teleport_success(&mut self, params: ps::TeleportUserSuccesParams) {
        self.teleport_success = Some(Box::new(params));
    }

    /// Packets sent and not yet acknowledged or reported lost: never more than the packet notify
    /// window (`HISTORY_WINDOW`, Review Focus 2).
    pub fn packets_in_flight(&self) -> usize {
        self.conn.packets_in_flight()
    }

    /// Bytes of received bunches that wait for an earlier one or for their last piece (limit L5 of
    /// Phase 8).
    pub(crate) fn receive_bytes(&self) -> usize {
        self.conn.receive_bytes()
    }

    /// The other players whose pawn the connection has a channel for, in [`PlayerId`] order.
    pub fn remote_pawns(&self) -> Vec<PlayerId> {
        let mut out: Vec<PlayerId> = self
            .channels
            .keys()
            .filter_map(|key| match key {
                ActorKey::Remote(id) => Some(*id),
                _ => None,
            })
            .collect();
        out.sort_unstable();
        out
    }

    /// Whether the connection holds a channel for `subject`: open, or (a placed level actor) kept
    /// open while the actor is out of view. A placed level actor's channel stays from its first open
    /// until the session ends or the client closes it; a remote pawn's while the pawn is in view.
    /// The zone TCP answers to c2s 0x03/0x05 follow it (Phase 2 Task 20 review I-1).
    pub fn holds_channel(&self, subject: UnitRef) -> bool {
        ActorKey::of(subject).is_some_and(|key| self.channels.contains_key(&key))
    }

    /// Apply phase, end (interest management, Phase 2 Task 19): `subject` appeared to the player;
    /// its channel opens in the next replicate phase, once its actor exists.
    pub(crate) fn show(&mut self, subject: UnitRef) {
        if !self.shown.contains(&subject) {
            self.shown.push(subject);
        }
        if let Some(channel) = ActorKey::of(subject).and_then(|key| self.channels.get_mut(&key)) {
            channel.out_of_view = false;
        }
    }

    /// Apply phase, end: `subject` disappeared from the player. A remote pawn's channel, if open,
    /// closes in the next replicate phase (`Relevancy` out of range, `Destroyed` when it left or is
    /// gone), and so does a level NPC's that the client takes as a spawned actor; a placed level
    /// actor's stays open and its updates wait (see the module docs).
    pub(crate) fn hide(&mut self, subject: UnitRef, reason: DisappearReason) {
        self.shown.retain(|s| *s != subject);
        let Some(key) = ActorKey::of(subject) else {
            return;
        };
        match (key, self.channels.get_mut(&key)) {
            // A spawned level NPC (an event NPC; with client build 2026-12-17 every one) closes like every
            // spawned actor: the recording of that build closes it with `Relevancy` and opens it again. Its
            // NetGUID is dynamic.
            (ActorKey::Level(_), Some(channel)) if channel.guid.is_dynamic() => {
                self.to_close.push((key, close_reason(reason)));
            }
            (ActorKey::Level(_), Some(channel)) => channel.out_of_view = true,
            (ActorKey::Remote(_), Some(_)) => self.to_close.push((key, close_reason(reason))),
            (ActorKey::Dynamic(unit), Some(_)) => {
                if let Some(kind) = DynamicKind::of(unit) {
                    self.to_close.push((key, kind.close_reason(reason)));
                }
            }
            (_, _) => {}
        }
    }

    /// Whether the client acknowledged its pawn (`ServerAcknowledgePossession`).
    pub fn possession_acknowledged(&self) -> bool {
        self.possession_acknowledged
    }

    /// Whether the client asked for the short in-game timeout (`ServerShortTimeout`).
    pub fn short_timeout(&self) -> bool {
        self.short_timeout
    }

    /// The NetGUIDs of the player's actors, once the join began.
    pub fn actor_ids(&self) -> Option<PlayerActorIds> {
        self.actors.as_ref().map(|a| a.ids)
    }

    /// Ends the link at the endpoint (the instance closed the connection).
    pub fn close_link(&self) {
        let _ = self
            .out
            .try_push(OutboundDatagram::Close { link: self.link });
    }

    // --------------------------------------------------------------------------------------------
    // Sending
    // --------------------------------------------------------------------------------------------
}

/// Writes a bunch's content with `write`, then its export sections for the references it made.
fn build(
    cache: &ro_net_ue::NetGuidCache,
    package_map: &ConnectionPackageMap,
    write: impl FnOnce(&mut PackageMapContext<'_>, &mut BitWriter) -> Result<(), EncodeError>,
) -> Result<(BunchPayload, Vec<Vec<NetGuid>>), SessionError> {
    let mut ctx = PackageMapContext::new(cache);
    let mut data = BitWriter::new();
    write(&mut ctx, &mut data)?;
    // Every reference, repeats included: the engine exports at every reference, so a repeat after
    // an export section closed is exported again in the next (Phase 2 G-P2-22 (a)).
    let sections = package_map.write_exports(ctx.occurrences(), cache, MAX_SINGLE_BUNCH)?;
    let mut exports = Vec::with_capacity(sections.len());
    let mut exported = Vec::with_capacity(sections.len());
    for section in sections {
        exports.push(Bits::from_writer(section.bits));
        exported.push(section.exported);
    }
    Ok((
        BunchPayload {
            exports,
            has_must_be_mapped_guids: false,
            data: Bits::from_writer(data),
        },
        exported,
    ))
}

/// The ids an instance needs to remove a session's actors from its NetGUID cache.
pub(crate) fn actor_guids(session: &UdpSession) -> Vec<NetGuid> {
    session
        .actor_ids()
        .map(|ids| vec![ids.controller, ids.pawn, ids.state])
        .unwrap_or_default()
}

/// Metric-free helper for the instance: the instance id is only needed for the outbound wrapper.
pub(crate) fn outbound(
    tx: tokio::sync::mpsc::Sender<OutboundDatagram>,
    instance: InstanceId,
) -> Outbound<OutboundDatagram> {
    Outbound::new(tx, instance, "udp")
}

#[cfg(test)]
mod tests {
    #![allow(clippy::unwrap_used, clippy::expect_used, reason = "tests")]

    use super::build;
    use ro_net_ue::export::ConnectionPackageMap;
    use ro_net_ue::netguid::{Load, NetworkChecksum, ObjectPath};
    use ro_net_ue::{NetGuid, NetGuidCache};
    use ro_protocol::udp;

    /// Phase 2 G-P2-22 (a), Task 19 review I-1: the bunch builder every send of the session uses
    /// hands every reference to the package map, repeats included, so an object referenced again
    /// after its export section closed is exported again in the next section, as the engine exports
    /// at every reference (`UPackageMapClient::SerializeObject`).
    #[test]
    fn a_repeated_reference_after_an_export_split_is_exported_again() {
        let mut cache = NetGuidCache::new();
        let level = ObjectPath::package("/Game/Maps/Dorion/L_Dorion", Load::NoLoad);
        let actors: Vec<NetGuid> = (0..120)
            .map(|i| {
                let path = level.clone().child(
                    &format!("PlacedActorWithAFairlyLongName{i:03}"),
                    Load::NoLoad,
                    NetworkChecksum::Class(&udp::NPC_C),
                );
                cache.assign_static(&path).unwrap()
            })
            .collect();
        let first = actors[0];
        let map = ConnectionPackageMap::new();
        let (payload, exported) = build(&cache, &map, |ctx, _| {
            for guid in actors.iter().chain([&first]) {
                ctx.reference(*guid, "test")?;
            }
            Ok(())
        })
        .unwrap();
        assert!(
            payload.exports.len() > 1,
            "{} sections",
            payload.exports.len()
        );
        assert_eq!(payload.exports.len(), exported.len());
        assert!(exported.first().unwrap().contains(&first));
        assert!(
            exported.last().unwrap().contains(&first),
            "the repeat after the split is exported again"
        );
        // Every actor is exported once, the repeated one twice.
        let announced: usize = exported
            .iter()
            .map(|section| section.iter().filter(|g| actors.contains(g)).count())
            .sum();
        assert_eq!(announced, actors.len() + 1);
    }
}
